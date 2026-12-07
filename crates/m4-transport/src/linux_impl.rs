//! Linux RFCOMM transport through BlueZ.
//!
//! Rather than opening an RFCOMM socket by channel number, register a client
//! profile for the GAIA UUID and let BlueZ resolve the SDP record and hand a
//! connected file descriptor to `Profile1.NewConnection`. This is the same
//! mechanism the reference Linux client uses and needs no `sdptool`/`rfcomm`.

use crate::{Transport, TransportError};
use async_trait::async_trait;
use std::collections::HashMap;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use zbus::{interface, Connection, Variant};
use zbus::{OwnedFd, OwnedObjectPath, OwnedVariant};

const GAIA_UUID: &str = "a2129ff3-081b-4c45-8afe-469d9c4842ec";
const BLUEZ: &str = "org.bluez";
const PROFILE_MANAGER: &str = "org.bluez.ProfileManager1";
const DEVICE_INTERFACE: &str = "org.bluez.Device1";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
static PROFILE_SEQUENCE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

struct GaiaProfile {
    fds: mpsc::UnboundedSender<OwnedFd>,
    device: OwnedObjectPath,
}

#[interface(name = "org.bluez.Profile1")]
impl GaiaProfile {
    fn release(&self) {}

    fn new_connection(
        &self,
        device: OwnedObjectPath,
        fd: OwnedFd,
        _properties: HashMap<String, OwnedVariant>,
    ) {
        // BlueZ may hand us a connection for any device using this profile;
        // only accept the headset we asked for.
        if device != self.device {
            return;
        }
        let _ = self.fds.send(fd);
    }

    fn request_disconnection(&self, _device: OwnedObjectPath) {}
}

pub struct LinuxTransport {
    address: String,
    frames: mpsc::UnboundedReceiver<Vec<u8>>,
    socket: Option<Arc<UnixStream>>,
    connection: Option<Connection>,
    profile_path: Option<OwnedObjectPath>,
    reader: Option<std::thread::JoinHandle<()>>,
    alive: Arc<AtomicBool>,
}

