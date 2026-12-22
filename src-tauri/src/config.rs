use crate::error::{AppError, AppResult};
use crate::modes::PerfMode;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub autostart: bool,
    #[serde(default)]
    pub start_minimized: bool,
    pub language: String,
    pub last_mode: PerfMode,
    pub restore_mode_on_startup: bool,
    #[serde(default)]
    pub auto_switch_on_power_source: bool,
    #[serde(default = "default_ac_mode")]
    pub ac_mode: PerfMode,
    #[serde(default = "default_battery_mode")]
    pub battery_mode: PerfMode,
    /// Last keyboard RGB request (mode/color/brightness/speed), restored on startup.
    #[serde(default)]
    pub rgb: Option<crate::hid::RgbRequest>,
    /// Battery charge limit in percent, re-applied on startup and resume.
    /// `None` means the app leaves the firmware setting alone.
    #[serde(default)]
    pub charge_limit: Option<u8>,
    /// Switch to Gaming while a game runs.
    #[serde(default)]
    pub auto_game_mode: bool,
    /// Programs the user added as games (full paths).
    #[serde(default)]
    pub game_paths: Vec<String>,
}

fn default_ac_mode() -> PerfMode {
    PerfMode::Gaming
}

fn default_battery_mode() -> PerfMode {
    PerfMode::Quiet
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            autostart: false,
            start_minimized: false,
            language: "ko".into(),
            last_mode: PerfMode::Gaming,
            restore_mode_on_startup: true,
            auto_switch_on_power_source: false,
            ac_mode: PerfMode::Gaming,
            battery_mode: PerfMode::Quiet,
            rgb: None,
            charge_limit: None,
            auto_game_mode: false,
            game_paths: Vec::new(),
        }
    }
}

impl AppConfig {
    pub fn sanitized(mut self) -> Self {
        if self.language != "ko" && self.language != "en" {
            self.language = "ko".into();
        }
        self.charge_limit = self
            .charge_limit
            .filter(|percent| crate::charge::is_valid_limit(*percent));
        self
    }
}

pub fn config_path(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

pub fn load_config(dir: &Path) -> AppConfig {
    let path = config_path(dir);
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str::<AppConfig>(&raw)
            .unwrap_or_default()
            .sanitized(),
        Err(_) => AppConfig::default(),
    }
}

pub fn save_config(dir: &Path, config: &AppConfig) -> AppResult<()> {
    fs::create_dir_all(dir)?;
    let path = config_path(dir);
    let raw = serde_json::to_string_pretty(config)?;
    fs::write(path, raw).map_err(AppError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn default_language_is_korean_and_restore_is_on() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.language, "ko");
        assert!(cfg.restore_mode_on_startup);
        assert_eq!(cfg.last_mode, PerfMode::Gaming);
        assert!(!cfg.auto_switch_on_power_source);
        assert_eq!(cfg.ac_mode, PerfMode::Gaming);
        assert_eq!(cfg.battery_mode, PerfMode::Quiet);
    }

    #[test]
    fn roundtrip_persists_language_and_mode() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("a16-command-config-{stamp}"));
        let cfg = AppConfig {
            autostart: true,
            start_minimized: true,
            language: "en".into(),
            last_mode: PerfMode::Quiet,
            restore_mode_on_startup: false,
            auto_switch_on_power_source: true,
            ac_mode: PerfMode::Maximum,
            battery_mode: PerfMode::Normal,
            rgb: None,
            charge_limit: Some(80),
            auto_game_mode: true,
            game_paths: vec![r"D:\game.exe".into()],
        };
        save_config(&dir, &cfg).unwrap();
        let loaded = load_config(&dir);
        assert!(loaded.autostart && loaded.start_minimized);
        assert_eq!(loaded.language, "en");
        assert_eq!(loaded.last_mode, PerfMode::Quiet);
        assert!(!loaded.restore_mode_on_startup);
        assert!(loaded.auto_switch_on_power_source);
        assert_eq!(loaded.ac_mode, PerfMode::Maximum);
        assert_eq!(loaded.battery_mode, PerfMode::Normal);
        assert_eq!(loaded.charge_limit, Some(80));
        assert!(loaded.auto_game_mode);
        assert_eq!(loaded.game_paths, cfg.game_paths);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rgb_cycle_request_persists_and_old_configs_still_load() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("a16-command-rgb-{stamp}"));
        let mut cfg = AppConfig::default();
        cfg.rgb = Some(crate::hid::RgbRequest {
            mode: crate::hid::RgbMode::Cycle,
            brightness: 65,
            speed: 2,
            ..crate::hid::RgbRequest::default()
        });
        save_config(&dir, &cfg).unwrap();
        let loaded = load_config(&dir);
        let rgb = loaded.rgb.expect("rgb persisted");
        assert_eq!(rgb.mode, crate::hid::RgbMode::Cycle);
        assert_eq!(rgb.brightness, 65);
        assert_eq!(rgb.speed, 2);

        // Config written by v0.3.1 has no `rgb` field.
        std::fs::write(
            config_path(&dir),
            r#"{"autostart":false,"startMinimized":false,"language":"ko","lastMode":"gaming","restoreModeOnStartup":true}"#,
        )
        .unwrap();
        assert!(load_config(&dir).rgb.is_none());
        assert!(load_config(&dir).charge_limit.is_none());
        let _ = fs::remove_dir_all(dir);
    }
}

#[cfg(windows)]
fn registry(action: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("reg.exe");
    cmd.creation_flags(0x08000000).args([
        action,
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        "/v",
        "A16Command",
    ]);
    cmd
}

#[tauri::command(async)]
pub fn get_autostart() -> bool {
    #[cfg(windows)]
    return registry("query").output().is_ok_and(|o| o.status.success());
    #[cfg(not(windows))]
    false
}

#[tauri::command(async)]
pub fn set_autostart(
    state: tauri::State<'_, crate::state::AppState>,
    enabled: bool,
) -> Result<AppConfig, String> {
    if !cfg!(windows) {
        return Err("Windows only".into());
    }
    #[cfg(windows)]
    if enabled || get_autostart() {
        let mut cmd = registry(if enabled { "add" } else { "delete" });
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            cmd.args(["/t", "REG_SZ", "/d"])
                .arg(format!("\"{}\" --minimized", exe.display()));
        }
        let result = cmd.arg("/f").output().map_err(|e| e.to_string())?;
        if !result.status.success() {
            return Err(crate::encoding::decode_windows_output(&result.stderr));
        }
    }
    let mut cfg = state.config.lock();
    cfg.autostart = enabled;
    cfg.start_minimized = enabled;
    save_config(&state.config_dir, &cfg).map_err(|e| e.to_string())?;
    Ok(cfg.clone())
}
