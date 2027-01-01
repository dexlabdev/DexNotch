use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::config::{APP_VERSION, UPDATE_MANIFEST_URL};
use crate::json::parse as parse_json;
use crate::system::{http_get, http_get_bytes, sha256_hex};

const GITHUB_RELEASES_API: &str = "https://api.github.com/repos/dexlabdev/DexNotch/releases/latest";
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub download_url: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub notes: String,
    pub published_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate(String),
    Available(UpdateInfo),
    Downloading,
    Applying(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct UpdateState {
    pub status: UpdateStatus,
    pub last_checked: Option<String>,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
            last_checked: None,
        }
    }
}

impl UpdateState {
    pub fn available_info(&self) -> Option<&UpdateInfo> {
        match &self.status {
            UpdateStatus::Available(info) => Some(info),
            _ => None,
        }
    }

    pub fn has_update(&self) -> bool {
        matches!(self.status, UpdateStatus::Available(_))
    }

    pub fn status_summary(&self) -> String {
        match &self.status {
            UpdateStatus::Idle => format!("Installed v{} · Automatic OTA enabled", APP_VERSION),
            UpdateStatus::Checking => "Checking for on-air updates...".into(),
            UpdateStatus::UpToDate(v) => format!("You're up to date (v{})", v),
            UpdateStatus::Available(info) => {
                if info.notes.is_empty() {
                    format!("Update v{} is ready to install", info.version)
                } else {
                    format!("v{} ready: {}", info.version, info.notes)
                }
            }
            UpdateStatus::Downloading => "Downloading update package...".into(),
            UpdateStatus::Applying(v) => format!("Installing v{} and restarting...", v),
            UpdateStatus::Error(e) => e.clone(),
        }
    }
}

