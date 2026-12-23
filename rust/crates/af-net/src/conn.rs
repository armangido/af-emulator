//! One TGame TPDU connection (ROLE 65005 or ZONE 65006), as a pure state machine.
//!
//! ```text
//! client                              server
//! AUTH (ticket) or RELAY (resume)  ->
//!                                  <- SYN      E_k(randstr)
//! SYNACK E_k(randstr)              ->
//!                                  <- IDENT    E_k(TPDUIdentInfo)      (RELAY only)
//!                                  <- CHGSKEY  E_k(new key)
//! data (cmd 00)  E_new(seq || app) ->
//!                                  <- cmd 00 / 02  E_new(app)
//! ```
//!
//! `k` is the AP session key the ticket maps to (AUTH) or the saved transport key (RELAY).
//! Feed it bytes with [`TgameConn::feed`]; it returns wire bytes to send and decrypted
//! application payloads for the zone/GEO layer, which answers through [`TgameConn::seal`].

use std::net::IpAddr;

use crate::crypto::{Mode, random_bytes};
use crate::sessions::SessionStore;
use crate::tpdu::{self, Frame, TpduError, cmd};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// Bytes to write to the socket, in order.
    Wire(Vec<u8>),
    /// The transport is up for this UIN. `resume` carries the client's sequence when this
    /// connection is a RELAY after a client restart.
    Ready { uin: u32, resume: Option<u32> },
    /// One decrypted upstream payload (`u32 seq || app frame`).
    App(Vec<u8>),
    /// The client asked to stop.
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    AwaitAuth,
    AwaitSynAck,
    Ready,
}

