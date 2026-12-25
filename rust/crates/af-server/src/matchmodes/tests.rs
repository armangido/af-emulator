use super::*;
use crate::rooms::Member;
use af_proto::login::{NtfPlayerInfo, wire_ip};
use af_proto::match_results::C2ZN_ReqQuitMatch;
use af_proto::room::MatchSettings;

const DS: &str = "[dedicated_server]\nenabled=true\nhost='127.0.0.1'\nport=7790\n";
const A: u32 = 10001;
const B: u32 = 10002;
const J: u32 = 10003;

fn service(ds: &str) -> ZoneService {
    let cfg = af_config::ServerToml::parse(&format!("[game]\nverify_protocol='off'\n{ds}")).unwrap();
    let cat = af_catalog::Catalog::from_plaintext(crate::tests::ITEMS, crate::tests::COMMS).unwrap();
    let mut z = ZoneService::new(cfg, cat, af_store::Store::in_memory().unwrap());
    for uin in [A, B, J] {
        z.on_connect(uin);
        z.open_session(uin).unwrap();
    }
    z
}

fn send(z: &mut ZoneService, u: u32, req: impl Message) -> Vec<AppFrame> {
    z.handle_client(
        &mut Client::new(u),
        &ClientFrame {
            seq: 1,
            frame: req.frame().unwrap(),
        },
    )
    .unwrap()
}
fn read<M: Message>(f: &AppFrame) -> M {
    assert_eq!(f.cmd, M::CMD);
    M::from_bytes(&f.body).unwrap()
}
fn ask<M: Message>(z: &mut ZoneService, u: u32, req: impl Message) -> M {
    let frames = send(z, u, req);
    assert_eq!(frames.len(), 1);
    read(&frames[0])
}
fn allocation(judge: bool) -> Allocation {
    let mut members: Vec<_> = [(A, 0), (B, 16), (J, 15)]
        .into_iter()
        .map(|(uin, seat)| Member {
            uin,
            seat,
            state: 0,
            nickname: uin.to_string(),
        })
        .collect();
    if !judge {
        members.pop();
    }
    let loading = members
        .iter()
        .map(|m| PersonMatch_LodingMember {
            uin: m.uin.into(),
            nickname: m.nickname.clone(),
            alias: format!("P{}", m.uin),
            camp: u8::from(m.seat == 0),
            lest_champion: 0,
        })
        .collect();
    let room = Room {
        id: 71,
        name: String::new(),
        password: String::new(),
        owner: if judge { J } else { A },
        settings: MatchSettings {
            mode_id: 5,
            sub_mode_id: 8,
            map_id: 9,
            flags: 17,
            ..Default::default()
        },
        fighter_capacity: 2,
        observer_capacity: u8::from(judge),
        members,
        playing: false,
        sub_channel: 0,
        tickets: None,
    };
    Allocation { room, loading }
}

#[test]
fn every_inbound_selector_rejects_short_bodies_and_has_a_unique_route() {
    let mut z = service("");
    let mut seen = HashSet::new();
    for &cmd in MATCHMODES_HANDLED {
        assert!(seen.insert(cmd));
        let req = ClientFrame {
            seq: 1,
            frame: AppFrame::zone(cmd, vec![]),
        };
        assert!(
            matches!(z.handle_client(&mut Client::new(A), &req), Err(ZoneError::Decode { .. })),
            "{cmd:x}"
        );
    }
    assert_eq!(seen.len(), 35);
    for missing in [0xe008, 0xe00d, 0xe00f] {
        assert!(!seen.contains(&missing))
    }
    assert!(z.matchmodes.waiting.is_empty());
}

