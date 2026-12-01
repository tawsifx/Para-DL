//! Real-worker integration test: drives `yt-dlp-rs --paradl-worker` end to end.
//!
//! The stub tests in `tests/worker.rs` intentionally ignore `out_dir`, which
//! is how empty-`out_dir` defects can stay hidden: the real worker validates a
//! non-empty `out_dir` for **every** op (including `claims`). This test uses
//! the actual `yt-dlp-rs` worker binary so the Rust client must send a real
//! absolute path and parse real `paradl-media/1` frames.
//!
//! Run (from the worktree root, or anywhere cargo reaches this crate):
//!
//! ```bash
//! cargo test -p paradl-media --test real_worker -- --nocapture
//! ```
//!
//! Set `PARADL_TEST_MEDIA_WORKER` to override the `yt-dlp-rs` binary path.

use std::path::{Path, PathBuf};

use paradl_media::{MediaResolver, WorkerLaunch, WorkerMediaResolver, discover_worker};

fn find_worker_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PARADL_TEST_MEDIA_WORKER") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let dev_release = Path::new("/Users/tawsifx/yt-dlp-rs/rust/app/target/release/yt-dlp-rs");
    if dev_release.is_file() {
        return Some(dev_release.to_path_buf());
    }
    discover_worker(None).ok()
}

#[tokio::test]
async fn real_worker_claims_youtube_and_declines_plain_url() {
    let Some(worker) = find_worker_binary() else {
        eprintln!(
            "SKIP: yt-dlp-rs worker binary not found; set PARADL_TEST_MEDIA_WORKER"
        );
        return;
    };

    let resolver = WorkerMediaResolver::with_launch(WorkerLaunch::rust_worker(&worker));

    let claimed_youtube = resolver
        .claims("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        .await
        .expect("non-empty absolute out_dir must be accepted and claims result must parse");
    assert!(
        claimed_youtube,
        "a YouTube watch URL must be claimed by yt-dlp-rs"
    );

    let claimed_plain = resolver
        .claims("https://example.com/archive.tar.gz")
        .await
        .expect("claims for plain non-media URL must parse cleanly");
    assert!(
        !claimed_plain,
        "a plain non-media URL must not be claimed by yt-dlp-rs"
    );
}