#[derive(Debug, thiserror::Error)]
pub enum ConnError {
    #[error(transparent)]
    Tpdu(#[from] TpduError),
    #[error("session store: {0}")]
    Store(#[from] crate::sessions::SessionError),
    #[error("{0}")]
    Refused(String),
}

pub struct TgameConn {
    ip: IpAddr,
    phase: Phase,
    mode: Mode,
    key: [u8; 16],
    ticket: Option<String>,
    uin: u32,
    relay: Option<tpdu::Relay>,
    buf: Vec<u8>,
}

/// Characters ProtocalHandler uses for its own generated keys (`TGAME_KEY_ALPHABET`).
const KEY_ALPHABET: &[u8] = b"ABCDEFGHIJKMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789";

fn new_transport_key() -> [u8; 16] {
    let r = random_bytes::<16>();
    std::array::from_fn(|i| KEY_ALPHABET[usize::from(r[i]) % KEY_ALPHABET.len()])
}

impl TgameConn {
    pub fn new(ip: IpAddr) -> Self {
        Self { ip, phase: Phase::AwaitAuth, mode: Mode::Mode3, key: [0; 16], ticket: None, uin: 0, relay: None, buf: Vec::new() }
    }

    pub fn uin(&self) -> u32 {
        self.uin
    }

    pub fn is_ready(&self) -> bool {
        self.phase == Phase::Ready
    }

    /// Ticket of this session (used to refresh its expiry).
    pub fn ticket(&self) -> Option<&str> {
        self.ticket.as_deref()
    }

    /// Encrypt one downstream application frame (already encoded, no sequence prefix).
    /// `notify` selects TPDU cmd 02, which the client delivers for unsolicited pushes.
    pub fn seal(&self, app: &[u8], notify: bool) -> Vec<u8> {
        tpdu::build_data(if notify { cmd::QUEINFO } else { cmd::NONE }, self.mode, &self.key, app)
    }

    pub fn feed(&mut self, bytes: &[u8], store: &SessionStore) -> Result<Vec<Output>, ConnError> {
        self.buf.extend_from_slice(bytes);
        let frames = tpdu::split_stream(&mut self.buf)?;
        let mut out = Vec::new();
        for raw in frames {
            let f = Frame::parse(&raw)?;
            self.on_frame(f, store, &mut out)?;
            if out.last() == Some(&Output::Closed) {
                break;
            }
        }
        Ok(out)
    }

    fn on_frame(&mut self, f: Frame, store: &SessionStore, out: &mut Vec<Output>) -> Result<(), ConnError> {
        match (self.phase, f.cmd) {
            (Phase::AwaitAuth, cmd::AUTH) => {
                let a = tpdu::parse_ap_auth(&f)?;
                let ticket = String::from_utf8_lossy(&a.ticket).into_owned();
                let Some(tc) = store.ticket_crypto(&ticket, a.uin, self.ip)? else {
                    return Err(ConnError::Refused(format!("no live ticket for UIN {} from {}", a.uin, self.ip)));
                };
                self.mode = tc.mode;
                self.key = tc.key;
                self.uin = a.uin;
                self.ticket = Some(ticket);
                out.push(Output::Wire(tpdu::build_syn(self.mode, &self.key)));
                self.phase = Phase::AwaitSynAck;
            }
            (Phase::AwaitAuth, cmd::RELAY) => {
                let candidates = store.resumable_for_ip(self.ip)?;
                let matches: Vec<_> = candidates
                    .into_iter()
                    .filter_map(|c| tpdu::parse_relay(&f, &c.transport_key).ok().filter(|r| r.uin == c.uin).map(|r| (c, r)))
                    .collect();
                let mut uins: Vec<u32> = matches.iter().map(|(c, _)| c.uin).collect();
                uins.sort_unstable();
                uins.dedup();
                if uins.len() != 1 {
                    return Err(ConnError::Refused(format!("RELAY from {} matched {} accounts", self.ip, uins.len())));
                }
                // Candidates come newest first.
                let (c, r) = matches.into_iter().next().expect("one match");
                store.touch(&c.ticket, c.uin, self.ip)?;
                self.mode = c.mode;
                self.key = c.transport_key;
                self.uin = c.uin;
                self.ticket = Some(c.ticket);
                self.relay = Some(r);
                out.push(Output::Wire(tpdu::build_syn(self.mode, &self.key)));
                self.phase = Phase::AwaitSynAck;
            }
            (Phase::AwaitAuth, other) => {
                return Err(ConnError::Refused(format!("TPDU cmd {other:#04x} before AUTH")));
            }
            (Phase::AwaitSynAck, cmd::SYNACK) => {
                tpdu::check_synack(&f, self.mode, &self.key)?;
                if let Some(r) = &self.relay {
                    out.push(Output::Wire(tpdu::build_ident(self.mode, &self.key, &r.ident)));
                }
                let new_key = new_transport_key();
                out.push(Output::Wire(tpdu::build_chgskey(self.mode, &self.key, &new_key)));
                self.key = new_key;
                self.phase = Phase::Ready;
                if let Some(t) = &self.ticket {
                    store.save_transport_key(t, self.uin, self.ip, &new_key, self.mode)?;
                }
                out.push(Output::Ready { uin: self.uin, resume: self.relay.as_ref().map(|r| r.client_seq) });
            }
            (_, cmd::STOP) => out.push(Output::Closed),
            (_, cmd::SYN | cmd::SYNACK | cmd::AUTH | cmd::RELAY | cmd::CHGSKEY | cmd::IDENT) => {
                return Err(ConnError::Refused(format!("unexpected TPDU cmd {:#04x} in {:?}", f.cmd, self.phase)));
            }
            // Data. The client may coalesce a data frame with its SYNACK; frames are handled in
            // order, so anything before the key change still decrypts with the old key.
            (_, _) => {
                if !f.body.is_empty() {
                    out.push(Output::App(tpdu::open_data(&f, self.mode, &self.key)?));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::mode3_encrypt;

    const PEM: &[u8] = b"-----BEGIN PRIVATE KEY-----\nonly HKDF input for the connection tests, more than 64 bytes long\n-----END PRIVATE KEY-----\n";

    fn ap_auth(uin: u32, ticket: &str) -> Vec<u8> {
        let mut ext = Vec::new();
        for v in [3u32, 0, 4, uin, 16] {
            ext.extend(v.to_be_bytes());
        }
        ext.extend_from_slice(ticket.as_bytes());
        Frame::build(cmd::AUTH, 4, &ext, &[])
    }

    fn synack(mode: Mode, key: &[u8; 16]) -> Vec<u8> {
        let enc = mode.encrypt(key, &tpdu::SYN_RAND);
        let mut ext = vec![enc.len() as u8];
        ext.extend(enc);
        Frame::build(cmd::SYNACK, 0, &ext, &[])
    }

    fn chgskey_key(frame: &[u8], mode: Mode, old: &[u8; 16]) -> [u8; 16] {
        let f = Frame::parse(frame).unwrap();
        assert_eq!(f.cmd, cmd::CHGSKEY);
        let n = usize::from(u16::from_be_bytes([f.head[2], f.head[3]]));
        mode.decrypt(old, &f.head[4..4 + n]).unwrap().try_into().unwrap()
    }

    fn wires(out: &[Output]) -> Vec<Vec<u8>> {
        out.iter().filter_map(|o| if let Output::Wire(w) = o { Some(w.clone()) } else { None }).collect()
    }

    #[test]
    fn auth_syn_chgskey_then_data_and_relay_resume() {
        let store = SessionStore::in_memory(PEM).unwrap();
        let ip: IpAddr = "192.168.1.20".parse().unwrap();
        let auth_key = *b"AP_SESSION_KEY16";
        let ticket = store.issue_ticket(10001, ip, &auth_key, Mode::Mode3).unwrap();

        let mut c = TgameConn::new(ip);
        let out = c.feed(&ap_auth(10001, &ticket), &store).unwrap();
        assert_eq!(wires(&out)[0][2], cmd::SYN);
        assert!(!c.is_ready());

        // SYNACK split across two reads.
        let stream = synack(Mode::Mode3, &auth_key);
        assert!(c.feed(&stream[..7], &store).unwrap().is_empty());
        let out = c.feed(&stream[7..], &store).unwrap();
        let w = wires(&out);
        assert_eq!(w.len(), 1, "no IDENT on a fresh login");
        let game_key = chgskey_key(&w[0], Mode::Mode3, &auth_key);
        assert!(game_key.iter().all(|b| KEY_ALPHABET.contains(b)));
        assert_eq!(out.last(), Some(&Output::Ready { uin: 10001, resume: None }));
        assert!(c.is_ready());

        let mut app = 5u32.to_be_bytes().to_vec();
        app.extend_from_slice(&[0x32, 0x43, 0xA0, 0x00, 0, 8, 0, 0]);
        let data = Frame::build(cmd::NONE, 0, &[], &mode3_encrypt(&game_key, &app));
        assert_eq!(c.feed(&data, &store).unwrap(), vec![Output::App(app.clone())]);
        let down = Frame::parse(&c.seal(b"\x32\x43\xa0\x01", false)).unwrap();
        assert_eq!(Mode::Mode3.decrypt(&game_key, &down.body).unwrap(), b"\x32\x43\xa0\x01");
        assert_eq!(Frame::parse(&c.seal(b"x", true)).unwrap().cmd, cmd::QUEINFO);

        // Client restarts: RELAY under the saved transport key.
        let mut hp = 10001u32.to_be_bytes().to_vec();
        let ident = [0x42u8; 20];
        hp.extend_from_slice(&ident);
        let he = mode3_encrypt(&game_key, &hp);
        let mut ext = Vec::new();
        for v in [3u32, 1, 0, he.len() as u32] {
            ext.extend(v.to_be_bytes());
        }
        ext.extend(he);
        let relay = Frame::build(cmd::RELAY, 0, &ext, &mode3_encrypt(&game_key, &9u32.to_be_bytes()));
        let mut r = TgameConn::new(ip);
        let out = r.feed(&relay, &store).unwrap();
        assert_eq!(wires(&out)[0][2], cmd::SYN);
        let out = r.feed(&synack(Mode::Mode3, &game_key), &store).unwrap();
        let w = wires(&out);
        assert_eq!(w.len(), 2);
        let idf = Frame::parse(&w[0]).unwrap();
        assert_eq!(idf.cmd, cmd::IDENT);
        assert_eq!(Mode::Mode3.decrypt(&game_key, &idf.head[4..]).unwrap(), ident);
        assert_eq!(out.last(), Some(&Output::Ready { uin: 10001, resume: Some(9) }));
    }

    #[test]
    fn refuses_unknown_ticket_and_wrong_ip() {
        let store = SessionStore::in_memory(PEM).unwrap();
        let ip: IpAddr = "10.1.1.1".parse().unwrap();
        let t = store.issue_ticket(10001, ip, b"AP_SESSION_KEY16", Mode::Mode3).unwrap();
        let mut c = TgameConn::new("10.1.1.2".parse().unwrap());
        assert!(matches!(c.feed(&ap_auth(10001, &t), &store), Err(ConnError::Refused(_))));
        let mut c = TgameConn::new(ip);
        assert!(c.feed(&ap_auth(10001, "0000000000000000"), &store).is_err());
        let mut c = TgameConn::new(ip);
        assert!(c.feed(&Frame::build(cmd::NONE, 0, &[], &[0u8; 16]), &store).is_err());
    }

    #[test]
    fn bad_synack_is_rejected() {
        let store = SessionStore::in_memory(PEM).unwrap();
        let ip: IpAddr = "10.1.1.1".parse().unwrap();
        let t = store.issue_ticket(10001, ip, b"AP_SESSION_KEY16", Mode::Mode3).unwrap();
        let mut c = TgameConn::new(ip);
        c.feed(&ap_auth(10001, &t), &store).unwrap();
        assert!(c.feed(&synack(Mode::Mode3, b"WRONG_KEY_16BYTE"), &store).is_err());
    }
}
