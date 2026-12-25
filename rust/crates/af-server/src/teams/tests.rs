use super::*;
use af_proto::room::MatchSettings;
use af_tdr::frame::ClientFrame;

fn zone() -> ZoneService {
    let cfg = af_config::ServerToml::parse("[game]\nverify_protocol='off'\n[dedicated_server]\nenabled=true\nhost='127.0.0.1'\nport=7788")
        .unwrap();
    let catalog = af_catalog::Catalog::from_plaintext(crate::tests::ITEMS, crate::tests::COMMS).unwrap();
    ZoneService::new(cfg, catalog, af_store::Store::in_memory().unwrap())
}
fn player(z: &mut ZoneService, u: u32) -> Client {
    let mut c = Client::new(u);
    z.on_connect(u);
    z.ensure_session(&mut c).unwrap();
    c.session.as_mut().unwrap().state.nickname = Some(format!("p{u}"));
    c
}
fn send<M: Message>(z: &mut ZoneService, c: &mut Client, m: M) -> Vec<AppFrame> {
    z.handle_client(
        c,
        &ClientFrame {
            seq: 1,
            frame: m.frame().unwrap(),
        },
    )
    .unwrap()
}
fn read<M: Message>(f: &AppFrame) -> M {
    assert_eq!(f.cmd, M::CMD);
    M::from_bytes(&f.body).unwrap()
}
fn cmds(f: &[AppFrame]) -> Vec<u16> {
    f.iter().map(|f| f.cmd).collect()
}
fn list(ids: &[u64]) -> UinList {
    UinList {
        cnt: ids.len() as u8,
        uin: ids.to_vec(),
    }
}
fn settings() -> MatchSettings {
    MatchSettings {
        mode_id: 17,
        sub_mode_id: 2,
        map_id: 8,
        ..Default::default()
    }
}

#[test]
fn all_client_commands_are_unique_and_decode_strict_bodies() {
    let mut z = zone();
    let mut a = player(&mut z, 10001);
    let expected = TEAMS_MACROS
        .iter()
        .filter(|(name, _)| name.starts_with("ID_C2ZN_"))
        .map(|(_, id)| *id as u16)
        .collect::<HashSet<_>>();
    assert_eq!(TEAMS_HANDLED.len(), 57);
    assert_eq!(TEAMS_HANDLED.iter().copied().collect::<HashSet<_>>(), expected);
    for &cmd in TEAMS_HANDLED {
        assert!(!crate::rooms::ROOM_HANDLED.contains(&cmd));
        let req = ClientFrame {
            seq: 0,
            frame: AppFrame::zone(cmd, vec![]),
        };
        assert!(matches!(z.handle_client(&mut a, &req), Err(ZoneError::Decode { .. })), "{cmd:x}");
    }
    assert_eq!(C2ZN_Req_StartMatch::CMD, 0x1020);
    assert_eq!(C2ZN_Req_StartMatch::SPEC.native_size, 469);
    assert!(C2ZN_Req_StartMatch::from_bytes(&[0]).is_err());
    assert!(C2ZN_ResDscPingInfo::from_bytes(&[255, 255]).is_err());
    assert!(z.teams.parties.is_empty());
}

