mod commands;
mod config;
mod diagnostics;
mod error;
mod hid;
mod modes;
mod nvidia;
mod process;
mod state;
mod telemetry;
mod tray;
mod wmi_acpi;

use state::AppState;
use std::thread;
use std::time::Duration;
use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main(app);
        }))
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::get_telemetry,
            commands::set_mode,
            commands::get_diagnostics,
            commands::get_hid_status,
            commands::set_rgb,
            commands::set_language,
            commands::set_restore_on_startup,
            commands::set_window_visible,
            commands::poll_interval_ms,
        ])
        .setup(|app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("a16-command"));
            let state = AppState::new(config_dir);
            state.restore_startup_mode();
            app.manage(state);
            tray::setup_tray(app.handle())?;
            spawn_resume_watch(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
                window
                    .app_handle()
                    .state::<AppState>()
                    .window_visible
                    .store(false, std::sync::atomic::Ordering::SeqCst);
            }
            WindowEvent::Focused(false) => {
                if let Ok(false) = window.is_visible() {
                    window
                        .app_handle()
                        .state::<AppState>()
                        .window_visible
                        .store(false, std::sync::atomic::Ordering::SeqCst);
                }
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("error while building A16 Command")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit = event {
                app.state::<AppState>().safe_exit();
            }
        });
}

fn spawn_resume_watch(app: tauri::AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(2));
        let state = app.state::<AppState>();
        if state.detect_resume_jump() {
            state.handle_resume();
        }
    });
}
