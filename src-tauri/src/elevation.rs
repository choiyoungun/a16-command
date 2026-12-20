//! Optional elevation helpers.
//!
//! Since v0.3.1 the executable manifest uses `asInvoker`, so A16 Command starts
//! without a UAC prompt on every PC (same as SCAR COMMAND). GIGABYTE
//! `GB_WMIACPI` fan/mode control needs Administrator, so the UI can offer a
//! one-time elevated relaunch or register a Task Scheduler task that starts the
//! app elevated without UAC.

use serde::Serialize;

#[cfg(windows)]
const TASK_NAME: &str = "A16CommandElevated";
#[cfg(windows)]
const SHORTCUT_NAME: &str = "A16 Command.lnk";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ElevationStatus {
    pub supported: bool,
    pub elevated: bool,
    pub no_uac_launcher: bool,
}

#[cfg(windows)]
pub fn is_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = std::ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut returned = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    unsafe { CloseHandle(token) };
    ok != 0 && elevation.TokenIsElevated != 0
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    false
}

fn status() -> ElevationStatus {
    ElevationStatus {
        supported: cfg!(windows),
        elevated: is_elevated(),
        no_uac_launcher: no_uac_launcher_installed(),
    }
}

#[tauri::command(async)]
pub fn get_elevation_status() -> ElevationStatus {
    status()
}

#[tauri::command(async)]
pub fn is_no_uac_launcher_installed() -> bool {
    no_uac_launcher_installed()
}

/// Relaunch this executable elevated (single UAC prompt) and exit this instance.
#[tauri::command]
pub fn relaunch_as_admin(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Windows only".into())
    }
    #[cfg(windows)]
    {
        use tauri::Manager;
        if is_elevated() {
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // Start the elevated copy only after this process has exited, otherwise
        // the single-instance plugin would hand focus back to this unelevated one.
        schedule_after_exit(&exe, true)?;
        app.state::<crate::state::AppState>().safe_exit();
        app.exit(0);
        Ok(())
    }
}

