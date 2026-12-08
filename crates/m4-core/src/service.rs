//! The transaction layer: read before → write → read back → verify, and
//! restore related settings the headset changed as a side effect.
//!
//! Every user-visible setter goes through here. A write the device does not
//! confirm is an error, never a silent success.

use crate::client::Client;
use crate::error::CoreError;
use crate::gate::FeatureGate;
use crate::state::{
    BehaviorSetting, BehaviorState, ConnectionState, HeadsetState, NoiseControlMode,
    NoiseControlState, Vitals,
};
use m4_protocol::codecs::anc::{
    AncModeWriteFormat, AntiWindMode, MODE_ADAPTIVE, MODE_ANTI_WIND, MODE_COMFORT,
};
use m4_protocol::codecs::{AudioPromptMode, BtCompatibilityMode, SoundMode};
use std::sync::Arc;
use tokio::sync::Mutex;

/// One battery of reads over the live queue.
pub struct Service {
    queue: Arc<crate::queue::GaiaQueue>,
    /// Serializes every user-visible transaction.
    gate: Mutex<()>,
    /// Cached gate from the last identity read.
    features: std::sync::RwLock<FeatureGate>,
    /// Autopower-off values the app accepts (0 = never).
    pub auto_power_off_choices: Vec<u16>,
}

/// Live snapshot returned by every setter.
pub type Snapshot = HeadsetState;

impl Service {
    pub fn new(queue: Arc<crate::queue::GaiaQueue>) -> Self {
        Self {
            queue,
            gate: Mutex::new(()),
            features: std::sync::RwLock::new(FeatureGate::new(None, None)),
            auto_power_off_choices: vec![0, 900, 1800, 3600],
        }
    }

    pub fn queue(&self) -> &Arc<crate::queue::GaiaQueue> {
        &self.queue
    }

