#!/usr/bin/env bash
# ==============================================================================
# paraDL local installation script (pure-Rust native binary + yt-dlp-rs worker)
# ==============================================================================
# Builds the Rust `paradl` binary (with `media` routes enabled), symlinks
# `parallel-dl -> paradl`, and installs the pure-Rust `yt-dlp-rs` media worker
# alongside it in BIN_DIR (zero Python dependency).
#
# Usage:
#   ./scripts/install-local.sh
#   PARADL_SKIP_MEDIA=1 ./scripts/install-local.sh   # non-media only; skip yt-dlp-rs
# Environment overrides:
#   PARADL_BIN_DIR       installation directory (default ~/.local/bin)
#   PARADL_YTDLP_RS_SRC  path to yt-dlp-rs Cargo crate (default /Users/tawsifx/yt-dlp-rs/rust/app if present)
#   PARADL_SKIP_MEDIA    set to 1 to skip building/installing yt-dlp-rs
# ==============================================================================

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
RUST_DIR="${WORKSPACE_DIR}/rust"
BIN_DIR="${PARADL_BIN_DIR:-${HOME}/.local/bin}"
SKIP_MEDIA="${PARADL_SKIP_MEDIA:-0}"

DEFAULT_YTDLP_RS_SRC="/Users/tawsifx/yt-dlp-rs/rust/app"
if [[ -n "${PARADL_YTDLP_RS_SRC:-}" ]]; then
    YTDLP_RS_SRC="${PARADL_YTDLP_RS_SRC}"
elif [[ -f "${DEFAULT_YTDLP_RS_SRC}/Cargo.toml" ]]; then
    YTDLP_RS_SRC="${DEFAULT_YTDLP_RS_SRC}"
else
    YTDLP_RS_SRC=""
fi

echo "==> Installing paraDL from workspace: ${WORKSPACE_DIR}"

command -v cargo >/dev/null 2>&1 || { echo "Error: 'cargo' was not found in PATH." >&2; exit 1; }

# ------------------------------------------------------------------------------
# 1. Native binary (owns BOTH `paradl` and `parallel-dl`)
# ------------------------------------------------------------------------------
echo "==> Building native binary (release, media routes enabled)"
cargo build --release --features media --manifest-path "${RUST_DIR}/Cargo.toml" --bin paradl

mkdir -p "${BIN_DIR}"
install -m 0755 "${RUST_DIR}/target/release/paradl" "${BIN_DIR}/paradl"
ln -sfn "${BIN_DIR}/paradl" "${BIN_DIR}/parallel-dl"
echo "==> Installed ${BIN_DIR}/paradl and ${BIN_DIR}/parallel-dl (same native binary)"

# Re-point Homebrew symlinks if the directory is present and writable.
if [[ -d "/opt/homebrew/bin" && -w "/opt/homebrew/bin" ]]; then
    ln -sfn "${BIN_DIR}/paradl" "/opt/homebrew/bin/paradl"
    ln -sfn "${BIN_DIR}/paradl" "/opt/homebrew/bin/parallel-dl"
    echo "==> Updated Homebrew symlinks to the native binary"
fi

# ------------------------------------------------------------------------------
# 2. Pure-Rust media worker package (`yt-dlp-rs`)
# ------------------------------------------------------------------------------
if [[ "${SKIP_MEDIA}" == "1" ]]; then
    echo "==> Skipping yt-dlp-rs media worker (PARADL_SKIP_MEDIA=1)"
    echo "==> To enable media later, install yt-dlp-rs next to paradl or set PARADL_MEDIA_WORKER"
else
    if [[ -n "${YTDLP_RS_SRC}" ]]; then
        echo "==> Building pure-Rust yt-dlp-rs worker from ${YTDLP_RS_SRC}"
        cargo build --release --manifest-path "${YTDLP_RS_SRC}/Cargo.toml" --bin yt-dlp-rs
        install -m 0755 "${YTDLP_RS_SRC}/target/release/yt-dlp-rs" "${BIN_DIR}/yt-dlp-rs"
    else
        echo "==> Installing pure-Rust yt-dlp-rs worker via cargo install"
        TMP_YTDLP_ROOT="$(mktemp -d)"
        trap 'rm -rf "${TMP_YTDLP_ROOT}"' EXIT
        if ! cargo install --locked --root "${TMP_YTDLP_ROOT}" yt-dlp-rs 2>/dev/null; then
            cargo install --locked --git "https://github.com/tawsifx/yt-dlp-rs.git" --root "${TMP_YTDLP_ROOT}" yt-dlp-rs
        fi
        install -m 0755 "${TMP_YTDLP_ROOT}/bin/yt-dlp-rs" "${BIN_DIR}/yt-dlp-rs"
    fi
    echo "==> Installed ${BIN_DIR}/yt-dlp-rs"

    if [[ -d "/opt/homebrew/bin" && -w "/opt/homebrew/bin" ]]; then
        ln -sfn "${BIN_DIR}/yt-dlp-rs" "/opt/homebrew/bin/yt-dlp-rs"
        echo "==> Updated Homebrew symlink for yt-dlp-rs"
    fi

    export PARADL_MEDIA_WORKER="${BIN_DIR}/yt-dlp-rs"
    ENV_FILE="${WORKSPACE_DIR}/.env-paradl-media"
    printf 'export PARADL_MEDIA_WORKER=%q\n' "${BIN_DIR}/yt-dlp-rs" > "${ENV_FILE}"
    echo "==> PARADL_MEDIA_WORKER=${BIN_DIR}/yt-dlp-rs (auto-discovered next to paradl; no env var required)"
fi

echo "==> Installation complete!"
"${BIN_DIR}/paradl" --version
