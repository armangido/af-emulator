//! VERSION (9060) and AUTH / APAccount (8000) for TCLS.
//!
//! Wire formats are ports of `handle_version`, `build_auth_response`, `ap_encrypt`,
//! `parse_ap_verify_credentials` and `build_ap_result_plaintext` in the Python server, which
//! were captured from and replayed against the PH `TCLS.dll` / `APClient.dat` login.

use crate::crypto::{self, CryptoError};
use md5::{Digest, Md5};
use num_bigint::BigUint;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use rsa::traits::Decryptor;

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("{0}")]
    Bad(String),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error("RSA: {0}")]
    Rsa(String),
}

pub type Result<T> = std::result::Result<T, AuthError>;

fn bad<T>(m: impl Into<String>) -> Result<T> {
    Err(AuthError::Bad(m.into()))
}

// ------------------------------------------------------------------------- VERSION

pub const VERSION_REQUEST_LEN: usize = 65;

/// The version server echoes the 65-byte request with its length rewritten and bytes
/// 22, 23, 26 and 27 cleared ("no update needed").
pub fn version_response(request: &[u8]) -> Result<Vec<u8>> {
    if request.len() != VERSION_REQUEST_LEN {
        return bad(format!("version request is {} bytes, expected 65", request.len()));
    }
    let mut r = request.to_vec();
    r[0..4].copy_from_slice(&(VERSION_REQUEST_LEN as u32).to_be_bytes());
    for i in [22, 23, 26, 27] {
        r[i] = 0;
    }
    Ok(r)
}

// ------------------------------------------------------------------------- AUTH handshake

pub const AUTH_REQUEST_LEN: usize = 214;
const RSA_CIPHER_OFFSET: usize = 86;

/// 512-bit Diffie-Hellman group baked into TCLS (`P_PRIME`, generator 2).
pub const DH_PRIME_HEX: &str = "BB2A43DF39322DAAC8C3B30C9F21E13F646B7234A846231038C087F3408A558DA8AA1912AE906DEF3E781E39FE172B203A6B8452056B3C9CB21237CAC3F5AA1B";
const DH_WIDTH: usize = 64;

pub struct ServerKey {
    key: rsa::PrivateKey,
}

impl ServerKey {
    /// PKCS#1 (`BEGIN RSA PRIVATE KEY`) or PKCS#8 (`BEGIN PRIVATE KEY`) PEM.
    pub fn from_pem(pem: &str) -> Result<Self> {
        let key = rsa::PrivateKey::from_pkcs1_pem(pem)
            .or_else(|_| rsa::PrivateKey::from_pkcs8_pem(pem))
            .map_err(|e| AuthError::Rsa(format!("cannot parse private key PEM: {e}")))?;
        Ok(Self { key })
    }

    pub fn load(path: &std::path::Path) -> Result<Self> {
        let pem = std::fs::read_to_string(path).map_err(|e| AuthError::Bad(format!("cannot read {}: {e}", path.display())))?;
        Self::from_pem(&pem)
    }

    fn decrypt(&self, c: &[u8]) -> Result<Vec<u8>> {
        rsa::pkcs1v15::DecryptingKey::new(self.key.clone()).decrypt(c).map_err(|e| AuthError::Rsa(e.to_string()))
    }

    fn sign_sha1(&self, msg: &[u8]) -> Vec<u8> {
        rsa::pkcs1v15::SigningKey::<sha1::Sha1>::new(self.key.clone()).sign(msg).to_vec()
    }

    #[cfg(test)]
    pub(crate) fn inner(&self) -> &rsa::PrivateKey {
        &self.key
    }
}

/// The client's RSA plaintext: `u32 nonce || DH public (minimal big-endian, <= 64 bytes)`.
pub struct ClientHello {
    pub nonce: u32,
    pub public: BigUint,
}

