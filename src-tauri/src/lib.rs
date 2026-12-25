mod capabilities;
mod charge;
mod commands;
mod config;
mod diagnostics;
mod display;
mod drivers;
mod catalog;
mod modules;
mod maintenance;
mod elevation;
mod encoding;
mod error;
mod games;
mod hardware;
mod hid;
mod modes;
mod nvidia;
mod power;
mod process;
mod razer_mouse;
mod rgb_cycle;
mod rgb_effects;
mod state;
mod telemetry;
mod tray;
mod updater;
mod wmi_acpi;

use state::AppState;
use std::thread;
use std::time::Duration;
use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if !_args.iter().any(|a| a == "--minimized") {
                tray::show_main(app);
            }
        }))
        .invoke_handler(tauri::generate_handler![
            display::get_display_refresh_rates,
            display::set_display_refresh_rate,
            capabilities::get_capabilities,
            charge::get_charge_limit,
            charge::set_charge_limit,
            games::list_open_programs,
            games::set_game_mode,
            elevation::get_elevation_status,
            elevation::relaunch_as_admin,
            elevation::install_no_uac_launcher,
            elevation::is_no_uac_launcher_installed,
            elevation::remove_no_uac_launcher,
            config::get_autostart,
            config::set_autostart,
            razer_mouse::get_razer_mouse_status,
            razer_mouse::set_razer_mouse_dpi,
            razer_mouse::set_razer_mouse_polling_rate,
            razer_mouse::set_razer_mouse_rgb,
            commands::bootstrap,
            commands::get_telemetry,
            commands::set_mode,
            commands::get_diagnostics,
            commands::get_hid_status,
            commands::set_rgb,
            commands::set_language,
            commands::set_restore_on_startup,
            commands::set_power_autoswitch,
            commands::set_window_visible,
            commands::poll_interval_ms,
            commands::get_power,
            commands::set_power_plan,
            commands::set_processor_power,
            commands::set_power_timeouts,
            commands::get_hardware,
            commands::set_gpu_power_limit,
            commands::reset_gpu_power_limit,
            commands::get_drivers,
            commands::get_pending_updates,
            maintenance::get_net_stabilize_status,
            maintenance::apply_net_stabilize,
            maintenance::scan_catalog_drivers,
            maintenance::install_catalog_driver,
            commands::open_system_target,
            commands::check_updates,
            commands::apply_update,
        ])
        .setup(|app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("a16-command"));
            // AppState::new only spawns WMI/CIM worker threads and does not wait
            // on them, so it never blocks startup.
            let state = AppState::new(config_dir);
            app.manage(state);
            tray::setup_tray(app.handle())?;
            // Show the window right away (like SCAR COMMAND). Startup mode / RGB
            // restore can take seconds (WMI + HID), so run it in the background
            // instead of holding the window back.
            if std::env::args_os().any(|a| a == "--minimized") {
                tray::hide_main(app.handle());
            } else {
                tray::show_main(app.handle());
            }
            let restore_handle = app.handle().clone();
            thread::Builder::new()
                .name("a16-startup-restore".into())
                .spawn(move || {
                    let state = restore_handle.state::<AppState>();
                    state.restore_startup_mode();
                    state.restore_charge_limit();
                    state.restore_startup_rgb();
                })
                .ok();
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
        state.maybe_auto_switch_power_source();
        state.maybe_auto_switch_game();
    });
}
