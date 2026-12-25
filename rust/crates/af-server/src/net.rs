//! TCP listeners: VERSION, AUTH, DIR, ROLE and ZONE. One thread per connection, like the
//! Python server; the zone service and session store sit behind mutexes.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use af_net::auth::{self, ApMessage, ServerKey};
use af_net::conn::{Output, TgameConn};
use af_net::crypto::{self, Mode};
use af_net::sessions::SessionStore;
use af_net::{dir, role};
use af_tdr::frame::ClientFrame;

use crate::lobby::{Client, geo_reply};
use crate::{ZoneError, ZoneService};

pub struct Shared {
    pub zone: Mutex<ZoneService>,
    pub sessions: Mutex<SessionStore>,
    pub key: ServerKey,
    limits: Mutex<Limits>,
}

#[derive(Default)]
struct Limits {
    total: u32,
    per_ip: HashMap<IpAddr, u32>,
}

/// Releases a connection slot when the handler returns.
struct Slot<'a> {
    shared: &'a Shared,
    ip: IpAddr,
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        let mut l = self.shared.limits.lock().unwrap_or_else(|e| e.into_inner());
        l.total = l.total.saturating_sub(1);
        if let Some(n) = l.per_ip.get_mut(&self.ip) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                l.per_ip.remove(&self.ip);
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("{0}")]
    Setup(String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl Shared {
    pub fn open(zone: ZoneService) -> Result<Arc<Self>, NetError> {
        let cfg = &zone.cfg.server;
        let pem = std::fs::read(&cfg.private_key).map_err(|e| NetError::Setup(format!("cannot read private key {}: {e}", cfg.private_key.display())))?;
        let key = ServerKey::from_pem(&String::from_utf8_lossy(&pem)).map_err(|e| NetError::Setup(e.to_string()))?;
        let sessions = SessionStore::open(&cfg.database, &pem).map_err(|e| NetError::Setup(format!("session store: {e}")))?;
        Ok(Arc::new(Self { zone: Mutex::new(zone), sessions: Mutex::new(sessions), key, limits: Mutex::new(Limits::default()) }))
    }

    fn zone(&self) -> std::sync::MutexGuard<'_, ZoneService> {
        self.zone.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn sessions(&self) -> std::sync::MutexGuard<'_, SessionStore> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn acquire(&self, ip: IpAddr) -> Option<Slot<'_>> {
        let (max, max_ip) = {
            let z = self.zone();
            (z.cfg.server.max_connections, z.cfg.server.max_connections_per_ip)
        };
        let mut l = self.limits.lock().unwrap_or_else(|e| e.into_inner());
        let per = l.per_ip.get(&ip).copied().unwrap_or(0);
        if l.total >= max || per >= max_ip {
            return None;
        }
        l.total += 1;
        *l.per_ip.entry(ip).or_default() += 1;
        Some(Slot { shared: self, ip })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Version,
    Auth,
    Dir,
    Role,
    Zone,
    Dsm,
}

impl Service {
    fn label(self) -> &'static str {
        match self {
            Self::Version => "VERSION",
            Self::Auth => "AUTH",
            Self::Dir => "DIR",
            Self::Role => "ROLE",
            Self::Zone => "ZONE",
            Self::Dsm => "DSM (synthetic)",
        }
    }
}

/// Bind every listener and serve until the process exits.
pub fn serve(shared: Arc<Shared>) -> Result<(), NetError> {
    let (bind, ports) = {
        let z = shared.zone();
        TRACE.store(z.cfg.logging.level.eq_ignore_ascii_case("debug"), std::sync::atomic::Ordering::Relaxed);
        let n = &z.cfg.network;
        (
            z.cfg.server.bind,
            [(Service::Version, n.version_port), (Service::Auth, n.auth_port), (Service::Dir, n.dir_port), (Service::Role, n.role_port), (Service::Zone, n.zone_port)],
        )
    };
    let mut listeners = Vec::new();
    for (svc, port) in ports {
        let listener = TcpListener::bind((bind, port)).map_err(|e| NetError::Setup(format!("cannot listen on {bind}:{port} for {}: {e}", svc.label())))?;
        eprintln!("[af-server] {} listening on {bind}:{port}", svc.label());
        listeners.push((svc, listener));
    }
    let dsm = shared.zone().cfg.dsm.clone();
    if dsm.enabled && dsm.synthetic_tcp {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, dsm.port))?;
        eprintln!("[af-server] synthetic DSM listening on {}", listener.local_addr()?);
        listeners.push((Service::Dsm, listener));
    }
    for t in spawn_listeners(shared, listeners) {
        let _ = t.join();
    }
    Ok(())
}

