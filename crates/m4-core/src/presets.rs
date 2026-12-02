//! EQ presets: built-in curves plus user presets in `presets.json`.
//!
//! Presets live only in the app; a preset is "active" when the headset curve
//! matches it. Values are this project's own, not Sennheiser's.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_NAME_LENGTH: usize = 40;
const FILE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqPreset {
    pub name: String,
    /// Gains in 0.1 dB steps (signed).
    pub gains_tenths: Vec<i8>,
    pub built_in: bool,
}

impl EqPreset {
    pub fn gains_db(&self) -> Vec<f32> {
        self.gains_tenths
            .iter()
            .map(|g| f32::from(*g) / 10.0)
            .collect()
    }

    pub fn matches(&self, gains_tenths: &[i8]) -> bool {
        self.gains_tenths == gains_tenths
    }
}

/// Built-in presets: 5 bands, within ±6 dB.
pub fn built_in() -> Vec<EqPreset> {
    let preset = |name: &str, gains: [i8; 5]| EqPreset {
        name: name.to_string(),
        gains_tenths: gains.to_vec(),
        built_in: true,
    };
    vec![
        preset("Neutral", [0, 0, 0, 0, 0]),
        preset("Music", [30, 10, 0, 10, 20]),
        preset("Movie", [40, 15, 0, 10, 0]),
        preset("Voice", [-30, -10, 25, 20, 0]),
        preset("Gaming", [20, -10, 10, 30, 10]),
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub enum PresetError {
    InvalidName(String),
    ReservedName(String),
    InvalidGains(String),
    Io(String),
    Corrupt(String),
}

impl std::fmt::Display for PresetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidName(message)
            | Self::ReservedName(message)
            | Self::InvalidGains(message)
            | Self::Io(message)
            | Self::Corrupt(message) => write!(f, "{message}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PresetStore {
    path: PathBuf,
    own: Vec<EqPreset>,
}

#[derive(Serialize, Deserialize)]
struct PresetFile {
    version: u32,
    presets: Vec<PresetEntry>,
}

#[derive(Serialize, Deserialize)]
struct PresetEntry {
    name: String,
    gains: Vec<i8>,
}

impl PresetStore {
    /// Load from disk. A corrupt file is set aside, never overwritten.
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut own = Vec::new();
        if let Ok(content) = std::fs::read_to_string(&path) {
            match serde_json::from_str::<PresetFile>(&content) {
                Ok(file) if file.version == FILE_VERSION => {
                    for entry in file.presets {
                        let name = entry.name.trim().to_string();
                        let reserved = built_in()
                            .iter()
                            .any(|preset| preset.name.eq_ignore_ascii_case(&name));
                        if name.is_empty()
                            || name.len() > MAX_NAME_LENGTH
                            || reserved
                            || own
                                .iter()
                                .any(|p: &EqPreset| p.name.eq_ignore_ascii_case(&name))
                            || invalid_gains(&entry.gains).is_some()
                        {
                            continue;
                        }
                        own.push(EqPreset {
                            name,
                            gains_tenths: entry.gains,
                            built_in: false,
                        });
                    }
                }
                _ => {
                    if let Some(parent) = path.parent() {
                        let aside = parent.join(format!(
                            "presets.broken-{}.json",
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or_default()
                        ));
                        let _ = std::fs::rename(&path, aside);
                    }
                }
            }
        }
        Self { path, own }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Built-in first, then user presets in file order.
    pub fn all(&self) -> Vec<EqPreset> {
        let mut presets = built_in();
        presets.extend(self.own.iter().cloned());
        presets
    }

    pub fn find(&self, name: &str) -> Option<EqPreset> {
        self.all()
            .into_iter()
            .find(|preset| preset.name.eq_ignore_ascii_case(name.trim()))
    }

    /// The preset matching the current curve: user presets before built-in.
    pub fn find_matching(&self, gains_tenths: &[i8]) -> Option<EqPreset> {
        self.own
            .iter()
            .find(|preset| preset.matches(gains_tenths))
            .cloned()
            .or_else(|| {
                built_in()
                    .into_iter()
                    .find(|preset| preset.matches(gains_tenths))
            })
    }

    /// Create or replace a user preset of the same name.
    pub fn save(&mut self, name: &str, gains_tenths: &[i8]) -> Result<EqPreset, PresetError> {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.len() > MAX_NAME_LENGTH {
            return Err(PresetError::InvalidName(format!(
                "name must be 1..={MAX_NAME_LENGTH} characters"
            )));
        }
        if built_in()
            .iter()
            .any(|preset| preset.name.eq_ignore_ascii_case(trimmed))
        {
            return Err(PresetError::ReservedName(format!(
                "{trimmed} is a built-in preset"
            )));
        }
        if let Some(problem) = invalid_gains(gains_tenths) {
            return Err(PresetError::InvalidGains(problem));
        }
        let preset = EqPreset {
            name: trimmed.to_string(),
            gains_tenths: gains_tenths.to_vec(),
            built_in: false,
        };
        self.own
            .retain(|existing| !existing.name.eq_ignore_ascii_case(trimmed));
        self.own.push(preset.clone());
        self.write().map_err(PresetError::Io)?;
        Ok(preset)
    }

    pub fn delete(&mut self, name: &str) -> Result<bool, PresetError> {
        let before = self.own.len();
        self.own
            .retain(|preset| !preset.name.eq_ignore_ascii_case(name.trim()));
        if self.own.len() == before {
            return Ok(false);
        }
        self.write().map_err(PresetError::Io)?;
        Ok(true)
    }

    fn write(&self) -> Result<(), String> {
        let file = PresetFile {
            version: FILE_VERSION,
            presets: self
                .own
                .iter()
                .map(|preset| PresetEntry {
                    name: preset.name.clone(),
                    gains: preset.gains_tenths.clone(),
                })
                .collect(),
        };
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        // Write to a temp file and rename: a crash never leaves a half file.
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(&temp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, &self.path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn invalid_gains(gains: &[i8]) -> Option<String> {
    if gains.is_empty() || gains.len() > 16 {
        return Some("1 to 16 gains expected".into());
    }
    for gain in gains {
        if !(-128..=127).contains(gain) {
            return Some(format!("gain {gain} out of range"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_ins_are_five_bands() {
        for preset in built_in() {
            assert_eq!(preset.gains_tenths.len(), 5);
            assert!(preset.built_in);
        }
    }

    #[test]
    fn save_and_match_round_trip() {
        let dir = std::env::temp_dir().join(format!("m4-presets-{}", std::process::id()));
        let path = dir.join("presets.json");
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = PresetStore::load(&path);
        assert!(
            store.find_matching(&[30, 10, 0, 10, 20]).is_some(),
            "Music matches"
        );

        let saved = store.save("MyCurve", &[5, 4, 3, 2, 1]).unwrap();
        assert_eq!(saved.name, "MyCurve");
        let reloaded = PresetStore::load(&path);
        assert_eq!(
            reloaded.find("mycurve").unwrap().gains_tenths,
            vec![5, 4, 3, 2, 1]
        );
        assert!(reloaded.find_matching(&[5, 4, 3, 2, 1]).is_some());
    }

    #[test]
    fn reserved_names_are_rejected() {
        let mut store = PresetStore::load(std::env::temp_dir().join("m4-none.json"));
        assert!(matches!(
            store.save("music", &[0, 0, 0, 0, 0]),
            Err(PresetError::ReservedName(_))
        ));
    }

    #[test]
    fn invalid_gains_are_rejected() {
        let mut store = PresetStore::load(std::env::temp_dir().join("m4-none.json"));
        assert!(matches!(
            store.save("x", &[]),
            Err(PresetError::InvalidGains(_))
        ));
    }
}
