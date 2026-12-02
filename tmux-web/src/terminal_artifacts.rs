use std::{
    collections::HashMap,
    ffi::CString,
    fs::File,
    io::{self, Read},
    os::fd::{AsRawFd, FromRawFd},
    path::Path as FsPath,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{remote_proxy, remotes::RemoteServer, tmux, urlencode_minimal, AppState};

const PREVIEW_API: &str = "/api/terminal/artifacts/preview";
const PREVIEW_PREFIX: &str = "/terminal-preview";
const TICKET_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_TICKETS: usize = 128;
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

type PreviewError = (StatusCode, &'static str);
const NOT_FOUND: PreviewError = (StatusCode::NOT_FOUND, "Artifact or preview not found");
const BAD_PATH: PreviewError = (StatusCode::BAD_REQUEST, "Invalid artifact path");
const UPSTREAM_ERROR: PreviewError = (
    StatusCode::BAD_GATEWAY,
    "Remote artifact preview unavailable",
);

#[derive(Clone)]
pub(crate) struct ArtifactPreviews {
    app: AppState,
    tickets: Arc<Mutex<HashMap<Uuid, Ticket>>>,
}

struct Ticket {
    expires: Instant,
    source: Source,
}

#[derive(Clone)]
enum Source {
    Local(Arc<File>),
    Remote { server: RemoteServer, ticket: Uuid },
}

#[derive(Deserialize, Serialize)]
struct PreviewRequest {
    session: String,
    path: String,
}

#[derive(Deserialize, Serialize)]
struct PreviewUrl {
    url: String,
}

impl ArtifactPreviews {
    pub(crate) fn new(app: AppState) -> Self {
        Self {
            app,
            tickets: Default::default(),
        }
    }

    pub(crate) fn api(&self) -> Router {
        Router::new()
            .route(PREVIEW_API, post(create_preview))
            .with_state(self.clone())
    }

    // Browser navigation and relative assets share the scoped ticket in the
    // path. Register outside Bearer auth and request tracing.
    pub(crate) fn content(&self) -> Router {
        Router::new()
            .route("/terminal-preview/:ticket/*path", get(serve_preview))
            .with_state(self.clone())
    }

    fn issue(&self, source: Source, filename: &str) -> PreviewUrl {
        let ticket = Uuid::new_v4();
        let now = Instant::now();
        let mut tickets = self.tickets.lock().expect("artifact preview lock");
        tickets.retain(|_, entry| entry.expires > now);
        if tickets.len() >= MAX_TICKETS {
            if let Some(oldest) = tickets
                .iter()
                .min_by_key(|(_, entry)| entry.expires)
                .map(|(id, _)| *id)
            {
                tickets.remove(&oldest);
            }
        }
        tickets.insert(
            ticket,
            Ticket {
                expires: now + TICKET_TTL,
                source,
            },
        );
        PreviewUrl {
            url: preview_url(ticket, filename),
        }
    }
}

fn preview_url(ticket: Uuid, encoded_path: &str) -> String {
    format!("{PREVIEW_PREFIX}/{ticket}/{encoded_path}")
}

fn path_segments(path: &str) -> Result<Vec<&str>, PreviewError> {
    if path.len() > 4096 {
        return Err(BAD_PATH);
    }
    path.split('/')
        .map(|part| {
            if part.is_empty()
                || part.starts_with('.')
                || part.contains('\\')
                || part.chars().any(char::is_control)
            {
                Err(BAD_PATH)
            } else {
                Ok(part)
            }
        })
        .collect()
}

fn report_path(path: &str) -> Result<Vec<&str>, PreviewError> {
    let relative = path.strip_prefix("./").unwrap_or(path);
    let (mut root, suffix) = if let Some(suffix) = relative.strip_prefix(".artifacts/") {
        (vec![".artifacts"], suffix)
    } else if let Some(suffix) = relative.strip_prefix("build/verification/") {
        (vec!["build", "verification"], suffix)
    } else {
        return Err(BAD_PATH);
    };
    let segments = path_segments(suffix)?;
    let extension = FsPath::new(segments.last().ok_or(BAD_PATH)?)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();
    if !extension.eq_ignore_ascii_case("html") && !extension.eq_ignore_ascii_case("htm") {
        return Err(BAD_PATH);
    }
    root.extend(segments);
    Ok(root)
}

async fn create_preview(
    State(previews): State<ArtifactPreviews>,
    Query(query): Query<HashMap<String, String>>,
    Json(request): Json<PreviewRequest>,
) -> Result<impl IntoResponse, PreviewError> {
    let parts = report_path(&request.path)?;
    let filename = urlencode_minimal(parts.last().ok_or(BAD_PATH)?);
    let source = match crate::resolve_dispatch(&query, previews.app.remote_mode) {
        crate::DispatchDecision::LegacyRejection => {
            return Err((StatusCode::BAD_REQUEST, "Remote mode is disabled"));
        }
        crate::DispatchDecision::Proxy(id) => {
            let server = {
                let store = previews.app.remotes.read().await;
                remote_proxy::resolve_server(&store, &id).map_err(|_| NOT_FOUND)?
            };
            let (status, _, bytes) = remote_proxy::proxy_request(
                &server,
                &previews.app.http,
                reqwest::Method::POST,
                PREVIEW_API,
                "",
                Some("application/json"),
                Some(serde_json::to_vec(&request).map_err(|_| BAD_PATH)?.into()),
            )
            .await
            .map_err(|_| UPSTREAM_ERROR)?;
            match status {
                StatusCode::OK => {}
                StatusCode::NOT_FOUND => return Err(NOT_FOUND),
                StatusCode::PAYLOAD_TOO_LARGE => {
                    return Err((status, "Artifact is too large"));
                }
                _ => return Err(UPSTREAM_ERROR),
            }
            let upstream: PreviewUrl =
                serde_json::from_slice(&bytes).map_err(|_| UPSTREAM_ERROR)?;
            let (id, upstream_filename) = upstream
                .url
                .strip_prefix("/terminal-preview/")
                .and_then(|path| path.split_once('/'))
                .ok_or(UPSTREAM_ERROR)?;
            if upstream_filename != filename {
                return Err(UPSTREAM_ERROR);
            }
            Source::Remote {
                server,
                ticket: Uuid::parse_str(id).map_err(|_| UPSTREAM_ERROR)?,
            }
        }
        crate::DispatchDecision::Local => {
            let cwd = tmux::session_cwd(&request.session)
                .await
                .map_err(|_| NOT_FOUND)?;
            let parts: Vec<_> = parts.into_iter().map(str::to_owned).collect();
            let directory =
                tokio::task::spawn_blocking(move || open_report_directory(&cwd, &parts))
                    .await
                    .map_err(|_| NOT_FOUND)??;
            Source::Local(Arc::new(directory))
        }
    };
    Ok((
        [("cache-control", "no-store")],
        Json(previews.issue(source, &filename)),
    ))
}

async fn serve_preview(
    State(previews): State<ArtifactPreviews>,
    Path((ticket, path)): Path<(String, String)>,
) -> Result<Response, PreviewError> {
    let parts = path_segments(&path)?;
    let ticket = Uuid::parse_str(&ticket).map_err(|_| NOT_FOUND)?;
    let source = previews
        .tickets
        .lock()
        .expect("artifact preview lock")
        .get(&ticket)
        .filter(|entry| entry.expires > Instant::now())
        .map(|entry| entry.source.clone())
        .ok_or(NOT_FOUND)?;

    let bytes: bytes::Bytes = match source {
        Source::Local(directory) => {
            let parts: Vec<_> = parts.into_iter().map(str::to_owned).collect();
            tokio::task::spawn_blocking(move || read_asset(&directory, &parts))
                .await
                .map_err(|_| NOT_FOUND)??
                .into()
        }
        Source::Remote { server, ticket } => {
            let encoded = parts
                .into_iter()
                .map(urlencode_minimal)
                .collect::<Vec<_>>()
                .join("/");
            let (status, _, bytes) = remote_proxy::proxy_request(
                &server,
                &previews.app.http,
                reqwest::Method::GET,
                &preview_url(ticket, &encoded),
                "",
                None,
                None,
            )
            .await
            .map_err(|_| UPSTREAM_ERROR)?;
            match status {
                StatusCode::OK if bytes.len() as u64 <= MAX_FILE_BYTES => bytes,
                StatusCode::NOT_FOUND => return Err(NOT_FOUND),
                StatusCode::PAYLOAD_TOO_LARGE => return Err((status, "Artifact is too large")),
                _ => return Err(UPSTREAM_ERROR),
            }
        }
    };

    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    Ok((
        [
            ("content-type", mime.essence_str()),
            ("cache-control", "no-store"),
            ("referrer-policy", "no-referrer"),
            ("x-content-type-options", "nosniff"),
            (
                "content-security-policy",
                concat!(
                    "sandbox allow-scripts; default-src 'none'; ",
                    "img-src 'self' data:; style-src 'self' 'unsafe-inline'; ",
                    "script-src 'self' 'unsafe-inline'; font-src 'self' data:; ",
                    "media-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
                ),
            ),
        ],
        bytes,
    )
        .into_response())
}

fn open_report_directory(cwd: &str, parts: &[String]) -> Result<File, PreviewError> {
    let cwd = FsPath::new(cwd);
    if !cwd.is_absolute() {
        return Err(NOT_FOUND);
    }
    let mut directory = File::open(cwd).map_err(|_| NOT_FOUND)?;
    let (filename, parents) = parts.split_last().ok_or(BAD_PATH)?;
    for parent in parents {
        directory = open_at(&directory, parent, libc::O_DIRECTORY).map_err(|_| NOT_FOUND)?;
    }
    checked_asset(&directory, filename)?;
    Ok(directory)
}

fn open_at(directory: &File, part: &str, flags: libc::c_int) -> io::Result<File> {
    let part = CString::new(part)?;
    // Each call opens one validated component relative to the held descriptor.
    // O_NOFOLLOW prevents a symlink replacement between validation and open.
    let fd = unsafe {
        libc::openat(
            directory.as_raw_fd(),
            part.as_ptr(),
            flags
                | libc::O_RDONLY
                | libc::O_CLOEXEC
                | libc::O_NOFOLLOW
                | libc::O_NONBLOCK
                | libc::O_NOCTTY,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // openat transferred ownership of the new descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn checked_asset(directory: &File, filename: &str) -> Result<File, PreviewError> {
    let file = open_at(directory, filename, 0).map_err(|_| NOT_FOUND)?;
    let metadata = file.metadata().map_err(|_| NOT_FOUND)?;
    if !metadata.is_file() {
        return Err(NOT_FOUND);
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "Artifact is too large"));
    }
    Ok(file)
}

fn read_asset(directory: &File, parts: &[String]) -> Result<Vec<u8>, PreviewError> {
    let (filename, parents) = parts.split_last().ok_or(BAD_PATH)?;
    let mut directory = directory.try_clone().map_err(|_| NOT_FOUND)?;
    for parent in parents {
        directory = open_at(&directory, parent, libc::O_DIRECTORY).map_err(|_| NOT_FOUND)?;
    }
    let mut bytes = Vec::new();
    checked_asset(&directory, filename)?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| NOT_FOUND)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "Artifact is too large"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn report_paths_require_html_inside_supported_directories() {
        assert_eq!(
            report_path("./.artifacts/ookk-031/report/index.html").unwrap(),
            [".artifacts", "ookk-031", "report", "index.html"]
        );
        for path in [
            "build/verification/isometric-comparison/comparison.html",
            "./build/verification/isometric-comparison/comparison.html",
        ] {
            assert_eq!(
                report_path(path).unwrap(),
                [
                    "build",
                    "verification",
                    "isometric-comparison",
                    "comparison.html"
                ]
            );
        }
        for path in [
            ".artifacts/../index.html",
            ".artifacts/report//index.html",
            ".artifacts/.hidden/index.html",
            ".artifacts/report\\index.html",
            "/.artifacts/report/index.html",
            ".artifacts/report/style.css",
            "build/comparison.html",
            "build/verification-extra/comparison.html",
            "build/verification/../comparison.html",
            "build/verification//comparison.html",
            "build/verification/.private/comparison.html",
            "/build/verification/comparison.html",
        ] {
            assert_eq!(report_path(path).unwrap_err(), BAD_PATH, "{path}");
        }
    }

    #[test]
    fn report_directory_keeps_relative_assets_and_refuses_symlinks() {
        let workspace = tempfile::tempdir().unwrap();
        let report = workspace
            .path()
            .join("build/verification/isometric-comparison");
        fs::create_dir_all(report.join("img")).unwrap();
        fs::write(report.join("comparison.html"), "report").unwrap();
        fs::write(report.join("img/chart.svg"), "chart").unwrap();
        fs::write(workspace.path().join("outside.svg"), "outside").unwrap();
        symlink(
            workspace.path().join("outside.svg"),
            report.join("escape.svg"),
        )
        .unwrap();
        symlink(workspace.path(), report.join("escape-dir")).unwrap();

        let parts: Vec<_> = report_path("build/verification/isometric-comparison/comparison.html")
            .unwrap()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let cwd = workspace.path().to_str().unwrap();
        let directory = open_report_directory(cwd, &parts).unwrap();
        assert_eq!(
            read_asset(&directory, &["img".into(), "chart.svg".into()]).unwrap(),
            b"chart"
        );
        assert_eq!(
            read_asset(&directory, &["escape.svg".into()]).unwrap_err(),
            NOT_FOUND
        );
        assert_eq!(
            read_asset(&directory, &["escape-dir".into(), "outside.svg".into()]).unwrap_err(),
            NOT_FOUND
        );
        fs::rename(
            workspace.path().join("build"),
            workspace.path().join("other"),
        )
        .unwrap();
        symlink(
            workspace.path().join("other"),
            workspace.path().join("build"),
        )
        .unwrap();
        assert_eq!(open_report_directory(cwd, &parts).unwrap_err(), NOT_FOUND);
    }
}
