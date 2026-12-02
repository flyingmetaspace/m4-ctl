//! The allowlist of GAIA commands with their safety class and verification
//! status. Mirrors `app/src/main/assets/app/m4.json`.
//!
//! Every command names the exact vendor + command id the device model lists.
//! Only commands we actually drive are marked usable; firmware, reset and
//! pairing-deletion commands are [`SafetyClass::Blocked`] and can never be
//! sent through a production policy.

use crate::gaia::CommandWord;
#[cfg(test)]
use crate::gaia::PacketType;
use crate::VENDOR_QUALCOMM;
use crate::VENDOR_SENNHEISER;
use std::time::Duration;

/// How dangerous a command is. The queue refuses anything it is not allowed to
/// send under the active policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyClass {
    /// Idempotent read.
    Read,
    /// Writes a setting; read-back verification is required.
    Setting,
    /// One-shot action (e.g. connect a paired device).
    Action,
    /// Destructive or unverified: never sent by the production policy.
    Blocked,
}

/// Whether a command is proven against real MOMENTUM 4 hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolStatus {
    Verified,
    NeedsHardwareTest,
    Unverified,
    Unknown,
}

/// One catalog entry.
#[derive(Debug, Clone)]
pub struct CommandDescriptor {
    pub name: &'static str,
    pub vendor: u16,
    pub command: CommandWord,
    pub safety: SafetyClass,
    pub status: ProtocolStatus,
    /// Expected request payload length, when fixed.
    pub request_length: Option<usize>,
    /// Per-command response timeout override.
    pub timeout: Option<Duration>,
}

impl CommandDescriptor {
    pub fn id(&self) -> u16 {
        self.command.0
    }
}

const fn cmd(
    name: &'static str,
    vendor: u16,
    id: u16,
    safety: SafetyClass,
    status: ProtocolStatus,
) -> CommandDescriptor {
    CommandDescriptor {
        name,
        vendor,
        command: CommandWord::new(id),
        safety,
        status,
        request_length: None,
        timeout: None,
    }
}

const fn req(mut d: CommandDescriptor, len: usize) -> CommandDescriptor {
    d.request_length = Some(len);
    d
}

const fn slow(mut d: CommandDescriptor, millis: u64) -> CommandDescriptor {
    d.timeout = Some(Duration::from_millis(millis));
    d
}

macro_rules! read {
    ($name:literal, $vendor:expr, $id:expr, $status:expr) => {
        cmd($name, $vendor, $id, SafetyClass::Read, $status)
    };
}

macro_rules! setting {
    ($name:literal, $vendor:expr, $id:expr, $status:expr) => {
        cmd($name, $vendor, $id, SafetyClass::Setting, $status)
    };
}

macro_rules! blocked {
    ($name:literal, $vendor:expr, $id:expr) => {
        cmd(
            $name,
            $vendor,
            $id,
            SafetyClass::Blocked,
            ProtocolStatus::Unknown,
        )
    };
}

use ProtocolStatus::{NeedsHardwareTest, Unverified, Verified};

const Q: u16 = VENDOR_QUALCOMM;
const S: u16 = VENDOR_SENNHEISER;

// ---- Qualcomm GAIA core (vendor 0x001D) ------------------------------------
pub const QC_GET_API_VERSION: CommandDescriptor = read!("GetApiVersion", Q, 0x0000, Verified);
pub const QC_GET_SERIAL_NUMBER: CommandDescriptor = read!("GetSerialNumber", Q, 0x0003, Verified);
pub const QC_REGISTER_NOTIFICATION: CommandDescriptor =
    setting!("RegisterNotification", Q, 0x0007, Unverified);

// ---- Sennheiser core (vendor 0x0495) --------------------------------------
pub const REGISTER_NOTIFICATION: CommandDescriptor = cmd(
    "RegisterNotification",
    S,
    0x0007,
    SafetyClass::Setting,
    Verified,
);
pub const GET_PRIMARY_SIDE: CommandDescriptor = read!("GetPrimarySide", S, 0x0041, Unverified);

