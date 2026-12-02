//! Managed Sites host boundary: immutable physical pane identities and bounded
//! delivery. Browser targets never choose a shell or a later active session.
use crate::{
    agents::{
        model::{AgentTask, AgentTaskState},
        runtime::RuntimePane,
    },
    AppState,
};
use async_trait::async_trait;
use axum::{
    body::{to_bytes, Body},
    extract::{FromRequestParts, Request, State, WebSocketUpgrade},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use forge_sites::host::{Delivery, PaneOrigin, SitesHost};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    time::Duration,
};
use tokio::{process::Command, sync::Mutex};

#[derive(Clone)]
struct Correlation {
    origin: PaneOrigin,
    baseline: BTreeSet<String>,
    sent_ms: i64,
    observed: Option<String>,
}
pub struct SitesHostAdapter {
    state: AppState,
    deliveries: Mutex<BTreeMap<String, Correlation>>,
    gate: Mutex<()>,
}
impl SitesHostAdapter {
    pub fn new(state: AppState) -> Self {
        Self {
            state,
            deliveries: Mutex::new(BTreeMap::new()),
            gate: Mutex::new(()),
        }
    }
    async fn inventory(&self) -> Result<Vec<RuntimePane>, String> {
        let cfg = self.state.agents.config().await;
        self.state
            .agent_runtime
            .probe(&cfg)
            .await
            .map(|i| i.panes)
            .map_err(|e| e.to_string())
    }
    async fn origin(&self, session: &str, pane: &str) -> Result<PaneOrigin, String> {
        self.inventory()
            .await?
            .into_iter()
            .filter(|p| p.tmux_session == session && p.pane_id == pane)
            .find_map(origin_for)
            .ok_or_else(|| {
                "Панель агента отсутствует или её процесс нельзя однозначно подтвердить".into()
            })
    }
    async fn tasks(&self) -> Vec<AgentTask> {
        let bindings = self.state.agent_runtime.bindings().await;
        let mut tasks = self
            .state
            .agents
            .runtime_tasks(crate::agents::store::now_ms() - 24 * 3600_000)
            .await;
        for task in &mut tasks {
            task.bindings = bindings
                .iter()
                .filter(|b| b.session_id == task.session_id)
                .cloned()
                .collect();
        }
        tasks
    }
}
fn origin_for(p: RuntimePane) -> Option<PaneOrigin> {
    if p.candidates.len() != 1 {
        return None;
    }
    let a = &p.candidates[0];
    let start = p.process_started_at?;
    let astart = a.process_started_at?;
    Some(PaneOrigin {
        session: p.tmux_session,
        pane_id: p.pane_id,
        pane_pid: p.pid,
        label: format!("{:?} · PID {}", a.provider, a.pid),
        server: None,
        fingerprint: format!("{}:{}:{}", start, a.pid, astart),
    })
}
fn matches_task(t: &AgentTask, o: &PaneOrigin) -> bool {
    t.bindings.iter().any(|b| {
        b.process_started_at
            == o.fingerprint
                .split(':')
                .nth(2)
                .and_then(|s| s.parse::<u64>().ok())
            && b.tmux_session == o.session
            && b.pane_id == o.pane_id
            && o.fingerprint
                .split(':')
                .nth(1)
                .and_then(|s| s.parse::<u32>().ok())
                == Some(b.pid)
    })
}
fn same_origin(a: &PaneOrigin, b: &PaneOrigin) -> bool {
    a.session == b.session
        && a.pane_id == b.pane_id
        && a.pane_pid == b.pane_pid
        && a.fingerprint == b.fingerprint
}
fn blocked(reason: impl Into<String>) -> Delivery {
    Delivery {
        sent: false,
        reason: Some(reason.into()),
        task_id: None,
    }
}
#[async_trait]
impl SitesHost for SitesHostAdapter {
    async fn panes(&self, session: &str, server: Option<&str>) -> Result<Vec<PaneOrigin>, String> {
        if server.is_some_and(|s| !s.is_empty() && s != "local") {
            return Err("Выберите исходный сервер через маршрутизацию FORGE".into());
        }
        Ok(self
            .inventory()
            .await?
            .into_iter()
            .filter(|p| p.tmux_session == session)
            .filter_map(origin_for)
            .collect())
    }
    async fn deliver(&self, origin: &PaneOrigin, message: &str) -> Result<Delivery, String> {
        let _gate = self.gate.lock().await;
        if message.is_empty()
            || message.len() > 128 * 1024
            || message
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Ok(blocked("Недопустимый размер сообщения"));
        }
        if origin
            .server
            .as_deref()
            .is_some_and(|s| !s.is_empty() && s != "local")
        {
            return Ok(blocked("Исходная панель находится на другом сервере"));
        }
        let actual = match self.origin(&origin.session, &origin.pane_id).await {
            Ok(a) => a,
            Err(e) => return Ok(blocked(e)),
        };
        if !same_origin(origin, &actual) {
            return Ok(blocked("Процесс исходной панели изменился"));
        }
        let tasks = self.tasks().await;
        if tasks
            .iter()
            .any(|t| matches_task(t, origin) && t.state == AgentTaskState::Working)
        {
            return Ok(blocked(
                "Агент работает. Отправьте сохранённое задание после завершения",
            ));
        }
        let tmux = Tmux::default();
        let before = match tmux.screen(origin).await {
            Ok(s) => s,
            Err(e) => return Ok(blocked(e)),
        };
        if !before.ready() {
            return Ok(blocked(
                "Ввод агента занят, непуст или недоступен. Задание сохранено",
            ));
        }
        let buffer = format!("forge-sites-{}", uuid::Uuid::new_v4());
        tmux.load(&buffer, message).await?;
        let result = async {
            let fresh = self.origin(&origin.session, &origin.pane_id).await?;
            if !same_origin(origin, &fresh) {
                return Ok(blocked("Исходная панель изменилась перед отправкой"));
            }
            let after = tmux.screen(origin).await?;
            if after != before || !after.ready() {
                return Ok(blocked(
                    "Ввод изменился перед отправкой. Повторите после освобождения панели",
                ));
            }
            // Anchor before terminal IO: the agent may start before the final
            // send-keys subprocess returns, and native journals may round to seconds.
            let sent_ms = crate::agents::store::now_ms();
            tmux.command(&[
                "paste-buffer",
                "-r",
                "-d",
                "-p",
                "-b",
                &buffer,
                "-t",
                &origin.pane_id,
            ])
            .await?;
            tmux.command(&["send-keys", "-t", &origin.pane_id, "Enter"])
                .await?;
            let id = uuid::Uuid::new_v4().to_string();
            let mut deliveries = self.deliveries.lock().await;
            while deliveries.len() >= 512 {
                if let Some(key) = deliveries.keys().next().cloned() {
                    deliveries.remove(&key);
                } else {
                    break;
                }
            }
            deliveries.insert(
                id.clone(),
                Correlation {
                    origin: origin.clone(),
                    baseline: tasks.into_iter().map(|t| t.id).collect(),
                    sent_ms,
                    observed: None,
                },
            );
            Ok(Delivery {
                sent: true,
                reason: None,
                task_id: Some(id),
            })
        }
        .await;
        let _ = tmux.command(&["delete-buffer", "-b", &buffer]).await;
        result
    }
    async fn completed(&self, origin: &PaneOrigin, task_id: &str) -> Result<bool, String> {
        let Some(mut c) = self.deliveries.lock().await.get(task_id).cloned() else {
            return Ok(false);
        };
        if !same_origin(&c.origin, origin) {
            return Ok(false);
        }
        let tasks = self.tasks().await;
        if c.observed.is_none() {
            c.observed = correlated_task_id(&c, &tasks);
            if c.observed.is_some() {
                self.deliveries
                    .lock()
                    .await
                    .insert(task_id.to_owned(), c.clone());
            }
        }
        Ok(correlated_completed(&c, &tasks))
    }
}

