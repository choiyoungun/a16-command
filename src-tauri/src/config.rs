use crate::error::{AppError, AppResult};
use crate::modes::PerfMode;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub language: String,
    pub last_mode: PerfMode,
    pub restore_mode_on_startup: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: "ko".into(),
            last_mode: PerfMode::Gaming,
            restore_mode_on_startup: true,
        }
    }
}

impl AppConfig {
    pub fn sanitized(mut self) -> Self {
        if self.language != "ko" && self.language != "en" {
            self.language = "ko".into();
        }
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
    }

    #[test]
    fn roundtrip_persists_language_and_mode() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("a16-command-config-{stamp}"));
        let cfg = AppConfig {
            language: "en".into(),
            last_mode: PerfMode::Quiet,
            restore_mode_on_startup: false,
        };
        save_config(&dir, &cfg).unwrap();
        let loaded = load_config(&dir);
        assert_eq!(loaded.language, "en");
        assert_eq!(loaded.last_mode, PerfMode::Quiet);
        assert!(!loaded.restore_mode_on_startup);
        let _ = fs::remove_dir_all(dir);
    }
}