pub fn parse_client_hello(plain: &[u8], prime: &BigUint) -> Result<ClientHello> {
    if !(5..=4 + DH_WIDTH).contains(&plain.len()) {
        return bad(format!("RSA plaintext is {} bytes, expected 5..=68", plain.len()));
    }
    let nonce = u32::from_be_bytes(plain[..4].try_into().unwrap());
    let public = BigUint::from_bytes_be(&plain[4..]);
    if public <= BigUint::from(1u8) || &public >= prime {
        return bad("client DH public key out of range");
    }
    Ok(ClientHello { nonce, public })
}

fn be_fixed(v: &BigUint, width: usize) -> Vec<u8> {
    let b = v.to_bytes_be();
    let mut out = vec![0u8; width.saturating_sub(b.len())];
    out.extend_from_slice(&b);
    out
}

/// Result of the AUTH handshake: the bytes to send and the AP session key.
pub struct Handshake {
    pub response: Vec<u8>,
    pub aes_key: [u8; 16],
}

/// Build the `HNNW` handshake reply.
///
/// `aes_key = MD5(shared)`, where the 64-byte shared secret must not start with 0x00 (TCLS
/// derives the key from the minimal-length bignum, so we re-roll the exponent instead).
pub fn handshake(key: &ServerKey, request: &[u8]) -> Result<Handshake> {
    if request.len() != AUTH_REQUEST_LEN {
        return bad(format!("AUTH request is {} bytes, expected 214", request.len()));
    }
    let prime = BigUint::parse_bytes(DH_PRIME_HEX.as_bytes(), 16).expect("constant prime");
    let plain = key.decrypt(&request[RSA_CIPHER_OFFSET..])?;
    let hello = parse_client_hello(&plain, &prime)?;
    let two = BigUint::from(2u8);
    let mut chosen = None;
    for _ in 0..64 {
        let x = BigUint::from_bytes_be(&crypto::random_bytes::<64>()) % (&prime - &two) + BigUint::from(1u8);
        let shared = be_fixed(&hello.public.modpow(&x, &prime), DH_WIDTH);
        if shared[0] != 0 {
            chosen = Some((be_fixed(&two.modpow(&x, &prime), DH_WIDTH), shared));
            break;
        }
    }
    let Some((server_pub, shared)) = chosen else {
        return bad("could not draw a DH exponent with a non-zero leading byte");
    };
    let aes_key: [u8; 16] = Md5::digest(&shared).into();
    let mut ack = hello.nonce.wrapping_add(1).to_be_bytes().to_vec();
    ack.extend_from_slice(&[0u8; 16]);
    let field_e = crypto::ap_pkcs7_encrypt(&aes_key, &ack);
    let mut signed = server_pub.clone();
    signed.extend_from_slice(&field_e);
    let sig = key.sign_sha1(&signed);
    let mut body = Vec::new();
    body.extend_from_slice(&0u16.to_be_bytes());
    body.extend_from_slice(&0u32.to_be_bytes());
    body.extend_from_slice(&(field_e.len() as u16).to_be_bytes());
    body.push(server_pub.len() as u8);
    body.extend_from_slice(&server_pub);
    body.extend_from_slice(&field_e);
    body.extend_from_slice(&sig);
    let mut response = b"HNNW".to_vec();
    response.extend_from_slice(&(body.len() as u16).to_be_bytes());
    response.extend_from_slice(&1u16.to_be_bytes()); // version
    response.extend_from_slice(&0u32.to_be_bytes()); // status
    response.extend_from_slice(&2u16.to_be_bytes()); // command
    response.extend_from_slice(&body);
    Ok(Handshake { response, aes_key })
}

// ------------------------------------------------------------------------- AP messages

/// `HNNW || u16 len || ap_encrypt(plain)`.
pub fn ap_frame(key: &[u8; 16], plain: &[u8]) -> Result<Vec<u8>> {
    let c = crypto::ap_encrypt(key, plain)?;
    let mut out = b"HNNW".to_vec();
    out.extend_from_slice(&(c.len() as u16).to_be_bytes());
    out.extend_from_slice(&c);
    Ok(out)
}