#[test]
fn notifications_and_untraced_legacy_packets_do_not_change_state() {
    let mut z = service("");
    macro_rules! silent {($($m:ty),*)=>{$(assert!(send(&mut z,A,<$m>::default()).is_empty());)*}}
    silent!(
        C2ZN_NotifyEnterHappyMatchMode,
        C2ZN_NtfEnterPersonalMatchPage,
        C2ZN_ReqEnterClanMatchPage,
        C2ZN_ReqInviteClanGroupMatch,
        C2ZN_ResInviteClanGroupMatch,
        C2ZN_ReqClanMatchSetReady,
        C2ZN_ReqClanMatchSetUnready,
        C2ZN_ReqStartClanMatch,
        C2ZN_ReqQuitClanMatchPage,
        C2ZN_ReqQuitClanMatch,
        C2ZN_ReqKickPlayerInVSRoom,
        C2ZN_ReqChangeMap,
        C2ZN_ReqSetVSRoomWiner,
        C2ZN_ReqCloseVSRoom
    );
    assert!(z.rooms.is_empty() && z.rooms.take_outbox(B).is_empty());
    assert!(z.matchmodes.waiting.is_empty());
}

#[test]
fn discovery_uses_only_configured_ip_and_authenticated_session() {
    for config in ["", DS] {
        let mut z = service(config);
        let pl: ZN2C_ResPLMatchDsList = ask(&mut z, A, C2ZN_ReqPLMatchDsList { uin: u64::MAX });
        let bt: ZN2C_ResBountyMatchDsList = ask(&mut z, A, C2ZN_ReqBountyMatchDsList::default());
        let happy: ZN2C_ResHappyDsListMatch = ask(&mut z, A, C2ZN_ReqHappyDsListMatch::default());
        assert_eq!(pl.uin, u64::from(A));
        assert_eq!(pl.cnt, u8::from(!config.is_empty()));
        assert_eq!(bt.result, BOUNTYMATCH_ERR_SUCC);
        assert_eq!(bt.ds_list, pl.ds_list);
        assert_eq!(happy.pair_count, u32::from(pl.cnt));
        if !config.is_empty() {
            let ip = wire_ip("127.0.0.1".parse().unwrap());
            assert_eq!(
                pl.ds_list,
                [PLMatchDsRegionInfo {
                    ds_ip1: ip,
                    ds_ip2: ip,
                    ..Default::default()
                }]
            );
            assert_eq!(
                happy.ds_ip_and_match_pair,
                [DsIpAndMatchPair {
                    ds_ip: ip,
                    ..Default::default()
                }]
            );
        }
    }
}

fn personal(z: &mut ZoneService, u: u32) -> ZN2C_ResEnterPersonalMatch {
    ask(
        z,
        u,
        C2ZN_ReqEnterPersonalMatch {
            match_mode: 3,
            ..Default::default()
        },
    )
}

#[test]
fn personal_record_standings_and_cancellation() {
    let mut z = service(DS);
    let empty: ZN2C_ResPersonalMatchTops = ask(&mut z, A, C2ZN_ReqPersonalMatchTops::default());
    assert_eq!(empty, Default::default());
    let record = ZN2C_ResPLMatchDropOutRecord {
        drop_out_count: 3,
        ..Default::default()
    };
    z.store.save_player_record(A, &record).unwrap();
    let own: ZN2C_ResPLMatchDropOutRecord = ask(&mut z, A, C2ZN_ReqPLMatchDropOutRecord::default());
    assert_eq!(own, record);
    let other: ZN2C_ResPLMatchDropOutRecord = ask(&mut z, B, C2ZN_ReqPLMatchDropOutRecord::default());
    assert_eq!(other, Default::default());
    assert_eq!(personal(&mut z, A).result, STAT_ERR_FAIL_UNAVAILABLE);
    z.matchmodes.pools.insert(Pool::Personal(3), 14);
    for is_time_out in [0, 1] {
        assert_eq!(
            personal(&mut z, A),
            ZN2C_ResEnterPersonalMatch {
                result: STAT_ERR_SUCC,
                expect_time: 14
            }
        );
        assert_eq!(personal(&mut z, A).result, STAT_ERR_FAIL_ALREADYJOIN);
        for code in [STAT_ERR_SUCC, STAT_ERR_FAIL_NOTEXIST] {
            let r: ZN2C_ResQuitPersonalMatch = ask(&mut z, A, C2ZN_ReqQuitPersonalMatch { is_time_out });
            assert_eq!(r.result, code);
        }
    }
}

