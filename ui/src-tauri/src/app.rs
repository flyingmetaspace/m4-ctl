//! Shared app state: the live connection, presets, zones and settings.

use crate::model::AppSettings;
use m4_core::presets::PresetStore;
use m4_core::queue::{CommandPolicy, GaiaQueue};
use m4_core::service::Service;
use m4_core::state::HeadsetState;
use m4_core::zones::ZoneStore;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Connection status surfaced to the UI independent of a device read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Idle,
    Connecting,
    Connected,
    Error,
}

pub struct App {
    pub service: Mutex<Option<Arc<Service>>>,
    pub status: Mutex<Status>,
    pub last_error: Mutex<Option<String>>,
    pub last_state: Mutex<Option<HeadsetState>>,
    pub settings: Mutex<AppSettings>,
    pub presets: Mutex<PresetStore>,
    pub zones: ZoneStore,
    pub settings_path: std::path::PathBuf,
    pub log: Mutex<Vec<String>>,
}

impl App {
    pub fn new(data_dir: std::path::PathBuf) -> Self {
        let settings_path = data_dir.join("settings.json");
        let settings = AppSettings::load(&settings_path);
        let presets = PresetStore::load(data_dir.join("presets.json"));
        Self {
            service: Mutex::new(None),
            status: Mutex::new(Status::Idle),
            last_error: Mutex::new(None),
            last_state: Mutex::new(None),
            settings: Mutex::new(settings),
            presets: Mutex::new(presets),
            zones: ZoneStore::new(data_dir.join("zones.json")),
            settings_path,
            log: Mutex::new(Vec::new()),
        }
    }

    pub async fn push_log(&self, line: impl Into<String>) {
        let mut log = self.log.lock().await;
        log.push(line.into());
        if log.len() > 200 {
            let excess = log.len() - 200;
            log.drain(..excess);
        }
    }

    /// Ensure a connected service, reusing the open session when possible.
    pub async fn ensure_service(self: &Arc<Self>) -> Result<Arc<Service>, String> {
        {
            let mut status = self.status.lock().await;
            if *status != Status::Connected {
                *status = Status::Connecting;
            }
        }
        let mut slot = self.service.lock().await;
        if let Some(service) = slot.as_ref() {
            return Ok(service.clone());
        }
        let result = connect().await;
        match result {
            Ok(service) => {
                *slot = Some(service.clone());
                *self.status.lock().await = Status::Connected;
                *self.last_error.lock().await = None;
                self.push_log("connected").await;
                Ok(service)
            }
            Err(message) => {
                *self.status.lock().await = Status::Error;
                // The silent retry repeats the same failure every few seconds;
                // log it once so the diagnostics history stays readable.
                let repeated = {
                    let mut last = self.last_error.lock().await;
                    let repeated = last.as_deref() == Some(message.as_str());
                    *last = Some(message.clone());
                    repeated
                };
                if !repeated {
                    self.push_log(format!("connect error: {message}")).await;
                }
                Err(message)
            }
        }
    }

    pub async fn drop_service(&self) {
        if let Some(service) = self.service.lock().await.take() {
            service.queue().close().await;
        }
        *self.status.lock().await = Status::Idle;
    }

    pub async fn remember(&self, state: &HeadsetState) {
        *self.last_state.lock().await = Some(state.clone());
    }
}

async fn connect() -> Result<Arc<Service>, String> {
    let device = m4_transport::discovery::pick_headphones(None)
        .await
        .map_err(|error| error.to_string())?
        .ok_or("no paired Sennheiser/MOMENTUM headset found")?;
    let mut transport = m4_transport::create_transport(&device.address);
    transport
        .connect()
        .await
        .map_err(|error| format!("connect {}: {error}", device.address))?;
    Ok(Arc::new(Service::new(Arc::new(GaiaQueue::new(
        transport,
        CommandPolicy::production(),
    )))))
}
