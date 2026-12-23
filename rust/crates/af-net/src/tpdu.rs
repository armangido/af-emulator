//! Tencent tconnd TPDU framing as used by the TGame client (ROLE 65005 and ZONE 65006).
//!
//! Layout (from the `TPDUBase` / `TPDUExt*` structs in the tconnd metalib that ships inside
//! Tencent's `ProtocalHandler.dll`; magic `TPDU_MAGIC` 0x55, version `TPDU_VERSION` 0x0E):
//!
//! ```text
//! TPDUBase: u8 Magic | u8 Version | u8 Cmd | u8 EncHeadLen | i32 HeadLen | i32 BodyLen
//! Ext by Cmd:
//!   CHGSKEY  (1) i16 Type | i16 Len | EncryptSkey[Len]
//!   AUTH     (3) i32 EncMethod | i32 ServiceID | i32 AuthType | AuthData
//!                AuthType 4 (TCONN_SEC_AUTH_AP): u32 Uin | u32 Len | SigInfo[Len]
//!   IDENT    (4) i32 Len | EncryptIdent[Len]          (TPDUIdentInfo: i32 Pos | char Ident[16])
//!   RELAY    (6) i32 EncMethod | i32 RelayType | i32 OldPos | i32 Len | EncryptIdent[Len]
//!   SYN      (8) u8 Len | EncryptSynInfo[Len]         (TPDUSynInfo: char randstr[16])
//!   SYNACK   (9) u8 Len | EncryptSynInfo[Len]
//! ```
//!
//! What goes where at runtime (server key choice, which command carries data downstream, no
//! sequence prefix on server payloads) follows the Python server, which was verified live.

use crate::crypto::{CryptoError, Mode};

pub const MAGIC: u8 = 0x55;
pub const VERSION: u8 = 0x0E;
pub const BASE_LEN: usize = 12;

pub mod cmd {
    pub const NONE: u8 = 0x00;
    pub const CHGSKEY: u8 = 0x01;
    /// `TPDU_CMD_QUEINFO`; the PH client delivers it like data, used for unsolicited pushes.
    pub const QUEINFO: u8 = 0x02;
    pub const AUTH: u8 = 0x03;
    pub const IDENT: u8 = 0x04;
    pub const PLAIN: u8 = 0x05;
    pub const RELAY: u8 = 0x06;
    pub const STOP: u8 = 0x07;
    pub const SYN: u8 = 0x08;
    pub const SYNACK: u8 = 0x09;
}

/// `TCONN_SEC_AUTH_AP`.
pub const AUTH_TYPE_AP: u32 = 4;

/// Challenge the server puts in SYN (`TGAME_SYN_RAND`).
pub const SYN_RAND: [u8; 16] = *b"LOCAL_SYN_RAND01";

/// Upper bounds for one frame, as in the Python server.
pub const MAX_HEAD_LEN: usize = 0x1_0000;
pub const MAX_FRAME_LEN: usize = 0x40_0000;

#[derive(Debug, thiserror::Error)]
pub enum TpduError {
    #[error("{0}")]
    Bad(String),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
}

pub type Result<T> = std::result::Result<T, TpduError>;

fn bad<T>(m: impl Into<String>) -> Result<T> {
    Err(TpduError::Bad(m.into()))
}

fn be32(b: &[u8], off: usize) -> u32 {
    u32::from_be_bytes(b[off..off + 4].try_into().unwrap())
}

/// A whole TPDU as received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub cmd: u8,
    pub enc_head_len: u8,
    pub head: Vec<u8>,
    pub body: Vec<u8>,
}

