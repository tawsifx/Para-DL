//! Bounded Tokio worker pool driven by the planner (promoted from `rapids`).
//!
//! The URI pool is created once from the probe's post-redirect URL and is never rebuilt;
//! [`Download::recycle_connections`] cancels workers, releases uncommitted claims, and
//! reassigns from committed offsets over the SAME pool. This is the in-process replacement
//! for aria2's fragile force_pause/unpause, which lost redirected URIs
//! (docs/diagnostics/watchdog-cycle-aria2-bug.md).

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures::StreamExt;
use paradl_core::Error;
use reqwest::header::{COOKIE, IF_RANGE, RANGE};
use reqwest::StatusCode;
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};
use url::Url;

use crate::error::{self, Result};
use crate::limiter::Limiter;
use crate::naming::part_path;
use crate::planner::{Assignment, Claim, Planner, SavedSegment, WorkerId};
use crate::probe::{self, ProbeInfo};
use crate::state::{ResumeState, state_path};
use crate::verify::{Hash, matches};

const DEFAULT_MIN_SPLIT: u64 = 64 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Test-only override for the per-chunk read timeout. Production keeps 30 s; tests
/// shorten it to prove a stalled close-delimited stream is an error, not a false EOF.
/// `#[cfg(test)]` keeps this out of the public `StartOptions` API and production builds.
#[cfg(test)]
static TEST_READ_TIMEOUT: AtomicU64 = AtomicU64::new(0);

/// Set the test read timeout. Never zero: zero means "use the production 30 s value".
#[cfg(test)]
pub(crate) fn set_test_read_timeout(timeout: Duration) {
    TEST_READ_TIMEOUT.store(timeout.as_millis() as u64, Ordering::Relaxed);
}

fn read_timeout() -> Duration {
    #[cfg(test)]
    {
        let millis = TEST_READ_TIMEOUT.load(Ordering::Relaxed);
        if millis > 0 {
            return Duration::from_millis(millis);
        }
    }
    READ_TIMEOUT
}

const MAX_RETRIES: u32 = 3;
const COMMANDS: usize = 16;
/// Periodic crash-safe sidecar save interval (benchmark: "several times per minute").
const SAVE_INTERVAL: Duration = Duration::from_secs(2);
/// Sentinel planner size for a single-stream download with no known Content-Length
/// (the GitHub -> codeload case in docs/diagnostics/watchdog-cycle-aria2-bug.md).
const UNKNOWN_SIZE: u64 = u64::MAX;

/// Lifecycle state of a transfer, reflected in [`Snapshot::state`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Queued before probing.
    Queued,
    /// Probing the URL for size, validators and the final URI.
    Probing,
    /// Workers are actively fetching bytes.
    Downloading,
    /// Paused by the caller.
    Paused,
    /// Verifying the part file's checksum before rename.
    Verifying,
    /// Completed successfully.
    Done,
    /// Failed with a recorded error.
    Failed,
    /// Cancelled by the caller (exit 130).
    Cancelled,
}

impl State {
    /// The stable lowercase string used by the progress/JSONL events.
    pub fn as_str(self) -> &'static str {
        match self {
            State::Queued => "queued",
            State::Probing => "probing",
            State::Downloading => "downloading",
            State::Paused => "paused",
            State::Verifying => "verifying",
            State::Done => "done",
            State::Failed => "failed",
            State::Cancelled => "cancelled",
        }
    }
}

/// A point-in-time view for progress displays (Python `poll_snapshot()` -> dict).
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// Current lifecycle state.
    pub state: State,
    /// Bytes committed to disk so far.
    pub downloaded: u64,
    /// Known total, or `None` for a close-delimited stream (no false 100%).
    pub total: Option<u64>,
    /// Smoothed speed in bytes per second.
    pub speed_bps: u64,
    /// Number of workers currently holding a segment.
    pub connections: usize,
    /// Recorded error, if the transfer is failing or failed.
    pub error: Option<String>,
    /// Destination path of the finished file.
    pub path: Option<PathBuf>,
}

/// Final result of [`Download::wait`] (mapped to `TransferResult` by the caller).
#[derive(Clone, Debug)]
pub struct Outcome {
    /// Whether the transfer completed successfully.
    pub success: bool,
    /// Error message, if it failed.
    pub error: Option<String>,
    /// Path of the finished file.
    pub path: Option<PathBuf>,
    /// Bytes downloaded.
    pub downloaded: u64,
    /// Total bytes (known at EOF for close-delimited streams).
    pub total: Option<u64>,
}

/// Options for [`Download::start`] / [`Download::start_with_probe`].
#[derive(Clone, Debug)]
pub struct StartOptions {
    /// Primary URL to download.
    pub url: Url,
    /// Fallback mirrors, tried in order when the primary fails.
    pub mirrors: Vec<Url>,
    /// Final destination path (the part file is `<dest>.pdl.part`).
    pub dest: PathBuf,
    /// Requested connection count; clamped to `min(max(n, 1), 16)`.
    pub connections: u32,
    /// Extra request headers; sensitive headers are scoped to the original host.
    pub headers: reqwest::header::HeaderMap,
    /// Expected checksum, if supplied by the caller.
    pub checksum: Option<Hash>,
    /// Per-download rate limit in bytes per second; `None` means unlimited.
    pub rate_limit_bps: Option<u64>,
    /// Smallest half a planner split may leave, in bytes.
    pub min_split: u64,
    /// Whether to resume from an existing `.pdl.part` / `.pdl.json` pair.
    pub resume: bool,
    /// Optional SOCKS/HTTP proxy URL.
    pub proxy: Option<String>,
    /// IP-family pin: `ipv4`/`v4`, `ipv6`/`v6`, or `auto`.
    pub ip_family: Option<String>,
    /// Optional DNS-over-HTTPS endpoint URL (only used with the `doh` feature).
    pub doh_endpoint: Option<String>,
    /// Raw Cookie header from the browser.
    pub cookie_header: Option<String>,
    /// Exact hosts the cookie jar was captured for. A cookie is sent ONLY to one of these
    /// hosts — never to a cross-domain redirect target or mirror.
    pub cookie_hosts: Vec<String>,
}

