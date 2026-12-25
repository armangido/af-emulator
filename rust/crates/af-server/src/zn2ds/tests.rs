use super::*;
use af_catalog::{
    achievement::Stage,
    mission::{Goal, Task},
};
use af_proto::{achievement::ZN2C_NtfNewAchieve, mission::*, records::ZN2C_ResPlayerPVPRecord, room::MatchSettings};

const A: u32 = 10001;
const B: u32 = 10002;
fn setup(n: u32, mode: i32) -> (ZoneService, DsId) {
    let mut z = crate::tests::service();
    z.cfg.dedicated_server.enabled = true;
    let roster = (A..A + n)
        .map(|uin| {
            z.online.insert(uin);
            z.open_session(uin).unwrap();
            let name = format!("P{uin}");
            assert!(z.store.claim_nickname(uin, &name).unwrap());
            (uin, name)
        })
        .collect::<Vec<_>>();
    let (game_room_key, _) = z
        .allocate_match(
            MatchSettings {
                mode_id: mode,
                map_id: 22,
                ..Default::default()
            },
            &roster,
        )
        .unwrap();
    (
        z,
        DsId {
            ds_id: 10,
            unique_id: 3,
            lease_id: 8,
            game_room_key,
        },
    )
}
fn ack(z: &mut ZoneService, ds: DsId, result: i32) -> Result<Outcome> {
    z.on_ds_packet(
        ds,
        206,
        &SyncPlayerInfoRes {
            player_num: 2,
            sync_player_info_result_list: vec![
                SyncPlayerInfoResult {
                    uin: A,
                    camp: 1,
                    result,
                    role_id: 12,
                },
                SyncPlayerInfoResult {
                    uin: B,
                    camp: 0,
                    result: 0,
                    role_id: 15,
                },
            ],
        }
        .to_bytes()?,
    )
}
fn legacy() -> GameReportNotify {
    GameReportNotify {
        report: GameReport {
            game_mode_id: BOMB,
            game_map_id: 22,
            winner_team_index: 1,
            match_time: 500,
            player_count: 2,
            player_score_list: vec![
                PlayerScore {
                    uin: A,
                    team_index: 1,
                    base_exp: 30,
                    bonus: 999,
                    gp: 12,
                    score: 76,
                    deaths: 4,
                    damage: 55,
                    head_shot_kill: 2,
                    ..Default::default()
                },
                PlayerScore {
                    uin: B,
                    team_index: 0,
                    deaths: 3,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    }
}
fn record(z: &ZoneService, uin: u32) -> af_proto::records::PVPCommonRecord {
    z.store.player_record::<ZN2C_ResPlayerPVPRecord>(uin).unwrap().pvp_record
}

#[test]
fn sync_projects_inventory_and_requires_exact_success() {
    let (mut z, ds) = setup(2, BOMB);
    let packet = z.build_sync_player_info(ds).unwrap();
    let (cmd, body) = split_forwarded(&packet).unwrap();
    assert_eq!(cmd, 205);
    let r = SyncPlayerInfoReq::from_bytes(body).unwrap();
    assert_eq!(r.player_num, 2);
    let b = &r.player_list[1];
    assert_eq!((b.uin, b.nick_name.as_str(), b.item_num), (B as u64, "P10002", 11));
    assert_eq!(b.item_list[0].gid, ((B as u64) << 32) | 1);
    assert_eq!(b.item_list[3].equipped_to, b.item_list[1].gid);
    assert_eq!(b.item_list[3].uin, B as u64);
    assert_eq!(
        b.item_list[3].durability,
        z.store.load_player(B).unwrap().unwrap().props[3].durability
    );
    assert!(split_forwarded(&packet[..packet.len() - 1]).is_err());
    assert!(ack(&mut z, DsId { lease_id: 9, ..ds }, 0).is_err());
    assert!(matches!(ack(&mut z,ds,7).unwrap(),Outcome::Sync(rows) if rows[0].result==7));
    assert!(z.on_ds_packet(ds, 201, &legacy().to_bytes().unwrap()).is_err());
    assert!(matches!(ack(&mut z,ds,0).unwrap(),Outcome::Sync(rows) if rows[1].role_id==15));
    assert!(ack(&mut z, ds, 0).is_err());
    let (mut z, ds) = setup(11, BOMB);
    assert!(z.build_sync_player_info(ds).is_err()); // >4096. No silent truncation.
    assert!(z.ds_matches.active.is_empty());
}

#[test]
fn v8_reports_credit_once_and_publish_pre_match_values() {
    let (mut z, ds) = setup(2, BOMB);
    let mut session = z.open_session(A).unwrap();
    let before = session.state.clone();
    z.build_sync_player_info(ds).unwrap();
    ack(&mut z, ds, 0).unwrap();
    let body = legacy().to_bytes().unwrap();
    assert_eq!(body.len(), 52 + 2 * 152);
    assert_eq!(z.on_ds_packet(ds, 201, &body).unwrap(), Outcome::Settled);
    let st = z.store.load_player(A).unwrap().unwrap();
    assert_eq!((st.experience, st.wallet.gp), (before.experience + 30, before.wallet.gp + 12));
    assert_eq!(before.props, st.props);
    z.tick_expiry(&mut session).unwrap();
    assert_eq!(session.state, st);
    let rec = record(&z, A);
    assert_eq!(
        (rec.times_win, rec.times_kill, rec.times_be_killed, rec.times_headshot),
        (1, 0, 4, 2)
    );
    assert_eq!((rec.mode_record[0].game_mode, rec.mode_record[0].exp), (BOMB, 30));
    assert_eq!(record(&z, B).times_lose, 1);
    let out = z.rooms.take_outbox(A);
    assert_eq!(out, z.rooms.take_outbox(B));
    assert_eq!((out.len(), out[0].cmd), (1, 0xa11b));
    let end = ZN2C_NtfEndMatch::from_bytes(&out[0].body).unwrap();
    let score = &end.player_score_list[0];
    assert_eq!(
        (score.experience_current, score.experience_get, score.experience_get_base),
        (before.experience as u32, 30, 30)
    );
    assert_eq!((score.game_point_current, score.game_point_get), (before.wallet.gp, 12));
    assert_eq!(end.statis.player_statis[0].score, 76);
    assert_eq!(end.statis.player_statis[0].times_kill, 0);
    assert_eq!(z.on_ds_packet(ds, 201, &body).unwrap(), Outcome::Duplicate);
    assert!(z.rooms.take_outbox(A).is_empty());
    assert!(z.build_sync_player_info(ds).is_err());
    let mut changed = legacy();
    changed.report.player_score_list[0].gp += 1;
    assert!(z.on_ds_packet(ds, 201, &changed.to_bytes().unwrap()).is_err());
    assert_eq!(record(&z, A).times, 1);
}

#[test]
fn rollback_second_player_and_reject_bad_packets() {
    let (mut z, ds) = setup(2, BOMB);
    z.build_sync_player_info(ds).unwrap();
    ack(&mut z, ds, 0).unwrap();
    let before = z.store.load_player(A).unwrap();
    let body = legacy().to_bytes().unwrap();
    let mut bad = legacy();
    bad.report.player_score_list[1].uin = A;
    assert!(z.on_ds_packet(ds, 201, &bad.to_bytes().unwrap()).is_err());
    bad = legacy();
    bad.report.game_map_id = 23;
    assert!(z.on_ds_packet(ds, 201, &bad.to_bytes().unwrap()).is_err());
    bad = legacy();
    bad.report.player_score_list[1].gp = -1;
    assert!(z.on_ds_packet(ds, 201, &bad.to_bytes().unwrap()).is_err());
    assert!(z.on_ds_packet(ds, 1, &body).is_err());
    assert!(z.on_ds_packet(ds, 201, &body[1..]).is_err());
    assert!(z.on_ds_packet(ds, 201, &[body.clone(), vec![0]].concat()).is_err());
    let mut full = ZN2C_ResPlayerPVPRecord::default();
    full.pvp_record.times = u32::MAX;
    z.store.save_player_record(B, &full).unwrap();
    assert!(z.on_ds_packet(ds, 201, &body).is_err());
    assert_eq!(z.store.load_player(A).unwrap(), before);
    assert_eq!(record(&z, A).times, 0);
    assert_eq!(z.store.report_digest(ds).unwrap(), None);
    assert!(z.rooms.take_outbox(A).is_empty());
    z.store.save_player_record(B, &ZN2C_ResPlayerPVPRecord::default()).unwrap();
    assert_eq!(z.on_ds_packet(ds, 201, &body).unwrap(), Outcome::Settled);
}

// Independent offsets from proto_c2zn.PVPStatisReport, PVPPlayerStatis and
// 0x1505324..0x1505347. Exercise real fixed-array gaps, not a codec round trip.
fn image(n: u8) -> Vec<u8> {
    let mut b = vec![0; 0xcb21];
    b[..4].copy_from_slice(&[1, 0, 0x19, 0xcb]);
    let s = &mut b[16..];
    s[..2].copy_from_slice(&420u16.to_le_bytes());
    s[2] = n;
    s[8] = 1;
    s[791] = n;
    for i in 0..n {
        let p = &mut s[792 + 461 * i as usize..];
        p[..8].copy_from_slice(&(u64::from(A) + u64::from(i)).to_le_bytes());
        p[8] = u8::from(i < n.div_ceil(2));
        p[309..311].copy_from_slice(&390u16.to_le_bytes());
        p[315] = 12;
        p[319] = 6;
        p[321] = 7;
        p[333 + 4] = 3;
        p[432] = 50;
    }
    b
}
fn stage(z: &mut ZoneService, id: u32, goal: u32) {
    z.catalog.achievements.levels.insert(
        id,
        vec![Stage {
            id,
            level: 0,
            group: 1,
            parent: 1,
            goal: Some(goal),
            score: 5,
            card: 0,
            hidden: false,
        }],
    );
}
fn task(z: &mut ZoneService) {
    let goal = Goal {
        kind: GOAL_KILL_ENEMY,
        params: [BOMB, 0, 0, 14, 39, 5, 0, 0, 0],
        count: 10,
    };
    z.catalog.missions.tasks.insert(
        46,
        Task {
            id: 46,
            group: 46,
            random: false,
            pre_random: false,
            min_level: 0,
            max_level: 0,
            clan: false,
            clan_prestige: 0,
            bar: 0,
            cycle_hours: 24,
            goal,
            awards: vec![],
        },
    );
    z.store.accept_mission(A, 46, 46, z.now(), STATE_UNDERWAY, 0).unwrap();
}

#[test]
fn game_over_validates_native_counts_and_commits_personal_progress() {
    let (mut z, ds) = setup(11, BOMB);
    task(&mut z);
    stage(&mut z, 10090, 500);
    stage(&mut z, 10020, 500000);
    stage(&mut z, 10001, 1);
    z.begin_native_match(ds).unwrap();
    let before = z.store.load_player(A).unwrap();
    let mut b = image(11);
    b[16 + 792 + 303..16 + 792 + 307].copy_from_slice(&500000u32.to_le_bytes());
    for (at, v) in [(0, 2), (16 + 59, 1), (16 + 791, 255), (16 + 792 + 9, 33), (16 + 792 + 461 + 4, 1)] {
        let mut bad = b.clone();
        bad[at] = v;
        assert!(z.on_game_over_buffer(ds, &bad).is_err());
        assert_eq!(z.store.missions(A).unwrap()[0].progress, 0);
        assert!(z.store.achievement_progress(A).unwrap().totals.is_empty());
        assert!(z.rooms.take_outbox(A).is_empty());
    }
    assert_eq!(z.on_game_over_buffer(ds, &b).unwrap(), Outcome::Settled);
    assert_eq!(z.on_game_over_buffer(ds, &b).unwrap(), Outcome::Duplicate);
    let rec = record(&z, A);
    assert_eq!(
        (rec.times_kill, rec.times_assist, rec.times_be_killed, rec.times_headshot),
        (12, 6, 7, 3)
    );
    assert_eq!((rec.mode_record[0].times_kill, rec.game_time), (12, 390));
    assert_eq!(z.store.load_player(A).unwrap(), before);
    let tasks = z.store.missions(A).unwrap();
    assert_eq!((tasks[0].state, tasks[0].progress), (STATE_SUCC, 10));
    let progress = z.store.achievement_progress(A).unwrap();
    assert_eq!(progress.totals[&10090], 1);
    assert_eq!(progress.totals[&10020], 500000);
    assert!(!progress.totals.contains_key(&10001));
    let out = z.rooms.take_outbox(A);
    assert_eq!(
        out.iter().map(|f| f.cmd).collect::<Vec<_>>(),
        [0xa11b, ZN2C_NtfMisInfo::CMD, ZN2C_NtfNewAchieve::CMD]
    );
    let end = ZN2C_NtfEndMatch::from_bytes(&out[0].body).unwrap();
    assert_eq!(end.statis.player_statis[0].times_kill, 12);
    assert_eq!(end.statis.player_statis[0].spec_statis.times_headshot, 3);
    assert_eq!(z.rooms.take_outbox(B).len(), 1);
}

#[test]
fn draw_small_room_and_cancel() {
    let (mut z, ds) = setup(2, BOMB);
    task(&mut z);
    z.begin_native_match(ds).unwrap();
    let mut b = image(2);
    b[16 + 8] = 2;
    assert_eq!(z.on_game_over_buffer(ds, &b).unwrap(), Outcome::Settled);
    assert_eq!(record(&z, A).times_draw, 1);
    assert_eq!(z.store.missions(A).unwrap()[0].progress, 0);
    let next = DsId { lease_id: 9, ..ds };
    z.begin_native_match(next).unwrap();
    z.cancel_ds_match(next);
    assert!(z.on_game_over_buffer(next, &b).is_err());
    assert!(
        ZN2C_NtfEndMatch {
            match_type: 0x2001,
            ..Default::default()
        }
        .to_bytes()
        .is_err()
    );
}

#[test]
fn tdm_thresholds_no_client_route_and_late_missions() {
    let (mut z, ds) = setup(11, TDM);
    for id in [10070, 10071, 10015, 10035] {
        stage(&mut z, id, 1);
    }
    z.begin_native_match(ds).unwrap();
    task(&mut z);
    let req = af_tdr::frame::ClientFrame {
        seq: 1,
        frame: legacy().frame().unwrap(),
    };
    assert!(z.handle_client(&mut crate::lobby::Client::new(A), &req).is_err());
    assert_eq!(record(&z, A).times, 0);
    let mut b = image(11);
    b[16 + 792 + 315] = 40;
    b[16 + 792 + 333 + 74] = 1;
    b[16 + 792 + 333 + 70] = 1;
    z.on_game_over_buffer(ds, &b).unwrap();
    let progress = z.store.achievement_progress(A).unwrap();
    for id in [10070, 10015, 10035] {
        assert_eq!(progress.totals[&id], 1);
    }
    assert!(!progress.totals.contains_key(&10071));
    assert_eq!(z.store.missions(A).unwrap()[0].progress, 0);
    let next = DsId { lease_id: 9, ..ds };
    z.begin_native_match(next).unwrap();
    b[16 + 792 + 315] = 80;
    z.on_game_over_buffer(next, &b).unwrap();
    assert_eq!(record(&z, A).mode_record[0].times_kill, 120);
    assert_eq!(record(&z, A).mode_record[0].max_kill_per_game, 80);
    assert_eq!(z.store.achievement_progress(A).unwrap().totals[&10071], 1);
}

#[test]
fn installed_catalog_qualifications() {
    let Some(dir) = std::env::var_os("AF_PH_CONFIG_DIR") else { return };
    let (mut z, ds) = setup(11, BOMB);
    z.catalog = af_catalog::Catalog::load_dir(std::path::Path::new(&dir)).unwrap();
    let goals = [(1, 1), (2, 1), (10, 1), (11, 6), (46, 10), (47, 3), (49, 1), (50, 1), (51, 6)];
    // Isolate each acceptance with its own account so mutually exclusive
    // tasks need not share a group.
    for (i, &(id, _)) in goals.iter().enumerate() {
        let task = &z.catalog.missions.tasks[&id];
        z.store
            .accept_mission(A + i as u32, id, task.group, z.now(), STATE_UNDERWAY, 0)
            .unwrap();
    }
    z.begin_native_match(ds).unwrap();
    let mut b = image(11);
    for i in 0..11 {
        let p = &mut b[16 + 792 + 461 * i..];
        p[9] = 1;
        p[11 + 4] = 31;
        p[11 + 6] = 11;
        p[11 + 8] = p[8];
        p[329] = 1;
        p[331] = 1;
    }
    b[16 + 57] = 1;
    b[16 + 87] = 1;
    b[16 + 25..16 + 33].copy_from_slice(&u64::from(A).to_le_bytes());
    assert_eq!(z.on_game_over_buffer(ds, &b).unwrap(), Outcome::Settled);
    for (i, &(id, value)) in goals.iter().enumerate() {
        let m = &z.store.missions(A + i as u32).unwrap()[0];
        assert_eq!((m.id, m.progress), (id, value));
    }
    let progress = z.store.achievement_progress(A).unwrap();
    for id in [10089, 10090, 10093] {
        assert_eq!(progress.totals[&id], 1);
    }
    assert!(!progress.totals.contains_key(&10001));
}

#[test]
fn same_second_acceptance_and_short_games_do_not_count() {
    let (mut z, ds) = setup(11, BOMB);
    z.begin_native_match(ds).unwrap();
    task(&mut z);
    let mut b = image(11);
    z.on_game_over_buffer(ds, &b).unwrap();
    assert_eq!(z.store.missions(A).unwrap()[0].progress, 0);
    let next = DsId { lease_id: 9, ..ds };
    z.begin_native_match(next).unwrap();
    b[16 + 792 + 309..16 + 792 + 311].copy_from_slice(&300u16.to_le_bytes());
    z.on_game_over_buffer(next, &b).unwrap();
    assert_eq!(z.store.missions(A).unwrap()[0].progress, 0);
}
