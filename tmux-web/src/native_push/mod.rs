//! Native APNs and resident-client notifications; independent of browser Web Push.
mod events;
mod models;
mod routes;
mod store;
#[cfg(test)]
mod tests;
mod transport;
pub use models::Notification;
use models::*;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
};
use tokio::sync::broadcast;
use transport::{Provider, Transport};
const NOTIFICATION_TTL_SECS: i64 = 2 * 60 * 60;

pub fn digest(value: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(value.as_bytes()))
}
pub struct NativePush {
    store: Mutex<store::Store>,
    provider: RwLock<Arc<Provider>>,
    config_path: PathBuf,
    pairing_token: Option<String>,
    transport: Arc<dyn Transport>,
    events: broadcast::Sender<Notification>,
    last_error: Mutex<Option<String>>,
}
impl NativePush {
    pub fn open(
        config_path: PathBuf,
        state_path: PathBuf,
        pairing_token: Option<String>,
        transport: Arc<dyn Transport>,
    ) -> anyhow::Result<Arc<Self>> {
        let provider = Provider::load(&config_path);
        let (events, _) = broadcast::channel(128);
        Ok(Arc::new(Self {
            store: Mutex::new(store::Store::open(state_path)?),
            provider: RwLock::new(Arc::new(provider)),
            config_path,
            pairing_token,
            transport,
            events,
            last_error: Mutex::new(None),
        }))
    }
    pub fn status(&self) -> Status {
        let store = self.store.lock().unwrap();
        let provider = self.provider.read().unwrap();
        Status {
            host_id: store.data.host_id.clone(),
            enabled: provider.config.enabled,
            configured: provider.configured(),
            topic: (!provider.config.topic.is_empty()).then(|| provider.config.topic.clone()),
            p8_present: provider.environments.values().any(|s| s.p8_present),
            environments: provider.environments.clone(),
            device_count: store.data.devices.len(),
            last_error: self
                .last_error
                .lock()
                .unwrap()
                .clone()
                .or_else(|| provider.error.clone()),
        }
    }
    pub fn reload(&self) -> Status {
        let mut provider = Provider::load(&self.config_path);
        let old = self.provider.read().unwrap().clone();
        provider.reuse_cache(&old);
        *self.provider.write().unwrap() = Arc::new(provider);
        self.status()
    }
    pub async fn emit(&self, mut event: Notification) -> anyhow::Result<()> {
        let provider = self.provider.read().unwrap().clone();
        {
            let mut store = self.store.lock().unwrap();
            event.host_id = store.data.host_id.clone();
            anyhow::ensure!(
                event.origin == "local",
                "Foreign event origin is not accepted"
            );
            if event.payload().is_err() {
                *self.last_error.lock().unwrap() =
                    Some("A native notification exceeded its safe payload limit".into());
                anyhow::bail!("Notification exceeds APNs payload limit");
            }
            let event_key = format!("event:{}", event.event_id);
            if store.data.dedupe.contains_key(&event_key) {
                return Ok(());
            }
            let now = chrono::Utc::now().timestamp();
            store.data.dedupe.insert(event_key, now);
            if provider.config.enabled && provider.configured() && self.pairing_token.is_some() {
                let devices: Vec<_> = store
                    .data
                    .devices
                    .iter()
                    .filter(|d| {
                        d.topic == provider.config.topic
                            && d.sources.contains(&event.kind)
                            && provider.scope(d.environment).is_some()
                    })
                    .cloned()
                    .collect();
                anyhow::ensure!(
                    store.data.jobs.len() + devices.len() <= 1024,
                    "Native notification queue is full"
                );
                for device in devices {
                    let localized = event.localized(&device.locale);
                    if localized.payload().is_err() {
                        *self.last_error.lock().unwrap() =
                            Some("A localized notification exceeded its safe payload limit".into());
                        continue;
                    }
                    store.data.jobs.push(Job {
                        id: uuid::Uuid::new_v4().to_string(),
                        device_id: device.id,
                        event: localized,
                        attempts: 0,
                        next_at: now,
                    });
                }
            }
            if store.save().is_err() {
                *self.last_error.lock().unwrap() =
                    Some("Native notification state could not be persisted".into());
                anyhow::bail!("Could not persist native notification state");
            }
        }
        let _ = self.events.send(event);
        Ok(())
    }
    pub fn start_worker(self: &Arc<Self>) {
        let state = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
            loop {
                tick.tick().await;
                state.deliver_next(chrono::Utc::now().timestamp()).await;
            }
        });
    }
    pub async fn deliver_next(&self, now: i64) {
        let provider = self.provider.read().unwrap().clone();
        if !provider.config.enabled || !provider.configured() || self.pairing_token.is_none() {
            return;
        }
        let selected = {
            let mut store = self.store.lock().unwrap();
            let Some(index) = store.data.jobs.iter().position(|j| j.next_at <= now) else {
                return;
            };
            let job = store.data.jobs[index].clone();
            let device = store
                .data
                .devices
                .iter()
                .find(|d| {
                    d.id == job.device_id
                        && d.topic == provider.config.topic
                        && d.sources.contains(&job.event.kind)
                        && provider.scope(d.environment).is_some()
                })
                .cloned();
            if job.attempts >= 3
                || device.is_none()
                || now.saturating_sub(job.event.created_at) >= NOTIFICATION_TTL_SECS
            {
                store.data.jobs.remove(index);
                let _ = store.save();
                return;
            }
            store.data.jobs[index].attempts += 1;
            store.data.jobs[index].next_at = now + 3600;
            if store.save().is_err() {
                *self.last_error.lock().unwrap() =
                    Some("Native notification state could not be persisted".into());
                return;
            }
            (store.data.jobs[index].clone(), device.unwrap())
        };
        let (job, device) = selected;
        let scope = provider.scope(device.environment).unwrap();
        let Ok(token) = scope.token(now).await else {
            *self.last_error.lock().unwrap() =
                Some("Native provider signing is unavailable".into());
            return;
        };
        let Ok(payload) = job.event.payload() else {
            let mut store = self.store.lock().unwrap();
            store.data.jobs.retain(|pending| pending.id != job.id);
            let _ = store.save();
            *self.last_error.lock().unwrap() =
                Some("A native notification exceeded its safe payload limit".into());
            return;
        };
        // Collapse only the exact event; a transient retry cannot add a second visible alert.
        let request = transport::Request {
            connection: scope.connection.clone(),
            url: format!(
                "{}/3/device/{}",
                device.environment.endpoint(),
                device.token
            ),
            authorization: format!("bearer {token}"),
            topic: device.topic.clone(),
            collapse_id: digest(&format!("{}:{}", job.event.host_id, job.event.event_id)),
            apns_id: job.id.clone(),
            payload,
            expiration: job.event.created_at.saturating_add(NOTIFICATION_TTL_SECS),
        };
        let reply = self.transport.send(request).await;
        let mut store = self.store.lock().unwrap();
        let Some(index) = store.data.jobs.iter().position(|j| j.id == job.id) else {
            return;
        };
        let current = store
            .data
            .devices
            .iter()
            .find(|d| {
                d.id == device.id
                    && d.token == device.token
                    && d.registered_at == device.registered_at
            })
            .cloned();
        let retry = match reply {
            Ok(ref reply) if (200..300).contains(&reply.status) => {
                *self.last_error.lock().unwrap() = None;
                None
            }
            Ok(ref reply)
                if current
                    .as_ref()
                    .is_some_and(|d| transport::permanent_token_error(reply, d.registered_at)) =>
            {
                store.data.devices.retain(|d| d.id != device.id);
                *self.last_error.lock().unwrap() =
                    Some("An invalid APNs registration was removed".into());
                None
            }
            Ok(ref reply) => {
                *self.last_error.lock().unwrap() = Some(format!(
                    "APNs rejected a notification (HTTP {})",
                    reply.status
                ));
                transport::retry_delay(reply, job.attempts)
            }
            Err(()) => {
                *self.last_error.lock().unwrap() =
                    Some("APNs connection failed; the uncertain request was not replayed".into());
                None
            }
        };
        if let Some(delay) = retry {
            store.data.jobs[index].next_at = now.saturating_add(delay as i64);
        } else {
            store.data.jobs.remove(index);
        }
        let ids: std::collections::HashSet<_> =
            store.data.devices.iter().map(|d| d.id.clone()).collect();
        store.data.jobs.retain(|j| ids.contains(&j.device_id));
        let _ = store.save();
    }
}
pub fn initialize(pairing_token: Option<String>) -> anyhow::Result<Arc<NativePush>> {
    let root = crate::server_config::default_server_config_path()?
        .parent()
        .ok_or_else(|| anyhow::anyhow!("No native config directory"))?
        .to_path_buf();
    NativePush::open(
        root.join("native_push.json"),
        root.join("native_push_state.json"),
        pairing_token,
        transport::Http2Transport::new()?,
    )
}
pub use events::{watch_attention, watch_bitrix, watch_echo, watch_telegram, watch_vk};
pub use routes::router;
