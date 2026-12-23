//! TCLS ROLE query (port 65005, `client.exe` / `CPlayerInfoQuerier` via `tacc_2_1.dll`).
//!
//! The launcher asks the account server which game servers hold roles for this UIN. It uses
//! the old 9-byte TPDU base (`TPDUBase_Old`, version 0x0C) with QQ-unified authentication:
//!
//! ```text
//! TPDUBase_Old: u8 Magic | u8 Version | u8 Cmd | u8 HeadLen | u8 EncHeadLen | i32 BodyLen
//! AUTH ext:     i32 EncMethod | i32 ServiceID | i32 AuthType | u32 Uin | u8 Len | SigInfo[Len]
//! SigInfo:      TQQUnifiedSig { i16 Version | u32 Time | i16 EncLen | QQTEA(TQQUnifiedEncrySig) }
//! EncrySig:     ... SessionKey[16] at +30 ...
//! body:         mode3(SessionKey, u32 seq || TACCCliPkg request)
//! ```
//!
//! The reply is a `PLAIN` (cmd 05) TPDU whose body is an unencrypted `TACCCliPkg` carrying
//! `TACC_CMD_RSP` with one `PrivateInfo` for our DIR leaf. Struct layouts come from the tacc
//! metalib embedded in `tacc_2_1.dll`; the runtime choices (plain body, no sequence prefix,
//! `PrivateData = u32 LastActiveTime || i16 rolecount`) come from the Python server.

use crate::crypto::{self, Mode};

/// QQ TEA key the launcher uses for its locally built unified signature.
pub const BOOTSTRAP_TEA_KEY: [u8; 16] = *b"aaaaaaaaaaaaaaaa";
pub const OLD_VERSION: u8 = 0x0C;
pub const TACC_MAGIC: u16 = 0x00c8;
pub const TACC_CMD_RSP: u16 = 2;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct RoleError(pub String);

/// What the server needs from the launcher's AUTH frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleAuth {
    pub mode: u32,
    pub uin: u32,
    pub session_key: [u8; 16],
    pub seq: u32,
}

/// True when `data` starts like an old-format TCLS TPDU (`?? 0c 03`).
pub fn looks_like_tcls(data: &[u8]) -> bool {
    data.len() >= 3 && data[1] == OLD_VERSION && data[2] == 0x03
}

/// Length of one old-format frame if `data` holds it entirely.
pub fn frame_len(data: &[u8]) -> Option<usize> {
    if data.len() < 9 {
        return None;
    }
    let total = usize::from(data[3]) + u32::from_be_bytes(data[5..9].try_into().unwrap()) as usize;
    (data.len() >= total).then_some(total)
}

pub fn parse_auth(data: &[u8]) -> Result<RoleAuth, RoleError> {
    let err = |m: &str| RoleError(m.to_string());
    if data.len() < 34 || !looks_like_tcls(data) {
        return Err(err("not a TCLS ROLE AUTH frame"));
    }
    let be32 = |o: usize| u32::from_be_bytes(data[o..o + 4].try_into().unwrap());
    let mode = be32(9);
    let uin = be32(21);
    let auth_len = usize::from(data[25]);
    let auth = data.get(26..26 + auth_len).ok_or_else(|| err("SigInfo truncated"))?;
    if auth.len() < 8 {
        return Err(err("TQQUnifiedSig too short"));
    }
    let enc_len = usize::from(u16::from_be_bytes([auth[6], auth[7]]));
    let enc = auth.get(8..8 + enc_len).ok_or_else(|| err("EncryptSignData truncated"))?;
    let sig = crypto::qqtea_decrypt(enc, &BOOTSTRAP_TEA_KEY).map_err(|e| RoleError(format!("unified signature: {e}")))?;
    if sig.len() < 46 {
        return Err(err("TQQUnifiedEncrySig too short"));
    }
    let session_key: [u8; 16] = sig[30..46].try_into().unwrap();
    let head_len = usize::from(data[3]);
    let body_len = be32(5) as usize;
    let body = data.get(head_len..head_len + body_len).ok_or_else(|| err("body truncated"))?;
    if mode != 3 {
        return Err(RoleError(format!("EncMethod {mode} is not mode 3")));
    }
    let plain = Mode::Mode3.decrypt(&session_key, body).map_err(|e| RoleError(format!("body: {e}")))?;
    if plain.len() < 4 {
        return Err(err("body has no sequence number"));
    }
    Ok(RoleAuth { mode, uin, session_key, seq: u32::from_be_bytes(plain[..4].try_into().unwrap()) })
}

