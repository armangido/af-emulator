//! Client side of the login protocol, for end-to-end tests and probing a running server.
//! It mirrors what TCLS and TGame send; it is not used by the server itself.

use md5::{Digest, Md5};
use num_bigint::BigUint;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding};
use rsa::signature::Verifier;
use rsa::traits::RandomizedEncryptor;

use crate::auth::{AP_CMD_VERIFY, ApMessage, DH_PRIME_HEX};
use crate::crypto::{self, Mode};
use crate::tpdu::{self, Frame, cmd};

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ClientError(pub String);

fn err<T>(m: impl Into<String>) -> Result<T, ClientError> {
    Err(ClientError(m.into()))
}

/// A fresh 1024-bit RSA key as PKCS#8 PEM (TCLS uses 1024-bit keys). Only a client patched
/// with the matching public key can log in against it, so this is for tests.
pub fn generate_pem() -> String {
    let k = rsa::PrivateKey::new(&mut rsa::rand_core::UnwrapErr(getrandom::SysRng), 1024).expect("RSA key generation");
    k.to_pkcs8_pem(LineEnding::LF).expect("PEM encoding").to_string()
}

pub struct AuthClient {
    public: rsa::PublicKey,
    nonce: u32,
    x: BigUint,
    prime: BigUint,
}

impl AuthClient {
    /// `server_pem` is the server's private key; the client only uses its public half.
    pub fn new(server_pem: &str) -> Result<Self, ClientError> {
        let k = rsa::PrivateKey::from_pkcs8_pem(server_pem).map_err(|e| ClientError(e.to_string()))?;
        Ok(Self {
            public: k.into(),
            nonce: u32::from_be_bytes(crypto::random_bytes::<4>()),
            x: BigUint::from_bytes_be(&crypto::random_bytes::<32>()),
            prime: BigUint::parse_bytes(DH_PRIME_HEX.as_bytes(), 16).expect("constant"),
        })
    }

    /// The 214-byte handshake request (86 bytes of header we leave zero, then RSA ciphertext).
    pub fn request(&self) -> Vec<u8> {
        let public = BigUint::from(2u8).modpow(&self.x, &self.prime);
        let mut plain = self.nonce.to_be_bytes().to_vec();
        plain.extend(public.to_bytes_be());
        let enc = rsa::pkcs1v15::EncryptingKey::new(self.public.clone());
        let c = enc.encrypt_with_rng(&mut rsa::rand_core::UnwrapErr(getrandom::SysRng), &plain).expect("RSA encrypt");
        let mut req = vec![0u8; 86];
        req.extend(c);
        req
    }

    /// Check the server's signature and acknowledgement and return the AP key.
    pub fn finish(&self, response: &[u8]) -> Result<[u8; 16], ClientError> {
        if response.len() < 14 || &response[..4] != b"HNNW" {
            return err("handshake reply is not an HNNW frame");
        }
        let body = &response[14..];
        let e_len = usize::from(u16::from_be_bytes([body[6], body[7]]));
        let d_len = usize::from(body[8]);
        let d = &body[9..9 + d_len];
        let e = &body[9 + d_len..9 + d_len + e_len];
        let sig = &body[9 + d_len + e_len..];
        let mut signed = d.to_vec();
        signed.extend_from_slice(e);
        let vk = rsa::pkcs1v15::VerifyingKey::<sha1::Sha1>::new(self.public.clone());
        let sig = rsa::pkcs1v15::Signature::try_from(sig).map_err(|e| ClientError(e.to_string()))?;
        vk.verify(&signed, &sig).map_err(|_| ClientError("bad server signature".into()))?;
        let shared = BigUint::from_bytes_be(d).modpow(&self.x, &self.prime).to_bytes_be();
        let mut fixed = vec![0u8; 64 - shared.len()];
        fixed.extend(shared);
        let key: [u8; 16] = Md5::digest(&fixed).into();
        let ack = crypto::cbc_decrypt(&key, &crypto::AP_IV, e).map_err(|e| ClientError(e.to_string()))?;
        if ack[..4] != self.nonce.wrapping_add(1).to_be_bytes() {
            return err("handshake acknowledgement does not carry nonce + 1");
        }
        Ok(key)
    }
}

/// AP_CMD_VERIFY in an HNNW frame.
pub fn ap_verify_frame(key: &[u8; 16], seq: u32, login: &str, password: &str) -> Vec<u8> {
    let mut body = vec![0, 0];
    for s in [login.to_string(), crate::sessions::ap_token(password)] {
        body.extend(((s.len() + 1) as u32).to_be_bytes());
        body.extend_from_slice(s.as_bytes());
        body.push(0);
    }
    let plain = ApMessage { version: 1, seq, cmd: AP_CMD_VERIFY, body }.encode();
    crate::auth::ap_frame(key, &plain).expect("non-empty")
}

