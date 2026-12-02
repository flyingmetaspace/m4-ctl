//! Local sound check: three stages (bass ≤ 500 Hz, mid, treble ≥ 3 kHz), each
//! an A/B comparison of +2 dB against −2 dB on that stage's bands, clamped to
//! ±6 dB and the device range. This is a self-guided EQ comparison, not the
//! manufacturer's sound personalization.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCheckStage {
    Bass = 0,
    Midrange = 1,
    Treble = 2,
    Finished = 3,
}

pub const CHANGE_DB: f32 = 2.0;
pub const LIMIT_DB: f32 = 6.0;

#[derive(Debug, Clone)]
pub struct SoundCheck {
    frequencies: Vec<u16>,
    minimum_db: f32,
    maximum_db: f32,
    stage: SoundCheckStage,
    initial: Vec<f32>,
    confirmed: Vec<f32>,
    candidate_a: Vec<f32>,
    candidate_b: Vec<f32>,
}

impl SoundCheck {
    pub fn new(
        gains_db: &[f32],
        frequencies_hz: &[u16],
        minimum_db: f32,
        maximum_db: f32,
    ) -> Result<Self, String> {
        if gains_db.is_empty()
            || gains_db.len() > 16
            || gains_db.len() != frequencies_hz.len()
            || minimum_db > maximum_db
        {
            return Err("sound check needs one gain per known band frequency".into());
        }
        let mut check = Self {
            frequencies: frequencies_hz.to_vec(),
            minimum_db,
            maximum_db,
            stage: SoundCheckStage::Bass,
            initial: gains_db.to_vec(),
            confirmed: gains_db.to_vec(),
            candidate_a: Vec::new(),
            candidate_b: Vec::new(),
        };
        check.prepare();
        Ok(check)
    }

    pub fn stage(&self) -> SoundCheckStage {
        self.stage
    }

    pub fn initial(&self) -> &[f32] {
        &self.initial
    }

    pub fn confirmed(&self) -> &[f32] {
        &self.confirmed
    }

    pub fn candidate_a(&self) -> &[f32] {
        &self.candidate_a
    }

    pub fn candidate_b(&self) -> &[f32] {
        &self.candidate_b
    }

    pub fn is_running(&self) -> bool {
        self.stage != SoundCheckStage::Finished
    }

    /// Record the curve the headset read back after a write.
    pub fn confirm(&mut self, applied_db: &[f32]) {
        if applied_db.len() == self.initial.len() {
            self.confirmed = applied_db.to_vec();
        }
    }

    /// Keep the confirmed curve and advance to the next stage.
    pub fn next(&mut self) {
        if self.stage == SoundCheckStage::Finished {
            return;
        }
        self.stage = match self.stage {
            SoundCheckStage::Bass => SoundCheckStage::Midrange,
            SoundCheckStage::Midrange => SoundCheckStage::Treble,
            _ => SoundCheckStage::Finished,
        };
        self.prepare();
    }

    /// Both comparison curves for one stage: that stage's bands +2 dB (A) and
    /// −2 dB (B), clamped and rounded to 0.1 dB; other bands unchanged.
    pub fn comparison_curves(
        gains_db: &[f32],
        frequencies_hz: &[u16],
        stage: u8,
        minimum_db: f32,
        maximum_db: f32,
    ) -> (Vec<f32>, Vec<f32>) {
        let low = (-LIMIT_DB).max(minimum_db);
        let high = LIMIT_DB.min(maximum_db);
        let shift = |change: f32| -> Vec<f32> {
            gains_db
                .iter()
                .zip(frequencies_hz)
                .map(|(gain, frequency)| {
                    if in_stage(*frequency, stage) {
                        let target = (gain + change).clamp(low, high);
                        (target * 10.0).round() / 10.0
                    } else {
                        *gain
                    }
                })
                .collect()
        };
        (shift(CHANGE_DB), shift(-CHANGE_DB))
    }

    fn prepare(&mut self) {
        while self.stage != SoundCheckStage::Finished {
            let (a, b) = Self::comparison_curves(
                &self.confirmed,
                &self.frequencies,
                self.stage as u8,
                self.minimum_db,
                self.maximum_db,
            );
            if a != b {
                self.candidate_a = a;
                self.candidate_b = b;
                return;
            }
            self.stage = match self.stage {
                SoundCheckStage::Bass => SoundCheckStage::Midrange,
                SoundCheckStage::Midrange => SoundCheckStage::Treble,
                _ => SoundCheckStage::Finished,
            };
        }
        self.candidate_a = Vec::new();
        self.candidate_b = Vec::new();
    }
}

fn in_stage(frequency: u16, stage: u8) -> bool {
    match stage {
        0 => frequency <= 500,
        1 => frequency > 500 && frequency < 3000,
        _ => frequency >= 3000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // M4 frequencies: 90 / 325 / 1500 / 6500 / 6500 Hz.
    const FREQS: [u16; 5] = [90, 325, 1500, 6500, 6500];

    #[test]
    fn bass_stage_raises_only_low_bands() {
        let (a, b) = SoundCheck::comparison_curves(&[0.0; 5], &FREQS, 0, -5.6, 6.0);
        assert_eq!(a, vec![2.0, 2.0, 0.0, 0.0, 0.0]);
        assert_eq!(b, vec![-2.0, -2.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn curves_are_clamped_to_the_device_range() {
        // A band already at +6 dB cannot rise further.
        let (a, _) =
            SoundCheck::comparison_curves(&[6.0, 5.0, 0.0, 0.0, 0.0], &FREQS, 0, -5.6, 6.0);
        assert_eq!(a[0], 6.0);
        assert_eq!(a[1], 6.0);
    }

    #[test]
    fn treble_stage_handles_duplicate_frequencies() {
        let (a, _) = SoundCheck::comparison_curves(&[0.0; 5], &FREQS, 2, -5.6, 6.0);
        assert_eq!(a, vec![0.0, 0.0, 0.0, 2.0, 2.0]);
    }

    #[test]
    fn advances_through_three_stages() {
        let mut check = SoundCheck::new(&[0.0; 5], &FREQS, -5.6, 6.0).unwrap();
        assert_eq!(check.stage(), SoundCheckStage::Bass);
        check.next();
        assert_eq!(check.stage(), SoundCheckStage::Midrange);
        check.next();
        assert_eq!(check.stage(), SoundCheckStage::Treble);
        check.next();
        assert_eq!(check.stage(), SoundCheckStage::Finished);
        assert!(!check.is_running());
    }
}
