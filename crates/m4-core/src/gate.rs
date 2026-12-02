//! Feature gating by model and firmware.
//!
//! Unknown firmware means conservative: only what is proven unconditionally.
//! This build targets the MOMENTUM 4; M5-only spatial controls stay disabled.

use m4_protocol::codecs::FirmwareVersion;

#[derive(Debug, Clone)]
pub struct FeatureGate {
    pub firmware: Option<FirmwareVersion>,
    pub model_id: Option<String>,
}

impl FeatureGate {
    /// Bass boost is rejected below firmware 3.0.
    pub const BASS_BOOST_MIN: FirmwareVersion = FirmwareVersion::new(3, 0, 0);
    /// The user EQ exists from firmware 2.12.
    pub const EQUALIZER_MIN: FirmwareVersion = FirmwareVersion::new(2, 12, 0);

    pub fn new(firmware: Option<FirmwareVersion>, model_id: Option<String>) -> Self {
        Self { firmware, model_id }
    }

    pub fn is_momentum4(&self) -> bool {
        self.model_id
            .as_deref()
            .is_some_and(|model| is_model(model, "M4AEBT"))
    }

    pub fn is_momentum5(&self) -> bool {
        self.model_id
            .as_deref()
            .is_some_and(|model| is_model(model, "M5AEBT"))
    }

    /// Writes are only allowed on a known, supported model.
    pub fn writable(&self) -> bool {
        self.firmware.is_some() && self.is_momentum4()
    }

    pub fn bass_boost(&self) -> bool {
        self.writable() && self.firmware.is_some_and(|fw| fw >= Self::BASS_BOOST_MIN)
    }

    pub fn equalizer(&self) -> bool {
        self.writable() && self.firmware.is_some_and(|fw| fw >= Self::EQUALIZER_MIN)
    }
}

/// Product name for the UI.
pub fn product_name(model_id: Option<&str>) -> &'static str {
    let gate = FeatureGate::new(None, model_id.map(str::to_string));
    if gate.is_momentum4() {
        "MOMENTUM 4"
    } else if gate.is_momentum5() {
        "MOMENTUM 5"
    } else {
        "MOMENTUM"
    }
}

/// Max device-name length in UTF-8 bytes: 16 on the M5, otherwise 30.
pub fn max_name_bytes(model_id: Option<&str>) -> usize {
    if FeatureGate::new(None, model_id.map(str::to_string)).is_momentum5() {
        16
    } else {
        30
    }
}

/// Colour variants Sennheiser ships for the MOMENTUM 4. The device reports the
/// finish inside the model id (e.g. `M4AEBT Teal`); anything unrecognised is
/// the default black finish.
pub const M4_COLOURS: &[&str] = &[
    "black", "white", "graphite", "copper", "denim", "brown", "teal", "pride", "se80y", "yotd",
];

/// Extract the colour token from a reported model id.
pub fn model_colour(model_id: Option<&str>) -> &'static str {
    let Some(model_id) = model_id else {
        return "black";
    };
    let lower = model_id.to_ascii_lowercase();
    M4_COLOURS
        .iter()
        .copied()
        .find(|colour| lower.contains(colour))
        .unwrap_or("black")
}

fn is_model(model: &str, prefix: &str) -> bool {
    if model == prefix {
        return true;
    }
    if let Some(suffix) = model.strip_prefix(prefix) {
        suffix.starts_with(' ')
            && suffix.len() > 1
            && suffix[1..]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-')
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_m4_variants() {
        assert!(is_model("M4AEBT", "M4AEBT"));
        assert!(is_model("M4AEBT Black", "M4AEBT"));
        assert!(!is_model("M4AEBTX", "M4AEBT"));
        assert!(!is_model("M5AEBT", "M4AEBT"));
        assert!(!is_model("M4AEBT!", "M4AEBT"));
    }

    #[test]
    fn gates_by_firmware() {
        let gate = FeatureGate::new(Some(FirmwareVersion::new(3, 38, 3)), Some("M4AEBT".into()));
        assert!(gate.writable());
        assert!(gate.equalizer());
        assert!(gate.bass_boost());

        let old = FeatureGate::new(Some(FirmwareVersion::new(2, 11, 0)), Some("M4AEBT".into()));
        assert!(!old.equalizer());

        let unknown = FeatureGate::new(None, Some("M4AEBT".into()));
        assert!(!unknown.writable());
    }

    #[test]
    fn unknowns_are_read_only() {
        let gate = FeatureGate::new(Some(FirmwareVersion::new(3, 38, 3)), Some("M5AEBT".into()));
        assert!(!gate.writable(), "this build targets the M4 only");
    }

    #[test]
    fn colour_is_read_from_the_model_id() {
        assert_eq!(model_colour(Some("M4AEBT Teal")), "teal");
        assert_eq!(model_colour(Some("M4AEBT")), "black");
        assert_eq!(model_colour(Some("M4AEBT Graphite")), "graphite");
        assert_eq!(model_colour(Some("M4AEBT SE80Y")), "se80y");
        assert_eq!(model_colour(None), "black");
        assert_eq!(model_colour(Some("something else")), "black");
    }
}
