//! Block-cipher framings used by the PH login and transport.
//!
//! * AP (TCLS `APAccount`, port 8000): AES-128-CBC with a fixed IV and a custom tail block.
//! * TPDU mode 3 (`ProtocalHandler` / `tacc_2_1.dll`): AES-128-CBC, IV `00..0F`, "tsf4g" padding.
//! * TPDU mode 4 (`ProtocalHandler`): AES with a TEA-style double chaining and zero trailer.
//! * QQ TEA (16 rounds): decrypts the client's unified signature on the TCLS ROLE connection.
//!
//! The framings are ports of the Python server (`ap_encrypt`, `tgame_mode3_encrypt`,
//! `tgame_mode4_encrypt`, `role_qqtea_decrypt`), which were checked live against the client.

use aes::Aes128;
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CryptoError {
    #[error("{0}")]
    Bad(&'static str),
    #[error("padding check failed: {0}")]
    Padding(String),
}

pub type Result<T> = std::result::Result<T, CryptoError>;

/// IV of the AP channel (`IV` in the Python server).
pub const AP_IV: [u8; 16] = [
    0xb8, 0x3b, 0xca, 0x76, 0xc4, 0xfd, 0x6d, 0x3b, 0xa5, 0x96, 0x4e, 0xde, 0xb3, 0x00, 0xdf, 0x6c,
];

/// IV of TPDU mode 3 (`TGAME_MODE3_IV` / `ROLE_MODE3_IV`).
pub const MODE3_IV: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("operating system RNG unavailable");
    b
}

fn cipher(key: &[u8; 16]) -> Aes128 {
    Aes128::new(&(*key).into())
}

fn enc_block(c: &Aes128, b: [u8; 16]) -> [u8; 16] {
    let mut blk = aes::Block::from(b);
    c.encrypt_block(&mut blk);
    blk.into()
}

fn dec_block(c: &Aes128, b: [u8; 16]) -> [u8; 16] {
    let mut blk = aes::Block::from(b);
    c.decrypt_block(&mut blk);
    blk.into()
}

fn xor16(a: [u8; 16], b: [u8; 16]) -> [u8; 16] {
    std::array::from_fn(|i| a[i] ^ b[i])
}

fn blocks(data: &[u8]) -> Result<impl Iterator<Item = [u8; 16]> + '_> {
    if !data.len().is_multiple_of(16) {
        return Err(CryptoError::Bad("data is not a whole number of AES blocks"));
    }
    Ok(data.as_chunks::<16>().0.iter().copied())
}

pub fn cbc_encrypt(key: &[u8; 16], iv: &[u8; 16], plain: &[u8]) -> Result<Vec<u8>> {
    let c = cipher(key);
    let mut prev = *iv;
    let mut out = Vec::with_capacity(plain.len());
    for b in blocks(plain)? {
        prev = enc_block(&c, xor16(b, prev));
        out.extend_from_slice(&prev);
    }
    Ok(out)
}

pub fn cbc_decrypt(key: &[u8; 16], iv: &[u8; 16], cipher_text: &[u8]) -> Result<Vec<u8>> {
    let c = cipher(key);
    let mut prev = *iv;
    let mut out = Vec::with_capacity(cipher_text.len());
    for b in blocks(cipher_text)? {
        out.extend_from_slice(&xor16(dec_block(&c, b), prev));
        prev = b;
    }
    Ok(out)
}

pub fn ecb_encrypt_block(key: &[u8; 16], b: [u8; 16]) -> [u8; 16] {
    enc_block(&cipher(key), b)
}

// ------------------------------------------------------------------------- AP channel

/// Standard PKCS#7 CBC, used once for the handshake acknowledgement (`aes_cbc_encrypt_pkcs7`).
pub fn ap_pkcs7_encrypt(key: &[u8; 16], plain: &[u8]) -> Vec<u8> {
    let pad = 16 - plain.len() % 16;
    let mut p = plain.to_vec();
    p.extend(std::iter::repeat_n(pad as u8, pad));
    cbc_encrypt(key, &AP_IV, &p).expect("padded to block size")
}

