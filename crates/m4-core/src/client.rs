//! Typed device client: every read and raw write, no verification.
//!
//! All the ANC setter side effects and the read-modify-write rules live one
//! level up in [`crate::service`]; this layer only talks protocol.

use crate::error::CoreError;
use crate::queue::GaiaQueue;
use crate::state::{
    BehaviorSetting, BehaviorState, DeviceInfo, EqBand, EqualizerState, NoiseControlState,
};
use m4_protocol::catalog::*;
use m4_protocol::codecs::anc::AncModeWriteFormat;
use m4_protocol::codecs::generic_audio::AudioPromptMode;
use m4_protocol::codecs::user_eq;
use m4_protocol::codecs::*;
use m4_protocol::Frame;

pub struct Client<'a> {
    queue: &'a GaiaQueue,
}

impl<'a> Client<'a> {
    pub fn new(queue: &'a GaiaQueue) -> Self {
        Self { queue }
    }

    async fn read(
        &self,
        command: &'static m4_protocol::catalog::CommandDescriptor,
    ) -> Result<Frame, CoreError> {
        self.queue.send(command, &[]).await
    }

    pub async fn model_id(&self) -> Result<String, CoreError> {
        let frame = self.read(&GET_MODEL_ID).await?;
        versions::decode_model_id(&frame.payload).map_err(CoreError::from)
    }

    pub async fn firmware(&self) -> Result<FirmwareVersion, CoreError> {
        let frame = self.read(&GET_FIRMWARE_VERSION).await?;
        versions::decode_firmware_version(&frame.payload).map_err(CoreError::from)
    }

    pub async fn identity(&self) -> Result<DeviceInfo, CoreError> {
        Ok(DeviceInfo {
            model_id: self.model_id().await?,
            firmware: self.firmware().await?,
        })
    }

    pub async fn battery(&self) -> Result<Vec<u8>, CoreError> {
        let frame = self.read(&GET_BATTERY_LEVEL).await?;
        battery::decode_battery(&frame.payload).map_err(CoreError::from)
    }

    pub async fn charging(&self) -> Result<bool, CoreError> {
        let frame = self.read(&GET_CHARGING_STATE).await?;
        Ok(ChargingState::decode(&frame.payload)
            .map_err(CoreError::from)?
            .charging)
    }

    pub async fn wear(&self) -> Result<WearState, CoreError> {
        let frame = self.read(&GET_PHYSICAL_STATE).await?;
        device::decode_wear_state(&frame.payload).map_err(CoreError::from)
    }

    pub async fn serial_number(&self) -> Result<String, CoreError> {
        let frame = self.read(&QC_GET_SERIAL_NUMBER).await?;
        versions::decode_c_string(&frame.payload).map_err(CoreError::from)
    }

    pub async fn codec(&self) -> Result<BluetoothCodec, CoreError> {
        let frame = self.read(&GET_CODEC).await?;
        generic_audio::decode_codec(&frame.payload).map_err(CoreError::from)
    }

    pub async fn prompt_language(&self) -> Result<PromptLanguage, CoreError> {
        let frame = self.read(&GET_PROMPT_LANGUAGE).await?;
        generic_audio::decode_prompt_language(&frame.payload).map_err(CoreError::from)
    }

    pub async fn prompt_mode(&self) -> Result<AudioPromptMode, CoreError> {
        let frame = self.read(&GET_AUDIO_PROMPT_MODE).await?;
        generic_audio::decode_audio_prompt(&frame.payload).map_err(CoreError::from)
    }

    pub async fn auto_power_off(&self) -> Result<u16, CoreError> {
        let frame = self
            .queue
            .send(&GET_TIMER, &[TimerId::AutoPowerOff.byte()])
            .await?;
        battery::decode_timer(&frame.payload, TimerId::AutoPowerOff).map_err(CoreError::from)
    }

