# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

static HTML/CSS/JS (zero build step, deployed to Cloudflare Pages at `paradl.pages.dev`)

## Users

Developers, CLI power users, and AI/ML engineers on macOS (Apple Silicon & Intel), Windows 10/11, and Linux who download large files, Python/Homebrew packages, GitHub Releases, Hugging Face GGUF models, Apple IPSW firmware, or media over throttled or high-latency connections.

## Product Purpose

Provide the official home and distribution hub for `paraDL` (`paradl` / `parallel-dl` v1.2.0): explain its GUI-first desktop app (`paraDL.app` / `paraDL.exe` / `paradl-gui`), 16-channel parallel transfer engine, and anti-throttle watchdog, document quickstart commands, and host direct, SHA-256-verified binary downloads (`v1.2.0` `.dmg`, `.exe`, `.zip`, `.deb`, `.tar.gz` + `SHA256SUMS.txt`) alongside Homebrew and `paradl install` instructions.

## Positioning

A GUI-first desktop download manager with a bundled pure-Rust native CLI (`paradl` / `parallel-dl`) and zero Python or Node runtime dependency, combining 16-channel HTTP(S) range splitting, an in-process adaptive p90 anti-throttle watchdog (no daemon restarts), cryptographic SHA-256 verification before landing on disk, and native `pip`/`brew`/GitHub/Hugging Face/IPSW/`yt-dlp-rs` routes with live progress bars.

## Operating Context

Visitors arrive from GitHub, search engines, or developer referrals looking to evaluate speed/safety claims, copy a one-line install command (`brew install`, `paradl install`, or direct archive download), verify `SHA256SUMS.txt`, and copy usage examples into a terminal.

## Capabilities and Constraints

- Static site under `site/` (or `web/`) deployed to Cloudflare Pages (`paradl.pages.dev`).
- Hosts the real `v1.2.0` release packages (`macos-arm64`, `macos-x86_64`, `windows-x86_64`, `linux-x86_64`) and `SHA256SUMS.txt` directly under `/releases/v1.2.0/` (note: Cloudflare Pages has a 25 MiB per-file limit — verify asset sizes before deploying; if any archive exceeds 25 MiB, link or redirect cleanly or verify exact sizes).
- No fabricated testimonials, benchmarks, or user counts; only state verified facts from the repository (`v1.2.0`, Rust 1.98+, MIT license, 16 channels, pure-Rust `yt-dlp-rs` media worker).

## Brand Commitments

- Name: `paraDL` / `parallel-dl` (`paradl` CLI)
- License: MIT
- Repository: `https://github.com/tawsifx/Para-DL`

## Evidence on Hand

- `README.md`, `CHANGELOG.md`, `Formula/parallel-dl.rb`, `rust/Cargo.toml` (`v1.1.0`)
- GitHub Release `v1.1.0` assets and `SHA256SUMS.txt` at `https://github.com/tawsifx/Para-DL/releases/tag/v1.1.0`

## Product Principles

- Lead with immediate utility: install command, platform download, and SHA-256 verification in the first viewport.
- Precision over hype: technical claims match the actual Rust implementation (`paradl-engine`, `paradl-watchdog`, `paradl-package`, `paradl-media/1`).
- Zero friction across platforms: macOS, Windows, and Linux users each see their native archive and command without hunting.
