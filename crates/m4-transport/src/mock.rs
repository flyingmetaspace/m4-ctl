//! Test doubles and the non-Windows fallback transport.

use crate::{Transport, TransportError};
use async_trait::async_trait;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Reports `Unsupported`; used on platforms without a transport.
pub struct UnsupportedTransport {
    #[allow(dead_code)]
    address: String,
}

impl UnsupportedTransport {
    pub fn new(address: String) -> Self {
        Self { address }
    }
}

#[async_trait]
impl Transport for UnsupportedTransport {
    async fn connect(&mut self) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    async fn send(&mut self, _frame: &[u8]) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    async fn recv_frame(&mut self, _timeout: Duration) -> Result<Vec<u8>, TransportError> {
        Err(TransportError::Unsupported)
    }
    fn is_alive(&self) -> bool {
        false
    }
    async fn close(&mut self) {}
}

/// In-memory transport for deterministic tests.
///
/// A command frame written through [`MockTransport::send`] is answered with a
/// scripted reply for that command id (payload queued via [`script`]) or an
/// empty acknowledgement. Unsolicited frames (notifications) are delivered via
/// [`inject`] and never in response to a command, matching the real device.
#[derive(Clone, Default)]
pub struct MockTransport {
    inner: Arc<Mutex<MockState>>,
}

#[derive(Default)]
struct MockState {
    sent: Vec<Vec<u8>>,
    incoming: VecDeque<Vec<u8>>,
    /// Command id -> queued reply payloads (a `None` payload means an error
    /// reply, so tests can script rejections).
    script: HashMap<u16, VecDeque<Option<Vec<u8>>>>,
    connected: bool,
    /// When set, `send` records but answers nothing.
    silent: bool,
    /// Simulates the headset dropping the channel: every call fails the way a
    /// closed RFCOMM socket does.
    dropped: bool,
}

fn spp(command: u16, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0xFF, 0x03, 0x00, payload.len() as u8, 0x04, 0x95];
    frame.extend_from_slice(&command.to_be_bytes());
    frame.extend_from_slice(payload);
    frame
}

/// Build an SPP frame for tests outside this crate.
pub fn spp_for_test(command: u16, payload: &[u8]) -> Vec<u8> {
    spp(command, payload)
}

impl MockTransport {
    pub fn new() -> Self {
        Self::default()
    }

    /// Script the reply payload for the next occurrence of `command`.
    pub fn script(&self, command: u16, payload: &[u8]) {
        self.inner
            .lock()
            .unwrap()
            .script
            .entry(command)
            .or_default()
            .push_back(Some(payload.to_vec()));
    }

    /// Script an error reply (`+0x0180`) with one payload byte for `command`.
    pub fn script_error(&self, command: u16, code: u8) {
        self.inner
            .lock()
            .unwrap()
            .script
            .entry(command | 0x0080)
            .or_default()
            .push_back(Some(vec![code]));
    }

    /// Deliver an unsolicited frame (e.g. a notification) next.
    pub fn inject(&self, frame: Vec<u8>) {
        self.inner.lock().unwrap().incoming.push_back(frame);
    }

    /// Make sends silent (no automatic acknowledgement).
    pub fn silent(&self) {
        self.inner.lock().unwrap().silent = true;
    }

    /// Simulate the headset dropping the channel: the transport reports dead
    /// and every further call fails.
    pub fn drop_connection(&self) {
        let mut state = self.inner.lock().unwrap();
        state.dropped = true;
        state.connected = false;
    }

    /// Frames the client sent so far.
    pub fn sent(&self) -> Vec<Vec<u8>> {
        self.inner.lock().unwrap().sent.clone()
    }

    pub fn is_connected(&self) -> bool {
        self.inner.lock().unwrap().connected
    }
}

#[async_trait]
impl Transport for MockTransport {
    async fn connect(&mut self) -> Result<(), TransportError> {
        let mut state = self.inner.lock().unwrap();
        if state.dropped {
            return Err(TransportError::Io("socket closed by the device".into()));
        }
        state.connected = true;
        Ok(())
    }

    async fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        let mut state = self.inner.lock().unwrap();
        if state.dropped {
            return Err(TransportError::Io("socket closed by the device".into()));
        }
        state.sent.push(frame.to_vec());
        if state.silent || frame.len() < 8 {
            return Ok(());
        }
        let command = u16::from_be_bytes([frame[6], frame[7]]);
        // Error scripts are keyed with the high bit set so both forms can be
        // scripted for the same command.
        let error_key = command | 0x0080;
        let (key, reply) = if let Some(reply) = state
            .script
            .get_mut(&error_key)
            .and_then(VecDeque::pop_front)
        {
            (error_key, reply)
        } else if let Some(reply) = state.script.get_mut(&command).and_then(VecDeque::pop_front) {
            (command, reply)
        } else {
            (command, Some(Vec::new()))
        };

        let response = if key == error_key {
            command | 0x0180
        } else {
            command | 0x0100
        };
        let payload = reply.unwrap_or_default();
        state.incoming.push_back(spp(response, &payload));
        Ok(())
    }

    async fn recv_frame(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            {
                let mut state = self.inner.lock().unwrap();
                if state.dropped {
                    return Err(TransportError::Io("socket closed by the device".into()));
                }
                if let Some(frame) = state.incoming.pop_front() {
                    return Ok(frame);
                }
            }
            if tokio::time::Instant::now() >= deadline {
                return Ok(Vec::new());
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    fn is_alive(&self) -> bool {
        self.inner.lock().unwrap().connected
    }

    async fn close(&mut self) {
        self.inner.lock().unwrap().connected = false;
    }
}