/// Register Task Scheduler task `A16CommandElevated` (RunLevel Highest) and
/// point the Desktop shortcut at `schtasks /run` so later launches skip UAC.
#[tauri::command]
pub async fn install_no_uac_launcher() -> Result<ElevationStatus, String> {
    #[cfg(not(windows))]
    {
        Err("Windows only".into())
    }
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(|| {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
            let xml_path = std::env::temp_dir().join("a16-command-elevated-task.xml");
            std::fs::write(&xml_path, task_xml(&exe, &dir)).map_err(|e| e.to_string())?;
            let shortcut = desktop_dir().map(|d| d.join(SHORTCUT_NAME));
            let script = install_script(&xml_path, shortcut.as_deref(), &exe, &dir);
            let result = run_script_maybe_elevated(&script);
            let _ = std::fs::remove_file(&xml_path);
            result?;
            if !no_uac_launcher_installed() {
                return Err("task was not registered".into());
            }
            Ok(status())
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[tauri::command]
pub async fn remove_no_uac_launcher() -> Result<ElevationStatus, String> {
    #[cfg(not(windows))]
    {
        Err("Windows only".into())
    }
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(|| {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
            let shortcut = desktop_dir().map(|d| d.join(SHORTCUT_NAME));
            let script = remove_script(shortcut.as_deref(), &exe, &dir);
            run_script_maybe_elevated(&script)?;
            Ok(status())
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[cfg(windows)]
fn no_uac_launcher_installed() -> bool {
    hidden_command("schtasks.exe")
        .args(["/query", "/tn", TASK_NAME])
        .output()
        .is_ok_and(|o| o.status.success())
}

#[cfg(not(windows))]
fn no_uac_launcher_installed() -> bool {
    false
}

#[cfg(windows)]
fn hidden_command(program: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(windows)]
fn desktop_dir() -> Option<std::path::PathBuf> {
    let out = hidden_command("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Environment]::GetFolderPath('Desktop')",
        ])
        .output()
        .ok()?;
    let text = crate::encoding::decode_windows_output(&out.stdout).trim().to_string();
    if text.is_empty() {
        std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Desktop"))
    } else {
        Some(std::path::PathBuf::from(text))
    }
}

#[cfg(windows)]
fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(windows)]
fn ps_quote(path: &std::path::Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

#[cfg(windows)]
fn task_xml(exe: &std::path::Path, dir: &std::path::Path) -> Vec<u8> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts A16 Command with administrator rights without a UAC prompt.</Description>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <WorkingDirectory>{dir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#,
        exe = xml_escape(&exe.display().to_string()),
        dir = xml_escape(&dir.display().to_string()),
    );
    let mut bytes = vec![0xFF, 0xFE];
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

#[cfg(windows)]
fn shortcut_script(
    shortcut: Option<&std::path::Path>,
    target: &str,
    args: &str,
    exe: &std::path::Path,
    dir: &std::path::Path,
    style: u8,
) -> String {
    let Some(shortcut) = shortcut else {
        return String::new();
    };
    format!(
        "$ws = New-Object -ComObject WScript.Shell\n         $lnk = $ws.CreateShortcut({shortcut})\n         $lnk.TargetPath = {target}\n         $lnk.Arguments = {args}\n         $lnk.WorkingDirectory = {dir}\n         $lnk.IconLocation = {icon}\n         $lnk.WindowStyle = {style}\n         $lnk.Save()\n",
        shortcut = ps_quote(shortcut),
        dir = ps_quote(dir),
        icon = ps_quote(&std::path::PathBuf::from(format!("{},0", exe.display()))),
    )
}

#[cfg(windows)]
fn install_script(
    xml_path: &std::path::Path,
    shortcut: Option<&std::path::Path>,
    exe: &std::path::Path,
    dir: &std::path::Path,
) -> String {
    let mut script = format!(
        "$ErrorActionPreference = 'Stop'\n         & schtasks.exe /create /tn '{TASK_NAME}' /xml {xml} /f | Out-Null\n         if ($LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}\n",
        xml = ps_quote(xml_path),
    );
    script.push_str(&shortcut_script(
        shortcut,
        "\"$env:SystemRoot\\System32\\schtasks.exe\"",
        &format!("'/run /tn \"{TASK_NAME}\"'"),
        exe,
        dir,
        7,
    ));
    script.push_str("exit 0\n");
    script
}

#[cfg(windows)]
fn remove_script(
    shortcut: Option<&std::path::Path>,
    exe: &std::path::Path,
    dir: &std::path::Path,
) -> String {
    let mut script = format!(
        "$ErrorActionPreference = 'Continue'\n         & schtasks.exe /delete /tn '{TASK_NAME}' /f | Out-Null\n"
    );
    script.push_str(&shortcut_script(
        shortcut,
        &ps_quote(exe),
        "''",
        exe,
        dir,
        1,
    ));
    script.push_str("exit 0\n");
    script
}

#[cfg(windows)]
fn encode_powershell(script: &str) -> String {
    // -EncodedCommand takes base64 of UTF-16LE, which avoids all quoting issues.
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    base64_encode(&utf16)
}

#[cfg(windows)]
fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Run a PowerShell script directly when elevated, otherwise via a single
/// `runas` elevation (one UAC prompt) and wait for it to finish.
#[cfg(windows)]
fn run_script_maybe_elevated(script: &str) -> Result<(), String> {
    let encoded = encode_powershell(script);
    if is_elevated() {
        let out = hidden_command("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "setup failed: {}",
                crate::encoding::decode_windows_output(&out.stderr).trim()
            ))
        }
    } else {
        let params = format!("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {encoded}");
        match shell_execute_wait("runas", "powershell.exe", &params)? {
            0 => Ok(()),
            code => Err(format!("setup failed (exit code {code})")),
        }
    }
}

/// Launch `file` with `verb`, wait for it, and return its exit code.
#[cfg(windows)]
fn shell_execute_wait(verb: &str, file: &str, params: &str) -> Result<u32, String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let verb_w = wide(verb);
    let file_w = wide(file);
    let params_w = wide(params);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb_w.as_ptr();
    info.lpFile = file_w.as_ptr();
    info.lpParameters = params_w.as_ptr();
    info.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err("elevation was cancelled or failed".into());
    }
    if info.hProcess.is_null() {
        return Ok(0);
    }
    unsafe { WaitForSingleObject(info.hProcess, INFINITE) };
    let mut code = 0u32;
    unsafe {
        windows_sys::Win32::System::Threading::GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    Ok(code)
}

/// Spawn a detached hidden waiter that launches `exe` once this PID is gone.
#[cfg(windows)]
fn schedule_after_exit(exe: &std::path::Path, elevate: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    let verb = if elevate { " -Verb RunAs" } else { "" };
    let script = format!(
        "Wait-Process -Id {pid} -Timeout 20 -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 400; Start-Process -FilePath {exe}{verb}",
        pid = std::process::id(),
        exe = ps_quote(exe),
    );
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encode_powershell(&script),
        ])
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
    }

    #[test]
    fn task_xml_is_utf16le_and_points_to_exe() {
        let xml = task_xml(
            std::path::Path::new(r"C:\Tools\A16-COMMAND\a16-command.exe"),
            std::path::Path::new(r"C:\Tools\A16-COMMAND"),
        );
        assert_eq!(&xml[..2], &[0xFF, 0xFE]);
        let units: Vec<u16> = xml[2..]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        assert!(text.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(text.contains(r"<Command>C:\Tools\A16-COMMAND\a16-command.exe</Command>"));
    }

    #[test]
    fn install_script_updates_shortcut_to_schtasks_minimized() {
        let script = install_script(
            std::path::Path::new(r"C:\Temp\task.xml"),
            Some(std::path::Path::new(r"C:\Users\me\Desktop\A16 Command.lnk")),
            std::path::Path::new(r"C:\Tools\A16-COMMAND\a16-command.exe"),
            std::path::Path::new(r"C:\Tools\A16-COMMAND"),
        );
        assert!(script.contains("/create /tn 'A16CommandElevated'"));
        assert!(script.contains("/run /tn \"A16CommandElevated\""));
        assert!(script.contains("$lnk.WindowStyle = 7"));
    }
}