    pub async fn auto_pause(&self) -> Result<bool, CoreError> {
        let frame = self.read(&GET_TRANSPARENT_HEARING_MODE).await?;
        switch::decode(&frame.payload, "auto pause").map_err(CoreError::from)
    }

    pub async fn bt_compatibility(&self) -> Result<BtCompatibilityMode, CoreError> {
        let frame = self.read(&GET_BT_COMPATIBILITY_MODE).await?;
        device::decode_bt_compatibility(&frame.payload).map_err(CoreError::from)
    }

    pub async fn device_name(&self) -> Result<String, CoreError> {
        let frame = self.read(&GET_LOCAL_NAME).await?;
        shared::decode_name(&frame.payload, 128).map_err(CoreError::from)
    }

    /// Read `0x1A05`, `0x1A01`, `0x1A03`, `0x1805` into one typed state.
    pub async fn noise_control(&self) -> Result<NoiseControlState, CoreError> {
        let enabled = self.read(&GET_ANC_ENABLED).await?;
        let modes = self.read(&GET_ANC_MODES).await?;
        let level = self.read(&GET_ANC_LEVEL).await?;
        let hearing = self.read(&GET_TRANSPARENT_HEARING_STATUS).await?;
        Ok(NoiseControlState {
            anc_enabled: anc::decode_enabled(&enabled.payload).map_err(CoreError::from)?,
            modes: anc::decode_modes(&modes.payload).map_err(CoreError::from)?,
            level: anc::decode_level(&level.payload).map_err(CoreError::from)?,
            transparent_hearing: switch::decode(&hearing.payload, "transparent hearing")
                .map_err(CoreError::from)?,
        })
    }

    pub async fn anc_modes(&self) -> Result<AncModeTable, CoreError> {
        let frame = self.read(&GET_ANC_MODES).await?;
        anc::decode_modes(&frame.payload).map_err(CoreError::from)
    }

    pub async fn eq_config(&self) -> Result<EqConfig, CoreError> {
        let frame = self.read(&GET_EQ_CONFIG).await?;
        user_eq::decode_config(&frame.payload).map_err(CoreError::from)
    }

    pub async fn eq_all_gains(&self, band_count: usize) -> Result<Vec<i8>, CoreError> {
        let frame = self.queue.send(&GET_EQ_ALL_GAINS, &[0]).await?;
        if frame.payload.len() != band_count {
            return Err(CoreError::Protocol(m4_protocol::ProtocolError::Length {
                what: "all EQ gains",
                expected: band_count,
                actual: frame.payload.len(),
            }));
        }
        Ok(frame.payload.iter().map(|raw| *raw as i8).collect())
    }

    pub async fn eq_band_frequency(&self, band: u8) -> Result<u16, CoreError> {
        let frame = self.queue.send(&GET_EQ_BAND_FREQUENCY, &[band]).await?;
        user_eq::decode_band_frequency(&frame.payload, band).map_err(CoreError::from)
    }

    /// Read the full equalizer: config, gains and (only when `frequencies`
    /// is `None`) the per-band frequencies.
    pub async fn equalizer(
        &self,
        frequencies: Option<&[u16]>,
        read_bass_boost: bool,
    ) -> Result<EqualizerState, CoreError> {
        let config = self.eq_config().await?;
        let band_count = usize::from(config.band_count);
        let gains = self.eq_all_gains(band_count).await?;

        let frequencies: Vec<u16> = match frequencies {
            Some(known) if known.len() == band_count => known.to_vec(),
            _ => {
                let mut found = Vec::with_capacity(band_count);
                for band in 0..config.band_count {
                    found.push(self.eq_band_frequency(band).await?);
                }
                found
            }
        };

        let bass_boost = if read_bass_boost {
            let frame = self.read(&GET_BASS_BOOST).await?;
            user_eq::decode_bass_boost(&frame.payload).map_err(CoreError::from)?
        } else {
            false
        };
        let sound_mode = self.sound_mode().await?;

        Ok(EqualizerState {
            config,
            bands: gains
                .into_iter()
                .enumerate()
                .map(|(index, gain_tenths)| EqBand {
                    index: index as u8,
                    frequency_hz: frequencies[index],
                    gain_tenths,
                })
                .collect(),
            bass_boost,
            sound_mode,
        })
    }

