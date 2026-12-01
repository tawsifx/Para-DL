# paraDL Rust framework

A Cargo workspace of pure-Rust crates (`1.1.0`) and a thin native `paradl`
binary. All paths — including downloads, history, queue, throttle diagnostics,
hashing, extraction, and media routing — are pure Rust with **zero Python
dependency**.

Media extraction is delegated to the pure-Rust
[`yt-dlp-rs`](https://github.com/tawsifx/yt-dlp-rs) worker binary invoked as
`yt-dlp-rs --paradl-worker` over the versioned `paradl-media/1` JSON-lines
protocol.

## Quickstart: CLI

```sh
cd rust
cargo build --release -p paradl      # -> rust/target/release/paradl

./target/release/paradl --version    # parallel-dl (paradl) v1.1.0
./target/release/paradl --help
./target/release/paradl doctor       # deterministic, Python-free diagnostics
./target/release/paradl doctor --json
./target/release/paradl https://example.com/file.zip -o ./downloads
./target/release/paradl pip install requests          # wheelhouse prefetch → offline install
./target/release/paradl brew install wget             # bottle prefetch → non-interactive pour
```

The binary also answers to `parallel-dl` (same command, installed as a second
name by the Formula / install scripts). Optional Cargo features are
`media`, `api`, `tui`, `platform-macos`, `platform-windows`; the default build
needs no optional system tools:

```sh
cargo build --release -p paradl --features media,tui
```

Exit codes: `0` success, `1` failure, `2` usage, `3` verification failure,
`4` missing dependency (including media handshake failures), `130`
interruption — all owned by `paradl_core::Error` / `ExitCode`.

## Quickstart: library use

Every crate is published with crate-level docs, a `README.md`, and a runnable
example. Add the crates you need from crates.io (or by path in this workspace):

```toml
[dependencies]
paradl-core = "1.0"
paradl-app = "1.0"
```

Byte-exact helpers and the single error/exit-code model (`paradl-core`):

```rust
use paradl_core::{Error, ExitCode, parse_rate, sanitize_filename};

assert_eq!(parse_rate("1M").unwrap(), 1024.0 * 1024.0);
assert_eq!(sanitize_filename("CON"), "_CON");
assert_eq!(Error::usage("bad flag").exit_code(), ExitCode::Usage);
```

Orchestrating a command through the public app seam (`paradl-app`):

```rust
use paradl_app::{App, DoctorReport};
use paradl_cli::{Cli, Command, Dispatch, ParseOutcome};

let report = DoctorReport::collect(false);
assert!(!report.python_probed); // non-media diagnostics never probe Python
let ParseOutcome::Command(cli) = Cli::parse_command_line(vec!["doctor".into()]).unwrap() else {
    unreachable!()
};
let command = Command::from_cli(&cli).unwrap();
assert_eq!(App::new_offline().handle(&command, &cli), paradl_cli::ExitCode::Ok);
```

Run the crate tours to see more of the public API:

```sh
cargo run -p paradl-core --example basics
cargo run -p paradl-ui --example plain_progress
cargo run -p paradl-ui --example tui_preview --features paradl-ui/tui
```

## Optional media setup

Media routes are off by default. To enable them, build the binary with the
`media` feature and place the pure-Rust `yt-dlp-rs` worker binary alongside
`paradl`, on `PATH`, or at `PARADL_MEDIA_WORKER`:

```sh
# 1. Build with media support
cd rust && cargo build --release -p paradl --features media && cd ..

# 2. Point PARADL_MEDIA_WORKER at yt-dlp-rs (optional if beside paradl or on PATH)
export PARADL_MEDIA_WORKER="/path/to/yt-dlp-rs"
```

`yt-dlp-rs --paradl-worker` is spawned per media operation over
`paradl-media/1`. If the worker is missing or incompatible, media routes fail
closed with exit `4` and a clear diagnostic; non-media routes keep working.

The install scripts (`scripts/install-local.sh` / `.ps1`) and the Homebrew
Formula automate this layout (`paradl`, `parallel-dl`, and `yt-dlp-rs` in
`bin/`). `PARADL_SKIP_MEDIA=1` performs a non-media-only install.

## Workspace layout

| Path | Role |
|---|---|
| `crates/paradl-core` | models, helpers, config, paths, clock, `Error`→`ExitCode` |
| `crates/paradl-store` | `history.db` v4, WAL, device+inode guard |
| `crates/paradl-net` / `paradl-engine` | HTTP/DNS/routing, site resolvers, transfer engine |
| `crates/paradl-package` | pip/brew install engines: resolve → prefetch → verify → install offline |
| `crates/paradl-watchdog` / `paradl-throttle` | anti-throttle state machine, classifier/reports |
| `crates/paradl-postproc` / `paradl-platform` | checksums/archive/ADB, OS metadata/keychain |
| `crates/paradl-resilience` / `paradl-events` | queue/hooks/auth, the sole JSONL emitter |
| `crates/paradl-ui` / `paradl-api` | progress/TUI, optional axum server |
| `crates/paradl-media` | Rust protocol client only — no extractor logic |
| `crates/paradl-cli` / `paradl-app` / `paradl` | parser, orchestration, thin binary |
| `crates/paradl-oracle` / `paradl-parity` | dev-only golden fixtures and 3-lane harness |

## Build / test

```sh
cd rust
cargo test --all
cargo clippy --all -- -D warnings
cargo doc --no-deps && cargo test --doc
cargo build --all --all-features
cargo build --all --no-default-features
```

MSRV: Rust 1.98 (edition 2024).

See the repository [CHANGELOG.md](../CHANGELOG.md) and
`docs/superpowers/framework-charter.md` for the release and architecture policy.
