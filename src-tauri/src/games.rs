//! Automatic Gaming mode while a game runs.
//!
//! A game counts from the moment its window is in front until its process ends,
//! so switching to another window does not change the mode. Only the foreground
//! process is looked at; nothing is injected into or read from the game.

use crate::config::AppConfig;
use crate::modes::PerfMode;
use crate::state::AppState;
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::Manager;

/// Install folders that hold games.
const GAME_FOLDERS: &[&str] = &[
    r"\steamapps\common\",
    r"\epic games\",
    r"\riot games\",
    r"\xboxgames\",
    r"\gog galaxy\games\",
    r"\gog games\",
    r"\ubisoft game launcher\games\",
    r"\ea games\",
    r"\nexon\",
    r"\ncsoft\",
    r"\smilegate\games\",
];

/// Launchers and tools that live in those folders, and apps that Windows
/// sometimes lists as games.
const NOT_GAMES: &[&str] = &[
    "launcher",
    r"\riot client\",
    "wallpaper_engine",
    "steamvr",
    r"\blender\",
    "crashhandler",
    "crashreport",
    "unins",
    "setup",
    r"\chrome.exe",
    r"\msedge.exe",
    r"\firefox.exe",
    r"\whale.exe",
    r"\brave.exe",
    r"\opera.exe",
];