/// Native task timestamps may be second precision. Restrict to the send UTC
/// second, excluding every pre-send task ID and requiring exact process binding.
fn correlated_task_id(c: &Correlation, tasks: &[AgentTask]) -> Option<String> {
    let earliest = c.sent_ms.div_euclid(1000) * 1000;
    tasks
        .iter()
        .filter(|t| {
            matches_task(t, &c.origin) && !c.baseline.contains(&t.id) && t.started_at_ms >= earliest
        })
        .min_by_key(|t| t.started_at_ms)
        .map(|t| t.id.clone())
}
fn correlated_completed(c: &Correlation, tasks: &[AgentTask]) -> bool {
    c.observed
        .as_ref()
        .and_then(|id| tasks.iter().find(|t| &t.id == id))
        .is_some_and(|t| {
            matches_task(t, &c.origin)
                && t.completed == Some(true)
                && t.ended_at_ms.is_some()
                && t.state == AgentTaskState::Ended
        })
}

#[derive(Default)]
struct Tmux {
    socket: Option<String>,
}
impl Tmux {
    fn process(&self) -> Command {
        let mut c = Command::new("tmux");
        if let Some(s) = &self.socket {
            c.args(["-S", s, "-f", "/dev/null"]);
        }
        c.kill_on_drop(true);
        c
    }
    async fn command(&self, args: &[&str]) -> Result<String, String> {
        let output =
            tokio::time::timeout(Duration::from_secs(3), self.process().args(args).output())
                .await
                .map_err(|_| "tmux timeout".to_string())?
                .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err("tmux command unavailable".into());
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }
    async fn load(&self, name: &str, message: &str) -> Result<(), String> {
        use tokio::io::AsyncWriteExt;
        let mut child = self
            .process()
            .args(["load-buffer", "-b", name, "-"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut stdin = child.stdin.take().ok_or("tmux stdin unavailable")?;
        stdin
            .write_all(message.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        drop(stdin);
        let status = tokio::time::timeout(Duration::from_secs(3), child.wait())
            .await
            .map_err(|_| "tmux load timeout")?
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("tmux buffer unavailable".into())
        }
    }
    async fn screen(&self, origin: &PaneOrigin) -> Result<Screen, String> {
        let fmt="#{pane_id}|#{pane_pid}|#{cursor_x}|#{cursor_y}|#{pane_in_mode}|#{pane_dead}|#{cursor_flag}";
        let metadata = self
            .command(&["display-message", "-p", "-t", &origin.pane_id, fmt])
            .await?;
        let raw = self
            .command(&["capture-pane", "-p", "-e", "-t", &origin.pane_id])
            .await?;
        let after = self
            .command(&["display-message", "-p", "-t", &origin.pane_id, fmt])
            .await?;
        if metadata != after {
            return Err("Панель меняется".into());
        }
        let f: Vec<_> = metadata.trim().split('|').collect();
        if f.len() != 7
            || f[0] != origin.pane_id
            || f[1].parse::<u32>().ok() != Some(origin.pane_pid)
        {
            return Err("Идентификатор панели изменился".into());
        }
        Ok(Screen {
            x: f[2].parse().map_err(|_| "cursor")?,
            y: f[3].parse().map_err(|_| "cursor")?,
            in_mode: f[4] != "0",
            dead: f[5] != "0",
            cursor: f[6] == "1",
            raw,
        })
    }
}
#[derive(PartialEq, Debug)]
struct Screen {
    x: usize,
    y: usize,
    in_mode: bool,
    dead: bool,
    cursor: bool,
    raw: String,
}
fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.next() == Some('[') {
                for k in chars.by_ref() {
                    if ('@'..='~').contains(&k) {
                        break;
                    }
                }
            }
        } else {
            out.push(c)
        }
    }
    out
}
// Inspect SGR per visible character: a dim prompt must not make a typed
// suffix look like a placeholder. Skip RGB/palette arguments as data.
fn dim_placeholder(raw: &str) -> bool {
    let mut chars = raw.chars().peekable();
    let mut dim = false;
    let mut col = 0;
    let mut found = false;
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            let mut params = String::new();
            let mut end = ' ';
            for k in chars.by_ref() {
                if ('@'..='~').contains(&k) {
                    end = k;
                    break;
                } else {
                    params.push(k)
                }
            }
            if end == 'm' {
                let values: Vec<u16> = params.split(';').map(|s| s.parse().unwrap_or(0)).collect();
                let mut i = 0;
                while i < values.len() {
                    match values[i] {
                        0 | 22 => dim = false,
                        2 => dim = true,
                        38 | 48 | 58 => {
                            if values.get(i + 1) == Some(&2) {
                                i += 4
                            } else if values.get(i + 1) == Some(&5) {
                                i += 2
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
            continue;
        }
        if col >= 2 && !c.is_whitespace() {
            if !dim {
                return false;
            }
            found = true;
        }
        col += 1;
    }
    found
}
impl Screen {
    fn ready(&self) -> bool {
        if self.in_mode || self.dead || !self.cursor || self.x > 4 {
            return false;
        }
        let Some(raw) = self.raw.lines().nth(self.y) else {
            return false;
        };
        let line = strip_ansi(raw);
        let t = line.trim();
        // Native empty composer. The independently verified controlling agent
        // identity is required before this screen test is ever used.
        if let Some(next) = self
            .raw
            .lines()
            .skip(self.y + 1)
            .map(strip_ansi)
            .find(|l| !l.trim().is_empty())
        {
            let f = next.trim().to_ascii_lowercase();
            let footer = f.starts_with('─')
                || f.starts_with('━')
                || f.starts_with('╰')
                || f.starts_with('?')
                || f.starts_with("weekly ")
                || f.starts_with("week ")
                || f.starts_with("ctrl+")
                || f.starts_with("shift+")
                || f.starts_with("context ")
                || f.starts_with("model ")
                || f.starts_with("gpt-")
                || f.starts_with("claude ")
                || f.contains("for shortcuts");
            if !footer {
                return false;
            }
        }
        if matches!(t, "›" | "❯") {
            return self.x == 2;
        }
        if self.x == 2 && (t.starts_with("› ") || t.starts_with("❯ ")) {
            let suffix = t
                .strip_prefix("› ")
                .or_else(|| t.strip_prefix("❯ "))
                .unwrap_or("")
                .trim();
            return dim_placeholder(raw)
                && (suffix.starts_with("Ask Codex ") || suffix.starts_with("Try "));
        }
        false
    }
}

/// Forward only plugin routes to the selected upstream server. It runs inside
/// the ordinary host authentication/CSRF layers; site content has no API access.
pub async fn proxy(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    let query = match axum::extract::Query::<HashMap<String, String>>::try_from_uri(request.uri()) {
        Ok(q) => q.0,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid query").into_response(),
    };
    let Some(server_id) = crate::extract_server_id(&query) else {
        return next.run(request).await;
    };
    if !state.remote_mode {
        return (StatusCode::BAD_REQUEST, "remote mode disabled").into_response();
    }
    let server = {
        let store = state.remotes.read().await;
        crate::remote_proxy::resolve_server(&store, &server_id)
    };
    let server = match server {
        Ok(s) => s,
        Err(e) => return e.into_response().into_response(),
    };
    let path = request.uri().path().to_owned();
    let mut clean = query;
    clean.remove("server");
    clean.remove("token");
    let upstream_query = crate::rebuild_query_without_server(&clean);
    if path.starts_with("/ws/sites/") {
        let (mut parts, _) = request.into_parts();
        return match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
            Ok(ws) => ws.on_upgrade(move |socket| async move {
                let _ =
                    crate::remote_proxy::proxy_websocket(&server, &path, &upstream_query, socket)
                        .await;
            }),
            Err(e) => e.into_response(),
        };
    }
    let method = request.method().clone();
    let content_type = request
        .headers()
        .get("content-type")
        .and_then(|h| h.to_str().ok())
        .map(str::to_owned);
    let body = match to_bytes(
        std::mem::replace(request.body_mut(), Body::empty()),
        2 * 1024 * 1024,
    )
    .await
    {
        Ok(b) => b,
        Err(_) => return (StatusCode::PAYLOAD_TOO_LARGE, "request too large").into_response(),
    };
    match crate::remote_proxy::proxy_request(
        &server,
        &state.http,
        method,
        &path,
        &upstream_query,
        content_type.as_deref(),
        Some(body),
    )
    .await
    {
        Ok((status, headers, bytes)) => {
            let mut response = Response::new(Body::from(bytes));
            *response.status_mut() = status;
            *response.headers_mut() = headers;
            response
        }
        Err(e) => e.into_response().into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn screen(raw: &str) -> Screen {
        Screen {
            x: 2,
            y: 0,
            in_mode: false,
            dead: false,
            cursor: true,
            raw: raw.into(),
        }
    }
    #[test]
    fn empty_native_composer_only_and_multiline_drafts_are_protected() {
        assert!(screen("❯ \n──────────\nmodel footer").ready());
        assert!(screen("› \nweekly 90% left").ready());
        assert!(screen("› \x1b[2mAsk Codex to do anything\x1b[0m\nweekly left").ready());
        for draft in [
            "❯ actual draft",
            "› Ask Codex to do anything",
            "❯ \na multiline draft\n────────",
            "",
            "$ ",
            "> ",
        ] {
            assert!(!screen(draft).ready(), "{draft:?}");
        }
        assert!(!screen("\x1b[2m› \x1b[22mTry actual user draft").ready());
        assert!(!screen("› \x1b[38;2;2;100;100mAsk Codex actual draft").ready());
        let mut s = screen("❯ ");
        s.in_mode = true;
        assert!(!s.ready());
        s.in_mode = false;
        s.dead = true;
        assert!(!s.ready());
        s.dead = false;
        s.x = 8;
        assert!(!s.ready());
    }
    #[test]
    fn identity_checks_do_not_accept_pid_reuse_or_other_sessions() {
        let base = PaneOrigin {
            session: "one".into(),
            pane_id: "%1".into(),
            pane_pid: 10,
            label: "Codex".into(),
            server: None,
            fingerprint: "100:20:200".into(),
        };
        assert!(same_origin(&base, &base));
        for change in ["session", "pane", "pid", "start"] {
            let mut b = base.clone();
            match change {
                "session" => b.session = "two".into(),
                "pane" => b.pane_id = "%2".into(),
                "pid" => b.pane_pid = 11,
                _ => b.fingerprint = "100:20:201".into(),
            };
            assert!(!same_origin(&base, &b));
        }
    }
    #[tokio::test]
    async fn private_tmux_buffer_keeps_multiline_text_and_only_one_submit() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("tmux.sock");
        let tmux = Tmux {
            socket: Some(socket.to_string_lossy().into()),
        };
        let out = dir.path().join("input.json");
        let script = dir.path().join("fixture.py");
        std::fs::write(
            &script,
            r#"import json,sys,tty,termios
old=termios.tcgetattr(0)
try:
 tty.setraw(0)
 data=b''
 while True:
  c=sys.stdin.buffer.read(1)
  if not c: break
  data+=c
  if c==b'\r': break
 with open(sys.argv[1],'w') as f: json.dump(data.decode('utf-8'),f)
finally: termios.tcsetattr(0,termios.TCSADRAIN,old)
"#,
        )
        .unwrap();
        let shell = format!("python3 '{}' '{}'", script.display(), out.display());
        tmux.command(&["new-session", "-d", "-s", "sites-private", &shell])
            .await
            .unwrap();
        let result = async {
            let pane = tmux
                .command(&["display-message", "-p", "-t", "sites-private", "#{pane_id}"])
                .await
                .unwrap()
                .trim()
                .to_owned();
            let other_out = dir.path().join("other.json");
            let other_shell = format!("python3 '{}' '{}'", script.display(), other_out.display());
            let other = tmux
                .command(&[
                    "split-window",
                    "-d",
                    "-P",
                    "-F",
                    "#{pane_id}",
                    "-t",
                    "sites-private",
                    &other_shell,
                ])
                .await
                .unwrap()
                .trim()
                .to_owned();
            tmux.command(&["select-pane", "-t", &other]).await.unwrap();
            tokio::time::sleep(Duration::from_millis(150)).await;
            let text = "Первый элемент\nВторая строка 🧠";
            tmux.load("sites-fixture", text).await.unwrap();
            tmux.command(&[
                "paste-buffer",
                "-r",
                "-p",
                "-d",
                "-b",
                "sites-fixture",
                "-t",
                &pane,
            ])
            .await
            .unwrap();
            tmux.command(&["send-keys", "-t", &pane, "Enter"])
                .await
                .unwrap();
            for _ in 0..100 {
                if out.exists() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            let received: String =
                serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
            assert_eq!(received, format!("{text}\r"));
            assert!(
                !other_out.exists(),
                "active but unselected pane must receive nothing"
            );
        }
        .await;
        let _ = tmux.command(&["kill-server"]).await;
        result
    }
}

#[cfg(test)]
mod proxy_tests {
    use super::*;
    use axum::{routing::post, Router};
    use tower::ServiceExt;
    use wiremock::{
        matchers::{body_json, header, method, path},
        Mock, MockServer, ResponseTemplate,
    };
    #[tokio::test]
    async fn selected_server_receives_body_and_credentials_without_routing_query() {
        let upstream = MockServer::start().await;
        let payload = serde_json::json!({"session":"remote-agent","url":"http://localhost:3000"});
        Mock::given(method("POST"))
            .and(path("/api/sites/previews"))
            .and(header("Authorization", "Bearer sites-test-token"))
            .and(body_json(payload.clone()))
            .respond_with(
                ResponseTemplate::new(201).set_body_json(serde_json::json!({"id":"upstream"})),
            )
            .expect(1)
            .mount(&upstream)
            .await;
        let mut state = crate::tests::test_app_state(None);
        state.remote_mode = true;
        let server = state
            .remotes
            .write()
            .await
            .add("sites-fixture", upstream.uri(), "sites-test-token")
            .unwrap();
        let app = Router::new()
            .route(
                "/api/sites/previews",
                post(|| async { (StatusCode::IM_A_TEAPOT, "local fallback") }),
            )
            .route_layer(axum::middleware::from_fn_with_state(state, proxy));
        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri(format!(
                        "/api/sites/previews?server={}&token=downstream-secret",
                        server.id
                    ))
                    .header("Content-Type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let requests = upstream.received_requests().await.unwrap();
        assert!(requests[0].url.query().is_none());
    }
    #[tokio::test]
    async fn unknown_or_disabled_remote_never_falls_back_to_local() {
        for enabled in [false, true] {
            let mut state = crate::tests::test_app_state(None);
            state.remote_mode = enabled;
            let app = Router::new()
                .route("/api/sites/previews", post(|| async { "local" }))
                .route_layer(axum::middleware::from_fn_with_state(state, proxy));
            let response = app
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/sites/previews?server=missing")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                if enabled {
                    StatusCode::NOT_FOUND
                } else {
                    StatusCode::BAD_REQUEST
                }
            );
        }
    }
    #[tokio::test]
    async fn websocket_proxy_uses_selected_server_token_and_removes_routing_secrets() {
        use futures_util::{SinkExt, StreamExt};
        let upstream=Router::new().route("/ws/sites/fixture",axum::routing::get(|ws:WebSocketUpgrade, headers:axum::http::HeaderMap, uri:axum::http::Uri|async move{
            assert_eq!(headers.get("authorization").unwrap(),"Bearer upstream-sites-token");
            assert_eq!(uri.query(),Some("v=1"));
            ws.on_upgrade(|mut socket|async move{if let Some(Ok(message))=socket.recv().await{socket.send(message).await.unwrap();}})
        }));
        let up = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_addr = up.local_addr().unwrap();
        let up_task = tokio::spawn(async move {
            axum::serve(up, upstream).await.unwrap();
        });
        let mut state = crate::tests::test_app_state(None);
        state.remote_mode = true;
        let server = state
            .remotes
            .write()
            .await
            .add(
                "sites-ws-fixture",
                format!("http://{up_addr}"),
                "upstream-sites-token",
            )
            .unwrap();
        let app = Router::new()
            .route(
                "/ws/sites/:id",
                axum::routing::get(|| async { StatusCode::IM_A_TEAPOT }),
            )
            .route_layer(axum::middleware::from_fn_with_state(state, proxy));
        let down = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let down_addr = down.local_addr().unwrap();
        let down_task = tokio::spawn(async move {
            axum::serve(down, app).await.unwrap();
        });
        let (mut client, _) = tokio_tungstenite::connect_async(format!(
            "ws://{down_addr}/ws/sites/fixture?server={}&token=downstream-only&v=1",
            server.id
        ))
        .await
        .unwrap();
        client
            .send(tokio_tungstenite::tungstenite::Message::Text(
                "frame-check".into(),
            ))
            .await
            .unwrap();
        let reply = tokio::time::timeout(Duration::from_secs(3), client.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(reply.into_text().unwrap(), "frame-check");
        let _ = client.close(None).await;
        down_task.abort();
        up_task.abort();
    }
}

#[cfg(test)]
mod correlation_precision_tests {
    use super::*;
    use crate::agents::model::{AgentProvider, RuntimeBinding};
    fn task(id: &str, start: i64) -> AgentTask {
        AgentTask {
            id: id.into(),
            session_id: "native-session".into(),
            provider: AgentProvider::Codex,
            profile: "fixture".into(),
            native_id: "native".into(),
            parent_session_id: None,
            project: "fixture".into(),
            model: "fixture".into(),
            started_at_ms: start,
            last_activity_at_ms: start,
            ended_at_ms: Some(start + 100),
            duration_ms: Some(100),
            elapsed_ms: 100,
            state: AgentTaskState::Ended,
            completed: Some(true),
            tokens: None,
            estimated_cost_usd: None,
            reported_cost_usd: None,
            requests: 0,
            unpriced_requests: 0,
            running_commands: Default::default(),
            settled_at_ms: None,
            bindings: vec![RuntimeBinding {
                session_id: "native-session".into(),
                tmux_session: "fixture".into(),
                pane_id: "%11".into(),
                pid: 26668,
                process_started_at: Some(1793276384081),
            }],
        }
    }
    fn correlation() -> Correlation {
        Correlation {
            origin: PaneOrigin {
                session: "fixture".into(),
                pane_id: "%11".into(),
                pane_pid: 100,
                label: "Codex".into(),
                server: None,
                fingerprint: "1:26668:1793276384081".into(),
            },
            baseline: ["previous".into()].into_iter().collect(),
            sent_ms: 1793277158224,
            observed: None,
        }
    }
    #[test]
    fn second_precision_task_started_before_submit_receipt_is_correlated() {
        let mut c = correlation();
        let tasks = vec![
            task("previous", 1793277158000),
            task("new", 1793277158000),
            task("later", 1793277159000),
        ];
        assert_eq!(correlated_task_id(&c, &tasks).as_deref(), Some("new"));
        assert!(
            !correlated_completed(&c, &tasks),
            "unknown task must not report completion"
        );
        c.observed = correlated_task_id(&c, &tasks);
        assert!(correlated_completed(&c, &tasks));
    }
    #[test]
    fn baseline_before_window_and_wrong_process_bindings_are_rejected() {
        let c = correlation();
        let mut wrong_pid = task("wrong-pid", 1793277158000);
        wrong_pid.bindings[0].pid += 1;
        let mut reused_pid = task("reused-pid", 1793277158000);
        reused_pid.bindings[0].process_started_at = Some(1);
        let mut other_pane = task("other-pane", 1793277158000);
        other_pane.bindings[0].pane_id = "%12".into();
        let tasks = vec![
            task("previous", 1793277158000),
            task("old-unseen", 1793277157999),
            wrong_pid,
            reused_pid,
            other_pane,
        ];
        assert!(correlated_task_id(&c, &tasks).is_none());
        assert!(!correlated_completed(&c, &tasks));
    }
    #[test]
    fn later_epoch_is_valid_but_unfinished_or_unknown_never_completes() {
        let mut c = correlation();
        let mut t = task("later", 1793277160000);
        c.observed = correlated_task_id(&c, &[t.clone()]);
        assert_eq!(c.observed.as_deref(), Some("later"));
        assert!(correlated_completed(&c, &[t.clone()]));
        t.completed = None;
        assert!(!correlated_completed(&c, &[t.clone()]));
        t.completed = Some(true);
        t.ended_at_ms = None;
        assert!(!correlated_completed(&c, &[t.clone()]));
        t.ended_at_ms = Some(1793277170000);
        t.state = AgentTaskState::Unknown;
        assert!(!correlated_completed(&c, &[t]));
        assert!(!correlated_completed(&c, &[]));
    }
}