impl Default for StartOptions {
    fn default() -> Self {
        StartOptions {
            url: Url::parse("http://localhost/").unwrap(),
            mirrors: Vec::new(),
            dest: PathBuf::from("download"),
            connections: 8,
            headers: reqwest::header::HeaderMap::new(),
            checksum: None,
            rate_limit_bps: None,
            min_split: DEFAULT_MIN_SPLIT,
            resume: false,
            proxy: None,
            ip_family: None,
            doh_endpoint: None,
            cookie_header: None,
            cookie_hosts: Vec::new(),
        }
    }
}

/// URI pool built once and never dropped by recycle (the aria2-bug fix). The URL list
/// itself is immutable; only the per-URI health flags change when a 5xx is seen, so a
/// failed primary/mirror is skipped on subsequent requests (aria2 mirror failover parity).
#[derive(Debug)]
pub struct UriPool {
    urls: Vec<Url>,
    next: AtomicUsize,
    failed: Mutex<Vec<bool>>,
}

impl UriPool {
    /// Build a pool from `urls`. Fails when the list is empty.
    pub fn new(urls: Vec<Url>) -> Result<Self> {
        if urls.is_empty() {
            return Err(error::no_uri());
        }
        let failed = vec![false; urls.len()];
        Ok(UriPool {
            urls,
            next: AtomicUsize::new(0),
            failed: Mutex::new(failed),
        })
    }

    /// Round-robin pick that skips URIs already marked failed. If every URI has failed,
    /// the next one is returned anyway so workers fail fast and the supervisor can end
    /// the download with an error (generic failure parity) instead of hanging.
    pub fn next(&self) -> Url {
        let failed = self.failed.lock().unwrap();
        let n = self.urls.len();
        let start = self.next.fetch_add(1, Ordering::Relaxed) % n;
        for i in 0..n {
            let idx = (start + i) % n;
            if !failed[idx] {
                return self.urls[idx].clone();
            }
        }
        self.urls[start].clone()
    }

    /// Mark a URI unhealthy after a 5xx so all workers fail over to a healthy mirror.
    pub fn mark_failed(&self, url: &Url) {
        let mut failed = self.failed.lock().unwrap();
        if let Some(i) = self.urls.iter().position(|u| u == url) {
            failed[i] = true;
        }
    }

    /// Whether every URI in the pool has been marked failed.
    pub fn all_failed(&self) -> bool {
        self.failed.lock().unwrap().iter().all(|f| *f)
    }

    /// A stable snapshot (strings) for tests and introspection — includes failed URIs.
    pub fn urls(&self) -> Vec<String> {
        self.urls.iter().map(|u| u.to_string()).collect()
    }

    /// Number of URIs in the pool.
    pub fn len(&self) -> usize {
        self.urls.len()
    }

    /// Whether the pool has no URIs.
    pub fn is_empty(&self) -> bool {
        self.urls.is_empty()
    }
}

struct StateInfo {
    state: State,
    error: Option<String>,
}

#[derive(Debug)]
struct SpeedMeter {
    last_bytes: u64,
    last_at: Instant,
    bps: u64,
}

impl SpeedMeter {
    fn new() -> Self {
        SpeedMeter {
            last_bytes: 0,
            last_at: Instant::now(),
            bps: 0,
        }
    }
    fn sample(&mut self, bytes: u64) -> u64 {
        let now = Instant::now();
        let dt = now.duration_since(self.last_at).as_secs_f64();
        if dt >= 0.1 && bytes >= self.last_bytes {
            self.bps = ((bytes - self.last_bytes) as f64 / dt) as u64;
            self.last_bytes = bytes;
            self.last_at = now;
        }
        self.bps
    }
}

struct Shared {
    planner: Mutex<Planner>,
    progress: AtomicU64,
    info: Mutex<StateInfo>,
    speed: Mutex<SpeedMeter>,
    limiter: Limiter,
    uris: Arc<UriPool>,
    client: reqwest::Client,
    headers: reqwest::header::HeaderMap,
    /// Host the caller's sensitive headers were captured for. They are sent only
    /// to this host — never to a cross-host redirect target or a mirror.
    header_host: Option<String>,
    /// Cookie header value and the exact hosts it was captured for.
    cookie_header: Option<String>,
    cookie_hosts: Vec<String>,
    /// Once an unknown-size stream has reached EOF, the final size is known from progress.
    finished: AtomicBool,
    /// Last committed byte, used by the supervisor's stall detector (not a blind timeout).
    last_progress: Mutex<Instant>,
    part: std::fs::File,
    part_path: PathBuf,
    dest: PathBuf,
    resume_state: Mutex<Option<ResumeState>>,
    min_split: u64,
    connections: u32,
    /// Unknown total size: single plain GET, no Range, total reported as None (no false 100%).
    unknown_size: bool,
    last_save: Mutex<Instant>,
    paused: watch::Sender<bool>,
    /// Cancellation flag (watch channel instead of an extra tokio-util dependency).
    cancel_tx: watch::Sender<bool>,
}

impl Shared {
    fn set_state(&self, state: State) {
        self.info.lock().unwrap().state = state;
    }
    fn set_error(&self, err: impl Into<String>) {
        self.info.lock().unwrap().error = Some(err.into());
    }
    fn snapshot(&self) -> Snapshot {
        let info = self.info.lock().unwrap();
        let planner = self.planner.lock().unwrap();
        let downloaded = self.progress.load(Ordering::Relaxed);
        let total = if self.unknown_size {
            // No fake total while streaming. At EOF the real size is known, so report it
            // (the parity tests assert total == len(payload) after completion).
            if self.finished.load(Ordering::Relaxed) {
                Some(downloaded)
            } else {
                None
            }
        } else if planner.size() > 0 {
            Some(planner.size())
        } else {
            None
        };
        let speed_bps = self.speed.lock().unwrap().sample(downloaded);
        Snapshot {
            state: info.state,
            downloaded,
            total,
            speed_bps,
            connections: planner.active_workers(),
            error: info.error.clone(),
            path: Some(self.dest.clone()),
        }
    }