/// Start an accept thread per already-bound listener.
pub fn spawn_listeners(shared: Arc<Shared>, listeners: Vec<(Service, TcpListener)>) -> Vec<std::thread::JoinHandle<()>> {
    listeners
        .into_iter()
        .map(|(svc, listener)| {
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || accept_loop(listener, svc, shared))
        })
        .collect()
}

fn accept_loop(listener: TcpListener, svc: Service, shared: Arc<Shared>) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let Ok(peer) = stream.peer_addr() else { continue };
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || {
            let Some(_slot) = shared.acquire(peer.ip()) else {
                eprintln!("[af-server] {} refused {peer}: connection limit", svc.label());
                return;
            };
            let _ = stream.set_nodelay(true);
            let r = match svc {
                Service::Dsm => {
                    // Release the zone mutex before reading. A room can be
                    // waiting for its settings response on the same socket.
                    let (dsm, timeout) = {
                        let z = shared.zone();
                        (z.dsm.clone(), Duration::from_millis(z.cfg.dsm.response_timeout_ms.into()))
                    };
                    dsm.serve(stream, timeout)
                }
                Service::Version => handle_version(stream),
                Service::Auth => handle_auth(stream, peer, &shared),
                Service::Dir => handle_dir(stream, &shared),
                Service::Role | Service::Zone => handle_tgame(stream, peer, svc, &shared),
            };
            if let Err(e) = r {
                eprintln!("[af-server] {} {peer}: {e}", svc.label());
            }
        });
    }
}

fn read_exact_timeout(s: &mut TcpStream, n: usize, timeout: Duration) -> io::Result<Vec<u8>> {
    s.set_read_timeout(Some(timeout))?;
    let mut buf = vec![0u8; n];
    s.read_exact(&mut buf)?;
    Ok(buf)
}

fn handle_version(mut s: TcpStream) -> io::Result<()> {
    let req = read_exact_timeout(&mut s, auth::VERSION_REQUEST_LEN, Duration::from_secs(6))?;
    let rsp = auth::version_response(&req).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    s.write_all(&rsp)
}

fn handle_dir(mut s: TcpStream, shared: &Shared) -> io::Result<()> {
    let req = read_exact_timeout(&mut s, dir::REQUEST_LEN, Duration::from_secs(10))?;
    let (name, host, port, version) = {
        let z = shared.zone();
        (z.cfg.server.name.clone(), z.cfg.server.host.to_string(), z.cfg.network.role_port, z.cfg.server.game_version.clone())
    };
    let c = dir::DirConfig { server_name: &name, host: &host, role_port: port, game_version: &version };
    let rsp = dir::response(&req, &c).expect("request length checked");
    s.write_all(&rsp)
}

fn read_ap_frame(s: &mut TcpStream, timeout: Duration) -> io::Result<Vec<u8>> {
    let head = read_exact_timeout(s, 6, timeout)?;
    if &head[..4] != b"HNNW" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "AP frame without HNNW magic"));
    }
    let n = usize::from(u16::from_be_bytes([head[4], head[5]]));
    if n == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "empty AP frame"));
    }
    read_exact_timeout(s, n, timeout)
}

fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

fn now_u32() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32)
}