impl Frame {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        if raw.len() < BASE_LEN || raw[0] != MAGIC || raw[1] != VERSION {
            return bad("not a TGame TPDU (magic 55 0e)");
        }
        let head_len = be32(raw, 4) as usize;
        let body_len = be32(raw, 8) as usize;
        if !(BASE_LEN..=MAX_HEAD_LEN).contains(&head_len) || head_len + body_len != raw.len() {
            return bad(format!("TPDU head {head_len} + body {body_len} does not match {} bytes", raw.len()));
        }
        Ok(Self { cmd: raw[2], enc_head_len: raw[3], head: raw[BASE_LEN..head_len].to_vec(), body: raw[head_len..].to_vec() })
    }

    /// Serialize with `HeadLen = 12 + ext.len()` and `BodyLen = body.len()`.
    pub fn build(cmd: u8, enc_head_len: u8, ext: &[u8], body: &[u8]) -> Vec<u8> {
        let head_len = BASE_LEN + ext.len();
        let mut out = Vec::with_capacity(head_len + body.len());
        out.extend_from_slice(&[MAGIC, VERSION, cmd, enc_head_len]);
        out.extend_from_slice(&(head_len as u32).to_be_bytes());
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(ext);
        out.extend_from_slice(body);
        out
    }
}

/// Split a TCP byte stream into whole TPDUs; returns the frames and leaves the tail in `buf`.
pub fn split_stream(buf: &mut Vec<u8>) -> Result<Vec<Vec<u8>>> {
    let mut frames = Vec::new();
    let mut off = 0;
    while buf.len() - off >= BASE_LEN {
        if buf[off] != MAGIC || buf[off + 1] != VERSION {
            return bad(format!("TPDU stream out of sync at +{off:#x}"));
        }
        let head_len = be32(buf, off + 4) as usize;
        let body_len = be32(buf, off + 8) as usize;
        if !(BASE_LEN..=MAX_HEAD_LEN).contains(&head_len) {
            return bad(format!("TPDU HeadLen {head_len} out of range"));
        }
        let total = head_len.saturating_add(body_len);
        if total > MAX_FRAME_LEN {
            return bad(format!("TPDU frame of {total} bytes is too large"));
        }
        if buf.len() - off < total {
            break;
        }
        frames.push(buf[off..off + total].to_vec());
        off += total;
    }
    buf.drain(..off);
    Ok(frames)
}

/// `AUTH` with `AuthType = AP`: the ticket that APAccount issued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApAuth {
    pub enc_method: u32,
    pub service_id: u32,
    pub uin: u32,
    pub ticket: Vec<u8>,
}

pub const TICKET_LEN: usize = 16;

pub fn parse_ap_auth(f: &Frame) -> Result<ApAuth> {
    if f.cmd != cmd::AUTH || f.head.len() < 20 {
        return bad("not a TPDU AUTH frame");
    }
    let h = &f.head;
    let (enc_method, service_id, auth_type, uin, len) = (be32(h, 0), be32(h, 4), be32(h, 8), be32(h, 12), be32(h, 16) as usize);
    if auth_type != AUTH_TYPE_AP {
        return bad(format!("AuthType {auth_type} is not AP (4)"));
    }
    let Some(ticket) = h.get(20..20 + len) else {
        return bad("AUTH SigInfo truncated");
    };
    if len != TICKET_LEN || uin == 0 || !ticket.iter().all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(c)) {
        return bad("AUTH ticket is not 16 upper-case hex characters for a non-zero UIN");
    }
    Ok(ApAuth { enc_method, service_id, uin, ticket: ticket.to_vec() })
}

/// Server SYN: `u8 Len | E(randstr)`, no body (the client's first receive has no body buffer).
pub fn build_syn(mode: Mode, key: &[u8; 16]) -> Vec<u8> {
    let enc = mode.encrypt(key, &SYN_RAND);
    let mut ext = vec![enc.len() as u8];
    ext.extend_from_slice(&enc);
    Frame::build(cmd::SYN, 0, &ext, &[])
}

