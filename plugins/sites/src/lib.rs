//! Browser-based visual feedback plugin; all tmux interaction is behind SitesHost.
mod browser;
pub mod host;
pub mod models;
mod routes;
mod state;
use axum::Router;
pub use state::{SitesConfig, SitesState};
use std::sync::Arc;
pub fn init(
    config: SitesConfig,
    host: Arc<dyn host::SitesHost>,
) -> anyhow::Result<Arc<SitesState>> {
    state::SitesState::new(config, host)
}
pub fn register_routes(app: Router, state: Arc<SitesState>) -> Router {
    app.merge(routes::router(state))
}
pub async fn spawn_workers(state: &Arc<SitesState>) {
    state::spawn_workers(state);
}
pub async fn shutdown(state: &Arc<SitesState>) {
    state.shutdown().await;
}
#[cfg(test)]
mod tests;