    /// Crash-safe periodic sidecar write: `ResumeState::save` fsyncs the part first, then
    /// atomically renames the sidecar, so a saved cursor never claims bytes not on disk.
    ///
    /// All blocking work runs on Tokio's blocking pool. Both mutex guards are dropped
    /// before the `.await`: only owned `Send + 'static` values cross into the closure.
    /// Per-chunk writes are the deliberate exception and stay on the executor; see [`write_at`].
    async fn maybe_save(&self) {
        let now = Instant::now();
        {
            let mut last = self.last_save.lock().unwrap();
            if now.duration_since(*last) < SAVE_INTERVAL {
                return;
            }
            *last = now;
        }
        let saved = self.planner.lock().unwrap().save();
        // Snapshot the state under a short guard: the shared copy is only read later for
        // checksum/validators, and segments are always re-sourced from the planner.
        let state = {
            let guard = self.resume_state.lock().unwrap();
            guard.clone()
        };
        let Some(state) = state else { return };
        // `try_clone` is a descriptor `dup` on the async thread, not an fsync.
        let Ok(part) = self.part.try_clone() else { return };
        let path = state_path(&self.dest);
        let _ =
            tokio::task::spawn_blocking(move || save_sidecar_blocking(state, path, saved, part))
                .await;
    }
}

/// Owned sidecar write for `spawn_blocking`: the signature takes no `&Shared` or
/// `MutexGuard`, so no lock can be held across the fsync it performs.
pub(crate) fn save_sidecar_blocking(
    mut state: ResumeState,
    path: PathBuf,
    segments: Vec<SavedSegment>,
    part: std::fs::File,
) -> io::Result<()> {
    state.save(&path, segments, &part)
}

#[allow(dead_code)] // payloads document the end condition; supervisor only needs the variant
#[derive(Debug)]
enum WorkerEnd {
    SegmentDone(u64),
    NeedWork,
    /// The plain (no-Range) stream ended: an unknown-size download is complete.
    StreamEnded(u64),
    Failed(String),
}

/// Write `buf` at `offset` in the (sparse) part file. `pwrite` on Unix avoids seeks racing
/// between workers; the portable fallback clones the descriptor (independent file cursor).
///
/// This deliberately stays on the Tokio executor instead of hopping through `spawn_blocking`.
/// A worker first claims the exact byte range it writes from the planner and commits only after
/// the call returns, so it touches only bytes it owns and no lock is held across the write: there
/// is no shared cursor to serialize on. `write_all_at` and the cloned-descriptor fallback are
/// page-cache-hit syscalls, so dispatching one blocking task per chunk would cost more than the
/// write itself at up to 16 concurrent workers. The genuinely disk-blocking work is the part
/// fsync and temp-file rename in the sidecar ([`save_sidecar_blocking`]), the final part-file
/// rename ([`finalize_blocking`]), and the completed-file hash ([`verify_file`]); those are the
/// operations A1 and `verify_file` offload.
fn write_at(file: &std::fs::File, buf: &[u8], offset: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.write_all_at(buf, offset)
    }
    #[cfg(not(unix))]
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut f = file.try_clone()?;
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(buf)
    }
}

fn planner_downloaded(shared: &Shared) -> u64 {
    shared.planner.lock().unwrap().downloaded()
}

async fn wait_until_running(shared: &Shared, rx: &mut watch::Receiver<bool>) -> Result<()> {
    loop {
        if *shared.cancel_tx.borrow() {
            return Err(error::cancelled());
        }
        if !*rx.borrow() {
            return Ok(());
        }
        if rx.changed().await.is_err() {
            return Err(error::cancelled());
        }
    }
}

