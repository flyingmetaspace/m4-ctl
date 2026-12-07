//! macOS RFCOMM transport over the `IOBluetooth` framework.
//!
//! IOBluetooth objects are not thread-safe and deliver delegate callbacks on the
//! run loop of the thread that opened the channel. Everything Bluetooth-related
//! therefore lives on one dedicated thread: it owns the channel, runs a
//! `CFRunLoop` to receive data, and exchanges commands with the async side.

use crate::{Transport, TransportError};
use async_trait::async_trait;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, AnyThread, DefinedClass, Message};
use objc2_foundation::{NSArray, NSObject, NSString};
use objc2_io_bluetooth::{
    IOBluetoothDevice, IOBluetoothRFCOMMChannel, IOBluetoothRFCOMMChannelDelegate,
    IOBluetoothSDPServiceRecord, IOBluetoothSDPUUID,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// GAIA3 SPP service UUID from `m4.json` (128-bit, big-endian).
const GAIA_SERVICE: [u8; 16] = [
    0xa2, 0x12, 0x9f, 0xf3, 0x08, 0x1b, 0x4c, 0x45, 0x8a, 0xfe, 0x46, 0x9d, 0x9c, 0x48, 0x42, 0xec,
];
/// Standard Serial Port Profile UUID, used as a fallback.
const SPP_UUID16: u16 = 0x1101;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const SDP_TIMEOUT: Duration = Duration::from_secs(10);

enum Command {
    Connect {
        address: String,
        reply: std_mpsc::Sender<Result<(), TransportError>>,
    },
    Send {
        bytes: Vec<u8>,
        reply: std_mpsc::Sender<Result<(), TransportError>>,
    },
    Close {
        reply: std_mpsc::Sender<()>,
    },
}

struct DelegateIvars {
    frames: mpsc::UnboundedSender<Vec<u8>>,
    alive: Arc<AtomicBool>,
    open_status: std::sync::Mutex<Option<std_mpsc::Sender<i32>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "M4RfcommDelegate"]
    #[ivars = DelegateIvars]
    struct RfcommDelegate;

    #[allow(non_snake_case)]
    unsafe impl IOBluetoothRFCOMMChannelDelegate for RfcommDelegate {
        #[unsafe(method(rfcommChannelData:data:length:))]
        unsafe fn rfcommChannelData_data_length(
            &self,
            _channel: Option<&IOBluetoothRFCOMMChannel>,
            data: *mut std::ffi::c_void,
            length: usize,
        ) {
            if data.is_null() || length == 0 {
                return;
            }
            let bytes = std::slice::from_raw_parts(data.cast::<u8>(), length).to_vec();
            tracing::debug!(length, "macOS: RFCOMM data received");
            let _ = self.ivars().frames.send(bytes);
        }

        #[unsafe(method(rfcommChannelOpenComplete:status:))]
        unsafe fn rfcommChannelOpenComplete_status(
            &self,
            _channel: Option<&IOBluetoothRFCOMMChannel>,
            status: std::ffi::c_int,
        ) {
            if let Some(sender) = self.ivars().open_status.lock().unwrap().take() {
                let _ = sender.send(status);
            }
        }

        #[unsafe(method(rfcommChannelClosed:))]
        unsafe fn rfcommChannelClosed(&self, _channel: Option<&IOBluetoothRFCOMMChannel>) {
            self.ivars().alive.store(false, Ordering::SeqCst);
        }
    }
);

