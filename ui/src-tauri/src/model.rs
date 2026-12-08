//! Map core errors and snapshots into the JSON shape the UI consumes.

use m4_core::state::HeadsetState;
use serde::Serialize;

pub fn error(message: impl std::fmt::Display) -> String {
    message.to_string()
}

#[derive(Serialize, Clone)]
pub struct StateReply {
    pub state: HeadsetStateJson,
    pub json: String,
}

/// The small, frequently refreshed slice of the snapshot.
#[derive(Serialize)]
pub struct VitalsJson {
    battery: Option<u8>,
    charging: Option<bool>,
    codec: Option<String>,
}

pub fn vitals(vitals: &m4_core::state::Vitals) -> VitalsJson {
    VitalsJson {
        battery: vitals.battery_percent,
        charging: vitals.charging,
        codec: vitals.codec.map(|codec| codec.label().to_string()),
    }
}

/// The UI works with the structured snapshot directly; serde shapes the
/// `Option` fields and keeps unknown as `null`.
pub fn snapshot(state: &HeadsetState) -> StateReply {
    StateReply {
        state: HeadsetStateJson::from_state(state),
        json: m4_core::snapshot_json::SnapshotJson::to_json(state),
    }
}

#[derive(Serialize, Clone)]
pub struct HeadsetStateJson {
    connection: String,
    model: Option<String>,
    firmware: Option<String>,
    product_name: String,
    battery: Option<u8>,
    charging: Option<bool>,
    device_name: Option<String>,
    codec: Option<String>,
    prompt_language: Option<String>,
    prompt_mode: Option<String>,
    auto_power_off: Option<u16>,
    auto_pause: Option<bool>,
    bt_compatibility: Option<String>,
    wear: Option<String>,
    noise: Option<NoiseJson>,
    behavior: Option<BehaviorJson>,
    equalizer: Option<EqJson>,
    peers: Vec<PeerJson>,
    max_connections: Option<u8>,
    own_index: Option<u8>,
}

#[derive(Serialize, Clone)]
struct NoiseJson {
    anc_enabled: bool,
    mode: String,
    anti_wind: Option<u8>,
    level: u8,
    transparent_hearing: bool,
}

#[derive(Serialize, Clone)]
struct BehaviorJson {
    on_head_detection: bool,
    smart_pause: bool,
    auto_answer: bool,
    comfort_call: bool,
    touch_control: bool,
}

#[derive(Serialize, Clone)]
struct EqBandJson {
    index: u8,
    frequency: u16,
    gain: f32,
}

#[derive(Serialize, Clone)]
struct EqJson {
    bands: Vec<EqBandJson>,
    min_db: f32,
    max_db: f32,
    bass_boost: bool,
    sound_mode: String,
}

#[derive(Serialize, Clone)]
struct PeerJson {
    index: u8,
    name: String,
    connected: bool,
    is_this_pc: bool,
}

impl HeadsetStateJson {
    fn from_state(state: &HeadsetState) -> Self {
        let model = state.device.as_ref().map(|device| device.model_id.clone());

        Self {
            connection: format!("{:?}", state.connection).to_lowercase(),
            model: model.clone(),
            firmware: state
                .device
                .as_ref()
                .map(|device| device.firmware.to_string()),
            product_name: m4_core::gate::product_name(model.as_deref()).to_string(),
            battery: state.battery_percent,
            charging: state.charging,
            device_name: state.device_name.clone(),
            codec: state.codec.map(|codec| codec.label().to_string()),
            prompt_language: state.prompt_language.map(|lang| lang.label().to_string()),
            prompt_mode: state
                .prompt_mode
                .map(|mode| m4_core::snapshot_json::prompt_mode_name(mode).to_string()),
            auto_power_off: state.auto_power_off_seconds,
            auto_pause: state.auto_pause_on_transparency,
            bt_compatibility: state.bt_compatibility.map(|mode| format!("{mode:?}")),
            wear: state.wear.map(|wear| format!("{wear:?}")),
            noise: state.noise_control.as_ref().map(|noise| NoiseJson {
                anc_enabled: noise.anc_enabled,
                mode: m4_core::snapshot_json::mode_name(noise.mode()).to_string(),
                anti_wind: noise.anti_wind(),
                level: noise.level,
                transparent_hearing: noise.transparent_hearing,
            }),
            behavior: state.behavior.map(|behavior| BehaviorJson {
                on_head_detection: behavior.on_head_detection,
                smart_pause: behavior.smart_pause,
                auto_answer: behavior.auto_answer,
                comfort_call: behavior.comfort_call,
                touch_control: behavior.touch_control,
            }),
            equalizer: state.equalizer.as_ref().map(|eq| EqJson {
                bands: eq
                    .bands
                    .iter()
                    .map(|band| EqBandJson {
                        index: band.index,
                        frequency: band.frequency_hz,
                        gain: band.gain_db(),
                    })
                    .collect(),
                min_db: eq.config.min_gain_db(),
                max_db: eq.config.max_gain_db(),
                bass_boost: eq.bass_boost,
                sound_mode: m4_core::snapshot_json::sound_mode_name(eq.sound_mode).to_string(),
            }),
            peers: state
                .multipoint
                .as_ref()
                .map(|multipoint| {
                    multipoint
                        .devices
                        .iter()
                        .map(|peer| PeerJson {
                            index: peer.index,
                            name: peer.name.clone(),
                            connected: peer.is_connected(),
                            is_this_pc: Some(peer.index) == multipoint.own_index,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            max_connections: state.multipoint.as_ref().and_then(|m| m.max_connections),
            own_index: state.multipoint.as_ref().and_then(|m| m.own_index),
        }
    }
}

/// Persisted user settings (`settings.json`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: String,
    pub refresh_seconds: u64,
    pub start_minimized: bool,
    pub battery_in_tooltip: bool,
    pub close_to_tray: bool,
    pub protocol_logging: bool,
    pub check_for_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "en".into(),
            refresh_seconds: 10,
            start_minimized: false,
            battery_in_tooltip: true,
            close_to_tray: true,
            protocol_logging: false,
            check_for_updates: false,
        }
    }
}

impl AppSettings {
    pub fn load(path: &std::path::Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, path).map_err(|e| e.to_string())?;
        Ok(())
    }
}
