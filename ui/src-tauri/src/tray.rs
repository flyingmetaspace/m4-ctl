//! Tray icon: left-click opens the window, the menu switches noise modes.

use crate::app::App;
use std::sync::Arc;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Wry,
};

pub fn build(app: &AppHandle, state: Arc<App>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let adaptive = MenuItem::with_id(app, "mode:adaptive", "Adaptive", true, None::<&str>)?;
    let custom = MenuItem::with_id(app, "mode:custom", "Custom", true, None::<&str>)?;
    let off = MenuItem::with_id(app, "mode:off", "ANC off", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &adaptive,
            &custom,
            &off,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let tray = TrayIconBuilder::with_id("main")
        .icon(
            app.default_window_icon()
                .cloned()
                .ok_or_else(|| tauri::Error::AssetNotFound("default window icon".into()))?,
        )
        .tooltip("MOMENTUM 4 Control")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| {
            let id = event.id().as_ref().to_string();
            match id.as_str() {
                "open" => show_window(app),
                "quit" => app.exit(0),
                other if other.starts_with("mode:") => {
                    let mode = other.trim_start_matches("mode:").to_string();
                    let app = app.clone();
                    let state = state.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Ok(service) = state.ensure_service().await {
                            let target = match mode.as_str() {
                                "off" => m4_core::state::NoiseControlMode::Off,
                                "adaptive" => m4_core::state::NoiseControlMode::Adaptive,
                                _ => m4_core::state::NoiseControlMode::Custom,
                            };
                            if let Ok(snapshot) = service.set_noise_mode(target).await {
                                state.remember(&snapshot).await;
                                let _ =
                                    app.emit("state:changed", crate::model::snapshot(&snapshot));
                            }
                        }
                    });
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        })
        .build(app)?;
    let _ = tray;
    Ok(())
}

fn show_window(app: &AppHandle<Wry>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}
