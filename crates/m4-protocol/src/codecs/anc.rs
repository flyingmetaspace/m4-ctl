//! Feature 13 (ANC): enable switch, level and the (mode, state) table.

use crate::error::ProtocolError;

/// Anti-Wind stage (ANC mode 1): 0 = off, 1 = max, 2 = auto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AntiWindMode {
    Off = 0,
    Maximum = 1,
    Automatic = 2,
}

impl AntiWindMode {
    pub fn from_byte(value: u8) -> Result<Self, ProtocolError> {
        match value {
            0 => Ok(Self::Off),
            1 => Ok(Self::Maximum),
            2 => Ok(Self::Automatic),
            other => Err(ProtocolError::Value {
                what: "anti-wind",
                value: u32::from(other),
            }),
        }
    }
}

pub const MODE_ANTI_WIND: u8 = 1;
pub const MODE_COMFORT: u8 = 2;
pub const MODE_ADAPTIVE: u8 = 3;

/// Contents of `0x1A01`: pairs (mode id, value). Known ids are 1 = Anti-Wind,
/// 2 = Comfort and 3 = Adaptive; unknown ids stay in `pairs` untouched.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AncModeTable {
    pub pairs: Vec<(u8, u8)>,
}

impl AncModeTable {
    pub fn get(&self, id: u8) -> Option<u8> {
        self.pairs
            .iter()
            .find(|(pair_id, _)| *pair_id == id)
            .map(|(_, value)| *value)
    }

    pub fn anti_wind(&self) -> Option<Result<AntiWindMode, ProtocolError>> {
        self.get(MODE_ANTI_WIND).map(AntiWindMode::from_byte)
    }

    pub fn comfort(&self) -> Option<u8> {
        self.get(MODE_COMFORT)
    }

    pub fn adaptive(&self) -> Option<bool> {
        self.get(MODE_ADAPTIVE).map(|value| value == 1)
    }
}

/// Fully decoded noise-control state (`0x1A05`, `0x1A01`, `0x1A03`, `0x1805`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AncSettings {
    pub enabled: bool,
    pub modes: AncModeTable,
    pub level: u8,
    pub transparent_hearing: bool,
}

/// How to write the mode table through `0x1A00`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AncModeWriteFormat {
    /// Full table as read from `0x1A01`, one value replaced.
    FullTable,
    /// Only the changed pair `[mode, state]`.
    SinglePair,
}

/// `0x1A05` → exactly one byte, 0 or 1.
pub fn decode_enabled(payload: &[u8]) -> Result<bool, ProtocolError> {
    crate::codecs::switch::decode(payload, "ANC enabled")
}

/// `0x1A04` ← `[0/1]`.
pub fn encode_enabled(enabled: bool) -> [u8; 1] {
    crate::codecs::switch::encode(enabled)
}

/// `0x1A03` → exactly one byte, 0..=100.
pub fn decode_level(payload: &[u8]) -> Result<u8, ProtocolError> {
    match payload {
        [level] if *level <= 100 => Ok(*level),
        [level] => Err(ProtocolError::Range {
            what: "ANC level",
            value: i64::from(*level),
            min: 0,
            max: 100,
        }),
        _ => Err(ProtocolError::Length {
            what: "ANC level",
            expected: 1,
            actual: payload.len(),
        }),
    }
}

/// `0x1A02` ← `[level]`, 0..=100.
pub fn encode_level(level: u8) -> Result<[u8; 1], ProtocolError> {
    if level <= 100 {
        Ok([level])
    } else {
        Err(ProtocolError::Range {
            what: "ANC level",
            value: i64::from(level),
            min: 0,
            max: 100,
        })
    }
}

