//! Feature 10 (deviceManagement / multipoint) codecs.

use crate::error::ProtocolError;

/// Highest device count we trust (matches the reference implementations).
pub const MAX_SANE_COUNT: usize = 64;

/// One entry of the paired-device list (`0x1401`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDeviceEntry {
    pub index: u8,
    pub priority: u8,
    pub connection_status: u8,
    pub name: String,
}

impl PairedDeviceEntry {
    pub fn is_connected(&self) -> bool {
        self.connection_status != 0
    }
}

/// Multipoint state: every paired device plus the connection limits.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MultipointState {
    pub devices: Vec<PairedDeviceEntry>,
    pub max_connections: Option<u8>,
    pub own_index: Option<u8>,
}

/// `0x1400` → `[count u16 BE]`.
pub fn decode_count(payload: &[u8]) -> Result<usize, ProtocolError> {
    if payload.len() != 2 {
        return Err(ProtocolError::Length {
            what: "paired device count",
            expected: 2,
            actual: payload.len(),
        });
    }
    let count = usize::from(u16::from_be_bytes([payload[0], payload[1]]));
    if count > MAX_SANE_COUNT {
        return Err(ProtocolError::Value {
            what: "paired device count",
            value: count as u32,
        });
    }
    Ok(count)
}

/// `0x1401 [index]` → `[index, priority, status, name…]`; the echo must match.
pub fn decode_entry(
    payload: &[u8],
    expected_index: u8,
) -> Result<PairedDeviceEntry, ProtocolError> {
    if payload.len() < 3 {
        return Err(ProtocolError::Length {
            what: "paired device entry",
            expected: 3,
            actual: payload.len(),
        });
    }
    if payload[0] != expected_index {
        return Err(ProtocolError::Echo {
            what: "paired device entry",
            expected: expected_index,
            echo: payload[0],
        });
    }
    Ok(PairedDeviceEntry {
        index: payload[0],
        priority: payload[1],
        connection_status: payload[2],
        name: crate::codecs::versions::decode_c_string(&payload[3..])?,
    })
}

/// `0x1402`/`0x1404` ← `[index]`.
pub fn encode_index(index: u8) -> Result<[u8; 1], ProtocolError> {
    if usize::from(index) >= MAX_SANE_COUNT {
        return Err(ProtocolError::Range {
            what: "paired device index",
            value: i64::from(index),
            min: 0,
            max: MAX_SANE_COUNT as i64 - 1,
        });
    }
    Ok([index])
}

/// `0x1404 [index]` → `[index, status]`; status 1 = connected, echo must match.
pub fn decode_connection_status(payload: &[u8], expected_index: u8) -> Result<bool, ProtocolError> {
    match payload {
        [echo, status] if *echo == expected_index => match status {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(ProtocolError::Value {
                what: "peer connection status",
                value: u32::from(*other),
            }),
        },
        [echo, _] => Err(ProtocolError::Echo {
            what: "peer connection status",
            expected: expected_index,
            echo: *echo,
        }),
        _ => Err(ProtocolError::Length {
            what: "peer connection status",
            expected: 2,
            actual: payload.len(),
        }),
    }
}

/// `0x1407`/`0x1409` → one byte.
pub fn decode_single_byte(payload: &[u8], what: &'static str) -> Result<u8, ProtocolError> {
    match payload {
        [value] => Ok(*value),
        _ => Err(ProtocolError::Length {
            what,
            expected: 1,
            actual: payload.len(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_is_big_endian_and_bounded() {
        assert_eq!(decode_count(&[0, 2]).unwrap(), 2);
        assert!(decode_count(&[0xFF, 0xFF]).is_err());
        assert!(decode_count(&[1]).is_err());
    }

    #[test]
    fn entry_decodes_name() {
        let entry = decode_entry(&[0, 1, 1, b'P', b'C', 0], 0).unwrap();
        assert_eq!(entry.name, "PC");
        assert!(entry.is_connected());
        assert_eq!(entry.priority, 1);
    }

    #[test]
    fn entry_echo_is_checked() {
        assert!(matches!(
            decode_entry(&[1, 0, 0], 0).unwrap_err(),
            ProtocolError::Echo { .. }
        ));
    }

    #[test]
    fn connection_status_is_checked() {
        assert!(decode_connection_status(&[0, 1], 0).unwrap());
        assert!(!decode_connection_status(&[0, 0], 0).unwrap());
        assert!(decode_connection_status(&[0, 2], 0).is_err());
    }
}