/// Fetch one segment, committing bytes at their exact offsets. Returns when the segment
/// is done, when the assignment changed under it (split/recycle), or on a network error.
async fn worker(shared: Arc<Shared>, w: WorkerId, assignment: Assignment) -> WorkerEnd {
    let mut pos = assignment.from;
    let mut retries = 0u32;
    // Read timeouts are retried from the committed offset, but must not be reset by a
    // successful reconnect (unlike `retries`, which counts failed GETs). Otherwise a
    // permanently stalled stream would reconnect forever and never become a failure.
    let mut read_timeouts = 0u32;
    let mut paused_rx = shared.paused.subscribe();
    // Unknown-size downloads use a single plain GET with no Range at all.
    let mut stream_plain = shared.unknown_size;

    loop {
        if let Err(e) = wait_until_running(&shared, &mut paused_rx).await {
            return WorkerEnd::Failed(e.to_string());
        }

        // How far may we fetch from `pos`? The segment end moves down when another worker
        // splits it, so always ask the planner rather than trusting `assignment.to`.
        let (room, end) = {
            let p = shared.planner.lock().unwrap();
            match p.room(w, pos) {
                Some(r) => (r, p.segments().iter().find(|s| s.worker == Some(w)).map(|s| s.end).unwrap_or(pos + r)),
                None => return WorkerEnd::NeedWork,
            }
        };
        if !stream_plain && (room == 0 || pos >= end) {
            return WorkerEnd::SegmentDone(end);
        }
        let want_end = (pos + room.saturating_sub(1)).min(end.saturating_sub(1));

        let uri = shared.uris.next(); // rotate across mirrors / the pool on each request
        // These are DIRECT requests (no redirect for reqwest to strip on): scope
        // the caller's sensitive headers to the original host on every request.
        let headers = probe::scope_headers(&shared.headers, shared.header_host.as_deref(), uri.host_str());
        let mut req = shared.client.get(uri.clone()).headers(headers.into_owned());
        if !stream_plain {
            req = req.header(RANGE, format!("bytes={pos}-{want_end}"));
        }
        // Host-scoped cookies: a cross-domain mirror or post-redirect host must never
        // receive the browser's cookie for the original host.
        if let (Some(cookie), Some(host)) = (&shared.cookie_header, uri.host_str())
            && shared.cookie_hosts.iter().any(|h| h.eq_ignore_ascii_case(host))
        {
            req = req.header(COOKIE, cookie.as_str());
        }
        if assignment.written > 0 && !shared.unknown_size {
            let if_range = {
                let rs = shared.resume_state.lock().unwrap();
                rs.as_ref()
                    .and_then(|s| s.validators.if_range(s.final_url.host_str()))
                    .map(str::to_owned)
            };
            if let Some(v) = if_range {
                req = req.header(IF_RANGE, v);
            }
        }

        let resp = match tokio::time::timeout(CONNECT_TIMEOUT, req.send()).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                retries += 1;
                if retries > MAX_RETRIES {
                    if shared.uris.len() > 1 {
                        shared.uris.mark_failed(&uri);
                        if !shared.uris.all_failed() {
                            return WorkerEnd::NeedWork;
                        }
                    }
                    return WorkerEnd::Failed(e.to_string());
                }
                tokio::time::sleep(Duration::from_millis(50 * (1_u64 << (retries - 1).min(4)))).await;
                continue;
            }
            Err(_) => {
                retries += 1;
                if retries > MAX_RETRIES {
                    if shared.uris.len() > 1 {
                        shared.uris.mark_failed(&uri);
                        if !shared.uris.all_failed() {
                            return WorkerEnd::NeedWork;
                        }
                    }
                    return WorkerEnd::Failed("connect timeout".into());
                }
                tokio::time::sleep(Duration::from_millis(50 * (1_u64 << (retries - 1).min(4)))).await;
                continue;
            }
        };

        if resp.status().is_server_error()
            || (shared.uris.len() > 1
                && matches!(resp.status(), StatusCode::TOO_MANY_REQUESTS | StatusCode::NOT_FOUND))
        {
            // Mirror failover: a failing/throttled/missing primary or mirror is removed from
            // rotation and every worker immediately re-requests from a healthy URI at its
            // committed offset. If every URI is down, fail the download.
            shared.uris.mark_failed(&uri);
            if shared.uris.all_failed() {
                return WorkerEnd::Failed(format!("HTTP {} from all URIs", resp.status().as_u16()));
            }
            return WorkerEnd::NeedWork;
        }
        if resp.status() == StatusCode::OK && !stream_plain {
            // Server ignored Range (e.g. a 302 to a host without Accept-Ranges). Hand the
            // whole file to the connection streaming from byte 0 and stop splitting.
            let took_over = {
                let mut p = shared.planner.lock().unwrap();
                pos == 0 && p.make_single(w)
            };
            if !took_over {
                return WorkerEnd::Failed("server ignores ranges on a non-zero segment".into());
            }
            pos = 0; // re-stream from byte 0 of the file the server actually returned
            stream_plain = true;
        } else if resp.status() != StatusCode::PARTIAL_CONTENT && resp.status() != StatusCode::OK {
            return WorkerEnd::Failed(format!("unexpected HTTP {}", resp.status().as_u16()));
        }
        retries = 0;

        let mut stream = resp.bytes_stream();
        let mut short = false;
        // A plain GET always returns the whole body from byte 0. Discard the prefix that is
        // already committed so a reconnect (after a recycle or a bounded window) resumes at
        // the right offset instead of overwriting earlier bytes with the wrong data.
        let mut skip = if stream_plain { pos } else { 0 };
        loop {
            // A read timeout (Err(Elapsed)) is NOT the same as EOF (Ok(None)). Collapsing
            // both into `None` used to end a stalled close-delimited stream with
            // StreamEnded, which the supervisor mistook for a completed unknown-size
            // download and renamed a truncated file into place.
            let chunk = match tokio::time::timeout(read_timeout(), stream.next()).await {
                Ok(Some(Ok(c))) => c,
                Ok(Some(Err(e))) => {
                    retries += 1;
                    if retries > MAX_RETRIES {
                        return WorkerEnd::Failed(e.to_string());
                    }
                    short = true;
                    break;
                }
                Ok(None) => break, // genuine EOF: the only clean end of a stream
                Err(_) => {
                    // Bounded retry from the committed offset: a timeout is a short read,
                    // never a finished stream. Exhausting retries fails the worker so the
                    // supervisor records the error instead of declaring false success.
                    read_timeouts += 1;
                    if read_timeouts > MAX_RETRIES {
                        return WorkerEnd::Failed(format!("read timeout after {pos} bytes"));
                    }
                    short = true;
                    break;
                }
            };
            if chunk.is_empty() {
                continue;
            }
            if skip > 0 {
                let drop = skip.min(chunk.len() as u64) as usize;
                skip -= drop as u64;
                if drop == chunk.len() {
                    continue;
                }
                // the rest of this chunk begins exactly at `pos`
                let rest = &chunk[drop..];
                let granted = shared.planner.lock().unwrap().claim(w, pos, rest.len() as u64);
                let n = match granted {
                    Claim::Granted(n) => n as usize,
                    Claim::Lost => return WorkerEnd::NeedWork,
                };
                if n == 0 {
                    short = true;
                    break;
                }
                shared.limiter.acquire(n as u64).await;
                if let Err(e) = write_at(&shared.part, &rest[..n], pos) {
                    return WorkerEnd::Failed(e.to_string());
                }
                let end = pos + n as u64;
                let done = shared.planner.lock().unwrap().commit(w, end);
                shared.progress.fetch_add(n as u64, Ordering::Relaxed);
                *shared.last_progress.lock().unwrap() = Instant::now();
                pos = end;
                shared.maybe_save().await;
                if let Some(end) = done {
                    return WorkerEnd::SegmentDone(end);
                }
                continue;
            }
            let granted = shared.planner.lock().unwrap().claim(w, pos, chunk.len() as u64);
            let n = match granted {
                Claim::Granted(n) => n as usize,
                Claim::Lost => return WorkerEnd::NeedWork,
            };
            if n == 0 {
                short = true;
                break;
            }
            shared.limiter.acquire(n as u64).await;
            let end = pos + n as u64;
            if let Err(e) = write_at(&shared.part, &chunk[..n], pos) {
                return WorkerEnd::Failed(e.to_string());
            }
            let done = shared.planner.lock().unwrap().commit(w, end);
            shared.progress.fetch_add(n as u64, Ordering::Relaxed);
                *shared.last_progress.lock().unwrap() = Instant::now();
            pos = end;
            shared.maybe_save().await; // crash-safe progress, throttled to SAVE_INTERVAL
            if n < chunk.len() {
                // A split cut this chunk short; the remainder is re-requested from `pos`.
                short = true;
                break;
            }
            if let Some(end) = done {
                return WorkerEnd::SegmentDone(end);
            }
        }
        if short {
            // Fault injection / server close: go around and re-request from the committed
            // offset. `release` is not needed: claims beyond the cursor are reset by assign().
            continue;
        }
        if shared.unknown_size && stream_plain {
            // The plain stream reached EOF: an unknown-size download is complete.
            return WorkerEnd::StreamEnded(pos);
        }
        // Stream exhausted without filling the assignment; re-request from current pos.
    }
}

