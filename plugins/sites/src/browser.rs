//! Dedicated lazy Chromium lifecycle and bounded CDP access. No meeting/media flags.
use anyhow::{anyhow, Context, Result};
use forge_cdp::{CdpBrowser, CdpSession, TransportConfig, WsTransport};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::process::{Child, Command};

pub struct Browser {
    pub cdp: CdpBrowser,
    child: Child,
}
impl Browser {
    pub async fn launch(root: PathBuf, binary: Option<PathBuf>) -> Result<Self> {
        tokio::fs::create_dir_all(&root).await?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).await?;
        }
        let port = root.join("DevToolsActivePort");
        let _ = tokio::fs::remove_file(&port).await;
        let binary = binary
            .map(Ok)
            .unwrap_or_else(forge_cdp::launch::find_chrome)?;
        let mut child = Command::new(binary)
            .args([
                "--headless=new",
                "--remote-debugging-address=127.0.0.1",
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--no-startup-window",
            ])
            .arg(format!("--user-data-dir={}", root.display()))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let started = tokio::time::Instant::now();
        let url = loop {
            if let Some(url) = forge_cdp::launch::read_ws_url(&port) {
                break url;
            }
            if child.try_wait()?.is_some() {
                return Err(anyhow!("Chromium exited before CDP startup"));
            }
            if started.elapsed() > Duration::from_secs(15) {
                let _ = child.kill().await;
                return Err(anyhow!("Chromium startup timeout"));
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let transport = WsTransport::connect(&url, TransportConfig::default()).await?;
        Ok(Self {
            cdp: CdpBrowser::new(transport),
            child,
        })
    }
    pub async fn close(&mut self) {
        let _ = self.cdp.call("Browser.close", json!({})).await;
        let _ = self.child.kill().await;
        let _ = self.child.wait().await;
    }
}
pub async fn evaluate(session: &CdpSession, action: Value) -> Result<Value> {
    let tree = session.call("Page.getFrameTree", json!({})).await?;
    let frame = tree["frameTree"]["frame"]["id"]
        .as_str()
        .context("missing main frame")?;
    let world = session
        .call(
            "Page.createIsolatedWorld",
            json!({"frameId":frame,"worldName":"forge-sites-editor","grantUniveralAccess":false}),
        )
        .await?;
    let context = world["executionContextId"]
        .as_i64()
        .context("missing editor context")?;
    let expression = format!(
        "{};globalThis.__forgeEditor.run({})",
        include_str!("editor.js"),
        serde_json::to_string(&action)?
    );
    let value=session.call("Runtime.evaluate",json!({"expression":expression,"contextId":context,"returnByValue":true,"awaitPromise":true})).await?;
    if !value["exceptionDetails"].is_null() {
        return Err(anyhow!(
            "{}",
            value["exceptionDetails"]["exception"]["description"]
                .as_str()
                .unwrap_or("Editor action failed")
        ));
    }
    Ok(value["result"]["value"].clone())
}
pub async fn screenshot(session: &CdpSession) -> Result<String> {
    evaluate(session, json!({"type":"mask"})).await?;
    let result = session
        .call(
            "Page.captureScreenshot",
            json!({"format":"png","fromSurface":true,"captureBeyondViewport":false}),
        )
        .await;
    let restore = evaluate(session, json!({"type":"unmask"})).await;
    restore?;
    let v = result?;
    Ok(v["data"].as_str().context("missing screenshot")?.to_owned())
}
pub fn input_number(v: &Value, k: &str) -> Result<f64> {
    let n = v[k].as_f64().context("missing coordinate")?;
    if !n.is_finite() || n.abs() > 100000.0 {
        return Err(anyhow!("coordinate outside range"));
    }
    Ok(n)
}
pub type SharedBrowser = Arc<tokio::sync::Mutex<Option<Browser>>>;