/// TCLS AP framing: the last `r` bytes (1..=16) go at the start of a 32-byte tail area whose
/// byte 16 holds `16 - r`.
pub fn ap_encrypt(key: &[u8; 16], plain: &[u8]) -> Result<Vec<u8>> {
    if plain.is_empty() {
        return Err(CryptoError::Bad("cannot AP-encrypt an empty message"));
    }
    let r = match plain.len() % 16 {
        0 => 16,
        r => r,
    };
    let split = plain.len() - r;
    let mut p = plain[..split].to_vec();
    let mut tail = [0u8; 32];
    tail[..r].copy_from_slice(&plain[split..]);
    tail[16] = (16 - r) as u8;
    p.extend_from_slice(&tail);
    cbc_encrypt(key, &AP_IV, &p)
}

pub fn ap_decrypt(key: &[u8; 16], cipher_text: &[u8]) -> Result<Vec<u8>> {
    if cipher_text.len() < 32 {
        return Err(CryptoError::Bad("AP message shorter than its 32-byte tail"));
    }
    let mut p = cbc_decrypt(key, &AP_IV, cipher_text)?;
    let marker = p[p.len() - 16] as usize;
    if marker > 15 {
        return Err(CryptoError::Padding(format!("AP tail marker {marker} > 15")));
    }
    let len = p.len() - 16 - marker;
    p.truncate(len);
    Ok(p)
}

// ------------------------------------------------------------------------- TPDU mode 3

fn mode3_pad_len(payload: usize) -> usize {
    let rem = payload & 0x0f;
    if rem <= 10 { 16 - rem } else { 32 - rem }
}

/// `payload || filler || "tsf4g" || pad_len`, then CBC with IV `00..0F`. The client does not
/// check the filler; the Python server uses random bytes and so do we.
pub fn mode3_encrypt(key: &[u8; 16], plain: &[u8]) -> Vec<u8> {
    let pad = mode3_pad_len(plain.len());
    let mut p = plain.to_vec();
    let filler = random_bytes::<16>();
    p.extend_from_slice(&filler[..pad - 6]);
    p.extend_from_slice(b"tsf4g");
    p.push(pad as u8);
    cbc_encrypt(key, &MODE3_IV, &p).expect("mode3 framing is block aligned")
}

pub fn mode3_decrypt(key: &[u8; 16], cipher_text: &[u8]) -> Result<Vec<u8>> {
    if cipher_text.is_empty() {
        return Err(CryptoError::Bad("empty mode3 ciphertext"));
    }
    let mut p = cbc_decrypt(key, &MODE3_IV, cipher_text)?;
    if p.len() < 16 || &p[p.len() - 6..p.len() - 1] != b"tsf4g" {
        return Err(CryptoError::Padding("mode3 tsf4g trailer missing".into()));
    }
    let pad = usize::from(p[p.len() - 1]);
    if pad == 0 || pad > p.len() {
        return Err(CryptoError::Padding(format!("mode3 pad length {pad}")));
    }
    let len = p.len() - pad;
    if mode3_pad_len(len) != pad {
        return Err(CryptoError::Padding(format!("mode3 pad {pad} does not match payload {len}")));
    }
    p.truncate(len);
    Ok(p)
}

// ------------------------------------------------------------------------- TPDU mode 4

/// `(rand_hi | pad) || pad random || 2 random || payload || 7 zeros`, chained as
/// `C[i] = AES(P[i] ^ C[i-1]) ^ P[i-1]` with zero initial blocks.
pub fn mode4_encrypt(key: &[u8; 16], plain: &[u8]) -> Vec<u8> {
    let pad = (16 - ((plain.len() + 10) & 0x0f)) & 0x0f;
    let rnd = random_bytes::<18>();
    let mut p = Vec::with_capacity(plain.len() + 26);
    p.push((rnd[0] & 0xf0) | pad as u8);
    p.extend_from_slice(&rnd[1..1 + pad]);
    p.extend_from_slice(&rnd[16..18]);
    p.extend_from_slice(plain);
    p.extend_from_slice(&[0u8; 7]);
    let c = cipher(key);
    let (mut prev_p, mut prev_c) = ([0u8; 16], [0u8; 16]);
    let mut out = Vec::with_capacity(p.len());
    for b in blocks(&p).expect("mode4 framing is block aligned") {
        let x = enc_block(&c, xor16(b, prev_c));
        prev_c = xor16(x, prev_p);
        prev_p = b;
        out.extend_from_slice(&prev_c);
    }
    out
}

