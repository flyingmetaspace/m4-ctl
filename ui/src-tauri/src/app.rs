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
    /// Serializes connection attempts so two callers cannot open two RFCOMM
    /// channels to the same headset. Unlike the `service` lock it is not held by
    /// ordinary reads or writes.
    connect_gate: Mutex<()>,
    pub status: Mutex<Status>,
    pub last_error: Mutex<Option<String>>,
    /// Address of the session in `service`, so the OS can be asked whether the
    /// headset is still connected without touching the RFCOMM channel.
    pub address: Mutex<Option<String>>,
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
            connect_gate: Mutex::new(()),
            status: Mutex::new(Status::Idle),
            last_error: Mutex::new(None),
            address: Mutex::new(None),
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
        // Reuse the session only while its transport is still alive. A headset
        // that was switched off leaves a socket that accepts no data, and
        // caching it would make every later read wait out the full timeout.
        if let Some(service) = self.live_service().await {
            return Ok(service);
        }

        let _connecting = self.connect_gate.lock().await;
        // Another caller may have connected while this one waited on the gate.
        if let Some(service) = self.live_service().await {
            return Ok(service);
        }
        self.drop_service_locked().await;

        *self.status.lock().await = Status::Connecting;
        // The `service` lock must not be held across `connect()`: it can take
        // several seconds, and every other caller would queue behind it and
        // look frozen.
        let result = connect().await;
        let mut slot = self.service.lock().await;
        match result {
            Ok((service, address)) => {
                *slot = Some(service.clone());
                *self.address.lock().await = Some(address);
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

    /// The cached service, if its transport is still usable.
    async fn live_service(&self) -> Option<Arc<Service>> {
        let service = self.service.lock().await.clone()?;
        if service.queue().is_alive().await {
            Some(service)
        } else {
            None
        }
    }

    pub async fn drop_service(&self) {
        let _connecting = self.connect_gate.lock().await;
        self.drop_service_locked().await;
    }

    /// Discard the session after a failed command. Unlike [`drop_service`] this
    /// never waits for an in-flight connect: while the slot is empty there is
    /// nothing to drop, and the caller is already on an error path.
    pub async fn invalidate_service(&self) {
        if self.connect_gate.try_lock().is_ok() {
            self.drop_service_locked().await;
        }
    }

    /// Drop the session without taking the connect gate. Callers that already
    /// hold it use this to avoid deadlocking against themselves.
    async fn drop_service_locked(&self) {
        if let Some(service) = self.service.lock().await.take() {
            service.queue().close().await;
        }
        *self.address.lock().await = None;
        *self.status.lock().await = Status::Idle;
    }

    pub async fn remember(&self, state: &HeadsetState) {
        *self.last_state.lock().await = Some(state.clone());
    }

    /// Drop the cached session once the headset is gone, and report the loss
    /// straight away. Without this the UI keeps saying "connected" until the
    /// next full read times out (which can take tens of seconds while the host
    /// tries to reconnect).
    ///
    /// The OS is asked first: Windows reports the Bluetooth link as down the
    /// moment the headset is switched off, while the RFCOMM channel can stay
    /// silent until its read watchdog fires.
    pub async fn mark_lost(&self) {
        let Some(service) = self.service.lock().await.clone() else {
            return;
        };
        let address = self.address.lock().await.clone();
        let os_alive = match address {
            Some(address) => m4_transport::discovery::is_connected(&address).await,
            None => None,
        };
        // The OS answers "disconnected" the moment the headset is switched off.
        // When it still reports a link, the channel itself decides (and a busy
        // transport is given the benefit of the doubt: a read is in flight).
        let alive = match os_alive {
            Some(false) => false,
            _ => service.queue().is_alive_now().unwrap_or(true),
        };
        if alive {
            return;
        }

        // A connect may have installed a new session while the check ran; only
        // take the slot if it still holds this dead one, and set the status
        // while holding it so a concurrent connect cannot be overwritten.
        {
            let mut slot = self.service.lock().await;
            if !slot
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &service))
            {
                return;
            }
            slot.take();
            *self.status.lock().await = Status::Error;
        }

        // `close` waits for the transport lock, which a timed-out read may hold
        // for a while. The session is already out of the slot, so closing it in
        // the background keeps the status poll responsive.
        tauri::async_runtime::spawn(async move { service.queue().close().await });

        let message = "transport I/O failed: headset disconnected";
        let repeated = {
            let mut last = self.last_error.lock().await;
            let repeated = last.as_deref() == Some(message);
            *last = Some(message.to_string());
            repeated
        };
        if !repeated {
            self.push_log(message).await;
        }
    }
}

async fn connect() -> Result<(Arc<Service>, String), String> {
    let device = m4_transport::discovery::pick_headphones(None)
        .await
        .map_err(|error| error.to_string())?
        .ok_or("no paired Sennheiser/MOMENTUM headset found")?;
    let mut transport = m4_transport::create_transport(&device.address);
    transport
        .connect()
        .await
        .map_err(|error| format!("connect {}: {error}", device.address))?;
    let service = Arc::new(Service::new(Arc::new(GaiaQueue::new(
        transport,
        CommandPolicy::production(),
    ))));
    Ok((service, device.address))
}
