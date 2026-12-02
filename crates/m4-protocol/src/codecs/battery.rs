//! Feature 3 (battery): level, charging state and the auto-power-off timer.

use crate::error::ProtocolError;

/// Timer ids used by `0x0600`/`0x0601`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerId {
    AutoPowerOff = 0,
    LimboTimeout = 1,
}

impl TimerId {
    pub fn byte(self) -> u8 {
        self as u8
    }
}

/// `0x0602` → 1 or 2 bytes, values 0..=2; byte 0 == 1 means charging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargingState {
    pub charging: bool,
}

impl ChargingState {
    pub fn decode(payload: &[u8]) -> Result<Self, ProtocolError> {
        if payload.is_empty() || payload.len() > 2 || payload.iter().any(|value| *value > 2) {
            return Err(ProtocolError::Length {
                what: "charging state",
                expected: 1,
                actual: payload.len(),
            });
        }
        Ok(Self {
            charging: payload[0] == 1,
        })
    }
}

/// `0x0603` → `[percent, …]`; the first value is the headset itself. `0xFF`
/// means "unavailable" and is dropped.
pub fn decode_battery(payload: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    if payload.is_empty() || payload.len() > 3 {
        return Err(ProtocolError::Length {
            what: "battery level",
            expected: 1,
            actual: payload.len(),
        });
    }
    let mut values = Vec::new();
    for value in payload {
        match *value {
            0..=100 => values.push(*value),
            0xFF => {}
            other => {
                return Err(ProtocolError::Value {
                    what: "battery level",
                    value: u32::from(other),
                })
            }
        }
    }
    Ok(values)
}

/// `0x0600 [timer, seconds u16 BE]`.
pub fn encode_timer(timer: TimerId, seconds: u16) -> [u8; 3] {
    let [hi, lo] = seconds.to_be_bytes();
    [timer.byte(), hi, lo]
}

/// `0x0601 [timer]` → `[timer, seconds u16 BE]`; the timer echo must match.
pub fn decode_timer(payload: &[u8], timer: TimerId) -> Result<u16, ProtocolError> {
    match payload {
        [echo, hi, lo] if *echo == timer.byte() => Ok(u16::from_be_bytes([*hi, *lo])),
        [echo, _, _] => Err(ProtocolError::Echo {
            what: "timer",
            expected: timer.byte(),
            echo: *echo,
        }),
        _ => Err(ProtocolError::Length {
            what: "timer",
            expected: 3,
            actual: payload.len(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_drops_unavailable() {
        assert_eq!(decode_battery(&[82]).unwrap(), vec![82]);
        assert_eq!(decode_battery(&[82, 0xFF]).unwrap(), vec![82]);
        assert!(decode_battery(&[101]).is_err());
        assert!(decode_battery(&[]).is_err());
    }

    #[test]
    fn charging_is_decoded() {
        assert!(ChargingState::decode(&[1]).unwrap().charging);
        assert!(!ChargingState::decode(&[0]).unwrap().charging);
        assert!(ChargingState::decode(&[3]).is_err());
        assert!(ChargingState::decode(&[]).is_err());
    }

    #[test]
    fn timer_round_trips() {
        let encoded = encode_timer(TimerId::AutoPowerOff, 1800);
        assert_eq!(encoded, [0, 0x07, 0x08]);
        assert_eq!(decode_timer(&encoded, TimerId::AutoPowerOff).unwrap(), 1800);
    }

    #[test]
    fn timer_echo_is_checked() {
        let err = decode_timer(&[1, 0, 0], TimerId::AutoPowerOff).unwrap_err();
        assert!(matches!(err, ProtocolError::Echo { .. }));
    }
}
