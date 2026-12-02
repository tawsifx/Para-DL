//! Desktop GUI and local web dashboard for paraDL.
//!
//! Serves an embedded Operate-mode UI backed by [`paradl_api`],
//! [`paradl_store::SqliteStore`], and a live [`CommandExecutor`] that spawns
//! `paradl --json` transfers and streams progress + watchdog telemetry over SSE.

use std::{
    collections::HashMap,
    convert::Infallible,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{Path as AxumPath, State},
    http::{StatusCode, header},
    response::{
        IntoResponse,
        sse::{Event as SseEvent, KeepAlive, Sse},
    },
    routing::{get, post},
};
use futures::stream;
use paradl_api::{
    ApiError, ApiTask, AppState, CommandExecutor, DownloadOutcome, ResolveResponse, TaskRunner,
    TaskStore,
};
use paradl_core::{Error, PDLConfig};
use paradl_store::{SqliteStore, Store};
use serde::Serialize;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    net::TcpListener,
    process::Command,
};

const INDEX_HTML: &str = include_str!("../ui/index.html");
const APP_CSS: &str = include_str!("../ui/app.css");
const APP_JS: &str = include_str!("../ui/app.js");
const LOGO_PNG: &[u8] = include_bytes!("../ui/paradl-logo.png");

/// Launch options for [`run_gui`].
#[derive(Debug, Clone)]
pub struct GuiOptions {
    /// Bind host (defaults to `127.0.0.1`).
    pub host: String,
    /// Bind port (`0` picks an ephemeral localhost port).
    pub port: u16,
    /// Force opening in the system browser instead of a native WebView window.
    pub web: bool,
    /// Run the HTTP/SSE server without opening any browser window (for native wrappers).
    pub headless: bool,
}

impl Default for GuiOptions {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 0,
            web: false,
            headless: false,
        }
    }
}

/// Live per-task watchdog and channel telemetry surfaced to the inspector.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TaskTelemetry {
    /// Number of watchdog cycles observed on this task.
    pub watchdog_cycles: u32,
    /// Latest watchdog action or `"locked"` when steady.
    pub watchdog_state: String,
    /// Latest watchdog reason message.
    pub watchdog_reason: String,
    /// Active parallel connections reported by progress/watchdog events.
    pub active_connections: i32,
    /// Latest transfer percentage (`0.0..=100.0`).
    pub pct: f64,
    /// Latest ETA string if reported.
    pub eta: Option<String>,
}

/// Shared telemetry map keyed by API task ID.
#[derive(Debug, Default)]
pub struct TelemetryStore {
    inner: Mutex<HashMap<String, TaskTelemetry>>,
}

impl TelemetryStore {
    /// Update telemetry for a task.
    pub fn update(&self, task_id: &str, f: impl FnOnce(&mut TaskTelemetry)) {
        if let Ok(mut guard) = self.inner.lock() {
            let entry = guard.entry(task_id.to_string()).or_default();
            f(entry);
        }
    }

    /// Snapshot all telemetry entries.
    pub fn snapshot(&self) -> HashMap<String, TaskTelemetry> {
        self.inner.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

#[derive(Clone)]
struct GuiState {
    api: AppState,
    telemetry: Arc<TelemetryStore>,
}

/// Production executor for the GUI: delegates downloads to `paradl --json`.
struct GuiExecutor {
    store: Arc<TaskStore>,
    telemetry: Arc<TelemetryStore>,
}

fn find_paradl_binary() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        let name = exe.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if name == "paradl" || name == "parallel-dl" {
            return exe;
        }
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(if cfg!(windows) {
                "paradl.exe"
            } else {
                "paradl"
            });
            if candidate.exists() {
                return candidate;
            }
        }
    }
    PathBuf::from(if cfg!(windows) {
        "paradl.exe"
    } else {
        "paradl"
    })
}

