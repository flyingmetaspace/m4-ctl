//! Windows RFCOMM transport over WinRT (`Devices::Bluetooth::Rfcomm`).

use crate::{Transport, TransportError};
use async_trait::async_trait;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use windows::core::GUID;
use windows::Devices::Bluetooth::BluetoothDevice;
use windows::Devices::Bluetooth::Rfcomm::RfcommServiceId;
use windows::Networking::Sockets::StreamSocket;
use windows::Storage::Streams::{DataReader, DataWriter, InputStreamOptions};

/// GAIA3 SPP service UUID from `m4.json` / the reference implementations.
const GAIA_SERVICE: GUID = GUID::from_u128(0xa2129ff3_081b_4c45_8afe_469d9c4842ec);

/// A wedged socket (typical after system sleep) delivers neither bytes nor an
/// error; force the channel dead so recovery can rebuild it.
const RX_LOAD_TIMEOUT: Duration = Duration::from_secs(60);
/// Attempts to open the RFCOMM channel before reporting failure.
const CONNECT_ATTEMPTS: usize = 4;
/// Backoff between connect attempts (multiplied by the attempt number).
const CONNECT_BACKOFF: Duration = Duration::from_millis(400);
/// A single WinRT connect step (device lookup, SDP, socket open). Without this
/// a `.get()` on a powered-off headset can park forever and wedge the caller.
const CONNECT_STEP_TIMEOUT: Duration = Duration::from_secs(10);
/// Writing to a dead socket must not block the command queue indefinitely.
const SEND_TIMEOUT: Duration = Duration::from_secs(5);

fn io(error: windows::core::Error) -> TransportError {
    TransportError::Io(error.message())
}

pub struct WindowsTransport {
    address: String,
    socket: Option<StreamSocket>,
    writer: Option<DataWriter>,
    reader: Option<DataReader>,
    rx_task: Option<tokio::task::JoinHandle<()>>,
    frames: Option<mpsc::UnboundedReceiver<Vec<u8>>>,
    /// Cleared the moment the reader stops (socket closed by the headset, read
    /// error or watchdog), so callers can detect a dead channel.
    alive: Arc<AtomicBool>,
    closed: bool,
}

impl WindowsTransport {
    pub fn new(address: String) -> Self {
        Self {
            address,
            socket: None,
            writer: None,
            reader: None,
            rx_task: None,
            frames: None,
            alive: Arc::new(AtomicBool::new(false)),
            closed: true,
        }
    }

    fn attach(&mut self, socket: StreamSocket) -> Result<(), TransportError> {
        let reader =
            DataReader::CreateDataReader(&socket.InputStream().map_err(io)?).map_err(io)?;
        reader
            .SetInputStreamOptions(InputStreamOptions::Partial)
            .map_err(io)?;
        let writer =
            DataWriter::CreateDataWriter(&socket.OutputStream().map_err(io)?).map_err(io)?;

        let (tx, rx) = mpsc::unbounded_channel::<Vec<u8>>();
        // A dedicated blocking thread owns the reader; the async side just
        // receives chunks. `LoadAsync(1)` blocks until at least one byte is
        // available, so an idle thread parks instead of spinning.
        let reader_for_task = reader.clone();
        let alive = self.alive.clone();
        alive.store(true, Ordering::SeqCst);
        self.rx_task = Some(tokio::task::spawn_blocking(move || {
            let reader = reader_for_task;
            loop {
                // Watchdog: if LoadAsync is wedged, stop reading.
                let (load_tx, load_rx) = std_mpsc::channel::<Result<u32, windows::core::Error>>();
                let reader_clone = reader.clone();
                let join = std::thread::spawn(move || {
                    let result = reader_clone.LoadAsync(1).and_then(|op| op.get());
                    let _ = load_tx.send(result);
                });
                match load_rx.recv_timeout(RX_LOAD_TIMEOUT) {
                    Ok(Ok(0)) => break,
                    Ok(Ok(_)) => {}
                    Ok(Err(_)) | Err(_) => {
                        let _ = join.join();
                        break;
                    }
                }
                let _ = join.join();
                let available = match reader.UnconsumedBufferLength() {
                    Ok(len) => len,
                    Err(_) => break,
                };
                if available == 0 {
                    continue;
                }
                let mut buffer = vec![0u8; available as usize];
                if reader.ReadBytes(&mut buffer).is_err() {
                    break;
                }
                if tx.send(buffer).is_err() {
                    break;
                }
            }
            // Any exit means the channel is no longer usable: the headset
            // dropped it, the read failed or the watchdog fired.
            alive.store(false, Ordering::SeqCst);
        }));

        self.socket = Some(socket);
        self.writer = Some(writer);
        self.reader = Some(reader);
        self.frames = Some(rx);
        self.closed = false;
        Ok(())
    }
}