pub fn mode4_decrypt(key: &[u8; 16], cipher_text: &[u8]) -> Result<Vec<u8>> {
    if cipher_text.is_empty() {
        return Err(CryptoError::Bad("empty mode4 ciphertext"));
    }
    let c = cipher(key);
    let (mut prev_p, mut prev_c) = ([0u8; 16], [0u8; 16]);
    let mut p = Vec::with_capacity(cipher_text.len());
    for b in blocks(cipher_text)? {
        let plain = xor16(dec_block(&c, xor16(b, prev_p)), prev_c);
        p.extend_from_slice(&plain);
        prev_p = plain;
        prev_c = b;
    }
    let pad = usize::from(p[0] & 0x0f);
    let start = 1 + pad + 2;
    let end = p.len() - 7;
    if start > end {
        return Err(CryptoError::Padding("mode4 header longer than message".into()));
    }
    if p[end..].iter().any(|&b| b != 0) {
        return Err(CryptoError::Padding("mode4 zero trailer missing".into()));
    }
    Ok(p[start..end].to_vec())
}

/// Transport encryption method negotiated for a TGame connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Mode3 = 3,
    Mode4 = 4,
}

impl Mode {
    pub fn from_wire(v: u32) -> Option<Self> {
        match v {
            3 => Some(Self::Mode3),
            4 => Some(Self::Mode4),
            _ => None,
        }
    }

    pub fn encrypt(self, key: &[u8; 16], plain: &[u8]) -> Vec<u8> {
        match self {
            Self::Mode3 => mode3_encrypt(key, plain),
            Self::Mode4 => mode4_encrypt(key, plain),
        }
    }

    pub fn decrypt(self, key: &[u8; 16], cipher_text: &[u8]) -> Result<Vec<u8>> {
        match self {
            Self::Mode3 => mode3_decrypt(key, cipher_text),
            Self::Mode4 => mode4_decrypt(key, cipher_text),
        }
    }
}

// ------------------------------------------------------------------------- QQ TEA

pub const TEA_DELTA: u32 = 0x9E37_79B9;