/// Check the client's SYNACK echoes our challenge.
pub fn check_synack(f: &Frame, mode: Mode, key: &[u8; 16]) -> Result<()> {
    if f.cmd != cmd::SYNACK || f.head.is_empty() {
        return bad("not a SYNACK frame");
    }
    let n = usize::from(f.head[0]);
    let Some(enc) = f.head.get(1..1 + n) else {
        return bad("SYNACK EncryptSynInfo truncated");
    };
    if mode.decrypt(key, enc)? != SYN_RAND {
        return bad("SYNACK does not echo the SYN challenge");
    }
    Ok(())
}

/// CHGSKEY: `i16 Type = 0 | i16 Len | E_old(new_key)`.
pub fn build_chgskey(mode: Mode, old_key: &[u8; 16], new_key: &[u8; 16]) -> Vec<u8> {
    let enc = mode.encrypt(old_key, new_key);
    let mut ext = vec![0, 0];
    ext.extend_from_slice(&(enc.len() as u16).to_be_bytes());
    ext.extend_from_slice(&enc);
    Frame::build(cmd::CHGSKEY, 0, &ext, &[])
}

/// IDENT: `i32 Len | E(TPDUIdentInfo)` — replays the client's own 20-byte identity on resume.
pub fn build_ident(mode: Mode, key: &[u8; 16], ident: &[u8; 20]) -> Vec<u8> {
    let enc = mode.encrypt(key, ident);
    let mut ext = (enc.len() as u32).to_be_bytes().to_vec();
    ext.extend_from_slice(&enc);
    Frame::build(cmd::IDENT, 0, &ext, &[])
}

/// Downstream data: `cmd 00` for responses, `cmd 02` for unsolicited notifications.
pub fn build_data(cmd_byte: u8, mode: Mode, key: &[u8; 16], app: &[u8]) -> Vec<u8> {
    Frame::build(cmd_byte, 0, &[], &mode.encrypt(key, app))
}

/// Decrypt an upstream data frame body.
pub fn open_data(f: &Frame, mode: Mode, key: &[u8; 16]) -> Result<Vec<u8>> {
    if f.body.is_empty() {
        return Ok(Vec::new());
    }
    Ok(mode.decrypt(key, &f.body)?)
}

/// RELAY (reconnect) as sent by TGame after a restart within the session lifetime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relay {
    pub enc_method: u32,
    pub relay_type: u32,
    pub uin: u32,
    pub client_seq: u32,
    pub ident: [u8; 20],
}