impl RfcommDelegate {
    fn new(frames: mpsc::UnboundedSender<Vec<u8>>, alive: Arc<AtomicBool>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(DelegateIvars {
            frames,
            alive,
            open_status: std::sync::Mutex::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn begin_open(&self) -> std_mpsc::Receiver<i32> {
        let (sender, receiver) = std_mpsc::channel();
        *self.ivars().open_status.lock().unwrap() = Some(sender);
        receiver
    }

    fn cancel_open(&self) {
        *self.ivars().open_status.lock().unwrap() = None;
    }
}

pub struct MacTransport {
    address: String,
    commands: std_mpsc::Sender<Command>,
    frames: mpsc::UnboundedReceiver<Vec<u8>>,
    alive: Arc<AtomicBool>,
    closed: bool,
}

impl MacTransport {
    pub fn new(address: String) -> Self {
        let (frame_tx, frames) = mpsc::unbounded_channel::<Vec<u8>>();
        let (command_tx, command_rx) = std_mpsc::channel::<Command>();
        let alive = Arc::new(AtomicBool::new(false));
        let thread_alive = alive.clone();
        std::thread::Builder::new()
            .name("m4-bluetooth".into())
            .spawn(move || bluetooth_thread(command_rx, frame_tx, thread_alive))
            .expect("failed to spawn Bluetooth thread");
        Self {
            address,
            commands: command_tx,
            frames,
            alive,
            closed: true,
        }
    }

    async fn request(
        &self,
        timeout: Duration,
        command: impl FnOnce(std_mpsc::Sender<Result<(), TransportError>>) -> Command,
    ) -> Result<(), TransportError> {
        let (reply_tx, reply_rx) = std_mpsc::channel();
        self.commands
            .send(command(reply_tx))
            .map_err(|_| TransportError::Io("Bluetooth thread stopped".into()))?;
        match tokio::task::spawn_blocking(move || reply_rx.recv_timeout(timeout)).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(TransportError::Io("Bluetooth thread did not answer".into())),
            Err(error) => Err(TransportError::Io(error.to_string())),
        }
    }
}

#[async_trait]
impl Transport for MacTransport {
    async fn connect(&mut self) -> Result<(), TransportError> {
        let address =
            crate::discovery::normalize_address(&self.address).map_err(TransportError::Io)?;
        let command_address = address.clone();
        self.request(CONNECT_TIMEOUT, move |reply| Command::Connect {
            address: command_address,
            reply,
        })
        .await?;
        self.closed = false;
        Ok(())
    }

    async fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        let bytes = frame.to_vec();
        self.request(WRITE_TIMEOUT, move |reply| Command::Send { bytes, reply })
            .await
    }

    async fn recv_frame(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        if !self.is_alive() {
            return Err(TransportError::Io("RFCOMM channel closed".into()));
        }
        match tokio::time::timeout(timeout, self.frames.recv()).await {
            Ok(Some(chunk)) => Ok(chunk),
            Ok(None) => Err(TransportError::Io("RFCOMM channel closed".into())),
            Err(_) if !self.is_alive() => Err(TransportError::Io("RFCOMM channel closed".into())),
            Err(_) => Ok(Vec::new()),
        }
    }

    fn is_alive(&self) -> bool {
        !self.closed && self.alive.load(Ordering::SeqCst)
    }

    async fn close(&mut self) {
        self.closed = true;
        self.alive.store(false, Ordering::SeqCst);
        let (reply_tx, reply_rx) = std_mpsc::channel();
        if self
            .commands
            .send(Command::Close { reply: reply_tx })
            .is_ok()
        {
            let _ =
                tokio::task::spawn_blocking(move || reply_rx.recv_timeout(Duration::from_secs(2)))
                    .await;
        }
    }
}

impl Drop for MacTransport {
    fn drop(&mut self) {
        let (reply_tx, _) = std_mpsc::channel();
        let _ = self.commands.send(Command::Close { reply: reply_tx });
    }
}

fn bluetooth_thread(
    commands: std_mpsc::Receiver<Command>,
    frame_tx: mpsc::UnboundedSender<Vec<u8>>,
    alive: Arc<AtomicBool>,
) {
    let delegate = RfcommDelegate::new(frame_tx, alive.clone());
    let mut channel: Option<Retained<IOBluetoothRFCOMMChannel>> = None;

    loop {
        let command = match wait_for_command(&commands, channel.is_some()) {
            Ok(command) => command,
            // The run loop already ran for this interval; check again.
            Err(std_mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std_mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(channel) = channel.take() {
                    unsafe { channel.closeChannel() };
                }
                alive.store(false, Ordering::SeqCst);
                return;
            }
        };

        match command {
            Command::Connect { address, reply } => {
                let result = open_channel(&address, &delegate).map(|opened| {
                    channel = Some(opened);
                    alive.store(true, Ordering::SeqCst);
                });
                let _ = reply.send(result);
            }
            Command::Send { bytes, reply } => {
                let result = match channel.as_ref() {
                    Some(channel) => write_all(channel, &bytes),
                    None => Err(TransportError::Io("channel not open".into())),
                };
                let _ = reply.send(result);
            }
            Command::Close { reply } => {
                if let Some(channel) = channel.take() {
                    unsafe { channel.closeChannel() };
                }
                alive.store(false, Ordering::SeqCst);
                let _ = reply.send(());
            }
        }
    }
}

/// How long the Bluetooth thread may sleep between command checks. Also bounds
/// how long a queued command waits; incoming data still wakes the loop sooner.
const COMMAND_POLL_INTERVAL: Duration = Duration::from_millis(20);

/**
 * Wait for the next command while keeping the run loop alive.
 *
 * Delegate callbacks (incoming RFCOMM data) only fire from this thread's run
 * loop, so it has to keep turning. But while no channel is open the run loop
 * has no sources and returns immediately, so pumping it in a loop spins a core
 * at 100% CPU. Both cases are handled here: with an open channel the run loop
 * blocks for the interval by itself; without one this waits on the command
 * channel for the same interval, which costs nothing.
 */
fn wait_for_command(
    commands: &std_mpsc::Receiver<Command>,
    channel_open: bool,
) -> Result<Command, std_mpsc::RecvTimeoutError> {
    if !channel_open {
        return commands
            .recv()
            .map_err(|_| std_mpsc::RecvTimeoutError::Disconnected);
    }

    let started = Instant::now();
    pump_run_loop(COMMAND_POLL_INTERVAL);
    let spent = started.elapsed();
    // The run loop waited out the interval, so it has live sources; just pump
    // again next round.
    if spent + Duration::from_millis(2) >= COMMAND_POLL_INTERVAL {
        return Err(std_mpsc::RecvTimeoutError::Timeout);
    }
    // It returned early (no source to wait on): sleep for the remainder
    // instead of spinning.
    commands.recv_timeout(COMMAND_POLL_INTERVAL.saturating_sub(spent))
}

/// Run the current thread's run loop for up to `timeout`, returning early only
/// when there is work to do. Delegate callbacks (incoming RFCOMM data) fire
/// from here.
fn pump_run_loop(timeout: Duration) {
    if timeout.is_zero() {
        return;
    }
    let mode = unsafe { core_foundation::runloop::kCFRunLoopDefaultMode };
    let _ = core_foundation::runloop::CFRunLoop::run_in_mode(mode, timeout, false);
}

fn open_channel(
    address: &str,
    delegate: &Retained<RfcommDelegate>,
) -> Result<Retained<IOBluetoothRFCOMMChannel>, TransportError> {
    let device = find_paired_device(address)?;
    let device_ref = &*device;
    tracing::info!(address, "macOS: paired device found, querying SDP");

    unsafe {
        // Ignore the start status: some devices answer the query lazily and
        // still expose services through `getServiceRecordForUUID` afterwards.
        let status = device_ref.performSDPQuery(None);
        tracing::debug!(status, "macOS: performSDPQuery started");
    }

    let deadline = Instant::now() + SDP_TIMEOUT;
    while Instant::now() < deadline {
        pump_run_loop(Duration::from_millis(50));
        if unsafe { device_ref.getLastServicesUpdate() }.is_some() {
            break;
        }
    }

    let record = gaia_record(device_ref).ok_or_else(|| {
        TransportError::ServiceNotFound(format!("{address} (GAIA3 SPP service missing)"))
    })?;
    let mut channel_id = 0u8;
    let status = unsafe { record.getRFCOMMChannelID(&mut channel_id) };
    if status != 0 {
        return Err(TransportError::ServiceNotFound(format!(
            "{address} (RFCOMM channel id unavailable)"
        )));
    }
    tracing::info!(address, channel_id, "macOS: opening RFCOMM channel");

    let open_status = delegate.begin_open();
    let mut opened: Option<Retained<IOBluetoothRFCOMMChannel>> = None;
    let status = unsafe {
        device_ref.openRFCOMMChannelAsync_withChannelID_delegate(
            Some(&mut opened),
            channel_id,
            Some(delegate.as_ref() as &AnyObject),
        )
    };
    if status != 0 {
        delegate.cancel_open();
        tracing::error!(
            address,
            channel_id,
            status,
            "macOS: RFCOMM open start failed"
        );
        return Err(TransportError::Io(format!(
            "open RFCOMM {address} channel {channel_id} failed: 0x{status:x}"
        )));
    }
    let channel =
        opened.ok_or_else(|| TransportError::Io("RFCOMM channel was not created".into()))?;

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match open_status.try_recv() {
            Ok(0) => {
                tracing::info!(address, channel_id, "macOS: RFCOMM channel open");
                return Ok(channel);
            }
            Ok(code) => {
                tracing::error!(address, channel_id, code, "macOS: RFCOMM open failed");
                return Err(TransportError::Io(format!(
                    "open RFCOMM {address} channel {channel_id} failed: status {code}"
                )));
            }
            Err(std_mpsc::TryRecvError::Empty) => {
                if Instant::now() >= deadline {
                    delegate.cancel_open();
                    return Err(TransportError::Io(format!(
                        "RFCOMM {address} channel {channel_id} open timed out"
                    )));
                }
                pump_run_loop(Duration::from_millis(50));
                if unsafe { channel.isOpen() } {
                    delegate.cancel_open();
                    tracing::info!(address, channel_id, "macOS: RFCOMM channel is open");
                    return Ok(channel);
                }
            }
            Err(std_mpsc::TryRecvError::Disconnected) => {
                return Err(TransportError::Io(
                    "RFCOMM open callback channel closed".into(),
                ))
            }
        }
    }
}