// localName (Feature 20)
pub const SET_LOCAL_NAME: CommandDescriptor = setting!("SetLocalName", S, 0x2801, Verified);
pub const GET_LOCAL_NAME: CommandDescriptor = read!("GetLocalName", S, 0x2802, Verified);

// device (Feature 2)
pub const SET_ON_HEAD_DETECTION: CommandDescriptor =
    setting!("SetOnHeadDetection", S, 0x0400, Verified);
pub const GET_ON_HEAD_DETECTION: CommandDescriptor =
    read!("GetOnHeadDetection", S, 0x0401, Verified);
pub const GET_PHYSICAL_STATE: CommandDescriptor = read!("GetPhysicalState", S, 0x0402, Verified);
pub const SET_BT_COMPATIBILITY_MODE: CommandDescriptor =
    setting!("SetBtCompatibilityMode", S, 0x0405, Verified);
pub const GET_BT_COMPATIBILITY_MODE: CommandDescriptor =
    read!("GetBtCompatibilityMode", S, 0x0406, Verified);

// battery / power (Feature 3)
pub const SET_TIMER: CommandDescriptor = req(setting!("SetTimer", S, 0x0600, Verified), 3);
pub const GET_TIMER: CommandDescriptor = req(read!("GetTimer", S, 0x0601, Verified), 1);
pub const GET_CHARGING_STATE: CommandDescriptor = read!("GetChargingState", S, 0x0602, Verified);
pub const GET_BATTERY_LEVEL: CommandDescriptor =
    slow(read!("GetBatteryLevel", S, 0x0603, Verified), 9_000);
pub const SET_BATTERY_PROTECTION: CommandDescriptor =
    setting!("SetBatteryProtection", S, 0x060A, Verified);
pub const GET_BATTERY_PROTECTION: CommandDescriptor =
    read!("GetBatteryProtection", S, 0x060B, Verified);

// genericAudio (Feature 4)
pub const GET_CODEC: CommandDescriptor = read!("GetCodec", S, 0x0800, Verified);
pub const SET_AUDIO_PROMPT_MODE: CommandDescriptor =
    req(setting!("SetAudioPromptMode", S, 0x0801, Verified), 1);
pub const GET_AUDIO_PROMPT_MODE: CommandDescriptor =
    read!("GetAudioPromptMode", S, 0x0802, Verified);
pub const SET_SOUND_MODE: CommandDescriptor = req(setting!("SetSoundMode", S, 0x0803, Verified), 2);
pub const GET_SOUND_MODE: CommandDescriptor = read!("GetSoundMode", S, 0x0804, Verified);
pub const SET_SIDETONE: CommandDescriptor = setting!("SetSidetone", S, 0x0805, Verified);
pub const GET_SIDETONE: CommandDescriptor = read!("GetSidetone", S, 0x0806, Verified);
pub const GET_PROMPT_LANGUAGE: CommandDescriptor = read!("GetPromptLanguage", S, 0x0807, Verified);
pub const SET_AUTO_ANSWER: CommandDescriptor = setting!("SetAutoAnswer", S, 0x080A, Verified);
pub const GET_AUTO_ANSWER: CommandDescriptor = read!("GetAutoAnswer", S, 0x080B, Verified);
pub const SET_SMART_PAUSE: CommandDescriptor = setting!("SetSmartPause", S, 0x080C, Verified);
pub const GET_SMART_PAUSE: CommandDescriptor = read!("GetSmartPause", S, 0x080D, Verified);
pub const SET_COMFORT_CALL: CommandDescriptor = setting!("SetComfortCall", S, 0x0814, Verified);
pub const GET_COMFORT_CALL: CommandDescriptor = read!("GetComfortCall", S, 0x0815, Verified);
pub const SET_LOW_LATENCY: CommandDescriptor = blocked!("SetLowLatency", S, 0x0817);
pub const GET_LOW_LATENCY: CommandDescriptor = read!("GetLowLatency", S, 0x0818, Unverified);

