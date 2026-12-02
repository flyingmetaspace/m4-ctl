//! Payload codecs for the GAIA features the MOMENTUM 4 exposes.
//!
//! Every decoder is strict: a payload that does not match the layout in
//! `m4.json` returns `Err`, never a guessed value.

pub mod anc;
pub mod battery;
pub mod device;
pub mod device_management;
pub mod generic_audio;
pub mod shared;
pub mod switch;
pub mod user_eq;
pub mod versions;

pub use anc::{AncModeTable, AncModeWriteFormat, AncSettings, AntiWindMode};
pub use battery::{ChargingState, TimerId};
pub use device::{BtCompatibilityMode, PersonalizationState, WearState};
pub use device_management::{MultipointState, PairedDeviceEntry};
pub use generic_audio::{AudioPromptMode, BluetoothCodec, PromptLanguage, SoundMode};
pub use user_eq::EqConfig;
pub use versions::FirmwareVersion;
