//! Payload extraction, progress reporting, and Windows integration for `paradl-setup`.

#![cfg_attr(not(windows), allow(dead_code))]

use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zip::ZipArchive;

/// User-selected installation options sent from the WebView2 UI.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallConfig {
    /// Target installation directory.
    pub install_dir: String,
    /// Whether to append `install_dir` to the User `PATH`.
    pub add_to_path: bool,
    /// Whether to create a Desktop shortcut for `paraDL-GUI.exe`.
    pub desktop_shortcut: bool,
    /// Whether to create a Start Menu shortcut for `paraDL-GUI.exe`.
    pub start_menu_shortcut: bool,
}

/// Progress update pushed back to the WebView2 UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    /// Step label (`extracting`, `path`, `shortcuts`, `done`, `error`).
    pub stage: String,
    /// Human-readable status message.
    pub message: String,
    /// Percentage `0..=100`.
    pub percent: u8,
}

/// Default per-user installation directory (`%LOCALAPPDATA%\Programs\paraDL` on Windows).
pub fn default_install_dir() -> String {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local_app_data)
            .join("Programs")
            .join("paraDL")
            .to_string_lossy()
            .into_owned();
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("paraDL")
            .to_string_lossy()
            .into_owned();
    }
    "C:\\Program Files\\paraDL".to_owned()
}

/// Extract an embedded zip payload into `dest`, invoking `on_progress` per entry.
pub fn extract_payload<F>(
    payload: &[u8],
    dest: &Path,
    mut on_progress: F,
) -> Result<Vec<PathBuf>, String>
where
    F: FnMut(InstallProgress),
{
    if payload.is_empty() {
        return Err("installer payload is empty (build with PARADL_SETUP_PAYLOAD)".to_owned());
    }
    fs::create_dir_all(dest)
        .map_err(|err| format!("failed to create {}: {err}", dest.display()))?;

    let mut archive = ZipArchive::new(Cursor::new(payload))
        .map_err(|err| format!("invalid installer payload: {err}"))?;
    let total = archive.len().max(1);
    let mut extracted = Vec::with_capacity(total);

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|err| format!("failed reading payload entry {idx}: {err}"))?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest.join(&rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|err| format!("failed creating {}: {err}", out_path.display()))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("failed creating {}: {err}", parent.display()))?;
        }
        let mut out_file = fs::File::create(&out_path)
            .map_err(|err| format!("failed creating {}: {err}", out_path.display()))?;
        io::copy(&mut entry, &mut out_file)
            .map_err(|err| format!("failed writing {}: {err}", out_path.display()))?;

        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(mode));
        }

        let pct = (((idx + 1) * 75) / total).clamp(5, 75) as u8;
        on_progress(InstallProgress {
            stage: "extracting".to_owned(),
            message: format!("Unpacking {}", rel_path.display()),
            percent: pct,
        });
        extracted.push(out_path);
    }

    Ok(extracted)
}

/// Apply Windows User PATH and Start Menu / Desktop shortcuts.
#[cfg(windows)]
pub fn apply_windows_integration<F>(
    config: &InstallConfig,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(InstallProgress),
{
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let dir = config.install_dir.replace('\'', "''");

    if config.add_to_path {
        on_progress(InstallProgress {
            stage: "path".to_owned(),
            message: "Adding paradl CLI to User PATH…".to_owned(),
            percent: 85,
        });
        let script = format!(
            "$p = [Environment]::GetEnvironmentVariable('Path', 'User'); \
             $parts = @($p -split ';' | Where-Object {{ $_ -and ($_ -ne '{dir}') }}); \
             $parts += '{dir}'; \
             [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User')"
        );
        let status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|err| format!("failed to update PATH: {err}"))?;
        if !status.success() {
            return Err("PowerShell PATH update exited with non-zero status".to_owned());
        }
    }

    if config.desktop_shortcut || config.start_menu_shortcut {
        on_progress(InstallProgress {
            stage: "shortcuts".to_owned(),
            message: "Creating paraDL shortcuts…".to_owned(),
            percent: 94,
        });
        let exe = format!("{dir}\\paraDL-GUI.exe");
        let mut cmds = vec!["$ws = New-Object -ComObject WScript.Shell".to_owned()];
        if config.desktop_shortcut {
            cmds.push(format!(
                "$s = $ws.CreateShortcut([Environment]::GetFolderPath('Desktop') + '\\paraDL.lnk'); \
                 $s.TargetPath = '{exe}'; $s.WorkingDirectory = '{dir}'; $s.Save()"
            ));
        }
        if config.start_menu_shortcut {
            cmds.push(
                "$sm = [Environment]::GetFolderPath('Programs') + '\\paraDL'; \
                 New-Item -ItemType Directory -Force -Path $sm | Out-Null"
                    .to_owned(),
            );
            cmds.push(format!(
                "$s = $ws.CreateShortcut($sm + '\\paraDL.lnk'); \
                 $s.TargetPath = '{exe}'; $s.WorkingDirectory = '{dir}'; $s.Save()"
            ));
        }
        let status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &cmds.join("; "),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|err| format!("failed to create shortcuts: {err}"))?;
        if !status.success() {
            return Err("PowerShell shortcut creation failed".to_owned());
        }
    }

    Ok(())
}

/// No-op integration stub on non-Windows hosts so tests compile everywhere.
#[cfg(not(windows))]
pub fn apply_windows_integration<F>(
    _config: &InstallConfig,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(InstallProgress),
{
    on_progress(InstallProgress {
        stage: "shortcuts".to_owned(),
        message: "Finalizing installation…".to_owned(),
        percent: 94,
    });
    Ok(())
}

/// Launch the installed `paraDL-GUI.exe` after setup finishes.
#[cfg(windows)]
pub fn launch_installed_gui(install_dir: &str) -> Result<(), String> {
    let exe = Path::new(install_dir).join("paraDL-GUI.exe");
    std::process::Command::new(&exe)
        .spawn()
        .map_err(|err| format!("failed to launch {}: {err}", exe.display()))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_installed_gui(_install_dir: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    use super::*;

    #[test]
    fn extract_payload_unpacks_files_and_reports_progress() {
        let mut buf = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut buf));
            writer
                .start_file("paraDL-GUI.exe", SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"gui-binary").unwrap();
            writer
                .start_file("paradl.exe", SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"cli-binary").unwrap();
            writer.finish().unwrap();
        }

        let temp = tempfile::tempdir().unwrap();
        let mut events = Vec::new();
        let files = extract_payload(&buf, temp.path(), |ev| events.push(ev)).unwrap();

        assert_eq!(files.len(), 2);
        assert_eq!(
            fs::read(temp.path().join("paraDL-GUI.exe")).unwrap(),
            b"gui-binary"
        );
        assert_eq!(
            fs::read(temp.path().join("paradl.exe")).unwrap(),
            b"cli-binary"
        );
        assert_eq!(events.len(), 2);
        assert_eq!(events.last().unwrap().percent, 75);
    }

    #[test]
    fn extract_payload_rejects_empty_payload() {
        let temp = tempfile::tempdir().unwrap();
        let err = extract_payload(b"", temp.path(), |_| {}).unwrap_err();
        assert!(err.contains("empty"), "{err}");
    }
}