#[derive(Debug)]
enum Command {
    Recycle,
    Pause,
    Resume,
    Cancel,
    SetLimit(Option<u64>),
}

fn spawn_worker(set: &mut JoinSet<(WorkerId, WorkerEnd)>, shared: &Arc<Shared>, w: WorkerId) {
    let assignment = shared.planner.lock().unwrap().assign(w, None);
    if let Some(a) = assignment {
        let s = shared.clone();
        set.spawn(async move {
            let end = worker(s, w, a).await;
            (w, end)
        });
    }
}

async fn supervise(
    shared: Arc<Shared>,
    mut cmds: mpsc::Receiver<Command>,
) -> Result<Outcome> {
    let n = shared.connections as WorkerId;
    let mut set: JoinSet<(WorkerId, WorkerEnd)> = JoinSet::new();
    let mut failures: HashMap<WorkerId, u32> = HashMap::new();
    for w in 0..n {
        spawn_worker(&mut set, &shared, w);
    }
    // Liveness watchdog: if every worker retires while the planner is still incomplete,
    // the JoinSet empties and `cmds.recv()` would otherwise block forever (the caller
    // still holds a Sender). A periodic tick detects that state and fails the download.
    let mut tick = tokio::time::interval(Duration::from_secs(1));

    loop {
        tokio::select! {
            Some(cmd) = cmds.recv() => {
                match cmd {
                    Command::Recycle => {
                        // 1. Cancel in-flight worker HTTP requests.
                        set.abort_all();
                        while set.join_next().await.is_some() {}
                        // 2. Drop uncommitted claims. Committed cursors stay on disk.
                        {
                            let mut p = shared.planner.lock().unwrap();
                            for w in 0..n { p.release(w); }
                        }
                        failures.clear();
                        // 3. Reassign the remainder over the SAME URI pool with fresh TCP
                        //    connections. No URI list is rebuilt or re-derived from a
                        //    daemon-held GID — this is the aria2-bug fix.
                        for w in 0..n {
                            spawn_worker(&mut set, &shared, w);
                        }
                    }
                    Command::Pause => {
                        shared.set_state(State::Paused);
                        let _ = shared.paused.send(true);
                    }
                    Command::Resume => {
                        let _ = shared.paused.send(false);
                        shared.set_state(State::Downloading);
                    }
                    Command::Cancel => {
                        let _ = shared.cancel_tx.send(true);
                        set.abort_all();
                        shared.set_state(State::Cancelled);
                        return Err(error::cancelled());
                    }
                    Command::SetLimit(rate) => shared.limiter.set(rate),
                }
            }
            Some(res) = set.join_next(), if !set.is_empty() => {
                // A task can also finish with a JoinError (panic/abort); ignore it and let
                // the liveness tick detect an empty set if nothing else can make progress.
                let Ok((w, end)) = res else { continue };
                if matches!(end, WorkerEnd::StreamEnded(_)) {
                    break; // plain stream at EOF: unknown-size download finished
                }
                if let WorkerEnd::Failed(msg) = &end
                    && shared.unknown_size
                {
                    // A single plain stream has no peer to take over. Any terminal worker
                    // failure (read timeout, exhausted retries, unexpected status) is fatal:
                    // record it so the final guard fails instead of renaming truncated bytes.
                    shared.set_error(msg);
                    break;
                }
                if !shared.unknown_size && shared.planner.lock().unwrap().is_complete() {
                    break;
                }
                let failed = matches!(end, WorkerEnd::Failed(_));
                if failed {
                    let count = failures.entry(w).or_default();
                    *count += 1;
                    if *count > MAX_RETRIES * 2 {
                        // THE 32 MiB BUG: a retired worker used to leave its planner segment
                        // assigned, so its uncommitted bytes were orphaned forever while
                        // `progress` still looked like 100%. Release the segment and start a
                        // replacement rather than losing those bytes.
                        failures.remove(&w);
                        shared.planner.lock().unwrap().release(w);
                        if shared.uris.all_failed() {
                            shared.set_error("all URIs failed");
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        spawn_worker(&mut set, &shared, w);
                        continue;
                    }
                } else {
                    failures.remove(&w);
                }
                spawn_worker(&mut set, &shared, w);
            }
            _ = tick.tick() => {
                if !shared.unknown_size && shared.planner.lock().unwrap().is_complete() {
                    break;
                }
                // A genuine stall (no committed byte for 30 s) is the only reason to fail
                // here — an empty JoinSet is not, because workers may have just retired
                // with segments that still need to be handed to replacements.
                if shared.last_progress.lock().unwrap().elapsed() > Duration::from_secs(30) {
                    shared.set_error("transfer stalled: no committed bytes for 30s");
                    break;
                }
                if set.is_empty() {
                    // Release any orphaned assignments and restart the pool.
                    {
                        let mut p = shared.planner.lock().unwrap();
                        for w in 0..n {
                            p.release(w);
                        }
                    }
                    for w in 0..n {
                        spawn_worker(&mut set, &shared, w);
                    }
                }
            }
            else => break,
        }
    }
    set.abort_all();

    let downloaded = if shared.unknown_size {
        shared.progress.load(Ordering::Relaxed)
    } else {
        planner_downloaded(&shared)
    };
    let total = if shared.unknown_size {
        downloaded
    } else {
        shared.planner.lock().unwrap().size()
    };

    if !shared.unknown_size && !shared.planner.lock().unwrap().is_complete() {
        let err = shared
            .info
            .lock()
            .unwrap()
            .error
            .clone()
            .unwrap_or_else(|| "all workers stopped before completion".into());
        shared.set_error(&err);
        shared.set_state(State::Failed);
        return Err(error::network(err));
    }
    if !shared.unknown_size && total > 0 && downloaded != total {
        let err = format!("size mismatch: {downloaded} of {total} bytes");
        shared.set_error(&err);
        shared.set_state(State::Failed);
        return Err(error::verification(err));
    }
    // An unknown-size supervisor can leave the loop for reasons other than genuine EOF:
    // "all URIs failed", "transfer stalled", or a terminal worker failure. Those paths
    // already called set_error(); without this guard they were ignored and a truncated
    // part file was renamed into place and reported as success. Genuine EOF leaves no
    // recorded error, so the normal unknown-size completion path is unchanged.
    if shared.unknown_size {
        let recorded = shared.info.lock().unwrap().error.clone();
        if let Some(err) = recorded {
            shared.set_state(State::Failed);
            return Err(error::network(err));
        }
    }

    shared.set_state(State::Verifying);
    // Snapshot the final state/segments on the async thread; the blocking task owns
    // them from here. Both guards are short-lived and dropped before any await.
    let state = shared.resume_state.lock().unwrap().clone();
    let segments: Vec<SavedSegment> = shared.planner.lock().unwrap().save();
    let final_args = FinalizeArgs {
        part_path: shared.part_path.clone(),
        dest: shared.dest.clone(),
        sidecar: state_path(&shared.dest),
        state,
        segments,
    };

    // F1: verify the PART file (where the bytes actually are), THEN rename. Verifying
    // `dest` before the rename either fails on a fresh download or hashes a stale file.
    if let Some(hash) = shared_resume_checksum(&shared) {
        match verify_file(shared.part_path.clone(), hash.clone()).await {
            Ok(true) => {}
            Ok(false) => {
                let err = format!("checksum mismatch: expected {}", hash.display());
                shared.set_error(&err);
                shared.set_state(State::Failed);
                return Err(error::checksum_mismatch(&hash.display()));
            }
            Err(e) => {
                shared.set_error(e.to_string());
                shared.set_state(State::Failed);
                return Err(e);
            }
        }
    }

    // Persist the final segment table and rename the part file off the async threads.
    tokio::task::spawn_blocking(move || finalize_blocking(final_args))
        .await
        .map_err(|e| error::verification(format!("finalize task failed: {e}")))?
        .map_err(Error::from)?;
    shared.progress.store(total, Ordering::Relaxed);
    shared.finished.store(true, Ordering::Relaxed);
    shared.set_state(State::Done);
    Ok(Outcome {
        success: true,
        error: None,
        path: Some(shared.dest.clone()),
        downloaded,
        total: Some(total),
    })
}

fn shared_resume_checksum(shared: &Shared) -> Option<Hash> {
    shared
        .resume_state
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|s| s.checksum.clone())
}

