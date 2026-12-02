//! Explicit host boundary. Browser content can never choose a new tmux target.
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaneOrigin {
    pub session: String,
    pub pane_id: String,
    pub pane_pid: u32,
    pub label: String,
    #[serde(default)]
    pub server: Option<String>,
    #[serde(default)]
    pub fingerprint: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Delivery {
    pub sent: bool,
    pub reason: Option<String>,
    pub task_id: Option<String>,
}
#[async_trait]
pub trait SitesHost: Send + Sync + 'static {
    async fn panes(&self, session: &str, server: Option<&str>) -> Result<Vec<PaneOrigin>, String>;
    async fn deliver(&self, origin: &PaneOrigin, message: &str) -> Result<Delivery, String>;
    async fn completed(&self, origin: &PaneOrigin, task_id: &str) -> Result<bool, String>;
}