#[test]
fn invitation_is_bound_to_sender_and_target_refusal_is_one_shot() {
    let mut z = zone();
    let (mut a, mut b, mut c) = (player(&mut z, 10001), player(&mut z, 10002), player(&mut z, 10003));
    let mut r = C2ZN_Req_InviteJoinTeam {
        team_id: TEAMID_INIT,
        leader: 10003,
        inv_fri_list: list(&[10002, 10002, 10001, 999]),
        inv_clan_list: list(&[10002]),
    };
    assert!(send(&mut z, &mut a, r.clone()).is_empty());
    r.leader = 10001;
    let id = read::<ZN2C_Res_Teamid>(&send(&mut z, &mut a, r.clone())[0]);
    assert_eq!((id.uin, id.result), (10001, TEAM_ERR_SUCC));
    assert_ne!(id.team_id, TEAMID_INIT);
    let inbox = z.rooms.take_outbox(10002);
    assert_eq!(cmds(&inbox), [0x1002]);
    let offer = read::<ZN2C_Req_InviteJoinTeam>(&inbox[0]);
    assert_eq!(
        (offer.inv_uin, offer.leader_info.uin, offer.leader_info.nick_name),
        (10001, 10001, "p10001".into())
    );
    let team_id = id.team_id;
    let yes = C2ZN_Res_InviteJoinTeam {
        team_id,
        is_agree: 1,
        reason: 0,
    };
    assert!(send(&mut z, &mut c, yes.clone()).is_empty());
    assert!(
        send(
            &mut z,
            &mut b,
            C2ZN_Res_InviteJoinTeam {
                team_id,
                is_agree: 0,
                reason: 101
            }
        )
        .is_empty()
    );
    let refusal = read::<ZN2C_Res_RefuseJoinTeam>(&z.rooms.take_outbox(10001)[0]);
    assert_eq!(
        (refusal.uin, refusal.nick_name, refusal.reason, refusal.team_id),
        (10002, "p10002".into(), 101, team_id)
    );
    assert!(send(&mut z, &mut b, yes.clone()).is_empty());
    r.team_id = team_id;
    assert!(send(&mut z, &mut a, r).is_empty());
    z.rooms.take_outbox(10002);
    let joined = send(&mut z, &mut b, yes);
    let roster = read::<ZN2C_Ntf_JoinTeam>(&joined[0]);
    assert_eq!(roster.cnt, 2);
    assert_eq!((roster.team[0].role, roster.team[1].role), (0, 1));
    assert_eq!(roster.team.iter().map(|m| m.uin).collect::<Vec<_>>(), [10001, 10002]);
    assert_eq!(z.rooms.take_outbox(10001)[0].body, joined[0].body);
    assert!(
        send(
            &mut z,
            &mut b,
            C2ZN_Ntf_ReadyFight {
                team_id,
                uin: 10001,
                record_flag: 0
            }
        )
        .is_empty()
    );
    assert!(send(&mut z, &mut b, C2ZN_Ntf_DismissTeam { team_id, uin: 10002 }).is_empty());
    send(&mut z, &mut a, C2ZN_Ntf_Leader2PLMatch { team_id, uin: 10001 });
    assert_eq!(read::<ZN2C_Ntf_Leader2PLMatch>(&z.rooms.take_outbox(10002)[0]).team_id, team_id);
    send(&mut z, &mut a, C2ZN_Ntf_LeaderBack2Team { team_id, uin: 10001 });
    assert_eq!(read::<ZN2C_Ntf_LeaderBack2Team>(&z.rooms.take_outbox(10002)[0]).uin, 10001);
    send(&mut z, &mut a, C2ZN_Ntf_RemoveMember { team_id, uin: 10002 });
    assert_eq!(read::<ZN2C_Ntf_RemoveMember>(&z.rooms.take_outbox(10002)[0]).uin, 10002);
    assert!(z.teams.party_of(10002).is_none());
}

fn invite(z: &mut ZoneService, a: &mut Client, k: Kind, ids: &[u64]) -> u32 {
    let team_id = TEAMID_INIT;
    let uin = a.uin.into();
    match k {
        Personal => {
            read::<ZN2C_Res_Teamid>(
                &send(
                    z,
                    a,
                    C2ZN_Req_InviteJoinTeam {
                        team_id,
                        leader: uin,
                        inv_fri_list: list(ids),
                        ..Default::default()
                    },
                )[0],
            )
            .team_id
        }
        Bounty => {
            read::<ZN2C_Res_BT_Teamid>(
                &send(
                    z,
                    a,
                    C2ZN_Req_BT_InviteJoinTeam {
                        team_id,
                        leader_info: BTeamPlayerInfo {
                            uin,
                            nick_name: "forged".into(),
                            bounty_match_mode: 2,
                            ..Default::default()
                        },
                        inv_fri_list: list(ids),
                        ..Default::default()
                    },
                )[0],
            )
            .team_id
        }
        Clan => {
            read::<ZN2C_Res_CT_Teamid>(
                &send(
                    z,
                    a,
                    C2ZN_Req_CT_InviteJoinTeam {
                        team_id,
                        leader_info: CTeamPlayerInfo { uin, ..Default::default() },
                        inv_clan_list: list(ids),
                    },
                )[0],
            )
            .team_id
        }
        Guide => {
            read::<ZN2C_Res_GT_Teamid>(
                &send(
                    z,
                    a,
                    C2ZN_Req_GT_InviteJoinTeam {
                        team_id,
                        leader_info: GTeamPlayerInfo { uin, ..Default::default() },
                        match_pad: GTeamMatchInfo {
                            match_info: vec![1, 2, 3, 4],
                        },
                        inv_fri_list: list(ids),
                        ..Default::default()
                    },
                )[0],
            )
            .team_id
        }
    }
}

