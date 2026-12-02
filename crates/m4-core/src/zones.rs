//! Sound zones: places with a radius where the app applies an EQ preset once on
//! entry. Local only; coordinates are private data and never leave the machine.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_ZONES: usize = 16;
pub const MIN_RADIUS_M: u32 = 100;
pub const MAX_RADIUS_M: u32 = 50_000;
pub const MAX_NAME_LENGTH: usize = 40;
const MAX_BYTES: usize = 256 * 1024;

/// Schema version of `zones.json`; bumped on any incompatible change.
pub const FILE_VERSION: u32 = 1;

/// Position with accuracy (radius in meters) and the time it was measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocationFix {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy_m: f64,
    pub received_at: std::time::SystemTime,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZonePreset {
    pub name: String,
    pub model: String,
    pub frequencies: Vec<u16>,
    pub gains_tenths: Vec<i8>,
}

impl ZonePreset {
    pub fn matches(&self, model: &str, frequencies: &[u16]) -> bool {
        self.model == model && self.frequencies == frequencies
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundZone {
    pub name: String,
    pub device_address: String,
    pub latitude: f64,
    pub longitude: f64,
    pub radius_m: u32,
    pub preset: ZonePreset,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ZoneData {
    pub enabled: bool,
    pub zones: Vec<SoundZone>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ZoneError {
    Invalid(String),
    Io(String),
}

impl std::fmt::Display for ZoneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) | Self::Io(message) => write!(f, "{message}"),
        }
    }
}

/// Great-circle distance in meters.
pub fn distance(latitude: f64, longitude: f64, zone: &SoundZone) -> f64 {
    let lat_delta = (zone.latitude - latitude).to_radians();
    let lon_delta = (zone.longitude - longitude).to_radians();
    let haversine = (lat_delta / 2.0).sin().powi(2)
        + latitude.to_radians().cos()
            * zone.latitude.to_radians().cos()
            * (lon_delta / 2.0).sin().powi(2);
    12_742_000.0 * haversine.sqrt().clamp(0.0, 1.0).asin()
}

pub fn valid_coordinates(latitude: f64, longitude: f64) -> bool {
    latitude.is_finite()
        && longitude.is_finite()
        && (-90.0..=90.0).contains(&latitude)
        && (-180.0..=180.0).contains(&longitude)
}

pub fn validate(data: &ZoneData) -> Result<(), ZoneError> {
    if data.zones.len() > MAX_ZONES {
        return Err(ZoneError::Invalid("too many zones".into()));
    }
    let mut names: Vec<String> = Vec::new();
    for (index, zone) in data.zones.iter().enumerate() {
        if zone.name.trim().is_empty() || zone.name.len() > MAX_NAME_LENGTH {
            return Err(ZoneError::Invalid("invalid zone name".into()));
        }
        let key = zone.name.trim().to_uppercase();
        if names.contains(&key) {
            return Err(ZoneError::Invalid("duplicate zone name".into()));
        }
        names.push(key);
        if !is_address(&zone.device_address) {
            return Err(ZoneError::Invalid("invalid zone device".into()));
        }
        if !valid_coordinates(zone.latitude, zone.longitude) {
            return Err(ZoneError::Invalid("invalid zone coordinates".into()));
        }
        if zone.radius_m < MIN_RADIUS_M || zone.radius_m > MAX_RADIUS_M {
            return Err(ZoneError::Invalid("invalid zone radius".into()));
        }
        if zone.preset.frequencies.is_empty()
            || zone.preset.frequencies.len() > 16
            || zone.preset.frequencies.len() != zone.preset.gains_tenths.len()
            || zone.preset.name.len() > MAX_NAME_LENGTH
            || zone.preset.model.len() > 128
        {
            return Err(ZoneError::Invalid("invalid zone preset".into()));
        }
        for earlier in &data.zones[..index] {
            if earlier.device_address == zone.device_address
                && distance(zone.latitude, zone.longitude, earlier)
                    < f64::from(zone.radius_m + earlier.radius_m)
            {
                return Err(ZoneError::Invalid("zones for one device overlap".into()));
            }
        }
    }
    Ok(())
}