fn gaia_record(device: &IOBluetoothDevice) -> Option<Retained<IOBluetoothSDPServiceRecord>> {
    unsafe {
        let gaia = IOBluetoothSDPUUID::uuidWithBytes_length(
            GAIA_SERVICE.as_ptr().cast(),
            GAIA_SERVICE.len() as u32,
        );
        if let Some(uuid) = gaia {
            if let Some(record) = device.getServiceRecordForUUID(Some(&uuid)) {
                return Some(record);
            }
        }
        let spp = IOBluetoothSDPUUID::uuid16(SPP_UUID16)?;
        device.getServiceRecordForUUID(Some(&spp))
    }
}

fn find_paired_device(address: &str) -> Result<Retained<IOBluetoothDevice>, TransportError> {
    let devices: Option<Retained<NSArray>> = unsafe { IOBluetoothDevice::pairedDevices() };
    let devices = devices.ok_or_else(|| TransportError::DeviceNotFound(address.to_string()))?;
    for element in devices.iter() {
        let Some(device) = element.downcast_ref::<IOBluetoothDevice>() else {
            continue;
        };
        let Some(device_address) = (unsafe { device.addressString() }) else {
            continue;
        };
        let Ok(normalized) = crate::discovery::normalize_address(&device_address.to_string())
        else {
            continue;
        };
        if normalized == address {
            return Ok(device.retain());
        }
    }
    Err(TransportError::DeviceNotFound(address.to_string()))
}

