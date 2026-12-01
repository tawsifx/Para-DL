# ==============================================================================
# paraDL local installation script for Windows 10/11
# (pure-Rust native binary + yt-dlp-rs media worker)
# ==============================================================================
# Builds the Rust `paradl.exe` binary (with `media` routes enabled), symlinks/
# copies `parallel-dl.exe`, and installs the pure-Rust `yt-dlp-rs.exe` media
# worker alongside it in $BinDir (zero Python dependency).
#
# Usage (PowerShell):
#   .\scripts\install-local.ps1
#   $env:PARADL_SKIP_MEDIA = "1"; .\scripts\install-local.ps1  # non-media only
# Environment overrides:
#   PARADL_BIN_DIR       installation directory (default $env:USERPROFILE\.local\bin)
#   PARADL_YTDLP_RS_SRC  path to yt-dlp-rs Cargo crate
#   PARADL_SKIP_MEDIA    set to 1 to skip building/installing yt-dlp-rs.exe
# ==============================================================================

[CmdletBinding()]
param()

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$WorkspaceDir = (Resolve-Path "$ScriptDir\..").Path
$RustDir = Join-Path $WorkspaceDir "rust"
$BinDir = if ($env:PARADL_BIN_DIR) { $env:PARADL_BIN_DIR } else { Join-Path $env:USERPROFILE ".local\bin" }
$SkipMedia = $env:PARADL_SKIP_MEDIA -eq "1"

$DefaultYtDlpRsSrc = Join-Path $env:USERPROFILE "yt-dlp-rs\rust\app"
$YtDlpRsSrc = if ($env:PARADL_YTDLP_RS_SRC) {
    $env:PARADL_YTDLP_RS_SRC
} elseif (Test-Path (Join-Path $DefaultYtDlpRsSrc "Cargo.toml")) {
    $DefaultYtDlpRsSrc
} else {
    ""
}

function Assert-LastExitCode {
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed with exit code $LASTEXITCODE"
    }
}

Write-Host "==> Installing paraDL from workspace: $WorkspaceDir" -ForegroundColor Cyan

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "'cargo' was not found in PATH. Install it before running this script."
    exit 1
}

# ------------------------------------------------------------------------------
# 1. Native binary (owns BOTH `paradl.exe` and `parallel-dl.exe`)
# ------------------------------------------------------------------------------
Write-Host "==> Building native binary (release, media routes enabled)" -ForegroundColor Green
& cargo build --release --features media --manifest-path (Join-Path $RustDir "Cargo.toml") --bin paradl
Assert-LastExitCode

New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
$SourceBinary = Join-Path $RustDir "target\release\paradl.exe"
Copy-Item $SourceBinary (Join-Path $BinDir "paradl.exe") -Force
# `paradl.exe` is the real copied file; only the alias is a symlink.
# Never symlink paradl.exe onto itself.
foreach ($linkName in @("parallel-dl")) {
    $LinkPath = Join-Path $BinDir "$linkName.exe"
    try {
        New-Item -ItemType SymbolicLink -Path $LinkPath -Target (Join-Path $BinDir "paradl.exe") -Force | Out-Null
    } catch {
        # Symlinks can require developer mode / elevation; a copy works too.
        Copy-Item (Join-Path $BinDir "paradl.exe") $LinkPath -Force
    }
}
Write-Host "==> Installed native binary in $BinDir (paradl.exe + parallel-dl.exe)" -ForegroundColor Green

# ------------------------------------------------------------------------------
# 2. Pure-Rust media worker package (`yt-dlp-rs.exe`)
# ------------------------------------------------------------------------------
if ($SkipMedia) {
    Write-Host "==> Skipping yt-dlp-rs media worker (PARADL_SKIP_MEDIA=1)" -ForegroundColor Yellow
    Write-Host "==> To enable media later, install yt-dlp-rs.exe next to paradl.exe or set PARADL_MEDIA_WORKER" -ForegroundColor Yellow
} else {
    $WorkerDest = Join-Path $BinDir "yt-dlp-rs.exe"
    if ($YtDlpRsSrc) {
        Write-Host "==> Building pure-Rust yt-dlp-rs worker from $YtDlpRsSrc" -ForegroundColor Green
        & cargo build --release --manifest-path (Join-Path $YtDlpRsSrc "Cargo.toml") --bin yt-dlp-rs
        Assert-LastExitCode
        Copy-Item (Join-Path $YtDlpRsSrc "target\release\yt-dlp-rs.exe") $WorkerDest -Force
    } else {
        Write-Host "==> Installing pure-Rust yt-dlp-rs worker via cargo install" -ForegroundColor Green
        $TempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("ytdlp-rs-" + [System.Guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $TempRoot | Out-Null
        try {
            & cargo install --locked --root $TempRoot yt-dlp-rs 2>$null
            if ($LASTEXITCODE -ne 0) {
                & cargo install --locked --git "https://github.com/tawsifx/yt-dlp-rs.git" --root $TempRoot yt-dlp-rs
                Assert-LastExitCode
            }
            Copy-Item (Join-Path $TempRoot "bin\yt-dlp-rs.exe") $WorkerDest -Force
        } finally {
            Remove-Item -Recurse -Force $TempRoot -ErrorAction SilentlyContinue
        }
    }

    $env:PARADL_MEDIA_WORKER = $WorkerDest
    [Environment]::SetEnvironmentVariable("PARADL_MEDIA_WORKER", $WorkerDest, "User")
    Write-Host "==> PARADL_MEDIA_WORKER=$WorkerDest (auto-discovered next to paradl.exe; no env var required)" -ForegroundColor Green
}

Write-Host "==> Installation complete!" -ForegroundColor Cyan
& (Join-Path $BinDir "paradl.exe") --version