fn is_address(address: &str) -> bool {
    let parts: Vec<&str> = address.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_hexdigit()))
}

pub struct ZoneStore {
    path: PathBuf,
}

impl ZoneStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn load(&self) -> Result<ZoneData, ZoneError> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ZoneData::default())
            }
            Err(error) => return Err(ZoneError::Io(error.to_string())),
        };
        if bytes.len() > MAX_BYTES {
            return Err(ZoneError::Invalid("zone data exceeds size limit".into()));
        }
        let data: ZoneData = serde_json::from_slice(&bytes)
            .map_err(|_| ZoneError::Invalid("invalid zones".into()))?;
        validate(&data)?;
        Ok(data)
    }

    pub fn save(&self, data: &ZoneData) -> Result<(), ZoneError> {
        validate(data)?;
        let bytes = serde_json::to_vec_pretty(data).map_err(|e| ZoneError::Io(e.to_string()))?;
        if bytes.len() > MAX_BYTES {
            return Err(ZoneError::Invalid("zone data exceeds size limit".into()));
        }
        // Never overwrite a corrupt document: the user should see it.
        if self.path.exists() {
            if let Err(error) = self.load() {
                return Err(ZoneError::Invalid(format!(
                    "refusing to overwrite unreadable zones: {error}"
                )));
            }
        }
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| ZoneError::Io(e.to_string()))?;
            }
        }
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(&temp, bytes).map_err(|e| ZoneError::Io(e.to_string()))?;
        std::fs::rename(&temp, &self.path).map_err(|e| ZoneError::Io(e.to_string()))?;
        Ok(())
    }
}

/// Reports one zone entry when safely inside the radius. Leaving counts only
/// when the position is safely outside (50 m hysteresis); stale (> 120 s),
/// future or ambiguous positions change nothing.
#[derive(Default)]
pub struct ZoneTracker {
    active: Option<(String, String)>,
}

impl ZoneTracker {
    pub fn reset(&mut self) {
        self.active = None;
    }

