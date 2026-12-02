//! GAIA v3 framing: the 16-bit command word and the SPP frame parser.

/// Type bits 8..7 of the command word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketType {
    Command = 0,
    Notification = 1,
    Response = 2,
    Error = 3,
}

impl PacketType {
    pub const MASK: u16 = 0x0180;

    pub const fn from_bits(value: u16) -> Self {
        match (value >> 7) & 0x03 {
            0 => PacketType::Command,
            1 => PacketType::Notification,
            2 => PacketType::Response,
            _ => PacketType::Error,
        }
    }
}

/// GAIA v3 command word: feature id (bits 15..9), packet type (8..7), command
/// number (6..0) — exactly what `m4.json` describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommandWord(pub u16);

impl CommandWord {
    pub const fn new(value: u16) -> Self {
        CommandWord(value)
    }

    pub const fn feature(self) -> u8 {
        (self.0 >> 9) as u8
    }

    pub const fn packet_type(self) -> PacketType {
        PacketType::from_bits(self.0)
    }

    pub const fn number(self) -> u8 {
        (self.0 & 0x7F) as u8
    }

    /// The same word with the type bits cleared (i.e. a Command word).
    pub const fn as_command(self) -> Self {
        CommandWord(self.0 & !PacketType::MASK)
    }

    const fn with_type(self, ty: PacketType) -> Self {
        CommandWord((self.0 & !PacketType::MASK) | ((ty as u16) << 7))
    }

    pub const fn as_notification(self) -> Self {
        self.with_type(PacketType::Notification)
    }

    pub const fn as_response(self) -> Self {
        self.with_type(PacketType::Response)
    }

    pub const fn as_error(self) -> Self {
        self.with_type(PacketType::Error)
    }
}

/// A parsed GAIA frame (payload length already validated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub vendor: u16,
    pub command: CommandWord,
    pub payload: Vec<u8>,
    /// The exact bytes received, for traffic logging.
    pub raw: Vec<u8>,
}

impl Frame {
    pub fn packet_type(&self) -> PacketType {
        self.command.packet_type()
    }

    pub fn is_notification(&self) -> bool {
        self.packet_type() == PacketType::Notification
    }
}

/// Build the bytes to put on the SPP socket: `FF 03 00 LL` + vendor + command
/// + payload, no checksum (this is what every known M4 implementation sends).
pub fn encode_frame(vendor: u16, command: CommandWord, payload: &[u8]) -> Vec<u8> {
    let len = payload.len();
    assert!(len <= crate::MAX_PAYLOAD, "payload exceeds one frame");
    let mut frame = Vec::with_capacity(8 + len);
    frame.extend_from_slice(&[0xFF, 0x03, 0x00, len as u8]);
    frame.extend_from_slice(&vendor.to_be_bytes());
    frame.extend_from_slice(&command.0.to_be_bytes());
    frame.extend_from_slice(payload);
    frame
}

/// Reassembles SPP frames from an arbitrarily chunked byte stream.
///
/// The bytes come from RFCOMM in unpredictable chunks: a frame can be split
/// across reads, and several frames can arrive in one read. Any noise before a
/// `FF 03 00` marker is skipped. This is a direct port of the fuzz-hardened
/// `take_spp_frame` from the previous Python bridge and must never panic on
/// arbitrary input.
#[derive(Debug, Default)]
pub struct FrameReader {
    buffer: Vec<u8>,
}

impl FrameReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drop any buffered bytes (called on reconnect).
    pub fn reset(&mut self) {
        self.buffer.clear();
    }

    /// Feed a chunk and return every complete frame it unlocked.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Vec<u8>> {
        self.buffer.extend_from_slice(chunk);
        let mut frames = Vec::new();
        while let Some(frame) = self.take_frame() {
            frames.push(frame);
        }
        frames
    }

    /// Parse one complete frame off the front of the buffer, if present.
    fn take_frame(&mut self) -> Option<Vec<u8>> {
        loop {
            if self.buffer.len() < 4 {
                return None;
            }
            if self.buffer[0] != 0xFF || self.buffer[1] != 0x03 {
                match find_marker(&self.buffer) {
                    Some(0) => {}
                    Some(idx) => {
                        self.buffer.drain(..idx);
                        continue;
                    }
                    None => {
                        // Keep a trailing 0xFF: it may be the first half of a
                        // marker split across two reads.
                        let keep = usize::from(self.buffer.last() == Some(&0xFF));
                        let drop = self.buffer.len() - keep;
                        self.buffer.drain(..drop);
                        return None;
                    }
                }
            }
            if self.buffer[2] != 0x00 {
                // A GAIA3 header always carries version byte 00 here; drop one
                // byte so the search can reach the next marker.
                self.buffer.drain(..1);
                continue;
            }
            let total = 8 + self.buffer[3] as usize;
            if self.buffer.len() < total {
                return None;
            }
            let frame: Vec<u8> = self.buffer.drain(..total).collect();
            return Some(frame);
        }
    }
}

