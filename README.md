<p align="center">
  <img src="site/assets/paradl-cover.png" alt="paraDL — 16-Channel Pure-Rust Download Manager & CLI" width="100%" />
</p>

# parallel-dl (`paradl`)

[![GitHub Release](https://img.shields.io/github/v/release/tawsifx/Para-DL?sort=semver)](https://github.com/tawsifx/Para-DL/releases/latest)
[![CI](https://github.com/tawsifx/Para-DL/actions/workflows/ci.yml/badge.svg)](https://github.com/tawsifx/Para-DL/actions/workflows/ci.yml)
[![Rust 1.98+](https://img.shields.io/badge/rust-1.98+-orange.svg)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)
[![Platform: macOS | Windows | Linux](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%2010%2F11%20%7C%20Linux-brightgreen.svg)]()
[![Architecture: x64 & ARM64](https://img.shields.io/badge/arch-x64%20%7C%20ARM64-blue.svg)]()

> **Fast, GUI-first 16-channel download manager & CLI in pure Rust** — bypasses ISP throttling with an adaptive anti-throttle watchdog, SHA-256 checksum verification, and native support for GitHub Releases, Hugging Face models, Homebrew, pip, Apple IPSW, and media extraction on macOS, Windows, and Linux.
>
> **Website & Direct Downloads (`.exe` / `.dmg`):** [paradl.pages.dev](https://paradl.pages.dev)

`parallel-dl` (`paraDL`) ships as a **Ghibli-themed Desktop GUI**—a native **SwiftUI macOS app** (`paraDL.app`), a **WebView2-powered Windows Setup Wizard & Desktop App** (`paraDL-GUI.exe`), and a **Linux Operate-mode UI** (`paradl-gui` / `paradl gui`)—with the **`paradl` & `parallel-dl` CLI bundled inside**. Every desktop installer gives you both the visual download manager and the full 16-channel terminal engine with zero Python dependency.

---

## Features

| Feature | What it does |
|---------|--------------|
| **16-Channel Parallel Engine** | Native in-process Rust (`paradl-engine`) engine splits HTTP(S) transfers into up to 16 concurrent range streams. A legacy aria2 backend is available via `--engine aria2`. |
| **Anti-Throttle Watchdog** | Detects ISP shaping and recycles connections in-process (no daemon restart) to restore full speed. On no-Range single-stream servers it stays active for telemetry but does not cycle sockets. |
| **SHA-256 Verification** | Cryptographically validates every download before writing to disk. |
| **Cross-Platform** | Native macOS (Apple Silicon & Intel), Windows 10/11 (x64), and Linux (x64) binaries. |
| **Python Packages** | `paradl pip install <pkg>` / `pip upgrade <pkg>` — prefetches the wheelhouse (root + transitive wheels) with 16 channels, then installs offline via `uv` (or `python -m pip`). |
| **Homebrew Formulae** | `paradl brew install <formula>` / `upgrade` / `update` — prefetches verified bottles into Homebrew's cache, then pours non-interactively. |
| **GitHub Releases** | `paradl install <owner/repo>` — downloads, verifies SHA-256 checksums, and installs release binaries. |
| **Media & Audio** | Pure-Rust `yt-dlp-rs` worker (`paradl-media/1`) for YouTube/media downloads, ID3 tagging, cover art, and 256kbps AAC extraction. |
| **Hugging Face Models** | `hf:` prefixed downloads for GGUF weights, safetensors, and AI models. |
| **Apple IPSW Firmware** | `ipsw:` prefixed downloads with TSS signature verification. |
| **REST API** | `paradl server` — built-in Rust API server (opt-in `api` feature) with task CRUD (mirrors Gopeed's MCP set). |
| **Terminal UI** | `paradl tui` — built-in Rust terminal download manager (opt-in `tui` feature) with progress bars and categories. |
| **Download History** | `paradl history` — searchable, filterable SQLite-backed download log. |

---

## Installation

`paradl` and `parallel-dl` are **the same native Rust binary** — no Python runtime, Node.js, or external daemon is required.

### Option 1: Desktop Installer — GUI + Bundled CLI (macOS / Windows / Linux)

Download the latest `.dmg` or `.exe` package (each includes both the Desktop GUI and the `paradl` / `parallel-dl` CLI) from the [**paraDL Website**](https://paradl.pages.dev/#downloads) or [**GitHub Releases**](https://github.com/tawsifx/Para-DL/releases/latest):

| Platform | Architecture | Asset | Contents |
|----------|--------------|-------|----------|
| **Windows** | x64 | `paradl-v*-windows-x86_64.exe` | Ghibli-themed animated WebView2 installer (`paraDL-GUI.exe` + `paradl.exe` added to `PATH`) |
| **macOS** | Apple Silicon (ARM64) | `paradl-v*-macos-arm64.dmg` | Native SwiftUI `paraDL.app` + `paradl-gui` + bundled CLI (`Install CLI.command`) |
| **macOS** | Intel (x86_64) | `paradl-v*-macos-x86_64.dmg` | Native SwiftUI `paraDL.app` + `paradl-gui` + bundled CLI (`Install CLI.command`) |
| **Linux** | x64 (`.deb`) | `paradl-v*-linux-x86_64.deb` | `paradl-gui` + `paradl` / `parallel-dl` + `.desktop` entry |
| **Linux** | x64 (`.tar.gz`) | `paradl-v*-linux-x86_64.tar.gz` | `paradl-gui` + `paradl` / `parallel-dl` |

If you already have `paradl` installed, you can self-update or install from GitHub Releases directly:

```bash
paradl install tawsifx/Para-DL
```

### Option 2: Via Homebrew (macOS)

```bash
brew tap tawsifx/tap
brew install parallel-dl
```

This builds and installs the pure-Rust `paradl` binary (symlinked as `parallel-dl`) alongside the `yt-dlp-rs` media worker into `bin/` — zero Python required.

### Option 3: Local install script (macOS / Linux / Windows)

```bash
# macOS / Linux — builds paradl + yt-dlp-rs (if present)
./scripts/install-local.sh

# Non-media only: skip yt-dlp-rs
PARADL_SKIP_MEDIA=1 ./scripts/install-local.sh

# Windows (PowerShell):
#   .\scripts\install-local.ps1
#   $env:PARADL_SKIP_MEDIA = "1"; .\scripts\install-local.ps1
```

Both scripts install `paradl` and the `parallel-dl` alias into `PARADL_BIN_DIR` (default `~/.local/bin`, or `%USERPROFILE%\.local\bin` on Windows).

### Option 4: Build from source

Requires the Rust toolchain (1.98+). The distribution build enables the `media` feature so the binary can invoke the `yt-dlp-rs` worker for media routes:

```bash
cd rust
cargo build --release --bin paradl --features media
# binary: rust/target/release/paradl
# verify: rust/target/release/paradl doctor   -> "media enabled  yes"
```

For a media-free build, omit `--features media`: `cargo build --release --bin paradl`. `paradl doctor` then reports `media enabled  no`. The `tui` and `api` features remain opt-in.

### Prerequisites

HTTP(S) downloads use the native Rust engine built into the binary — no external download daemon is needed. [`aria2`](https://aria2.github.io/) is only required if you force `--engine aria2` or download torrents/magnets/metalinks. [`ffmpeg`](https://ffmpeg.org/) (and optionally `deno` for JS challenges) is only used by media routes:

- **Windows:** `winget install Gyan.FFmpeg` (add `aria2.aria2` only for the legacy engine / torrents)
- **macOS:** `brew install ffmpeg` (add `aria2` only for the legacy engine / torrents)

Verify the install:

```bash
paradl --version
paradl doctor
```

### Media routes (`yt-dlp-rs`)

Media extraction uses the pure-Rust [`yt-dlp-rs`](https://github.com/tawsifx/yt-dlp-rs) worker binary invoked as `yt-dlp-rs --paradl-worker` over the versioned `paradl-media/1` protocol. It is auto-discovered next to `paradl`, on `PATH`, or via `PARADL_MEDIA_WORKER`:

```bash
export PARADL_MEDIA_WORKER=/path/to/yt-dlp-rs
paradl doctor
```

If `yt-dlp-rs` is absent, media routes fail closed with exit code `4` while all non-media routes keep working.

---

## Quick Start

### Download a large file

```bash
paradl "https://releases.ubuntu.com/24.04/ubuntu-24.04.1-desktop-amd64.iso" -o ./downloads
```

> **GitHub archive URLs:** `codeload.github.com` ignores `Range`, so a plain `/archive/` URL is a single stream. `paradl` auto-routes these through a Range-capable mirror so they can use all 16 channels, keeping the canonical URL as failover. Override the mirror with `PARADL_GITHUB_ARCHIVE_MIRROR` (default `https://gh-proxy.com/`); set it to an empty string to disable acceleration.
>
> **Other no-Range servers:** `paradl` detects them up-front, downloads in a single stream, and keeps the watchdog active for telemetry only (no socket cycling — those servers reject mid-stream resume). Parallel chunking is impossible on such URLs regardless of downloader.

### Download with custom channel count

```bash
paradl "https://example.com/large-file.zip" -c 16 -o ./downloads
```

### Install a Python package

```bash
paradl pip install requests
paradl pip install fastapi
paradl pip upgrade requests
```

`paradl pip` resolves the package and its transitive dependencies, downloads the
wheels into a temporary wheelhouse with up to 16 parallel channels, verifies
their SHA-256 digests, then runs `uv pip install --no-index --find-links
<wheelhouse>` (falling back to `python -m pip`). An active `VIRTUAL_ENV` is
honoured; without `uv` or a Python interpreter the command fails with exit code
4 and an actionable message.

### Install a Homebrew formula

```bash
paradl brew install wget
paradl brew upgrade wget
paradl brew update
```

`paradl brew` resolves the bottle and its uninstalled dependencies, prefetches
them into Homebrew's download cache, verifies digests, then pours with
`NONINTERACTIVE=1 HOMEBREW_NO_AUTO_UPDATE=1 brew install` while displaying
live progress bars. `brew upgrade` without a formula upgrades all outdated
formulae; `brew update` refreshes the metadata catalog. Both need `brew` on `PATH`.

### Install a GitHub release binary

```bash
paradl install BurntSushi/ripgrep
paradl install astral-sh/uv
```

### Download media (YouTube, etc.)

```bash
# Audio track (256kbps AAC, ID3 tagged)
paradl "Song Title Artist Name" -o ./music

# High-res video with subtitles
paradl -v -Q 4k --subs "https://youtube.com/watch?v=..." -o ./videos
```

### Download a Hugging Face model

```bash
paradl "hf:TheBloke/Llama-2-7B-GGUF" --asset "*Q4_K_M.gguf" -o ./models
```

### Download Apple IPSW firmware

```bash
paradl ipsw:iPhone14,5 -o ./downloads
paradl "ipsw:iPhone 16 Pro" -o ./downloads
```

### Import cURL from browser DevTools

```bash
paradl --clipboard -o ./downloads
```

---

## Diagnostics & History

```bash
# Check toolchain, platform utilities, and security status
paradl doctor

# Probe server range support and speed across 1, 4, 16 connections
paradl netprobe "https://example.com/large-file.bin"

# View recent download history
paradl history

# Search history
paradl history --search ubuntu --limit 20

# Re-download a previous entry by ID
paradl resume --from-history 42 -o ~/Downloads
```

---

## REST API Server

Start the built-in local API server for programmatic control. It is an opt-in
Rust feature — build with `cargo build --release --features api` (or use a
release that enables it):

```bash
paradl server
```

Default: `http://127.0.0.1:8000`

Endpoints:

| Method | Endpoint | Description |
|--------|----------|-------------|
| `POST` | `/resolve` | Classify a target without downloading |
| `POST` | `/tasks` | Create and queue a download task |
| `GET` | `/tasks` | List all tasks with status & progress |
| `GET` | `/tasks/{id}` | Get a single task's details |
| `POST` | `/tasks/{id}/pause` | Pause a task |
| `POST` | `/tasks/{id}/resume` | Resume a paused/failed task |
| `DELETE` | `/tasks/{id}` | Cancel and remove a task |

Example:

```bash
curl -X POST http://127.0.0.1:8000/tasks \
  -H "Content-Type: application/json" \
  -d '{"target": "https://releases.ubuntu.com/24.04/ubuntu-24.04.1-desktop-amd64.iso", "connections": 16}'
```

---

## Terminal UI

A visual download manager inside your terminal (built-in Rust `tui` feature;
build with `cargo build --release --features tui`):

```bash
paradl tui
```

Features: task list with progress bars, pause/resume/delete, categories, search, and a persistent SQLite queue.

---

## Engine selection

`paradl` picks a transfer backend per target:

- **HTTP(S)** uses the native Rust engine (`paradl-engine`) by default (`--engine rust`).
- `--engine aria2` selects the legacy JSON-RPC daemon backend.
- **Torrents, magnets, and metalinks** are always delegated to aria2, regardless of selection.

The native engine is compiled into the binary; `paradl doctor` reports engine
status. Python is never spawned on HTTP(S), GitHub, Hugging Face, IPSW, PyPI,
Brew, or other non-media routes.

---

## Configuration

| Environment Variable | Description | Default |
|----------------------|-------------|---------|
| `PARADL_HOME` | Config & data directory | `~/.config/paradl` (macOS/Linux) <br> `%LOCALAPPDATA%\paradl` (Windows) |
| `PARADL_GITHUB_ARCHIVE_MIRROR` | Range-capable mirror prefix for GitHub `/archive/` URLs (empty disables acceleration) | `https://gh-proxy.com/` |
| `PARADL_MEDIA_WORKER` | Path to the pure-Rust `yt-dlp-rs` media worker binary | auto-discovered next to `paradl`, on `PATH`, or `~/.local/bin/yt-dlp-rs` |

---

## Contributor setup

The core engine and CLI live in the pure-Rust Cargo workspace under `rust/`, and the native macOS SwiftUI app lives under `macos/`:

```bash
cd rust
cargo build --all
cargo test --all
cargo clippy --all -- -D warnings

# macOS native SwiftUI app
swift build --package-path macos -c release
```

---

## CLI Entry Points

Both commands are the **same native Rust binary** — there are no Python console
scripts and no `parallel-dl.py` shim:

- `paradl` — primary command
- `parallel-dl` — full-name alias (symlink to the same binary)

`paradl --version` prints `parallel-dl (paradl) v1.2.0` for either name.

---

## License

MIT License. See [LICENSE](LICENSE) for details.