#[test]
fn two_personal_tickets_and_no_regular_room_or_stale_start() {
    let (port, listener) = crate::tickets::tests::fake_lobbies("test-secret-modes", &[Some(7831)]);
    let mut z = service(&format!("{DS}secret='test-secret-modes'\nlobby_port={port}\n"));
    let p = Pool::Personal(3);
    z.matchmodes.pools.insert(p, 7);
    let a = allocation(false);
    assert_eq!(personal(&mut z, A).result, STAT_ERR_SUCC);
    assert!(!z.start_queued_match(p, &a).unwrap());
    assert_eq!(personal(&mut z, B).result, STAT_ERR_SUCC);
    let mut bad = a.clone();
    bad.loading[0].camp = 0;
    assert!(!z.start_queued_match(p, &bad).unwrap());
    assert!(z.rooms.take_outbox(A).is_empty());
    assert!(z.start_queued_match(p, &a).unwrap());
    assert_eq!(z.friend_status(A).status, af_proto::friend::state::IN_PERSONAL);
    use af_proto::friend::{C2ZN_ReqTrackFriend, ZN2C_ResTrackFriend, ZONE_FAIL_IN_PM_MATCH};
    let follow: ZN2C_ResTrackFriend = ask(&mut z, J, C2ZN_ReqTrackFriend { friend_uin: A.into(), type_: 1 });
    assert_eq!(follow.result, ZONE_FAIL_IN_PM_MATCH);
    assert_eq!(follow.friend_address, Default::default());
    assert!(!z.start_queued_match(p, &a).unwrap());
    let ticket = &listener.join().unwrap()[0];
    assert!(ticket.contains("room mode=5 map=9 flags=17 max=2"));
    assert!(ticket.contains("camp=0") && ticket.contains("camp=1"));
    let mut keys = HashSet::new();
    for who in [A, B] {
        let frames = z.rooms.take_outbox(who);
        assert_eq!(frames.len(), 1);
        let f: ZN2C_NtfStartOnlineMatch = read(&frames[0]);
        assert_eq!(
            (f.room_id, f.map_id, f.mode_id, f.sub_mode_id, f.online_match_type, f.count),
            (71, 9, 5, 8, 1, 2)
        );
        assert_eq!(f.result, 0xaa00);
        assert_eq!(f.members, a.loading);
        assert_eq!(f.ds_info.port, 7831);
        assert!(keys.insert(f.ds_info.ds_key));
        assert!(z.rooms.room_of(who).is_none());
        send(&mut z, who, C2ZN_ReqQuitMatch::default());
    }
    assert!(z.matchmodes.running.is_empty());
}

#[test]
fn technical_matching_counts_and_no_untrusted_charges() {
    let mut z = service("");
    let req = C2ZN_ReqEnterBountyMatchPool {
        bounty_match_type: 1,
        bounty_match_mode: 4,
        ..Default::default()
    };
    let no_ds: ZN2C_ResEnterBountyMatchPool = ask(&mut z, A, req.clone());
    assert_eq!(no_ds.result, BOUNTYMATCH_ERR_UNAVAILABLE_MATCHSERVER);
    let mut z = service(DS);
    let pool = Pool::Bounty(4);
    z.matchmodes.pools.insert(pool, 0);
    let before = z.store.load_player(A).unwrap();
    for charge_tp in [1, -1] {
        let r: ZN2C_ResEnterBountyMatchPool = ask(&mut z, A, C2ZN_ReqEnterBountyMatchPool { charge_tp, ..req.clone() });
        assert_eq!((r.result, r.charge_tp), (BOUNTYMATCH_ERR_INVALID_MATCHPOOL, charge_tp));
    }
    for u in [A, B] {
        for code in [BOUNTYMATCH_ERR_SUCC, BOUNTYMATCH_ERR_DUPLICATE_MATCHPLAYER] {
            let r: ZN2C_ResEnterBountyMatchPool = ask(&mut z, u, req.clone());
            assert_eq!((r.result, r.bounty_match_type, r.bounty_match_mode), (code, 1, 4));
        }
    }
    let count = |z: &mut ZoneService| {
        let r: ZN2C_ResBountyMatchPlayerCount = ask(z, J, C2ZN_ReqBountyMatchPlayerCount::default());
        assert_eq!((r.result, r.cnt), (BOUNTYMATCH_ERR_SUCC, 1));
        let m = &r.match_player_count_info[0];
        (m.matching_count, m.in_match_count)
    };
    assert_eq!(count(&mut z), (2, 0));
    for (mode, code) in [(5, BOUNTYMATCH_ERR_NOTEXIST_MATCHPLAYER), (4, BOUNTYMATCH_ERR_SUCC)] {
        let r: ZN2C_ResQuitBountyMatchPool = ask(
            &mut z,
            A,
            C2ZN_ReqQuitBountyMatchPool {
                bounty_match_type: 1,
                bounty_match_mode: mode,
                reason: 5,
            },
        );
        assert_eq!((r.result, r.reason), (code, 5));
    }
    assert_eq!(count(&mut z), (1, 0));
    send(&mut z, A, req);
    assert!(z.start_queued_match(pool, &allocation(false)).unwrap());
    assert_eq!(count(&mut z), (0, 2));
    z.on_disconnect(A);
    assert!(z.rooms.take_outbox(A).is_empty());
    assert_eq!(count(&mut z), (0, 1));
    assert_eq!(z.store.load_player(A).unwrap(), before);
}

