//! Isolated browser acceptance: no user pages, profiles or tmux input.
use super::*;
use crate::{
    host::{Delivery, PaneOrigin, SitesHost},
    models::OpenPreview,
};
use async_trait::async_trait;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
struct Host {
    sent: std::sync::Mutex<Vec<String>>,
    allow: AtomicBool,
    done: AtomicBool,
}
#[async_trait]
impl SitesHost for Host {
    async fn panes(&self, _: &str, _: Option<&str>) -> Result<Vec<PaneOrigin>, String> {
        Ok(vec![PaneOrigin {
            session: "fixture".into(),
            pane_id: "%987".into(),
            pane_pid: 987,
            label: "Fixture".into(),
            server: None,
            fingerprint: "fixture-root".into(),
        }])
    }
    async fn deliver(&self, origin: &PaneOrigin, message: &str) -> Result<Delivery, String> {
        assert_eq!(origin.pane_id, "%987");
        if !self.allow.load(Ordering::SeqCst) {
            return Ok(Delivery {
                sent: false,
                reason: Some("User draft present".into()),
                task_id: None,
            });
        }
        self.sent.lock().unwrap().push(message.into());
        Ok(Delivery {
            sent: true,
            reason: None,
            task_id: Some("correlated-fixture-task".into()),
        })
    }
    async fn completed(&self, _: &PaneOrigin, task: &str) -> Result<bool, String> {
        assert_eq!(task, "correlated-fixture-task");
        Ok(self.done.load(Ordering::SeqCst))
    }
}
#[test]
fn unsafe_navigation_is_rejected() {
    for url in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "chrome://settings",
        "https://user:pass@example.org/",
        "data:text/html,x",
    ] {
        assert!(crate::models::validate_url(url).is_err(), "{url}");
    }
    assert!(crate::models::validate_url("http://127.0.0.1:5123/path?q=1").is_ok());
}
#[tokio::test]
async fn missing_preview_is_explicit_and_does_not_launch_browser() {
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(Host {
        sent: Default::default(),
        allow: AtomicBool::new(true),
        done: AtomicBool::new(false),
    });
    let s = init(
        SitesConfig {
            data_dir: dir.path().into(),
            ..SitesConfig::default()
        },
        host,
    )
    .unwrap();
    assert!(s.get("missing").await.is_err());
    assert!(s.action("missing", json!({"type":"reload"})).await.is_err());
    assert!(!dir.path().join("browser-profile").exists());
    shutdown(&s).await;
}
#[tokio::test]
async fn actual_chromium_visual_feedback_round_trip() {
    let binary = forge_cdp::launch::find_chrome()
        .expect("Install Chrome or set FORGE_CHROME for the browser acceptance gate");
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(Host {
        sent: Default::default(),
        allow: AtomicBool::new(false),
        done: AtomicBool::new(false),
    });
    let s = init(
        SitesConfig {
            data_dir: dir.path().join("sites"),
            chrome_binary: Some(binary),
            ..SitesConfig::default()
        },
        host.clone(),
    )
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let app=axum::Router::new().route("/",axum::routing::get(||async{axum::response::Html(r#"<!doctype html><title>Fixture site</title><style>body{margin:0}#one,#two{display:block;width:150px;height:50px}#box{display:flex;width:600px;height:120px}input{background:red;width:300px}</style><main><div id='box'><button id='one'>First</button><button id='two'>Second</button></div><section id='secretparent'><textarea>DO_NOT_SEND_SECRET</textarea><div contenteditable>PRIVATE_EDITABLE</div></section><article id='qa-card-one' style='position:absolute;left:400px;top:240px;width:180px;height:40px'>Карточка А</article><span id='credit-card-number' style='position:absolute;left:400px;top:300px;width:250px;height:30px'>PAYMENT_SPAN_SECRET</span><input name='card_number' value='PAYMENT_INPUT_SECRET' style='position:absolute;left:400px;top:350px'><h1 id='qa-responsive' style='position:absolute;left:0;top:500px;width:min(760px,100vw);margin:0;font:32px/40px Arial'>Responsive title wraps at mobile viewport</h1></main>"#)}));
        axum::serve(listener, app).await.unwrap();
    });
    let p = s
        .open(OpenPreview {
            url: format!("http://{addr}/"),
            session: "fixture".into(),
            pane_id: None,
            server: None,
        })
        .await
        .unwrap();
    let live = s.get(&p.id).await.unwrap();
    // open already started the stream; viewers may repeat visibility on connect/reconnect.
    for visible in [true, true, false, false, true, true] {
        s.action(&p.id, json!({"type":"visible","visible":visible}))
            .await
            .unwrap();
    }

    let ready = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let r = live
                .session
                .call(
                    "Runtime.evaluate",
                    json!({"expression":"!!document.getElementById('one')","returnByValue":true}),
                )
                .await
                .unwrap();
            if r["result"]["value"] == true {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(ready.is_ok());
    live.session.call("Runtime.evaluate", json!({"expression":"document.getElementById('one').addEventListener('mousedown', event => { globalThis.__forgeMouseModifiers = {alt: event.altKey, ctrl: event.ctrlKey, meta: event.metaKey, shift: event.shiftKey}; });","returnByValue":true})).await.unwrap();
    for (modifiers, expected) in [
        (
            Some(14),
            json!({"alt":false,"ctrl":true,"meta":true,"shift":true}),
        ),
        (
            None,
            json!({"alt":false,"ctrl":false,"meta":false,"shift":false}),
        ),
        (
            Some(255),
            json!({"alt":true,"ctrl":true,"meta":true,"shift":true}),
        ),
    ] {
        let mut mouse =
            json!({"type":"mouse","event":"mousePressed","button":"left","x":40,"y":20});
        if let Some(modifiers) = modifiers {
            mouse["modifiers"] = json!(modifiers);
        }
        s.action(&p.id, mouse.clone()).await.unwrap();
        mouse["event"] = json!("mouseReleased");
        s.action(&p.id, mouse).await.unwrap();
        let observed = live
            .session
            .call(
                "Runtime.evaluate",
                json!({"expression":"globalThis.__forgeMouseModifiers","returnByValue":true}),
            )
            .await
            .unwrap();
        assert_eq!(observed["result"]["value"], expected);
    }
    let wide = s
        .action(&p.id, json!({"type":"select","x":20,"y":510}))
        .await
        .unwrap();
    assert_eq!(wide["selected"]["selector"], "#qa-responsive");
    assert_eq!(wide["selected"]["rect"]["width"], 760.0);
    assert_eq!(wide["selected"]["rect"]["height"], 40.0);
    let edited = s
        .action(
            &p.id,
            json!({"type":"edit","property":"color","value":"#123456"}),
        )
        .await
        .unwrap();
    let mut resized_events = live.events.subscribe();
    let narrow = s
        .action(&p.id, json!({"type":"viewport","width":390,"height":844}))
        .await
        .unwrap();
    let actual = live.session.call("Runtime.evaluate", json!({"expression":"document.getElementById('qa-responsive').getBoundingClientRect().toJSON()","returnByValue":true})).await.unwrap();
    for dimension in ["width", "height"] {
        assert_eq!(
            narrow["selected"]["rect"][dimension], actual["result"]["value"][dimension],
            "selection {dimension} must follow responsive layout"
        );
    }
    assert_eq!(narrow["selected"]["styles"]["width"], "390px");
    assert_eq!(narrow["changes"], edited["changes"]);
    let state_event = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if let Ok(event) = resized_events.recv().await {
                if event["type"] == "state" {
                    break event;
                }
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(state_event["preview"]["selected"], narrow["selected"]);
    let restored = s
        .action(&p.id, json!({"type":"viewport","width":1280,"height":800}))
        .await
        .unwrap();
    assert_eq!(restored["selected"]["rect"]["width"], 760.0);
    assert_eq!(restored["selected"]["rect"]["height"], 40.0);
    s.action(&p.id, json!({"type":"reset"})).await.unwrap();
    let card = s
        .action(&p.id, json!({"type":"select","x":420,"y":250}))
        .await
        .unwrap();
    assert!(card["selected"]["text"]
        .as_str()
        .unwrap()
        .contains("Карточка А"));
    let card = s
        .action(
            &p.id,
            json!({"type":"edit","property":"text","value":"Карточка Б"}),
        )
        .await
        .unwrap();
    assert!(card["selected"]["text"]
        .as_str()
        .unwrap()
        .contains("Карточка Б"));
    s.action(&p.id, json!({"type":"reset"})).await.unwrap();
    for y in [310, 360] {
        let payment = s
            .action(&p.id, json!({"type":"select","x":420,"y":y}))
            .await
            .unwrap();
        assert_eq!(payment["selected"]["text"], "[redacted]");
        assert!(!payment.to_string().contains("PAYMENT_"));
        assert!(s
            .action(
                &p.id,
                json!({"type":"edit","property":"text","value":"must not overwrite"})
            )
            .await
            .is_err());
    }
    let selected = s
        .action(&p.id, json!({"type":"select","x":40,"y":20}))
        .await
        .unwrap();
    assert_eq!(selected["selected"]["selector"], "#one");
    let mut frames = live.events.subscribe();
    s.action(
        &p.id,
        json!({"type":"edit","property":"text","value":"Changed"}),
    )
    .await
    .unwrap();
    let frame = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let event = frames.recv().await.unwrap();
            if event["type"] == "frame" {
                break event;
            }
        }
    })
    .await
    .unwrap();
    assert!(frame["data"].as_str().unwrap().len() > 100);
    s.action(
        &p.id,
        json!({"type":"edit","property":"color","value":"#123456"}),
    )
    .await
    .unwrap();
    let moved = s
        .action(&p.id, json!({"type":"move","mode":"free","x":12,"y":7}))
        .await
        .unwrap();
    assert_eq!(moved["changes"].as_array().unwrap().len(), 3);
    let undid = s.action(&p.id, json!({"type":"undo"})).await.unwrap();
    assert_eq!(undid["changes"].as_array().unwrap().len(), 2);
    s.action(&p.id, json!({"type":"redo"})).await.unwrap();
    s.action(
        &p.id,
        json!({"type":"move","mode":"reorder","x":280,"y":10}),
    )
    .await
    .unwrap();
    let order=live.session.call("Runtime.evaluate",json!({"expression":"[...document.getElementById('box').children].map(el=>el.id)","returnByValue":true})).await.unwrap();
    assert_eq!(order["result"]["value"], json!(["two", "one"]));
    assert!(s
        .action(
            &p.id,
            json!({"type":"navigate","url":format!("http://{addr}/next")})
        )
        .await
        .is_err());
    let pending = s.send(&p.id, "Change the button".into()).await.unwrap();
    assert_eq!(pending.status, "pending");
    assert!(host.sent.lock().unwrap().is_empty());
    host.allow.store(true, Ordering::SeqCst);
    let sent = s
        .send_batch(
            &p.id,
            "ignored new comment".into(),
            Some(pending.id.clone()),
        )
        .await
        .unwrap();
    assert_eq!(sent.comment, "Change the button");
    assert_eq!(sent.id, pending.id);
    assert_eq!(sent.status, "sent");
    assert!(std::path::Path::new(sent.screenshot.as_deref().unwrap()).is_file());
    assert_eq!(host.sent.lock().unwrap().len(), 1);
    s.action(&p.id, json!({"type":"select","x":800,"y":130}))
        .await
        .unwrap();
    let safe = crate::browser::evaluate(&live.session, json!({"type":"state"}))
        .await
        .unwrap()
        .to_string();
    assert!(!safe.contains("DO_NOT_SEND_SECRET"));
    assert!(!safe.contains("PRIVATE_EDITABLE"));
    crate::browser::evaluate(&live.session, json!({"type":"mask"}))
        .await
        .unwrap();
    let hidden=live.session.call("Runtime.evaluate",json!({"expression":"getComputedStyle(document.querySelector('textarea')).visibility","returnByValue":true})).await.unwrap();
    assert_eq!(hidden["result"]["value"], "hidden");
    crate::browser::evaluate(&live.session, json!({"type":"unmask"}))
        .await
        .unwrap();
    s.action(&p.id, json!({"type":"draft","dirty":true}))
        .await
        .unwrap();
    spawn_workers(&s).await;
    host.done.store(true, Ordering::SeqCst);
    tokio::time::timeout(std::time::Duration::from_secs(6), async {
        loop {
            if live.data.lock().await.pending_reload {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(live.data.lock().await.history[0].status, "completed");
    s.action(&p.id, json!({"type":"draft","dirty":false}))
        .await
        .unwrap();
    s.action(&p.id, json!({"type":"reset"})).await.unwrap();
    s.action(&p.id, json!({"type":"reload"})).await.unwrap();
    s.action(&p.id, json!({"type":"visible","visible":false}))
        .await
        .unwrap();
    assert!(!live.data.lock().await.visible);
    assert!(dir
        .path()
        .join("sites/history")
        .read_dir()
        .unwrap()
        .next()
        .is_some());
    s.close(&p.id).await.unwrap();
    assert!(s.previews.read().await.is_empty());
    shutdown(&s).await;
    server.abort();
}
