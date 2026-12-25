use super::*;
use crate::tests::service;
use af_proto::{
    friend::{ZN2C_NtfSnsInfoList, sns_err},
    login::{NtfAntibotCliVer, ReqLogin},
    records::*,
    room,
};
const A: u32 = 10001;
const B: u32 = 10002;
const C: u32 = 10003;

fn player(z: &mut ZoneService, uin: u32, nick: &str) -> Client {
    let mut c = Client::new(uin);
    z.ensure_session(&mut c).unwrap();
    assert!(z.store.claim_nickname(uin, nick).unwrap());
    c.session.as_mut().unwrap().state.nickname = Some(nick.into());
    z.on_connect(uin);
    z.rooms.take_outbox(uin);
    c
}
fn raw(z: &mut ZoneService, c: &mut Client, frame: AppFrame) -> Vec<AppFrame> {
    z.handle_client(c, &ClientFrame { seq: 1, frame }).unwrap()
}
fn send(z: &mut ZoneService, c: &mut Client, msg: &impl Message) -> Vec<AppFrame> {
    raw(z, c, msg.frame().unwrap())
}
fn one<M: Message>(out: &[AppFrame]) -> M {
    let frame = out
        .iter()
        .find(|f| f.cmd == M::CMD)
        .unwrap_or_else(|| panic!("missing {}", M::SPEC.name));
    M::from_bytes(&frame.body).unwrap()
}
fn login(z: &mut ZoneService, c: &mut Client, p: u32, s: u32) -> Vec<AppFrame> {
    send(
        z,
        c,
        &ReqLogin {
            sub_channel_id: 1,
            preference_crc: p,
            system_setting_crc: s,
        },
    );
    send(z, c, &NtfAntibotCliVer(0))
}
#[test]
fn dispatch_is_strict_for_all_settings_commands() {
    let mut z = service();
    let mut c = player(&mut z, A, "Ana");
    let mut commands = SETTINGS_HANDLED.to_vec();
    commands.sort_unstable();
    commands.dedup();
    assert_eq!(commands.len(), 34);
    assert!(!commands.contains(&0x148d));
    for cmd in commands {
        let frame = AppFrame::zone(cmd, vec![]);
        assert!(
            matches!(
                z.handle_client(&mut c, &ClientFrame { seq: 1, frame }),
                Err(ZoneError::Decode { .. })
            ),
            "{cmd:x}"
        );
    }
}
#[test]
fn preference_and_key_arrays_survive_reopen_and_match_login_crcs() {
    let path = std::env::temp_dir().join(format!(
        "af-settings-{}-{}.sqlite",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut z = service();
    z.store = af_store::Store::open(&path).unwrap();
    let mut a = player(&mut z, A, "Ana");
    let pref = C2ZN_ReqSetPlayerPreference {
        preference: PlayerPreference {
            crc_value: 12,
            default_mode_index: 0,
            mode_count: 1,
            mode_params: vec![ModeParam {
                mode_id: 3,
                match_rule_bits: vec![0, 3, 128, 255],
                ..Default::default()
            }],
            map_count: 2,
            map_indexs: vec![3, 7],
            map_flags: vec![1, 4],
        },
    };
    let sys = C2ZN_ReqSetPlayerSystem {
        system: PlayerSystem {
            version: 4,
            crc_value: 13,
            setting_count: 1,
            setting_data: vec![PlayerSystemSettingData {
                key_type: 6,
                key_command_type: 9,
            }],
            mouse_sensitivity: 23,
            sniper_mouse_sensitivity: 16,
            setting_map_count: 1,
            setting_map_data: vec![PlayerSettingMapData { type_: 4, value: 9 }],
        },
    };
    assert_eq!(
        one::<ZN2C_ResSetPlayerPreference>(&send(&mut z, &mut a, &pref)).result,
        err::ZONE_SUCC
    );
    assert_eq!(one::<ZN2C_ResSetPlayerSystem>(&send(&mut z, &mut a, &sys)).result, err::ZONE_SUCC);
    let plus = C2ZN_ReqSetPlayerMatchSettings { setting_flags: 1 };
    let echoed = send(&mut z, &mut a, &plus);
    assert_eq!(echoed.len(), 1);
    assert_eq!(one::<ZN2C_ResSetPlayerMatchSettings>(&echoed).setting_flags, 1);
    let mut bad = pref.frame().unwrap();
    bad.body[5] = 51;
    assert!(z.handle_client(&mut a, &ClientFrame { seq: 2, frame: bad }).is_err());
    drop(z);
    let mut z = service();
    z.store = af_store::Store::open(&path).unwrap();
    let mut a = Client::new(A);
    assert_eq!(z.store.setting(A).unwrap(), Some(plus));
    for (p, s) in [(0, 13), (12, 0)] {
        let frames = login(&mut z, &mut a, p, s);
        assert!(!frames.iter().any(|f| f.cmd == ZN2C_ResSetPlayerMatchSettings::CMD));
        let settings: ZN2C_NtfPlayerSettings = one(&frames);
        assert_eq!(settings.preference, pref.preference);
        assert_eq!(settings.system, sys.system);
        assert_eq!(frames.iter().filter(|f| f.cmd == 0xa134).count(), 1);
    }
    assert!(!login(&mut z, &mut a, 12, 13).iter().any(|f| f.cmd == 0xa134));
    z.on_transport_ready(&mut a, true).unwrap();
    let relay = send(&mut z, &mut a, &NtfAntibotCliVer(0));
    assert_eq!(one::<ZN2C_NtfPlayerSettings>(&relay).system, sys.system);
    let mut b = player(&mut z, B, "Ben");
    assert!(!login(&mut z, &mut b, 0, 0).iter().any(|f| f.cmd == 0xa134));
    let before = a.session.as_ref().unwrap().state.props.clone();
    let expiry = C2ZN_NtfExpireItem {
        expire_count: 2,
        expire_item_id: vec![100001, 100002],
    };
    assert!(send(&mut z, &mut a, &expiry).is_empty());
    let ntf: ZN2C_NtfPlayerSettings = one(&login(&mut z, &mut a, 12, 13));
    assert_eq!(ntf.expire_item.expire_item_id, expiry.expire_item_id);
    assert_eq!(a.session.unwrap().state.props, before);
    drop(z);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn skill_is_inactive_and_flags_and_client_setting_are_separate() {
    let mut z = service();
    let mut a = player(&mut z, A, "Ana");
    for skill_level in [0, 4, 5, u16::MAX] {
        assert!(send(&mut z, &mut a, &C2ZN_ReqSetSkillLevel { skill_level }).is_empty());
    }
    let flags = C2ZN_ReqSetPlayerMatchSettings { setting_flags: 0xf1020304 };
    assert_eq!(
        one::<ZN2C_ResSetPlayerMatchSettings>(&send(&mut z, &mut a, &flags)).setting_flags,
        flags.setting_flags
    );
    let client = C2ZN_NtfClientSetting {
        display_level: 2,
        cross_hair_shadow: 3,
        cross_hair_color: 4,
        right_left_hand: 1,
    };
    assert!(send(&mut z, &mut a, &client).is_empty());
    assert_eq!(z.store.setting(A).unwrap(), Some(flags));
    assert!(z.store.setting::<C2ZN_ReqSetSkillLevel>(A).unwrap().is_none());
    assert_eq!(z.store.setting(A).unwrap(), Some(client));
    assert!(z.settings_login(&a).unwrap().is_none());
}
#[test]
fn privacy_keeps_personal_and_team_independent() {
    let mut z = service();
    let mut a = player(&mut z, A, "Ana");
    let mut b = player(&mut z, B, "Ben");
    let mut r = ZN2C_ResPlayerPLRecord::default();
    r.pm_record.fight_score = 567;
    r.pm_record.is_available = 1;
    z.store.save_player_record(A, &r).unwrap();
    let get = C2ZN_ReqPlayerPLRecord {
        player_uin: A.into(),
        ..Default::default()
    };
    for (kind, value) in [(0, 1), (1, 0), (0, 9)] {
        assert!(
            send(
                &mut z,
                &mut a,
                &C2ZN_NtfOLRecordPrivate {
                    ol_match_type: kind,
                    is_private: value
                }
            )
            .is_empty()
        );
    }
    assert_eq!(z.store.match_private(A, 1).unwrap(), Some(false));
    assert_eq!(one::<ZN2C_ResPlayerPLRecord>(&send(&mut z, &mut b, &get)).pm_record.fight_score, 0);
    assert_eq!(
        one::<ZN2C_ResPlayerPLRecord>(&send(&mut z, &mut a, &get)).pm_record.fight_score,
        567
    );
    z.store.add_friends(A, B, 5).unwrap();
    assert_eq!(
        one::<ZN2C_ResPlayerPLRecord>(&send(&mut z, &mut b, &get)).pm_record.fight_score,
        567
    );
    z.store.remove_friends(A, B).unwrap();
    send(
        &mut z,
        &mut a,
        &C2ZN_NtfOLRecordPrivate {
            ol_match_type: 0,
            is_private: 0,
        },
    );
    assert_eq!(
        one::<ZN2C_ResPlayerPLRecord>(&send(&mut z, &mut b, &get)).pm_record.fight_score,
        567
    );
}
fn room_pair(z: &mut ZoneService) -> (Client, Client, u64) {
    let mut a = player(z, A, "Ana");
    let b = player(z, B, "Ben");
    let create = room::ReqCreateMatchRoom {
        name: "test".into(),
        fighter_capacity: 8,
        ..Default::default()
    };
    raw(
        z,
        &mut a,
        AppFrame::zone(room::cmd::REQ_CREATEMATCHROOM, create.to_bytes().unwrap()),
    );
    let id = z.rooms.room_of(A).unwrap().id;
    assert_eq!(z.join_room(B, "Ben".into(), id, None).unwrap().1, err::ZONE_SUCC);
    z.rooms.take_outbox(A);
    (a, b, id)
}
#[test]
fn only_host_can_remove_another_waiting_seat() {
    let mut z = service();
    let (mut a, mut b, _) = room_pair(&mut z);
    let mut kick = |who: &mut Client, player_uin| {
        one::<ZN2C_ResKickPlayerOutofRoom>(&send(&mut z, who, &C2ZN_ReqKickPlayerOutofRoom { player_uin })).result
    };
    assert_eq!(kick(&mut b, A.into()), err::ZONE_FAIL);
    assert_eq!(kick(&mut a, A.into()), err::ZONE_FAIL);
    assert_eq!(kick(&mut a, (1 << 32) + u64::from(B)), ZONE_ROOM_PLAYER_NOT_INROOM);
    assert_eq!(kick(&mut a, B.into()), err::ZONE_SUCC);
    assert!(z.rooms.room_of(B).is_none());
    assert_eq!(
        one::<room::ResLeaveMatchRoom>(&z.rooms.take_outbox(B)).reason,
        ZONE_KICKOUTOFROOM_BY_ROOMOWNER
    );
    assert_eq!(
        one::<room::NtfLeaveMatchRoom>(&z.rooms.take_outbox(A)).reason,
        ZONE_KICKOUTOFROOM_BY_ROOMOWNER
    );
}
#[test]
fn active_match_cannot_be_kicked() {
    let mut z = service();
    z.cfg=af_config::ServerToml::parse("[game]\nverify_protocol='off'\n[dedicated_server]\nenabled=true\nhost='127.0.0.1'\nport=7790\nkey='000102030405060708090a0b0c0d0e0f'").unwrap();
    let (mut a, _, _) = room_pair(&mut z);
    raw(&mut z, &mut a, AppFrame::zone(room::cmd::REQ_STARTMATCH, vec![0]));
    let out = send(&mut z, &mut a, &C2ZN_ReqKickPlayerOutofRoom { player_uin: B.into() });
    assert_eq!(one::<ZN2C_ResKickPlayerOutofRoom>(&out).result, ZONE_ROOM_FORBID_KICKOUT_INMATCH);
    assert!(z.rooms.room_of(B).is_some());
}
#[test]
fn idle_candidates_and_ordered_name_results() {
    let mut z = service();
    let (mut a, _, _) = room_pair(&mut z);
    for u in C..C + 12 {
        player(&mut z, u, &format!("P{u}"));
    }
    z.channel_of.insert(C, 2);
    let list: ZN2C_ResLocalIdlePlayerList = one(&send(&mut z, &mut a, &C2ZN_ReqLocalIdlePlayerList::default()));
    assert_eq!(list.count, 10);
    assert_eq!(list.players[0].uin, u64::from(C + 1));
    assert_eq!(list.players[0].nickname, "P10004");
    let query = C2ZN_ReqQueryNameList {
        flag: 0,
        count: 4,
        req_uin: 0,
        name_info: [(B.into(), 1), (99999, 1), ((1 << 32) + u64::from(A), 1), (B.into(), 2)]
            .map(|(id, type_)| CommonNameInfo {
                name: "forged".into(),
                id,
                type_,
            })
            .to_vec(),
    };
    let res: ZN2C_ResQueryNameList = one(&send(&mut z, &mut a, &query));
    assert_eq!(
        res.result,
        [NAME_SUCCESS, NAME_FAIL_NOT_EXIST, NAME_FAIL_INVALID_ID, NAME_FAIL_INVALID_ID]
    );
    assert_eq!(res.name_info[0].name, "Ben");
    assert!(res.name_info[1..].iter().all(|x| x.name.is_empty()));
}
#[test]
fn no_zone_or_stream_provider_and_no_gameplay_authority() {
    let mut z = service();
    let (mut a, _, id) = room_pair(&mut z);
    let join: ZN2C_ResJoinLive = one(&send(
        &mut z,
        &mut a,
        &C2ZN_ReqJoinLive {
            uin: A.into(),
            room_id: id,
        },
    ));
    assert_eq!((join.result, join.room_id), (LIVE_ERR, id));
    let switch: ZN2C_ResSwitchZoneLogin = one(&send(
        &mut z,
        &mut a,
        &C2ZN_ReqSwitchZoneLogin {
            reason: 1,
            sub_channel_id: 2,
        },
    ));
    assert_eq!(switch.result, err::ZONE_FAIL);
    let list: ZN2C_ResListPlayer = one(&send(&mut z, &mut a, &C2ZN_ReqListPlayer::default()));
    assert_eq!((list.is_last, list.count), (1, 0));
    let before = z.store.load_player(A).unwrap();
    for msg in [
        C2ZN_NtfQuitLive {
            uin: B.into(),
            room_id: id,
        }
        .frame(),
        C2ZN_NtfNetBarKey {
            key_len: 2,
            key_data: vec![1, 2],
        }
        .frame(),
        C2ZN_NtfPrecisionPushEffect::default().frame(),
        C2ZN_NtfPlayerRecordStat::default().frame(),
        C2ZN_ReqFileVerify {
            file_count: 1,
            file_list: vec![SHOP_FileVerify {
                file_id: 2,
                file_crc_code: 3,
            }],
        }
        .frame(),
        C2ZN_ReqUpdateCommodifyFile { commodity_file_id: 1 }.frame(),
        C2ZN_NtfGMBanned {
            banned_uin: B.into(),
            hour: 3,
        }
        .frame(),
        C2ZN_NtfGMFreeze {
            freeze_uin: B.into(),
            day: 3,
        }
        .frame(),
        C2ZN_NtfGMCloseRoom { room_id: id }.frame(),
        C2ZN_NtfGMKickoff { kick_uin: B.into() }.frame(),
    ] {
        assert!(raw(&mut z, &mut a, msg.unwrap()).is_empty());
    }
    assert!(z.online.contains(&B));
    assert_eq!(z.rooms.room_of(B).unwrap().id, id);
    assert!(z.rooms.take_outbox(B).is_empty());
    assert_eq!(z.store.load_player(A).unwrap(), before);
}

#[test]
fn impression_words_counts_recent_authors_and_private_remarks() {
    let mut z = service();
    let mut a = player(&mut z, A, "Ana");
    let mut b = player(&mut z, B, "Ben");
    let mut c = player(&mut z, C, "Cam");
    let mark = C2ZN_NtfSetFriendRemark {
        friend_uin: B.into(),
        remark: "Squad".into(),
    };
    send(&mut z, &mut a, &mark);
    assert!(z.store.friend_annotations(A).unwrap().is_empty());
    z.store.add_friends(A, B, 50).unwrap();
    z.on_disconnect(B);
    assert!(send(&mut z, &mut a, &mark).is_empty());
    let set = |z: &mut ZoneService, c: &mut Client, id| {
        one::<ZN2C_ResSetFriendMaluation>(&send(z, c, &C2ZN_ReqSetFriendMaluation { friend_uin: B.into(), id })).result
    };
    assert_eq!(set(&mut z, &mut c, 1001), sns_err::FAIL);
    assert_eq!(set(&mut z, &mut a, 0), SNS_FAIL_WRONG_FMID);
    for id in [1, 255, 1000, 1007, 1016, 1027, 1032, 1043, 1048, 1049] {
        assert_eq!(set(&mut z, &mut a, id), SNS_FAIL_WRONG_FMID);
    }
    for id in [1001, 1017, 1042] {
        assert_eq!(set(&mut z, &mut a, id), sns_err::SUCC)
    }
    assert_eq!(set(&mut z, &mut a, 1001), SNS_FAIL_WRONG_FM_DONE);
    assert_eq!(set(&mut z, &mut a, 1002), SNS_FAIL_WRONG_FM_FULL);
    z.store.add_friends(C, B, 51).unwrap();
    assert_eq!(set(&mut z, &mut c, 1017), sns_err::SUCC);
    z.on_connect(B);
    let restored: ZN2C_NtfSnsInfoList = one(&login(&mut z, &mut b, 0, 0));
    assert!(restored.friend_list.iter().all(|f| f.remark.is_empty()));
    let get = C2ZN_ReqGetFriendMaluation { friend_uin: B.into() };
    let reply: ZN2C_ResGetFriendMaluation = one(&send(&mut z, &mut b, &get));
    let m = reply.friend_maluation;
    assert_eq!(reply.result, sns_err::SUCC);
    assert_eq!(m.maluation_flags, [1 | 1 << 16 | 1 << 41, 0, 0, 0]);
    assert_eq!(m.maluation_times[16], 2);
    assert_eq!(m.new_maluation[..4], [1017, 1042, 1017, 1001]);
    assert_eq!(m.new_uin[..2], [u64::from(C), u64::from(A)]);
    let owner: ZN2C_NtfSnsInfoList = one(&z.sns_frames(A).unwrap());
    assert_eq!(owner.friend_list[0].remark, "Squad");
    assert_eq!(owner.friend_list[0].maluation, [1001, 1017, 1042]);
    let peer: ZN2C_NtfSnsInfoList = one(&z.sns_frames(B).unwrap());
    assert!(peer.friend_list[0].remark.is_empty());
    z.store.remove_friends(A, B).unwrap();
    z.store.add_friends(A, B, 100).unwrap();
    let data = z.store.friend_annotations(A).unwrap();
    assert!(data[&B].remark.is_empty());
    assert!(data[&B].impressions.is_empty());
}
#[test]
fn cards_show_only_contacts_and_teammates_and_never_mint_xp() {
    let mut z = service();
    let mut a = player(&mut z, A, "Ana");
    let mut b = player(&mut z, B, "Ben");
    player(&mut z, C, "Cam");
    player(&mut z, C + 1, "Dan");
    z.store.add_friends(A, B, 23).unwrap();
    let clan = z
        .store
        .create_clan(
            &af_store::Clan {
                name: "Club".into(),
                captain_uin: A,
                max_members: 10,
                ..Default::default()
            },
            1,
        )
        .unwrap()
        .unwrap();
    assert!(z.store.add_clan_member(clan, C, 2, 5).unwrap());
    let state = &mut b.session.as_mut().unwrap().state;
    state.experience = 432;
    z.store.save_player(state, &[], "test").unwrap();
    let logged = z.now() as u32;
    login(&mut z, &mut b, 0, 0);
    z.clock = || 1_798_000_000;
    z.on_disconnect(B);
    let r = C2ZN_ReqSnsCardInfo {
        count: 5,
        friend_uin: vec![B.into(), A.into(), C.into(), (C + 1).into(), (1 << 32) + u64::from(C)],
    };
    let cards: ZN2C_ResSnsCardInfo = one(&send(&mut z, &mut a, &r));
    assert_eq!(cards.friend_uin, [u64::from(B), u64::from(C)]);
    assert_eq!(
        cards.info[0],
        SnsCardInfo {
            experience: 432,
            last_login_time: logged,
            last_logout_time: cards.now,
            offline_stolen_sns_card: 0
        }
    );
    let steal = C2ZN_ReqStealSnsCard {
        friend_uin: B.into(),
        type_: 1,
    };
    assert_eq!(one::<ZN2C_ResStealSnsCard>(&send(&mut z, &mut a, &steal)).result, SNS_SCERR_FAIL);
    assert_eq!(z.store.card_profile(B).unwrap().unwrap().0, 432);
    assert_eq!(z.store.card_profile(A).unwrap().unwrap().0, 0);
}
#[test]
fn qq_completion_including_empty_lists_and_tips() {
    let mut z = service();
    let mut a = player(&mut z, A, "Ana");
    let mut b = player(&mut z, B, "Ben");
    let query = C2ZN_ReqQQFriend::default();
    let empty = send(&mut z, &mut a, &query);
    assert_eq!(one::<ZN2C_NtfQQFriendTime>(&empty).is_last_pkg, 1);
    assert_eq!(one::<ZN2C_NtfPlayerOfQQFriend>(&empty).is_last_pkg, 1);
    assert_eq!(one::<ZN2C_NtfQQFriend>(&empty).count, 0);
    let mut tip = C2ZN_ReqQQTips {
        type_: 1,
        friend_uin: B.into(),
    };
    assert_eq!(one::<ZN2C_ResQQTips>(&send(&mut z, &mut a, &tip)).result, QI_ERR_NOT_QQFRIEND);
    z.store.add_friends(A, B, 23).unwrap();
    login(&mut z, &mut b, 0, 0);
    let group = z.store.add_friend_group(A, "Crew", 10).unwrap().unwrap();
    z.store.set_friend_group(A, B, group).unwrap();
    z.store.set_friend_remark(A, B, "buddy").unwrap();
    for id in C..C + 100 {
        z.store.add_friends(A, id, 24).unwrap();
    }
    let list = send(&mut z, &mut a, &query);
    assert_eq!(list.len(), 13);
    let groups = one::<ZN2C_NtfQQGroup>(&list);
    assert_eq!(groups.qq_group[0].name, "Crew");
    assert_eq!(one::<ZN2C_NtfQQRemark>(&list).friend_remark[0], "buddy");
    assert_eq!(one::<ZN2C_NtfQQStatus>(&list).friend_status[..2], [1, 0]);
    assert_eq!(one::<ZN2C_NtfQQFriend>(&list).qq_friend[0].group_id, [group as u16]);
    for (i, batch) in list[1..].chunks(6).enumerate() {
        let ids = one::<ZN2C_NtfQQFriend>(batch);
        let names = one::<ZN2C_NtfQQFriendName>(batch);
        let times = one::<ZN2C_NtfQQFriendTime>(batch);
        let players = one::<ZN2C_NtfPlayerOfQQFriend>(batch);
        assert_eq!(ids.count, [100, 1][i]);
        assert_eq!(
            [ids.is_last_pkg, names.is_last_pkg, times.is_last_pkg, players.is_last_pkg],
            [i as i8; 4]
        );
        assert_eq!(names.friend_uin, times.friend_uin);
        assert_eq!(names.friend_uin, players.friend_uin);
        if i == 0 {
            assert_eq!(ids.qq_friend[0].uin, B);
            assert_eq!(names.friend_name[0], "Ben");
            assert_eq!(times.friend_time[0], 23);
            assert_eq!(players.last_login_time[0], z.now() as u32);
        }
    }
    assert_eq!(one::<ZN2C_ResQQTips>(&send(&mut z, &mut a, &tip)).result, QI_ERR_ACCOUNT_EXIST);
    tip.type_ = 2;
    assert_eq!(one::<ZN2C_ResQQTips>(&send(&mut z, &mut a, &tip)).result, QI_ERR_FAIL);
}
#[test]
fn request_and_refusal_are_scoped_to_parties_cart_and_id() {
    let mut z = service();
    let mut a = player(&mut z, A, "Ana");
    let mut b = player(&mut z, B, "Ben");
    let mut c = player(&mut z, C, "Cam");
    z.catalog.commodities.get_mut(&200002).unwrap().can_gift = true;
    login(&mut z, &mut a, 0, 0);
    let ask = C2ZN_ReqFriendDemand {
        payer_uin: B.into(),
        commodity_id: 200002,
        price_index: 1,
        remark: "please".into(),
    };
    assert_eq!(
        one::<ZN2C_ResFriendDemand>(&send(&mut z, &mut a, &ask)).result,
        SNS_FRIENDDEMAND_NOTFRIEND
    );
    z.store.add_friends(A, B, 1).unwrap();
    // Give alone never enables the AskFor button.
    assert_eq!(one::<ZN2C_ResFriendDemand>(&send(&mut z, &mut a, &ask)).result, sns_err::FAIL);
    z.catalog.commodities.get_mut(&200002).unwrap().can_ask = true;
    let bad = C2ZN_ReqFriendDemand {
        price_index: 99,
        ..ask.clone()
    };
    assert_eq!(one::<ZN2C_ResFriendDemand>(&send(&mut z, &mut a, &bad)).result, sns_err::FAIL);
    assert!(send(&mut z, &mut a, &ask).is_empty());
    assert!(z.rooms.take_outbox(B).is_empty());
    use af_proto::mail::ZN2C_NtfOfflineMsgList;
    // A player still loading receives the persistent AB02 form only.
    let inbox = login(&mut z, &mut b, 0, 0);
    assert!(!inbox.iter().any(|f| f.cmd == ZN2C_ReqFriendDemand::CMD));
    let req = one::<ZN2C_NtfOfflineMsgList>(&inbox).msg_list.remove(0);
    assert_eq!((req.operator_id,req.sender_uin,req.sender_nickname.as_str()),(EOMI_FRIENDDEMAND,u64::from(A),"Ana"));
    let bytes: Vec<u8> = req.msg_content.blob_data.iter().map(|&b| b as u8).collect();
    assert_eq!(&bytes[..7],b"please\0");
    assert_eq!(&bytes[256..260], &ask.commodity_id.to_le_bytes());
    assert_eq!(&bytes[260..262], &ask.price_index.to_le_bytes());
    assert_eq!(&bytes[262..], &(req.msg_id as u32).to_le_bytes());
    let refusal = C2ZN_ResFriendDemand {
        request_id: req.msg_id as u32,
        result: SNS_FRIENDDEMAND_REFUSE,
        consignee_uin: A.into(),
        commodity_id: ask.commodity_id,
        price_index: ask.price_index,
        remark: String::new(),
    };
    send(&mut z, &mut c, &refusal);
    send(
        &mut z,
        &mut b,
        &C2ZN_ResFriendDemand {
            price_index: 0,
            ..refusal.clone()
        },
    );
    send(
        &mut z,
        &mut b,
        &C2ZN_ResFriendDemand {
            result: sns_err::SUCC,
            ..refusal.clone()
        },
    );
    assert!(z.rooms.take_outbox(A).is_empty());
    assert!(send(&mut z, &mut b, &refusal).is_empty());
    let reply: ZN2C_ResFriendDemand = one(&z.rooms.take_outbox(A));
    assert_eq!(reply.result, SNS_FRIENDDEMAND_REFUSE);
    assert_eq!((reply.payer_uin, reply.payer_nick_name.as_str()), (u64::from(B), "Ben"));
    let saved = one::<ZN2C_NtfOfflineMsgList>(&z.mail_frames(A).unwrap()).msg_list.remove(0);
    assert_eq!((saved.msg_id,saved.operator_id,saved.sender_uin), (reply.msg_id,EOMI_FRIENDDEMAND_FAIL,u64::from(B)));
    send(&mut z, &mut b, &refusal);
    assert!(z.rooms.take_outbox(A).is_empty());
    assert!(z.store.mailbox(B).unwrap().is_empty());
    assert!(z.store.player_gifts(A).unwrap().is_empty());
    send(&mut z, &mut a, &ask);
    let live: ZN2C_ReqFriendDemand = one(&z.rooms.take_outbox(B));
    assert_eq!((live.consignee_uin,live.remark.as_str()),(u64::from(A),"please"));
    assert_ne!(live.msg_id,req.msg_id);
    z.on_disconnect(B);
    z.on_connect(B);
    let mut replay = login(&mut z, &mut b, 0, 0);
    replay.extend(z.rooms.take_outbox(B));
    assert!(!replay.iter().any(|f| f.cmd == ZN2C_ReqFriendDemand::CMD));
    assert_eq!(one::<ZN2C_NtfOfflineMsgList>(&replay).msg_list[0].msg_id,live.msg_id);
}
#[test]
fn trimming_does_not_delete_unclaimed_gifts_or_peer_history() {
    use af_store::mail::{GiftLine, GiftPurchase};
    let mut z = service();
    let mut a = player(&mut z, A, "Ana");
    let mut b = player(&mut z, B, "Ben");
    let owner = &a.session.as_ref().unwrap().state;
    let lines = [GiftLine {
        commodity: 200002,
        price_index: 1,
        hours: 168,
        item_ids: &[100002],
    }];
    let gift = GiftPurchase {
        receiver: B,
        receiver_nickname: "Ben",
        created_at: z.now(),
        lines: &lines,
    };
    let id = z.store.save_gift_purchase(owner, &[], &gift).unwrap()[0].id;
    let msg = C2ZN_NtfDeleteGift {
        count: 2,
        prop_gids: vec![id, u64::MAX],
    };
    send(&mut z, &mut b, &msg);
    assert_eq!(z.store.player_gifts(B).unwrap().len(), 1);
    send(&mut z, &mut a, &msg);
    assert!(z.store.player_gifts(A).unwrap().is_empty());
    assert_eq!(z.store.player_gifts(B).unwrap().len(), 1);
    assert!(z.store.claim_gift(&b.session.as_ref().unwrap().state, id).unwrap());
    send(&mut z, &mut b, &msg);
    assert!(z.store.player_gifts(B).unwrap().is_empty());
    assert!(z.store.received_gift(B, id).unwrap().unwrap().claimed);
}
#[test]
fn speaker_checks_type_and_inventory_then_sends_once() {
    use af_proto::chat::*;
    let mut z = service();
    let mut a = player(&mut z, A, "Ana");
    player(&mut z, B, "Ben");
    let r = C2ZN_ReqTromba {
        type_: 0,
        info: "hello".into(),
        pkg_count: 1,
        chat_pkg: vec![ChatPkg::default()],
    };
    assert_eq!(one::<ZN2C_ResChatError>(&send(&mut z, &mut a, &r)).error_info, STATUS_ERROR);
    let mut item = z.catalog.items[&100002].clone();
    item.id = 200;
    item.resource_id = Some((5 << 60) | (6 << 52));
    z.catalog.items.insert(200, item);
    let s = &mut a.session.as_mut().unwrap().state;
    let mut p = s.props[0].clone();
    p.gid = s.alloc_gid(A);
    p.item_id = 200;
    p.owner_gid = 0;
    p.expires_at = 0;
    let gid = p.gid;
    s.props.push(p);
    z.store.save_player(s, &[], "test").unwrap();
    let mut stale = Client::new(A);
    z.ensure_session(&mut stale).unwrap();
    for invalid in [
        C2ZN_ReqTromba {
            info: "a".repeat(41),
            ..r.clone()
        },
        C2ZN_ReqTromba { type_: 1, ..r.clone() },
        C2ZN_ReqTromba {
            chat_pkg: vec![ChatPkg {
                chat_info_type: 2,
                chat_info: ChatInfo::LotteryForChat(Default::default()),
            }],
            ..r.clone()
        },
    ] {
        assert_eq!(one::<ZN2C_ResChatError>(&send(&mut z, &mut a, &invalid)).error_info, STATUS_ERROR);
    }
    assert!(z.rooms.take_outbox(B).is_empty());
    let frames = send(&mut z, &mut a, &r);
    assert_eq!(frames.iter().map(|f| f.cmd).collect::<Vec<_>>(), [0xa00a, 0xa408]);
    let update: af_proto::NtfUpdatePlayerProperty = one(&frames);
    assert_eq!(update.reason, enums::EUpdatePropertyType_CONSUMESTACK);
    assert_eq!(update.props[0].op_type, update_op::DEL);
    assert_eq!(one::<ZN2C_ResChatCheck>(&frames).chat_type, 0);
    assert!(z.store.load_player(A).unwrap().unwrap().prop(gid).is_none());
    let notice: ZN2C_NtfChatSystem = one(&z.rooms.take_outbox(B));
    assert_eq!((notice.uin, notice.type_, notice.info.as_str()), (u64::from(A), 10, "hello"));
    assert_eq!(notice.chat_pkg, r.chat_pkg);
    assert!(z.rooms.take_outbox(A).is_empty());
    assert_eq!(one::<ZN2C_ResChatError>(&send(&mut z, &mut stale, &r)).error_info, STATUS_ERROR);
    assert!(z.rooms.take_outbox(B).is_empty());
}