/// Owned inputs for the final sidecar save and part-file rename. No borrow of `Shared`
/// can be stored here, so a lock guard cannot accompany the blocking work.
struct FinalizeArgs {
    part_path: PathBuf,
    dest: PathBuf,
    sidecar: PathBuf,
    state: Option<ResumeState>,
    segments: Vec<SavedSegment>,
}

/// Persist the final segment table, rename the verified part into place, then drop the
/// sidecar so a later run does not "resume" a finished download.
fn finalize_blocking(args: FinalizeArgs) -> io::Result<()> {
    if let Some(mut state) = args.state {
        // `save` flushes the part before the atomic sidecar rename. Re-open the part
        // descriptor here: only owned data crosses into the blocking task.
        let part = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&args.part_path)?;
        let _ = state.save(&args.sidecar, args.segments, &part);
    }
    std::fs::rename(&args.part_path, &args.dest)?;
    let _ = std::fs::remove_file(&args.sidecar);
    Ok(())
}

/// Hash a completed file off the async threads: `spawn_blocking` keeps a Tokio worker free.
async fn verify_file(path: PathBuf, hash: Hash) -> Result<bool> {
    tokio::task::spawn_blocking(move || matches(&path, &hash))
        .await
        .map_err(|e| error::verification(format!("verification task failed: {e}")))?
        .map_err(Error::from)
}

/// A running download. `wait` consumes the JoinHandle exactly once.
pub struct Download {
    shared: Arc<Shared>,
    cmds: mpsc::Sender<Command>,
    task: Mutex<Option<JoinHandle<Result<Outcome>>>>,
}

impl Download {
    /// Probe the primary and each mirror in order, returning the first success and the
    /// URLs that failed. Mirror failover starts at the probe: a primary 5xx must fall
    /// through to the next candidate rather than aborting the transfer.
    pub(crate) async fn probe_candidates(
        client: &reqwest::Client,
        opts: &StartOptions,
    ) -> Result<(ProbeInfo, Vec<Url>)> {
        let mut candidates = Vec::with_capacity(1 + opts.mirrors.len());
        candidates.push(opts.url.clone());
        candidates.extend(opts.mirrors.iter().cloned());
        let mut probe_failed: Vec<Url> = Vec::new();
        let mut info: Option<ProbeInfo> = None;
        let mut last_err: Option<Error> = None;
        for candidate in &candidates {
            let cookie = opts.cookie_header.as_deref().filter(|_| {
                candidate
                    .host_str()
                    .is_some_and(|h| opts.cookie_hosts.iter().any(|c| c.eq_ignore_ascii_case(h)))
            });
            // A mirror candidate is a different host: never send the caller's
            // credentials to it during the probe either (reqwest only strips on
            // redirects, not on a direct GET to an alternate host).
            let scoped = probe::scope_headers(&opts.headers, opts.url.host_str(), candidate.host_str());
            match probe::probe(client, candidate.clone(), scoped.into_owned(), cookie).await {
                Ok(i) => {
                    info = Some(i);
                    break;
                }
                Err(e) => {
                    probe_failed.push(candidate.clone());
                    last_err = Some(e);
                }
            }
        }
        let info = info.ok_or_else(|| {
            last_err.unwrap_or_else(|| error::network("no URI available"))
        })?;
        Ok((info, probe_failed))
    }

