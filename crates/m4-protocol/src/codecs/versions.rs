//! Feature 9 (versions): firmware version and model id.

use crate::error::ProtocolError;
use std::fmt;

/// Semantic firmware version, e.g. `3.38.3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FirmwareVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

impl FirmwareVersion {
    pub const fn new(major: u16, minor: u16, patch: u16) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

impl fmt::Display for FirmwareVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// `0x1201` → `[major u16, minor u16, patch u16]` big-endian.
pub fn decode_firmware_version(payload: &[u8]) -> Result<FirmwareVersion, ProtocolError> {
    if payload.len() != 6 {
        return Err(ProtocolError::Length {
            what: "firmware version",
            expected: 6,
            actual: payload.len(),
        });
    }
    let word = |i: usize| u16::from_be_bytes([payload[i], payload[i + 1]]);
    Ok(FirmwareVersion::new(word(0), word(2), word(4)))
}

/// `0x1202` → a byte-array version joined with dots (e.g. `3.18.0`).
pub fn decode_version_list(payload: &[u8]) -> Result<String, ProtocolError> {
    match payload.len() {
        3 | 6 => Ok(payload
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
            .join(".")),
        _ => Err(ProtocolError::Length {
            what: "firmware versions",
            expected: 3,
            actual: payload.len(),
        }),
    }
}

/// `0x1206` → UTF-8 model id with trailing NULs removed.
pub fn decode_model_id(payload: &[u8]) -> Result<String, ProtocolError> {
    if payload.is_empty() || payload.len() > 128 {
        return Err(ProtocolError::Length {
            what: "model id",
            expected: 1,
            actual: payload.len(),
        });
    }
    let text = decode_c_string(payload)?;
    if text.is_empty() || text.chars().any(|c| c.is_control()) {
        return Err(ProtocolError::Other("invalid model identifier".into()));
    }
    Ok(text)
}

/// UTF-8 C string: bytes up to the first NUL.
pub fn decode_c_string(payload: &[u8]) -> Result<String, ProtocolError> {
    let end = payload
        .iter()
        .position(|b| *b == 0)
        .unwrap_or(payload.len());
    String::from_utf8(payload[..end].to_vec()).map_err(|_| ProtocolError::Utf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firmware_version_is_big_endian() {
        let version = decode_firmware_version(&[0x00, 0x03, 0x00, 0x12, 0x00, 0x00]).unwrap();
        assert_eq!(version, FirmwareVersion::new(3, 18, 0));
        assert_eq!(version.to_string(), "3.18.0");
        assert!(decode_firmware_version(&[0, 3, 0]).is_err());
    }

    #[test]
    fn version_list_joins_bytes() {
        assert_eq!(decode_version_list(&[3, 18, 0]).unwrap(), "3.18.0");
        assert_eq!(
            decode_version_list(&[3, 18, 0, 0, 0, 1]).unwrap(),
            "3.18.0.0.0.1"
        );
        assert!(decode_version_list(&[]).is_err());
    }

    #[test]
    fn model_id_strips_trailing_nul() {
        assert_eq!(decode_model_id(b"M4AEBT Black\0").unwrap(), "M4AEBT Black");
        assert_eq!(decode_model_id(b"M4AEBT").unwrap(), "M4AEBT");
        assert!(decode_model_id(&[]).is_err());
        assert!(decode_model_id(&[0xFF]).is_err());
    }
}
