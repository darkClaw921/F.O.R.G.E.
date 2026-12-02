use super::*;
use axum::extract::ws::Message;
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Path, State, WebSocketUpgrade},
    http::{Request, StatusCode},
    middleware::{from_fn_with_state, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};

pub fn router(state: Arc<NativePush>) -> Router {
    Router::new()
        .route("/api/native/push/status", get(status))
        .route("/api/native/push/config/reload", post(reload))
        .route("/api/native/push/devices", post(register))
        .route(
            "/api/native/push/devices/:id",
            axum::routing::delete(remove),
        )
        .route("/ws/native/notifications", get(socket))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(from_fn_with_state(state.clone(), paired_auth))
        .with_state(state)
}
async fn paired_auth(
    State(state): State<Arc<NativePush>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let supplied = request
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    if !state
        .pairing_token
        .as_ref()
        .filter(|s| !s.is_empty())
        .zip(supplied)
        .is_some_and(|(a, b)| store::constant_time(a, b))
    {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"error":"A paired host Bearer token is required"})),
        )
            .into_response();
    }
    next.run(request).await
}
async fn status(State(state): State<Arc<NativePush>>) -> Json<Status> {
    Json(state.status())
}
async fn reload(State(state): State<Arc<NativePush>>) -> Json<Status> {
    Json(state.reload())
}
fn failure(error: anyhow::Error) -> (StatusCode, Json<serde_json::Value>) {
    // Errors here are fixed local validation strings; never expose paths or tokens.
    let message = error.to_string();
    let code = if message.contains("mismatch") {
        StatusCode::FORBIDDEN
    } else if message == "Device not found" {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::BAD_REQUEST
    };
    (code, Json(serde_json::json!({"error":message})))
}
async fn register(
    State(state): State<Arc<NativePush>>,
    Json(value): Json<RegisterDevice>,
) -> Result<Json<Registration>, (StatusCode, Json<serde_json::Value>)> {
    let topic = state.provider.read().unwrap().config.topic.clone();
    state
        .store
        .lock()
        .unwrap()
        .register(value, &topic)
        .map(Json)
        .map_err(failure)
}
async fn remove(
    State(state): State<Arc<NativePush>>,
    Path(id): Path<String>,
    Json(value): Json<RemoveDevice>,
) -> Result<StatusCode, (StatusCode, Json<serde_json::Value>)> {
    state
        .store
        .lock()
        .unwrap()
        .remove(&id, value)
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(failure)
}
async fn socket(State(state): State<Arc<NativePush>>, upgrade: WebSocketUpgrade) -> Response {
    let mut receiver = state.events.subscribe();
    let host = state.status().host_id;
    upgrade.max_message_size(1024).on_upgrade(move|socket|async move{
        let(mut tx,mut rx)=socket.split();
        if tx.send(Message::Text(serde_json::json!({"type":"ready","hostId":host}).to_string())).await.is_err(){return;}
        loop{tokio::select!{
            event=receiver.recv()=>match event{Ok(event)=>{if tx.send(Message::Text(serde_json::json!({"type":"notification","notification":event}).to_string())).await.is_err(){break;}},Err(broadcast::error::RecvError::Lagged(_))=>continue,Err(_)=>break},
            input=rx.next()=>match input{Some(Ok(Message::Ping(bytes)))=>{if tx.send(Message::Pong(bytes)).await.is_err(){break;}},Some(Ok(Message::Close(_)))|None|Some(Err(_))=>break,_=>{}}
        }}
    }).into_response()
}