fn party(z: &mut ZoneService, k: Kind) -> (Client, Vec<Client>, u32) {
    let mut a = player(z, 10001);
    let ids = if k == Clan { vec![10002, 10003, 10004, 10005] } else { vec![10002] };
    let mut members = ids.iter().map(|u| player(z, *u as u32)).collect::<Vec<_>>();
    if k == Clan {
        let clan = z
            .store
            .create_clan(
                &af_store::Clan {
                    name: "test".into(),
                    captain_uin: 10001,
                    max_members: 6,
                    ..Default::default()
                },
                1,
            )
            .unwrap()
            .unwrap();
        for b in &members {
            assert!(z.store.add_clan_member(clan, b.uin, 2, 0).unwrap());
        }
    }
    let team_id = invite(z, &mut a, k, &ids);
    assert_ne!(team_id, TEAMID_INIT);
    for b in &mut members {
        let inbox = z.rooms.take_outbox(b.uin);
        let f = &inbox[0];
        let response = match k {
            Personal => {
                assert_eq!(read::<ZN2C_Req_InviteJoinTeam>(f).team_id, team_id);
                send(
                    z,
                    b,
                    C2ZN_Res_InviteJoinTeam {
                        team_id,
                        is_agree: 1,
                        reason: 0,
                    },
                )
            }
            Bounty => {
                let info = read::<ZN2C_Req_BT_InviteJoinTeam>(f).leader_info;
                assert_eq!((info.nick_name, info.bounty_match_mode), ("p10001".into(), 2));
                send(
                    z,
                    b,
                    C2ZN_Res_BT_InviteJoinTeam {
                        team_id,
                        is_agree: 1,
                        reason: 0,
                    },
                )
            }
            Clan => {
                assert_eq!(read::<ZN2C_Req_CT_InviteJoinTeam>(f).team_id, team_id);
                send(
                    z,
                    b,
                    C2ZN_Res_CT_InviteJoinTeam {
                        team_id,
                        is_agree: 1,
                        reason: 0,
                    },
                )
            }
            Guide => {
                assert_eq!(read::<ZN2C_Req_GT_InviteJoinTeam>(f).match_pad.match_info, [1, 2, 3, 4]);
                send(
                    z,
                    b,
                    C2ZN_Res_GT_InviteJoinTeam {
                        team_id,
                        is_agree: 1,
                        reason: 0,
                    },
                )
            }
        };
        assert_eq!(
            cmds(&response),
            [match k {
                Personal => 0x1005,
                Bounty => 0x1205,
                Clan => 0x1284,
                Guide => 0x1305,
            }]
        );
        if k == Guide {
            let roster = read::<ZN2C_Ntf_GT_JoinTeam>(&response[0]);
            assert_eq!((roster.team[0].role, roster.team[0].state, roster.team[1].state), (0, 1, 0));
        }
        assert_eq!(z.rooms.take_outbox(10001)[0].body, response[0].body);
    }
    for b in &members {
        z.rooms.take_outbox(b.uin);
    }
    (a, members, team_id)
}

fn ready(z: &mut ZoneService, b: &mut Client, k: Kind, team_id: u32) {
    let uin = b.uin.into();
    let out = match k {
        Personal => send(
            z,
            b,
            C2ZN_Ntf_ReadyFight {
                team_id,
                uin,
                record_flag: 1,
            },
        ),
        Bounty => send(z, b, C2ZN_Ntf_BT_ReadyFight { team_id, uin }),
        Clan => send(z, b, C2ZN_Ntf_CT_ReadyFight { team_id, uin }),
        Guide => send(
            z,
            b,
            C2ZN_Ntf_GT_ReadyFight {
                team_id,
                uin,
                mode_id: 17,
                sub_mode_id: 2,
                map_id: 8,
                hard_level: 1,
            },
        ),
    };
    let peer = z.rooms.take_outbox(10001);
    assert_eq!(
        cmds(&peer),
        [match k {
            Personal => 0x1011,
            Bounty => 0x1211,
            Clan => 0x1291,
            Guide => 0x1311,
        }]
    );
    if k == Clan {
        assert_eq!(peer[0].body, out[0].body);
    } else {
        assert!(out.is_empty());
    }
}

fn start(z: &mut ZoneService, a: &mut Client, k: Kind, team_id: u32) -> i32 {
    let uin = a.uin.into();
    match k {
        Personal => {
            read::<ZN2C_Res_StartMatch>(
                &send(
                    z,
                    a,
                    C2ZN_Req_StartMatch {
                        team_id,
                        uin,
                        match_mode: 6,
                        ..Default::default()
                    },
                )[0],
            )
            .result
        }
        Bounty => {
            read::<ZN2C_Res_BT_StartMatch>(
                &send(
                    z,
                    a,
                    C2ZN_Req_BT_StartMatch {
                        team_id,
                        uin,
                        bounty_match_mode: 2,
                        ..Default::default()
                    },
                )[0],
            )
            .result
        }
        Clan => {
            read::<ZN2C_Res_CT_StartMatch>(
                &send(
                    z,
                    a,
                    C2ZN_Req_CT_StartMatch {
                        team_id,
                        uin,
                        ..Default::default()
                    },
                )[0],
            )
            .result
        }
        Guide => {
            read::<ZN2C_Res_GT_StartMatch>(
                &send(
                    z,
                    a,
                    C2ZN_Req_GT_StartMatch {
                        team_id,
                        uin,
                        match_settings: settings(),
                        map_ids: vec![8, 9],
                        map_count: 2,
                        ..Default::default()
                    },
                )[0],
            )
            .result
        }
    }
}

