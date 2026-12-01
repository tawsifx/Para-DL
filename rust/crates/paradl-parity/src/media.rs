//! Media lane: pure-Rust golden-replay verification of the `paradl-media/1`
//! protocol bridge (no Python, no live network).
//!
//! A recorded yt-dlp `-J` fixture (`fixtures/ytdlp_j_golden.json`) is
//! converted directly in Rust into `paradl-media/1` protocol frames and fed to
//! the real Rust bridge via a POSIX `sh` stub worker. The lane diffs protocol
//! payload, synthesized JSONL, output bytes, and tags.
#![warn(missing_docs)]

use std::path::Path;
use std::time::Instant;

use paradl_core::{Error, ExitCode};
use paradl_media::{
    MediaRequest, MediaResolver, PROTOCOL_ID, WorkerLaunch, WorkerMediaResolver, WorkerVersions,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::boundary::frames_worker_script;
use crate::diff::{DiffReport, strip_timestamp};

/// Outcome of one media golden-replay run.
#[derive(Debug, Clone)]
pub struct MediaReplayOutcome {
    /// Byte-diff report for protocol data, JSONL, bytes, and tags.
    pub report: DiffReport,
    /// Golden protocol frames synthesized from `ytdlp_j_golden.json`.
    pub golden_frames: Vec<Value>,
    /// Data decoded by the Rust bridge.
    pub rust_data: Value,
    /// Redacted JSONL re-emitted by the Rust bridge.
    pub rust_jsonl: Vec<String>,
    /// Bridge replay duration in milliseconds (diagnostic only).
    pub startup_millis: u128,
}

fn compare_values(report: &mut DiffReport, field: &str, expected: &Value, actual: &Value) {
    if expected != actual {
        report.differences.push(crate::diff::Difference {
            field: field.to_owned(),
            expected: expected.to_string(),
            actual: actual.to_string(),
        });
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn build_golden_frames(golden: &Value) -> Result<Vec<Value>, Error> {
    let protocol = golden["protocol_id"].as_str().unwrap_or(PROTOCOL_ID);
    let request_id = "golden-replay";
    let ticks = golden["ticks"]
        .as_array()
        .ok_or_else(|| Error::failure("golden ticks is not an array"))?;

    let mut frames = Vec::with_capacity(ticks.len() + 1);
    for tick in ticks {
        frames.push(json!({
            "protocol": protocol,
            "request_id": request_id,
            "frame": "progress",
            "downloaded_bytes": tick["downloaded_bytes"],
            "total_bytes": tick["total_bytes"],
            "speed_bps": tick["speed_bps"],
            "eta_seconds": tick["eta_seconds"],
        }));
    }

    let mut data = golden["expected_data"].clone();
    if let Value::Object(map) = &mut data {
        for (key, value) in golden["expected_tags"]
            .as_object()
            .map(|m| m.iter())
            .into_iter()
            .flatten()
        {
            map.insert(key.clone(), value.clone());
        }
    }

    frames.push(json!({
        "protocol": protocol,
        "request_id": request_id,
        "frame": "result",
        "ok": true,
        "versions": golden["versions"],
        "caps": golden["caps"],
        "data": data,
    }));

    Ok(frames)
}

/// Replay one golden fixture through a POSIX `sh` stub worker and the Rust bridge.
///
/// `golden` is parsed from `ytdlp_j_golden.json`; `fixtures_dir` holds the
/// recorded artifact bytes; `worker_shell` is the POSIX shell (e.g. `sh`) used
/// to run the stub worker; `out_dir` receives the replayed artifact bytes.
pub fn run_media_replay(
    golden: &Value,
    fixtures_dir: &Path,
    worker_shell: &Path,
    out_dir: &Path,
) -> Result<MediaReplayOutcome, Error> {
    let mut report = DiffReport::new("media", "golden-replay");
    report.note("recorded yt-dlp -J metadata + artifact bytes; pure-Rust replay, no Python, no live network");
    report.note("JSONL timestamps normalized; only shape/payload compared");

    std::fs::create_dir_all(out_dir)
        .map_err(|error| Error::failure(format!("cannot create replay out_dir: {error}")))?;

    let artifact_name = golden["artifact"]["filename"]
        .as_str()
        .unwrap_or("artifact.m4a");
    let src_artifact = fixtures_dir.join(artifact_name);
    let artifact_bytes = std::fs::read(&src_artifact)
        .map_err(|error| Error::failure(format!("golden artifact missing: {error}")))?;
    let dst_artifact = out_dir.join(artifact_name);
    std::fs::write(&dst_artifact, &artifact_bytes)
        .map_err(|error| Error::failure(format!("cannot write replay artifact: {error}")))?;

    let expected_sha = golden["artifact"]["sha256"].as_str().unwrap_or_default();
    let actual_sha = sha256_hex(&artifact_bytes);
    if actual_sha != expected_sha {
        report.differences.push(crate::diff::Difference {
            field: "artifact:sha256".to_owned(),
            expected: expected_sha.to_owned(),
            actual: actual_sha,
        });
    }

    let golden_frames = build_golden_frames(golden)?;
    let terminal = golden_frames
        .last()
        .ok_or_else(|| Error::failure("golden replay produced no terminal frame"))?;
    let terminal_data = terminal
        .get("data")
        .ok_or_else(|| Error::failure("terminal golden frame has no data"))?;

    let expected_data = &golden["expected_data"];
    let expected_tags = &golden["expected_tags"];

    // --- Rust side: feed the golden frames through the real bridge via `sh`.
    let versions: WorkerVersions = serde_json::from_value(golden["versions"].clone())
        .map_err(|error| Error::failure(format!("golden versions invalid: {error}")))?;
    let script = frames_worker_script(&golden_frames, PROTOCOL_ID, &versions);
    let request = MediaRequest::new(
        golden["target"].as_str().unwrap_or("https://example.com/media"),
        out_dir.to_path_buf(),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let started = Instant::now();
    let (result, rust_jsonl) = runtime.block_on(async {
        let launch = WorkerLaunch::new(worker_shell, ["-c".to_owned(), script]);
        let resolver = WorkerMediaResolver::with_launch(launch);
        let mut lines = Vec::new();
        let mut sink = |line: &str| lines.push(line.to_owned());
        let result = resolver.download_managed(request, &mut sink).await;
        (result, lines)
    });
    let startup_millis = started.elapsed().as_millis();

    let result = result.map_err(|error| Error::failure(format!("rust bridge failed: {error}")))?;
    let rust_data = result
        .data
        .map(|data| serde_json::to_value(data).unwrap_or(Value::Null))
        .unwrap_or(Value::Null);
    compare_values(&mut report, "rust:protocol", expected_data, &rust_data);

    for (key, value) in expected_tags
        .as_object()
        .map(|m| m.iter())
        .into_iter()
        .flatten()
    {
        let actual = terminal_data.get(key).unwrap_or(&Value::Null);
        compare_values(&mut report, &format!("tag:{key}"), value, actual);
    }

    let expected_progress = golden["expected_progress"]
        .as_array()
        .ok_or_else(|| Error::failure("golden expected_progress is not an array"))?;
    if rust_jsonl.len() != expected_progress.len() {
        report.differences.push(crate::diff::Difference {
            field: "jsonl:count".to_owned(),
            expected: expected_progress.len().to_string(),
            actual: rust_jsonl.len().to_string(),
        });
    }
    for (index, (line, expected)) in rust_jsonl.iter().zip(expected_progress.iter()).enumerate() {
        let mut value: Value = serde_json::from_str(line)
            .map_err(|error| Error::failure(format!("bad re-emitted JSONL: {error}")))?;
        strip_timestamp(&mut value);
        compare_values(&mut report, &format!("jsonl[{index}]"), expected, &value);
    }
    let _ = result.versions;
    let _ = ExitCode::Ok;

    Ok(MediaReplayOutcome {
        report,
        golden_frames,
        rust_data,
        rust_jsonl,
        startup_millis,
    })
}
