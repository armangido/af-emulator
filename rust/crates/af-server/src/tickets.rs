//! Join tickets for the Linux dedicated server.
//!
//! TGame encrypts its match traffic with the 16-byte `DSKey` of `ZN2C_NtfStartMatch` / `ZN2C_ResJoinMatch`. With a
//! `secret` in `[dedicated_server]` every player gets an own random key, so the key proves who the player is. The key and
//! the player's record go to the dedicated server before the client hears about the match.
//!
//! Connection (TCP, `lobby_port`): the server sends 16 random bytes; the lobby answers `u32` length (little endian), 12-byte
//! IV and AES-256-GCM text with key = SHA-256(secret) and AAD = `AFPH-LOBBY-1` + the random bytes; the server replies
//! `OK <players>` or `ERR <reason>`. The text is one `match <id>` line and one `player key=value ...` line per player.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use sha2::{Digest, Sha256};

const AAD: &[u8] = b"AFPH-LOBBY-1";
/// The zone waits for the answer, so it must be short.
const TIMEOUT: Duration = Duration::from_millis(1500);

/// What the dedicated server is told about a player.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub uin: u32,
    pub name: String,
    /// Match team; `None` lets the client's own choice stand.
    pub camp: Option<u8>,
    pub observer: bool,
    pub owner: bool,
    pub experience: i32,
    /// Item IDs the player owns; the server removes others from the loadout. `None`: not checked.
    pub items: Option<Vec<i32>>,
}

/// The keys of one match. A player who joins the same match again keeps the key.
#[derive(Debug, Clone)]
pub struct MatchTickets {
    pub match_id: String,
    keys: HashMap<u32, [u8; 16]>,
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("operating system RNG unavailable");
    b
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

impl Default for MatchTickets {
    fn default() -> Self {
        Self { match_id: hex(&random::<8>()), keys: HashMap::new() }
    }
}

impl MatchTickets {
    pub fn key(&mut self, uin: u32) -> [u8; 16] {
        *self.keys.entry(uin).or_insert_with(random)
    }

    fn message(&mut self, players: &[Entry]) -> String {
        let mut text = format!("match {}\n", self.match_id);
        for p in players {
            let name = if p.name.is_empty() { format!("Player{}", p.uin) } else { p.name.clone() };
            let _ = write!(
                text,
                "player uin={} key={} name={} observer={} owner={} exp={}",
                p.uin,
                hex(&self.key(p.uin)),
                hex(name.as_bytes()),
                u8::from(p.observer),
                u8::from(p.owner),
                p.experience
            );
            if let Some(camp) = p.camp {
                let _ = write!(text, " camp={camp}");
            }
            if let Some(items) = &p.items {
                let _ = write!(text, " items={}", items.iter().map(i32::to_string).collect::<Vec<_>>().join(","));
            }
            text.push('\n');
        }
        text
    }

    /// Register `players` on the dedicated server. An error means nobody may be sent there.
    pub fn send(&mut self, host: &str, port: u16, secret: &str, players: &[Entry]) -> io::Result<()> {
        let addr = (host, port).to_socket_addrs()?.next().ok_or_else(|| io::Error::other("no address"))?;
        let mut conn = TcpStream::connect_timeout(&addr, TIMEOUT)?;
        conn.set_read_timeout(Some(TIMEOUT))?;
        conn.set_write_timeout(Some(TIMEOUT))?;
        let mut aad = AAD.to_vec();
        aad.resize(AAD.len() + 16, 0);
        conn.read_exact(&mut aad[AAD.len()..])?;
        let iv = random::<12>();
        let cipher = Aes256Gcm::new_from_slice(&Sha256::digest(secret.as_bytes())).expect("32-byte key");
        let sealed = cipher
            .encrypt(&Nonce::from(iv), Payload { msg: self.message(players).as_bytes(), aad: &aad })
            .map_err(|_| io::Error::other("encryption failed"))?;
        let mut out = u32::try_from(sealed.len()).map_err(io::Error::other)?.to_le_bytes().to_vec();
        out.extend(iv);
        out.extend(sealed);
        conn.write_all(&out)?;
        let mut reply = String::new();
        BufReader::new(conn.take(64)).read_line(&mut reply)?;
        if reply.trim() == format!("OK {}", players.len()) { Ok(()) } else { Err(io::Error::other(format!("server answered {:?}", reply.trim()))) }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A stand-in for the Linux server: takes `count` messages and returns their texts.
    pub(crate) fn fake_server(secret: &'static str, count: usize) -> (u16, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let thread = std::thread::spawn(move || {
            (0..count)
                .map(|_| {
                    let (mut c, _) = listener.accept().unwrap();
                    let mut aad = AAD.to_vec();
                    aad.extend([7; 16]);
                    c.write_all(&aad[AAD.len()..]).unwrap();
                    let (mut size, mut iv) = ([0; 4], [0; 12]);
                    c.read_exact(&mut size).unwrap();
                    c.read_exact(&mut iv).unwrap();
                    let mut sealed = vec![0; u32::from_le_bytes(size) as usize];
                    c.read_exact(&mut sealed).unwrap();
                    let cipher = Aes256Gcm::new_from_slice(&Sha256::digest(secret.as_bytes())).unwrap();
                    let text = cipher.decrypt(&Nonce::from(iv), Payload { msg: &sealed, aad: &aad });
                    let text = text.map(|t| String::from_utf8(t).unwrap());
                    let players = text.as_ref().map(|t| t.lines().count() - 1);
                    writeln!(c, "{}", players.map_or("ERR secret".into(), |n| format!("OK {n}"))).unwrap();
                    text.unwrap_or_default()
                })
                .collect()
        });
        (port, thread)
    }

    #[test]
    fn message_and_wrong_secret() {
        let (port, server) = fake_server("the-right-secret-1", 2);
        let ana = Entry { uin: 10001, name: "Ana".into(), camp: Some(1), owner: true, experience: 5, items: Some(vec![100001, 7]), ..Default::default() };
        let mut t = MatchTickets::default();
        t.send("127.0.0.1", port, "the-right-secret-1", std::slice::from_ref(&ana)).unwrap();
        assert!(t.send("127.0.0.1", port, "another-secret-123", &[ana]).is_err());
        let texts = server.join().unwrap();
        let key = hex(&t.key(10001));
        assert_eq!(texts[0], format!("match {}\nplayer uin=10001 key={key} name=416e61 observer=0 owner=1 exp=5 camp=1 items=100001,7\n", t.match_id));
        assert_ne!(t.key(10001), t.key(10002));
    }

    /// Against the Linux server's own code: `ticket_store_test serve PORT SECRET`, then set AF_TICKET_TEST=PORT:SECRET.
    #[test]
    fn linux_server_accepts_the_message() {
        let Ok(target) = std::env::var("AF_TICKET_TEST") else { return };
        let (port, secret) = target.split_once(':').unwrap();
        let p = Entry { uin: 10001, name: "Ana".into(), ..Default::default() };
        MatchTickets::default().send("127.0.0.1", port.parse().unwrap(), secret, std::slice::from_ref(&p)).unwrap();
        assert!(MatchTickets::default().send("127.0.0.1", port.parse().unwrap(), "wrong-secret-12345", &[p]).is_err());
    }
}