#[test]
fn all_variants_ready_cancel_match_stop_assign_and_fight() {
    for (k, ok, matching, stopped, online_type) in [
        (Personal, STAT_ERR_SUCC, 0x1022, 0x1025, 1),
        (Bounty, BOUNTYMATCH_ERR_SUCC, 0x1222, 0x1226, 3),
        (Clan, STAT_ERR_SUCC, 0x12a2, 0x12a6, 2),
        (Guide, ROOMALLOC_ERR_SUCC, 0x1322, 0x1326, 0),
    ] {
        let mut z = zone();
        let (mut a, mut bs, team_id) = party(&mut z, k);
        let b = &mut bs[0];
        assert_eq!(start(&mut z, b, k, team_id), i32::from(k.errors().not_leader));
        assert_eq!(start(&mut z, &mut a, k, team_id), i32::from(k.errors().not_ready));
        ready(&mut z, b, k, team_id);
        let uin = 10002;
        let agreed = match k {
            Personal => read::<ZN2C_Res_CancelReady>(&send(&mut z, b, C2ZN_Req_CancelReady { team_id, uin })[0]).is_agree,
            Bounty => read::<ZN2C_Res_BT_CancelReady>(&send(&mut z, b, C2ZN_Req_BT_CancelReady { team_id, uin })[0]).is_agree,
            Clan => read::<ZN2C_Res_CT_CancelReady>(&send(&mut z, b, C2ZN_Req_CT_CancelReady { team_id, uin })[0]).is_agree,
            Guide => read::<ZN2C_Res_GT_CancelReady>(&send(&mut z, b, C2ZN_Req_GT_CancelReady { team_id, uin })[0]).is_agree,
        };
        assert_eq!(agreed, 1);
        assert_eq!(
            cmds(&z.rooms.take_outbox(10001)),
            [match k {
                Personal => 0x1014,
                Bounty => 0x1214,
                Clan => 0x1294,
                Guide => 0x1314,
            }]
        );
        for b in &mut bs {
            ready(&mut z, b, k, team_id);
        }
        for b in &bs {
            z.rooms.take_outbox(b.uin);
        }
        assert_eq!(start(&mut z, &mut a, k, team_id), i32::from(ok));
        for b in &bs {
            assert_eq!(cmds(&z.rooms.take_outbox(b.uin)), [matching]);
        }
        let token = z.pending_team_matches().next().unwrap().0;
        assert_eq!(start(&mut z, &mut a, k, team_id), i32::from(k.errors().matching));
        let uin = 10001;
        let result = match k {
            Personal => {
                read::<ZN2C_Res_StopMatch>(
                    &send(
                        &mut z,
                        &mut a,
                        C2ZN_Req_StopMatch {
                            team_id,
                            uin,
                            is_time_out: 1,
                        },
                    )[0],
                )
                .result
            }
            Bounty => {
                read::<ZN2C_Res_BT_StopMatch>(
                    &send(
                        &mut z,
                        &mut a,
                        C2ZN_Req_BT_StopMatch {
                            team_id,
                            uin,
                            is_time_out: 0,
                        },
                    )[0],
                )
                .result
            }
            Clan => {
                read::<ZN2C_Res_CT_StopMatch>(
                    &send(
                        &mut z,
                        &mut a,
                        C2ZN_Req_CT_StopMatch {
                            team_id,
                            uin,
                            is_time_out: 0,
                        },
                    )[0],
                )
                .result
            }
            Guide => {
                read::<ZN2C_Res_GT_StopMatch>(
                    &send(
                        &mut z,
                        &mut a,
                        C2ZN_Req_GT_StopMatch {
                            team_id,
                            uin,
                            is_time_out: 0,
                        },
                    )[0],
                )
                .result
            }
        };
        assert_eq!(result, i32::from(ok));
        assert!(!z.assign_team_match(token, settings()).unwrap());
        for b in &bs {
            assert_eq!(cmds(&z.rooms.take_outbox(b.uin)), [stopped]);
        }
        assert_eq!(start(&mut z, &mut a, k, team_id), i32::from(ok));
        assert!(!z.assign_team_match(token, settings()).unwrap());
        let token = z.pending_team_matches().next().unwrap().0;
        if k == Guide {
            assert!(!z.assign_team_match(token, MatchSettings { map_id: 99, ..settings() }).unwrap());
        }
        assert!(z.assign_team_match(token, settings()).unwrap());
        let frames = z.rooms.take_outbox(10001);
        if k == Guide {
            assert_eq!(read::<ZN2C_NtfStartRoomAllocMatch>(&frames[0]).result, ok);
        } else {
            let assigned = read::<ZN2C_NtfStartOnlineMatch>(&frames[0]);
            assert_eq!(
                (assigned.result, assigned.online_match_type, assigned.map_id, assigned.ds_info.port),
                (MATCH_ERR_SUCC, online_type, 8, 7788)
            );
            assert_eq!(assigned.members.len(), bs.len() + 1);
        }
        assert!(z.rooms.is_empty());
        assert!(z.rooms.allocated(10001));
        for b in &bs {
            assert_eq!(
                cmds(&z.rooms.take_outbox(b.uin)),
                [matching, if k == Guide { 0xa3a5 } else { 0xf107 }]
            );
        }
        let b = &mut bs[0];
        macro_rules! events {
            ($fight:ident,$escape:ident,$over:ident,$first:expr) => {{
                for f in [
                    send(&mut z, b, $fight { team_id, uin: 10002 }),
                    send(&mut z, b, $escape { team_id, uin: 10002 }),
                    send(&mut z, b, $over { team_id, uin: 10002 }),
                ] {
                    assert!(f.is_empty());
                }
                assert_eq!(cmds(&z.rooms.take_outbox(10001)), [$first, $first + 2, $first + 4]);
            }};
        }
        match k {
            Personal => events!(C2ZN_Ntf_Fighting, C2ZN_Ntf_BreakFighting, C2ZN_Ntf_FightOver, 0x1031),
            Bounty => events!(C2ZN_Ntf_BT_Fighting, C2ZN_Ntf_BT_BreakFighting, C2ZN_Ntf_BT_FightOver, 0x1231),
            Clan => events!(C2ZN_Ntf_CT_Fighting, C2ZN_Ntf_CT_BreakFighting, C2ZN_Ntf_CT_FightOver, 0x12a8),
            Guide => events!(C2ZN_Ntf_GT_Fighting, C2ZN_Ntf_GT_BreakFighting, C2ZN_Ntf_GT_FightOver, 0x1331),
        }
        assert!(!z.rooms.allocated(10002));
        z.on_disconnect(10001);
        assert!(!z.rooms.allocated(10001));
        assert!(z.teams.parties.is_empty());
    }
}

