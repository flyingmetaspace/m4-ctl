//! Simple 1-byte on/off codecs shared by many getters.

use crate::error::ProtocolError;

/// Decode exactly one byte of 0 or 1.
pub fn decode(payload: &[u8], what: &'static str) -> Result<bool, ProtocolError> {
    match payload {
        [0] => Ok(false),
        [1] => Ok(true),
        [value] => Err(ProtocolError::Value {
            what,
            value: u32::from(*value),
        }),
        _ => Err(ProtocolError::Length {
            what,
            expected: 1,
            actual: payload.len(),
        }),
    }
}

/// Encode a bool as one byte.
pub fn encode(value: bool) -> [u8; 1] {
    [u8::from(value)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_is_strict() {
        assert!(decode(&[1], "x").unwrap());
        assert!(!decode(&[0], "x").unwrap());
        assert!(decode(&[2], "x").is_err());
        assert!(decode(&[], "x").is_err());
        assert!(decode(&[0, 1], "x").is_err());
        assert_eq!(encode(true), [1]);
        assert_eq!(encode(false), [0]);
    }
}
