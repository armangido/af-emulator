use super::*;
use std::net::TcpListener;
use std::thread;
use std::time::Instant;

const WAIT: Duration = Duration::from_secs(3);

fn heartbeat(uid: i32, state: i32) -> DSDSMHeartBeat {
    DSDSMHeartBeat {
        ds_info: DSInfo {
            unique_id: uid,
            state: state as i8,
            ds_basic_info: DSBasicInfo {
                game_map: 22,
                game_mode: 2,
                port: 7812u16.swap_bytes(),
                max_player_num: 16,
                ..Default::default()
            },
            game_map: "test".into(),
            ..Default::default()
        },
    }
}

fn wait_for(mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < WAIT, "timeout waiting for synthetic DS");
        thread::sleep(Duration::from_millis(1));
    }
}

pub(crate) struct Synthetic {
    stream: TcpStream,
    task: thread::JoinHandle<io::Result<()>>,
}

impl Synthetic {
    pub(crate) fn connect(manager: &Dsm, uid: i32) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        let (incoming, _) = listener.accept().unwrap();
        let dsm = manager.clone();
        let task = thread::spawn(move || dsm.serve(incoming, WAIT));
        let bytes = packet(&heartbeat(uid, _DS_STATE_READY)).unwrap();
        stream.write_all(&bytes[..5]).unwrap();
        stream.write_all(&bytes[5..]).unwrap();
        wait_for(|| manager.servers().iter().any(|(d, _)| d.unique_id == uid));
        Self { stream, task }
    }
    pub(crate) fn send(&mut self, m: &impl Message) {
        self.stream.write_all(&packet(m).unwrap()).unwrap();
    }
    pub(crate) fn read<M: Message>(&mut self) -> M {
        let (cmd, bytes) = read_packet(&mut self.stream).unwrap();
        assert_eq!(cmd, M::CMD);
        M::from_bytes(&bytes).unwrap()
    }
    pub(crate) fn close(self) {
        self.stream.shutdown(Shutdown::Both).unwrap();
        assert_eq!(
            self.task.join().unwrap().unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }
}

#[test]
fn synthetic_only_by_explicit_opt_in() {
    let cfg =
        af_config::ServerToml::parse(include_str!("../../../../server.example.toml")).unwrap();
    assert!(!cfg.dsm.enabled && !cfg.dsm.synthetic_tcp);
    assert_eq!(cfg.dsm.port, 9002);
    for bad in [
        "",
        "synthetic_tcp=true",
        "response_timeout_ms=15",
        "synthetic_tcp=true\nresponse_timeout_ms=1\nport=0",
    ] {
        assert!(af_config::ServerToml::parse(&format!("[dsm]\nenabled=true\n{bad}")).is_err());
    }
}

#[test]
fn rules_use_only_supported_tg_game_fields() {
    for (kind, values) in [(1, [12, 0, 0]), (2, [0, 12, 0]), (3, [0, 0, 12])] {
        let s = MatchSettings {
            kind,
            value: 12,
            respawn_time: 4,
            ..Default::default()
        };
        let game = rules(&s).unwrap();
        assert_eq!(
            [game.time_limit, game.target_rounds, game.target_kills],
            values
        );
        assert_eq!(game.respawn_time, 4);
    }
    assert_eq!(
        rules(&MatchSettings::default()),
        Some(GameSettings::default())
    );
    for (kind, value, respawn_time) in [(0, 1, 0), (1, -1, 0), (2, 1, -1), (5, 1, 0)] {
        assert!(
            rules(&MatchSettings {
                kind,
                value,
                respawn_time,
                ..Default::default()
            })
            .is_none()
        );
    }
}

#[test]
fn controls_and_both_forward_directions_preserve_route_and_bits() {
    let manager = Dsm::default();
    let mut peer = Synthetic::connect(&manager, 11);
    let ds = manager.servers()[0].0;
    for (op, code) in [
        (Control::RestartGame, 1),
        (Control::Exit, 2),
        (Control::CheckRestartGame, 3),
    ] {
        manager.control(ds, op).unwrap();
        let ctl: DSM2DSControlInfo = peer.read();
        assert_eq!((ctl.unique_id, ctl.control_cmd), (11, code));
    }
    let route = Route {
        ds,
        lease_id: -1,
        game_room_key: u64::MAX,
        dsid: 123,
    };
    let bytes: Vec<_> = (0..4096).map(|x| x as u8).collect();
    assert!(manager.forward_to_ds(route, &[0; 4097]).is_err());
    manager.forward_to_ds(route, &bytes).unwrap();
    let mut f: DSMForwadingPacket = peer.read();
    assert_eq!(
        (f.buff_len, f.unique_id, f.game_room_key, f.lease_id, f.dsid),
        (4096, 11, u64::MAX, -1, 123)
    );
    let (tx, rx) = mpsc::channel();
    manager.on_forward(move |r, b| tx.send((r, b.to_owned())).unwrap());
    f.unique_id = 12;
    peer.send(&f);
    f.unique_id = 11;
    peer.send(&f);
    assert_eq!(rx.recv_timeout(WAIT).unwrap(), (route, bytes));
    peer.send(&heartbeat(12, _DS_STATE_READY));
    wait_for(|| manager.servers()[0].0.unique_id == 12);
    assert!(manager.forward_to_ds(route, &[]).is_err());
    peer.close();
    assert!(manager.servers().is_empty());
}