#[test]
fn settings_reset_ready_and_only_the_leader_can_change_them() {
    let mut z = zone();
    let (mut a, mut bs, team_id) = party(&mut z, Bounty);
    let b = &mut bs[0];
    ready(&mut z, b, Bounty, team_id);
    let pay = C2ZN_Ntf_BT_ChangePayType { team_id, pay_type: 1 };
    send(&mut z, b, pay.clone());
    assert_eq!(z.teams.parties[&team_id].options.pay, 0);
    send(&mut z, &mut a, pay);
    assert_eq!(read::<ZN2C_Ntf_BT_ChangePayType>(&z.rooms.take_outbox(10002)[0]).pay_type, 1);
    assert_eq!(start(&mut z, &mut a, Bounty, team_id), i32::from(BTEAM_ERR_NOTALLREADY));
    ready(&mut z, b, Bounty, team_id);
    assert_eq!(start(&mut z, &mut a, Bounty, team_id), i32::from(BTEAM_ERR_PAYTYPE));
    send(
        &mut z,
        &mut a,
        C2ZN_Ntf_BT_ChangeMatchMode {
            team_id,
            bounty_match_mode: 4,
            charge_tp: 75,
        },
    );
    let change = read::<ZN2C_Ntf_BT_ChangeMatchMode>(&z.rooms.take_outbox(10002)[0]);
    assert_eq!((change.bounty_match_mode, change.charge_tp), (4, 75));
    assert_eq!(z.teams.parties[&team_id].members[1].state, STATE_INIT);
    send(&mut z, &mut a, C2ZN_Ntf_BT_RemoveMember { team_id, uin: 10002 });
    assert_eq!(read::<ZN2C_Ntf_BT_RemoveMember>(&z.rooms.take_outbox(10002)[0]).uin, 10002);

    let mut z = zone();
    let (mut a, mut bs, team_id) = party(&mut z, Guide);
    ready(&mut z, &mut bs[0], Guide, team_id);
    let match_pad = GTeamMatchInfo {
        match_info: vec![4, 3, 2, 1],
    };
    send(
        &mut z,
        &mut a,
        C2ZN_Ntf_GT_ChangeMatchMode {
            team_id,
            match_pad: match_pad.clone(),
        },
    );
    assert_eq!(
        read::<ZN2C_Ntf_GT_ChangeMatchMode>(&z.rooms.take_outbox(10002)[0]).match_pad,
        match_pad
    );
    assert_eq!(start(&mut z, &mut a, Guide, team_id), i32::from(GTEAM_ERR_NOTALLREADY));
    let kick = C2ZN_Req_GT_RemoveMember { team_id, uin: 10002 };
    let rejected = read::<ZN2C_Res_GT_RemoveMember>(&send(&mut z, &mut bs[0], kick.clone())[0]);
    assert_eq!((rejected.result, rejected.reason), (0, GTEAM_ERR_NOTLEADER));
    let ok = read::<ZN2C_Res_GT_RemoveMember>(&send(&mut z, &mut a, kick)[0]);
    assert_eq!((ok.result, ok.uin), (1, 10002));
    assert_eq!(cmds(&z.rooms.take_outbox(10002)), [0x130c]);
}

