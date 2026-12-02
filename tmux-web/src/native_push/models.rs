use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Attention,
    Complete,
    Messenger,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(rename_all = "lowercase")]
pub enum Environment {
    Sandbox,
    Production,
}
impl Environment {
    pub fn endpoint(self) -> &'static str {
        match self {
            Self::Sandbox => "https://api.sandbox.push.apple.com",
            Self::Production => "https://api.push.apple.com",
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegisterDevice {
    pub host_id: String,
    pub installation_id: String,
    pub registration_secret: String,
    pub token: String,
    pub topic: String,
    pub environment: Environment,
    pub platform: String,
    pub locale: String,
    pub sources: BTreeSet<Source>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveDevice {
    pub host_id: String,
    pub registration_secret: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Registration {
    pub host_id: String,
    pub device_id: String,
    pub registered: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub installation_id: String,
    pub secret_hash: String,
    pub token: String,
    pub topic: String,
    pub environment: Environment,
    pub platform: String,
    pub locale: String,
    pub sources: BTreeSet<Source>,
    pub registered_at: i64,
}
/// No content from a terminal pane or private message is accepted here.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub host_id: String,
    pub event_id: String,
    pub created_at: i64,
    pub kind: Source,
    pub origin: String,
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub portal_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}
impl Notification {
    pub fn new(kind: Source, source_id: &str) -> Self {
        Self {
            host_id: String::new(),
            event_id: super::digest(source_id),
            created_at: chrono::Utc::now().timestamp(),
            kind,
            origin: "local".into(),
            title: "FORGE".into(),
            body: match kind {
                Source::Attention => "An agent needs your attention",
                Source::Complete => "An agent finished working",
                Source::Messenger => "A new message arrived",
            }
            .into(),
            session_id: None,
            session_name: None,
            provider: None,
            account_id: None,
            portal_id: None,
            chat_id: None,
            conversation_id: None,
            message_id: None,
            task_id: None,
        }
    }
    pub fn localized(&self, locale: &str) -> Self {
        let mut n = self.clone();
        if locale == "ru" {
            n.body = match n.kind {
                Source::Attention => "Агенту нужно ваше внимание",
                Source::Complete => "Агент завершил работу",
                Source::Messenger => "Получено новое сообщение",
            }
            .into();
        }
        n
    }
    pub fn payload(&self) -> anyhow::Result<Vec<u8>> {
        let mut target = serde_json::to_value(self)?;
        target.as_object_mut().unwrap().remove("title");
        target.as_object_mut().unwrap().remove("body");
        let payload = serde_json::to_vec(
            &serde_json::json!({"aps":{"alert":{"title":self.title,"body":self.body},"sound":"default"},"forge":target}),
        )?;
        anyhow::ensure!(
            payload.len() <= 4096,
            "Notification exceeds APNs payload limit"
        );
        Ok(payload)
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub device_id: String,
    pub event: Notification,
    pub attempts: u8,
    pub next_at: i64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistentState {
    pub host_id: String,
    #[serde(default)]
    pub devices: Vec<Device>,
    #[serde(default)]
    pub dedupe: std::collections::BTreeMap<String, i64>,
    #[serde(default)]
    pub jobs: Vec<Job>,
}
#[derive(Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Credential {
    pub key_id: String,
    pub key_path: String,
}
#[derive(Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub team_id: String,
    #[serde(default)]
    pub key_id: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub key_path: String,
    #[serde(default)]
    pub sandbox: Option<Credential>,
    #[serde(default)]
    pub production: Option<Credential>,
    #[serde(default)]
    pub legacy_both_environments: bool,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentStatus {
    pub configured: bool,
    pub p8_present: bool,
    pub last_error: Option<String>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub host_id: String,
    pub enabled: bool,
    pub configured: bool,
    pub topic: Option<String>,
    pub p8_present: bool,
    pub device_count: usize,
    pub environments: std::collections::BTreeMap<Environment, EnvironmentStatus>,
    pub last_error: Option<String>,
}