fn handle_auth(mut s: TcpStream, peer: SocketAddr, shared: &Shared) -> io::Result<()> {
    let req = read_exact_timeout(&mut s, auth::AUTH_REQUEST_LEN, Duration::from_secs(10))?;
    let hs = auth::handshake(&shared.key, &req).map_err(invalid)?;
    s.write_all(&hs.response)?;
    let plain = crypto::ap_decrypt(&hs.aes_key, &read_ap_frame(&mut s, Duration::from_secs(15))?).map_err(invalid)?;
    let msg = ApMessage::parse(&plain).map_err(invalid)?;
    let reject = |s: &mut TcpStream, why: &str| -> io::Result<()> {
        let p = auth::result_plaintext(msg.seq, 0, b"", 1, why, now_u32());
        s.write_all(&auth::ap_frame(&hs.aes_key, &p).map_err(invalid)?)
    };
    if msg.cmd != auth::AP_CMD_VERIFY {
        eprintln!("[af-server] AUTH {peer}: expected AP cmd 3, got {}", msg.cmd);
        return reject(&mut s, "Invalid AP request.");
    }
    let (login, token) = match auth::parse_verify(&msg.body) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[af-server] AUTH {peer}: {e}");
            return reject(&mut s, "Invalid account, password, or account state.");
        }
    };
    if !shared.zone().cfg.features.enable_accounts {
        eprintln!("[af-server] AUTH {peer}: login {login:?} refused, accounts are disabled in server.toml");
        return reject(&mut s, "Accounts are disabled on this server.");
    }
    let mut account = shared.sessions().verify_ap_credential(&login, &token).map_err(invalid)?;
    if account.is_none() && shared.zone().cfg.features.auto_register && !shared.sessions().account_exists(&login).map_err(invalid)? {
        match shared.sessions().register_from_ap(&login, &token, peer.ip()) {
            Ok(a) => {
                eprintln!("[af-server] AUTH {peer}: auto-registered {login:?} as uin {}", a.uin);
                account = Some(a);
            }
            Err(e) => eprintln!("[af-server] AUTH {peer}: auto-register {login:?} failed: {e}"),
        }
    }
    let Some(account) = account else {
        eprintln!("[af-server] AUTH {peer}: login {login:?} rejected");
        return reject(&mut s, "Invalid account, password, or account state.");
    };
    let ticket = match shared.sessions().issue_ticket(account.uin, peer.ip(), &hs.aes_key, Mode::Mode3) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[af-server] AUTH {peer}: ticket for {login:?} failed: {e}");
            return reject(&mut s, "Server login initialization failed.");
        }
    };
    eprintln!("[af-server] AUTH {peer}: login {login:?} -> uin {}", account.uin);
    let p = auth::result_plaintext(msg.seq, account.uin, ticket.as_bytes(), 0, "", now_u32());
    s.write_all(&auth::ap_frame(&hs.aes_key, &p).map_err(invalid)?)?;
    // The client acknowledges with AP cmd 5; it is informational.
    if let Ok(c) = read_ap_frame(&mut s, Duration::from_secs(10))
        && let Ok(ack) = crypto::ap_decrypt(&hs.aes_key, &c)
        && let Ok(m) = ApMessage::parse(&ack)
        && m.cmd != auth::AP_CMD_ACK
    {
        eprintln!("[af-server] AUTH {peer}: unexpected AP cmd {} after the result", m.cmd);
    }
    Ok(())
}

/// Takes a zone player out of their room when the connection ends, however it ends.
struct RoomGuard<'a> {
    shared: &'a Shared,
    uin: Option<u32>,
}

impl Drop for RoomGuard<'_> {
    fn drop(&mut self) {
        if let Some(uin) = self.uin
            && let Ok(mut z) = self.shared.zone.lock()
        {
            z.on_disconnect(uin);
        }
    }
}

/// Send what other players' room actions queued for this player.
fn flush_outbox(s: &mut TcpStream, conn: &TgameConn, shared: &Shared, uin: Option<u32>) -> io::Result<()> {
    let Some(uin) = uin else { return Ok(()) };
    let frames = shared.zone().rooms.take_outbox(uin);
    send_frames(s, conn, &frames)
}