#[test]
fn clan_membership_and_idle_kick() {
    let mut z = zone();
    let (mut a, mut bs, team_id) = party(&mut z, Clan);
    let mut stranger = player(&mut z, 10006);
    invite(&mut z, &mut stranger, Personal, &[10001]);
    z.rooms.take_outbox(10001);
    send(
        &mut z,
        &mut a,
        C2ZN_Req_CT_InviteJoinTeam {
            team_id,
            leader_info: CTeamPlayerInfo {
                uin: 10001,
                ..Default::default()
            },
            inv_clan_list: list(&[10006]),
        },
    );
    assert!(z.rooms.take_outbox(10006).is_empty());
    z.rooms.take_outbox(10001);
    ready(&mut z, &mut bs[0], Clan, team_id);
    let kick = C2ZN_Req_CT_RemoveMember { team_id, uin: 10002 };
    let denied = read::<ZN2C_Res_CT_RemoveMember>(&send(&mut z, &mut a, kick.clone())[0]);
    assert_eq!((denied.result, denied.reason), (0, CTEAM_ERR_MEMBERISREADY));
    send(&mut z, &mut bs[0], C2ZN_Req_CT_CancelReady { team_id, uin: 10002 });
    let ok = read::<ZN2C_Res_CT_RemoveMember>(&send(&mut z, &mut a, kick)[0]);
    assert_eq!((ok.result, ok.reason), (1, CTEAM_ERR_SUCC));
    assert_eq!(cmds(&z.rooms.take_outbox(10002)), [0x128b]);
    assert_eq!(start(&mut z, &mut a, Clan, team_id), i32::from(CTEAM_ERR_MEMBERCOUNT));
}

#[test]
fn exit_dismiss_and_disconnect_clear_membership_and_invites() {
    for (k, exit, dismiss) in [
        (Personal, 0x1009, 0x1041),
        (Bounty, 0x1209, 0x1241),
        (Clan, 0x1288, 0x12ae),
        (Guide, 0x1309, 0x1341),
    ] {
        let mut z = zone();
        let (a, mut bs, team_id) = party(&mut z, k);
        let b = &mut bs[0];
        let uin = 10002;
        let out = match k {
            Personal => send(&mut z, b, C2ZN_Ntf_ExitTeam { team_id, uin }),
            Bounty => send(&mut z, b, C2ZN_Ntf_BT_ExitTeam { team_id, uin }),
            Clan => send(&mut z, b, C2ZN_Ntf_CT_ExitTeam { team_id, uin }),
            Guide => send(&mut z, b, C2ZN_Ntf_GT_ExitTeam { team_id, uin }),
        };
        if k == Clan {
            assert_eq!(cmds(&out), [exit])
        } else {
            assert!(out.is_empty())
        }
        assert_eq!(cmds(&z.rooms.take_outbox(10001)), [exit]);
        assert_eq!(z.teams.party_of(10002), None);
        z.on_disconnect(a.uin);
        assert!(z.teams.parties.is_empty());
        let mut z = zone();
        let (mut leader, _, team_id) = party(&mut z, k);
        let uin = leader.uin.into();
        let out = match k {
            Personal => send(&mut z, &mut leader, C2ZN_Ntf_DismissTeam { team_id, uin }),
            Bounty => send(&mut z, &mut leader, C2ZN_Ntf_BT_DismissTeam { team_id, uin }),
            Clan => send(&mut z, &mut leader, C2ZN_Ntf_CT_DismissTeam { team_id, uin }),
            Guide => send(&mut z, &mut leader, C2ZN_Ntf_GT_DismissTeam { team_id, uin }),
        };
        assert!(out.is_empty());
        assert_eq!(cmds(&z.rooms.take_outbox(10002)), [dismiss]);
        assert!(z.teams.parties.is_empty());
        z.on_disconnect(10002);
        assert!(z.rooms.take_outbox(10002).is_empty());
    }
}