// userEQ (Feature 8)
pub const GET_EQ_CONFIG: CommandDescriptor = read!("GetEqConfig", S, 0x1000, Verified);
pub const SET_EQ_BAND: CommandDescriptor = req(setting!("SetEqBand", S, 0x1001, Verified), 2);
pub const GET_EQ_BAND: CommandDescriptor = req(read!("GetEqBand", S, 0x1002, Verified), 1);
pub const GET_EQ_ALL_GAINS: CommandDescriptor = req(read!("GetEqAllGains", S, 0x1003, Verified), 1);
pub const SET_BASS_BOOST: CommandDescriptor = req(setting!("SetBassBoost", S, 0x1008, Verified), 1);
pub const GET_BASS_BOOST: CommandDescriptor = read!("GetBassBoost", S, 0x1009, Verified);
pub const GET_EQ_BAND_FREQUENCY: CommandDescriptor =
    req(read!("GetEqBandFrequency", S, 0x100B, Verified), 1);

// versions (Feature 9)
pub const GET_HW_REVISION: CommandDescriptor = read!("GetHwRevision", S, 0x1200, Unverified);
pub const GET_FIRMWARE_VERSION: CommandDescriptor =
    slow(read!("GetFirmwareVersion", S, 0x1201, Verified), 10_000);
pub const GET_FIRMWARE_VERSIONS: CommandDescriptor =
    slow(read!("GetFirmwareVersions", S, 0x1202, Unverified), 9_000);
pub const GET_MODEL_ID: CommandDescriptor = read!("GetModelId", S, 0x1206, Verified);

// deviceManagement (Feature 10)
pub const GET_PAIRED_DEVICE_COUNT: CommandDescriptor =
    slow(read!("GetPairedDeviceCount", S, 0x1400, Verified), 9_000);
pub const GET_PAIRED_DEVICE_INFO: CommandDescriptor =
    req(read!("GetPairedDeviceInfo", S, 0x1401, Verified), 1);
pub const CONNECT_PAIRED_DEVICE: CommandDescriptor = req(
    cmd(
        "ConnectPairedDevice",
        S,
        0x1402,
        SafetyClass::Action,
        Verified,
    ),
    1,
);
pub const GET_PAIRED_DEVICE_STATUS: CommandDescriptor =
    req(read!("GetPairedDeviceStatus", S, 0x1404, Verified), 1);
pub const GET_OWN_DEVICE_INDEX: CommandDescriptor = read!("GetOwnDeviceIndex", S, 0x1407, Verified);
pub const GET_MAX_CONNECTIONS: CommandDescriptor = read!("GetMaxConnections", S, 0x1409, Verified);
pub const DISCONNECT_PAIRED_DEVICE: CommandDescriptor =
    blocked!("DisconnectPairedDevice", S, 0x1403);
pub const DELETE_PAIRED_DEVICE: CommandDescriptor = blocked!("DeletePairedDevice", S, 0x1405);
pub const DELETE_PAIRED_DEVICE_LIST: CommandDescriptor =
    blocked!("DeletePairedDeviceList", S, 0x1406);

// mmi (Feature 11)
pub const SET_MMI_CONFIG: CommandDescriptor =
    setting!("SetMmiConfig", S, 0x1600, NeedsHardwareTest);
pub const GET_MMI_CONFIG: CommandDescriptor = read!("GetMmiConfig", S, 0x1601, Verified);
pub const IS_DEFAULT_MMI_CONFIG: CommandDescriptor =
    read!("IsDefaultMmiConfig", S, 0x1605, Verified);
pub const SET_TOUCH_LOCK: CommandDescriptor = req(setting!("SetTouchLock", S, 0x1606, Verified), 1);
pub const GET_TOUCH_LOCK: CommandDescriptor = read!("GetTouchLock", S, 0x1607, Verified);

// transparentHearing (Feature 12)
pub const SET_TRANSPARENT_HEARING_MODE: CommandDescriptor = req(
    setting!("SetTransparentHearingMode", S, 0x1800, Verified),
    1,
);
pub const GET_TRANSPARENT_HEARING_MODE: CommandDescriptor =
    read!("GetTransparentHearingMode", S, 0x1801, Verified);
pub const SET_TRANSPARENT_HEARING_TW: CommandDescriptor =
    req(setting!("SetTransparentHearingTw", S, 0x1802, Verified), 1);
pub const GET_TRANSPARENT_HEARING_TW: CommandDescriptor =
    read!("GetTransparentHearingTw", S, 0x1803, Verified);