#[test]
fn happy_time_balance_gate_and_scoped_pool_counts() {
    let mut z = service(DS);
    let enter = |z: &mut ZoneService, u| {
        ask::<ZN2C_ResEnterHappyMatch>(
            z,
            u,
            C2ZN_ReqEnterHappyMatch {
                player_select_mode: 1,
                ..Default::default()
            },
        )
        .result_code
    };
    let count = |z: &mut ZoneService, u| {
        ask::<ZN2C_ResCurrentPoolPLayerCount>(
            z,
            u,
            C2ZN_ReqCurrentPoolPLayerCount {
                uin: B.into(),
                req_reason: 0,
            },
        )
    };
    let closed: ZN2C_ResHappyTimeCheck = ask(&mut z, A, C2ZN_ReqHappyTimeCheck::default());
    assert_eq!(closed, Default::default());
    assert_eq!(enter(&mut z, A), HAPPYMATCH_ERR_NOT_IN_HAPPY_OPEN_TIME);
    z.matchmodes.happy_time = ZN2C_ResHappyTimeCheck {
        is_in_open_time: 1,
        start_time: 3600,
        end_time: 7200,
    };
    let time: ZN2C_ResHappyTimeCheck = ask(&mut z, A, C2ZN_ReqHappyTimeCheck::default());
    assert_eq!(time, z.matchmodes.happy_time);
    assert_eq!(enter(&mut z, A), HAPPYMATCH_ERR_HAVE_CANT_PAY_HAPPY_POINT);
    z.matchmodes.pools.insert(Pool::Happy(1), 0);
    for u in [A, B] {
        z.store.set_happy_points(u, 1).unwrap();
        assert_eq!(enter(&mut z, u), HAPPYMATCH_SUCESS);
        assert_eq!(enter(&mut z, u), HAPPYMATCH_ERR_HAVE_INHAPPYMATCH);
        assert_eq!(personal(&mut z, u).result, STAT_ERR_FAIL_BUSY);
    }
    assert_eq!(
        count(&mut z, A),
        ZN2C_ResCurrentPoolPLayerCount {
            result_code: HAPPYMATCH_SUCESS,
            uin: A.into(),
            count: 2
        }
    );
    z.on_disconnect(B);
    assert_eq!(count(&mut z, A).count, 1);
    for code in [HAPPYMATCH_SUCESS, HAPPYMATCH_ERR_NOT_IN_INHAPPYMATCH] {
        let r: ZN2C_ResLeaveHappyMatch = ask(&mut z, A, C2ZN_ReqLeaveHappyMatch::default());
        assert_eq!(r.result_code, code);
    }
    assert_eq!(count(&mut z, A).result_code, HAPPYMATCH_ERR_NOT_IN_INHAPPYMATCH);
}