    /// Probe (or resume), build the URI pool once, create the sparse part file, and start
    /// the supervisor. Must be called from within a Tokio runtime.
    pub async fn start(opts: StartOptions) -> Result<Self> {
        let client = probe::build_client(
            opts.proxy.as_deref(),
            opts.ip_family.as_deref(),
            CONNECT_TIMEOUT,
            opts.doh_endpoint.as_deref(),
        )?;
        let (info, probe_failed) = Self::probe_candidates(&client, &opts).await?;
        Self::start_with_probe(opts, client, info, probe_failed).await
    }

    /// Start a download from an already-computed probe result.
    ///
    /// The [`crate::DownloadEngine::plan`] → [`crate::DownloadEngine::download`] flow uses
    /// this so the target is probed exactly once; direct callers should prefer [`Self::start`].
    pub async fn start_with_probe(
        opts: StartOptions,
        client: reqwest::Client,
        info: ProbeInfo,
        probe_failed: Vec<Url>,
    ) -> Result<Self> {
        // F4: a server without Content-Length/Accept-Ranges is NOT an error. Use a single
        // plain GET (no Range), report total=None, and never claim a fictitious 100%.
        let unknown_size = info.size.is_none() || !info.resumable;
        let size = if unknown_size {
            UNKNOWN_SIZE
        } else {
            info.size.unwrap()
        };

        // F10: use the probe's server-announced checksum when the caller did not supply one,
        // and retain the Content-Disposition/URL filename in the resume state.
        let checksum = opts.checksum.clone().or_else(|| info.checksum.clone());
        let suggested_name = info.file_name.clone();

        let final_url = info.final_url.clone();
        let validators = info.validators.clone();

        // The jar is scoped to the EXACT hosts it was captured for (e.g. 127.0.0.1 only).
        // A 302 to localhost must never receive it, even though localhost is the final host.
        let cookie_hosts = opts.cookie_hosts.clone();

        let mut urls = vec![final_url.clone()];
        // Mirrors supplied by the caller; de-duplicated but never reordered or dropped.
        for m in &opts.mirrors {
            if !urls.contains(m) {
                urls.push(m.clone());
            }
        }
        let uris = Arc::new(UriPool::new(urls)?);
        for failed in &probe_failed {
            uris.mark_failed(failed);
        }

        let min_split = if opts.min_split > 0 {
            opts.min_split
        } else {
            DEFAULT_MIN_SPLIT
        };

        // Resume handling: a previously unknown-size download is restarted from byte 0
        // (its server does not support ranges), so no saved segment offsets are trusted.
        let mut resumed_state: Option<ResumeState> = None;
        if opts.resume {
            let sp = state_path(&opts.dest);
            let rs = ResumeState::load(&sp).map_err(error::invalid_state)?;
            if !part_path(&opts.dest).exists() {
                return Err(error::invalid_state("part file is missing"));
            }
            resumed_state = Some(rs);
        }
        let planner = if let Some(rs) = &resumed_state
            && !rs.unknown_size
        {
            Planner::resume(size, min_split, &rs.segments)
                .map_err(|_| error::invalid_state("saved segments do not tile the file"))?
        } else {
            Planner::new(size, min_split)
        };

        let part = part_path(&opts.dest);
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&part)?;
        if unknown_size {
            if let Some(rs) = &resumed_state
                && rs.unknown_size
            {
                file.set_len(0)?; // restart a no-range download from byte 0
            }
        } else if file.metadata()?.len() < size {
            file.set_len(size)?; // sparse, known size only
        }

        let resume_state = if let Some(mut rs) = resumed_state {
            rs.checksum = checksum.clone().or(rs.checksum);
            if unknown_size {
                rs.unknown_size = true;
                rs.size = 0;
                rs.segments.clear();
            }
            Some(rs)
        } else {
            let mut rs = ResumeState::new(opts.url.clone(), final_url, opts.dest.clone(), size, validators);
            rs.checksum = checksum.clone();
            rs.unknown_size = unknown_size;
            rs.suggested_name = Some(suggested_name);
            Some(rs)
        };
        let initial_cursors: Vec<SavedSegment> = planner.save();
        let downloaded = if unknown_size { 0 } else { planner.downloaded() };

        let (paused, _) = watch::channel(false);
        let shared = Arc::new(Shared {
            planner: Mutex::new(planner),
            progress: AtomicU64::new(downloaded),
            info: Mutex::new(StateInfo {
                state: State::Downloading,
                error: None,
            }),
            speed: Mutex::new(SpeedMeter::new()),
            limiter: Limiter::new(opts.rate_limit_bps),
            uris,
            client,
            headers: opts.headers.clone(),
            header_host: opts.url.host_str().map(str::to_owned),
            cookie_header: opts.cookie_header.clone(),
            cookie_hosts,
            finished: AtomicBool::new(false),
            last_progress: Mutex::new(Instant::now()),
            part: file,
            part_path: part,
            dest: opts.dest.clone(),
            resume_state: Mutex::new(resume_state),
            min_split,
            connections: if unknown_size { 1 } else { crate::clamp_connections(opts.connections) },
            unknown_size,
            last_save: Mutex::new(Instant::now()),
            paused,
            cancel_tx: watch::channel(false).0,
        });
        // Touch the sidecar immediately so a crash during the first segments is resumable.
        if let Some(rs) = shared.resume_state.lock().unwrap().as_mut() {
            let p = state_path(&opts.dest);
            let _ = rs.save(&p, initial_cursors, &shared.part);
        }

