use super::models::*;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

pub fn private_read(path: &Path, maximum: u64) -> Result<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).context("Private file is unavailable")?;
    anyhow::ensure!(
        meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= maximum,
        "Invalid private file"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        anyhow::ensure!(
            meta.permissions().mode() & 0o077 == 0,
            "Private file must have owner-only permissions"
        );
    }
    std::fs::read(path).context("Could not read private file")
}
pub struct Store {
    pub path: PathBuf,
    pub data: PersistentState,
}
impl Store {
    pub fn open(path: PathBuf) -> Result<Self> {
        let data: PersistentState = if path.exists() {
            serde_json::from_slice(&private_read(&path, 4 * 1024 * 1024)?)
                .context("Invalid native notification store")?
        } else {
            PersistentState {
                host_id: uuid::Uuid::new_v4().to_string(),
                devices: vec![],
                dedupe: Default::default(),
                jobs: vec![],
            }
        };
        uuid::Uuid::parse_str(&data.host_id).context("Invalid host identity")?;
        anyhow::ensure!(
            data.devices.len() <= 128 && data.jobs.len() <= 1024 && data.dedupe.len() <= 8192,
            "Native store exceeds bounds"
        );
        let mut store = Self { path, data };
        store.save()?;
        Ok(store)
    }
    pub fn save(&mut self) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        self.data
            .dedupe
            .retain(|_, time| now.saturating_sub(*time) < 14 * 86400);
        while self.data.dedupe.len() > 8192 {
            if let Some(key) = self
                .data
                .dedupe
                .iter()
                .min_by_key(|(_, t)| *t)
                .map(|(k, _)| k.clone())
            {
                self.data.dedupe.remove(&key);
            }
        }
        forge_atomic::write_bytes_atomic(&self.path, &serde_json::to_vec(&self.data)?)
            .map_err(|_| anyhow::anyhow!("Could not persist native notification state"))
    }
    pub fn register(&mut self, value: RegisterDevice, topic: &str) -> Result<Registration> {
        anyhow::ensure!(value.host_id == self.data.host_id, "Host identity mismatch");
        uuid::Uuid::parse_str(&value.installation_id).context("Invalid installation identity")?;
        use base64::Engine;
        let secret = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(&value.registration_secret)
            .map_err(|_| anyhow::anyhow!("Invalid registration secret"))?;
        anyhow::ensure!(
            (32..=64).contains(&secret.len()),
            "Invalid registration secret"
        );
        anyhow::ensure!(
            !topic.is_empty() && value.topic == topic,
            "Topic does not match host configuration"
        );
        anyhow::ensure!(
            (32..=1024).contains(&value.token.len())
                && value.token.len() % 2 == 0
                && value.token.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid device token"
        );
        anyhow::ensure!(
            ["ios", "macos"].contains(&value.platform.as_str())
                && ["ru", "en"].contains(&value.locale.as_str()),
            "Invalid device preferences"
        );
        let secret_hash = super::digest(&value.registration_secret);
        let existing = self
            .data
            .devices
            .iter()
            .position(|d| d.installation_id == value.installation_id);
        let id = if let Some(index) = existing {
            anyhow::ensure!(
                constant_time(&self.data.devices[index].secret_hash, &secret_hash),
                "Registration secret mismatch"
            );
            self.data.devices[index].id.clone()
        } else {
            if self.data.devices.len() >= 128 {
                bail!("Device limit reached");
            }
            uuid::Uuid::new_v4().to_string()
        };
        anyhow::ensure!(
            !self.data.devices.iter().any(|d| d.id != id
                && d.token.eq_ignore_ascii_case(&value.token)
                && d.environment == value.environment),
            "Device token is already registered"
        );
        let same_token = self.data.devices.iter().any(|d| {
            d.id == id
                && d.token.eq_ignore_ascii_case(&value.token)
                && d.environment == value.environment
        });
        self.data.devices.retain(|d| d.id != id);
        self.data
            .jobs
            .retain(|j| j.device_id != id || (same_token && value.sources.contains(&j.event.kind)));
        self.data.devices.push(Device {
            id: id.clone(),
            installation_id: value.installation_id,
            secret_hash,
            token: value.token.to_ascii_lowercase(),
            topic: value.topic,
            environment: value.environment,
            platform: value.platform,
            locale: value.locale,
            sources: value.sources,
            registered_at: chrono::Utc::now().timestamp(),
        });
        self.save()?;
        Ok(Registration {
            host_id: self.data.host_id.clone(),
            device_id: id,
            registered: true,
        })
    }
    pub fn remove(&mut self, id: &str, value: RemoveDevice) -> Result<()> {
        anyhow::ensure!(value.host_id == self.data.host_id, "Host identity mismatch");
        if let Some(device) = self.data.devices.iter().find(|d| d.id == id) {
            anyhow::ensure!(
                constant_time(
                    &device.secret_hash,
                    &super::digest(&value.registration_secret)
                ),
                "Registration secret mismatch"
            );
        } else {
            bail!("Device not found");
        }
        self.data.devices.retain(|d| d.id != id);
        self.data.jobs.retain(|j| j.device_id != id);
        self.save()
    }
}
pub fn constant_time(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    };
    a.bytes().zip(b.bytes()).fold(0u8, |s, (a, b)| s | (a ^ b)) == 0
}