#[test]
fn happy_exchange_exact_tiers_reloads_and_rolls_back_on_overflow() {
    let mut z = service("");
    let mut c = Client::new(A);
    let exchange = |z: &mut ZoneService, c: &mut Client, n| {
        let frame = C2ZN_HappyMatchReqHappyPointExpChange {
            happy_point_to_exchange: n,
        }
        .frame()
        .unwrap();
        z.handle_client(c, &ClientFrame { seq: 1, frame }).unwrap()
    };
    z.store.set_happy_points(A, 140000).unwrap();
    for (n, hp, xp) in [(10000, 130000, 10000), (30000, 100000, 60000), (100000, 0, 260000)] {
        let frames = exchange(&mut z, &mut c, n);
        assert_eq!(frames.len(), 2);
        let r: ZN2C_HappyMatchResHappyPointExpChange = read(&frames[0]);
        assert_eq!((r.uin, r.result_code), (A.into(), HAPPYMATCH_SUCESS));
        let update: NtfUpdatePlayerProperty = read(&frames[1]);
        assert_eq!(
            (update.reason, update.update_flag, update.happy_point, update.experience),
            (53, 0x104, hp, xp)
        );
        assert_eq!(c.session.as_ref().unwrap().state.experience, xp);
        let session = z.open_session(A).unwrap();
        let info: NtfPlayerInfo = read(&z.player_info_frame(&session, true).unwrap());
        assert_eq!((info.info.experience, info.info.happy_point), (xp, hp));
    }
    for (n, code) in [
        (10000, HAPPYMATCH_ERR_HAVE_NO_ENOUGH_HAPPYPOINT),
        (u32::MAX, HAPPYMATCH_ERR_INTERNAL_ERR),
    ] {
        let f = exchange(&mut z, &mut c, n);
        assert_eq!(f.len(), 1);
        assert_eq!(read::<ZN2C_HappyMatchResHappyPointExpChange>(&f[0]).result_code, code);
    }
    let mut st = z.store.load_player(A).unwrap().unwrap();
    st.experience = i32::MAX;
    z.store.save_player(&st, &[], "test").unwrap();
    z.store.set_happy_points(A, 10000).unwrap();
    let f = exchange(&mut z, &mut c, 10000);
    assert_eq!(
        read::<ZN2C_HappyMatchResHappyPointExpChange>(&f[0]).result_code,
        HAPPYMATCH_ERR_INTERNAL_ERR
    );
    assert_eq!(z.store.happy_points(A).unwrap(), 10000);
    assert_eq!(z.store.load_player(A).unwrap().unwrap().experience, i32::MAX);
}

