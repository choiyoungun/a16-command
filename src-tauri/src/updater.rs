use serde::Serialize;
use std::fs;
use std::path::Path;
#[cfg(windows)]
use std::process::Command;

const RELEASES_URL: &str = "https://api.github.com/repos/mssgzzang-hue/a16-command/releases/latest";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub notes: Option<String>,
    pub download_url: Option<String>,
    pub status: String,
    pub message: String,
}

pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

pub fn check_for_updates() -> UpdateCheck {
    let current = current_version();
    let agent = format!("a16-command/{current}");
    match ureq::get(RELEASES_URL)
        .set("User-Agent", &agent)
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(resp) => match resp.into_json::<serde_json::Value>() {
            Ok(body) => evaluate_release(&current, &body),
            Err(err) => UpdateCheck {
                current_version: current,
                latest_version: None,
                update_available: false,
                notes: None,
                download_url: None,
                status: "error".into(),
                message: format!("release JSON: {err}"),
            },
        },
        Err(ureq::Error::Status(404, _)) => UpdateCheck {
            current_version: current.clone(),
            latest_version: None,
            update_available: false,
            notes: None,
            download_url: None,
            status: "noRelease".into(),
            message: "no releases published yet".into(),
        },
        Err(err) => UpdateCheck {
            current_version: current,
            latest_version: None,
            update_available: false,
            notes: None,
            download_url: None,
            status: "error".into(),
            message: err.to_string(),
        },
    }
}

fn evaluate_release(current: &str, body: &serde_json::Value) -> UpdateCheck {
    let tag = body
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let notes = body
        .get("body")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let download_url = body
        .get("assets")
        .and_then(|v| v.as_array())
        .and_then(|assets| {
            assets.iter().find_map(|asset| {
                let name = asset.get("name")?.as_str()?;
                if name.eq_ignore_ascii_case("a16-command.exe") {
                    asset
                        .get("browser_download_url")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                } else {
                    None
                }
            })
        });
    let newer = is_newer(&tag, current);
    let available = newer && download_url.is_some();
    UpdateCheck {
        current_version: current.to_string(),
        latest_version: if tag.is_empty() { None } else { Some(tag.clone()) },
        update_available: available,
        notes,
        download_url,
        status: if available {
            "available".into()
        } else {
            "upToDate".into()
        },
        message: if available {
            format!("update {tag} is available")
        } else {
            format!("up to date ({current})")
        },
    }
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

pub fn parse_semver(value: &str) -> (u64, u64, u64) {
    let trimmed = value.trim().trim_start_matches('v').trim_start_matches('V');
    let mut parts = trimmed.split('.');
    let major = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|p| p.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    (major, minor, patch)
}

pub fn apply_update(download_url: &str) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = download_url;
        return Err("in-app update install is Windows-only".into());
    }
    #[cfg(windows)]
    {
        apply_update_windows(download_url)
    }
}

#[cfg(windows)]
fn apply_update_windows(download_url: &str) -> Result<(), String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = current_exe
        .parent()
        .ok_or_else(|| "could not resolve exe directory".to_string())?;
    let new_path = dir.join("a16-command.exe.new");
    download_exe(download_url, &new_path)?;
    verify_pe(&new_path)?;
    spawn_swap_script(&current_exe, &new_path)?;
    Ok(())
}

#[cfg(windows)]
fn download_exe(url: &str, dest: &Path) -> Result<(), String> {
    let agent = format!("a16-command/{}", current_version());
    let resp = ureq::get(url)
        .set("User-Agent", &agent)
        .call()
        .map_err(|e| format!("download failed: {e}"))?;
    let mut reader = resp.into_reader();
    let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
    std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn verify_pe(path: &Path) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() < 64 || bytes[0] != b'M' || bytes[1] != b'Z' {
        return Err("downloaded file is not a valid PE executable".into());
    }
    Ok(())
}

#[cfg(windows)]
fn spawn_swap_script(current_exe: &Path, new_path: &Path) -> Result<(), String> {
    let dir = current_exe
        .parent()
        .ok_or_else(|| "missing exe dir".to_string())?;
    let script = dir.join("a16-command-update.bat");
    let pid = std::process::id();
    let contents = format!(
        "@echo off\r\n\
         :wait\r\n\
         tasklist /FI \"PID eq {pid}\" | find \"{pid}\" >nul\r\n\
         if not errorlevel 1 (\r\n\
           timeout /t 1 /nobreak >nul\r\n\
           goto wait\r\n\
         )\r\n\
         move /Y \"{new}\" \"{cur}\"\r\n\
         start \"\" \"{cur}\"\r\n\
         del \"%~f0\"\r\n",
        new = new_path.display(),
        cur = current_exe.display(),
    );
    fs::write(&script, contents).map_err(|e| e.to_string())?;
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", &script.to_string_lossy()]);
    hide_window(&mut cmd);
    cmd.spawn().map_err(|e| format!("spawn updater: {e}"))?;
    Ok(())
}

#[cfg(windows)]
fn hide_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn semver_compare_strips_v_prefix() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert_eq!(parse_semver("v0.2.0"), (0, 2, 0));
    }

    #[test]
    fn pe_header_must_start_with_mz() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("a16-pe-{stamp}.bin"));
        fs::write(&path, [b'M', b'Z'].into_iter().chain(std::iter::repeat(0).take(80)).collect::<Vec<_>>()).unwrap();
        assert!(verify_pe(&path).is_ok());
        fs::write(&path, b"not-pe").unwrap();
        assert!(verify_pe(&path).is_err());
        let _ = fs::remove_file(path);
    }
}