#[async_trait::async_trait]
impl CommandExecutor for GuiExecutor {
    async fn resolve(&self, target: &str) -> Result<ResolveResponse, Error> {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            return Err(Error::usage("target cannot be empty"));
        }
        let target_type = match paradl_net::classify_target(
            trimmed,
            None,
            &paradl_net::PureClaimsChecker,
        ) {
            paradl_net::RouteDecision::Direct { target_type, .. }
            | paradl_net::RouteDecision::DelegateToWorker { target_type, .. }
            | paradl_net::RouteDecision::Site { target_type, .. } => {
                target_type.as_str().to_string()
            }
            paradl_net::RouteDecision::Torrent { .. } => "torrent".to_string(),
        };
        Ok(ResolveResponse {
            target: trimmed.to_string(),
            target_type,
            clean_url: Some(trimmed.to_string()),
            ..ResolveResponse::default()
        })
    }

    async fn download(&self, task: ApiTask) -> Result<DownloadOutcome, Error> {
        let bin = find_paradl_binary();
        let mut cmd = Command::new(&bin);
        cmd.arg(&task.target)
            .arg("-c")
            .arg(task.connections.max(1).to_string())
            .arg("-o")
            .arg(&task.out_dir)
            .arg("--json")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| Error::failure(format!("failed to spawn {}: {e}", bin.display())))?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::failure("missing stdout pipe from paradl"))?;
        let mut lines = BufReader::new(stdout).lines();

        let mut final_path = task.filename.clone();
        let mut final_bytes = task.bytes_downloaded;
        let mut last_error: Option<String> = None;

        self.telemetry.update(&task.id, |t| {
            t.watchdog_state = "locked".to_string();
            t.active_connections = task.connections;
        });

        loop {
            if task.is_stopped() {
                let _ = child.kill().await;
                return Err(Error::failure("paused by user"));
            }

            tokio::select! {
                line = lines.next_line() => {
                    match line {
                        Ok(Some(raw)) => {
                            if let Ok(ev) = serde_json::from_str::<serde_json::Value>(&raw) {
                                match ev.get("event").and_then(|v| v.as_str()) {
                                    Some("progress") => {
                                        let downloaded = ev.get("downloaded_bytes").and_then(|v| v.as_i64()).unwrap_or(0);
                                        let total = ev.get("total_bytes").and_then(|v| v.as_i64());
                                        let speed = ev.get("speed_bps").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                        let conns = ev.get("connections").and_then(|v| v.as_i64()).map(|c| c as i32);
                                        let pct = ev.get("percent").and_then(|v| v.as_f64()).unwrap_or_else(|| {
                                            total.filter(|&t| t > 0).map(|t| (downloaded as f64 / t as f64) * 100.0).unwrap_or(0.0)
                                        });
                                        let eta = ev.get("eta_seconds").and_then(|v| v.as_f64()).map(|s| format!("{:.0}s", s));
                                        self.store.update_progress(&task.id, downloaded, total, speed);
                                        final_bytes = downloaded;
                                        self.telemetry.update(&task.id, |t| {
                                            t.pct = pct;
                                            t.eta = eta;
                                            t.active_connections = conns.unwrap_or(task.connections);
                                        });
                                    }
                                    Some("watchdog") => {
                                        let cycle = ev.get("cycle").and_then(|v| v.as_i64()).unwrap_or(0);
                                        let action = ev.get("action").and_then(|v| v.as_str()).unwrap_or("locked").to_string();
                                        let reason = ev.get("reason").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                        let conns = ev.get("connections").and_then(|v| v.as_i64()).map(|c| c as i32).unwrap_or(task.connections);
                                        self.telemetry.update(&task.id, |t| {
                                            t.watchdog_cycles = u32::try_from(cycle.max(0)).unwrap_or(0);
                                            t.watchdog_state = action;
                                            t.watchdog_reason = reason;
                                            t.active_connections = conns;
                                        });
                                    }
                                    Some("complete") => {
                                        if let Some(p) = ev.get("file_path").and_then(|v| v.as_str()) {
                                            final_path = Some(p.to_string());
                                        }
                                        if let Some(b) = ev.get("bytes").and_then(|v| v.as_i64()) {
                                            final_bytes = b;
                                        }
                                        self.telemetry.update(&task.id, |t| {
                                            t.pct = 100.0;
                                            t.watchdog_state = "verified".to_string();
                                        });
                                    }
                                    Some("error") => {
                                        if let Some(m) = ev.get("message").and_then(|v| v.as_str()) {
                                            last_error = Some(m.to_string());
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(_) => break,
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(200)) => {
                    if task.is_stopped() {
                        let _ = child.kill().await;
                        return Err(Error::failure("paused by user"));
                    }
                }
            }
        }

        let status = child
            .wait()
            .await
            .map_err(|e| Error::failure(format!("wait failed: {e}")))?;

        if !status.success() {
            return Err(Error::failure(
                last_error.unwrap_or_else(|| format!("paradl exited with status {status}")),
            ));
        }

        Ok(DownloadOutcome {
            file_path: final_path,
            bytes_downloaded: final_bytes,
        })
    }
}

async fn index_html() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], INDEX_HTML)
}

async fn app_css() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], APP_CSS)
}

async fn app_js() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        APP_JS,
    )
}

async fn logo_png() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "image/png")], LOGO_PNG)
}

#[derive(Serialize)]
struct SseSnapshot {
    tasks: Vec<paradl_api::TaskInfo>,
    telemetry: HashMap<String, TaskTelemetry>,
}