fn find_marker(buffer: &[u8]) -> Option<usize> {
    buffer.windows(2).position(|w| w == [0xFF, 0x03])
}

/// Decode one SPP frame into a [`Frame`] (vendor + command + payload).
pub fn parse_frame(frame: &[u8]) -> Option<Frame> {
    if frame.len() < 8 || frame[0] != 0xFF || frame[1] != 0x03 || frame[2] != 0x00 {
        return None;
    }
    if frame.len() != 8 + frame[3] as usize {
        return None;
    }
    let vendor = u16::from_be_bytes([frame[4], frame[5]]);
    let command = CommandWord::new(u16::from_be_bytes([frame[6], frame[7]]));
    Some(Frame {
        vendor,
        command,
        payload: frame[8..].to_vec(),
        raw: frame.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spp(gaia: &[u8]) -> Vec<u8> {
        let payload_len = gaia.len() - 4;
        let mut out = vec![0xFF, 0x03, 0x00, payload_len as u8];
        out.extend_from_slice(gaia);
        out
    }

    fn gaia(cmd: u16, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::from([0x04, 0x95]);
        out.extend_from_slice(&cmd.to_be_bytes());
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn command_word_bits() {
        let anc_modes = CommandWord::new(0x1A01);
        assert_eq!(anc_modes.packet_type(), PacketType::Command);
        assert_eq!(anc_modes.as_response(), CommandWord::new(0x1B01));
        assert_eq!(CommandWord::new(0x1B01).as_command(), anc_modes);
        assert_eq!(
            CommandWord::new(0x1A85).packet_type(),
            PacketType::Notification
        );
        assert_eq!(CommandWord::new(0x1B84).packet_type(), PacketType::Error);
    }

    #[test]
    fn encode_matches_expected_layout() {
        let frame = encode_frame(0x0495, CommandWord::new(0x1A05), &[]);
        assert_eq!(frame, vec![0xFF, 0x03, 0x00, 0x00, 0x04, 0x95, 0x1A, 0x05]);
        let with_payload = encode_frame(0x0495, CommandWord::new(0x1A04), &[0x01]);
        assert_eq!(
            with_payload,
            vec![0xFF, 0x03, 0x00, 0x01, 0x04, 0x95, 0x1A, 0x04, 0x01]
        );
    }

    #[test]
    fn coalesced_frames_keep_their_tail() {
        let first = spp(&gaia(0x1A05, &[0x00]));
        let second = spp(&gaia(0x1A01, &[0x01, 0x00, 0x02, 0x00, 0x03, 0x01]));
        let mut reader = FrameReader::new();
        let whole = [first.clone(), second.clone()].concat();
        let frames = reader.push(&whole);
        assert_eq!(frames, vec![first, second]);
    }

    #[test]
    fn noise_before_a_frame_is_dropped() {
        let frame = spp(&gaia(0x1A05, &[0x00]));
        let mut noise = b"noise".to_vec();
        noise.extend_from_slice(&frame);
        let mut reader = FrameReader::new();
        assert_eq!(reader.push(&noise), vec![frame]);
    }

    #[test]
    fn marker_split_across_reads_is_preserved() {
        let frame = spp(&gaia(0x1B05, &[0x01]));
        let mut reader = FrameReader::new();
        let mut first = b"noise".to_vec();
        first.push(frame[0]);
        assert!(reader.push(&first).is_empty());
        assert_eq!(reader.push(&frame[1..]), vec![frame]);
    }

    #[test]
    fn never_panics_on_arbitrary_noise() {
        // Deterministic pseudo-random fuzz: noise, valid frames and their
        // fragments must never panic and only yield well-formed frames.
        let mut seed: u64 = 0x2024_1108;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let valid = [
            spp(&gaia(0x1B05, &[0x01])),
            spp(&gaia(0x1B01, &[0x01, 0x02, 0x02, 0x00, 0x03, 0x01])),
        ]
        .concat();

        for _ in 0..300 {
            let mut buffer = Vec::new();
            let chunks = (next() % 12) + 1;
            for _ in 0..chunks {
                match next() % 100 {
                    0..=34 => {
                        let n = (next() % 20) + 1;
                        buffer.extend((0..n).map(|_| (next() & 0xFF) as u8));
                    }
                    35..=79 => buffer.extend_from_slice(&valid),
                    _ => {
                        let start = (next() as usize) % valid.len();
                        let end = start + 1 + (next() as usize) % (valid.len() - start);
                        buffer.extend_from_slice(&valid[start..end]);
                    }
                }
            }

            let mut reader = FrameReader::new();
            let frames = reader.push(&buffer);
            for frame in frames {
                assert_eq!(frame.len(), 8 + frame[3] as usize);
                assert_eq!(&frame[..3], &[0xFF, 0x03, 0x00]);
            }
        }
    }
}