    pub async fn sound_mode(&self) -> Result<SoundMode, CoreError> {
        let frame = self.read(&GET_SOUND_MODE).await?;
        generic_audio::decode_sound_mode(&frame.payload).map_err(CoreError::from)
    }

    pub async fn behavior(&self) -> Result<BehaviorState, CoreError> {
        let on_head = self.read(&GET_ON_HEAD_DETECTION).await?;
        let smart_pause = self.read(&GET_SMART_PAUSE).await?;
        let auto_answer = self.read(&GET_AUTO_ANSWER).await?;
        let comfort = self.read(&GET_COMFORT_CALL).await?;
        let touch_lock = self.read(&GET_TOUCH_LOCK).await?;
        Ok(BehaviorState {
            on_head_detection: switch::decode(&on_head.payload, "on-head")
                .map_err(CoreError::from)?,
            smart_pause: switch::decode(&smart_pause.payload, "smart pause")
                .map_err(CoreError::from)?,
            auto_answer: switch::decode(&auto_answer.payload, "auto-answer")
                .map_err(CoreError::from)?,
            comfort_call: switch::decode(&comfort.payload, "comfort call")
                .map_err(CoreError::from)?,
            // The device reports the touch *lock*; gestures work when it is off.
            touch_control: !switch::decode(&touch_lock.payload, "touch lock")
                .map_err(CoreError::from)?,
        })
    }

    pub async fn multipoint(&self) -> Result<MultipointState, CoreError> {
        let count = self.read(&GET_PAIRED_DEVICE_COUNT).await?;
        let own = self.read(&GET_OWN_DEVICE_INDEX).await?;
        let max = self.read(&GET_MAX_CONNECTIONS).await?;
        let count = device_management::decode_count(&count.payload).map_err(CoreError::from)?;
        let own_index = device_management::decode_single_byte(&own.payload, "own index")
            .map_err(CoreError::from)?;
        let max_connections =
            device_management::decode_single_byte(&max.payload, "max connections")
                .map_err(CoreError::from)?;

        let mut devices = Vec::with_capacity(count);
        for index in 0..count {
            let payload =
                [device_management::encode_index(index as u8).map_err(CoreError::from)?[0]];
            let frame = self.queue.send(&GET_PAIRED_DEVICE_INFO, &payload).await?;
            devices.push(
                device_management::decode_entry(&frame.payload, index as u8)
                    .map_err(CoreError::from)?,
            );
        }
        let _ = own_index;
        Ok(MultipointState {
            devices,
            max_connections: Some(max_connections),
            own_index: Some(own_index),
        })
    }

    // ---- writes (no verification; the service does that) -------------------

    pub async fn set_anc_enabled(&self, enabled: bool) -> Result<(), CoreError> {
        self.queue
            .send(&SET_ANC_ENABLED, &anc::encode_enabled(enabled))
            .await?;
        Ok(())
    }

    pub async fn set_anc_level(&self, level: u8) -> Result<(), CoreError> {
        let payload = anc::encode_level(level).map_err(CoreError::from)?;
        self.queue.send(&SET_ANC_LEVEL, &payload).await?;
        Ok(())
    }

    /// `0x1A00` with an explicit write format.
    pub async fn set_anc_mode(
        &self,
        current: &AncModeTable,
        mode_id: u8,
        value: u8,
        format: AncModeWriteFormat,
    ) -> Result<(), CoreError> {
        let payload = anc::encode_mode(current, mode_id, value, format).map_err(CoreError::from)?;
        self.queue.send(&SET_ANC_MODE, &payload).await?;
        Ok(())
    }

