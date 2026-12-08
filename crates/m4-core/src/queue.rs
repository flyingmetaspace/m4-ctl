//! Command queue: exactly one open request, reply matching, notifications.
//!
//! Mirrors the semantics proven by the reference implementation:
//! - one open request at a time (serialized),
//! - replies matched by vendor + command (`+0x0100` response, `+0x0180` error),
//! - notifications (`+0x0080`) split off and forwarded, never acknowledged as
//!   data,
//! - timeout (catalog override, else 5 s), one retry for reads only,
//! - a lost transport fails the in-flight request immediately.

use m4_protocol::catalog::{CommandDescriptor, SafetyClass};
use m4_protocol::gaia::{parse_frame, Frame, FrameReader};
use m4_protocol::PacketType;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, Mutex};

use crate::error::CoreError;

/// Default response timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

/// Accepts or rejects a command before it reaches the headset.
#[derive(Debug, Clone, Copy, Default)]
pub struct CommandPolicy {
    /// Permit `SafetyClass::Blocked` commands. Always false in production.
    pub allow_blocked: bool,
}

impl CommandPolicy {
    pub fn production() -> Self {
        Self {
            allow_blocked: false,
        }
    }

    pub fn is_allowed(&self, command: &CommandDescriptor) -> bool {
        self.allow_blocked || command.safety != SafetyClass::Blocked
    }
}

#[derive(Debug, Clone)]
pub enum QueueEvent {
    Notification(Frame),
    /// An answer without a matching request, that a handler recognised as a
    /// state message (e.g. `0x0502` wear state after registering Feature 2).
    Unsolicited(Frame),
}

pub struct GaiaQueue {
    transport: Mutex<Box<dyn m4_transport::Transport>>,
    policy: CommandPolicy,
    gate: Mutex<()>,
    reader: Mutex<FrameReader>,
    events: broadcast::Sender<QueueEvent>,
    /// Raw bytes written, for the traffic log.
    traffic: mpsc::UnboundedSender<Vec<u8>>,
}