impl LinuxTransport {
    pub fn new(address: String) -> Self {
        let (_tx, rx) = mpsc::unbounded_channel();
        Self {
            address,
            frames: rx,
            socket: None,
            connection: None,
            profile_path: None,
            reader: None,
            alive: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[async_trait]
impl Transport for LinuxTransport {
    async fn connect(&mut self) -> Result<(), TransportError> {
        let address =
            crate::discovery::normalize_address(&self.address).map_err(TransportError::Io)?;

        let connection = Connection::system()
            .await
            .map_err(|error| TransportError::Io(format!("BlueZ D-Bus unavailable: {error}")))?;
        let objects = managed_objects(&connection).await?;
        let device_path = find_device_path(&objects, &address).ok_or_else(|| {
            TransportError::DeviceNotFound(format!(
                "{address} (not paired or not visible to BlueZ)"
            ))
        })?;

        let profile_path = OwnedObjectPath::try_from(format!(
            "/org/m4control/profile/{}/{}",
            std::process::id(),
            PROFILE_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ))
        .map_err(|error| TransportError::Io(error.to_string()))?;
        let (fd_tx, mut fd_rx) = mpsc::unbounded_channel::<OwnedFd>();
        if connection
            .object_server()
            .at(
                profile_path.clone(),
                GaiaProfile {
                    fds: fd_tx,
                    device: device_path.clone(),
                },
            )
            .await
            .map_err(|error| TransportError::Io(error.to_string()))?
            .is_some()
        {
            return Err(TransportError::Io(
                "a control profile is already registered".into(),
            ));
        }

        let mut options: HashMap<&str, Variant<'_>> = HashMap::new();
        options.insert("Role", Variant::from("client"));
        options.insert("RequireAuthentication", Variant::from(true));
        options.insert("RequireAuthorization", Variant::from(true));
        let manager = zbus::Proxy::new(&connection, BLUEZ, "/org/bluez", PROFILE_MANAGER)
            .await
            .map_err(|error| TransportError::Io(error.to_string()))?;
        manager
            .call_method(
                "RegisterProfile",
                &(profile_path.clone(), GAIA_UUID, options),
            )
            .await
            .map_err(|error| TransportError::Io(format!("RegisterProfile failed: {error}")))?;

        let device = zbus::Proxy::new(&connection, BLUEZ, device_path, DEVICE_INTERFACE)
            .await
            .map_err(|error| TransportError::Io(error.to_string()))?;
        if let Err(error) = device.call_method("ConnectProfile", &(GAIA_UUID,)).await {
            unregister(&connection, &profile_path).await;
            return Err(TransportError::ServiceNotFound(format!(
                "{address} (ConnectProfile failed: {error})"
            )));
        }

        let fd = match tokio::time::timeout(CONNECT_TIMEOUT, fd_rx.recv()).await {
            Ok(Some(fd)) => fd,
            Ok(None) | Err(_) => {
                unregister(&connection, &profile_path).await;
                return Err(TransportError::Io(format!(
                    "BlueZ did not provide an RFCOMM connection for {address}"
                )));
            }
        };

        // Move the fd out of the D-Bus wrapper into a plain Unix stream.
        let raw = fd.as_raw_fd();
        let stream = unsafe { UnixStream::from_raw_fd(raw) };
        std::mem::forget(fd);
        if stream.set_nonblocking(false).is_err() {
            return Err(TransportError::Io(
                "could not configure RFCOMM socket".into(),
            ));
        }
        let stream = Arc::new(stream);

        let (frame_tx, frame_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let mut reader_stream = stream
            .try_clone()
            .map_err(|error| TransportError::Io(error.to_string()))?;
        let alive = self.alive.clone();
        let reader = std::thread::Builder::new()
            .name("m4-rfcomm-reader".into())
            .spawn(move || {
                use std::io::Read;
                let mut buffer = [0u8; 4096];
                loop {
                    match reader_stream.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(read) => {
                            if frame_tx.send(buffer[..read].to_vec()).is_err() {
                                break;
                            }
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                alive.store(false, Ordering::SeqCst);
            })
            .map_err(|error| TransportError::Io(error.to_string()))?;

        self.socket = Some(stream);
        self.connection = Some(connection);
        self.profile_path = Some(profile_path);
        self.frames = frame_rx;
        self.reader = Some(reader);
        self.alive.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        use std::io::Write;
        let socket = self
            .socket
            .clone()
            .ok_or_else(|| TransportError::Io("RFCOMM channel not open".into()))?;
        let bytes = frame.to_vec();
        tokio::task::spawn_blocking(move || {
            let mut stream: &UnixStream = &socket;
            stream
                .write_all(&bytes)
                .map_err(|error| TransportError::Io(error.to_string()))
        })
        .await
        .map_err(|error| TransportError::Io(error.to_string()))?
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
        self.alive.load(Ordering::SeqCst) && self.socket.is_some()
    }

    async fn close(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        if let Some(socket) = self.socket.take() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        if let (Some(connection), Some(profile_path)) =
            (self.connection.take(), self.profile_path.take())
        {
            unregister(&connection, &profile_path).await;
            let _ = connection
                .object_server()
                .remove::<GaiaProfile, _>(profile_path)
                .await;
        }
    }
}

impl Drop for LinuxTransport {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        if let Some(socket) = self.socket.take() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }
}

async fn unregister(connection: &Connection, profile_path: &OwnedObjectPath) {
    if let Ok(manager) = zbus::Proxy::new(connection, BLUEZ, "/org/bluez", PROFILE_MANAGER).await {
        let _ = manager
            .call_method("UnregisterProfile", &(profile_path.clone(),))
            .await;
    }
}

type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedVariant>>>;

async fn managed_objects(connection: &Connection) -> Result<ManagedObjects, TransportError> {
    let manager = zbus::Proxy::new(connection, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager")
        .await
        .map_err(|error| TransportError::Io(error.to_string()))?;
    manager
        .call_method("GetManagedObjects", &())
        .await
        .map_err(|error| TransportError::Io(error.to_string()))?
        .body()
        .deserialize()
        .map_err(|error| TransportError::Io(error.to_string()))
}

fn device_properties(
    objects: &ManagedObjects,
) -> impl Iterator<Item = (&OwnedObjectPath, &HashMap<String, OwnedVariant>)> {
    objects.iter().filter_map(|(path, interfaces)| {
        interfaces
            .get(DEVICE_INTERFACE)
            .map(|properties| (path, properties))
    })
}

fn find_device_path(objects: &ManagedObjects, address: &str) -> Option<OwnedObjectPath> {
    device_properties(objects).find_map(|(path, properties)| {
        let candidate = string_property(properties, "Address")?;
        let candidate = crate::discovery::normalize_address(&candidate).ok()?;
        (candidate == address).then(|| path.clone())
    })
}

fn string_property(properties: &HashMap<String, OwnedVariant>, key: &str) -> Option<String> {
    properties
        .get(key)
        .and_then(|value| value.downcast_ref::<String>().ok())
}

fn bool_property(properties: &HashMap<String, OwnedVariant>, key: &str) -> bool {
    properties
        .get(key)
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

/// Paired devices visible to BlueZ.
pub async fn paired_devices() -> Result<Vec<crate::discovery::PairedDevice>, String> {
    let connection = Connection::system()
        .await
        .map_err(|error| format!("BlueZ D-Bus unavailable: {error}"))?;
    let objects = managed_objects(&connection)
        .await
        .map_err(|error| error.to_string())?;
    let mut found = Vec::new();
    for (_, properties) in device_properties(&objects) {
        if !bool_property(properties, "Paired") {
            continue;
        }
        let Some(address) = string_property(properties, "Address") else {
            continue;
        };
        let Ok(address) = crate::discovery::normalize_address(&address) else {
            continue;
        };
        let name = string_property(properties, "Alias")
            .or_else(|| string_property(properties, "Name"))
            .unwrap_or_default();
        found.push(crate::discovery::PairedDevice { name, address });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.dedup_by(|a, b| a.address == b.address);
    Ok(found)
}
