//! Feature 2 (device) and 16 (personalizedSound) codecs.

use crate::error::ProtocolError;

/// `0x0402`/`0x0482` wear state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WearState {
    Unknown = 0,
    InCase = 1,
    NotWorn = 2,
    Worn = 3,
}

impl WearState {
    pub fn from_byte(value: u8) -> Result<Self, ProtocolError> {
        match value {
            0 => Ok(Self::Unknown),
            1 => Ok(Self::InCase),
            2 => Ok(Self::NotWorn),
            3 => Ok(Self::Worn),
            other => Err(ProtocolError::Value {
                what: "wear state",
                value: u32::from(other),
            }),
        }
    }
}

/// `0x2001` Sound Personalization progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonalizationState {
    NotParameterized = 0,
    Calibrating = 1,
    Calibrated = 2,
    ActivationInhibited = 3,
}

impl PersonalizationState {
    pub fn from_byte(value: u8) -> Result<Self, ProtocolError> {
        match value {
            0 => Ok(Self::NotParameterized),
            1 => Ok(Self::Calibrating),
            2 => Ok(Self::Calibrated),
            3 => Ok(Self::ActivationInhibited),
            other => Err(ProtocolError::Value {
                what: "personalization state",
                value: u32::from(other),
            }),
        }
    }
}

/// `0x0405`/`0x0406` BT compatibility mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtCompatibilityMode {
    BetterAudio = 0,
    BetterCompatibility = 1,
}

impl BtCompatibilityMode {
    pub fn from_byte(value: u8) -> Result<Self, ProtocolError> {
        match value {
            0 => Ok(Self::BetterAudio),
            1 => Ok(Self::BetterCompatibility),
            other => Err(ProtocolError::Value {
                what: "BT compatibility mode",
                value: u32::from(other),
            }),
        }
    }
}

/// `0x0402` → one byte, 0..=3.
pub fn decode_wear_state(payload: &[u8]) -> Result<WearState, ProtocolError> {
    match payload {
        [value] => WearState::from_byte(*value),
        _ => Err(ProtocolError::Length {
            what: "wear state",
            expected: 1,
            actual: payload.len(),
        }),
    }
}

/// `0x2001` → one byte, 0..=3.
pub fn decode_personalization(payload: &[u8]) -> Result<PersonalizationState, ProtocolError> {
    match payload {
        [value] => PersonalizationState::from_byte(*value),
        _ => Err(ProtocolError::Length {
            what: "personalization state",
            expected: 1,
            actual: payload.len(),
        }),
    }
}

/// `0x0406` → one byte, 0 or 1.
pub fn decode_bt_compatibility(payload: &[u8]) -> Result<BtCompatibilityMode, ProtocolError> {
    match payload {
        [value] => BtCompatibilityMode::from_byte(*value),
        _ => Err(ProtocolError::Length {
            what: "BT compatibility mode",
            expected: 1,
            actual: payload.len(),
        }),
    }
}

/// `0x0405` ← `[mode]`.
pub fn encode_bt_compatibility(mode: BtCompatibilityMode) -> [u8; 1] {
    [mode as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wear_state_is_strict() {
        assert_eq!(decode_wear_state(&[3]).unwrap(), WearState::Worn);
        assert!(decode_wear_state(&[4]).is_err());
        assert!(decode_wear_state(&[0, 0]).is_err());
    }

    #[test]
    fn bt_compatibility_round_trips() {
        assert_eq!(
            decode_bt_compatibility(&[1]).unwrap(),
            BtCompatibilityMode::BetterCompatibility
        );
        assert_eq!(
            encode_bt_compatibility(BtCompatibilityMode::BetterAudio),
            [0]
        );
        assert!(decode_bt_compatibility(&[2]).is_err());
    }
}
