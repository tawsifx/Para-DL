# paradl-media (Retired)

Production media extraction in `paradl` is handled by the pure-Rust
**`yt-dlp-rs`** binary (`yt-dlp-rs --paradl-worker`) over the `paradl-media/1`
JSON-lines protocol, with **zero Python dependency**.

The legacy Python `paradl_media` package, its tests, and `pyproject.toml` have
been removed. `paradl-parity` now replays golden fixtures directly in Rust
against POSIX `sh` stub workers.
