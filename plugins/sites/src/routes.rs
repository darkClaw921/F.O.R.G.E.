//! Authenticated host router additions; requests expose typed actions, never raw CDP.
use crate::{models::OpenPreview, state::SitesState};
use axum::{
    extract::{
        ws::{Message, WebSocket},
        Path, Query, State, WebSocketUpgrade,
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Arc};
type ApiResult = Result<Json<Value>, (StatusCode, Json<Value>)>;
fn error(e: impl std::fmt::Display) -> (StatusCode, Json<Value>) {
    let message = e.to_string();
    let status = if message.contains("not found") {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::BAD_REQUEST
    };
    (status, Json(json!({"error":message})))
}
pub fn router(state: Arc<SitesState>) -> Router {
    Router::new()
        .route(
            "/api/sites/status",
            get(|| async { Json(json!({"enabled":true})) }),
        )
        .route("/api/sites/history", get(history))
        .route("/api/sites/panes", get(panes))
        .route("/api/sites/previews", get(list).post(open))
        .route("/api/sites/previews/:id", get(one).delete(close))
        .route("/api/sites/previews/:id/action", post(action))
        .route("/api/sites/previews/:id/send", post(send))
        .route("/ws/sites/:id", get(ws))
        .with_state(state)
}
async fn panes(
    State(s): State<Arc<SitesState>>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult {
    let panes = s
        .host
        .panes(
            q.get("session").map(String::as_str).unwrap_or(""),
            q.get("server").map(String::as_str),
        )
        .await
        .map_err(error)?;
    Ok(Json(json!(panes)))
}
async fn list(State(s): State<Arc<SitesState>>) -> ApiResult {
    let lives = s
        .previews
        .read()
        .await
        .values()
        .cloned()
        .collect::<Vec<_>>();
    let mut data = vec![];
    for live in lives {
        data.push(live.data.lock().await.clone());
    }
    Ok(Json(json!(data)))
}
async fn open(
    State(s): State<Arc<SitesState>>,
    Json(req): Json<OpenPreview>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if req.pane_id.is_none() {
        let panes = s
            .host
            .panes(&req.session, req.server.as_deref())
            .await
            .map_err(error)?;
        if panes.len() != 1 {
            return Err((
                StatusCode::CONFLICT,
                Json(json!({"error":"Choose an origin pane","panes":panes})),
            ));
        }
    }
    let data = s.open(req).await.map_err(error)?;
    Ok(Json(json!(data)))
}
async fn one(State(s): State<Arc<SitesState>>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(json!(s
        .get(&id)
        .await
        .map_err(error)?
        .data
        .lock()
        .await
        .clone())))
}
async fn close(
    State(s): State<Arc<SitesState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    s.close(&id).await.map_err(error)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn action(
    State(s): State<Arc<SitesState>>,
    Path(id): Path<String>,
    Json(action): Json<Value>,
) -> ApiResult {
    Ok(Json(s.action(&id, action).await.map_err(error)?))
}
#[derive(Deserialize)]
struct SendRequest {
    comment: String,
    #[serde(default)]
    batch_id: Option<String>,
}
async fn send(
    State(s): State<Arc<SitesState>>,
    Path(id): Path<String>,
    Json(req): Json<SendRequest>,
) -> ApiResult {
    Ok(Json(json!(s
        .send_batch(&id, req.comment, req.batch_id)
        .await
        .map_err(error)?)))
}
async fn ws(
    State(s): State<Arc<SitesState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if let Some(origin) = headers.get("origin") {
        let allowed = origin
            .to_str()
            .ok()
            .and_then(|s| s.parse::<axum::http::Uri>().ok())
            .is_some_and(|uri| {
                matches!(uri.scheme_str(), Some("http" | "https"))
                    && uri.authority().map(|a| a.as_str())
                        == headers.get("host").and_then(|h| h.to_str().ok())
            });
        if !allowed {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    if s.get(&id).await.is_err() {
        return StatusCode::NOT_FOUND.into_response();
    }
    upgrade
        .max_message_size(128 * 1024)
        .max_frame_size(128 * 1024)
        .on_upgrade(move |socket| socket_loop(s, id, socket))
        .into_response()
}
async fn socket_loop(s: Arc<SitesState>, id: String, socket: WebSocket) {
    let Ok(live) = s.get(&id).await else {
        return;
    };
    let mut events = live.events.subscribe();
    let (mut tx, mut rx) = socket.split();
    let initial = json!({"type":"state","preview":live.data.lock().await.clone()});
    if tx.send(Message::Text(initial.to_string())).await.is_err() {
        return;
    }
    let metrics = live
        .session
        .call("Page.getLayoutMetrics", json!({}))
        .await
        .unwrap_or_default();
    if let Ok(frame) = live
        .session
        .call(
            "Page.captureScreenshot",
            json!({"format":"jpeg","quality":70,"fromSurface":true,"captureBeyondViewport":false}),
        )
        .await
    {
        let data = json!({"type":"frame","data":frame["data"],"width":metrics["cssLayoutViewport"]["clientWidth"].as_u64().unwrap_or(1280),"height":metrics["cssLayoutViewport"]["clientHeight"].as_u64().unwrap_or(800)});
        if tx.send(Message::Text(data.to_string())).await.is_err() {
            return;
        }
    }
    loop {
        tokio::select! {_=s.cancel.cancelled()=>break,_=live.cancel.cancelled()=>break,event=events.recv()=>{match event{Ok(value)=>if tx.send(Message::Text(value.to_string())).await.is_err(){break;},Err(tokio::sync::broadcast::error::RecvError::Lagged(_))=>continue,Err(_)=>break}},input=rx.next()=>{match input{Some(Ok(Message::Text(text)))=>{let result=match serde_json::from_str(&text){Ok(action)=>s.action(&id,action).await,Err(e)=>Err(e.into())};if let Err(e)=result{if tx.send(Message::Text(json!({"type":"error","message":e.to_string()}).to_string())).await.is_err(){break;}}},Some(Ok(Message::Close(_)))|None|Some(Err(_))=>break,_=>{}}}}
    }
    drop(events);
    if live.events.receiver_count() == 0 {
        live.data.lock().await.visible = false;
        let _ = live.session.call("Page.stopScreencast", json!({})).await;
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
            let _operation = live.operation.lock().await;
            let data = live.data.lock().await;
            let allowed = idle_close_allowed(
                data.visible,
                live.events.receiver_count(),
                !data.changes.is_empty(),
                *live.draft_dirty.lock().await,
            );
            drop(data);
            if allowed {
                let _ = s.close(&id).await;
            }
        });
    }
}

async fn history(State(s): State<Arc<SitesState>>) -> ApiResult {
    let mut result = vec![];
    if let Ok(mut files) = tokio::fs::read_dir(s.config.data_dir.join("history")).await {
        while let Ok(Some(file)) = files.next_entry().await {
            if result.len() >= 100 {
                break;
            }
            let Ok(meta) = file.metadata().await else {
                continue;
            };
            if !meta.is_file()
                || meta.len() > 4 * 1024 * 1024
                || file.path().extension().and_then(|s| s.to_str()) != Some("json")
            {
                continue;
            }
            if let Ok(bytes) = tokio::fs::read(file.path()).await {
                if let Ok(preview) = serde_json::from_slice::<crate::models::Preview>(&bytes) {
                    result.push(preview);
                }
            }
        }
    }
    Ok(Json(json!(result)))
}

/// An inactive preview may expire only when no user work or connected viewer remains.
fn idle_close_allowed(
    visible: bool,
    receivers: usize,
    has_changes: bool,
    draft_dirty: bool,
) -> bool {
    !visible && receivers == 0 && !has_changes && !draft_dirty
}

#[cfg(test)]
mod idle_tests {
    use super::idle_close_allowed;

    #[test]
    fn only_clean_hidden_disconnected_previews_may_expire() {
        assert!(idle_close_allowed(false, 0, false, false));
        for visible in [false, true] {
            for receivers in [0, 1, 2] {
                assert!(
                    !idle_close_allowed(visible, receivers, true, false),
                    "unsent changes must survive"
                );
                assert!(
                    !idle_close_allowed(visible, receivers, false, true),
                    "a composing comment must survive"
                );
                assert!(
                    !idle_close_allowed(visible, receivers, true, true),
                    "both kinds of drafts must survive"
                );
            }
        }
        assert!(!idle_close_allowed(true, 0, false, false));
        assert!(!idle_close_allowed(false, 1, false, false));
    }
}
