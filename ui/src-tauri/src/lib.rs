//! Desktop host: wire the core into Tauri, install the tray and plugins.

mod app;
mod commands;
mod model;
mod tray;

use app::App;
use std::sync::Arc;
use tauri::{Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

/// Writes trace lines to the shared log file, ignoring I/O failures.
#[derive(Clone)]
struct FileSink(std::sync::Arc<std::sync::Mutex<Option<std::fs::File>>>);

impl std::io::Write for FileSink {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        if let Some(file) = self.0.lock().expect("log file poisoned").as_mut() {
            file.write_all(buffer)?;
        }
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(file) = self.0.lock().expect("log file poisoned").as_mut() {
            file.flush()?;
        }
        Ok(())
    }
}

/// `tracing` needs a `MakeWriter`; the file is the only durable sink here.
fn file_writer(
    file: Option<std::fs::File>,
) -> impl for<'w> tracing_subscriber::fmt::MakeWriter<'w> {
    let sink = FileSink(std::sync::Arc::new(std::sync::Mutex::new(file)));
    move || sink.clone()
}

/// Trace log written by the release build (see `run`). Shared with the
/// diagnostics export so the report can point at, and quote, the real log.
pub fn trace_log_path() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("m4control.log")
}

pub fn run() {
    // A bundle launched with `open` has no useful stderr, so trace to a file
    // as well; it is the only way to see protocol traffic in release builds.
    let log_path = trace_log_path();
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                // Commands (m4_core) and the transport are the two halves of a
                // protocol problem, so both are on by default: the file log is
                // the only way to see them in a release build.
                tracing_subscriber::EnvFilter::new("info,m4_core=debug,m4_transport=debug")
            }),
        )
        .with_writer(file_writer(file))
        .finish();
    let _ = tracing::subscriber::set_global_default(subscriber);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("m4control"));
            let state = Arc::new(App::new(data_dir));
            app.manage(state.clone());
            tray::build(app.handle(), state.clone())?;

            // Connect in the background so the window opens instantly.
            tauri::async_runtime::spawn(async move {
                let _ = state.ensure_service().await;
                let _ = state.status.lock().await;
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle().clone();
                let state = app.state::<Arc<App>>().inner().clone();
                let close_to_tray = tauri::async_runtime::block_on(async {
                    state.settings.lock().await.close_to_tray
                });
                if close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::connect,
            commands::disconnect,
            commands::get_snapshot,
            commands::get_vitals,
            commands::get_status,
            commands::set_mode,
            commands::set_strength,
            commands::set_anti_wind,
            commands::set_transparent_hearing,
            commands::set_behavior,
            commands::set_eq_gains,
            commands::set_eq_band,
            commands::set_bass_boost,
            commands::set_sound_mode,
            commands::set_auto_power_off,
            commands::set_auto_pause,
            commands::set_prompt_mode,
            commands::set_bt_compatibility,
            commands::rename,
            commands::connect_peer,
            commands::list_presets,
            commands::save_preset,
            commands::delete_preset,
            commands::apply_preset,
            commands::sound_check_start,
            commands::get_zones,
            commands::set_zones,
            commands::get_settings,
            commands::set_settings,
            commands::get_log,
            commands::export_diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the application");
}
