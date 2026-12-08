//! Tauri commands exposed to the React frontend.

use crate::app::{App, Status};
use crate::model::{self, AppSettings, StateReply};
use m4_core::protocol::codecs::anc::AntiWindMode;
use m4_core::protocol::codecs::{AudioPromptMode, BtCompatibilityMode, SoundMode};
use m4_core::sound_check::SoundCheck;
use m4_core::state::{BehaviorSetting, HeadsetState, NoiseControlMode};
use m4_core::zones::ZoneData;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

type Shared<'a> = State<'a, Arc<App>>;

fn emit_state(app: &AppHandle, snapshot: &HeadsetState) {
    let _ = app.emit("state:changed", model::snapshot(snapshot));
}

async fn read(app: &Arc<App>) -> Result<StateReply, String> {
    let service = app.ensure_service().await?;
    match service.read_snapshot().await {
        Ok(snapshot) => {
            app.remember(&snapshot).await;
            Ok(model::snapshot(&snapshot))
        }
        Err(error) => {
            // A failed read means the channel is no longer trustworthy (headset
            // switched off, out of range). Drop the session so the next call
            // reconnects instead of hammering a dead socket.
            app.invalidate_service().await;
            Err(model::error(error))
        }
    }
}

async fn write(
    app: &Arc<App>,
    handle: &AppHandle,
    future: impl std::future::Future<Output = Result<HeadsetState, m4_core::CoreError>>,
) -> Result<StateReply, String> {
    match future.await {
        Ok(snapshot) => {
            app.remember(&snapshot).await;
            let reply = model::snapshot(&snapshot);
            emit_state(handle, &snapshot);
            Ok(reply)
        }
        Err(error) => {
            // A rejected or unconfirmed transaction leaves the session
            // suspect: drop it so the next read reconnects from scratch.
            app.invalidate_service().await;
            Err(error.to_string())
        }
    }
}

#[tauri::command]
pub async fn connect(app: Shared<'_>) -> Result<StateReply, String> {
    let app = app.inner().clone();
    app.drop_service().await;
    read(&app).await
}

#[tauri::command]
pub async fn disconnect(app: Shared<'_>) -> Result<(), String> {
    let app = app.inner().clone();
    app.drop_service().await;
    Ok(())
}

#[tauri::command]
pub async fn get_snapshot(app: Shared<'_>) -> Result<StateReply, String> {
    let app = app.inner().clone();
    read(&app).await
}

/// Battery, charging and codec only. Polled often by the UI so the header does
/// not show the values from the moment the app connected forever.
#[tauri::command]
pub async fn get_vitals(app: Shared<'_>) -> Result<model::VitalsJson, String> {
    let app = app.inner().clone();
    let Some(service) = app.service.lock().await.clone() else {
        return Err("not connected".into());
    };
    let vitals = service.read_vitals().await;
    // A read can race with the headset switching off; do not report the last
    // values as fresh if the channel died while they were being read.
    if service.queue().is_alive_now() == Some(false) {
        app.mark_lost().await;
        return Err("transport I/O failed: headset disconnected".into());
    }
    Ok(model::vitals(&vitals))
}

#[tauri::command]
pub async fn get_status(app: Shared<'_>) -> Result<StatusJson, String> {
    let state = app.inner().clone();
    // Checking the live transport turns "connected" into "can't reach" as soon
    // as the headset is switched off, instead of after the next slow read
    // times out (or a reconnect attempt gives up).
    if *state.status.lock().await == Status::Connected {
        state.mark_lost().await;
    }
    let status = format!("{:?}", *state.status.lock().await).to_lowercase();
    let error = state.last_error.lock().await.clone();
    Ok(StatusJson { status, error })
}

#[derive(serde::Serialize)]
pub struct StatusJson {
    status: String,
    error: Option<String>,
}

#[tauri::command]
pub async fn set_mode(
    app: Shared<'_>,
    handle: AppHandle,
    mode: String,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let mode = match mode.as_str() {
        "off" => NoiseControlMode::Off,
        "adaptive" => NoiseControlMode::Adaptive,
        "custom" => NoiseControlMode::Custom,
        "transparency" => NoiseControlMode::Transparency,
        other => return Err(format!("unknown mode: {other}")),
    };
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_noise_mode(mode)).await
}

