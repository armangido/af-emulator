//! Whole login over real sockets: VERSION, AUTH, DIR, the GEO zone list on ROLE, then ZONE
//! with first-nickname creation, the profile publish, an inventory change and a RELAY resume.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use af_net::client::{AuthClient, TgameClient, ap_verify_frame, generate_pem, parse_ap_result};
use af_net::sessions::SessionStore;
use af_net::tpdu::{Frame, cmd as tcmd};
use af_proto::geo::{self, PingInfo, ReqZoneList, ResPingList, ResZoneList};
use af_proto::ids::{cmd, err, location, prop_op};
use af_proto::login::{self, cmd as lcmd, login_err};
use af_proto::*;
use af_tdr::frame::AppFrame;

use crate::net::{Service, Shared, spawn_listeners};
use crate::tests::{COMMS, ITEMS};
use crate::ZoneService;

struct Harness {
    ports: [u16; 5],
    pem: String,
    _dir: TempDir,
}

struct TempDir(std::path::PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn start() -> Harness {
    let dir = std::env::temp_dir().join(format!("af-e2e-{}-{}", std::process::id(), af_net::crypto::random_bytes::<4>().iter().map(|b| format!("{b:02x}")).collect::<String>()));
    std::fs::create_dir_all(&dir).unwrap();
    let pem = generate_pem();
    std::fs::write(dir.join("key.pem"), &pem).unwrap();
    let svcs = [Service::Version, Service::Auth, Service::Dir, Service::Role, Service::Zone];
    let listeners: Vec<(Service, TcpListener)> = svcs.iter().map(|s| (*s, TcpListener::bind("127.0.0.1:0").unwrap())).collect();
    let ports: [u16; 5] = std::array::from_fn(|i| listeners[i].1.local_addr().unwrap().port());
    let toml = format!(
        "[game]\nverify_protocol = \"off\"\n[server]\nhost = \"127.0.0.1\"\ndatabase = '{}'\nprivate_key = '{}'\nidle_close = 10.0\n\
         [network]\nversion_port = {}\nauth_port = {}\ndir_port = {}\nrole_port = {}\nzone_port = {}\n",
        dir.join("db.sqlite3").display(),
        dir.join("key.pem").display(),
        ports[0],
        ports[1],
        ports[2],
        ports[3],
        ports[4]
    );
    let cfg = af_config::ServerToml::parse(&toml).unwrap();
    let catalog = af_catalog::Catalog::from_plaintext(ITEMS, COMMS).unwrap();
    let mut accounts = SessionStore::open(&dir.join("db.sqlite3"), pem.as_bytes()).unwrap();
    accounts.pbkdf2_iterations = 1000;
    assert_eq!(accounts.create_account("Tester", "hunter2hunter2").unwrap().uin, 10001);
    let zone = ZoneService::new(cfg, catalog, af_store::Store::in_memory().unwrap());
    let shared = Shared::open(zone).unwrap();
    spawn_listeners(shared, listeners);
    Harness { ports, pem, _dir: TempDir(dir) }
}

fn connect(port: u16) -> TcpStream {
    let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s
}

fn read_n(s: &mut TcpStream, n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    s.read_exact(&mut b).unwrap();
    b
}

/// Read until `want` whole TPDUs have arrived.
fn recv(s: &mut TcpStream, c: &mut TgameClient, want: usize) -> Vec<Frame> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    while out.len() < want {
        let n = s.read(&mut buf).unwrap();
        assert!(n > 0, "server closed after {} of {want} frames", out.len());
        out.extend(c.frames(&buf[..n]).unwrap());
    }
    assert_eq!(out.len(), want, "more frames than expected");
    out
}

fn recv_apps(s: &mut TcpStream, c: &mut TgameClient, want: usize) -> Vec<AppFrame> {
    let frames = recv(s, c, want);
    frames.iter().map(|f| AppFrame::decode(&c.open(f).unwrap()).unwrap()).collect()
}

