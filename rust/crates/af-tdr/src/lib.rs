//! Tencent TDR wire codec used by the Assault Fire PH zone protocol.
//!
//! Wire rules (live-verified by the Python server, see `server/assaultfire_server_v143b.py`):
//! * every scalar is big-endian;
//! * a `string[N]` is a `u32` byte length that includes the trailing NUL, then the bytes;
//! * a refer-counted array sends only `count` elements, never the full capacity.
//!
//! The [`metalib`] module reads the compiled `proto_c2zn.tdr` shipped with the game so that
//! every message layout in `af-proto` can be checked against the client's own metadata.

pub mod frame;
pub mod metalib;

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TdrError {
    #[error("truncated TDR body: need {need} bytes at offset {at}, have {have}")]
    Truncated { at: usize, need: usize, have: usize },
    #[error("TDR string length {len} outside 1..={cap}")]
    BadStringLength { len: u32, cap: usize },
    #[error("TDR string is missing its trailing NUL")]
    MissingNul,
    #[error("TDR string contains an embedded NUL")]
    EmbeddedNul,
    #[error("array {field} count {count} exceeds capacity {cap}")]
    ArrayTooLong { field: &'static str, count: usize, cap: usize },
    #[error("{0} trailing bytes after TDR body")]
    Trailing(usize),
    #[error("invalid value for {field}: {detail}")]
    Invalid { field: &'static str, detail: String },
}

pub type Result<T> = std::result::Result<T, TdrError>;

/// Big-endian TDR writer.
#[derive(Debug, Default, Clone)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_capacity(n: usize) -> Self {
        Self { buf: Vec::with_capacity(n) }
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
    pub fn len(&self) -> usize {
        self.buf.len()
    }
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.buf.push(v);
        self
    }
    pub fn i8(&mut self, v: i8) -> &mut Self {
        self.u8(v as u8)
    }
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.buf.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn i16(&mut self, v: i16) -> &mut Self {
        self.buf.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn i32(&mut self, v: i32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn i64(&mut self, v: i64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(v);
        self
    }
    /// `string[cap]`: u32 length including NUL, bytes, NUL. Text is Latin-1 (PH client).
    pub fn string(&mut self, s: &str, cap: usize) -> Result<&mut Self> {
        let raw = latin1_encode(s)?;
        if raw.contains(&0) {
            return Err(TdrError::EmbeddedNul);
        }
        if raw.len() + 1 > cap {
            return Err(TdrError::BadStringLength { len: raw.len() as u32 + 1, cap });
        }
        self.u32(raw.len() as u32 + 1);
        self.buf.extend_from_slice(&raw);
        self.buf.push(0);
        Ok(self)
    }
}

/// Big-endian TDR reader over one message body.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    buf: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, at: 0 }
    }
    pub fn position(&self) -> usize {
        self.at
    }
    pub fn remaining(&self) -> usize {
        self.buf.len() - self.at
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.remaining() < n {
            return Err(TdrError::Truncated { at: self.at, need: n, have: self.remaining() });
        }
        let s = &self.buf[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut a = [0u8; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.arr()?))
    }
    pub fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_be_bytes(self.arr()?))
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.arr()?))
    }
    pub fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.arr()?))
    }
    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_be_bytes(self.arr()?))
    }
    pub fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_be_bytes(self.arr()?))
    }
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        self.take(n)
    }
    pub fn string(&mut self, cap: usize) -> Result<String> {
        let len = self.u32()?;
        if len == 0 || len as usize > cap {
            return Err(TdrError::BadStringLength { len, cap });
        }
        let raw = self.take(len as usize)?;
        let (body, nul) = raw.split_at(raw.len() - 1);
        if nul != [0] {
            return Err(TdrError::MissingNul);
        }
        if body.contains(&0) {
            return Err(TdrError::EmbeddedNul);
        }
        Ok(body.iter().map(|&b| b as char).collect())
    }
    /// Refer-count guard: rejects counts above the compiled capacity.
    pub fn count(&self, field: &'static str, count: usize, cap: usize) -> Result<usize> {
        if count > cap {
            return Err(TdrError::ArrayTooLong { field, count, cap });
        }
        Ok(count)
    }
    pub fn finish(&self) -> Result<()> {
        match self.remaining() {
            0 => Ok(()),
            n => Err(TdrError::Trailing(n)),
        }
    }
}