pub const SET_TRANSPARENT_HEARING_STATUS: CommandDescriptor = req(
    setting!("SetTransparentHearingStatus", S, 0x1804, Verified),
    1,
);
pub const GET_TRANSPARENT_HEARING_STATUS: CommandDescriptor =
    read!("GetTransparentHearingStatus", S, 0x1805, Verified);

// ANC (Feature 13)
pub const SET_ANC_MODE: CommandDescriptor =
    cmd("SetAncMode", S, 0x1A00, SafetyClass::Setting, Verified);
pub const GET_ANC_MODES: CommandDescriptor = read!("GetAncModes", S, 0x1A01, Verified);
pub const SET_ANC_LEVEL: CommandDescriptor = req(setting!("SetAncLevel", S, 0x1A02, Verified), 1);
pub const GET_ANC_LEVEL: CommandDescriptor = read!("GetAncLevel", S, 0x1A03, Verified);
pub const SET_ANC_ENABLED: CommandDescriptor =
    req(setting!("SetAncEnabled", S, 0x1A04, Verified), 1);
pub const GET_ANC_ENABLED: CommandDescriptor = read!("GetAncEnabled", S, 0x1A05, Verified);

// personalizedSound (Feature 16) — read-only display on the M4
pub const GET_PERSONALIZATION_STATE: CommandDescriptor =
    read!("GetPersonalizationState", S, 0x2001, Verified);

// MOMENTUM 5 spatial controls — present so the catalog is complete, but
// blocked because this build targets the M4 only.
pub const SET_HEAD_TRACKING: CommandDescriptor = blocked!("SetHeadTracking", S, 0x3602);
pub const GET_HEAD_TRACKING: CommandDescriptor = blocked!("GetHeadTracking", S, 0x3603);
pub const SET_IMMERSIVE_AUDIO: CommandDescriptor = blocked!("SetImmersiveAudio", S, 0x3604);
pub const GET_IMMERSIVE_AUDIO: CommandDescriptor = blocked!("GetImmersiveAudio", S, 0x3605);

// Destructive: never send.
pub const FACTORY_RESET: CommandDescriptor = blocked!("FactoryReset", S, 0x0040);
pub const UPGRADE_ENABLE: CommandDescriptor = blocked!("UpgradeEnable", S, 0x0200);

/// All entries, for lookups and documentation.
pub const ALL: &[&CommandDescriptor] = &[
    &QC_GET_API_VERSION,
    &QC_GET_SERIAL_NUMBER,
    &QC_REGISTER_NOTIFICATION,
    &REGISTER_NOTIFICATION,
    &GET_PRIMARY_SIDE,
    &SET_LOCAL_NAME,
    &GET_LOCAL_NAME,
    &SET_ON_HEAD_DETECTION,
    &GET_ON_HEAD_DETECTION,
    &GET_PHYSICAL_STATE,
    &SET_BT_COMPATIBILITY_MODE,
    &GET_BT_COMPATIBILITY_MODE,
    &SET_TIMER,
    &GET_TIMER,
    &GET_CHARGING_STATE,
    &GET_BATTERY_LEVEL,
    &SET_BATTERY_PROTECTION,
    &GET_BATTERY_PROTECTION,
    &GET_CODEC,
    &SET_AUDIO_PROMPT_MODE,
    &GET_AUDIO_PROMPT_MODE,
    &SET_SOUND_MODE,
    &GET_SOUND_MODE,
    &SET_SIDETONE,
    &GET_SIDETONE,
    &GET_PROMPT_LANGUAGE,
    &SET_AUTO_ANSWER,
    &GET_AUTO_ANSWER,
    &SET_SMART_PAUSE,
    &GET_SMART_PAUSE,
    &SET_COMFORT_CALL,
    &GET_COMFORT_CALL,
    &SET_LOW_LATENCY,
    &GET_LOW_LATENCY,
    &GET_EQ_CONFIG,
    &SET_EQ_BAND,
    &GET_EQ_BAND,
    &GET_EQ_ALL_GAINS,
    &SET_BASS_BOOST,
    &GET_BASS_BOOST,
    &GET_EQ_BAND_FREQUENCY,
    &GET_HW_REVISION,
    &GET_FIRMWARE_VERSION,
    &GET_FIRMWARE_VERSIONS,
    &GET_MODEL_ID,
    &GET_PAIRED_DEVICE_COUNT,
    &GET_PAIRED_DEVICE_INFO,
    &CONNECT_PAIRED_DEVICE,
    &GET_PAIRED_DEVICE_STATUS,
    &GET_OWN_DEVICE_INDEX,
    &GET_MAX_CONNECTIONS,
    &DISCONNECT_PAIRED_DEVICE,
    &DELETE_PAIRED_DEVICE,
    &DELETE_PAIRED_DEVICE_LIST,
    &SET_MMI_CONFIG,
    &GET_MMI_CONFIG,
    &IS_DEFAULT_MMI_CONFIG,
    &SET_TOUCH_LOCK,
    &GET_TOUCH_LOCK,
    &SET_TRANSPARENT_HEARING_MODE,
    &GET_TRANSPARENT_HEARING_MODE,
    &SET_TRANSPARENT_HEARING_TW,
    &GET_TRANSPARENT_HEARING_TW,
    &SET_TRANSPARENT_HEARING_STATUS,
    &GET_TRANSPARENT_HEARING_STATUS,
    &SET_ANC_MODE,
    &GET_ANC_MODES,
    &SET_ANC_LEVEL,
    &GET_ANC_LEVEL,
    &SET_ANC_ENABLED,
    &GET_ANC_ENABLED,
    &GET_PERSONALIZATION_STATE,
    &SET_HEAD_TRACKING,
    &GET_HEAD_TRACKING,
    &SET_IMMERSIVE_AUDIO,
    &GET_IMMERSIVE_AUDIO,
    &FACTORY_RESET,
    &UPGRADE_ENABLE,
];