fn handle_tgame(mut s: TcpStream, peer: SocketAddr, svc: Service, shared: &Shared) -> io::Result<()> {
    let (idle_close, host, zone_port, expire_every) = {
        let z = shared.zone();
        (z.cfg.server.idle_close, z.cfg.server.host, z.cfg.network.zone_port, z.cfg.inventory.expire_check_seconds)
    };
    let pre_auth_timeout = Duration::from_secs_f64(idle_close.max(5.0));
    let session_timeout = Duration::from_secs(if svc == Service::Zone { 3600 } else { 120 });
    s.set_read_timeout(Some(Duration::from_secs(1)))?;
    let mut conn = TgameConn::new(peer.ip());
    let mut client: Option<Client> = None;
    let mut first = true;
    let started = Instant::now();
    let mut last_rx = Instant::now();
    let mut last_expiry = Instant::now();
    let mut last_touch = Instant::now();
    let mut buf = [0u8; 16 * 1024];
    let mut guard = RoomGuard { shared, uin: None };
    loop {
        flush_outbox(&mut s, &conn, shared, guard.uin)?;
        let n = match s.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                let limit = if conn.is_ready() { session_timeout } else { pre_auth_timeout };
                if last_rx.elapsed() > limit || started.elapsed() > Duration::from_secs(12 * 3600) {
                    return Ok(());
                }
                if let Some(c) = client.as_mut()
                    && let Some(sess) = c.session.as_mut()
                    && last_expiry.elapsed() >= Duration::from_secs(expire_every.max(1))
                {
                    last_expiry = Instant::now();
                    let frames = shared.zone().tick_expiry(sess).unwrap_or_default();
                    send_frames(&mut s, &conn, &frames)?;
                }
                continue;
            }
            Err(e) => return Err(e),
        };
        last_rx = Instant::now();
        let data = &buf[..n];
        if first && svc == Service::Role && role::looks_like_tcls(data) {
            return handle_tcls_role(s, peer, data.to_vec());
        }
        first = false;
        let outs = {
            let store = shared.sessions();
            conn.feed(data, &store).map_err(invalid)?
        };
        for o in outs {
            match o {
                Output::Wire(w) => s.write_all(&w)?,
                Output::Closed => return Ok(()),
                Output::Ready { uin, resume } => {
                    eprintln!("[af-server] {} {peer}: transport up for uin {uin}{}", svc.label(), if resume.is_some() { " (resumed)" } else { "" });
                    let mut c = Client::new(uin);
                    let frames = shared.zone().on_transport_ready(&mut c, resume.is_some()).map_err(invalid)?;
                    send_frames(&mut s, &conn, &frames)?;
                    if svc == Service::Zone {
                        guard.uin = Some(uin);
                        shared.zone().on_connect(uin);
                    }
                    client = Some(c);
                }
                Output::App(plain) => {
                    let req = match ClientFrame::decode(&plain) {
                        Ok(r) => r,
                        Err(e) => {
                            eprintln!("[af-server] {} {peer}: undecodable app frame ({e})", svc.label());
                            continue;
                        }
                    };
                    if trace() {
                        eprintln!("[af-server] {} uin {} <- {:#06x} ({} bytes)", svc.label(), conn.uin(), req.frame.cmd, req.frame.body.len());
                    }
                    let frames = match geo_reply(host, zone_port, &req) {
                        Ok(Some(f)) => Ok(vec![f]),
                        Ok(None) => match client.as_mut() {
                            Some(c) => shared.zone().handle_client(c, &req),
                            None => Err(ZoneError::Unhandled(req.frame.cmd)),
                        },
                        Err(e) => Err(e),
                    };
                    match frames {
                        Ok(f) => send_frames(&mut s, &conn, &f)?,
                        Err(ZoneError::Unhandled(cmd)) => eprintln!("[af-server] {} {peer}: command {cmd:#06x} is not ported yet", svc.label()),
                        Err(e) => eprintln!("[af-server] {} {peer}: {e}", svc.label()),
                    }
                }
            }
        }
        if conn.is_ready()
            && last_touch.elapsed() > Duration::from_secs(60)
            && let Some(t) = conn.ticket()
        {
            last_touch = Instant::now();
            let _ = shared.sessions().touch(t, conn.uin(), peer.ip());
        }
    }
}

/// `[logging] level = "debug"` prints every zone/GEO message ID in and out, for live tests.
static TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn trace() -> bool {
    TRACE.load(std::sync::atomic::Ordering::Relaxed)
}

fn send_frames(s: &mut TcpStream, conn: &TgameConn, frames: &[af_tdr::frame::AppFrame]) -> io::Result<()> {
    for f in frames {
        if trace() {
            eprintln!("[af-server] uin {} -> {:#06x} ({} bytes)", conn.uin(), f.cmd, f.body.len());
        }
        let app = f.encode().map_err(invalid)?;
        s.write_all(&conn.seal(&app, false))?;
    }
    Ok(())
}

/// The launcher's TACC role query: one AUTH frame in, one PLAIN frame out.
fn handle_tcls_role(mut s: TcpStream, peer: SocketAddr, mut data: Vec<u8>) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut buf = [0u8; 4096];
    while role::frame_len(&data).is_none() {
        let n = s.read(&mut buf)?;
        if n == 0 || data.len() > 64 * 1024 {
            return Ok(());
        }
        data.extend_from_slice(&buf[..n]);
    }
    let a = role::parse_auth(&data).map_err(invalid)?;
    eprintln!("[af-server] ROLE {peer}: launcher role query for uin {}", a.uin);
    let pkg = role::tacc_response(a.uin, dir::LEAF_ID, now_u32());
    s.write_all(&role::plain_frame(&pkg))?;
    // The launcher may close or keep the socket open briefly.
    s.set_read_timeout(Some(Duration::from_secs(120)))?;
    while s.read(&mut buf).map(|n| n > 0).unwrap_or(false) {}
    Ok(())
}
