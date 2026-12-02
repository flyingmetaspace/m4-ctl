use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("command {0} is blocked by policy")]
    CommandNotAllowed(&'static str),

    #[error("{what}: payload must be {expected} bytes, not {actual}")]
    BadRequest {
        what: &'static str,
        expected: usize,
        actual: usize,
    },

    #[error("no reply from the headset")]
    Timeout,

    #[error("headset rejected {command} (code {code:?})")]
    DeviceRejected {
        command: &'static str,
        code: Option<u8>,
    },

    #[error("malformed reply for {0}")]
    MalformedReply(&'static str),

    #[error("malformed frame")]
    MalformedFrame,

    #[error("transport: {0}")]
    Transport(String),

    #[error("protocol: {0}")]
    Protocol(#[from] m4_protocol::ProtocolError),

    #[error("{0}")]
    Other(String),
}
