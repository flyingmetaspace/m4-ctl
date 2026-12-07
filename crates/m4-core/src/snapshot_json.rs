//! JSON snapshot shared by `m4ctl status --json` and the UI.

use crate::state::HeadsetState;
use serde::Serialize;

#[derive(Serialize)]
struct NoiseJson {
    anc_enabled: Option<bool>,
    mode: Option<&'static str>,
    anti_wind: Option<u8>,
    level: Option<u8>,
    transparent_hearing: Option<bool>,
}

#[derive(Serialize)]
struct EqJson {
    gains: Vec<f32>,
    frequencies: Vec<u16>,
    min_db: f32,
    max_db: f32,
    bass_boost: bool,
    sound_mode: &'static str,
}

#[derive(Serialize)]
struct PeerJson {
    index: u8,
    name: String,
    connected: bool,
    is_this_pc: bool,
}

#[derive(Serialize)]
pub struct SnapshotJson {
    model: Option<String>,
    colour: &'static str,
    firmware: Option<String>,
    battery: Option<u8>,
    charging: Option<bool>,
    device_name: Option<String>,
    codec: Option<&'static str>,
    prompt_language: Option<&'static str>,
    prompt_mode: Option<&'static str>,
    auto_power_off: Option<u16>,
    auto_pause_on_transparency: Option<bool>,
    bt_compatibility: Option<&'static str>,
    wear_state: Option<&'static str>,
    serial_number: Option<String>,
    noise: NoiseJson,
    behavior: Option<BehaviorJson>,
    equalizer: Option<EqJson>,
    peers: Vec<PeerJson>,
    max_connections: Option<u8>,
    this_pc_index: Option<u8>,
}

#[derive(Serialize)]
struct BehaviorJson {
    on_head_detection: Option<bool>,
    smart_pause: Option<bool>,
    auto_answer: Option<bool>,
    comfort_call: Option<bool>,
    touch_control: Option<bool>,
}

pub fn mode_name(mode: crate::state::NoiseControlMode) -> &'static str {
    use crate::state::NoiseControlMode::*;
    match mode {
        Off => "off",
        Adaptive => "adaptive",
        Custom => "custom",
        Transparency => "transparency",
    }
}

pub fn sound_mode_name(mode: m4_protocol::codecs::SoundMode) -> &'static str {
    use m4_protocol::codecs::SoundMode::*;
    match mode {
        Off => "neutral",
        Equalizer => "equalizer",
        Podcast => "podcast",
        SoundPersonalization => "sound_personalization",
    }
}

pub fn prompt_mode_name(mode: m4_protocol::codecs::AudioPromptMode) -> &'static str {
    use m4_protocol::codecs::AudioPromptMode::*;
    match mode {
        Off => "off",
        TonesOnly => "tones",
        TonesAndVoice => "voice",
    }
}

fn wear_name(wear: m4_protocol::codecs::WearState) -> &'static str {
    use m4_protocol::codecs::WearState::*;
    match wear {
        Unknown => "unknown",
        InCase => "in_case",
        NotWorn => "not_worn",
        Worn => "worn",
    }
}

impl SnapshotJson {
    pub fn from_state(state: &HeadsetState) -> Self {
        let noise_control = state.noise_control.as_ref();
        let eq = state.equalizer.as_ref();
        Self {
            model: state.device.as_ref().map(|device| device.model_id.clone()),
            colour: crate::gate::model_colour(
                state.device.as_ref().map(|device| device.model_id.as_str()),
            ),
            firmware: state
                .device
                .as_ref()
                .map(|device| device.firmware.to_string()),
            battery: state.battery_percent,
            charging: state.charging,
            device_name: state.device_name.clone(),
            codec: state.codec.map(|codec| codec.label()),
            prompt_language: state.prompt_language.map(|language| language.label()),
            prompt_mode: state.prompt_mode.map(prompt_mode_name),
            auto_power_off: state.auto_power_off_seconds,
            auto_pause_on_transparency: state.auto_pause_on_transparency,
            bt_compatibility: state.bt_compatibility.map(|mode| {
                use m4_protocol::codecs::BtCompatibilityMode::*;
                match mode {
                    BetterAudio => "better_audio",
                    BetterCompatibility => "better_compatibility",
                }
            }),
            wear_state: state.wear.map(wear_name),
            serial_number: state.serial_number.clone(),
            noise: NoiseJson {
                anc_enabled: noise_control.map(|noise| noise.anc_enabled),
                mode: noise_control.map(|noise| mode_name(noise.mode())),
                anti_wind: noise_control.and_then(|noise| noise.anti_wind()),
                level: noise_control.map(|noise| noise.level),
                transparent_hearing: noise_control.map(|noise| noise.transparent_hearing),
            },
            behavior: state.behavior.map(|behavior| BehaviorJson {
                on_head_detection: Some(behavior.on_head_detection),
                smart_pause: Some(behavior.smart_pause),
                auto_answer: Some(behavior.auto_answer),
                comfort_call: Some(behavior.comfort_call),
                touch_control: Some(behavior.touch_control),
            }),
            equalizer: eq.map(|equalizer| EqJson {
                gains: equalizer.bands.iter().map(|band| band.gain_db()).collect(),
                frequencies: equalizer
                    .bands
                    .iter()
                    .map(|band| band.frequency_hz)
                    .collect(),
                min_db: equalizer.config.min_gain_db(),
                max_db: equalizer.config.max_gain_db(),
                bass_boost: equalizer.bass_boost,
                sound_mode: sound_mode_name(equalizer.sound_mode),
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
            this_pc_index: state.multipoint.as_ref().and_then(|m| m.own_index),
        }
    }

    pub fn to_json(state: &HeadsetState) -> String {
        serde_json::to_string_pretty(&Self::from_state(state)).unwrap_or_else(|_| "{}".into())
    }

    /// The snapshot as a JSON value, so it can be embedded in a larger report
    /// as a real object instead of a string-encoded one.
    pub fn to_value(state: &HeadsetState) -> serde_json::Value {
        serde_json::to_value(Self::from_state(state)).unwrap_or(serde_json::Value::Null)
    }
}