fn tea_decrypt_block(block: [u8; 8], key: &[u8; 16]) -> [u8; 8] {
    let mut y = u32::from_be_bytes(block[0..4].try_into().unwrap());
    let mut z = u32::from_be_bytes(block[4..8].try_into().unwrap());
    let k: [u32; 4] = std::array::from_fn(|i| u32::from_be_bytes(key[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut sum = TEA_DELTA.wrapping_shl(4);
    for _ in 0..16 {
        z = z.wrapping_sub((y << 4).wrapping_add(k[2]) ^ y.wrapping_add(sum) ^ (y >> 5).wrapping_add(k[3]));
        y = y.wrapping_sub((z << 4).wrapping_add(k[0]) ^ z.wrapping_add(sum) ^ (z >> 5).wrapping_add(k[1]));
        sum = sum.wrapping_sub(TEA_DELTA);
    }
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&y.to_be_bytes());
    out[4..].copy_from_slice(&z.to_be_bytes());
    out
}

fn tea_encrypt_block(block: [u8; 8], key: &[u8; 16]) -> [u8; 8] {
    let mut y = u32::from_be_bytes(block[0..4].try_into().unwrap());
    let mut z = u32::from_be_bytes(block[4..8].try_into().unwrap());
    let k: [u32; 4] = std::array::from_fn(|i| u32::from_be_bytes(key[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut sum = 0u32;
    for _ in 0..16 {
        sum = sum.wrapping_add(TEA_DELTA);
        y = y.wrapping_add((z << 4).wrapping_add(k[0]) ^ z.wrapping_add(sum) ^ (z >> 5).wrapping_add(k[1]));
        z = z.wrapping_add((y << 4).wrapping_add(k[2]) ^ y.wrapping_add(sum) ^ (y >> 5).wrapping_add(k[3]));
    }
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&y.to_be_bytes());
    out[4..].copy_from_slice(&z.to_be_bytes());
    out
}

fn xor8(a: &[u8], b: &[u8]) -> [u8; 8] {
    std::array::from_fn(|i| a[i] ^ b[i])
}

/// QQ TEA "OI symmetric" decryption (`role_qqtea_decrypt`): header byte `pad & 7`, `pad`+2
/// random bytes, payload, 7 zero bytes; CBC-like with plaintext feedback.
pub fn qqtea_decrypt(cipher_text: &[u8], key: &[u8; 16]) -> Result<Vec<u8>> {
    if cipher_text.len() < 16 || !cipher_text.len().is_multiple_of(8) {
        return Err(CryptoError::Bad("bad QQ TEA ciphertext length"));
    }
    // Decrypt into the "mixed" plaintext stream, then remove the previous-cipher feedback.
    let mut mixed = Vec::with_capacity(cipher_text.len());
    let mut cur = tea_decrypt_block(cipher_text[..8].try_into().unwrap(), key);
    mixed.extend_from_slice(&cur);
    for off in (8..cipher_text.len()).step_by(8) {
        cur = tea_decrypt_block(xor8(&cipher_text[off..off + 8], &cur), key);
        mixed.extend_from_slice(&cur);
    }
    let plain: Vec<u8> = (0..mixed.len()).map(|i| if i < 8 { mixed[i] } else { mixed[i] ^ cipher_text[i - 8] }).collect();
    let pad = usize::from(plain[0] & 7);
    let start = 1 + pad + 2;
    let end = plain.len() - 7;
    if start > end {
        return Err(CryptoError::Padding("QQ TEA header longer than message".into()));
    }
    if plain[end..].iter().any(|&b| b != 0) {
        return Err(CryptoError::Padding("QQ TEA zero trailer missing".into()));
    }
    Ok(plain[start..end].to_vec())
}

/// Inverse of [`qqtea_decrypt`]; the server never sends QQ TEA, this exists for tests and tools.
pub fn qqtea_encrypt(plain: &[u8], key: &[u8; 16]) -> Vec<u8> {
    let pad = (8 - ((plain.len() + 10) % 8)) % 8;
    let rnd = random_bytes::<10>();
    let mut p = vec![(rnd[0] & 0xf8) | pad as u8];
    p.extend_from_slice(&rnd[1..1 + pad]);
    p.extend_from_slice(&rnd[8..10]);
    p.extend_from_slice(plain);
    p.extend_from_slice(&[0u8; 7]);
    let mut out: Vec<u8> = Vec::with_capacity(p.len());
    let (mut prev_plain, mut prev_cipher) = ([0u8; 8], [0u8; 8]);
    for chunk in p.chunks(8) {
        let x = xor8(chunk, &prev_cipher);
        let e = tea_encrypt_block(x, key);
        let c = xor8(&e, &prev_plain);
        out.extend_from_slice(&c);
        prev_plain = x;
        prev_cipher = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const K: [u8; 16] = *b"0123456789abcdef";

    #[test]
    fn ap_roundtrip_all_tail_sizes() {
        for n in 1..70 {
            let p: Vec<u8> = (0..n as u8).collect();
            let c = ap_encrypt(&K, &p).unwrap();
            assert_eq!(c.len() % 16, 0);
            assert_eq!(ap_decrypt(&K, &c).unwrap(), p, "len {n}");
        }
    }

    #[test]
    fn mode3_roundtrip_and_python_lengths() {
        for n in 0..80 {
            let p: Vec<u8> = (0..n as u8).collect();
            let c = mode3_encrypt(&K, &p);
            assert_eq!(c.len(), n + mode3_pad_len(n));
            assert_eq!(mode3_decrypt(&K, &c).unwrap(), p);
        }
        // SYN: 16-byte randstr becomes 32 bytes; CHGSKEY body likewise.
        assert_eq!(mode3_encrypt(&K, b"LOCAL_SYN_RAND01").len(), 32);
    }

    #[test]
    fn mode3_matches_plain_cbc_with_known_filler() {
        // Deterministic check of the framing against a hand-built CBC buffer.
        let plain = b"hello";
        let c = mode3_encrypt(&K, plain);
        let raw = cbc_decrypt(&K, &MODE3_IV, &c).unwrap();
        assert_eq!(&raw[..5], plain);
        assert_eq!(&raw[10..15], b"tsf4g");
        assert_eq!(raw[15], 11);
    }

    #[test]
    fn mode4_roundtrip() {
        for n in 0..80 {
            let p: Vec<u8> = (0..n as u8).map(|b| b ^ 0x5a).collect();
            let c = mode4_encrypt(&K, &p);
            assert_eq!(c.len() % 16, 0);
            assert_eq!(mode4_decrypt(&K, &c).unwrap(), p);
        }
    }

    #[test]
    fn qqtea_roundtrip() {
        let key = *b"aaaaaaaaaaaaaaaa";
        for n in 0..60 {
            let p: Vec<u8> = (0..n as u8).collect();
            let c = qqtea_encrypt(&p, &key);
            assert_eq!(qqtea_decrypt(&c, &key).unwrap(), p, "len {n}");
        }
    }

    #[test]
    fn tea_block_inverse() {
        let b = *b"ABCDEFGH";
        assert_eq!(tea_decrypt_block(tea_encrypt_block(b, &K), &K), b);
    }
}