/// `0x1A01` → `[id, value, id, value, …]`, at least one pair.
pub fn decode_modes(payload: &[u8]) -> Result<AncModeTable, ProtocolError> {
    if payload.is_empty() || !payload.len().is_multiple_of(2) || payload.len() > 254 {
        return Err(ProtocolError::Length {
            what: "ANC modes (pairs)",
            expected: 2,
            actual: payload.len(),
        });
    }
    let mut pairs: Vec<(u8, u8)> = Vec::with_capacity(payload.len() / 2);
    for chunk in payload.as_chunks::<2>().0 {
        let (id, value) = (chunk[0], chunk[1]);
        if pairs.iter().any(|(seen, _)| *seen == id) {
            return Err(ProtocolError::Value {
                what: "duplicate ANC mode id",
                value: u32::from(id),
            });
        }
        match id {
            MODE_ANTI_WIND if value > 2 => {
                return Err(ProtocolError::Value {
                    what: "anti-wind state",
                    value: u32::from(value),
                })
            }
            MODE_ADAPTIVE if value > 1 => {
                return Err(ProtocolError::Value {
                    what: "adaptive state",
                    value: u32::from(value),
                })
            }
            MODE_COMFORT if value > 1 => {
                return Err(ProtocolError::Value {
                    what: "comfort state",
                    value: u32::from(value),
                })
            }
            _ => {}
        }
        pairs.push((id, value));
    }
    Ok(AncModeTable { pairs })
}

/// `0x1A00` ← one mode's value.
pub fn encode_mode(
    current: &AncModeTable,
    mode_id: u8,
    value: u8,
    format: AncModeWriteFormat,
) -> Result<Vec<u8>, ProtocolError> {
    let valid = match mode_id {
        MODE_ANTI_WIND => value <= 2,
        MODE_COMFORT | MODE_ADAPTIVE => value <= 1,
        other => {
            return Err(ProtocolError::Value {
                what: "ANC mode id (only 1, 2, 3 writable)",
                value: u32::from(other),
            })
        }
    };
    if !valid {
        return Err(ProtocolError::Value {
            what: "ANC mode state",
            value: u32::from(value),
        });
    }

    if format == AncModeWriteFormat::SinglePair {
        return Ok(vec![mode_id, value]);
    }

    if !current.pairs.iter().any(|(id, _)| *id == mode_id) {
        return Err(ProtocolError::Value {
            what: "ANC mode missing from read table",
            value: u32::from(mode_id),
        });
    }
    Ok(current
        .pairs
        .iter()
        .flat_map(|(id, old)| [*id, if *id == mode_id { value } else { *old }])
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enables_are_strict() {
        assert!(decode_enabled(&[1]).unwrap());
        assert!(!decode_enabled(&[0]).unwrap());
        assert!(decode_enabled(&[2]).is_err());
        assert!(decode_enabled(&[]).is_err());
    }

    #[test]
    fn levels_are_strict() {
        assert_eq!(decode_level(&[100]).unwrap(), 100);
        assert!(decode_level(&[101]).is_err());
        assert!(decode_level(&[0, 1]).is_err());
        assert!(encode_level(101).is_err());
    }

    #[test]
    fn modes_are_decoded() {
        let table = decode_modes(&[1, 2, 2, 0, 3, 1]).unwrap();
        assert_eq!(table.anti_wind().unwrap().unwrap(), AntiWindMode::Automatic);
        assert_eq!(table.comfort(), Some(0));
        assert_eq!(table.adaptive(), Some(true));
    }

    #[test]
    fn malformed_modes_are_rejected() {
        assert!(decode_modes(&[1]).is_err());
        assert!(decode_modes(&[1, 5]).is_err());
        assert!(decode_modes(&[3, 2]).is_err());
        assert!(decode_modes(&[1, 0, 1, 1]).is_err());
    }

    #[test]
    fn full_table_write_keeps_siblings() {
        let current = decode_modes(&[1, 0, 2, 1, 3, 0]).unwrap();
        let payload =
            encode_mode(&current, MODE_ADAPTIVE, 1, AncModeWriteFormat::FullTable).unwrap();
        assert_eq!(payload, vec![1, 0, 2, 1, 3, 1]);
    }

    #[test]
    fn single_pair_write_is_two_bytes() {
        let current = AncModeTable::default();
        let payload =
            encode_mode(&current, MODE_ANTI_WIND, 2, AncModeWriteFormat::SinglePair).unwrap();
        assert_eq!(payload, vec![1, 2]);
    }
}
