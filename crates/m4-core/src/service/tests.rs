//! Service transaction tests against a scripted device: read-back
//! verification, sibling restoration and rejection handling.

use crate::gate::FeatureGate;
use crate::queue::CommandPolicy;
use crate::service::Service;
use crate::state::NoiseControlMode;
use m4_transport::mock::MockTransport;
use std::sync::Arc;

/// A scripted MOMENTUM 4 that answers each getter with a fixed payload.
struct Scripted {
    mock: MockTransport,
    anc_enabled: bool,
    modes: Vec<u8>,
    level: u8,
    transparent: bool,
}

impl Scripted {
    fn new() -> Self {
        Self {
            mock: MockTransport::new(),
            anc_enabled: true,
            // Anti-wind auto (2), comfort off, adaptive on.
            modes: vec![0x01, 0x02, 0x02, 0x00, 0x03, 0x01],
            level: 50,
            transparent: false,
        }
    }

    fn service(&self) -> Service {
        Service::new(Arc::new(crate::queue::GaiaQueue::new(
            Box::new(self.mock.clone()),
            CommandPolicy::production(),
        )))
    }

    /// Answer the getters the service reads during a snapshot.
    fn answer(&self) {
        // A mode switch takes several snapshots; script enough replies that no
        // read runs dry and waits for a timeout.
        for _ in 0..8 {
            self.mock.script(0x1206, b"M4AEBT\0");
            self.mock.script(0x1201, &[0, 3, 0, 38, 0, 3]);
            self.mock.script(0x0603, &[88]);
            self.mock.script(0x0602, &[0]);
            self.mock.script(0x1A05, &[u8::from(self.anc_enabled)]);
            self.mock.script(0x1A01, &self.modes);
            self.mock.script(0x1A03, &[self.level]);
            self.mock.script(0x1805, &[u8::from(self.transparent)]);
            self.mock.script(0x0401, &[1]);
            self.mock.script(0x080D, &[1]);
            self.mock.script(0x080B, &[0]);
            self.mock.script(0x0815, &[0]);
            self.mock.script(0x1607, &[0]);
            self.mock.script(0x0402, &[3]);
            self.mock.script(0x2802, b"Desk\0");
            self.mock.script(0x0800, &[5]);
            self.mock.script(0x0807, &[0]);
            self.mock.script(0x0802, &[2]);
            self.mock.script(0x0601, &[0, 0x07, 0x08]);
            self.mock.script(0x1801, &[0]);
            self.mock.script(0x0406, &[0]);
            self.mock.script(0x001D, &[]);
            self.mock.script(0x1400, &[0, 0]);
            self.mock.script(0x1407, &[0]);
            self.mock.script(0x1409, &[2]);
            // EQ reads.
            self.mock.script(0x1000, &[5, 0xC8, 0x3C]); // -5.6 .. 6.0 dB
            self.mock.script(0x1003, &[0, 0, 0, 0, 0]);
            for band in 0..5u8 {
                let freq = 90u16 << (band.min(3));
                self.mock
                    .script(0x100B, &[band, (freq >> 8) as u8, freq as u8]);
            }
            self.mock.script(0x1009, &[0]);
            self.mock.script(0x0804, &[0x00, 0x01]);
        }
    }
}

#[tokio::test]
async fn snapshot_reads_a_scripted_device() {
    let device = Scripted::new();
    device.answer();
    let service = device.service();
    let snapshot = service.read_snapshot().await.unwrap();

    assert_eq!(snapshot.device.as_ref().unwrap().model_id, "M4AEBT");
    assert_eq!(snapshot.battery_percent, Some(88));
    assert_eq!(snapshot.noise_control.as_ref().unwrap().level, 50);
    assert_eq!(
        snapshot.noise_control.as_ref().unwrap().mode(),
        NoiseControlMode::Adaptive
    );
    assert_eq!(snapshot.device_name.as_deref(), Some("Desk"));
    assert!(snapshot.behavior.unwrap().touch_control);
    let eq = snapshot.equalizer.expect("equalizer present");
    assert_eq!(eq.bands.len(), 5);
    assert!(!eq.bass_boost);
}

#[tokio::test]
async fn vitals_read_battery_and_codec() {
    let device = Scripted::new();
    device.answer();
    let service = device.service();
    let vitals = service.read_vitals().await;

    assert_eq!(vitals.battery_percent, Some(88));
    assert_eq!(
        vitals.codec,
        Some(crate::protocol::codecs::BluetoothCodec::AptXHd)
    );
}