/// Windows can add a new game to its list a while after it started.
const RECHECK: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningGame {
    pub pid: u32,
    pub path: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Nothing,
    Boost,
    Return(PerfMode),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStatus {
    pub name: String,
    /// Mode to go back to; `None` if this game did not change the mode.
    pub return_to: Option<PerfMode>,
}

#[derive(Default)]
pub struct GameWatch {
    game: Option<RunningGame>,
    return_to: Option<PerfMode>,
    /// The user picked a mode during this game: leave it alone.
    overridden: bool,
    rejected: Option<(String, Instant)>,
}

impl GameWatch {
    pub fn set_game(&mut self, game: Option<RunningGame>) {
        if self.game != game {
            self.overridden = false;
            self.game = game;
        }
    }

    /// Stop following the current game if it is one of `paths`.
    pub fn forget(&mut self, paths: &[String]) {
        if self.game.as_ref().is_some_and(|game| is_user_game(&game.path, paths)) {
            self.set_game(None);
        }
    }

    /// Never lowers a mode: Gaming and Maximum stay as they are.
    pub fn decide(&self, current: PerfMode) -> Action {
        match (&self.game, self.return_to) {
            (None, Some(mode)) => Action::Return(mode),
            (Some(_), None)
                if !self.overridden && matches!(current, PerfMode::Quiet | PerfMode::Normal) =>
            {
                Action::Boost
            }
            _ => Action::Nothing,
        }
    }

    pub fn boosted_from(&mut self, mode: PerfMode) {
        self.return_to = Some(mode);
    }

    pub fn returned(&mut self) {
        self.return_to = None;
    }

    pub fn user_chose_mode(&mut self) {
        self.return_to = None;
        self.overridden = self.game.is_some();
    }

    /// Change what the end of the game goes back to. False if no boost is active.
    pub fn change_return(&mut self, mode: PerfMode) -> bool {
        if self.return_to.is_none() {
            return false;
        }
        self.return_to = Some(mode);
        true
    }

    pub fn status(&self) -> Option<GameStatus> {
        self.game.as_ref().map(|game| GameStatus {
            name: file_name(&game.path).to_string(),
            return_to: self.return_to,
        })
    }

    /// The game to follow now: the known one while it runs, else the program in
    /// front if it is a game.
    pub fn find(&mut self, user_paths: &[String]) -> Option<RunningGame> {
        if let Some(game) = &self.game {
            if platform::is_running(game) {
                return Some(game.clone());
            }
        }
        let front = platform::foreground()?;
        if is_user_game(&front.path, user_paths) || is_in_game_folder(&front.path) {
            return Some(front);
        }
        if let Some((path, at)) = &self.rejected {
            if *path == front.path && at.elapsed() < RECHECK {
                return None;
            }
        }
        if !is_excluded(&front.path) && platform::windows_lists_as_game(&front.path) {
            return Some(front);
        }
        self.rejected = Some((front.path, Instant::now()));
        None
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn is_user_game(path: &str, user_paths: &[String]) -> bool {
    let path = path.to_lowercase();
    user_paths.iter().any(|own| own.to_lowercase() == path)
}

fn is_excluded(path: &str) -> bool {
    let path = path.to_lowercase();
    NOT_GAMES.iter().any(|part| path.contains(part))
}

fn is_in_game_folder(path: &str) -> bool {
    let lower = path.to_lowercase();
    GAME_FOLDERS.iter().any(|folder| lower.contains(folder)) && !is_excluded(path)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenProgram {
    pub name: String,
    pub title: String,
    pub path: String,
}

#[tauri::command]
pub async fn list_open_programs() -> Result<Vec<OpenProgram>, String> {
    tauri::async_runtime::spawn_blocking(platform::open_programs)
        .await
        .map_err(|err| format!("background task failed: {err}"))
}

#[tauri::command]
pub async fn set_game_mode(
    app: tauri::AppHandle,
    enabled: bool,
    paths: Vec<String>,
) -> Result<AppConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let removed: Vec<String> = {
            let mut cfg = state.config.lock();
            let before = std::mem::replace(&mut cfg.game_paths, paths);
            cfg.auto_game_mode = enabled;
            before
                .into_iter()
                .filter(|path| !cfg.game_paths.contains(path))
                .collect()
        };
        state.games.lock().forget(&removed);
        state.persist().map_err(|err| err.to_string())?;
        let config = state.config.lock().clone();
        Ok(config)
    })
    .await
    .map_err(|err| format!("background task failed: {err}"))?
}

#[cfg(not(windows))]
mod platform {
    use super::{OpenProgram, RunningGame};

    pub fn foreground() -> Option<RunningGame> {
        None
    }

    pub fn is_running(_game: &RunningGame) -> bool {
        false
    }

    pub fn windows_lists_as_game(_path: &str) -> bool {
        false
    }

    pub fn open_programs() -> Vec<OpenProgram> {
        Vec::new()
    }
}

#[cfg(windows)]
mod platform {
    use super::{file_name, OpenProgram, RunningGame};
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        RRF_RT_REG_SZ,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };

    const STILL_ACTIVE: u32 = 259;

    /// Path of a process that is still running.
    fn process_path(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return None;
        }
        let mut exit_code = 0u32;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = unsafe {
            GetExitCodeProcess(process, &mut exit_code) != 0
                && exit_code == STILL_ACTIVE
                && QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len) != 0
        };
        unsafe { CloseHandle(process) };
        ok.then(|| String::from_utf16_lossy(&buffer[..len as usize]))
    }

    fn window_pid(window: HWND) -> u32 {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        pid
    }

    pub fn foreground() -> Option<RunningGame> {
        let window = unsafe { GetForegroundWindow() };
        if window.is_null() {
            return None;
        }
        let pid = window_pid(window);
        process_path(pid).map(|path| RunningGame { pid, path })
    }

    pub fn is_running(game: &RunningGame) -> bool {
        // The path guards against a process id that Windows gave to another program.
        process_path(game.pid).is_some_and(|path| path == game.path)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// Games that Windows (Game Bar) recognised on this PC.
    pub fn windows_lists_as_game(path: &str) -> bool {
        let root = wide(r"System\GameConfigStore\Children");
        let value = wide("MatchedExeFullPath");
        let mut key: HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, root.as_ptr(), 0, KEY_READ, &mut key) } != 0 {
            return false;
        }
        let wanted = path.to_lowercase();
        let mut found = false;
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut name_len = name.len() as u32;
            let result = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    name.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if result != 0 {
                break;
            }
            let mut data = [0u16; 1024];
            let mut bytes = std::mem::size_of_val(&data) as u32;
            let result = unsafe {
                RegGetValueW(
                    key,
                    name.as_ptr(),
                    value.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    data.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            if result != 0 {
                continue;
            }
            let end = data.iter().position(|c| *c == 0).unwrap_or(data.len());
            if String::from_utf16_lossy(&data[..end]).to_lowercase() == wanted {
                found = true;
                break;
            }
        }
        unsafe { RegCloseKey(key) };
        found
    }

    unsafe extern "system" fn collect_window(window: HWND, list: LPARAM) -> i32 {
        let list = unsafe { &mut *(list as *mut Vec<HWND>) };
        list.push(window);
        1
    }

    /// Programs with a visible, titled window, for the "add a game" list.
    pub fn open_programs() -> Vec<OpenProgram> {
        let mut windows: Vec<HWND> = Vec::new();
        unsafe { EnumWindows(Some(collect_window), &mut windows as *mut Vec<HWND> as LPARAM) };
        let own = std::process::id();
        let mut programs: Vec<OpenProgram> = Vec::new();
        for window in windows {
            if unsafe { IsWindowVisible(window) } == 0 {
                continue;
            }
            let mut title = [0u16; 256];
            let len = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
            let pid = window_pid(window);
            if len <= 0 || pid == own {
                continue;
            }
            let Some(path) = process_path(pid) else {
                continue;
            };
            if path.to_lowercase().contains(r":\windows\")
                || programs.iter().any(|known| known.path == path)
            {
                continue;
            }
            programs.push(OpenProgram {
                name: file_name(&path).to_string(),
                title: String::from_utf16_lossy(&title[..len as usize]),
                path,
            });
        }
        programs
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn follows_a_real_process_by_id_and_path() {
            let pid = std::process::id();
            let path = process_path(pid).unwrap();
            assert!(path.to_lowercase().ends_with(".exe"), "{path}");
            assert!(is_running(&RunningGame { pid, path }));
            assert!(!is_running(&RunningGame { pid, path: r"C:\other.exe".into() }));
        }

        #[test]
        fn registry_and_window_lookups_do_not_fail() {
            assert!(!windows_lists_as_game(r"C:\not\a\game.exe"));
            let _ = foreground();
            let _ = open_programs();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(pid: u32) -> Option<RunningGame> {
        Some(RunningGame { pid, path: r"D:\Games\a.exe".into() })
    }

    #[test]
    fn boosts_for_a_game_and_returns_after_it() {
        let mut watch = GameWatch::default();
        assert_eq!(watch.decide(PerfMode::Normal), Action::Nothing);
        watch.set_game(game(1));
        assert_eq!(watch.decide(PerfMode::Normal), Action::Boost);
        watch.boosted_from(PerfMode::Normal);
        assert_eq!(watch.decide(PerfMode::Gaming), Action::Nothing);
        watch.set_game(None);
        assert_eq!(watch.decide(PerfMode::Gaming), Action::Return(PerfMode::Normal));
        watch.returned();
        assert_eq!(watch.decide(PerfMode::Normal), Action::Nothing);
    }

    #[test]
    fn a_mode_chosen_during_the_game_stays() {
        let mut watch = GameWatch::default();
        watch.set_game(game(1));
        watch.boosted_from(PerfMode::Quiet);
        watch.user_chose_mode();
        assert_eq!(watch.decide(PerfMode::Quiet), Action::Nothing);
        watch.set_game(None);
        assert_eq!(watch.decide(PerfMode::Quiet), Action::Nothing);
        // The next game is handled automatically again.
        watch.set_game(game(2));
        assert_eq!(watch.decide(PerfMode::Quiet), Action::Boost);
    }

    #[test]
    fn never_lowers_gaming_or_maximum() {
        let mut watch = GameWatch::default();
        watch.set_game(game(1));
        assert_eq!(watch.decide(PerfMode::Gaming), Action::Nothing);
        assert_eq!(watch.decide(PerfMode::Maximum), Action::Nothing);
    }

    #[test]
    fn a_power_change_during_the_game_moves_the_return_mode() {
        let mut watch = GameWatch::default();
        assert!(!watch.change_return(PerfMode::Quiet));
        watch.set_game(game(1));
        watch.boosted_from(PerfMode::Normal);
        assert!(watch.change_return(PerfMode::Quiet));
        watch.set_game(None);
        assert_eq!(watch.decide(PerfMode::Gaming), Action::Return(PerfMode::Quiet));
    }

    #[test]
    fn knows_game_folders_but_not_launchers() {
        assert!(is_in_game_folder(r"D:\SteamLibrary\steamapps\common\Hades\Hades.exe"));
        assert!(is_in_game_folder(r"C:\Riot Games\League of Legends\Game\League of Legends.exe"));
        assert!(!is_in_game_folder(r"C:\Riot Games\Riot Client\RiotClientServices.exe"));
        assert!(!is_in_game_folder(r"C:\Program Files (x86)\Epic Games\Launcher\Portal\EpicGamesLauncher.exe"));
        assert!(!is_in_game_folder(r"D:\steamapps\common\wallpaper_engine\wallpaper64.exe"));
        assert!(!is_in_game_folder(r"C:\Windows\explorer.exe"));
        assert!(is_user_game(r"D:\My\GAME.exe", &[r"d:\my\game.exe".into()]));
    }
}
