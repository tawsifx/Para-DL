# paraDL GUI Implementation Plan

## Goal
Build a cross-platform GUI for `paraDL` (`paradl gui` / `paradl-gui` binary), inspired by **MisterDownloadManager**'s high-density, IDM-style productivity workflow and designed under Impeccable's **Operate** mode (`operate.md` + `craft-floor.md`).

## Architecture Choice
**Embedded Rust WebView (`tao` + `wry`) backed by `paradl-api` (Axum) + `paradl-engine` + `paradl-store`:**
- **New crate:** `rust/crates/paradl-gui` (with `paradl gui` subcommand wired into `paradl-cli` / `paradl`, plus standalone `paradl-gui` binary).
- **Backend (`paradl-api` extensions):**
  - Serve embedded static UI assets (`index.html`, `app.css`, `app.js`) on `127.0.0.1:<ephemeral-port>`.
  - Extend `paradl-api` with:
    - `GET /events` (SSE stream for live per-task speed, downloaded bytes, 16-channel progress, and watchdog cycle events).
    - `GET /history` (reads SQLite `history.db` via `paradl-store`).
    - `GET /doctor` (returns `DoctorReport` JSON).
    - `POST /tasks/{id}/open` (opens containing folder in Finder/Explorer/xdg-open).
- **Frontend (Operate mode, Restrained palette, inspired by MisterDownloadManager):**
  - **Top Action Toolbar:** `+ Add URL / Target` (inline/expandable capture bar—no modal by default), `Resume`, `Pause`, `Delete`, `Clear Finished`, connection count selector (`1–16`), and `Doctor / Settings` drawer.
  - **Left Category Sidebar:**
    - Status filters: `All Downloads`, `Active`, `Queued`, `Finished`, `Failed`
    - File-type categories (MDM-style): `Compressed`, `Documents`, `Media & Audio`, `Programs & Packages`, `AI Models (HF)`
  - **Main Transfer Table:** High-density, sortable tabular view (`tabular-nums`) with Checkbox, Filename + Route badge, Size, Progress bar + %, Speed, ETA, Status.
  - **Bottom Channel & Watchdog Inspector:**
    - Live **16-channel segment bar** for the selected task
    - **p90 Watchdog** state & socket-recycle counter
    - **SHA-256** verification status & target path

## Verification Plan
1. `cargo test --manifest-path rust/Cargo.toml -p paradl-api -p paradl-gui -p paradl-cli -p paradl`
2. `impeccable detect --json rust/crates/paradl-gui/ui/index.html rust/crates/paradl-gui/ui/app.css rust/crates/paradl-gui/ui/app.js` (0 findings).
3. Launch `paradl gui --web` / `paradl-gui` and verify task creation, pause/resume, SSE live updates, and history loading.