#[test]
fn reject_bad_headers_counts_and_wrong_direction() {
    let mut b = packet(&DSM2DSControlInfo {
        unique_id: 4,
        control_cmd: 1,
    })
    .unwrap();
    assert_eq!(&b[..8], &[0x32, 0x43, 0, 3, 0, 8, 0, 8]);
    for (at, bad) in [(0, 0), (5, 7), (6, 0xff)] {
        let mut malformed = b.clone();
        malformed[at] = bad;
        assert!(read_packet(&mut malformed.as_slice()).is_err());
    }
    b.pop();
    assert!(read_packet(&mut b.as_slice()).is_err());
    for n in [-1i32, 4097, 1] {
        let mut body = vec![0; 20];
        body.extend(n.to_be_bytes());
        assert!(DSMForwadingPacket::from_bytes(&body).is_err());
    }
    let manager = Dsm::default();
    let mut peer = Synthetic::connect(&manager, 8);
    peer.send(&DSM2DSControlInfo::default());
    assert_eq!(
        peer.task.join().unwrap().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(manager.servers().is_empty());
}

fn settings() -> MatchSettings {
    MatchSettings {
        mode_id: 2,
        map_id: 22,
        ..Default::default()
    }
}

#[test]
fn selects_only_ready_matching_peers_and_invalidates_old_matches() {
    let manager = Dsm::default();
    let mut first = Synthetic::connect(&manager, 7);
    first.send(&heartbeat(7, _DS_STATE_PLAYING));
    wait_for(|| manager.servers()[0].1.state == 1);
    let mut second = Synthetic::connect(&manager, 9);
    let start = |s: &MatchSettings| manager.assign(Some(1), s, true, WAIT, [0; 16]);
    for s in [
        MatchSettings {
            mode_id: 4,
            ..settings()
        },
        MatchSettings {
            map_id: 33,
            ..settings()
        },
        MatchSettings {
            map_string: "other".into(),
            ..settings()
        },
    ] {
        assert!(start(&s).is_none());
    }
    thread::scope(|scope| {
        let task = scope.spawn(|| start(&settings()));
        assert_eq!(second.read::<ReqUpdateGameSettings>().unique_id, 9);
        first.send(&ResUpdateGameSettings {
            result: 1,
            unique_id: 9,
        });
        second.send(&ResUpdateGameSettings {
            result: 1,
            unique_id: 8,
        });
        second.send(&ResUpdateGameSettings {
            result: 0,
            unique_id: 9,
        });
        assert!(task.join().unwrap().is_some());
    });
    assert!(start(&settings()).is_none());
    let join = || manager.assign(Some(1), &settings(), false, WAIT, [0; 16]);
    assert!(join().is_some());
    second.send(&heartbeat(9, _DS_STATE_ENDING));
    wait_for(|| manager.servers()[1].1.state == 3);
    assert!(join().is_none());
    second.send(&heartbeat(10, _DS_STATE_READY));
    wait_for(|| manager.servers()[1].0.unique_id == 10);
    assert!(join().is_none());
    thread::scope(|scope| {
        let task = scope.spawn(|| start(&settings()));
        assert_eq!(second.read::<ReqUpdateGameSettings>().unique_id, 10);
        second.close();
        assert!(task.join().unwrap().is_none());
    });
    first.close();
}

#[test]
fn no_late_success_after_timeout() {
    let manager = Dsm::default();
    let mut peer = Synthetic::connect(&manager, 42);
    assert!(
        manager
            .assign(
                Some(2),
                &settings(),
                true,
                Duration::from_millis(10),
                [0; 16]
            )
            .is_none()
    );
    assert_eq!(peer.read::<ReqUpdateGameSettings>().unique_id, 42);
    peer.send(&ResUpdateGameSettings {
        unique_id: 42,
        result: 0,
    });
    peer.send(&heartbeat(42, _DS_STATE_PLAYING));
    wait_for(|| manager.servers()[0].1.state == 1);
    assert!(
        manager
            .assign(Some(2), &settings(), false, WAIT, [0; 16])
            .is_none()
    );
    peer.close();
}

#[test]
fn heartbeat_state_and_endpoint_changes_retire_old_generation() {
    let manager = Dsm::default();
    let mut peer = Synthetic::connect(&manager, 19);
    for state in [
        _DS_STATE_REPORTING,
        _DS_STATE_ENDING,
        _DS_STATE_RESTARTING,
        _DS_STATE_ABNORMAL,
    ] {
        peer.send(&heartbeat(19, state));
        wait_for(|| manager.servers()[0].1.state == state as i8);
        assert!(manager.preview([0; 16]).is_none());
    }
    peer.send(&heartbeat(20, _DS_STATE_READY));
    wait_for(|| manager.preview([0; 16]).is_some());
    let mut change = heartbeat(20, _DS_STATE_READY);
    change.ds_info.ds_basic_info.port = 7999u16.swap_bytes();
    peer.send(&change);
    wait_for(|| manager.preview([0; 16]).is_none());
    peer.send(&heartbeat(21, _DS_STATE_ABNORMAL + 1));
    assert_eq!(
        peer.task.join().unwrap().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(manager.servers().is_empty());
}