#[tauri::command]
pub async fn set_strength(
    app: Shared<'_>,
    handle: AppHandle,
    strength: u8,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    if strength > 100 {
        return Err("strength must be 0..100".into());
    }
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_anc_strength(strength)).await
}

#[tauri::command]
pub async fn set_anti_wind(
    app: Shared<'_>,
    handle: AppHandle,
    level: String,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let mode = match level.as_str() {
        "off" => AntiWindMode::Off,
        "max" => AntiWindMode::Maximum,
        "auto" => AntiWindMode::Automatic,
        other => return Err(format!("unknown anti-wind level: {other}")),
    };
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_anti_wind(mode)).await
}

#[tauri::command]
pub async fn set_transparent_hearing(
    app: Shared<'_>,
    handle: AppHandle,
    on: bool,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_transparent_hearing(on)).await
}

#[tauri::command]
pub async fn set_behavior(
    app: Shared<'_>,
    handle: AppHandle,
    setting: String,
    on: bool,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let setting = match setting.as_str() {
        "on_head_detection" => BehaviorSetting::OnHeadDetection,
        "smart_pause" => BehaviorSetting::SmartPause,
        "auto_answer" => BehaviorSetting::AutoAnswer,
        "comfort_call" => BehaviorSetting::ComfortCall,
        "touch_control" => BehaviorSetting::TouchControl,
        other => return Err(format!("unknown behavior setting: {other}")),
    };
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_behavior(setting, on)).await
}

#[tauri::command]
pub async fn set_eq_gains(
    app: Shared<'_>,
    handle: AppHandle,
    gains: Vec<f32>,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_eq_gains(&gains)).await
}

#[tauri::command]
pub async fn set_eq_band(
    app: Shared<'_>,
    handle: AppHandle,
    band: u8,
    gain: f32,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_eq_band(band, gain)).await
}

#[tauri::command]
pub async fn set_bass_boost(
    app: Shared<'_>,
    handle: AppHandle,
    on: bool,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_bass_boost(on)).await
}

#[tauri::command]
pub async fn set_sound_mode(
    app: Shared<'_>,
    handle: AppHandle,
    mode: String,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let mode = match mode.as_str() {
        "equalizer" => SoundMode::Equalizer,
        "podcast" => SoundMode::Podcast,
        "neutral" => SoundMode::Off,
        other => return Err(format!("unknown sound mode: {other}")),
    };
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_sound_mode(mode)).await
}

#[tauri::command]
pub async fn set_auto_power_off(
    app: Shared<'_>,
    handle: AppHandle,
    seconds: u16,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_auto_power_off(seconds)).await
}

#[tauri::command]
pub async fn set_auto_pause(
    app: Shared<'_>,
    handle: AppHandle,
    on: bool,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_auto_pause(on)).await
}

#[tauri::command]
pub async fn set_prompt_mode(
    app: Shared<'_>,
    handle: AppHandle,
    mode: String,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let mode = match mode.as_str() {
        "off" => AudioPromptMode::Off,
        "tones" => AudioPromptMode::TonesOnly,
        "voice" => AudioPromptMode::TonesAndVoice,
        other => return Err(format!("unknown prompt mode: {other}")),
    };
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_prompt_mode(mode)).await
}

#[tauri::command]
pub async fn set_bt_compatibility(
    app: Shared<'_>,
    handle: AppHandle,
    mode: String,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let mode = match mode.as_str() {
        "audio" => BtCompatibilityMode::BetterAudio,
        "compat" => BtCompatibilityMode::BetterCompatibility,
        other => return Err(format!("unknown BT compatibility mode: {other}")),
    };
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_bt_compatibility(mode)).await
}

#[tauri::command]
pub async fn rename(
    app: Shared<'_>,
    handle: AppHandle,
    name: String,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let service = app.ensure_service().await?;
    write(&app, &handle, service.rename(&name)).await
}

#[tauri::command]
pub async fn connect_peer(
    app: Shared<'_>,
    handle: AppHandle,
    index: u8,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let service = app.ensure_service().await?;
    write(&app, &handle, service.connect_peer(index)).await
}

