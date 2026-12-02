use thiserror::Error;

/// A payload that did not match the layout the device model documents.
///
/// Codecs never guess: an unexpected length or value range is an error so the
/// caller can re-read the state instead of trusting a fabricated value.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("{what}: expected exactly {expected} bytes, got {actual}")]
    Length {
        what: &'static str,
        expected: usize,
        actual: usize,
    },

    #[error("{what}: unexpected value {value}")]
    Value { what: &'static str, value: u32 },

    #[error("{what}: value {value} out of range {min}..={max}")]
    Range {
        what: &'static str,
        value: i64,
        min: i64,
        max: i64,
    },

    #[error("{what}: echo {echo} does not match expected {expected}")]
    Echo {
        what: &'static str,
        expected: u8,
        echo: u8,
    },

    #[error("frame: {0}")]
    Frame(&'static str),

    #[error("invalid UTF-8 device name")]
    Utf8,

    #[error("{0}")]
    Other(String),
}