impl GaiaQueue {
    pub fn new(transport: Box<dyn m4_transport::Transport>, policy: CommandPolicy) -> Self {
        let (events, _) = broadcast::channel(64);
        let (traffic, _) = mpsc::unbounded_channel();
        Self {
            transport: Mutex::new(transport),
            policy,
            gate: Mutex::new(()),
            reader: Mutex::new(FrameReader::new()),
            events,
            traffic,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<QueueEvent> {
        self.events.subscribe()
    }

    pub fn transport(&self) -> &Mutex<Box<dyn m4_transport::Transport>> {
        &self.transport
    }

    /// Reset the framer (called after a reconnect).
    pub async fn reset_reader(&self) {
        self.reader.lock().await.reset();
    }

    /// Whether the underlying transport is still usable. A channel the headset
    /// dropped reports dead here, so callers can rebuild the session instead of
    /// sending into a socket that will never answer.
    pub async fn is_alive(&self) -> bool {
        self.transport.lock().await.is_alive()
    }

    /// [`is_alive`](Self::is_alive) without waiting for a command that is in
    /// flight: `None` means the transport is busy and cannot be inspected now.
    pub fn is_alive_now(&self) -> Option<bool> {
        self.transport
            .try_lock()
            .ok()
            .map(|transport| transport.is_alive())
    }

    /// Send a command and wait for its reply.
    pub async fn send(
        &self,
        command: &'static CommandDescriptor,
        payload: &[u8],
    ) -> Result<Frame, CoreError> {
        if !self.policy.is_allowed(command) {
            tracing::warn!(
                command = command.name,
                "refused by policy: the command is blocked"
            );
            return Err(CoreError::CommandNotAllowed(command.name));
        }
        if let Some(expected) = command.request_length {
            if payload.len() != expected {
                return Err(CoreError::BadRequest {
                    what: command.name,
                    expected,
                    actual: payload.len(),
                });
            }
        }

        let attempts = if command.safety == SafetyClass::Read {
            2
        } else {
            1
        };
        let _guard = self.gate.lock().await;
        let started = tokio::time::Instant::now();
        let mut last_error = None;
        for attempt in 0..attempts {
            match self.send_once(command, payload).await {
                Ok(frame) => {
                    // One line per completed command: this is the log that shows
                    // what the app actually did to the headset, and how fast.
                    tracing::debug!(
                        command = command.name,
                        id = format_args!("{:04X}", command.command.0),
                        payload = format_args!("{:02X?}", payload),
                        reply = format_args!("{:02X?}", frame.payload),
                        attempt,
                        elapsed_ms = started.elapsed().as_millis(),
                        "ok"
                    );
                    return Ok(frame);
                }
                Err(CoreError::Timeout) if attempt + 1 < attempts => {
                    tracing::debug!(
                        command = command.name,
                        id = format_args!("{:04X}", command.command.0),
                        attempt,
                        elapsed_ms = started.elapsed().as_millis(),
                        "timeout, retrying"
                    );
                    last_error = Some(CoreError::Timeout);
                    continue;
                }
                Err(error) => {
                    tracing::warn!(
                        command = command.name,
                        id = format_args!("{:04X}", command.command.0),
                        payload = format_args!("{:02X?}", payload),
                        attempt,
                        elapsed_ms = started.elapsed().as_millis(),
                        error = %error,
                        "failed"
                    );
                    return Err(error);
                }
            }
        }
        Err(last_error.unwrap_or(CoreError::Timeout))
    }

    async fn send_once(
        &self,
        command: &'static CommandDescriptor,
        payload: &[u8],
    ) -> Result<Frame, CoreError> {
        let frame = m4_protocol::encode_frame(command.vendor, command.command, payload);
        self.traffic.send(frame.clone()).ok();
        {
            let mut transport = self.transport.lock().await;
            // Drop replies to requests that already finished: they must never
            // acknowledge this one. Commands are strictly serialized, so
            // anything buffered predates this send. Notifications still get
            // delivered — they are not replies.
            loop {
                match transport.recv_frame(Duration::from_millis(1)).await {
                    Ok(chunk) if !chunk.is_empty() => {
                        let frames = self.reader.lock().await.push(&chunk);
                        for raw in frames {
                            if let Some(parsed) = parse_frame(&raw) {
                                if parsed.packet_type() == PacketType::Notification
                                    && parsed.vendor == command.vendor
                                {
                                    self.events.send(QueueEvent::Notification(parsed)).ok();
                                }
                            }
                        }
                    }
                    _ => break,
                }
            }
            transport
                .send(&frame)
                .await
                .map_err(|error| CoreError::Transport(error.to_string()))?;
        }

        let timeout = command.timeout.unwrap_or(DEFAULT_TIMEOUT);
        let deadline = tokio::time::Instant::now() + timeout;
        let expected = command.command.0;
        let response = expected | 0x0100;
        let error = expected | 0x0180;

        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return Err(CoreError::Timeout);
            }
            let chunk = {
                let mut transport = self.transport.lock().await;
                transport
                    .recv_frame(remaining)
                    .await
                    .map_err(|error| CoreError::Transport(error.to_string()))?
            };
            if chunk.is_empty() {
                continue;
            }
            let complete = self.reader.lock().await.push(&chunk);
            for raw in complete {
                let parsed = parse_frame(&raw).ok_or(CoreError::MalformedFrame)?;
                if parsed.vendor != command.vendor {
                    continue;
                }
                match parsed.packet_type() {
                    PacketType::Notification => {
                        self.events.send(QueueEvent::Notification(parsed)).ok();
                    }
                    PacketType::Command => {}
                    PacketType::Response if parsed.command.0 == response => {
                        if command.safety == SafetyClass::Setting && !parsed.payload.is_empty() {
                            // Setters acknowledge with an empty payload; a
                            // non-empty reply means the format is off.
                            return Err(CoreError::MalformedReply(command.name));
                        }
                        return Ok(parsed);
                    }
                    PacketType::Response => {
                        self.events.send(QueueEvent::Unsolicited(parsed)).ok();
                    }
                    PacketType::Error if parsed.command.0 == error => {
                        let code = parsed.payload.first().copied();
                        return Err(CoreError::DeviceRejected {
                            command: command.name,
                            code,
                        });
                    }
                    PacketType::Error => {}
                }
            }
        }
    }

    pub async fn close(&self) {
        self.transport.lock().await.close().await;
    }
}

#[cfg(test)]
mod tests;