#[test]
fn pending_invite_and_matching_do_not_survive_reconnect() {
    let mut z = zone();
    let (mut a, mut bs, team_id) = party(&mut z, Personal);
    let mut c = player(&mut z, 10003);
    send(
        &mut z,
        &mut a,
        C2ZN_Req_InviteJoinTeam {
            team_id,
            leader: 10001,
            inv_fri_list: list(&[10003]),
            ..Default::default()
        },
    );
    z.on_disconnect(10003);
    z.on_connect(10003);
    assert!(z.rooms.take_outbox(10003).is_empty());
    assert!(
        send(
            &mut z,
            &mut c,
            C2ZN_Res_InviteJoinTeam {
                team_id,
                is_agree: 1,
                reason: 0
            }
        )
        .is_empty()
    );
    ready(&mut z, &mut bs[0], Personal, team_id);
    assert_eq!(start(&mut z, &mut a, Personal, team_id), i32::from(STAT_ERR_SUCC));
    z.on_disconnect(10002);
    assert!(z.pending_team_matches().next().is_none());
    assert_eq!(cmds(&z.rooms.take_outbox(10001)), [0x1024, 0x1009]);
    assert!(z.rooms.take_outbox(10002).is_empty());
}

fn solo(maps: &[u32]) -> C2ZN_ReqStartRoomAlloc {
    C2ZN_ReqStartRoomAlloc {
        player_uin: 10001,
        match_settings: settings(),
        map_count: maps.len() as u8,
        map_ids: maps.to_vec(),
        player_hard_level: 0,
    }
}

#[test]
fn solo_map_choice_quit_ping_and_return_to_panel() {
    let mut z = zone();
    let mut a = player(&mut z, 10001);
    for bad in [
        solo(&[]),
        solo(&[u32::MAX]),
        C2ZN_ReqStartRoomAlloc {
            player_uin: 10002,
            ..solo(&[8])
        },
    ] {
        assert_eq!(
            read::<ZN2C_ResStartRoomAlloc>(&send(&mut z, &mut a, bad)[0]).result,
            i32::from(ROOMALLOC_ERR_FAIL)
        );
    }
    let out = send(&mut z, &mut a, solo(&[8, 9]));
    assert_eq!(cmds(&out), [0xa3a2]);
    assert_eq!(read::<ZN2C_ResStartRoomAlloc>(&out[0]).result, i32::from(ROOMALLOC_ERR_SUCC));
    let first = z.pending_room_allocations().next().unwrap().0;
    let ping = C2ZN_ResDscPingInfo {
        count: 1,
        dsc_ping_list: vec![DscPingInfo {
            avg_ping_ms: 32,
            ..Default::default()
        }],
    };
    assert!(send(&mut z, &mut a, ping).is_empty());
    assert!(!z.assign_room_map(first, 10).unwrap());
    let out = send(
        &mut z,
        &mut a,
        C2ZN_ReqQuitRoomAlloc {
            player_uin: 10001,
            is_time_out: 1,
        },
    );
    assert_eq!(read::<ZN2C_ResQuitRoomAlloc>(&out[0]).result, i32::from(ROOMALLOC_ERR_SUCC));
    send(&mut z, &mut a, solo(&[8, 9]));
    assert!(!z.assign_room_map(first, 8).unwrap());
    let second = z.pending_room_allocations().next().unwrap().0;
    assert!(z.assign_room_map(second, 9).unwrap());
    let f = read::<ZN2C_NtfStartRoomAllocMatch>(&z.rooms.take_outbox(10001)[0]);
    assert_eq!(
        (f.map_id, f.mode_id, f.sub_mode_id, f.count, f.room_capacity, f.ds_info.port),
        (9, 17, 2, 1, 1, 7788)
    );
    assert!(send(&mut z, &mut a, C2ZN_NtfQuitRAMatch { reason: 0 }).is_empty());
    assert!(!z.rooms.allocated(10001));
    assert_eq!(cmds(&send(&mut z, &mut a, solo(&[8]))), [0xa3a2, 0xa3a5]);
    z.on_disconnect(10001);
    assert!(!z.rooms.allocated(10001));
    z.on_connect(10001);
    z.cfg.dedicated_server.enabled = false;
    let out = send(&mut z, &mut a, solo(&[8]));
    assert_eq!(read::<ZN2C_ResStartRoomAlloc>(&out[0]).result, i32::from(ROOMALLOC_ERR_FAIL));
    assert!(!z.rooms.allocated(10001));
}

