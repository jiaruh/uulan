//! Wire constants. Keep in sync with host/Sources/UulanMac/Proto.swift and PROTOCOL.md.

pub const VERSION: u16 = 2;
pub const MAGIC: u16 = 0x4C53;
pub const MAX_PAYLOAD: usize = 1376;

// TCP
pub const T_HELLO: u8 = 0x01;
pub const T_HELLO_ACK: u8 = 0x02;
pub const T_KEY: u8 = 0x03;
pub const T_MOUSE_BUTTON: u8 = 0x04;
pub const T_SCROLL: u8 = 0x05;
pub const T_REQUEST_KEYFRAME: u8 = 0x06;
pub const T_CURSOR_SHAPE: u8 = 0x07;
pub const T_CURSOR_SET: u8 = 0x08;
pub const T_RELEASE_ALL: u8 = 0x09;
pub const T_CLIPBOARD: u8 = 0x0A;
/// Host -> client before closing: u8 reason.
pub const T_BYE: u8 = 0x0B;
/// Host -> client: adaptive stream targets (12 B LE).
pub const T_STREAM_TARGETS: u8 = 0x0C;
/// Client -> host: u8 1 = window visible, 0 = minimized (host drops to a low frame rate).
pub const T_VISIBILITY: u8 = 0x0D;
/// Client -> host: u16 w, u16 h = video area of the window in physical pixels.
pub const T_VIEWPORT: u8 = 0x0E;
/// Host -> client: u16 w, u16 h, u32 first frame id at that size.
pub const T_STREAM_SIZE: u8 = 0x0F;
/// Client -> host: u8 1 = privacy screen on, 0 = off. Host -> client: u8 PRIVACY_* after each
/// change (and when the host turns it off itself).
pub const T_PRIVACY: u8 = 0x20;
pub const PRIVACY_OFF: u8 = 0;
pub const PRIVACY_ON: u8 = 1;
pub const PRIVACY_UNSUPPORTED: u8 = 2;
/// Client -> host: please send the files on your clipboard over the file connection.
pub const T_FILE_PULL: u8 = 0x21;
pub const BYE_REPLACED: u8 = 1;
pub const BYE_CLOSED_ON_HOST: u8 = 2;

// Hello flags / granted flags
pub const F_CURSOR_IN_VIDEO: u8 = 1 << 0;
pub const F_AUDIO: u8 = 1 << 1;
pub const F_CLIPBOARD: u8 = 1 << 2;
pub const F_TELEMETRY: u8 = 1 << 3;

// Telemetry / StreamTargets schema & flag bits
/// 2 = schema 1 + u32 pkts_expected_big, u32 pkts_missing_big (frames > BIG_FRAME_PKTS fragments).
pub const TELEMETRY_SCHEMA: u8 = 2;
pub const BIG_FRAME_PKTS: u16 = 48;
pub const STREAM_TARGETS_SCHEMA: u8 = 1;
pub const TELEM_F_CLOCK_VALID: u8 = 1 << 0;
pub const TELEM_F_VSYNC: u8 = 1 << 1;
pub const TELEM_F_TEARING: u8 = 1 << 2;

// File connection: a second TCP connection to the control port whose first message is
// FILE_HELLO (u32 session token) instead of T_HELLO. Same framing; both directions carry
// batches independently. See PROTOCOL.md.
pub const FILE_HELLO: u8 = 0x40;
/// u32 batch id, u32 file count, u64 total bytes, str8 label (the first item's name).
pub const FILE_BATCH: u8 = 0x41;
/// u8 kind (0 file, 1 directory), u64 size, u16 len + UTF-8 relative path ('/'-separated).
pub const FILE_BEGIN: u8 = 0x42;
/// Raw bytes of the open file, at most FILE_CHUNK.
pub const FILE_DATA: u8 = 0x43;
/// The open file is complete.
pub const FILE_END: u8 = 0x44;
/// u32 batch id, u8 status (FILE_END_*), then optionally str16 why (status 1: what went wrong).
pub const FILE_BATCH_END: u8 = 0x45;
/// Receiver -> sender: u32 batch id, stop sending it; then optionally u8 reason (FILE_CANCEL_*)
/// and str16 why (reason 0: what went wrong). Old senders read only the batch id.
pub const FILE_CANCEL: u8 = 0x46;
/// UTF-8 text to show the person on the other side (e.g. "nothing copied").
pub const FILE_NOTICE: u8 = 0x47;
pub const FILE_CHUNK: usize = 256 * 1024;