        let (tx, rx) = mpsc::channel(COMMANDS);
        let s = shared.clone();
        let task = tokio::spawn(async move { supervise(s, rx).await });
        Ok(Download {
            shared,
            cmds: tx,
            task: Mutex::new(Some(task)),
        })
    }

    /// Progress view. Called frequently by Python; holds locks only for a few reads.
    pub fn poll_snapshot(&self) -> Snapshot {
        self.shared.snapshot()
    }

    /// Recycle all sockets in process. Committed offsets and the URI pool are preserved.
    /// A no-Range single stream has nothing to resegment: aborting it would force a full
    /// re-GET of the committed prefix (the O(N^2) L1 defect), so it is a no-op here too.
    /// Terminal handles are a no-op so a late watchdog tick cannot turn a completed
    /// transfer into exit 130.
    pub async fn recycle_connections(&self) -> Result<()> {
        let terminal = matches!(
            self.shared.info.lock().unwrap().state,
            State::Done | State::Failed | State::Cancelled
        );
        if self.shared.unknown_size || terminal {
            return Ok(());
        }
        self.cmds
            .send(Command::Recycle)
            .await
            .map_err(|_| error::cancelled())
    }

    /// Pause all workers; committed bytes stay on disk.
    pub fn pause(&self) -> Result<()> {
        self.cmds.try_send(Command::Pause).map_err(|_| error::cancelled())
    }

    /// Resume workers after a [`Self::pause`].
    pub fn resume(&self) -> Result<()> {
        self.cmds.try_send(Command::Resume).map_err(|_| error::cancelled())
    }

    /// Cancel the transfer. The sidecar and part file are preserved for resume.
    pub fn cancel(&self) -> Result<()> {
        self.cmds.try_send(Command::Cancel).map_err(|_| error::cancelled())
    }

    /// Change the per-download rate limit while the transfer runs (`None` = unlimited).
    pub fn set_limit(&self, rate_bps: Option<u64>) -> Result<()> {
        self.cmds
            .try_send(Command::SetLimit(rate_bps))
            .map_err(|_| error::cancelled())
    }

    /// Stable URI pool snapshot (final URL first), for tests and introspection.
    pub fn uri_pool(&self) -> Vec<String> {
        self.shared.uris.urls()
    }

    /// Committed `(start, cursor, end)` per segment, for offset-preservation assertions.
    pub fn committed_offsets(&self) -> Vec<(u64, u64, u64)> {
        self.shared
            .planner
            .lock()
            .unwrap()
            .save()
            .into_iter()
            .map(|s| (s.start, s.cursor, s.end))
            .collect()
    }

    /// Wait for completion. Consumes the supervisor handle exactly once.
    pub async fn wait(&self) -> Result<Outcome> {
        let handle = self
            .task
            .lock()
            .unwrap()
            .take()
            .ok_or_else(|| error::invalid_state("wait() called more than once"))?;
        handle.await.map_err(|e| error::network(e.to_string()))?
    }

    /// The effective minimum split size in bytes.
    pub fn min_split(&self) -> u64 {
        self.shared.min_split
    }

    /// Number of URIs in the pool (final URL plus mirrors).
    pub fn uri_pool_len(&self) -> usize {
        self.shared.uris.len()
    }
}

#[cfg(test)]
mod tests {
    /// Compile-time proof that the inputs to `save_sidecar_blocking` are owned
    /// `Send + 'static` values, so they can cross into `spawn_blocking` without
    /// dragging a `MutexGuard` along. Behavioural proof: the owned data alone
    /// writes a byte-exact, loadable sidecar.
    #[test]
    fn sidecar_blocking_helper_is_owned_send_static_and_writes_loadable_sidecar() {
        fn assert_send_static<T: Send + 'static>(_: T) {}
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        let part = std::fs::File::create(dir.path().join("a.bin.pdl.part")).unwrap();
        let url: url::Url = "http://x/a.bin".parse().unwrap();
        let state = crate::state::ResumeState::new(
            url.clone(), url, dest.clone(), 4, crate::state::Validators::default(),
        );
        let segments = vec![crate::planner::SavedSegment { start: 0, cursor: 4, end: 4 }];
        let path = crate::naming::state_path(&dest);
        let mut expected = state.clone();
        expected.segments = segments.clone(); // save() records the segments it was given

        // Compile-time proof the inputs can cross into spawn_blocking.
        assert_send_static(state.clone());
        assert_send_static(segments.clone());
        assert_send_static(path.clone());
        assert_send_static(part.try_clone().unwrap());

        // Behavioural proof: owned data alone writes a byte-exact sidecar.
        crate::download::save_sidecar_blocking(
            state.clone(), path.clone(), segments.clone(), part,
        ).unwrap();
        let loaded = crate::state::ResumeState::load(&path).unwrap();
        assert_eq!(loaded, expected);
        assert_eq!(loaded.segments, segments);
    }

    /// Same owned inputs executed on Tokio's real blocking pool, exactly as
    /// `Shared::maybe_save` does. The helper signature has no `&Mutex`/`&Shared`
    /// parameter, so holding a guard across the fsync is structurally impossible.
    #[tokio::test]
    async fn sidecar_write_via_spawn_blocking_is_loadable() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        let part = std::fs::File::create(dir.path().join("a.bin.pdl.part")).unwrap();
        let url: url::Url = "http://x/a.bin".parse().unwrap();
        let state = crate::state::ResumeState::new(
            url.clone(), url, dest.clone(), 4, crate::state::Validators::default(),
        );
        let segments = vec![crate::planner::SavedSegment { start: 0, cursor: 4, end: 4 }];
        let path = crate::naming::state_path(&dest);

        let handle = tokio::task::spawn_blocking(move || {
            crate::download::save_sidecar_blocking(state, path.clone(), segments, part)?;
            Ok::<_, std::io::Error>(path)
        });
        let path = handle.await.unwrap().unwrap();
        assert_eq!(crate::state::ResumeState::load(&path).unwrap().downloaded(), 4);
    }
}