    fn client(&self) -> Client<'_> {
        Client::new(&self.queue)
    }

    pub fn features(&self) -> FeatureGate {
        self.features.read().unwrap().clone()
    }

    /// Read identity and store the capability gate.
    pub async fn refresh_identity(&self) -> Result<(), CoreError> {
        let client = self.client();
        let device = client.identity().await?;
        let gate = FeatureGate::new(Some(device.firmware), Some(device.model_id.clone()));
        *self.features.write().unwrap() = gate;
        Ok(())
    }

    /// A full read of everything the UI shows.
    pub async fn read_snapshot(&self) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.read_snapshot_locked().await
    }

    async fn read_snapshot_locked(&self) -> Result<Snapshot, CoreError> {
        let client = self.client();
        let device = client.identity().await?;
        let gate = FeatureGate::new(Some(device.firmware), Some(device.model_id.clone()));
        *self.features.write().unwrap() = gate.clone();

        let mut state = Snapshot {
            connection: ConnectionState::Connected,
            device: Some(device),
            ..Snapshot::default()
        };
        state.battery_percent = client.battery().await?.first().copied();
        state.charging = client.charging().await.ok();
        state.noise_control = client.noise_control().await.ok();
        state.behavior = client.behavior().await.ok();
        state.wear = client.wear().await.ok();
        state.device_name = client.device_name().await.ok();
        state.codec = client.codec().await.ok();
        state.prompt_language = client.prompt_language().await.ok();
        state.prompt_mode = client.prompt_mode().await.ok();
        state.auto_power_off_seconds = client.auto_power_off().await.ok();
        state.auto_pause_on_transparency = client.auto_pause().await.ok();
        state.bt_compatibility = client.bt_compatibility().await.ok();
        state.serial_number = client.serial_number().await.ok();
        state.multipoint = client.multipoint().await.ok();

        if gate.equalizer() {
            state.equalizer = client.equalizer(None, gate.bass_boost()).await.ok();
        }
        Ok(state)
    }

    /// The cheap periodic read: battery, charging and the codec in use. The
    /// codec is negotiated when audio starts, so reading it only once at
    /// connect can show the value from an earlier session (or another
    /// multipoint device) until the next full snapshot.
    pub async fn read_vitals(&self) -> Vitals {
        let _guard = self.gate.lock().await;
        let client = self.client();
        Vitals {
            battery_percent: client
                .battery()
                .await
                .ok()
                .and_then(|levels| levels.first().copied()),
            charging: client.charging().await.ok(),
            codec: client.codec().await.ok(),
        }
    }

    fn ensure_writable(&self, what: &'static str) -> Result<(), CoreError> {
        if !self.features().writable() {
            return Err(CoreError::Other(format!(
                "{what}: unverified headset model or firmware is read-only"
            )));
        }
        Ok(())
    }

    // ---- noise control -----------------------------------------------------

    /// Switch noise mode. Off before transparency before adaptive, as the
    /// reference notes: the device keeps `0x1805` set when ANC is off.
    pub async fn set_noise_mode(&self, mode: NoiseControlMode) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        let client = self.client();
        let before = self.read_snapshot_locked().await?;
        let noise = before
            .noise_control
            .clone()
            .ok_or_else(|| CoreError::Other("noise control unavailable".into()))?;

        match mode {
            NoiseControlMode::Off => {
                client.set_anc_enabled(false).await?;
            }
            NoiseControlMode::Transparency => {
                if !noise.anc_enabled {
                    client.set_anc_enabled(true).await?;
                }
                client.set_transparent_hearing(true).await?;
            }
            NoiseControlMode::Adaptive => {
                client.set_transparent_hearing(false).await?;
                if !noise.anc_enabled {
                    client.set_anc_enabled(true).await?;
                }
                // Only the mode pair changes: anti-wind is independent and must
                // survive a mode switch.
                let modes = client.anc_modes().await?;
                client
                    .set_anc_mode(&modes, MODE_ADAPTIVE, 1, AncModeWriteFormat::FullTable)
                    .await?;
                let modes = client.anc_modes().await?;
                client
                    .set_anc_mode(&modes, MODE_COMFORT, 0, AncModeWriteFormat::FullTable)
                    .await?;
            }
            NoiseControlMode::Custom => {
                client.set_transparent_hearing(false).await?;
                if !noise.anc_enabled {
                    client.set_anc_enabled(true).await?;
                }
                let modes = client.anc_modes().await?;
                client
                    .set_anc_mode(&modes, MODE_ADAPTIVE, 0, AncModeWriteFormat::FullTable)
                    .await?;
                let modes = client.anc_modes().await?;
                client
                    .set_anc_mode(&modes, MODE_COMFORT, 0, AncModeWriteFormat::FullTable)
                    .await?;
            }
        }

        let after = self.read_snapshot_locked().await?;
        // The mode must change and anti-wind must be untouched.
        if after.noise_control.as_ref().map(NoiseControlState::mode) != Some(mode) {
            return Err(CoreError::Other(format!(
                "noise mode not confirmed (device reports {:?})",
                after.noise_control.as_ref().map(NoiseControlState::mode)
            )));
        }
        if after
            .noise_control
            .as_ref()
            .and_then(NoiseControlState::anti_wind)
            != noise.anti_wind()
        {
            return Err(CoreError::Other(
                "anti-wind changed as a side effect of the mode switch".into(),
            ));
        }
        Ok(after)
    }

    pub async fn set_anc_strength(&self, strength: u8) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("anc strength")?;
        let client = self.client();
        let before = self.read_snapshot_locked().await?;
        // Adaptive owns the ANC/transparency mix; the headset overrides a manual
        // level, so accepting the write would report a success that never holds.
        if before.noise_control.as_ref().map(NoiseControlState::mode)
            == Some(NoiseControlMode::Adaptive)
        {
            return Err(CoreError::Other(
                "ANC strength is set automatically in adaptive mode".into(),
            ));
        }
        let level = 100u8.saturating_sub(strength.min(100));
        client.set_anc_level(level).await?;
        let after = self.read_snapshot_locked().await?;
        match after.noise_control.as_ref() {
            Some(noise) if noise.level == level => Ok(after),
            other => Err(CoreError::Other(format!(
                "ANC strength not confirmed (device level {:?})",
                other.map(|noise| noise.level)
            ))),
        }
    }

    pub async fn set_anti_wind(&self, mode: AntiWindMode) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("anti-wind")?;
        let client = self.client();
        let _before = self.read_snapshot_locked().await?;
        let modes = client.anc_modes().await?;
        client
            .set_anc_mode(
                &modes,
                MODE_ANTI_WIND,
                mode as u8,
                AncModeWriteFormat::FullTable,
            )
            .await?;
        let after = self.read_snapshot_locked().await?;
        match after
            .noise_control
            .as_ref()
            .and_then(NoiseControlState::anti_wind)
        {
            Some(value) if value == mode as u8 => Ok(after),
            other => Err(CoreError::Other(format!(
                "anti-wind not confirmed (device reports {other:?})"
            ))),
        }
    }

    pub async fn set_transparent_hearing(&self, on: bool) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        let client = self.client();
        client.set_transparent_hearing(on).await?;
        let after = self.read_snapshot_locked().await?;
        if after
            .noise_control
            .as_ref()
            .map(|noise| noise.transparent_hearing)
            != Some(on)
        {
            return Err(CoreError::Other("transparent hearing not confirmed".into()));
        }
        Ok(after)
    }

    // ---- equalizer ---------------------------------------------------------

    pub async fn set_eq_gains(&self, gains_db: &[f32]) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("equalizer")?;
        let client = self.client();
        let before = self.read_snapshot_locked().await?;
        let eq = before
            .equalizer
            .clone()
            .ok_or_else(|| CoreError::Other("equalizer unavailable".into()))?;
        if eq.bands.len() != gains_db.len() {
            return Err(CoreError::Other(format!(
                "expected {} gains, got {}",
                eq.bands.len(),
                gains_db.len()
            )));
        }

        let mut applied = Vec::new();
        for (band, gain_db) in eq.bands.iter().zip(gains_db) {
            let tenths = (gain_db * 10.0).round() as i8;
            if tenths == band.gain_tenths {
                continue;
            }
            client.set_eq_band(band.index, tenths).await?;
            applied.push((band.index, band.gain_tenths, tenths));
        }

        let after = self.read_snapshot_locked().await?;
        let confirmed = after
            .equalizer
            .as_ref()
            .map(|equalizer| {
                equalizer
                    .bands
                    .iter()
                    .map(|band| band.gain_tenths)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let expected: Vec<i8> = gains_db.iter().map(|g| (g * 10.0).round() as i8).collect();
        if confirmed != expected {
            return Err(CoreError::Other(
                "equalizer change was not confirmed by the headset".into(),
            ));
        }
        Ok(after)
    }

    pub async fn set_eq_band(&self, band: u8, gain_db: f32) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("equalizer")?;
        let before = self.read_snapshot_locked().await?;
        let eq = before
            .equalizer
            .clone()
            .ok_or_else(|| CoreError::Other("equalizer unavailable".into()))?;
        let tenths = (gain_db * 10.0).round() as i8;
        let mut target: Vec<i8> = eq.bands.iter().map(|b| b.gain_tenths).collect();
        let index = usize::from(band);
        if index >= target.len() {
            return Err(CoreError::Other(format!("no such EQ band: {band}")));
        }
        target[index] = tenths;
        let as_float: Vec<f32> = target.iter().map(|t| f32::from(*t) / 10.0).collect();
        // Reuse the verified multi-band path.
        drop(_guard);
        self.set_eq_gains(&as_float).await
    }

    pub async fn set_bass_boost(&self, enabled: bool) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("bass boost")?;
        let client = self.client();
        client.set_bass_boost(enabled).await?;
        let after = self.read_snapshot_locked().await?;
        if after.equalizer.as_ref().map(|eq| eq.bass_boost) != Some(enabled) {
            return Err(CoreError::Other("bass boost not confirmed".into()));
        }
        Ok(after)
    }

    pub async fn set_sound_mode(&self, mode: SoundMode) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("sound mode")?;
        let client = self.client();
        client.set_sound_mode(mode).await?;
        let after = self.read_snapshot_locked().await?;
        if after.equalizer.as_ref().map(|eq| eq.sound_mode) != Some(mode) {
            return Err(CoreError::Other("sound mode not confirmed".into()));
        }
        Ok(after)
    }

    // ---- behavior ----------------------------------------------------------

    pub async fn set_behavior(
        &self,
        setting: BehaviorSetting,
        on: bool,
    ) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("behavior")?;
        let client = self.client();
        let before = self.read_snapshot_locked().await?;
        if before
            .behavior
            .map(|behavior: BehaviorState| behavior.get(setting))
            == Some(on)
        {
            return Ok(before);
        }
        client.set_behavior(setting, on).await?;
        let after = self.read_snapshot_locked().await?;
        if after.behavior.map(|behavior| behavior.get(setting)) != Some(on) {
            return Err(CoreError::Other(format!(
                "{setting:?} not confirmed by the headset"
            )));
        }
        Ok(after)
    }

    pub async fn set_auto_power_off(&self, seconds: u16) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        if !self.auto_power_off_choices.contains(&seconds) {
            return Err(CoreError::Other(format!(
                "auto power off must be one of {:?}",
                self.auto_power_off_choices
            )));
        }
        self.ensure_writable("auto power off")?;
        let client = self.client();
        client.set_auto_power_off(seconds).await?;
        let after = self.read_snapshot_locked().await?;
        if after.auto_power_off_seconds != Some(seconds) {
            return Err(CoreError::Other("auto power off not confirmed".into()));
        }
        Ok(after)
    }

    pub async fn set_auto_pause(&self, on: bool) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("auto pause")?;
        let client = self.client();
        client.set_auto_pause(on).await?;
        let after = self.read_snapshot_locked().await?;
        if after.auto_pause_on_transparency != Some(on) {
            return Err(CoreError::Other("auto pause not confirmed".into()));
        }
        Ok(after)
    }

    pub async fn set_prompt_mode(&self, mode: AudioPromptMode) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("prompt mode")?;
        let client = self.client();
        client.set_prompt_mode(mode).await?;
        let after = self.read_snapshot_locked().await?;
        if after.prompt_mode != Some(mode) {
            return Err(CoreError::Other("prompt mode not confirmed".into()));
        }
        Ok(after)
    }

    pub async fn set_bt_compatibility(
        &self,
        mode: BtCompatibilityMode,
    ) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("bt compatibility")?;
        let client = self.client();
        client.set_bt_compatibility(mode).await?;
        let after = self.read_snapshot_locked().await?;
        if after.bt_compatibility != Some(mode) {
            return Err(CoreError::Other("bt compatibility not confirmed".into()));
        }
        Ok(after)
    }

    // ---- metadata ----------------------------------------------------------

    pub async fn rename(&self, name: &str) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("rename")?;
        let client = self.client();
        let before = self.read_snapshot_locked().await?;
        let model = before
            .device
            .as_ref()
            .map(|device| device.model_id.as_str());
        let limit = crate::gate::max_name_bytes(model);
        client.set_device_name(name, limit).await?;
        let after = self.read_snapshot_locked().await?;
        if after.device_name.as_deref() != Some(name.trim()) {
            return Err(CoreError::Other("device name not confirmed".into()));
        }
        Ok(after)
    }

    /// Connect a paired peer and wait until it reports connected.
    pub async fn connect_peer(&self, index: u8) -> Result<Snapshot, CoreError> {
        let _guard = self.gate.lock().await;
        self.ensure_writable("connect peer")?;
        let client = self.client();
        client.connect_peer(index).await?;

        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(8);
        loop {
            if client.peer_connected(index).await.ok() == Some(true) {
                break;
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(CoreError::Other("peer connection timed out".into()));
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        self.read_snapshot_locked().await
    }
}

#[cfg(test)]
mod tests;