/// Authenticate a RELAY frame against one candidate transport key. The encrypted header
/// begins with the UIN followed by the client's `TPDUIdentInfo`; the body begins with its
/// sequence number (`parse_cmd06_resume` in the Python server).
pub fn parse_relay(f: &Frame, key: &[u8; 16]) -> Result<Relay> {
    if f.cmd != cmd::RELAY || f.head.len() < 16 {
        return bad("not a TPDU RELAY frame");
    }
    let h = &f.head;
    let (enc_method, relay_type, len) = (be32(h, 0), be32(h, 4), be32(h, 12) as usize);
    let mode = Mode::from_wire(enc_method).ok_or_else(|| TpduError::Bad(format!("RELAY EncMethod {enc_method}")))?;
    if mode != Mode::Mode3 || len == 0 || len % 16 != 0 || 16 + len != h.len() || f.body.is_empty() {
        return bad("RELAY lengths do not describe a mode-3 frame");
    }
    let head = mode.decrypt(key, &h[16..])?;
    let body = mode.decrypt(key, &f.body)?;
    if head.len() < 24 || body.len() < 4 {
        return bad("RELAY plaintext too short");
    }
    let uin = be32(&head, 0);
    if uin == 0 {
        return bad("RELAY carries UIN 0");
    }
    Ok(Relay { enc_method, relay_type, uin, client_seq: be32(&body, 0), ident: head[4..24].try_into().unwrap() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::mode3_encrypt;

    const K: [u8; 16] = *b"Kkkkkkkkkkkkkkkk";

    #[test]
    fn syn_layout_matches_python_v42() {
        let syn = build_syn(Mode::Mode3, &K);
        // 55 0e 08 00 | head_len 13+32 | body 0 | len 32 | cipher
        assert_eq!(&syn[..4], &[0x55, 0x0e, 0x08, 0x00]);
        assert_eq!(be32(&syn, 4), 45);
        assert_eq!(be32(&syn, 8), 0);
        assert_eq!(syn[12], 32);
        assert_eq!(syn.len(), 45);
    }

    #[test]
    fn chgskey_and_ident_layouts() {
        let c = build_chgskey(Mode::Mode3, &K, b"LOCAL_GAME_KEY01");
        assert_eq!(c.len(), 48);
        assert_eq!(be32(&c, 4), 48);
        assert_eq!(&c[12..16], &[0, 0, 0, 32]);
        let i = build_ident(Mode::Mode3, &K, &[7u8; 20]);
        assert_eq!(be32(&i, 4) as usize, i.len());
        assert_eq!(be32(&i, 12), 32);
    }

    #[test]
    fn synack_roundtrip_both_modes() {
        for mode in [Mode::Mode3, Mode::Mode4] {
            let enc = mode.encrypt(&K, &SYN_RAND);
            let mut ext = vec![enc.len() as u8];
            ext.extend(enc);
            let f = Frame::parse(&Frame::build(cmd::SYNACK, 0, &ext, &[])).unwrap();
            check_synack(&f, mode, &K).unwrap();
            assert!(check_synack(&f, mode, b"0000000000000000").is_err());
        }
    }

    #[test]
    fn ap_auth_parse() {
        let mut ext = Vec::new();
        for v in [3u32, 0, 4, 10002, 16] {
            ext.extend(v.to_be_bytes());
        }
        ext.extend_from_slice(b"00FF00FF00FF00FF");
        let f = Frame::parse(&Frame::build(cmd::AUTH, 4, &ext, &[])).unwrap();
        let a = parse_ap_auth(&f).unwrap();
        assert_eq!((a.uin, a.enc_method), (10002, 3));
        let mut lower = ext.clone();
        let n = lower.len();
        lower[n - 1] = b'f';
        assert!(parse_ap_auth(&Frame::parse(&Frame::build(cmd::AUTH, 4, &lower, &[])).unwrap()).is_err());
    }

    #[test]
    fn stream_split_handles_partial_frames() {
        let a = build_data(cmd::NONE, Mode::Mode3, &K, b"abc");
        let b = build_syn(Mode::Mode3, &K);
        let mut buf = a.clone();
        buf.extend_from_slice(&b[..20]);
        let got = split_stream(&mut buf).unwrap();
        assert_eq!(got, vec![a]);
        assert_eq!(buf.len(), 20);
        buf.extend_from_slice(&b[20..]);
        assert_eq!(split_stream(&mut buf).unwrap(), vec![b]);
        assert!(buf.is_empty());
        let mut junk = vec![0u8; 12];
        assert!(split_stream(&mut junk).is_err());
    }

    #[test]
    fn relay_parse() {
        let mut hp = 10003u32.to_be_bytes().to_vec();
        hp.extend_from_slice(&[9u8; 20]);
        let he = mode3_encrypt(&K, &hp);
        let be = mode3_encrypt(&K, &77u32.to_be_bytes());
        let mut ext = Vec::new();
        for v in [3u32, 1, 0, he.len() as u32] {
            ext.extend(v.to_be_bytes());
        }
        ext.extend(he);
        let f = Frame::parse(&Frame::build(cmd::RELAY, 0, &ext, &be)).unwrap();
        let r = parse_relay(&f, &K).unwrap();
        assert_eq!((r.uin, r.client_seq, r.ident), (10003, 77, [9u8; 20]));
        assert!(parse_relay(&f, b"0000000000000000").is_err());
    }
}