fn send<M: Message>(s: &mut TcpStream, c: &TgameClient, seq: u32, m: &M) {
    s.write_all(&c.data(seq, &m.frame().unwrap().encode().unwrap())).unwrap();
}

fn send_raw(s: &mut TcpStream, c: &TgameClient, seq: u32, cmd: u16, body: &[u8]) {
    s.write_all(&c.data(seq, &AppFrame::zone(cmd, body.to_vec()).encode().unwrap())).unwrap();
}

/// Run AUTH/RELAY -> SYN -> SYNACK -> [IDENT] -> CHGSKEY. Returns the frames seen between the
/// SYN and the CHGSKEY, and any data frames that arrived in the same read after the CHGSKEY.
fn handshake(s: &mut TcpStream, c: &mut TgameClient, first: &[u8]) -> (Vec<Frame>, Vec<AppFrame>) {
    s.write_all(first).unwrap();
    let syn = recv(s, c, 1);
    s.write_all(&c.synack(&encode_frame(&syn[0])).unwrap()).unwrap();
    let mut before = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = s.read(&mut buf).unwrap();
        assert!(n > 0, "server closed during the handshake");
        let mut frames = c.frames(&buf[..n]).unwrap().into_iter();
        while let Some(f) = frames.next() {
            if f.cmd == tcmd::CHGSKEY {
                c.chgskey(&encode_frame(&f)).unwrap();
                let after = frames.map(|f| AppFrame::decode(&c.open(&f).unwrap()).unwrap()).collect();
                return (before, after);
            }
            before.push(f);
        }
    }
}

fn encode_frame(f: &Frame) -> Vec<u8> {
    Frame::build(f.cmd, f.enc_head_len, &f.head, &f.body)
}

