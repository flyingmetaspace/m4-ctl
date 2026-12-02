//! Feature 4 (genericAudio): sound mode, prompts, codec, prompt language.

use crate::error::ProtocolError;

/// `0x0803`/`0x0804` sound mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundMode {
    Off = 0,
    Equalizer = 1,
    Podcast = 2,
    SoundPersonalization = 3,
}

impl SoundMode {
    pub fn from_byte(value: u8) -> Result<Self, ProtocolError> {
        match value {
            0 => Ok(Self::Off),
            1 => Ok(Self::Equalizer),
            2 => Ok(Self::Podcast),
            3 => Ok(Self::SoundPersonalization),
            other => Err(ProtocolError::Value {
                what: "sound mode",
                value: u32::from(other),
            }),
        }
    }
}

/// `0x0801`/`0x0802` tones and voice prompts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioPromptMode {
    Off = 0,
    TonesOnly = 1,
    TonesAndVoice = 2,
}

impl AudioPromptMode {
    pub fn from_byte(value: u8) -> Result<Self, ProtocolError> {
        match value {
            0 => Ok(Self::Off),
            1 => Ok(Self::TonesOnly),
            2 => Ok(Self::TonesAndVoice),
            other => Err(ProtocolError::Value {
                what: "audio prompt mode",
                value: u32::from(other),
            }),
        }
    }
}

/// `0x0807` prompt language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptLanguage {
    English = 0,
    German = 1,
    French = 2,
    Spanish = 3,
    Chinese = 4,
    Japanese = 5,
    Russian = 6,
    Korean = 7,
}

impl PromptLanguage {
    pub fn from_byte(value: u8) -> Result<Self, ProtocolError> {
        match value {
            0 => Ok(Self::English),
            1 => Ok(Self::German),
            2 => Ok(Self::French),
            3 => Ok(Self::Spanish),
            4 => Ok(Self::Chinese),
            5 => Ok(Self::Japanese),
            6 => Ok(Self::Russian),
            7 => Ok(Self::Korean),
            other => Err(ProtocolError::Value {
                what: "prompt language",
                value: u32::from(other),
            }),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::German => "Deutsch",
            Self::French => "Français",
            Self::Spanish => "Español",
            Self::Chinese => "中文",
            Self::Japanese => "日本語",
            Self::Russian => "Русский",
            Self::Korean => "한국어",
        }
    }
}

/// `0x0800` active Bluetooth codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothCodec {
    Sbc = 0,
    Aac = 1,
    AptX = 2,
    AptXLowLatency = 3,
    Mp3 = 4,
    AptXHd = 5,
    FastStream = 6,
    Lhdc = 7,
    AptXAdaptive = 8,
    AptXLossless = 9,
    Lc3 = 10,
    None = 255,
}

impl BluetoothCodec {
    pub fn from_byte(value: u8) -> Result<Self, ProtocolError> {
        match value {
            0 => Ok(Self::Sbc),
            1 => Ok(Self::Aac),
            2 => Ok(Self::AptX),
            3 => Ok(Self::AptXLowLatency),
            4 => Ok(Self::Mp3),
            5 => Ok(Self::AptXHd),
            6 => Ok(Self::FastStream),
            7 => Ok(Self::Lhdc),
            8 => Ok(Self::AptXAdaptive),
            9 => Ok(Self::AptXLossless),
            10 => Ok(Self::Lc3),
            255 => Ok(Self::None),
            other => Err(ProtocolError::Value {
                what: "bluetooth codec",
                value: u32::from(other),
            }),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sbc => "SBC",
            Self::Aac => "AAC",
            Self::AptX => "aptX",
            Self::AptXLowLatency => "aptX Low Latency",
            Self::Mp3 => "MP3",
            Self::AptXHd => "aptX HD",
            Self::FastStream => "FastStream",
            Self::Lhdc => "LHDC",
            Self::AptXAdaptive => "aptX Adaptive",
            Self::AptXLossless => "aptX Lossless",
            Self::Lc3 => "LC3",
            Self::None => "None",
        }
    }
}

/// `0x0804` → exactly `[0x00, mode]`.
pub fn decode_sound_mode(payload: &[u8]) -> Result<SoundMode, ProtocolError> {
    match payload {
        [0x00, mode] => SoundMode::from_byte(*mode),
        _ => Err(ProtocolError::Length {
            what: "sound mode ([00, mode])",
            expected: 2,
            actual: payload.len(),
        }),
    }
}

/// `0x0803` ← `[0x00, mode]`.
pub fn encode_sound_mode(mode: SoundMode) -> [u8; 2] {
    [0x00, mode as u8]
}

/// `0x0802` → one byte, 0..=2.
pub fn decode_audio_prompt(payload: &[u8]) -> Result<AudioPromptMode, ProtocolError> {
    match payload {
        [mode] => AudioPromptMode::from_byte(*mode),
        _ => Err(ProtocolError::Length {
            what: "audio prompt mode",
            expected: 1,
            actual: payload.len(),
        }),
    }
}

/// `0x0801` ← `[mode]`.
pub fn encode_audio_prompt(mode: AudioPromptMode) -> [u8; 1] {
    [mode as u8]
}

/// `0x0807` → one byte, known language.
pub fn decode_prompt_language(payload: &[u8]) -> Result<PromptLanguage, ProtocolError> {
    match payload {
        [language] => PromptLanguage::from_byte(*language),
        _ => Err(ProtocolError::Length {
            what: "prompt language",
            expected: 1,
            actual: payload.len(),
        }),
    }
}

/// `0x0800` → one byte.
pub fn decode_codec(payload: &[u8]) -> Result<BluetoothCodec, ProtocolError> {
    match payload {
        [codec] => BluetoothCodec::from_byte(*codec),
        _ => Err(ProtocolError::Length {
            what: "bluetooth codec",
            expected: 1,
            actual: payload.len(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_mode_round_trips() {
        assert_eq!(
            decode_sound_mode(&[0x00, 0x01]).unwrap(),
            SoundMode::Equalizer
        );
        assert_eq!(encode_sound_mode(SoundMode::Podcast), [0x00, 0x02]);
        assert!(decode_sound_mode(&[0x01, 0x01]).is_err());
        assert!(decode_sound_mode(&[0x00, 0x04]).is_err());
    }

    #[test]
    fn prompts_are_strict() {
        assert_eq!(
            decode_audio_prompt(&[2]).unwrap(),
            AudioPromptMode::TonesAndVoice
        );
        assert!(decode_audio_prompt(&[3]).is_err());
        assert!(decode_audio_prompt(&[]).is_err());
        assert_eq!(encode_audio_prompt(AudioPromptMode::Off), [0]);
    }

    #[test]
    fn codec_and_language_are_strict() {
        assert_eq!(decode_codec(&[5]).unwrap(), BluetoothCodec::AptXHd);
        assert_eq!(decode_codec(&[255]).unwrap(), BluetoothCodec::None);
        assert!(decode_codec(&[200]).is_err());
        assert_eq!(
            decode_prompt_language(&[6]).unwrap(),
            PromptLanguage::Russian
        );
        assert!(decode_prompt_language(&[8]).is_err());
    }
}
