//! A recorded SDK conversation: every frame in both directions, with timing.
//! Written by `promitrgb-dump`, read by replay tests.

use serde::{Deserialize, Serialize};

use orgb_proto::{Frame, PacketId};

/// Which way a frame travelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    ClientToServer,
    ServerToClient,
}

/// One recorded frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedFrame {
    /// Milliseconds since the capture started.
    pub t_ms: u64,
    pub dir: Direction,
    pub dev_id: u32,
    pub id: u32,
    /// Payload as lowercase hex.
    pub payload: String,
    /// Human-readable decode, for people reading the file. Ignored when loading.
    #[serde(default, skip_deserializing)]
    pub note: String,
}

impl CapturedFrame {
    pub fn new(t_ms: u64, dir: Direction, frame: &Frame, note: String) -> Self {
        Self {
            t_ms,
            dir,
            dev_id: frame.header.dev_id,
            id: frame.header.id.as_u32(),
            payload: to_hex(&frame.payload),
            note,
        }
    }

    pub fn to_frame(&self) -> Frame {
        Frame::new(
            self.dev_id,
            PacketId::from_u32(self.id),
            from_hex(&self.payload),
        )
    }
}

/// A whole capture file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capture {
    pub format: u32,
    /// Free text: what was recorded, against which server.
    pub description: String,
    pub frames: Vec<CapturedFrame>,
}

impl Capture {
    pub const FORMAT: u32 = 1;

    pub fn load(json: &str) -> serde_json::Result<Self> {
        serde_json::from_str(json)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("capture serialises")
    }
}

pub fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn from_hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex payload"))
        .collect()
}