#[tauri::command]
pub async fn list_presets(app: Shared<'_>) -> Result<Vec<PresetJson>, String> {
    let app = app.inner().clone();
    let presets = app.presets.lock().await;
    Ok(presets
        .all()
        .into_iter()
        .map(|preset| PresetJson {
            name: preset.name,
            gains: preset
                .gains_tenths
                .iter()
                .map(|g| f32::from(*g) / 10.0)
                .collect(),
            built_in: preset.built_in,
        })
        .collect())
}

#[derive(serde::Serialize)]
pub struct PresetJson {
    name: String,
    gains: Vec<f32>,
    built_in: bool,
}

#[tauri::command]
pub async fn save_preset(app: Shared<'_>, name: String, gains: Vec<f32>) -> Result<(), String> {
    let app = app.inner().clone();
    let tenths: Vec<i8> = gains
        .iter()
        .map(|gain| (gain * 10.0).round() as i8)
        .collect();
    let mut presets = app.presets.lock().await;
    presets
        .save(&name, &tenths)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn delete_preset(app: Shared<'_>, name: String) -> Result<bool, String> {
    let app = app.inner().clone();
    let mut presets = app.presets.lock().await;
    presets.delete(&name).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn apply_preset(
    app: Shared<'_>,
    handle: AppHandle,
    name: String,
) -> Result<StateReply, String> {
    let app = app.inner().clone();
    let preset = {
        let presets = app.presets.lock().await;
        presets
            .find(&name)
            .ok_or_else(|| format!("no preset named {name}"))?
    };
    let service = app.ensure_service().await?;
    write(&app, &handle, service.set_eq_gains(&preset.gains_db())).await
}

#[tauri::command]
pub async fn sound_check_start(app: Shared<'_>) -> Result<SoundCheckJson, String> {
    let app = app.inner().clone();
    let service = app.ensure_service().await?;
    let snapshot = service.read_snapshot().await.map_err(model::error)?;
    let eq = snapshot
        .equalizer
        .ok_or("equalizer unavailable (sound check needs an EQ)")?;
    let gains: Vec<f32> = eq.bands.iter().map(|band| band.gain_db()).collect();
    let freqs: Vec<u16> = eq.bands.iter().map(|band| band.frequency_hz).collect();
    let check = SoundCheck::new(
        &gains,
        &freqs,
        eq.config.min_gain_db(),
        eq.config.max_gain_db(),
    )?;
    Ok(SoundCheckJson::from(&check))
}

#[derive(serde::Serialize)]
pub struct SoundCheckJson {
    stage: String,
    running: bool,
    candidate_a: Vec<f32>,
    candidate_b: Vec<f32>,
}

impl SoundCheckJson {
    fn from(check: &SoundCheck) -> Self {
        Self {
            stage: format!("{:?}", check.stage()).to_lowercase(),
            running: check.is_running(),
            candidate_a: check.candidate_a().to_vec(),
            candidate_b: check.candidate_b().to_vec(),
        }
    }
}

#[tauri::command]
pub async fn get_zones(app: Shared<'_>) -> Result<ZoneData, String> {
    let app = app.inner().clone();
    app.zones.load().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn set_zones(app: Shared<'_>, data: ZoneData) -> Result<(), String> {
    let app = app.inner().clone();
    app.zones.save(&data).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_settings(app: Shared<'_>) -> Result<AppSettings, String> {
    let state = app.inner().clone();
    let settings = state.settings.lock().await.clone();
    Ok(settings)
}

#[tauri::command]
pub async fn set_settings(app: Shared<'_>, settings: AppSettings) -> Result<(), String> {
    let app = app.inner().clone();
    settings.save(&app.settings_path)?;
    *app.settings.lock().await = settings;
    Ok(())
}

#[tauri::command]
pub async fn get_log(app: Shared<'_>) -> Result<Vec<String>, String> {
    let state = app.inner().clone();
    let log = state.log.lock().await.clone();
    Ok(log)
}

#[tauri::command]
pub async fn export_diagnostics(
    handle: AppHandle,
    app: Shared<'_>,
    path: String,
    ui_log: Vec<String>,
) -> Result<Option<String>, String> {
    let app = app.inner().clone();
    let snapshot = app.last_state.lock().await.clone();
    let status = format!("{:?}", *app.status.lock().await).to_lowercase();
    let last_error = app.last_error.lock().await.clone();
    let backend_log = app.log.lock().await.clone();
    let settings = app.settings.lock().await.clone();

    // The trace file is the only place protocol and transport errors land; a
    // report without it cannot explain "it will not connect".
    let trace_path = crate::trace_log_path();
    let trace_tail = read_tail(&trace_path, 400);

    let report = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "platform": std::env::consts::OS,
        "architecture": std::env::consts::ARCH,
        "timestamp": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default(),
        "connection": {
            "status": status,
            "last_error": last_error,
        },
        "trace_log": {
            "path": trace_path.to_string_lossy(),
            "lines": trace_tail,
        },
        "settings": settings,
        // The structured snapshot, as a real object rather than a JSON string
        // nested inside the report.
        "state": snapshot.as_ref().map(m4_core::snapshot_json::SnapshotJson::to_value),
        "backend_log": backend_log,
        "ui_log": ui_log,
    });
    let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    // Anonymise Bluetooth addresses before the report leaves the machine.
    let text = redact_addresses(&text);

    let file_name = std::path::Path::new(&path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("diagnostics.json")
        .to_string();

    // Fast path: write straight into Downloads. This works on Windows and on a
    // signed macOS build.
    if let Ok(downloads) = handle.path().download_dir() {
        let target = downloads.join(&file_name);
        if std::fs::write(&target, &text).is_ok() {
            reveal(&target);
            return Ok(Some(target.to_string_lossy().into_owned()));
        }
    }

    // macOS refuses silent writes outside the sandbox for unsigned apps, so ask
    // the user where to save. Cancelling is not an error.
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    handle
        .dialog()
        .file()
        .set_file_name(&file_name)
        .add_filter("JSON", &["json"])
        .save_file(move |picked| {
            let _ = tx.send(picked);
        });
    let picked = rx.await.map_err(|error| error.to_string())?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let target = picked.into_path().map_err(|error| error.to_string())?;
    std::fs::write(&target, text).map_err(|error| error.to_string())?;
    reveal(&target);
    Ok(Some(target.to_string_lossy().into_owned()))
}

/// Last `max_lines` lines of a text file, with the newest kept. A missing or
/// unreadable file yields an empty list: the report still has everything else.
fn read_tail(path: &std::path::Path, max_lines: usize) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].iter().map(|line| line.to_string()).collect()
}

/// Show the saved file in the platform file manager.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(unused_variables))]
fn reveal(target: &std::path::Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(target)
            .spawn();
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", target.display()))
            .spawn();
    }
    // Linux file managers have no portable "select this file" call that works
    // across desktops, so the export just saves the file there.
}