#[test]
fn full_login_first_nickname_inventory_and_resume() {
    let h = start();
    let [p_version, p_auth, p_dir, p_role, p_zone] = h.ports;

    // VERSION
    let mut v = connect(p_version);
    let mut req = vec![0x11u8; 65];
    req[0..4].copy_from_slice(&65u32.to_be_bytes());
    v.write_all(&req).unwrap();
    let r = read_n(&mut v, 65);
    assert_eq!((r[22], r[23], r[26], r[27]), (0, 0, 0, 0));

    // AUTH: wrong password first, then the right one.
    let login = |password: &str| -> (u32, u32, String, [u8; 16]) {
        let mut a = connect(p_auth);
        let ac = AuthClient::new(&h.pem).unwrap();
        a.write_all(&ac.request()).unwrap();
        let head = read_n(&mut a, 6);
        let body_len = usize::from(u16::from_be_bytes([head[4], head[5]]));
        let mut rsp = head.clone();
        rsp.extend(read_n(&mut a, 8 + body_len));
        let key = ac.finish(&rsp).unwrap();
        a.write_all(&ap_verify_frame(&key, 1, "tester", password)).unwrap();
        let fh = read_n(&mut a, 6);
        let n = usize::from(u16::from_be_bytes([fh[4], fh[5]]));
        let mut frame = fh.clone();
        frame.extend(read_n(&mut a, n));
        let (code, uin, ticket) = parse_ap_result(&key, &frame).unwrap();
        (code, uin, ticket, key)
    };
    let (code, uin, ticket, _) = login("wrong-password");
    assert_eq!((code, uin, ticket.as_str()), (1, 0, ""));
    let (code, uin, ticket, ap_key) = login("hunter2hunter2");
    assert_eq!((code, uin), (0, 10001));
    assert_eq!(ticket.len(), 16);

    // DIR
    let mut d = connect(p_dir);
    d.write_all(&[0u8; 26]).unwrap();
    let head = read_n(&mut d, 26);
    let body = read_n(&mut d, u32::from_be_bytes(head[4..8].try_into().unwrap()) as usize);
    assert!(String::from_utf8_lossy(&body).contains(&format!("127.0.0.1:{p_role};")));

    // ROLE: GEO ping and zone list.
    let mut role = connect(p_role);
    let mut rc = TgameClient::new(ap_key);
    assert_eq!(handshake(&mut role, &mut rc, &TgameClient::auth_frame(10001, &ticket)), (vec![], vec![]));
    role.write_all(&rc.data(1, &AppFrame::geo(geo::cmd::REQ_PINGLIST, vec![0, 0, 0, 0]).encode().unwrap())).unwrap();
    let a = recv_apps(&mut role, &mut rc, 1);
    assert_eq!((a[0].magic, a[0].cmd), (0x8202, geo::cmd::RES_PINGLIST));
    let ping = ResPingList::from_bytes(&a[0].body).unwrap();
    let zl = ReqZoneList { servers: vec![PingInfo { ping_ms: 3, ..ping.servers[0].clone() }], max_delay_ms: 1000 };
    role.write_all(&rc.data(2, &zl.frame().unwrap().encode().unwrap())).unwrap();
    let a = recv_apps(&mut role, &mut rc, 1);
    let zones = ResZoneList::from_bytes(&a[0].body).unwrap();
    assert_eq!(zones.zones[0].port, p_zone);
    assert_eq!(zones.zones[0].ipv4, 0x0100_007F);

    // ZONE: login of a brand-new account -> create-character flow.
    let mut z = connect(p_zone);
    let mut zc = TgameClient::new(ap_key);
    assert_eq!(handshake(&mut z, &mut zc, &TgameClient::auth_frame(10001, &ticket)), (vec![], vec![]));
    send(&mut z, &zc, 10, &login::ReqLogin { sub_channel_id: u32::MAX, ..Default::default() });
    let a = recv_apps(&mut z, &mut zc, 1);
    let res = login::ResLogin::from_bytes(&a[0].body).unwrap();
    assert_eq!(res.result, login_err::LIVE_FIRST_NICKNAME);
    // FF05 before a nickname exists publishes nothing.
    send(&mut z, &zc, 11, &login::NtfAntibotCliVer(9060));
    send(&mut z, &zc, 12, &login::ReqCheckNickname { nickname: "Sofia".into() });
    let a = recv_apps(&mut z, &mut zc, 1);
    assert_eq!((a[0].cmd, login::ResCheckNickname::from_bytes(&a[0].body).unwrap().0), (lcmd::RES_CHECK_NICKNAME, err::ZONE_SUCC));
    send(&mut z, &zc, 13, &login::ReqCreateAccount { nickname: "Sofia".into() });
    let a = recv_apps(&mut z, &mut zc, 2);
    assert_eq!(login::ResCreateAccount::from_bytes(&a[0].body).unwrap().0, err::ZONE_SUCC);
    let info = login::NtfPlayerInfo::from_bytes(&a[1].body).unwrap();
    assert_eq!((info.info.nickname.as_str(), info.info.cur_role_gid), ("Sofia", 0));
    send(&mut z, &zc, 14, &login::ReqChangeRole { regular_role_index: 0, rebel_role_index: 0 });
    // A147, A005, 3 x A006 (11 starter props), A005 with role, A00A wallet, A323 friend list, AB02 empty mailbox, FF13.
    let a = recv_apps(&mut z, &mut zc, 10);
    let cmds: Vec<u16> = a.iter().map(|f| f.cmd).collect();
    assert_eq!(
        cmds,
        vec![lcmd::RES_CHANGE_ROLE, lcmd::NTF_PLAYERINFO, cmd::NTF_PLAYERPROPS, cmd::NTF_PLAYERPROPS, cmd::NTF_PLAYERPROPS, lcmd::NTF_PLAYERINFO, cmd::NTF_UPDATEPLAYERPROPERTY, af_proto::friend::ZN2C_NtfSnsInfoList::CMD, af_proto::mail::ZN2C_NtfOfflineMsgList::CMD, lcmd::NTF_ZONE_HINTS]
    );
    let with_role = login::NtfPlayerInfo::from_bytes(&a[5].body).unwrap();
    assert_eq!(with_role.info.cur_role_gid, (10001u64 << 32) | 1);

    // Lobby basics.
    send(&mut z, &zc, 15, &login::ReqHeartbeat(0));
    send_raw(&mut z, &zc, 16, lcmd::REQ_MAINCHNLLIST, &[0, 0, 0, 0]);
    send_raw(&mut z, &zc, 17, lcmd::REQ_ZONECHANNEL_LIST, &1i32.to_be_bytes());
    send_raw(&mut z, &zc, 18, lcmd::REQ_PLMATCHSEASONTIME, &[0]);
    let a = recv_apps(&mut z, &mut zc, 4);
    assert_eq!(a.iter().map(|f| f.cmd).collect::<Vec<_>>(), vec![lcmd::RES_HEARTBEAT, lcmd::RES_MAINCHNLLIST, lcmd::RES_ZONECHANNEL_LIST, lcmd::RES_PLMATCHSEASONTIME]);
    assert_eq!(login::ResZoneChannelList::from_bytes(&a[2].body).unwrap().zones[0].port, p_zone);

    // Inventory over the real connection: take off the QBS09 from bag 1 slot 0.
    let qbs = (10001u64 << 32) | 4;
    send(&mut z, &zc, 19, &ReqPropOperation(PropOperation { operation: prop_op::TAKEOFF, subject_gid: qbs, target_gid: 0, location: location::BAG }));
    let a = recv_apps(&mut z, &mut zc, 2);
    assert_eq!(ResPropOperation::from_bytes(&a[0].body).unwrap().result, err::ZONE_SUCC);
    assert_eq!(a[1].cmd, cmd::NTF_PROPOPERATION);

    // Client restart: RELAY with the current transport key and its own identity.
    let mut hp = 10001u32.to_be_bytes().to_vec();
    hp.extend_from_slice(&[0x5au8; 20]);
    let he = zc.mode.encrypt(&zc.key, &hp);
    let mut ext = Vec::new();
    for v in [3u32, 1, 0, he.len() as u32] {
        ext.extend(v.to_be_bytes());
    }
    ext.extend(he);
    let relay = Frame::build(tcmd::RELAY, 0, &ext, &zc.mode.encrypt(&zc.key, &40u32.to_be_bytes()));
    drop(z);
    let mut z2 = connect(p_zone);
    let mut zc2 = TgameClient::new(zc.key);
    let (before_key, mut a) = handshake(&mut z2, &mut zc2, &relay);
    assert_eq!(before_key.len(), 1, "IDENT precedes CHGSKEY on resume");
    assert_eq!(before_key[0].cmd, tcmd::IDENT);
    if a.is_empty() {
        a = recv_apps(&mut z2, &mut zc2, 1);
    }
    let res = login::ResLogin::from_bytes(&a[0].body).unwrap();
    assert_eq!(res.result, err::ZONE_SUCC);
    send(&mut z2, &zc2, 41, &login::NtfAntibotCliVer(9060));
    let a = recv_apps(&mut z2, &mut zc2, 9);
    assert_eq!(a.first().unwrap().cmd, lcmd::NTF_PLAYERINFO);
    assert_eq!(a.last().unwrap().cmd, lcmd::NTF_ZONE_HINTS);
    // The take-off persisted: the QBS09 is now loose (owner 0) in the republished props.
    let props: Vec<PropInfo> = a.iter().filter(|f| f.cmd == cmd::NTF_PLAYERPROPS).flat_map(|f| NtfPlayerProps::from_bytes(&f.body).unwrap().props).collect();
    assert_eq!(props.iter().find(|p| p.gid == qbs).unwrap().owner_gid, 0);
}