/// Look up an entry by vendor + command id (type bits ignored).
pub fn find(vendor: u16, command: CommandWord) -> Option<&'static CommandDescriptor> {
    let command = command.as_command().0;
    ALL.iter()
        .copied()
        .find(|d| d.vendor == vendor && d.command.0 == command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_match_the_device_model() {
        // Spot checks against app/src/main/assets/app/m4.json.
        assert_eq!(GET_ANC_ENABLED.command.0, 0x1A05);
        assert_eq!(GET_ANC_MODES.command.0, 0x1A01);
        assert_eq!(GET_EQ_CONFIG.command.0, 0x1000);
        assert_eq!(GET_FIRMWARE_VERSION.command.0, 0x1201);
        assert_eq!(GET_BATTERY_LEVEL.command.0, 0x0603);
        assert_eq!(
            GET_FIRMWARE_VERSION.timeout,
            Some(Duration::from_millis(10_000))
        );
    }

    #[test]
    fn every_entry_is_a_command_word() {
        for descriptor in ALL {
            assert_eq!(
                descriptor.command.packet_type(),
                PacketType::Command,
                "{} is not a command word",
                descriptor.name
            );
        }
    }

    #[test]
    fn dangerous_commands_are_blocked() {
        assert_eq!(FACTORY_RESET.safety, SafetyClass::Blocked);
        assert_eq!(DELETE_PAIRED_DEVICE.safety, SafetyClass::Blocked);
        assert_eq!(DISCONNECT_PAIRED_DEVICE.safety, SafetyClass::Blocked);
        assert_eq!(SET_IMMERSIVE_AUDIO.safety, SafetyClass::Blocked);
    }

    #[test]
    fn lookup_ignores_type_bits() {
        let found = find(VENDOR_SENNHEISER, CommandWord::new(0x1B05)).unwrap();
        assert_eq!(found.name, "GetAncEnabled");
        assert_eq!(found.safety, SafetyClass::Read);
    }

    #[test]
    fn fixed_request_lengths_are_correct() {
        assert_eq!(SET_EQ_BAND.request_length, Some(2));
        assert_eq!(GET_EQ_ALL_GAINS.request_length, Some(1));
        assert_eq!(SET_SOUND_MODE.request_length, Some(2));
        assert_eq!(SET_TIMER.request_length, Some(3));
    }
}