    pub fn update(
        &mut self,
        fix: &LocationFix,
        zones: &[SoundZone],
        device_address: &str,
        model: &str,
        frequencies: &[u16],
        now: std::time::SystemTime,
    ) -> Option<SoundZone> {
        let age = now
            .duration_since(fix.received_at)
            .map(|d| d.as_secs_f64())
            .unwrap_or(-1.0);
        if !valid_coordinates(fix.latitude, fix.longitude)
            || !fix.accuracy_m.is_finite()
            || fix.accuracy_m < 0.0
            || fix.accuracy_m > 1_000_000.0
            || age < 0.0
            || age > 120.0
        {
            return None;
        }
        if validate(&ZoneData {
            enabled: true,
            zones: zones.to_vec(),
        })
        .is_err()
        {
            return None;
        }

        let matching: Vec<&SoundZone> = zones
            .iter()
            .filter(|zone| {
                zone.device_address == device_address && zone.preset.matches(model, frequencies)
            })
            .collect();

        let active = matching.iter().find(|zone| {
            self.active
                .as_ref()
                .is_some_and(|(name, device)| *name == zone.name && *device == zone.device_address)
        });
        if let Some(active) = active {
            if distance(fix.latitude, fix.longitude, active) - fix.accuracy_m
                <= f64::from(active.radius_m + 50)
            {
                return None;
            }
        }

        let candidates: Vec<&SoundZone> = matching
            .iter()
            .copied()
            .filter(|zone| {
                distance(fix.latitude, fix.longitude, zone) + fix.accuracy_m
                    <= f64::from(zone.radius_m)
            })
            .collect();
        if candidates.len() > 1 {
            return None;
        }
        if candidates.is_empty() {
            if !matching.iter().any(|zone| {
                distance(fix.latitude, fix.longitude, zone) - fix.accuracy_m
                    <= f64::from(zone.radius_m)
            }) {
                self.active = None;
            }
            return None;
        }

        let zone = candidates[0].clone();
        self.active = Some((zone.name.clone(), zone.device_address.clone()));
        Some(zone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn zone(name: &str, lat: f64, lon: f64, radius: u32) -> SoundZone {
        SoundZone {
            name: name.into(),
            device_address: "AA:BB:CC:DD:EE:FF".into(),
            latitude: lat,
            longitude: lon,
            radius_m: radius,
            preset: ZonePreset {
                name: "Music".into(),
                model: "M4AEBT".into(),
                frequencies: vec![90, 325, 1500, 6500, 6500],
                gains_tenths: vec![30, 10, 0, 10, 20],
            },
        }
    }

    #[test]
    fn validates_addresses_coordinates_and_overlap() {
        let good = ZoneData {
            enabled: true,
            zones: vec![zone("Home", 52.0, 13.0, 500)],
        };
        assert!(validate(&good).is_ok());

        let bad_address = ZoneData {
            enabled: true,
            zones: vec![SoundZone {
                device_address: "nope".into(),
                ..zone("Home", 52.0, 13.0, 500)
            }],
        };
        assert!(validate(&bad_address).is_err());

        let overlapping = ZoneData {
            enabled: true,
            zones: vec![zone("Home", 52.0, 13.0, 500), zone("Work", 52.0, 13.0, 500)],
        };
        assert!(validate(&overlapping).is_err());
    }

    #[test]
    fn tracker_fires_once_on_entry() {
        let zones = vec![zone("Home", 52.0, 13.0, 500)];
        let fix = LocationFix {
            latitude: 52.0,
            longitude: 13.0,
            accuracy_m: 10.0,
            received_at: SystemTime::now(),
        };
        let mut tracker = ZoneTracker::default();
        let freqs = [90, 325, 1500, 6500, 6500];
        assert!(tracker
            .update(
                &fix,
                &zones,
                "AA:BB:CC:DD:EE:FF",
                "M4AEBT",
                &freqs,
                SystemTime::now()
            )
            .is_some());
        // Still inside: no second entry.
        assert!(tracker
            .update(
                &fix,
                &zones,
                "AA:BB:CC:DD:EE:FF",
                "M4AEBT",
                &freqs,
                SystemTime::now()
            )
            .is_none());
    }

    #[test]
    fn tracker_ignores_stale_fixes() {
        let zones = vec![zone("Home", 52.0, 13.0, 500)];
        let fix = LocationFix {
            latitude: 52.0,
            longitude: 13.0,
            accuracy_m: 10.0,
            received_at: SystemTime::now() - Duration::from_secs(600),
        };
        let mut tracker = ZoneTracker::default();
        let freqs = [90, 325, 1500, 6500, 6500];
        assert!(tracker
            .update(
                &fix,
                &zones,
                "AA:BB:CC:DD:EE:FF",
                "M4AEBT",
                &freqs,
                SystemTime::now()
            )
            .is_none());
    }

    #[test]
    fn store_round_trips_and_protects_corrupt_files() {
        let dir = std::env::temp_dir().join(format!("m4-zones-{}", std::process::id()));
        let path = dir.join("zones.json");
        let _ = std::fs::remove_dir_all(&dir);
        let store = ZoneStore::new(&path);
        let data = ZoneData {
            enabled: true,
            zones: vec![zone("Home", 52.0, 13.0, 500)],
        };
        store.save(&data).unwrap();
        assert_eq!(store.load().unwrap(), data);

        std::fs::write(&path, b"{not json").unwrap();
        assert!(store.load().is_err());
        // Saving over the corrupt file is refused.
        assert!(store.save(&data).is_err());
    }
}