/// AP TDR header: `u16 msgsize | u16 version | u32 seq | u16 cmd`, then `msgsize` bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApMessage {
    pub version: u16,
    pub seq: u32,
    pub cmd: u16,
    pub body: Vec<u8>,
}

pub const AP_CMD_VERIFY: u16 = 3;
pub const AP_CMD_RESULT: u16 = 4;
pub const AP_CMD_ACK: u16 = 5;

impl ApMessage {
    pub fn parse(plain: &[u8]) -> Result<Self> {
        if plain.len() < 10 {
            return bad("AP message shorter than its 10-byte header");
        }
        let size = usize::from(u16::from_be_bytes([plain[0], plain[1]]));
        let body = &plain[10..];
        if size != body.len() {
            return bad(format!("AP msgsize {size} but body is {} bytes", body.len()));
        }
        Ok(Self {
            version: u16::from_be_bytes([plain[2], plain[3]]),
            seq: u32::from_be_bytes(plain[4..8].try_into().unwrap()),
            cmd: u16::from_be_bytes([plain[8], plain[9]]),
            body: body.to_vec(),
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = (self.body.len() as u16).to_be_bytes().to_vec();
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(&self.seq.to_be_bytes());
        out.extend_from_slice(&self.cmd.to_be_bytes());
        out.extend_from_slice(&self.body);
        out
    }
}

const MAX_AP_STRING: usize = 129;

fn ap_string(body: &[u8], off: usize, what: &str) -> Result<(Vec<u8>, usize)> {
    let Some(len) = body.get(off..off + 4) else {
        return bad(format!("AP verify body missing {what} length"));
    };
    let len = u32::from_be_bytes(len.try_into().unwrap()) as usize;
    let start = off + 4;
    if !(2..=MAX_AP_STRING).contains(&len) || start + len > body.len() {
        return bad(format!("invalid AP {what} length {len}"));
    }
    let raw = &body[start..start + len];
    if raw[len - 1] != 0 {
        return bad(format!("AP {what} is missing its trailing NUL"));
    }
    Ok((raw[..len - 1].to_vec(), start + len))
}

/// AP_CMD_VERIFY body: `u16 inner size | string login (latin1) | string credential`, where the
/// credential is the client's 32-hex MD5 of the password.
pub fn parse_verify(body: &[u8]) -> Result<(String, String)> {
    if body.len() < 2 {
        return bad("AP verify body too short");
    }
    let (login, off) = ap_string(body, 2, "login name")?;
    let login: String = login.iter().map(|&b| char::from(b)).collect();
    let (token, _) = ap_string(body, off, "credential")?;
    let token = String::from_utf8(token).map_err(|_| AuthError::Bad("AP credential is not ASCII".into()))?.to_ascii_lowercase();
    if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return bad("AP credential is not a 32-hex password token");
    }
    Ok((login, token))
}

/// AP_CMD_RESULT plaintext.
pub fn result_plaintext(seq: u32, uin: u32, ticket: &[u8], error_code: u32, message: &str, now: u32) -> Vec<u8> {
    let mut msg = message.as_bytes().to_vec();
    if msg.last() != Some(&0) {
        msg.push(0);
    }
    let mut body = Vec::new();
    body.extend_from_slice(&error_code.to_be_bytes());
    body.extend_from_slice(&0u32.to_be_bytes());
    body.extend_from_slice(&(msg.len() as u32).to_be_bytes());
    body.extend_from_slice(&msg);
    body.extend_from_slice(&uin.to_be_bytes());
    body.extend_from_slice(&now.to_be_bytes());
    body.extend_from_slice(&(ticket.len() as u16).to_be_bytes());
    body.extend_from_slice(ticket);
    ApMessage { version: 1, seq, cmd: AP_CMD_RESULT, body }.encode()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsa::traits::PublicKeyParts;

    fn test_key() -> ServerKey {
        // 1024-bit key generated for tests only (TCLS uses 1024-bit RSA: 128-byte blocks).
        let k = rsa::PrivateKey::new(&mut rsa::rand_core::UnwrapErr(getrandom::SysRng), 1024).unwrap();
        ServerKey { key: k }
    }

    #[test]
    fn version_echo_clears_update_bytes() {
        let mut req = vec![0xAAu8; 65];
        req[0..4].copy_from_slice(&[0, 0, 0, 9]);
        let r = version_response(&req).unwrap();
        assert_eq!(&r[0..4], &[0, 0, 0, 65]);
        assert_eq!((r[22], r[23], r[26], r[27]), (0, 0, 0, 0));
        assert_eq!(r[24], 0xAA);
        assert!(version_response(&req[..64]).is_err());
    }

    #[test]
    fn handshake_agrees_with_a_client_side_dh() {
        let key = test_key();
        let prime = BigUint::parse_bytes(DH_PRIME_HEX.as_bytes(), 16).unwrap();
        let client_x = BigUint::from_bytes_be(&crypto::random_bytes::<32>());
        let client_pub = BigUint::from(2u8).modpow(&client_x, &prime);
        let mut plain = 0x1122_3344u32.to_be_bytes().to_vec();
        plain.extend(client_pub.to_bytes_be());
        let enc = rsa::pkcs1v15::EncryptingKey::new(key.inner().clone().into());
        use rsa::traits::RandomizedEncryptor;
        let c = enc.encrypt_with_rng(&mut rsa::rand_core::UnwrapErr(getrandom::SysRng), &plain).unwrap();
        assert_eq!(c.len(), 128);
        let mut req = vec![0u8; 86];
        req.extend(c);
        let hs = handshake(&key, &req).unwrap();
        let r = &hs.response;
        assert_eq!(&r[..4], b"HNNW");
        let body_len = usize::from(u16::from_be_bytes([r[4], r[5]]));
        let body = &r[14..];
        assert_eq!(body.len(), body_len);
        let e_len = usize::from(u16::from_be_bytes([body[6], body[7]]));
        let d_len = usize::from(body[8]);
        assert_eq!(d_len, 64);
        let server_pub = BigUint::from_bytes_be(&body[9..9 + d_len]);
        let field_e = &body[9 + d_len..9 + d_len + e_len];
        let sig = &body[9 + d_len + e_len..];
        assert_eq!(sig.len(), key.inner().size());
        let shared = be_fixed(&server_pub.modpow(&client_x, &prime), 64);
        let k: [u8; 16] = Md5::digest(&shared).into();
        assert_eq!(k, hs.aes_key);
        let ack = crypto::cbc_decrypt(&k, &crypto::AP_IV, field_e).unwrap();
        assert_eq!(&ack[..4], &0x1122_3345u32.to_be_bytes());
        assert_eq!(&ack[4..20], &[0u8; 16]);
        assert_eq!(&ack[20..], &[12u8; 12]);
    }

    #[test]
    fn verify_body_and_result_layout() {
        let mut body = vec![0, 0];
        for s in [&b"Player_1\0"[..], &b"0123456789ABCDEF0123456789abcdef\0"[..]] {
            body.extend((s.len() as u32).to_be_bytes());
            body.extend_from_slice(s);
        }
        let (login, token) = parse_verify(&body).unwrap();
        assert_eq!(login, "Player_1");
        assert_eq!(token, "0123456789abcdef0123456789abcdef");
        let res = result_plaintext(7, 10001, b"0123456789ABCDEF", 0, "", 1000);
        let m = ApMessage::parse(&res).unwrap();
        assert_eq!((m.version, m.seq, m.cmd), (1, 7, AP_CMD_RESULT));
        // err, oas, msglen=1, "\0", uid, time, u16 16, ticket
        assert_eq!(m.body.len(), 4 + 4 + 4 + 1 + 4 + 4 + 2 + 16);
        assert_eq!(&m.body[13..17], &10001u32.to_be_bytes());
    }
}