async fn sse_events(
    State(state): State<GuiState>,
) -> Sse<impl futures::Stream<Item = Result<SseEvent, Infallible>>> {
    let stream = stream::unfold(state, |state| async move {
        let tasks: Vec<_> = state
            .api
            .store
            .list_all()
            .into_iter()
            .map(|t| t.to_api())
            .collect();
        let telemetry = state.telemetry.snapshot();
        let payload = serde_json::to_string(&SseSnapshot { tasks, telemetry }).unwrap_or_default();
        tokio::time::sleep(Duration::from_millis(350)).await;
        Some((Ok(SseEvent::default().data(payload)), state))
    });

    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[derive(Serialize)]
struct HistoryEntryDto {
    id: Option<i64>,
    target: String,
    target_type: String,
    file_path: String,
    bytes_downloaded: i64,
    success: bool,
}

async fn get_history() -> Result<impl IntoResponse, ApiError> {
    let store = SqliteStore::open().map_err(ApiError::from_core)?;
    let records = store.recent(100).map_err(ApiError::from_core)?;
    let entries: Vec<HistoryEntryDto> = records
        .into_iter()
        .map(|r| HistoryEntryDto {
            id: Some(r.id),
            target: r.target,
            target_type: r.target_type,
            file_path: r.path,
            bytes_downloaded: r.size,
            success: r.success,
        })
        .collect();
    let count = entries.len();
    Ok(Json(serde_json::json!({
        "entries": entries,
        "count": count,
    })))
}

async fn open_task_folder(
    State(state): State<GuiState>,
    AxumPath(task_id): AxumPath<String>,
) -> Result<impl IntoResponse, ApiError> {
    let task = state
        .api
        .store
        .get(&task_id)
        .ok_or_else(|| ApiError::not_found(&task_id))?;

    let target_dir = task
        .file_path
        .as_deref()
        .and_then(|p| Path::new(p).parent())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&task.out_dir));

    open_path_in_os(&target_dir);
    Ok((StatusCode::OK, Json(serde_json::json!({ "opened": target_dir }))))
}

fn open_path_in_os(path: &Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

fn open_url_in_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// Build the combined Axum router for the GUI (API + UI + SSE + History).
pub fn build_gui_router(api_state: AppState, telemetry: Arc<TelemetryStore>) -> Router {
    let api_router = paradl_api::build_router(api_state.clone());
    let gui_state = GuiState {
        api: api_state,
        telemetry,
    };
    let gui_routes = Router::new()
        .route("/", get(index_html))
        .route("/app.css", get(app_css))
        .route("/app.js", get(app_js))
        .route("/paradl-logo.png", get(logo_png))
        .route("/api/events", get(sse_events))
        .route("/api/history", get(get_history))
        .route("/api/tasks/{task_id}/open", post(open_task_folder))
        .with_state(gui_state);

    gui_routes.merge(api_router)
}

/// Launch the paraDL GUI (local Axum server + native WebView or browser).
pub fn run_gui(opts: GuiOptions) -> Result<(), Error> {
    let config = PDLConfig::load().unwrap_or_default();
    let out_dir = config.output_dir;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    let (bound_addr, _runner_guard) = runtime.block_on(async move {
        let store = Arc::new(TaskStore::new());
        let telemetry = Arc::new(TelemetryStore::default());
        let executor = Arc::new(GuiExecutor {
            store: Arc::clone(&store),
            telemetry: Arc::clone(&telemetry),
        });
        let runner = Arc::new(TaskRunner::new(Arc::clone(&store), executor.clone(), 3)).spawn();
        let state = AppState::new(store, executor, out_dir);
        let router = build_gui_router(state, telemetry);

        let listener = TcpListener::bind((opts.host.as_str(), opts.port))
            .await
            .map_err(|e| Error::failure(format!("failed to bind GUI server: {e}")))?;
        let addr = listener
            .local_addr()
            .map_err(|e| Error::failure(format!("failed to read local_addr: {e}")))?;

        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        Ok::<_, Error>((addr, runner))
    })?;

    let url = format!("http://{bound_addr}/");
    eprintln!("paraDL GUI listening at {url}");

    if !opts.headless && (opts.web || !open_app_window(&url)) {
        open_url_in_browser(&url);
    }
    runtime.block_on(async {
        let _ = tokio::signal::ctrl_c().await;
    });
    Ok(())
}

fn open_app_window(url: &str) -> bool {
    let app_flag = format!("--app={url}");
    #[cfg(target_os = "macos")]
    {
        for app in [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        ] {
            if Path::new(app).exists()
                && std::process::Command::new(app)
                    .args([&app_flag, "--new-window"])
                    .spawn()
                    .is_ok()
            {
                return true;
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        for browser in ["msedge", "chrome"] {
            if std::process::Command::new("cmd")
                .args(["/C", "start", "", browser, &app_flag])
                .spawn()
                .is_ok()
            {
                return true;
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for browser in ["google-chrome", "chromium", "chromium-browser", "microsoft-edge"] {
            if std::process::Command::new(browser)
                .arg(&app_flag)
                .spawn()
                .is_ok()
            {
                return true;
            }
        }
    }
    false
}
