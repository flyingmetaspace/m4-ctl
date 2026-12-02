//! Pure GAIA v3 protocol layer for the Sennheiser MOMENTUM 4.
//!
//! This crate contains no I/O: framing, the command catalog and the payload
//! codecs. Everything that touches a headset lives in `m4-core` /
//! `m4-transport`.
//!
//! Source of truth for IDs and payload layouts is the official app's device
//! model (`app/src/main/assets/app/m4.json`); the [`catalog`] mirrors it.

pub mod catalog;
pub mod codecs;
pub mod error;
pub mod gaia;

pub use error::ProtocolError;
pub use gaia::{encode_frame, CommandWord, Frame, FrameReader, PacketType};

/// Sennheiser vendor id used by every MOMENTUM 4 setting.
pub const VENDOR_SENNHEISER: u16 = 0x0495;
/// Qualcomm GAIA core vendor (API version, serial number, …).
pub const VENDOR_QUALCOMM: u16 = 0x001D;

/// SDP service UUID of the GAIA control channel (RFCOMM/SPP).
pub const GAIA_SERVICE_UUID: &str = "a2129ff3-081b-4c45-8afe-469d9c4842ec";

/// Largest payload a single SPP frame can carry (one length byte).
pub const MAX_PAYLOAD: usize = 255;
