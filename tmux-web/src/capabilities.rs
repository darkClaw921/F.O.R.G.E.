//! Native-client protocol identity and a snapshot of registered plugins.

use std::collections::BTreeMap;

use axum::{routing::get, Json, Router};
use serde::Serialize;

/// Configuration intent and actual route availability are separate: an
/// optional plugin can be requested but fail initialization.
#[derive(Clone, Copy, Debug, Serialize)]
pub(crate) struct PluginCapability {
    enabled: bool,
    available: bool,
}

impl PluginCapability {
    pub(crate) fn new(enabled: bool, available: bool) -> Self {
        Self {
            enabled,
            available: enabled && available,
        }
    }
}

/// Additive discovery contract. `api_version` versions this native-client
/// contract independently of the backend release version.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Capabilities {
    product: &'static str,
    api_version: u32,
    version: &'static str,
    remote_mode: bool,
    plugins: BTreeMap<&'static str, PluginCapability>,
}

impl Capabilities {
    pub(crate) fn new(
        remote_mode: bool,
        plugins: BTreeMap<&'static str, PluginCapability>,
    ) -> Self {
        Self {
            product: "devforge",
            api_version: 1,
            version: env!("CARGO_PKG_VERSION"),
            remote_mode,
            plugins,
        }
    }
}

/// Merge before the host authentication and CSRF layers. The immutable
/// snapshot contains no credentials, filesystem paths, or initialization errors.
pub(crate) fn router(snapshot: Capabilities) -> Router {
    Router::new().route(
        "/api/capabilities",
        get(move || {
            let snapshot = snapshot.clone();
            async move { Json(snapshot) }
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
        middleware::from_fn_with_state,
    };
    use tower::ServiceExt;

    fn snapshot() -> Capabilities {
        Capabilities::new(
            true,
            BTreeMap::from([
                ("echo", PluginCapability::new(true, true)),
                ("telegram", PluginCapability::new(false, false)),
                ("vk", PluginCapability::new(true, false)),
            ]),
        )
    }

    #[test]
    fn contract_distinguishes_disabled_failed_and_available() {
        let value = serde_json::to_value(snapshot()).unwrap();
        assert_eq!(value["product"], "devforge");
        assert_eq!(value["api_version"], 1);
        assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(value["remote_mode"], true);
        assert_eq!(
            value["plugins"]["echo"],
            serde_json::json!({"enabled":true,"available":true})
        );
        assert_eq!(
            value["plugins"]["telegram"],
            serde_json::json!({"enabled":false,"available":false})
        );
        assert_eq!(
            value["plugins"]["vk"],
            serde_json::json!({"enabled":true,"available":false})
        );
        assert_eq!(value.as_object().unwrap().len(), 5);
    }

    #[test]
    fn disabled_plugin_cannot_be_available() {
        let value = serde_json::to_value(PluginCapability::new(false, true)).unwrap();
        assert_eq!(value["available"], false);
    }

    #[tokio::test]
    async fn remote_discovery_requires_bearer() {
        let app = router(snapshot()).layer(from_fn_with_state(
            crate::auth::AuthState::new(Some("native-test-token".into())),
            crate::auth::bearer_auth,
        ));
        for authorization in [
            None,
            Some("Bearer incorrect"),
            Some("Bearer native-test-token"),
        ] {
            let mut request = Request::builder().uri("/api/capabilities");
            if let Some(value) = authorization {
                request = request.header("Authorization", value);
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            if authorization == Some("Bearer native-test-token") {
                assert_eq!(response.status(), StatusCode::OK);
                assert_eq!(response.headers()["content-type"], "application/json");
                let body = axum::body::to_bytes(response.into_body(), 8192)
                    .await
                    .unwrap();
                let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(value["product"], "devforge");
            } else {
                assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            }
        }
    }

    #[tokio::test]
    async fn localhost_discovery_preserves_legacy_access() {
        let response = router(snapshot())
            .oneshot(
                Request::builder()
                    .uri("/api/capabilities")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
