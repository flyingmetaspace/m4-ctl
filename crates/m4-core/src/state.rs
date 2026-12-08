//! The one central state. `None` always means "unknown" (not read, not
//! supported or not verified); the UI shows "–" and never a default.

use m4_protocol::codecs::{
    AncModeTable, AudioPromptMode, BluetoothCodec, BtCompatibilityMode, EqConfig, FirmwareVersion,
    MultipointState, PersonalizationState, PromptLanguage, SoundMode, WearState,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Initializing,
    Connected,
    WaitingRetry,
}

/// Whether ANC is on, which mode is active and the related levels.
#[derive(Debug, Clone, PartialEq)]
pub struct NoiseControlState {
    pub anc_enabled: bool,
    pub modes: AncModeTable,
    /// Raw ANC strength 0..=100 (0 = strongest ANC, 100 = transparency).
    pub level: u8,
    pub transparent_hearing: bool,
}

/// High-level noise mode shown in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoiseControlMode {
    Off,
    Adaptive,
    Custom,
    Transparency,
}

impl NoiseControlState {
    pub fn mode(&self) -> NoiseControlMode {
        if !self.anc_enabled {
            NoiseControlMode::Off
        } else if self.transparent_hearing {
            NoiseControlMode::Transparency
        } else if self.modes.adaptive() == Some(true) {
            NoiseControlMode::Adaptive
        } else {
            NoiseControlMode::Custom
        }
    }

    /// Anti-Wind as a raw 0..=2 value.
    pub fn anti_wind(&self) -> Option<u8> {
        self.modes.get(m4_protocol::codecs::anc::MODE_ANTI_WIND)
    }
}

/// One equalizer band.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqBand {
    pub index: u8,
    pub frequency_hz: u16,
    /// Gain in 0.1 dB steps (signed).
    pub gain_tenths: i8,
}

impl EqBand {
    pub fn gain_db(&self) -> f32 {
        f32::from(self.gain_tenths) / 10.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EqualizerState {
    pub config: EqConfig,
    pub bands: Vec<EqBand>,
    pub bass_boost: bool,
    pub sound_mode: SoundMode,
}

/// The five on/off behavior settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorState {
    pub on_head_detection: bool,
    pub smart_pause: bool,
    pub auto_answer: bool,
    pub comfort_call: bool,
    /// `true` = touch gestures work (the device reports the inverted lock).
    pub touch_control: bool,
}

impl BehaviorState {
    pub fn get(&self, setting: BehaviorSetting) -> bool {
        match setting {
            BehaviorSetting::OnHeadDetection => self.on_head_detection,
            BehaviorSetting::SmartPause => self.smart_pause,
            BehaviorSetting::AutoAnswer => self.auto_answer,
            BehaviorSetting::ComfortCall => self.comfort_call,
            BehaviorSetting::TouchControl => self.touch_control,
        }
    }

    pub fn with(&self, setting: BehaviorSetting, value: bool) -> Self {
        let mut next = *self;
        match setting {
            BehaviorSetting::OnHeadDetection => next.on_head_detection = value,
            BehaviorSetting::SmartPause => next.smart_pause = value,
            BehaviorSetting::AutoAnswer => next.auto_answer = value,
            BehaviorSetting::ComfortCall => next.comfort_call = value,
            BehaviorSetting::TouchControl => next.touch_control = value,
        }
        next
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BehaviorSetting {
    OnHeadDetection,
    SmartPause,
    AutoAnswer,
    ComfortCall,
    TouchControl,
}

/// Device identity (model + firmware).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub model_id: String,
    pub firmware: FirmwareVersion,
}

/// The values that change while the headset is connected and are refreshed
/// often: battery, charging and the codec currently in use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Vitals {
    pub battery_percent: Option<u8>,
    pub charging: Option<bool>,
    pub codec: Option<BluetoothCodec>,
}

/// Everything the app knows about the headset at one instant.
#[derive(Debug, Clone, Default)]
pub struct HeadsetState {
    pub connection: ConnectionState,
    pub last_error: Option<String>,
    pub device: Option<DeviceInfo>,
    pub battery_percent: Option<u8>,
    pub charging: Option<bool>,
    pub noise_control: Option<NoiseControlState>,
    pub equalizer: Option<EqualizerState>,
    pub multipoint: Option<MultipointState>,
    pub behavior: Option<BehaviorState>,
    pub wear: Option<WearState>,
    pub device_name: Option<String>,
    pub codec: Option<BluetoothCodec>,
    pub prompt_language: Option<PromptLanguage>,
    pub prompt_mode: Option<AudioPromptMode>,
    pub auto_power_off_seconds: Option<u16>,
    pub auto_pause_on_transparency: Option<bool>,
    pub bt_compatibility: Option<BtCompatibilityMode>,
    pub personalization: Option<PersonalizationState>,
    pub serial_number: Option<String>,
}
