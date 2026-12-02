use super::models::*;
use async_trait::async_trait;
use base64::Engine;
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey;
use std::{path::Path, sync::Arc, time::Duration};
use tokio::sync::Mutex;

pub struct ConnectionPool {
    #[cfg(test)]
    pub id: uuid::Uuid,
    client: reqwest::Client,
}
impl ConnectionPool {
    fn new() -> anyhow::Result<Arc<Self>> {
        Ok(Arc::new(Self {
            #[cfg(test)]
            id: uuid::Uuid::new_v4(),
            client: reqwest::Client::builder()
                .http2_prior_knowledge()
                .https_only(true)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                .build()?,
        }))
    }
}
pub struct SigningScope {
    pub key_id: String,
    pub signer: SigningKey,
    team_id: String,
    pub connection: Arc<ConnectionPool>,
    jwt: Arc<Mutex<Option<(String, i64)>>>,
}
pub struct Provider {
    pub config: Config,
    scopes: std::collections::BTreeMap<Environment, SigningScope>,
    pub environments: std::collections::BTreeMap<Environment, EnvironmentStatus>,
    pub error: Option<String>,
}
impl Provider {
    pub fn scope(&self, environment: Environment) -> Option<&SigningScope> {
        self.scopes.get(&environment)
    }
    pub fn configured(&self) -> bool {
        !self.scopes.is_empty()
    }
    pub fn load(path: &Path) -> Self {
        let mut result = Self {
            config: Config::default(),
            scopes: Default::default(),
            environments: Default::default(),
            error: None,
        };
        for env in [Environment::Sandbox, Environment::Production] {
            result.environments.insert(
                env,
                EnvironmentStatus {
                    configured: false,
                    p8_present: false,
                    last_error: None,
                },
            );
        }
        if !path.exists() {
            return result;
        }
        let parsed = super::store::private_read(path, 16 * 1024).and_then(|bytes| {
            serde_json::from_slice::<Config>(&bytes)
                .map_err(|_| anyhow::anyhow!("Invalid native push configuration"))
        });
        let Ok(config) = parsed else {
            result.error = Some("Native push configuration is invalid or not private".into());
            return result;
        };
        result.config = config;
        let shared_valid = result.config.team_id.len() == 10
            && result
                .config
                .team_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric())
            && !result.config.topic.is_empty()
            && result.config.topic.len() <= 255
            && result
                .config
                .topic
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-');
        for env in [Environment::Sandbox, Environment::Production] {
            let slot = match env {
                Environment::Sandbox => result.config.sandbox.clone(),
                Environment::Production => result.config.production.clone(),
            };
            let slot = slot.or_else(|| {
                result.config.legacy_both_environments.then(|| Credential {
                    key_id: result.config.key_id.clone(),
                    key_path: result.config.key_path.clone(),
                })
            });
            let Some(slot) = slot else {
                continue;
            };
            let status = result.environments.get_mut(&env).unwrap();
            status.p8_present = Path::new(&slot.key_path).is_file();
            let load = || -> anyhow::Result<SigningScope> {
                anyhow::ensure!(
                    shared_valid
                        && slot.key_id.len() == 10
                        && slot.key_id.bytes().all(|c| c.is_ascii_alphanumeric()),
                    "Invalid Apple identifiers"
                );
                anyhow::ensure!(
                    Path::new(&slot.key_path).is_absolute(),
                    "Signing key must be local"
                );
                let bytes = super::store::private_read(Path::new(&slot.key_path), 16 * 1024)?;
                let signer = SigningKey::from_pkcs8_pem(
                    std::str::from_utf8(&bytes).map_err(|_| anyhow::anyhow!("Invalid P8"))?,
                )
                .map_err(|_| anyhow::anyhow!("Invalid P8"))?;
                Ok(SigningScope {
                    key_id: slot.key_id.clone(),
                    signer,
                    team_id: result.config.team_id.clone(),
                    connection: ConnectionPool::new()?,
                    jwt: Arc::new(Mutex::new(None)),
                })
            };
            match load() {
                Ok(scope) => {
                    status.configured = true;
                    result.scopes.insert(env, scope);
                }
                Err(_) => {
                    status.last_error = Some(
                        "This APNs environment has invalid identifiers or private signing key"
                            .into(),
                    );
                }
            }
        }
        if !result.config.legacy_both_environments {
            if let (Some(a), Some(b)) = (
                result.scopes.get(&Environment::Sandbox),
                result.scopes.get(&Environment::Production),
            ) {
                if a.key_id == b.key_id {
                    result.scopes.remove(&Environment::Production);
                    let status = result
                        .environments
                        .get_mut(&Environment::Production)
                        .unwrap();
                    status.configured = false;
                    status.last_error =
                        Some("Environment-scoped APNs keys must be distinct".into());
                }
            }
            if (!result.config.key_id.is_empty() || !result.config.key_path.is_empty())
                && result.config.sandbox.is_none()
                && result.config.production.is_none()
            {
                result.error = Some(
                    "A legacy both-environment key requires explicit compatibility mode".into(),
                );
            }
        } else if let (Some(a), Some(b)) = (
            result.scopes.get(&Environment::Sandbox),
            result.scopes.get(&Environment::Production),
        ) {
            if a.key_id == b.key_id && a.signer.to_bytes() == b.signer.to_bytes() {
                let cache = a.jwt.clone();
                result.scopes.get_mut(&Environment::Production).unwrap().jwt = cache;
            }
        }
        result
    }
    pub fn reuse_cache(&mut self, old: &Self) {
        for (env, scope) in self.scopes.iter_mut() {
            if let Some(previous) = old.scopes.get(env) {
                if scope.team_id == previous.team_id
                    && scope.key_id == previous.key_id
                    && scope.signer.to_bytes() == previous.signer.to_bytes()
                {
                    scope.jwt = previous.jwt.clone();
                }
            }
        }
        // ConnectionPool is always newly constructed per environment and reload revision.
    }
}
impl SigningScope {
    pub async fn token(&self, now: i64) -> Result<String, ()> {
        let mut cache = self.jwt.lock().await;
        if let Some((jwt, issued)) = cache.as_ref() {
            if now < *issued {
                return Err(());
            }
            if now - *issued < 50 * 60 {
                return Ok(jwt.clone());
            }
        }
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let header = b64.encode(
            serde_json::to_vec(&serde_json::json!({"alg":"ES256","kid":self.key_id}))
                .map_err(|_| ())?,
        );
        let claims = b64.encode(
            serde_json::to_vec(&serde_json::json!({"iss":self.team_id,"iat":now}))
                .map_err(|_| ())?,
        );
        let input = format!("{header}.{claims}");
        let signature: Signature = self.signer.sign(input.as_bytes());
        let token = format!("{input}.{}", b64.encode(signature.to_bytes()));
        *cache = Some((token.clone(), now));
        Ok(token)
    }
}
pub struct Request {
    pub connection: Arc<ConnectionPool>,
    pub url: String,
    pub authorization: String,
    pub topic: String,
    pub collapse_id: String,
    pub apns_id: String,
    pub payload: Vec<u8>,
    pub expiration: i64,
}
#[derive(Clone, Default)]
pub struct Reply {
    pub status: u16,
    pub reason: String,
    pub timestamp: Option<i64>,
    pub retry_after: Option<u64>,
}
#[async_trait]
pub trait Transport: Send + Sync {
    async fn send(&self, request: Request) -> Result<Reply, ()>;
}
pub struct Http2Transport;
impl Http2Transport {
    pub fn new() -> anyhow::Result<Arc<Self>> {
        Ok(Arc::new(Self))
    }
    pub(crate) fn request(&self, request: Request) -> reqwest::RequestBuilder {
        request
            .connection
            .client
            .post(request.url)
            .version(reqwest::Version::HTTP_2)
            .header("authorization", request.authorization)
            .header("apns-topic", request.topic)
            .header("apns-push-type", "alert")
            .header("apns-priority", "10")
            .header("apns-collapse-id", request.collapse_id)
            .header("apns-id", request.apns_id)
            .header("apns-expiration", request.expiration.to_string())
            .header("content-type", "application/json")
            .body(request.payload)
    }
}
#[async_trait]
impl Transport for Http2Transport {
    async fn send(&self, request: Request) -> Result<Reply, ()> {
        // Do not format reqwest::Error: its URL contains the private APNs device token.
        let mut response = self.request(request).send().await.map_err(|_| ())?;
        if response.version() != reqwest::Version::HTTP_2 {
            return Err(());
        }
        let mut reply = Reply {
            status: response.status().as_u16(),
            retry_after: response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| retry_after(v, chrono::Utc::now().timestamp())),
            ..Default::default()
        };
        let mut bytes = vec![];
        while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
            if bytes.len() + chunk.len() > 4096 {
                return Err(());
            };
            bytes.extend_from_slice(&chunk);
        }
        if let Ok(body) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            reply.reason = body["reason"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(80)
                .collect();
            reply.timestamp = body["timestamp"].as_i64();
        }
        Ok(reply)
    }
}
pub fn permanent_token_error(reply: &Reply, registered_at: i64) -> bool {
    (reply.status == 400
        && ["BadDeviceToken", "DeviceTokenNotForTopic"].contains(&reply.reason.as_str()))
        || (reply.status == 410
            && reply.reason == "Unregistered"
            && reply
                .timestamp
                .is_none_or(|t| t >= registered_at.saturating_mul(1000)))
}
pub fn retry_delay(reply: &Reply, attempts: u8) -> Option<u64> {
    if attempts >= 3 {
        return None;
    }
    if reply.status == 429 {
        Some(reply.retry_after.unwrap_or(60).clamp(60, 3600))
    } else if reply.status >= 500 {
        Some(900u64.saturating_mul(1 << attempts.min(3)))
    } else {
        None
    }
}

pub fn retry_after(value: &str, now: i64) -> Option<u64> {
    value.parse().ok().or_else(|| {
        chrono::DateTime::parse_from_rfc2822(value)
            .ok()
            .map(|date| date.timestamp().saturating_sub(now).max(0) as u64)
    })
}