/// `TACCCliPkg` with `TaccRsp { Errno = 0, RspInfoSucc { Uin, HasMorePkg = 0, PublicInfo {
/// UpdateTime, len 0 }, PrivateInfoCount = 1, PrivateInfo { UpdateTime, ServerID, len 6,
/// u32 LastActiveTime = 0 || i16 rolecount = 1 } } }`.
pub fn tacc_response(uin: u32, server_id: u32, now: u32) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&0u16.to_be_bytes()); // Errno
    body.extend_from_slice(&uin.to_be_bytes());
    body.push(0); // HasMorePkg
    body.extend_from_slice(&now.to_be_bytes()); // PublicInfo.UpdateTime
    body.extend_from_slice(&0i16.to_be_bytes()); // PublicDataLen
    body.extend_from_slice(&1i16.to_be_bytes()); // PrivateInfoCount
    body.extend_from_slice(&now.to_be_bytes());
    body.extend_from_slice(&server_id.to_be_bytes());
    body.extend_from_slice(&6i16.to_be_bytes());
    body.extend_from_slice(&0u32.to_be_bytes()); // LastActiveTime
    body.extend_from_slice(&1i16.to_be_bytes()); // rolecount
    let mut pkg = Vec::with_capacity(14 + body.len());
    pkg.extend_from_slice(&((14 + body.len()) as u32).to_be_bytes());
    pkg.extend_from_slice(&TACC_MAGIC.to_be_bytes());
    pkg.extend_from_slice(&2u16.to_be_bytes()); // Version (the client sends 2)
    pkg.extend_from_slice(&TACC_CMD_RSP.to_be_bytes());
    pkg.extend_from_slice(&0u32.to_be_bytes()); // Seq
    pkg.extend_from_slice(&body);
    pkg
}

/// Old-format PLAIN (cmd 05) TPDU around a plaintext TACC package.
pub fn plain_frame(payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x00, OLD_VERSION, 0x05, 0x09, 0x04];
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth_frame(uin: u32, key: [u8; 16], seq: u32) -> Vec<u8> {
        let mut sig = vec![0u8; 30];
        sig[6..10].copy_from_slice(&uin.to_be_bytes());
        sig.extend_from_slice(&key);
        sig.extend_from_slice(&[0u8; 4]);
        let enc = crypto::qqtea_encrypt(&sig, &BOOTSTRAP_TEA_KEY);
        let mut unified = 1u16.to_be_bytes().to_vec();
        unified.extend(0u32.to_be_bytes());
        unified.extend((enc.len() as u16).to_be_bytes());
        unified.extend(enc);
        let mut seq_body = seq.to_be_bytes().to_vec();
        seq_body.extend_from_slice(b"TACC-REQ");
        let body = crypto::mode3_encrypt(&key, &seq_body);
        let head_len = 26 + unified.len();
        let mut f = vec![0x00, 0x0c, 0x03, head_len as u8, 0x04];
        f.extend((body.len() as u32).to_be_bytes());
        for v in [3u32, 0, 3, uin] {
            f.extend(v.to_be_bytes());
        }
        f.push(unified.len() as u8);
        f.extend(unified);
        f.extend(body);
        f
    }

    #[test]
    fn auth_parse_recovers_session_key_and_seq() {
        let key = *b"SESSIONKEY_16BYT";
        let f = auth_frame(10005, key, 0x1234);
        assert_eq!(frame_len(&f), Some(f.len()));
        let a = parse_auth(&f).unwrap();
        assert_eq!((a.uin, a.seq, a.session_key), (10005, 0x1234, key));
    }

    #[test]
    fn tacc_response_matches_python_v24() {
        let p = tacc_response(10001, 0x0101_0101, 0x5000_0000);
        // 14-byte head + 2+4+1+4+2+2 + 4+4+2+6 = 45
        assert_eq!(p.len(), 45);
        assert_eq!(&p[0..4], &45u32.to_be_bytes());
        assert_eq!(&p[4..10], &[0x00, 0xc8, 0x00, 0x02, 0x00, 0x02]);
        assert_eq!(&p[p.len() - 6..], &[0, 0, 0, 0, 0, 1]);
        let w = plain_frame(&p);
        assert_eq!(&w[..5], &[0x00, 0x0c, 0x05, 0x09, 0x04]);
    }
}