fn write_all(channel: &IOBluetoothRFCOMMChannel, bytes: &[u8]) -> Result<(), TransportError> {
    let mtu = unsafe { channel.getMTU() }.max(1) as usize;
    tracing::debug!(bytes = bytes.len(), mtu, "macOS: RFCOMM write");
    for chunk in bytes.chunks(mtu) {
        let mut data = chunk.to_vec();
        let status =
            unsafe { channel.writeSync_length(data.as_mut_ptr().cast(), data.len() as u16) };
        if status != 0 {
            tracing::error!(status, "macOS: RFCOMM write failed");
            return Err(TransportError::Io(format!(
                "RFCOMM write failed: 0x{status:x}"
            )));
        }
    }
    Ok(())
}

/// Paired devices visible to this Mac, normalised to `AA:BB:CC:DD:EE:FF`.
/// Falls back to recently used devices when the paired list is empty (the
/// headset can be connected without being exposed through `pairedDevices`).
pub fn paired_devices() -> Result<Vec<crate::discovery::PairedDevice>, String> {
    let mut found = collect(unsafe { IOBluetoothDevice::pairedDevices() });
    if found.is_empty() {
        found = collect(unsafe { IOBluetoothDevice::recentDevices(0) });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.dedup_by(|a, b| a.address == b.address);
    if found.is_empty() {
        tracing::warn!("macOS: no paired or recent Bluetooth devices visible");
    } else {
        tracing::info!(
            devices = ?found
                .iter()
                .map(|device| format!("{} {}", device.address, device.name))
                .collect::<Vec<_>>(),
            "macOS: Bluetooth devices"
        );
    }
    Ok(found)
}

fn collect(devices: Option<Retained<NSArray>>) -> Vec<crate::discovery::PairedDevice> {
    let Some(devices) = devices else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for element in devices.iter() {
        let Some(device) = element.downcast_ref::<IOBluetoothDevice>() else {
            continue;
        };
        let Some(address) = (unsafe { device.addressString() }) else {
            continue;
        };
        let Ok(address) = crate::discovery::normalize_address(&address.to_string()) else {
            continue;
        };
        let name = unsafe {
            device
                .nameOrAddress()
                .map(|name: Retained<NSString>| name.to_string())
                .unwrap_or_default()
        };
        found.push(crate::discovery::PairedDevice { name, address });
    }
    found
}
