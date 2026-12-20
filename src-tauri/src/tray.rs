use crate::modes::PerfMode;
use crate::state::AppState;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let lang = app.state::<AppState>().config.lock().language.clone();
    let menu = build_menu(app, &lang)?;

    let mut builder = TrayIconBuilder::with_id("a16")
        .menu(&menu)
        .tooltip("A16 Command")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "hide" => hide_main(app),
            "quiet" => apply_from_tray(app, PerfMode::Quiet),
            "normal" => apply_from_tray(app, PerfMode::Normal),
            "gaming" => apply_from_tray(app, PerfMode::Gaming),
            "maximum" => apply_from_tray(app, PerfMode::Maximum),
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

pub fn refresh_menu(app: &AppHandle) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id("a16") {
        let lang = app.state::<AppState>().config.lock().language.clone();
        tray.set_menu(Some(build_menu(app, &lang)?))?;
    }
    Ok(())
}

fn build_menu(app: &AppHandle, lang: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let ko = lang != "en";
    let show = MenuItem::with_id(app, "show", if ko { "창 표시" } else { "Show window" }, true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide", if ko { "창 숨기기" } else { "Hide window" }, true, None::<&str>)?;
    let quiet = MenuItem::with_id(app, "quiet", if ko { "조용" } else { "Quiet" }, true, None::<&str>)?;
    let normal = MenuItem::with_id(app, "normal", if ko { "일반" } else { "Normal" }, true, None::<&str>)?;
    let gaming = MenuItem::with_id(app, "gaming", if ko { "게이밍" } else { "Gaming" }, true, None::<&str>)?;
    let maximum = MenuItem::with_id(app, "maximum", if ko { "최대" } else { "Maximum" }, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", if ko { "종료" } else { "Exit" }, true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    if !app.state::<AppState>().gigabyte_wmi_present() {
        return Menu::with_items(app, &[&show, &hide, &sep1, &quit]);
    }
    Menu::with_items(
        app,
        &[&show, &hide, &sep1, &quiet, &normal, &gaming, &maximum, &sep2, &quit],
    )
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    app.state::<AppState>()
        .window_visible
        .store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn hide_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    app.state::<AppState>()
        .window_visible
        .store(false, std::sync::atomic::Ordering::SeqCst);
}

fn apply_from_tray(app: &AppHandle, mode: PerfMode) {
    if let Err(err) = app.state::<AppState>().apply_mode(mode) {
        log::warn!("tray mode switch failed: {err}");
    }
}

pub fn quit_app(app: &AppHandle) {
    app.state::<AppState>().safe_exit();
    app.exit(0);
}
