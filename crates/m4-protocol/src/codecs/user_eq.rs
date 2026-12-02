//! Feature 8 (userEQ): configuration, per-band gains, frequencies, bass boost.
//!
//! Gains are signed 8-bit values in units of 0.1 dB.

use crate::error::ProtocolError;

/// `0x1000` → `[bands, min i8, max i8, selectablePreset?, userPresets?]`.
///
/// The M4 sends two extra bytes after the gain range; they are kept in
/// `extra` because their meaning is not established.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqConfig {
    pub band_count: u8,
    /// Minimum gain in 0.1 dB.
    pub min_db: i8,
    /// Maximum gain in 0.1 dB.
    pub max_db: i8,
    pub extra: Vec<u8>,
}

impl EqConfig {
    /// Minimum gain range in decibels.
    pub fn min_gain_db(&self) -> f32 {
        f32::from(self.min_db) / 10.0
    }

    /// Maximum gain range in decibels.
    pub fn max_gain_db(&self) -> f32 {
        f32::from(self.max_db) / 10.0
    }
}

/// `0x1000` decoder. Requires `[bands 1..=16, min < max]`.
pub fn decode_config(payload: &[u8]) -> Result<EqConfig, ProtocolError> {
    if payload.len() < 3 {
        return Err(ProtocolError::Length {
            what: "EQ config",
            expected: 3,
            actual: payload.len(),
        });
    }
    let bands = payload[0];
    let (min_db, max_db) = (payload[1] as i8, payload[2] as i8);
    if bands == 0 || bands > 16 || min_db >= max_db {
        return Err(ProtocolError::Value {
            what: "EQ config (bands > 0, min < max)",
            value: u32::from(bands),
        });
    }
    Ok(EqConfig {
        band_count: bands,
        min_db,
        max_db,
        extra: payload[3..].to_vec(),
    })
}

/// `0x1003 [any]` → one gain per band.
pub fn decode_all_gains(payload: &[u8], band_count: usize) -> Result<Vec<f32>, ProtocolError> {
    if payload.len() != band_count {
        return Err(ProtocolError::Length {
            what: "all EQ gains",
            expected: band_count,
            actual: payload.len(),
        });
    }
    Ok(payload
        .iter()
        .map(|raw| f32::from(*raw as i8) / 10.0)
        .collect())
}

/// `0x1002 [band]` → `[gain]` or `[band, gain]`; an echo must match.
pub fn decode_band_gain(payload: &[u8], band: u8) -> Result<f32, ProtocolError> {
    match payload {
        [gain] => Ok(f32::from(*gain as i8) / 10.0),
        [echo, gain] if *echo == band => Ok(f32::from(*gain as i8) / 10.0),
        [echo, _] => Err(ProtocolError::Echo {
            what: "EQ band",
            expected: band,
            echo: *echo,
        }),
        _ => Err(ProtocolError::Length {
            what: "EQ band gain",
            expected: 1,
            actual: payload.len(),
        }),
    }
}

/// `0x1001 [band, gain i8]`; gain must be representable in 0.1 dB steps.
pub fn encode_band_gain(band: u8, gain_db: f32) -> Result<[u8; 2], ProtocolError> {
    let raw = gain_db * 10.0;
    if !raw.is_finite() || raw.fract() != 0.0 || raw < -128.0 || raw > 127.0 {
        return Err(ProtocolError::Range {
            what: "EQ gain (0.1 dB steps)",
            value: (gain_db * 10.0) as i64,
            min: -128,
            max: 127,
        });
    }
    Ok([band, (raw as i8) as u8])
}

/// `0x100B [band]` → `[band, Hz u16 BE]`; the echo must match.
pub fn decode_band_frequency(payload: &[u8], band: u8) -> Result<u16, ProtocolError> {
    match payload {
        [echo, hi, lo] if *echo == band => Ok(u16::from_be_bytes([*hi, *lo])),
        [echo, _, _] => Err(ProtocolError::Echo {
            what: "EQ frequency",
            expected: band,
            echo: *echo,
        }),
        _ => Err(ProtocolError::Length {
            what: "EQ frequency",
            expected: 3,
            actual: payload.len(),
        }),
    }
}

/// `0x1009` → `[0/1]`.
pub fn decode_bass_boost(payload: &[u8]) -> Result<bool, ProtocolError> {
    crate::codecs::switch::decode(payload, "bass boost")
}

/// `0x1008` ← `[0/1]`.
pub fn encode_bass_boost(enabled: bool) -> [u8; 1] {
    crate::codecs::switch::encode(enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_is_strict() {
        let config = decode_config(&[5, 0xF8, 0x3C]).unwrap(); // -0.8 .. 6.0 dB
        assert_eq!(config.band_count, 5);
        assert!((config.min_gain_db() - -0.8).abs() < 1e-6);
        assert!((config.max_gain_db() - 6.0).abs() < 1e-6);
        assert!(decode_config(&[0, 1, 2]).is_err());
        assert!(decode_config(&[5, 10, 10]).is_err());
        assert!(decode_config(&[5]).is_err());
    }

    #[test]
    fn gains_are_signed_tenths() {
        let gains = decode_all_gains(&[0x1E, 0xF6, 0, 5, 10], 5).unwrap();
        assert_eq!(gains, vec![3.0, -1.0, 0.0, 0.5, 1.0]);
        assert!(decode_all_gains(&[0, 0], 5).is_err());
    }

    #[test]
    fn band_gain_accepts_both_forms() {
        assert_eq!(decode_band_gain(&[10], 2).unwrap(), 1.0);
        assert_eq!(decode_band_gain(&[2, 10], 2).unwrap(), 1.0);
        assert!(matches!(
            decode_band_gain(&[3, 10], 2).unwrap_err(),
            ProtocolError::Echo { .. }
        ));
    }

    #[test]
    fn band_gain_encoding_checks_steps() {
        assert_eq!(encode_band_gain(1, -2.5).unwrap(), [1, 0xE7]);
        assert!(encode_band_gain(1, 0.05).is_err());
        assert!(encode_band_gain(1, 13.0).is_err());
    }

    #[test]
    fn frequency_is_big_endian() {
        assert_eq!(decode_band_frequency(&[0, 0x00, 0x5A], 0).unwrap(), 90);
        assert_eq!(decode_band_frequency(&[1, 0x01, 0x45], 1).unwrap(), 325);
    }
}
