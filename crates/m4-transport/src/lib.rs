//! SPP/RFCOMM transports and paired-device discovery.

pub mod discovery;

#[cfg(windows)]
pub mod windows_impl;

#[cfg(target_os = "macos")]
pub mod macos_impl;

#[cfg(target_os = "linux")]
pub mod linux_impl;

pub mod mock;

pub use discovery::PairedDevice;

use async_trait::async_trait;

/// A bidirectional SPP byte channel to one headset.
#[async_trait]
pub trait Transport: Send + Sync {
    async fn connect(&mut self) -> Result<(), TransportError>;
    async fn send(&mut self, frame: &[u8]) -> Result<(), TransportError>;
    /// Return the next complete SPP frame, or an empty vec on timeout.
    async fn recv_frame(&mut self, timeout: std::time::Duration)
        -> Result<Vec<u8>, TransportError>;
    fn is_alive(&self) -> bool;
    async fn close(&mut self);
}

#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    #[error("bluetooth device not found: {0}")]
    DeviceNotFound(String),
    #[error("GAIA3 RFCOMM service not found on {0}")]
    ServiceNotFound(String),
    #[error("unsupported on this platform")]
    Unsupported,
    #[error("transport I/O failed: {0}")]
    Io(String),
}

pub fn create_transport(address: &str) -> Box<dyn Transport> {
    #[cfg(windows)]
    {
        Box::new(windows_impl::WindowsTransport::new(address.to_string()))
    }
    #[cfg(target_os = "macos")]
    {
        Box::new(macos_impl::MacTransport::new(address.to_string()))
    }
    #[cfg(target_os = "linux")]
    {
        Box::new(linux_impl::LinuxTransport::new(address.to_string()))
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        Box::new(mock::UnsupportedTransport::new(address.to_string()))
    }
}