#[async_trait]
impl Transport for WindowsTransport {
    async fn connect(&mut self) -> Result<(), TransportError> {
        let normalized =
            crate::discovery::normalize_address(&self.address).map_err(TransportError::Io)?;
        let address_int = u64::from_str_radix(&normalized.replace(':', ""), 16)
            .map_err(|error| TransportError::Io(error.to_string()))?;

        // The headset releases its RFCOMM channel lazily, so a second connect
        // right after closing one can fail with "Element not found". Retry a
        // few times with a short backoff before reporting failure.
        let mut last_error = None;
        for attempt in 0..CONNECT_ATTEMPTS {
            let address = self.address.clone();
            // Bound each attempt: a powered-off headset can make a WinRT `.get()`
            // park indefinitely, which used to wedge the whole command queue.
            let attempt_result = tokio::time::timeout(
                CONNECT_STEP_TIMEOUT,
                tokio::task::spawn_blocking(move || connect_blocking(address_int, &address)),
            )
            .await;
            match attempt_result {
                Ok(Ok(Ok(socket))) => {
                    self.attach(socket)?;
                    return Ok(());
                }
                Ok(Ok(Err(error))) => last_error = Some(error),
                Ok(Err(error)) => last_error = Some(TransportError::Io(error.to_string())),
                Err(_) => {
                    last_error = Some(TransportError::Io(format!(
                        "connect {:#x} timed out",
                        address_int
                    )))
                }
            }
            if attempt + 1 < CONNECT_ATTEMPTS {
                tokio::time::sleep(CONNECT_BACKOFF * (attempt as u32 + 1)).await;
            }
        }
        Err(last_error.unwrap_or(TransportError::Io("connect failed".into())))
    }

    async fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err(TransportError::Io("socket not open".into()));
        }
        let writer = self
            .writer
            .clone()
            .ok_or_else(|| TransportError::Io("socket not open".into()))?;
        let bytes = frame.to_vec();
        let write = tokio::task::spawn_blocking(move || -> Result<(), TransportError> {
            writer.WriteBytes(&bytes).map_err(io)?;
            writer.StoreAsync().map_err(io)?.get().map_err(io)?;
            Ok(())
        });
        match tokio::time::timeout(SEND_TIMEOUT, write).await {
            Ok(result) => result.map_err(|error| TransportError::Io(error.to_string()))?,
            Err(_) => {
                // The write did not complete: the channel is no longer sane.
                self.alive.store(false, Ordering::SeqCst);
                Err(TransportError::Io("write timed out".into()))
            }
        }
    }

    async fn recv_frame(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err(TransportError::Io("socket not open".into()));
        }
        let Some(rx) = self.frames.as_mut() else {
            return Err(TransportError::Io("socket not open".into()));
        };
        match tokio::time::timeout(timeout, rx.recv()).await {
            Ok(Some(chunk)) => Ok(chunk),
            // `None` means the reader thread ended: report the lost channel
            // instead of letting every reply wait out its timeout.
            Ok(None) => Err(TransportError::Io("socket closed by the device".into())),
            Err(_) if !self.alive.load(Ordering::SeqCst) => {
                Err(TransportError::Io("socket closed by the device".into()))
            }
            Err(_) => Ok(Vec::new()),
        }
    }

    fn is_alive(&self) -> bool {
        !self.closed && self.socket.is_some() && self.alive.load(Ordering::SeqCst)
    }

    async fn close(&mut self) {
        self.closed = true;
        self.alive.store(false, Ordering::SeqCst);
        if let Some(task) = self.rx_task.take() {
            task.abort();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.DetachStream();
            let _ = reader.Close();
        }
        if let Some(writer) = self.writer.take() {
            let _ = writer.Close();
        }
        if let Some(socket) = self.socket.take() {
            let _ = socket.Close();
        }
    }
}

fn connect_blocking(address: u64, label: &str) -> Result<StreamSocket, TransportError> {
    let device = BluetoothDevice::FromBluetoothAddressAsync(address)
        .map_err(io)?
        .get()
        .map_err(io)?;
    // A not-found device yields a null object; check the address instead.
    let _ = device
        .BluetoothAddress()
        .map_err(|_| TransportError::DeviceNotFound(label.to_string()))?;

    let service_id = RfcommServiceId::FromUuid(GAIA_SERVICE).map_err(io)?;
    let services = device
        .GetRfcommServicesForIdAsync(&service_id)
        .map_err(io)?
        .get()
        .map_err(io)?
        .Services()
        .map_err(io)?;

    let mut last_error = None;
    for service in &services {
        let host = service.ConnectionHostName().map_err(io)?;
        let name = service.ConnectionServiceName().map_err(io)?;
        let socket = StreamSocket::new().map_err(io)?;
        match socket.ConnectAsync(&host, &name).and_then(|op| op.get()) {
            Ok(()) => return Ok(socket),
            Err(error) => {
                last_error = Some(error.message());
                let _ = socket.Close();
            }
        }
    }

    Err(match last_error {
        Some(error) => TransportError::Io(format!("all GAIA3 services failed: {error}")),
        None => TransportError::ServiceNotFound(label.to_string()),
    })
}