fn schedule(z: &mut ZoneService) {
    let a = allocation(true);
    let event = OnlineMatchInfo {
        match_uid: 31,
        online_match_bus_ip: 91,
        match_name: "Cup".into(),
        ..Default::default()
    };
    let summary = OnlineMatchListVSInfo {
        vs_room_id: 71,
        team_uid1: 51,
        team_uid2: 52,
        team1_player_count: 1,
        team2_player_count: 1,
        ..Default::default()
    };
    let team = |uin, team_uid| TeamInfo {
        team_uid,
        player_count: 1,
        player_l_ist: vec![OnlineMatchPlayerInfo {
            uin,
            team_uid,
            ..Default::default()
        }],
        ..Default::default()
    };
    let detail = OnlineMatchDetailVSInfo {
        vs_room_id: 71,
        team1: team(A.into(), 51),
        team2: team(B.into(), 52),
        umpire_info: OnlineMatchPlayerInfo {
            uin: J.into(),
            state_flage: 1,
            ..Default::default()
        },
        current_map_rule_id: 28,
        vs_room_set_list_count: 2,
        vs_room_settings_list: vec![
            MapRuleInfoClient {
                map_rule_id: 28,
                map_rule_setting: a.room.settings.clone(),
                ..Default::default()
            },
            MapRuleInfoClient {
                map_rule_id: 29,
                map_rule_setting: MatchSettings {
                    map_id: 72,
                    ..a.room.settings.clone()
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut invalid = detail.clone();
    invalid.team2.player_l_ist[0].uin = A.into();
    assert!(!z.matchmodes.publish_vs(event.clone(), summary.clone(), invalid, a.clone()).unwrap());
    assert!(z.matchmodes.publish_vs(event, summary, detail, a).unwrap());
}

fn join(z: &mut ZoneService, uin: u32) -> ZN2C_ResPlayerJoinInVSRoom {
    ask(
        z,
        uin,
        C2ZN_ReqPlayerJoinInVSRoom {
            vs_room_id: 71,
            online_match_bus_ip: 91,
            is_ob_server: 0,
        },
    )
}

fn ready(z: &mut ZoneService, uin: u32, set_flag: u8) -> i32 {
    let r: ZN2C_ResSetReadyStatInVSRoom = ask(
        z,
        uin,
        C2ZN_ReqSetReadyStatInVSRoom {
            vs_room_id: 71,
            online_match_bus_ip: 91,
            set_flag,
        },
    );
    assert_eq!((r.vs_room_id, r.res_flag), (71, set_flag));
    r.result_code
}

fn start(z: &mut ZoneService, uin: u32) -> i32 {
    let r: C2ZN_ResStartOnlineMatch = ask(
        z,
        uin,
        C2ZN_ReqStartOnlineMatch {
            vs_room_id: 0,
            online_match_bus_ip: 91,
        },
    );
    r.result_code
}

#[test]
fn vs_directory_admission_and_exit() {
    let mut z = service(DS);
    let list = |z: &mut ZoneService| ask::<ZN2C_ResGetOnlineMatch>(z, A, C2ZN_ReqGetOnlineMatch::default());
    assert_eq!(list(&mut z).count, 0);
    assert_eq!(join(&mut z, A).result_code, ONLINEMATCH_ERR_VS_ROOM_NOT_EXIT);
    schedule(&mut z);
    let events = list(&mut z);
    assert_eq!(
        (events.result_code, events.count, events.online_matchs[0].match_uid),
        (0x2200, 1, 31)
    );
    for (bus, code, count) in [(90, ONLINEMATCH_ERR_MATCH_ID_NOT_EXIT, 0), (91, ONLINEMATCH_SUCESS, 1)] {
        let r: ZN2C_ResGetVSList = ask(
            &mut z,
            A,
            C2ZN_ReqGetVSList {
                match_uid: 31,
                online_match_bus_ip: bus,
            },
        );
        assert_eq!((r.online_match_bus_ip, r.result_code, r.count), (bus, code, count));
    }
    assert_eq!(join(&mut z, 10004).result_code, ONLINEMATCH_ERR_NOT_APPLY);
    let r: ZN2C_ResPlayerJoinInVSRoom = ask(
        &mut z,
        A,
        C2ZN_ReqPlayerJoinInVSRoom {
            vs_room_id: 71,
            online_match_bus_ip: 91,
            is_ob_server: 1,
        },
    );
    assert_eq!(r.result_code, ONLINEMATCH_ERR_NOT_APPLY);
    assert_eq!(ready(&mut z, A, 1), ONLINEMATCH_ERR_NOT_IN_ROOM);
    assert_eq!(join(&mut z, A).result_code, ONLINEMATCH_SUCESS);
    assert_eq!(join(&mut z, A).result_code, ONLINEMATCH_PLAYER_HAVE_IN_ONE_ROOM);
    let b = join(&mut z, B);
    assert_eq!(b.vs_room_detail_info.team1.player_l_ist[0].state_flage, 24);
    let added: ZN2C_NotifyPlayerJoinInVSRoom = read(&z.rooms.take_outbox(A)[0]);
    assert_eq!(added.add_in_player_info.uin, u64::from(B));
    assert!(z.rooms.take_outbox(B).is_empty());
    assert_eq!(ready(&mut z, A, 2), ONLINEMATCH_ERR_CURRENT_STAT_NOT_COMPARE);
    for flag in [1, 0] {
        assert_eq!(ready(&mut z, A, flag), ONLINEMATCH_SUCESS);
        let status: ZN2C_NotifyPlayerStat = read(&z.rooms.take_outbox(B)[0]);
        assert_eq!(status.to_update_online_match_player_info.state_flage, 24 + u64::from(flag) * 4);
        assert!(z.rooms.take_outbox(A).is_empty());
    }
    for code in [ONLINEMATCH_SUCESS, ONLINEMATCH_ERR_NOT_IN_TO_EXIT_ROOM] {
        let r: ZN2C_ResPlayerExitVSRoom = ask(
            &mut z,
            B,
            C2ZN_ReqPlayerExitVSRoom {
                vs_room_id: 71,
                online_match_bus_ip: 91,
            },
        );
        assert_eq!(r.result_code, code);
    }
    let out = z.rooms.take_outbox(A);
    assert_eq!(out.len(), 1);
    let left: ZN2C_NotifyPlayerExitVSRoom = read(&out[0]);
    assert_eq!((left.vs_room_id, left.uin, left.reason), (71, B.into(), 1));
    join(&mut z, B);
    z.on_disconnect(A);
    assert!(z.rooms.take_outbox(A).is_empty());
    assert_eq!(read::<ZN2C_NotifyPlayerExitVSRoom>(&z.rooms.take_outbox(B)[0]).uin, u64::from(A));
}

#[test]
fn vs_umpire_requires_ready_players_and_successful_ds() {
    for config in ["", DS] {
        let mut z = service(config);
        schedule(&mut z);
        for u in [A, B, J] {
            assert_eq!(join(&mut z, u).result_code, ONLINEMATCH_SUCESS);
        }
        assert_eq!(start(&mut z, A), ONLINEMATCH_ERR_JUST_UMPIRE_CAN_START);
        assert_eq!(ready(&mut z, J, 1), ONLINEMATCH_ERR_UMPIRE_NOT_NEED_SET_READY);
        assert_eq!(start(&mut z, J), ONLINEMATCH_ERR_NOT_ALL_READY);
        for u in [A, B] {
            assert_eq!(ready(&mut z, u, 1), ONLINEMATCH_SUCESS);
        }
        for u in [A, B, J] {
            z.rooms.take_outbox(u);
        }
        if config.is_empty() {
            assert_eq!(start(&mut z, J), ONLINEMATCH_ERR_INTERAL_ERR);
            for u in [A, B, J] {
                assert!(z.rooms.take_outbox(u).is_empty());
            }
        } else {
            assert_eq!(start(&mut z, J), ONLINEMATCH_SUCESS);
            assert_eq!(start(&mut z, J), ONLINEMATCH_ERR_CURRENT_STAT_NOT_COMPARE);
            for u in [A, B, J] {
                let frames = z.rooms.take_outbox(u);
                assert_eq!(frames.len(), 1);
                let f: ZN2C_NtfStartOnlineMatch = read(&frames[0]);
                assert_eq!((f.online_match_type, f.count, f.room_id), (ONLINEMATCH_TYPE_ONLINE, 3, 71));
                send(&mut z, u, C2ZN_ReqQuitMatch::default());
                assert!(!z.busy(u));
            }
        }
        assert!(z.rooms.is_empty());
    }
}

#[test]
fn ticket_rejection_preserves_pool_and_sends_no_travel() {
    let (port, listener) = crate::tickets::tests::fake_server("test-secret-modes", 1);
    let mut z = service(&format!("{DS}secret='different-secret'\nlobby_port={port}\n"));
    let p = Pool::Personal(3);
    z.matchmodes.pools.insert(p, 7);
    for u in [A, B] {
        assert_eq!(personal(&mut z, u).result, STAT_ERR_SUCC);
    }
    assert!(!z.start_queued_match(p, &allocation(false)).unwrap());
    assert_eq!(listener.join().unwrap(), [""]);
    for u in [A, B] {
        assert!(z.rooms.take_outbox(u).is_empty());
        assert_eq!(z.matchmodes.waiting.get(&u), Some(&p));
    }
    assert!(!z.matchmodes.single_busy());
}

#[test]
fn dropout_timer_uses_the_client_remaining_interval() {
    let mut z = service(DS);
    z.matchmodes.pools.insert(Pool::Personal(3), 5);
    let mut record = ZN2C_ResPLMatchDropOutRecord {
        drop_out_count: 1,
        prohibit_start_time: 20,
        prohibit_end_time: 60,
        prohibit_passed_time: 39,
    };
    z.store.save_player_record(A, &record).unwrap();
    assert_eq!(personal(&mut z, A).result, STAT_ERR_FAIL_PROHIBIT);
    record.prohibit_passed_time = 40;
    z.store.save_player_record(A, &record).unwrap();
    assert_eq!(personal(&mut z, A).result, STAT_ERR_SUCC);
}

#[test]
fn vs_controls_are_limited_to_the_assigned_judge_and_existing_rules() {
    let mut z = service(DS);
    schedule(&mut z);
    let j: ZN2C_ResPlayerJoinInVSRoom = ask(
        &mut z,
        J,
        C2ZN_ReqPlayerJoinInVSRoom {
            vs_room_id: 71,
            online_match_bus_ip: 91,
            is_ob_server: 1,
        },
    );
    assert_eq!(j.result_code, ONLINEMATCH_SUCESS);
    join(&mut z, A);
    let kick = C2ZN_ReqKickPlayerInVSRoom {
        vs_room_id: 71,
        online_match_bus_ip: 91,
        uin: A.into(),
    };
    let close = C2ZN_ReqCloseVSRoom {
        vs_room_id: 0,
        online_match_bus_ip: 91,
        close_desc: "done".into(),
    };
    let change = C2ZN_ReqChangeMap {
        vs_room_id: 0,
        map_rule_id: 29,
        online_match_bus_ip: 91,
    };
    send(&mut z, A, close.clone());
    send(&mut z, A, change.clone());
    send(
        &mut z,
        A,
        C2ZN_ReqKickPlayerInVSRoom {
            uin: J.into(),
            ..kick.clone()
        },
    );
    send(
        &mut z,
        J,
        C2ZN_ReqKickPlayerInVSRoom {
            uin: (1u64 << 32) + u64::from(A),
            ..kick.clone()
        },
    );
    assert!(z.busy(J) && z.busy(A));
    assert_eq!(join(&mut z, B).vs_room_detail_info.current_map_rule_id, 28);
    for u in [A, B, J] {
        z.rooms.take_outbox(u);
    }
    send(&mut z, J, change.clone());
    send(&mut z, J, C2ZN_ReqChangeMap { map_rule_id: 33, ..change });
    send(&mut z, J, kick);
    for u in [A, B, J] {
        let out = z.rooms.take_outbox(u);
        assert_eq!(out.len(), 1);
        let r: ZN2C_NotifyPlayerExitVSRoom = read(&out[0]);
        assert_eq!((r.reason, r.uin), (2, A.into()));
    }
    assert!(!z.busy(A));
    assert_eq!(join(&mut z, A).vs_room_detail_info.current_map_rule_id, 29);
    for u in [A, B, J] {
        z.rooms.take_outbox(u);
    }
    send(&mut z, J, close);
    for u in [A, B, J] {
        let out = z.rooms.take_outbox(u);
        assert_eq!(out.len(), 3);
        for f in out {
            assert_eq!(read::<ZN2C_NotifyPlayerExitVSRoom>(&f).reason, 3);
        }
        assert!(!z.busy(u));
    }
    assert_eq!(join(&mut z, J).result_code, ONLINEMATCH_ERR_VS_ROOM_NOT_EXIT);
}

#[test]
fn happy_start_and_single_ticket_release_require_the_last_exit() {
    let (port, listener) = crate::tickets::tests::fake_server("test-secret-modes", 1);
    let mut z = service(&format!("{DS}secret='test-secret-modes'\nlobby_port={port}\n"));
    let pool = Pool::Happy(2);
    z.matchmodes.pools.insert(pool, 0);
    z.matchmodes.happy_time.is_in_open_time = 1;
    for u in [A, B] {
        z.store.set_happy_points(u, 500).unwrap();
        let r: ZN2C_ResEnterHappyMatch = ask(
            &mut z,
            u,
            C2ZN_ReqEnterHappyMatch {
                player_select_mode: 2,
                ..Default::default()
            },
        );
        assert_eq!(r.result_code, HAPPYMATCH_SUCESS);
    }
    assert!(z.start_queued_match(pool, &allocation(false)).unwrap());
    assert_eq!(z.friend_status(B).status, af_proto::friend::state::IN_HAPPY);
    assert_eq!(listener.join().unwrap().len(), 1);
    for u in [A, B] {
        assert!(z.matchmodes.single_busy());
        let f: ZN2C_NtfStartOnlineMatch = read(&z.rooms.take_outbox(u)[0]);
        assert_eq!(f.online_match_type, ONLINEMATCH_TYPE_HAPPY);
        assert_eq!(z.store.happy_points(u).unwrap(), 500);
        z.on_disconnect(u);
    }
    assert!(!z.matchmodes.single_busy());
}
