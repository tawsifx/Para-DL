//! Discover the `yt-dlp-rs` binary that hosts the one-shot media worker.
//!
//! Precedence: explicit `override_path` > `PARADL_MEDIA_WORKER` > exe-relative
//! (`exe_dir/yt-dlp-rs`, `parent/libexec/yt-dlp-rs`, `parent/bin/yt-dlp-rs`) >
//! `PATH` lookup > per-user / Homebrew data directories. The discovered program
//! is validated before use; an invalid explicit override is an error rather
//! than a silent fallback.

use std::path::{Path, PathBuf};

use paradl_core::{Error, get_paradl_home};

/// Environment variable that overrides media worker binary discovery.
pub const MEDIA_WORKER_ENV: &str = "PARADL_MEDIA_WORKER";

/// Worker binary name invoked as `yt-dlp-rs --paradl-worker`.
pub const WORKER_BINARY: &str = "yt-dlp-rs";

/// Flag passed to `yt-dlp-rs` to start the `paradl-media/1` worker mode.
pub const WORKER_FLAG: &str = "--paradl-worker";

/// Exact command used to launch the worker.
///
/// [`WorkerLaunch::discovered`] uses `--paradl-worker`; embeddings and tests
/// may pass an explicit program and argument vector instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerLaunch {
    /// Worker executable (or a test stub).
    pub program: PathBuf,
    /// Arguments passed to the program.
    pub args: Vec<String>,
}

impl WorkerLaunch {
    /// Discover `yt-dlp-rs` and use the standard `--paradl-worker` invocation.
    pub fn discovered() -> Result<Self, Error> {
        Ok(Self::rust_worker(discover_worker(None)?))
    }

    /// Launch `program --paradl-worker` with an explicit `yt-dlp-rs` binary path.
    pub fn rust_worker(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: vec![WORKER_FLAG.to_owned()],
        }
    }

    /// Launch an explicit program with explicit arguments.
    ///
    /// This is the test/embedding seam: e.g. `WorkerLaunch::new("sh",
    /// ["-c", script])` starts a stub worker that emits canned frames.
    pub fn new(program: impl Into<PathBuf>, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }
}

/// Resolve the `yt-dlp-rs` worker binary using the mandated precedence.
///
/// Precedence:
/// 1. Explicit `override_path` (used by embeddings)
/// 2. [`MEDIA_WORKER_ENV`] (`PARADL_MEDIA_WORKER`)
/// 3. Exe-relative (`exe_dir/yt-dlp-rs`, `parent/libexec/yt-dlp-rs`, `parent/bin/yt-dlp-rs`)
/// 4. `PATH` lookup for `yt-dlp-rs`
/// 5. Data directories (`~/.local/bin/yt-dlp-rs`, `get_paradl_home()/bin/yt-dlp-rs`, `/opt/homebrew/bin/yt-dlp-rs`)
///
/// A missing binary is a missing dependency (exit `4`) with install guidance;
/// non-media paths never call this function.
pub fn discover_worker(override_path: Option<&Path>) -> Result<PathBuf, Error> {
    if let Some(path) = override_path {
        return resolve_worker_path(path).ok_or_else(|| {
            Error::missing_dependency(format!(
                "media worker `{WORKER_BINARY}` not found at explicit path: {}",
                path.display()
            ))
        });
    }

    if let Some(value) = std::env::var_os(MEDIA_WORKER_ENV) {
        let path = PathBuf::from(value);
        return resolve_worker_path(&path).ok_or_else(|| {
            Error::missing_dependency(format!(
                "{MEDIA_WORKER_ENV} does not point to an executable `{WORKER_BINARY}` binary: {}",
                path.display()
            ))
        });
    }

    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        for candidate in exe_relative_candidates(directory) {
            if let Some(worker) = resolve_worker_path(&candidate) {
                return Ok(worker);
            }
        }
    }

    if let Some(worker) = find_in_path(WORKER_BINARY) {
        return Ok(worker);
    }

    for candidate in data_dir_candidates() {
        if let Some(worker) = resolve_worker_path(&candidate) {
            return Ok(worker);
        }
    }

    Err(Error::missing_dependency(format!(
        "media worker `{WORKER_BINARY}` not found; install {WORKER_BINARY} or set {MEDIA_WORKER_ENV}"
    )))
}

fn resolve_worker_path(path: &Path) -> Option<PathBuf> {
    if path.is_file() && is_executable(path) {
        return Some(path.to_path_buf());
    }
    None
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

fn exe_relative_candidates(exe_dir: &Path) -> Vec<PathBuf> {
    let parent = exe_dir.parent().unwrap_or(exe_dir);
    vec![
        exe_dir.join(WORKER_BINARY),
        parent.join("libexec").join(WORKER_BINARY),
        parent.join("bin").join(WORKER_BINARY),
    ]
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if let Some(found) = resolve_worker_path(&candidate) {
            return Some(found);
        }
    }
    None
}

fn data_dir_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        candidates.push(home.join(".local/bin").join(WORKER_BINARY));
    }
    candidates.push(get_paradl_home().join("bin").join(WORKER_BINARY));
    candidates.push(PathBuf::from("/opt/homebrew/bin").join(WORKER_BINARY));
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_launch_defaults_to_paradl_worker_flag() {
        let launch = WorkerLaunch::rust_worker("/usr/local/bin/yt-dlp-rs");
        assert_eq!(launch.program, Path::new("/usr/local/bin/yt-dlp-rs"));
        assert_eq!(launch.args, [WORKER_FLAG]);
    }

    #[test]
    fn explicit_bad_worker_path_fails_closed() {
        let error = discover_worker(Some(Path::new("/definitely/not/a/yt-dlp-rs"))).unwrap_err();
        assert_eq!(error.exit_code().as_i32(), 4);
    }

    #[test]
    fn constants_match_contract() {
        assert_eq!(MEDIA_WORKER_ENV, "PARADL_MEDIA_WORKER");
        assert_eq!(WORKER_BINARY, "yt-dlp-rs");
        assert_eq!(WORKER_FLAG, "--paradl-worker");
    }
}