#[test]
fn explicit_guide_map_uses_private_per_player_tickets_and_rolls_back_refusals() {
    for accept in [true, false] {
        let mut z = zone();
        let (mut a, mut bs, team_id) = party(&mut z, Guide);
        ready(&mut z, &mut bs[0], Guide, team_id);
        let (port, handle) = crate::tickets::tests::fake_lobbies("the-right-secret-1", &[Some(7791)]);
        z.cfg.dedicated_server.lobby_port = port;
        z.cfg.dedicated_server.secret = if accept { "the-right-secret-1" } else { "the-wrong-secret-2" }.into();
        let out = send(
            &mut z,
            &mut a,
            C2ZN_Req_GT_StartMatch {
                team_id,
                uin: 10001,
                match_settings: settings(),
                map_ids: vec![9],
                map_count: 1,
                ..Default::default()
            },
        );
        let peer = z.rooms.take_outbox(10002);
        let last = if accept { 0xa3a5 } else { 0x1323 };
        assert_eq!(cmds(&out), [0x1321, last]);
        assert_eq!(cmds(&peer), [0x1322, last]);
        assert!(z.rooms.is_empty());
        assert_eq!(z.rooms.allocated(10001), accept);
        assert_eq!(z.rooms.allocated(10002), accept);
        let tickets = handle.join().unwrap();
        if accept {
            assert!(tickets[0].contains("room mode=17 map=9 flags=0 max=2"));
            assert_eq!(tickets[0].matches("player uin=").count(), 2);
            let x = read::<ZN2C_NtfStartRoomAllocMatch>(&out[1]);
            let y = read::<ZN2C_NtfStartRoomAllocMatch>(&peer[1]);
            assert_eq!(x.members, y.members);
            assert_eq!(
                (x.count, x.members[0].uin, x.members[1].uin, x.ds_info.port),
                (2, 10001, 10002, 7791)
            );
            assert_ne!(x.ds_info.ds_key, y.ds_info.ds_key);
        } else {
            assert_eq!(read::<ZN2C_Ntf_GT_MatchResult>(&out[1]).result, i32::from(ROOMALLOC_ERR_FAIL));
            assert!(z.pending_team_matches().next().is_none());
        }
    }
}

#[test]
fn late_accept_honors_capacity_family_and_member_state() {
    let mut z = zone();
    let mut a = player(&mut z, 10001);
    let ids = (10002..=10007).collect::<Vec<u64>>();
    let mut peers = ids.iter().map(|&u| player(&mut z, u as u32)).collect::<Vec<_>>();
    let team_id = invite(&mut z, &mut a, Personal, &ids);
    let accept = C2ZN_Res_InviteJoinTeam {
        team_id,
        is_agree: 1,
        reason: 0,
    };
    let wrong = send(
        &mut z,
        &mut peers[0],
        C2ZN_Res_GT_InviteJoinTeam {
            team_id,
            is_agree: 1,
            reason: 0,
        },
    );
    assert_eq!(read::<ZN2C_Ntf_GT_JoinTeamFail>(&wrong[0]).reason, GTEAM_ERR_TEAMNOTEXIST);
    for b in &mut peers[..5] {
        let join = send(&mut z, b, accept.clone());
        assert_eq!(cmds(&join), [0x1005]);
    }
    let full = send(&mut z, &mut peers[5], accept);
    assert_eq!(read::<ZN2C_Ntf_JoinTeamFail>(&full[0]).reason, TEAM_ERR_THETEAMFULL);
    assert_eq!(z.teams.parties[&team_id].members.len(), 6);
    z.rooms.take_outbox(10001);
    ready(&mut z, &mut peers[0], Personal, team_id);
    send(&mut z, &mut a, C2ZN_Ntf_RemoveMember { team_id, uin: 10002 });
    send(&mut z, &mut peers[0], C2ZN_Ntf_ExitTeam { team_id, uin: 10002 });
    assert_eq!(z.teams.party_of(10002), Some(team_id));
    z.on_disconnect(10001);
    assert!(z.teams.parties.is_empty());
}

#[test]
fn mode_guide_quit_cannot_release_online_match_and_orphan_can_finish() {
    let mut z = zone();
    let (mut a, mut bs, team_id) = party(&mut z, Personal);
    ready(&mut z, &mut bs[0], Personal, team_id);
    assert_eq!(start(&mut z, &mut a, Personal, team_id), i32::from(STAT_ERR_SUCC));
    let token = z.pending_team_matches().next().unwrap().0;
    assert!(z.assign_team_match(token, settings()).unwrap());
    send(&mut z, &mut bs[0], C2ZN_NtfQuitRAMatch::default());
    assert!(z.rooms.allocated(10002));
    z.on_disconnect(10001);
    assert!(z.teams.parties.is_empty());
    send(&mut z, &mut bs[0], C2ZN_Ntf_FightOver { team_id, uin: 10002 });
    assert!(!z.rooms.allocated(10002));
    assert!(z.teams.active.is_empty());
}

#[test]
fn refuse_unresolved_contained_mode_without_launching() {
    let mut z = zone();
    let mut a = player(&mut z, 10001);
    let mut r = solo(&[8]);
    r.match_settings.mode_id = 0x5000;
    let f = send(&mut z, &mut a, r);
    assert_eq!(cmds(&f), [0xa3a2]);
    assert_eq!(read::<ZN2C_ResStartRoomAlloc>(&f[0]).result, i32::from(ROOMALLOC_ERR_FAIL));
    assert!(!z.rooms.allocated(10001));
}
