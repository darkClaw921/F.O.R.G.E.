//! Public wire types and bounded input validation for the browser editor.
use crate::host::PaneOrigin;
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Batch {
    pub id: String,
    pub comment: String,
    #[serde(default)]
    pub url: String,
    pub changes: Vec<Value>,
    pub element: Option<Value>,
    pub status: String,
    pub reason: Option<String>,
    pub task_id: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub screenshot: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preview {
    pub id: String,
    pub url: String,
    pub title: String,
    pub origin: PaneOrigin,
    pub selected: Option<Value>,
    pub changes: Vec<Value>,
    pub history: Vec<Batch>,
    pub pending_reload: bool,
    pub visible: bool,
    pub error: Option<String>,
}
#[derive(Debug, Deserialize)]
pub struct OpenPreview {
    pub url: String,
    pub session: String,
    pub pane_id: Option<String>,
    pub server: Option<String>,
}
/// Only web navigations. Never allow file/javascript/chrome or credentials in URLs.
pub fn validate_url(url: &str) -> Result<(), String> {
    let parsed = axum::http::Uri::try_from(url).map_err(|_| "invalid URL")?;
    if !matches!(parsed.scheme_str(), Some("http" | "https"))
        || parsed.host().is_none()
        || url.len() > 8192
        || url.chars().any(char::is_control)
        || parsed.authority().is_some_and(|a| a.as_str().contains('@'))
    {
        return Err("Only HTTP(S) URLs without embedded credentials are supported".into());
    }
    Ok(())
}