/// Replace every `AA:BB:CC:DD:EE:FF` with a placeholder.
fn redact_addresses(text: &str) -> String {
    // Walk by characters: slicing by byte offsets panics when the report
    // contains non-ASCII text (localised log lines), which silently broke the
    // whole export command.
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        if index + 17 <= chars.len()
            && chars[index..index + 17]
                .iter()
                .enumerate()
                .all(|(offset, c)| {
                    if offset % 3 == 2 {
                        *c == ':'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                })
        {
            result.push_str("[Bluetooth address]");
            index += 17;
        } else {
            result.push(chars[index]);
            index += 1;
        }
    }
    result
}

#[allow(dead_code)]
fn unused(_: Status) {}

#[cfg(test)]
mod tests {
    use super::redact_addresses;

    #[test]
    fn redacts_addresses() {
        let text = r#"{"addr":"AA:BB:CC:DD:EE:FF","other":"11:22:33:44:55:66"}"#;
        let redacted = redact_addresses(text);
        assert_eq!(redacted.matches("[Bluetooth address]").count(), 2);
        assert!(!redacted.contains("AA:BB"));
    }

    #[test]
    fn handles_non_ascii_without_panicking() {
        // Localised log lines used to panic the byte-slice walk.
        let text = "ошибка подключения к AA:BB:CC:DD:EE:FF — повторите попытку";
        let redacted = redact_addresses(text);
        assert!(redacted.contains("[Bluetooth address]"));
        assert!(redacted.contains("повторите"));
    }
}