fn latin1_encode(s: &str) -> Result<Vec<u8>> {
    s.chars()
        .map(|c| {
            u8::try_from(u32::from(c)).map_err(|_| TdrError::Invalid {
                field: "string",
                detail: format!("character {c:?} is not Latin-1"),
            })
        })
        .collect()
}

/// TDR `datetime` scalar (8 bytes). The PH layout is the native x86 struct
/// `{i16 year, u8 month, u8 day, i16 hour, u8 minute, u8 second}` byte-reversed as a whole,
/// which is how the Python server encodes Consumer List rows (live-verified, issue #42).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TdrDateTime {
    pub year: i16,
    pub month: u8,
    pub day: u8,
    pub hour: i16,
    pub minute: u8,
    pub second: u8,
}

impl TdrDateTime {
    pub fn to_wire(self) -> [u8; 8] {
        let mut host = [0u8; 8];
        host[0..2].copy_from_slice(&self.year.to_le_bytes());
        host[2] = self.month;
        host[3] = self.day;
        host[4..6].copy_from_slice(&self.hour.to_le_bytes());
        host[6] = self.minute;
        host[7] = self.second;
        host.reverse();
        host
    }
    pub fn from_wire(mut raw: [u8; 8]) -> Self {
        raw.reverse();
        Self {
            year: i16::from_le_bytes([raw[0], raw[1]]),
            month: raw[2],
            day: raw[3],
            hour: i16::from_le_bytes([raw[4], raw[5]]),
            minute: raw[6],
            second: raw[7],
        }
    }
    /// Civil UTC time for a Unix timestamp (no external time-zone database).
    pub fn from_unix_utc(ts: i64) -> Self {
        let days = ts.div_euclid(86_400);
        let secs = ts.rem_euclid(86_400);
        // Howard Hinnant's civil-from-days.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if m <= 2 { y + 1 } else { y };
        Self {
            year: y as i16,
            month: m as u8,
            day: d as u8,
            hour: (secs / 3600) as i16,
            minute: ((secs % 3600) / 60) as u8,
            second: (secs % 60) as u8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_roundtrip_counts_nul() {
        let mut w = Writer::new();
        w.string("abc", 32).unwrap();
        assert_eq!(w.clone().into_bytes(), b"\x00\x00\x00\x04abc\x00");
        let bytes = w.into_bytes();
        let mut r = Reader::new(&bytes);
        assert_eq!(r.string(32).unwrap(), "abc");
        r.finish().unwrap();
    }

    #[test]
    fn empty_string_is_single_nul() {
        let mut w = Writer::new();
        w.string("", 32).unwrap();
        assert_eq!(w.into_bytes(), b"\x00\x00\x00\x01\x00");
    }

    #[test]
    fn string_capacity_includes_nul() {
        let mut w = Writer::new();
        assert!(w.string(&"x".repeat(32), 32).is_err());
        assert!(w.string(&"x".repeat(31), 32).is_ok());
    }

    #[test]
    fn reader_rejects_trailing_and_truncation() {
        let mut r = Reader::new(&[0, 1, 2]);
        assert_eq!(r.u16().unwrap(), 1);
        assert_eq!(r.finish(), Err(TdrError::Trailing(1)));
        assert!(matches!(r.u16(), Err(TdrError::Truncated { .. })));
    }

    #[test]
    fn datetime_matches_python_layout() {
        // Python: struct.pack("<hBBhBB", 2026, 12, 23, 1, 2, 3)[::-1]
        let dt = TdrDateTime { year: 2026, month: 12, day: 23, hour: 1, minute: 2, second: 3 };
        let host = [0xEA, 0x07, 12, 23, 1, 0, 2, 3];
        let mut expected = host;
        expected.reverse();
        assert_eq!(dt.to_wire(), expected);
        assert_eq!(TdrDateTime::from_wire(dt.to_wire()), dt);
    }

    #[test]
    fn civil_from_unix() {
        // 2026-12-23T00:51:22Z
        let dt = TdrDateTime::from_unix_utc(1_797_987_082);
        assert_eq!((dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second), (2026, 12, 23, 0, 51, 22));
    }
}