fn parse_semver_tuple(v: &str) -> Option<(u32, u32, u32)> {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    match (parse_semver_tuple(remote), parse_semver_tuple(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

pub fn parse_update_manifest(raw: &str) -> Option<UpdateInfo> {
    let val = parse_json(raw).ok()?;
    let ver = val.get("version")?.as_str()?.trim().trim_start_matches(['v', 'V']).to_string();
    let dl = val.get("download_url")?.as_str()?.trim().to_string();
    if ver.is_empty() || dl.is_empty() {
        return None;
    }
    let sha = val.get("sha256").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
    let size_bytes = val.get("size_bytes").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as u64;
    let notes = val.get("notes").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let published_at = val.get("published_at").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    Some(UpdateInfo {
        version: ver,
        download_url: dl,
        sha256: sha,
        size_bytes,
        notes,
        published_at,
    })
}

fn parse_github_release(raw: &str) -> Option<UpdateInfo> {
    let val = parse_json(raw).ok()?;
    let ver = val.get("tag_name")?.as_str()?.trim().trim_start_matches(['v', 'V']).to_string();
    let notes = val.get("body").and_then(|v| v.as_str()).unwrap_or("").lines().next().unwrap_or("").trim().to_string();
    let published_at = val.get("published_at").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let assets = val.get("assets")?.as_array()?;
    let mut best_url = String::new();
    let mut best_size = 0u64;
    for a in assets {
        let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let dl = a.get("browser_download_url").and_then(|v| v.as_str()).unwrap_or("");
        let sz = a.get("size").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as u64;
        if name.to_ascii_lowercase().ends_with(".exe") && !dl.is_empty() {
            best_url = dl.to_string();
            best_size = sz;
            if name.to_ascii_lowercase().contains("dexnotch.exe") {
                break;
            }
        }
    }
    if ver.is_empty() || best_url.is_empty() {
        return None;
    }
    Some(UpdateInfo {
        version: ver,
        download_url: best_url,
        sha256: String::new(),
        size_bytes: best_size,
        notes,
        published_at,
    })
}

pub fn check_updates_async(state: Arc<Mutex<UpdateState>>, custom_url: String, quiet: bool) {
    if let Ok(mut s) = state.lock() {
        if matches!(s.status, UpdateStatus::Checking | UpdateStatus::Downloading | UpdateStatus::Applying(_)) {
            return;
        }
        if !quiet {
            s.status = UpdateStatus::Checking;
        }
    }

    std::thread::spawn(move || {
        let env_url = std::env::var("DEXNOTCH_UPDATE_URL").unwrap_or_default();
        let primary_url = if !env_url.trim().is_empty() {
            env_url.trim().to_string()
        } else if !custom_url.trim().is_empty() {
            custom_url.trim().to_string()
        } else {
            UPDATE_MANIFEST_URL.to_string()
        };

        let mut resolved: Option<UpdateInfo> = None;
        let mut last_err = String::new();

        match http_get(&primary_url, &[("Accept", "application/json")]) {
            Ok((200, body)) => {
                resolved = parse_update_manifest(&body);
                if resolved.is_none() {
                    last_err = "Invalid update manifest format.".into();
                }
            }
            Ok((code, _)) => last_err = format!("Manifest HTTP {}", code),
            Err(e) => last_err = e,
        }

        if resolved.is_none() {
            if let Ok((200, body)) = http_get(GITHUB_RELEASES_API, &[("Accept", "application/vnd.github+json")]) {
                resolved = parse_github_release(&body);
            }
        }

        if let Ok(mut s) = state.lock() {
            if let Some(info) = resolved {
                if is_newer_version(&info.version, APP_VERSION) {
                    s.status = UpdateStatus::Available(info);
                } else {
                    s.status = UpdateStatus::UpToDate(APP_VERSION.to_string());
                }
            } else if quiet {
                s.status = UpdateStatus::UpToDate(APP_VERSION.to_string());
            } else {
                s.status = UpdateStatus::Error(if last_err.is_empty() {
                    "Could not reach update server.".into()
                } else {
                    format!("Update check failed: {}", last_err)
                });
            }
        }
    });
}

pub fn install_update_async(state: Arc<Mutex<UpdateState>>, info: UpdateInfo, main_hwnd_raw: isize) {
    if let Ok(mut s) = state.lock() {
        if matches!(s.status, UpdateStatus::Downloading | UpdateStatus::Applying(_)) {
            return;
        }
        s.status = UpdateStatus::Downloading;
    }

    std::thread::spawn(move || {
        let res: Result<(PathBuf, PathBuf), String> = (|| {
            let (code, bytes) = http_get_bytes(&info.download_url, &[])?;
            if code != 200 {
                return Err(format!("Download failed (HTTP {})", code));
            }
            if bytes.len() < 4096 || !bytes.starts_with(b"MZ") {
                return Err("Downloaded file is not a valid Windows executable.".into());
            }
            if !info.sha256.is_empty() {
                let actual = sha256_hex(&bytes).ok_or_else(|| "SHA-256 verification failed.".to_string())?;
                if actual != info.sha256 {
                    return Err("Update checksum mismatch; aborted for safety.".into());
                }
            }

            let tmp_dir = std::env::temp_dir().join("DexNotchUpdate");
            let _ = std::fs::create_dir_all(&tmp_dir);
            let staged = tmp_dir.join(format!("DexNotch-{}.exe", info.version));
            std::fs::write(&staged, &bytes).map_err(|e| format!("Stage write: {}", e))?;

            let current_exe = std::env::current_exe().map_err(|e| format!("current_exe: {}", e))?;
            Ok((staged, current_exe))
        })();

        match res {
            Ok((staged, current_exe)) => {
                if let Ok(mut s) = state.lock() {
                    s.status = UpdateStatus::Applying(info.version.clone());
                }
                let pid = std::process::id();
                let script_path = std::env::temp_dir().join("DexNotchUpdate").join("apply_update.ps1");
                let staged_s = staged.to_string_lossy().replace('\'', "''");
                let target_s = current_exe.to_string_lossy().replace('\'', "''");
                let ps = format!(
                    "$ErrorActionPreference='SilentlyContinue'\r\n\
                     for ($i=0; $i -lt 40; $i++) {{ if (-not (Get-Process -Id {pid} -ErrorAction SilentlyContinue)) {{ break }}; Start-Sleep -Milliseconds 150 }}\r\n\
                     Start-Sleep -Milliseconds 200\r\n\
                     Copy-Item -LiteralPath '{staged}' -Destination '{target}' -Force\r\n\
                     Start-Process -FilePath '{target}'\r\n",
                    pid = pid,
                    staged = staged_s,
                    target = target_s
                );
                if std::fs::write(&script_path, ps.as_bytes()).is_ok() {
                    let spawned = std::process::Command::new("powershell.exe")
                        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
                        .arg(&script_path)
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                    if spawned.is_ok() {
                        unsafe {
                            let hwnd = windows::Win32::Foundation::HWND(main_hwnd_raw as *mut _);
                            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                                hwnd,
                                windows::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                                windows::Win32::Foundation::WPARAM(0),
                                windows::Win32::Foundation::LPARAM(0),
                            );
                        }
                        return;
                    }
                }
                if let Ok(mut s) = state.lock() {
                    s.status = UpdateStatus::Error("Failed to launch updater script.".into());
                }
            }
            Err(e) => {
                if let Ok(mut s) = state.lock() {
                    s.status = UpdateStatus::Error(e);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer_version("0.1.1", "0.1.0"));
        assert!(is_newer_version("v0.2.0", "0.1.9"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.0.9", "0.1.0"));
    }

    #[test]
    fn parses_vercel_update_manifest() {
        let json = r#"{
            "version": "0.1.1",
            "download_url": "https://dexnotch.vercel.app/downloads/DexNotch.exe",
            "sha256": "ABCDEF0123",
            "size_bytes": 750000,
            "notes": "Synced lyrics + glowing status ring",
            "published_at": "2027-01-01"
        }"#;
        let info = parse_update_manifest(json).expect("manifest parse");
        assert_eq!(info.version, "0.1.1");
        assert_eq!(info.sha256, "abcdef0123");
        assert_eq!(info.size_bytes, 750000);
        assert_eq!(info.notes, "Synced lyrics + glowing status ring");
    }
}