/// AP_CMD_RESULT fields: (error code, uin, ticket).
pub fn parse_ap_result(key: &[u8; 16], frame: &[u8]) -> Result<(u32, u32, String), ClientError> {
    let plain = crypto::ap_decrypt(key, &frame[6..]).map_err(|e| ClientError(e.to_string()))?;
    let m = ApMessage::parse(&plain).map_err(|e| ClientError(e.to_string()))?;
    let b = &m.body;
    let code = u32::from_be_bytes(b[0..4].try_into().unwrap());
    let ml = u32::from_be_bytes(b[8..12].try_into().unwrap()) as usize;
    let o = 12 + ml;
    let uin = u32::from_be_bytes(b[o..o + 4].try_into().unwrap());
    let tl = usize::from(u16::from_be_bytes([b[o + 8], b[o + 9]]));
    Ok((code, uin, String::from_utf8_lossy(&b[o + 10..o + 10 + tl]).into_owned()))
}

/// TGame side of one TPDU connection.
pub struct TgameClient {
    pub mode: Mode,
    pub key: [u8; 16],
    buf: Vec<u8>,
}

impl TgameClient {
    pub fn new(ap_key: [u8; 16]) -> Self {
        Self { mode: Mode::Mode3, key: ap_key, buf: Vec::new() }
    }

    pub fn auth_frame(uin: u32, ticket: &str) -> Vec<u8> {
        let mut ext = Vec::new();
        for v in [3u32, 0, tpdu::AUTH_TYPE_AP, uin, ticket.len() as u32] {
            ext.extend(v.to_be_bytes());
        }
        ext.extend_from_slice(ticket.as_bytes());
        Frame::build(cmd::AUTH, 4, &ext, &[])
    }

    /// Answer a SYN with a SYNACK echoing its challenge.
    pub fn synack(&self, syn: &[u8]) -> Result<Vec<u8>, ClientError> {
        let f = Frame::parse(syn).map_err(|e| ClientError(e.to_string()))?;
        if f.cmd != cmd::SYN {
            return err(format!("expected SYN, got cmd {:#04x}", f.cmd));
        }
        let n = usize::from(f.head[0]);
        let rand = self.mode.decrypt(&self.key, &f.head[1..1 + n]).map_err(|e| ClientError(e.to_string()))?;
        let enc = self.mode.encrypt(&self.key, &rand);
        let mut ext = vec![enc.len() as u8];
        ext.extend(enc);
        Ok(Frame::build(cmd::SYNACK, 0, &ext, &[]))
    }

    /// Apply a CHGSKEY frame.
    pub fn chgskey(&mut self, frame: &[u8]) -> Result<(), ClientError> {
        let f = Frame::parse(frame).map_err(|e| ClientError(e.to_string()))?;
        if f.cmd != cmd::CHGSKEY {
            return err(format!("expected CHGSKEY, got cmd {:#04x}", f.cmd));
        }
        let n = usize::from(u16::from_be_bytes([f.head[2], f.head[3]]));
        let k = self.mode.decrypt(&self.key, &f.head[4..4 + n]).map_err(|e| ClientError(e.to_string()))?;
        self.key = k.try_into().map_err(|_| ClientError("new key is not 16 bytes".into()))?;
        Ok(())
    }

    /// Upstream data frame for `seq || app`.
    pub fn data(&self, seq: u32, app: &[u8]) -> Vec<u8> {
        let mut p = seq.to_be_bytes().to_vec();
        p.extend_from_slice(app);
        Frame::build(cmd::NONE, 0, &[], &self.mode.encrypt(&self.key, &p))
    }

    /// Feed received bytes; returns whole TPDUs.
    pub fn frames(&mut self, bytes: &[u8]) -> Result<Vec<Frame>, ClientError> {
        self.buf.extend_from_slice(bytes);
        tpdu::split_stream(&mut self.buf)
            .map_err(|e| ClientError(e.to_string()))?
            .into_iter()
            .map(|r| Frame::parse(&r).map_err(|e| ClientError(e.to_string())))
            .collect()
    }

    /// Decrypt a downstream data frame to its application bytes.
    pub fn open(&self, f: &Frame) -> Result<Vec<u8>, ClientError> {
        self.mode.decrypt(&self.key, &f.body).map_err(|e| ClientError(e.to_string()))
    }
}
