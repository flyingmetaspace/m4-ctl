//! Device core for the Sennheiser MOMENTUM 4: queue, state and the verified
//! transaction service.

pub mod client;
pub mod error;
pub mod gate;
pub mod presets;
pub mod queue;
pub mod service;
pub mod snapshot_json;
pub mod sound_check;
pub mod state;
pub mod zones;

pub use error::CoreError;
pub use gate::FeatureGate;
pub use presets::{EqPreset, PresetError, PresetStore};
pub use queue::{CommandPolicy, GaiaQueue, QueueEvent};
pub use service::Service;
pub use snapshot_json::SnapshotJson;
pub use sound_check::{SoundCheck, SoundCheckStage};
pub use state::{
    BehaviorSetting, BehaviorState, ConnectionState, DeviceInfo, EqBand, EqualizerState,
    HeadsetState, NoiseControlMode, NoiseControlState, Vitals,
};
pub use zones::{LocationFix, SoundZone, ZoneData, ZoneStore, ZoneTracker};

pub use m4_protocol as protocol;
pub use m4_transport as transport;