// UDP
pub const U_VIDEO: u8 = 0x10;
pub const U_HELLO: u8 = 0x11;
pub const U_MOUSE_MOVE: u8 = 0x12;
pub const U_NACK: u8 = 0x13;
pub const U_PING: u8 = 0x14;
pub const U_PONG: u8 = 0x15;
pub const U_HEARTBEAT: u8 = 0x16;
pub const U_MOUSE_REL: u8 = 0x17;
pub const U_AUDIO: u8 = 0x18;
pub const U_TELEMETRY: u8 = 0x19;

// LAN discovery (UDP, control port + 2)
pub const D_REQUEST: u8 = 0x30;
pub const D_REPLY: u8 = 0x31;
pub const DEFAULT_PORT: u16 = 47800;

/// Host OS, appended after the host name in HelloAck and after the link trailer in discovery
/// replies (absent = macOS, from hosts that predate it).
pub const OS_MAC: u8 = 0;
pub const OS_WINDOWS: u8 = 1;

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn with_capacity(n: usize) -> Self {
        Writer(Vec::with_capacity(n))
    }
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn i16(&mut self, v: i16) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    /// u8 length + UTF-8 (truncated to 255 bytes on a char boundary).
    pub fn str8(&mut self, s: &str) -> &mut Self {
        let mut n = s.len().min(255);
        while !s.is_char_boundary(n) {
            n -= 1;
        }
        self.u8(n as u8).bytes(&s.as_bytes()[..n])
    }
    /// u16 length + UTF-8 (truncated to 65535 bytes on a char boundary).
    pub fn str16(&mut self, s: &str) -> &mut Self {
        let mut n = s.len().min(u16::MAX as usize);
        while !s.is_char_boundary(n) {
            n -= 1;
        }
        self.u16(n as u16).bytes(&s.as_bytes()[..n])
    }
    pub fn udp_header(&mut self, ty: u8, flags: u8, token: u32) -> &mut Self {
        self.u16(MAGIC).u8(ty).u8(flags).u32(token)
    }
}

pub struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Reader { b, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.pos + n > self.b.len() {
            return None;
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Some(s)
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    pub fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|s| u16::from_le_bytes([s[0], s[1]]))
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|s| u32::from_le_bytes(s.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Option<u64> {
        self.take(8).map(|s| u64::from_le_bytes(s.try_into().unwrap()))
    }
    pub fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        self.take(n)
    }
    /// u8 length + UTF-8.
    pub fn str8(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        Some(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    /// u16 length + UTF-8.
    pub fn str16(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        Some(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    pub fn rest(&mut self) -> &'a [u8] {
        let s = &self.b[self.pos..];
        self.pos = self.b.len();
        s
    }
}

/// A display of the host, as advertised in discovery replies and HelloAck.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    pub id: u32,
    pub width: u16,
    pub height: u16,
    pub main: bool,
    pub name: String,
}

pub fn write_displays(w: &mut Writer, displays: &[DisplayInfo]) {
    w.u8(displays.len().min(255) as u8);
    for d in displays.iter().take(255) {
        w.u32(d.id).u16(d.width).u16(d.height).u8(d.main as u8).str8(&d.name);
    }
}

pub fn read_displays(r: &mut Reader) -> Option<Vec<DisplayInfo>> {
    let n = r.u8()?;
    let mut v = Vec::with_capacity(n as usize);
    for _ in 0..n {
        v.push(DisplayInfo { id: r.u32()?, width: r.u16()?, height: r.u16()?, main: r.u8()? != 0, name: r.str8()? });
    }
    Some(v)
}
