//! Zone application frames (the decrypted payload inside the TGame TCP transport).
//!
//! Client -> server: `u32 seq | u16 magic | u16 cmd | u16 head_len | u16 body_len | body`.
//! Server -> client: the same header without the leading sequence number.
//! Source: `_v48_parse_app` / `_v62_build_server_app` in the Python server (live-verified).

use crate::{Reader, Result, TdrError, Writer};

/// `TGAME_ZN_MAGIC`: TDR package magic used on the zone connection.
pub const ZONE_MAGIC: u16 = 0x3243;

/// `PROTO_MAGIC_C2GEO`: magic of the zone-list (GEO) protocol, `proto_c2geo.tdr`.
pub const GEO_MAGIC: u16 = 0x8202;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppFrame {
    pub magic: u16,
    pub cmd: u16,
    pub body: Vec<u8>,
}

/// A request read from the client, with its 4-byte application sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientFrame {
    pub seq: u32,
    pub frame: AppFrame,
}

impl AppFrame {
    pub fn zone(cmd: u16, body: Vec<u8>) -> Self {
        Self { magic: ZONE_MAGIC, cmd, body }
    }

    pub fn geo(cmd: u16, body: Vec<u8>) -> Self {
        Self { magic: GEO_MAGIC, cmd, body }
    }

    /// Server -> client encoding.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let len = u16::try_from(self.body.len()).map_err(|_| TdrError::Invalid {
            field: "body_len",
            detail: format!("{} bytes exceeds u16", self.body.len()),
        })?;
        let mut w = Writer::with_capacity(8 + self.body.len());
        w.u16(self.magic).u16(self.cmd).u16(8).u16(len).bytes(&self.body);
        Ok(w.into_bytes())
    }

    /// Parse a server -> client frame (used by tests and tooling).
    pub fn decode(raw: &[u8]) -> Result<Self> {
        let mut r = Reader::new(raw);
        let (magic, cmd, head_len, body_len) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?);
        parse_tail(&mut r, magic, cmd, head_len, body_len)
    }
}

impl ClientFrame {
    pub fn decode(raw: &[u8]) -> Result<Self> {
        let mut r = Reader::new(raw);
        let seq = r.u32()?;
        let (magic, cmd, head_len, body_len) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?);
        Ok(Self { seq, frame: parse_tail(&mut r, magic, cmd, head_len, body_len)? })
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut out = self.seq.to_be_bytes().to_vec();
        out.extend(self.frame.encode()?);
        Ok(out)
    }
}

fn parse_tail(r: &mut Reader<'_>, magic: u16, cmd: u16, head_len: u16, body_len: u16) -> Result<AppFrame> {
    if head_len < 8 {
        return Err(TdrError::Invalid { field: "head_len", detail: format!("{head_len} < 8") });
    }
    r.bytes(usize::from(head_len) - 8)?; // tolerate extended headers like the Python parser
    let body = r.bytes(usize::from(body_len))?.to_vec();
    Ok(AppFrame { magic, cmd, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_frame_layout() {
        let f = AppFrame::zone(0xA009, vec![0x81, 0x00]);
        assert_eq!(f.encode().unwrap(), [0x32, 0x43, 0xA0, 0x09, 0, 8, 0, 2, 0x81, 0x00]);
        assert_eq!(AppFrame::decode(&f.encode().unwrap()).unwrap(), f);
    }

    #[test]
    fn client_frame_has_sequence_prefix() {
        let c = ClientFrame { seq: 7, frame: AppFrame::zone(0xA008, vec![1, 2, 3]) };
        let raw = c.encode().unwrap();
        assert_eq!(&raw[..4], &[0, 0, 0, 7]);
        assert_eq!(ClientFrame::decode(&raw).unwrap(), c);
    }
}