    pub async fn set_transparent_hearing(&self, on: bool) -> Result<(), CoreError> {
        self.queue
            .send(&SET_TRANSPARENT_HEARING_STATUS, &switch::encode(on))
            .await?;
        Ok(())
    }

    pub async fn set_eq_band(&self, band: u8, gain_tenths: i8) -> Result<(), CoreError> {
        let payload = [band, gain_tenths as u8];
        self.queue.send(&SET_EQ_BAND, &payload).await?;
        Ok(())
    }

    pub async fn set_bass_boost(&self, enabled: bool) -> Result<(), CoreError> {
        self.queue
            .send(&SET_BASS_BOOST, &user_eq::encode_bass_boost(enabled))
            .await?;
        Ok(())
    }

    pub async fn set_sound_mode(&self, mode: SoundMode) -> Result<(), CoreError> {
        self.queue
            .send(&SET_SOUND_MODE, &generic_audio::encode_sound_mode(mode))
            .await?;
        Ok(())
    }

    pub async fn set_behavior(&self, setting: BehaviorSetting, on: bool) -> Result<(), CoreError> {
        let (command, value) = match setting {
            BehaviorSetting::OnHeadDetection => (&SET_ON_HEAD_DETECTION, on),
            BehaviorSetting::SmartPause => (&SET_SMART_PAUSE, on),
            BehaviorSetting::AutoAnswer => (&SET_AUTO_ANSWER, on),
            BehaviorSetting::ComfortCall => (&SET_COMFORT_CALL, on),
            // Touch lock is inverted: turning gestures on means lock = 0.
            BehaviorSetting::TouchControl => (&SET_TOUCH_LOCK, !on),
        };
        self.queue.send(command, &switch::encode(value)).await?;
        Ok(())
    }

    pub async fn set_auto_power_off(&self, seconds: u16) -> Result<(), CoreError> {
        self.queue
            .send(
                &SET_TIMER,
                &battery::encode_timer(TimerId::AutoPowerOff, seconds),
            )
            .await?;
        Ok(())
    }

    pub async fn set_auto_pause(&self, on: bool) -> Result<(), CoreError> {
        self.queue
            .send(&SET_TRANSPARENT_HEARING_MODE, &switch::encode(on))
            .await?;
        Ok(())
    }

    pub async fn set_prompt_mode(&self, mode: AudioPromptMode) -> Result<(), CoreError> {
        self.queue
            .send(
                &SET_AUDIO_PROMPT_MODE,
                &generic_audio::encode_audio_prompt(mode),
            )
            .await?;
        Ok(())
    }

    pub async fn set_bt_compatibility(&self, mode: BtCompatibilityMode) -> Result<(), CoreError> {
        self.queue
            .send(
                &SET_BT_COMPATIBILITY_MODE,
                &device::encode_bt_compatibility(mode),
            )
            .await?;
        Ok(())
    }

    pub async fn set_device_name(&self, name: &str, limit: usize) -> Result<(), CoreError> {
        let payload = shared::encode_name(name, limit).map_err(CoreError::from)?;
        self.queue.send(&SET_LOCAL_NAME, &payload).await?;
        Ok(())
    }

    pub async fn connect_peer(&self, index: u8) -> Result<(), CoreError> {
        let payload = device_management::encode_index(index).map_err(CoreError::from)?;
        self.queue.send(&CONNECT_PAIRED_DEVICE, &payload).await?;
        Ok(())
    }

    pub async fn peer_connected(&self, index: u8) -> Result<bool, CoreError> {
        let payload = device_management::encode_index(index).map_err(CoreError::from)?;
        let frame = self.queue.send(&GET_PAIRED_DEVICE_STATUS, &payload).await?;
        device_management::decode_connection_status(&frame.payload, index).map_err(CoreError::from)
    }

    pub async fn register_notifications(&self, feature: u8) -> Result<(), CoreError> {
        self.queue.send(&REGISTER_NOTIFICATION, &[feature]).await?;
        Ok(())
    }
}