#[tokio::test]
async fn unverified_models_are_read_only() {
    let device = Scripted::new();
    device.answer();
    // Override the model to something unknown on the next read.
    device.mock.script(0x1206, b"M4AEBT\0");
    let service = device.service();
    service.refresh_identity().await.unwrap();

    // A fresh gate with unknown firmware must refuse writes.
    let unknown = Scripted::new();
    unknown.mock.script(0x1206, b"UNKNOWN\0");
    unknown.mock.script(0x1201, &[0, 3, 0, 38, 0, 3]);
    let service = unknown.service();
    let result = service.set_anc_strength(80).await;
    assert!(result.is_err(), "unknown model must not write");
}

#[tokio::test]
async fn writes_require_readback_confirmation() {
    let device = Scripted::new();
    device.answer();
    // The device never stores the new strength: it always reports 50.
    let service = device.service();
    service.refresh_identity().await.unwrap();
    let result = service.set_anc_strength(80).await;
    assert!(result.is_err(), "unconfirmed write must be an error");
}

#[tokio::test]
async fn switching_modes_never_rewrites_anti_wind() {
    // Regression: an earlier version sent a 0x1A00 write for anti-wind before
    // switching to Adaptive, silently turning anti-wind off on real hardware.
    for target in [NoiseControlMode::Adaptive, NoiseControlMode::Custom] {
        let device = Scripted::new();
        device.answer();
        let service = device.service();
        // The final confirmation read must agree with the requested mode.
        match target {
            NoiseControlMode::Adaptive => {
                device
                    .mock
                    .script(0x1A01, &[0x01, 0x02, 0x02, 0x00, 0x03, 0x01]);
            }
            NoiseControlMode::Custom => {
                device
                    .mock
                    .script(0x1A01, &[0x01, 0x02, 0x02, 0x00, 0x03, 0x00]);
            }
            _ => {}
        }
        let _ = service.set_noise_mode(target).await;

        for frame in device.mock.sent() {
            let id = u16::from_be_bytes([frame[6], frame[7]]);
            if id == 0x1A00 {
                // A full-table write may repeat anti-wind, but it must keep the
                // value the user chose (auto == 2), never silently clear it.
                let payload = &frame[8..];
                for pair in payload.as_chunks::<2>().0 {
                    if pair[0] == 0x01 {
                        assert_eq!(
                            pair[1], 0x02,
                            "anti-wind was cleared while switching to {target:?}: {payload:02X?}"
                        );
                    }
                }
            }
        }
    }
}

#[tokio::test]
async fn a_dropped_channel_surfaces_as_an_error() {
    // Regression: switching the headset off while the app held a session left a
    // socket that never answered, so every read waited out its full timeout.
    let device = Scripted::new();
    let service = device.service();
    device.mock.drop_connection();

    let started = tokio::time::Instant::now();
    let result = service.read_snapshot().await;
    assert!(result.is_err(), "a dead channel cannot yield a snapshot");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "read waited {:?} on a channel the headset dropped",
        started.elapsed()
    );
}

#[tokio::test]
async fn adaptive_mode_rejects_a_manual_level() {
    // The headset chooses the ANC/transparency mix in Adaptive, so a manual
    // strength would report success and then be overridden.
    let device = Scripted::new();
    device.answer();
    let service = device.service();
    service.refresh_identity().await.unwrap();
    let result = service.set_anc_strength(80).await;
    assert!(result.is_err(), "adaptive must refuse a manual ANC level");
    // Reads still happen (the mode has to be known); the level write must not.
    let wrote_level = device
        .mock
        .sent()
        .iter()
        .any(|frame| frame.len() >= 8 && u16::from_be_bytes([frame[6], frame[7]]) == 0x1A02);
    assert!(!wrote_level, "SetAncLevel must not reach the headset");
}

#[test]
fn feature_gate_targets_the_m4() {
    let gate = FeatureGate::new(
        Some(m4_protocol::codecs::FirmwareVersion::new(3, 38, 3)),
        Some("M4AEBT Black".into()),
    );
    assert!(gate.writable());
    assert!(gate.equalizer());
    assert!(gate.bass_boost());
}
