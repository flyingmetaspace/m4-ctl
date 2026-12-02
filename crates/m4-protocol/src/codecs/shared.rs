//! Device name (localName, Feature 20) encoding/decoding shared by rename.

use crate::error::ProtocolError;

/// Largest UTF-8 name length for the MOMENTUM 4.
pub const MAX_NAME_BYTES: usize = 30;

/// Decode a UTF-8 device name (trailing NULs removed), bounded by `limit`.
pub fn decode_name(payload: &[u8], limit: usize) -> Result<String, ProtocolError> {
    let end = payload
        .iter()
        .rposition(|byte| *byte != 0)
        .map_or(0, |position| position + 1);
    let trimmed = &payload[..end];
    if trimmed.is_empty() || trimmed.len() > limit {
        return Err(ProtocolError::Length {
            what: "device name",
            expected: limit,
            actual: trimmed.len(),
        });
    }
    let name = String::from_utf8(trimmed.to_vec()).map_err(|_| ProtocolError::Utf8)?;
    if name.chars().any(is_unprintable) {
        return Err(ProtocolError::Other(
            "device name contains unprintable characters".into(),
        ));
    }
    Ok(name)
}

/// Encode a device name: trimmed, printable, at most `limit` UTF-8 bytes.
pub fn encode_name(name: &str, limit: usize) -> Result<Vec<u8>, ProtocolError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().any(is_unprintable) {
        return Err(ProtocolError::Other(
            "device name must contain printable characters".into(),
        ));
    }
    let bytes = trimmed.as_bytes().to_vec();
    if bytes.len() > limit {
        return Err(ProtocolError::Length {
            what: "device name",
            expected: limit,
            actual: bytes.len(),
        });
    }
    Ok(bytes)
}

fn is_unprintable(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_strips_nul_and_limits() {
        assert_eq!(decode_name(b"Desk\0\0", 30).unwrap(), "Desk");
        assert!(decode_name(&[], 30).is_err());
        assert!(decode_name(b"too long name here", 4).is_err());
    }

    #[test]
    fn encode_trims_and_limits() {
        assert_eq!(encode_name("  Desk  ", 30).unwrap(), b"Desk");
        assert!(encode_name("   ", 30).is_err());
        assert!(encode_name(&"x".repeat(31), 30).is_err());
        // Multibyte names are measured in bytes.
        assert_eq!(encode_name("Наушники", 30).unwrap(), "Наушники".as_bytes());
    }
}
