use super::super::tests::{create, one, player, send, svc};
use super::*;
use af_proto::{NtfUpdatePlayerProperty, ids::update_op};
const LEAD: u64 = 10001;
const MATE: u64 = 10002;
fn team() -> (ZoneService, Client, Client, u64) {
    let mut z = svc();
    let mut a = player(&mut z, 10001, "Alpha");
    let b = player(&mut z, 10002, "Beta");
    let id = create(&mut z, &mut a, "Wolves");
    assert!(
        z.store
            .add_clan_member(id, b.uin, clan_role::PLAYER, z.now())
            .unwrap()
    );
    (z, a, b, id)
}
fn ask<T: Message>(z: &mut ZoneService, c: &mut Client, m: &impl Message) -> T {
    let frames = send(z, c, m);
    assert_eq!(frames[0].cmd, T::CMD);
    one(&frames)
}
fn pushed<T: Message>(z: &mut ZoneService, c: &Client) -> T {
    let f: Vec<_> = z
        .rooms
        .take_outbox(c.uin)
        .into_iter()
        .filter(|f| f.cmd == T::CMD)
        .collect();
    one(&f)
}
#[test]
fn all_group_commands_reject_truncated_bodies() {
    let (mut z, mut a, _, _) = team();
    assert_eq!(
        GROUP_HANDLED.iter().copied().collect::<HashSet<_>>().len(),
        31
    );
    for &cmd in GROUP_HANDLED {
        assert!(!CLAN_HANDLED.contains(&cmd) && !extra::EXTRA_HANDLED.contains(&cmd));
        let req = ClientFrame {
            seq: 1,
            frame: AppFrame::zone(cmd, vec![]),
        };
        assert!(
            matches!(z.handle_client(&mut a, &req), Err(ZoneError::Decode { .. })),
            "{cmd:x}"
        );
    }
}
#[test]
fn clan_match_detail_validates_only_the_ph_dest_uin() {
    let (mut z, mut a, b, _) = team();
    let dest_uin = (1_u64 << 32) | MATE;
    let query = C2ZN_ReqClanMatchDetailRecord { dest_uin };
    assert_eq!(query.frame().unwrap(), AppFrame::zone(0xb070, dest_uin.to_be_bytes().to_vec()));
    assert!(send(&mut z, &mut a, &query).is_empty());
    assert!(z.rooms.take_outbox(b.uin).is_empty());
    assert!(z.rooms.take_outbox(a.uin).is_empty());

    for len in [7, 9] {
        let req = ClientFrame { seq: 1, frame: AppFrame::zone(0xb070, vec![0; len]) };
        assert!(matches!(z.handle_client(&mut a, &req), Err(ZoneError::Decode { .. })));
    }
}

#[test]
fn folders_have_separate_manager_and_move_rights() {
    let (mut z, mut a, mut b, id) = team();
    let create = C2ZN_ReqCreateSubteam { manager_uin: LEAD };
    let bad: ZN2C_ResCreateSubteam = ask(&mut z, &mut b, &create);
    assert_eq!(bad.result, NO_PRIORITY as u16);
    let first: ZN2C_ResCreateSubteam = ask(&mut z, &mut a, &create);
    assert_eq!((first.subteam_id, first.subteam_name.as_str()), (1, ""));
    let edit = C2ZN_ReqModSubteam {
        manager_uin: LEAD,
        subteam_id: 1,
        subteam_name: "123456789".into(),
    };
    assert_eq!(
        ask::<ZN2C_ResModSubteam>(&mut z, &mut a, &edit).result,
        NAME_FAIL as u16
    );
    let edit = C2ZN_ReqModSubteam {
        subteam_name: "North".into(),
        ..edit
    };
    assert_eq!(
        ask::<ZN2C_ResModSubteam>(&mut z, &mut a, &edit).result,
        SUCC as u16
    );
    z.store
        .set_clan_role(b.uin, clan_role::VICECAPTAIN)
        .unwrap();
    assert_eq!(
        ask::<ZN2C_ResCreateSubteam>(&mut z, &mut b, &C2ZN_ReqCreateSubteam { manager_uin: MATE })
            .result,
        NO_PRIORITY as u16
    );
    let mv = C2ZN_ReqChangePlayerSubteam {
        manager_uin: MATE,
        player_uin: LEAD,
        new_subteam_id: 1,
    };
    assert_eq!(
        ask::<ZN2C_ResChangePlayerSubteam>(&mut z, &mut b, &mv).result,
        SUCC as u16
    );
    let n: ZN2C_NtfRefreshPlayer = pushed(&mut z, &a);
    assert_eq!(
        (
            n.refresh_type,
            n.player_info_a.team_id,
            n.player_info_a.group_id
        ),
        (ECLANPLAYERREFRESH_CHANGEPLAYERSUBTEAM, 1, 0)
    );
    let list: ZN2C_ResSubteams = ask(&mut z, &mut b, &C2ZN_ReqSubteams { uin: MATE });
    assert_eq!(
        list.subteams,
        vec![ClanSubTeam {
            subteam_id: 1,
            subteam_name: "North".into(),
            member_count: 1
        }]
    );
    for i in 2..8 {
        assert_eq!(
            ask::<ZN2C_ResCreateSubteam>(&mut z, &mut a, &create).subteam_id,
            i
        );
    }
    assert_eq!(
        ask::<ZN2C_ResCreateSubteam>(&mut z, &mut a, &create).result,
        CLAN_ERR_EXCEEDS_MAX_SUBTEAM_COUNT as u16
    );
    let del: ZN2C_ResDismissSubteam = ask(
        &mut z,
        &mut a,
        &C2ZN_ReqDismissSubteam {
            manager_uin: LEAD,
            subteam_id: 1,
        },
    );
    assert_eq!(del.subteam_name, "North");
    assert_eq!(z.member_of(id, a.uin).unwrap().unwrap().team_id, 0);
    assert_eq!(
        ask::<ZN2C_ResChangePlayerSubteam>(&mut z, &mut b, &mv).result,
        CLAN_ERR_NO_SUBTEAM as u16
    );
}
#[test]
fn qt_type_zero_and_clan_isolation() {
    let (mut z, mut a, mut b, _) = team();
    let r = C2ZN_ReqModClanQtId {
        type_: 0,
        qt_id0: 901,
        qt_id1: 12,
        qt_id2: 5,
    };
    assert_eq!(
        ask::<ZN2C_ResModClanQtId>(&mut z, &mut b, &r).result,
        NO_PRIORITY as u16
    );
    assert_eq!(
        ask::<ZN2C_ResModClanQtId>(&mut z, &mut a, &r).result,
        SUCC as u16
    );
    let get = C2ZN_ReqClanQtId { type_: 0 };
    let q: ZN2C_ResClanQtId = ask(&mut z, &mut b, &get);
    assert_eq!([q.qt_id0, q.qt_id1, q.qt_id2], [901, 12, 5]);
    assert_eq!(
        ask::<ZN2C_ResClanQtId>(&mut z, &mut b, &C2ZN_ReqClanQtId { type_: 1 }).result,
        FAIL as u16
    );
    let mut other = player(&mut z, 10003, "Gamma");
    assert_eq!(
        ask::<ZN2C_ResClanQtId>(&mut z, &mut other, &get).result,
        NO_CLAN as u16
    );
    create(&mut z, &mut other, "North");
    assert_eq!(ask::<ZN2C_ResClanQtId>(&mut z, &mut other, &get).qt_id0, 0);
}
#[test]
fn transfer_is_one_shot_and_bound_to_both_players() {
    let (mut z, mut a, mut b, id) = team();
    let req = C2ZN_ReqTransferAdmin {
        captain_uin: LEAD,
        receiver_uin: MATE,
        safe_code: String::new(),
    };
    let mut ans = C2ZN_ResTransferAdmin {
        captain_uin: LEAD,
        receiver_uin: MATE,
        result: 0,
        new_safe_code: String::new(),
    };
    assert!(send(&mut z, &mut a, &req).is_empty());
    assert!(send(&mut z, &mut a, &ans).is_empty());
    assert!(send(&mut z, &mut b, &ans).is_empty());
    assert_eq!(
        pushed::<ZN2C_ResTransferAdmin>(&mut z, &a).error_code,
        DISAGREE
    );
    ans.result = 1;
    ans.new_safe_code = "1234".into();
    assert!(send(&mut z, &mut b, &ans).is_empty());
    assert_eq!(z.store.clan(id).unwrap().unwrap().captain_uin, a.uin);
    assert!(send(&mut z, &mut a, &req).is_empty());
    z.on_disconnect(b.uin);
    assert_eq!(
        ask::<ZN2C_ResTransferAdmin>(&mut z, &mut a, &req).error_code,
        TRANSFER_NO_ONLINE
    );
    z.on_connect(b.uin);
    assert!(send(&mut z, &mut b, &ans).is_empty());
    assert_eq!(z.store.clan(id).unwrap().unwrap().captain_uin, a.uin);
}
#[test]
fn no_quote_or_unsolicited_combine_can_merge_or_debit() {
    let (mut z, mut a, mut b, id) = team();
    let mut c = player(&mut z, 10003, "Gamma");
    let req = C2ZN_ReqCombineClan {
        buyer_uin: LEAD,
        receive_clan_name: "South".into(),
    };
    assert_eq!(
        ask::<ZN2C_ResCombineClan>(&mut z, &mut b, &req).error_code,
        NO_PRIORITY
    );
    assert_eq!(
        ask::<ZN2C_ResCombineClan>(&mut z, &mut a, &req).error_code,
        NAME_FAIL
    );
    let seller = create(&mut z, &mut c, "South");
    let res: ZN2C_ResCombineClan = ask(&mut z, &mut a, &req);
    assert_eq!(
        (res.error_code, res.seller_clan_id, res.buyer_clan_id),
        (CLAN_ERR_COMBINE_NO_MONEY, seller, id)
    );
    let before = z.store.load_player(a.uin).unwrap();
    assert!(
        send(
            &mut z,
            &mut a,
            &C2ZN_ResConfirmCombine {
                is_agree: 1,
                seller_clan_id: seller
            }
        )
        .is_empty()
    );
    assert!(
        send(
            &mut z,
            &mut c,
            &C2ZN_ResCombineClan {
                seller_uin: 10003,
                seller_clan_id: seller,
                buyer_clan_id: id,
                result: 1,
                safe_code: String::new()
            }
        )
        .is_empty()
    );
    assert_eq!(z.store.load_player(a.uin).unwrap(), before);
    assert_eq!(z.store.clan_of(c.uin).unwrap().unwrap().0, seller);
    z.on_disconnect(c.uin);
    assert_eq!(
        ask::<ZN2C_ResCombineClan>(&mut z, &mut a, &req).error_code,
        CLAN_ERR_SELLER_CAPTAIN_NOT_ONLINE
    );
}
fn invite(z: &mut ZoneService, a: &mut Client, b: &mut Client, temp: i32, agree: u8) {
    let invite = C2ZN_ReqInviteJoinClanGroup {
        invited_uin: b.uin.into(),
        is_temporary: temp,
    };
    assert!(send(z, a, &invite).is_empty());
    let offer: ZN2C_ReqConfirmJoinClanGroupInvite = pushed(z, b);
    assert_eq!((offer.req_uin, offer.is_temporary), (a.uin.into(), temp));
    let confirm = C2ZN_ResConfirmJoinClanGroupInvite {
        req_uin: offer.req_uin,
        is_temporary: temp,
        is_agree: agree,
    };
    let res: ZN2C_ResInviteJoinClanGroup = ask(z, b, &confirm);
    assert_eq!(
        (res.flag, res.result, res.invited_uin),
        (0, SUCC, b.uin.into())
    );
    let res: ZN2C_ResInviteJoinClanGroup = pushed(z, a);
    assert_eq!(
        (res.flag, res.result),
        (1, if agree == 1 { SUCC } else { DISAGREE })
    );
    assert!(send(z, b, &confirm).is_empty());
}
#[test]
fn temporary_invites_require_consent_and_cleanup() {
    let (mut z, mut a, mut b, clan) = team();
    invite(&mut z, &mut a, &mut b, 1, 0);
    assert!(z.store.clan_group_of(a.uin).unwrap().is_none());
    invite(&mut z, &mut a, &mut b, 1, 1);
    let info = C2ZN_ReqClanGroupInfo {
        clan_id: clan,
        clan_group_id: 0,
        is_temporary: 1,
    };
    let res: ZN2C_ResClanGroupInfo = ask(&mut z, &mut b, &info);
    assert_eq!((res.is_temporary, res.group_members_info.count), (1, 2));
    let del = C2ZN_ReqDismissClanGroup {
        clan_group_id: 0,
        is_temporary: 1,
    };
    assert_eq!(
        ask::<ZN2C_ResDismissClanGroup>(&mut z, &mut b, &del).result,
        NO_PRIORITY
    );
    assert_eq!(
        ask::<ZN2C_ResDismissClanGroup>(&mut z, &mut a, &del).result,
        SUCC
    );
    assert_eq!(
        ask::<ZN2C_ResClanGroupInfo>(&mut z, &mut b, &info).result,
        CLAN_ERR_NO_GROUP
    );
    invite(&mut z, &mut a, &mut b, 1, 1);
    z.on_disconnect(b.uin);
    assert!(z.store.clan_group_of(b.uin).unwrap().is_none());
    assert_eq!(
        ask::<ZN2C_ResInviteJoinClanGroup>(
            &mut z,
            &mut a,
            &C2ZN_ReqInviteJoinClanGroup {
                invited_uin: MATE,
                is_temporary: 1
            }
        )
        .result,
        INVITE_NO_ONLINE
    );
}
#[test]
fn group_creation_roster_posts_records_and_removal() {
    let (mut z, mut a, mut b, id) = team();
    let verify = C2ZN_ReqVeriyClanGroupName {
        clan_group_name: "Owls".into(),
    };
    let create = C2ZN_ReqCreateClanGroup {
        clan_group_name: "Owls".into(),
        member_count: 5,
        members: (LEAD..LEAD + 5).collect(),
    };
    assert_eq!(
        ask::<ZN2C_ResVeriyClanGroupName>(&mut z, &mut a, &verify).result,
        SUCC
    );
    assert_eq!(
        ask::<ZN2C_ResCreateClanGroup>(&mut z, &mut a, &create).result,
        CLAN_ERR_INVALID_MEMBER_COUNT
    );
    invite(&mut z, &mut a, &mut b, 1, 1);
    for u in 10003..=10005 {
        let mut c = player(&mut z, u, &format!("Member{u}"));
        z.store
            .add_clan_member(id, u, clan_role::PLAYER, 1)
            .unwrap();
        invite(&mut z, &mut a, &mut c, 1, 1);
    }
    z.rooms.take_outbox(b.uin);
    let group: ZN2C_ResCreateClanGroup = ask(&mut z, &mut a, &create);
    assert_eq!((group.result, group.clan_group_id), (SUCC, 1));
    assert_eq!(
        ask::<ZN2C_ResVeriyClanGroupName>(&mut z, &mut a, &verify).result,
        NAME_FAIL
    );
    let notice: ZN2C_NtfRefreshPlayer = pushed(&mut z, &b);
    assert_eq!(
        (
            notice.refresh_type,
            notice.player_info_a.group_id,
            notice.player_info_a.group_role
        ),
        (ECLANPLAYERREFRESH_JOINGROUP, 1, ECLANGROUPROLE_CAPTAIN)
    );
    let get = C2ZN_ReqClanGroupList { padding: 0 };
    let list: ZN2C_ResClanGroupList = ask(&mut z, &mut b, &get);
    assert_eq!(list.clan_group_list[0].clan_group_name, "Owls");
    let pos = C2ZN_ReqSetClanGroupPosition {
        dest_uin: MATE,
        group_role: ECLANGROUPROLE_VICECAPTAIN,
    };
    assert_eq!(
        ask::<ZN2C_ResSetClanGroupPosition>(&mut z, &mut b, &pos).result,
        NO_PRIORITY
    );
    assert_eq!(
        ask::<ZN2C_ResSetClanGroupPosition>(&mut z, &mut a, &pos).result,
        SUCC
    );
    let info = C2ZN_ReqClanGroupInfo {
        clan_id: id,
        clan_group_id: 1,
        is_temporary: 0,
    };
    let roster = ask::<ZN2C_ResClanGroupInfo>(&mut z, &mut b, &info).group_members_info;
    assert_eq!(roster.status, vec![1; 5]);
    assert_eq!(
        (
            roster.clan_player_info[1].uin,
            roster.clan_player_info[1].group_role
        ),
        (MATE, 2)
    );
    let r: ZN2C_ResClanGroupMatchRecord = ask(
        &mut z,
        &mut b,
        &C2ZN_ReqClanGroupMatchRecord {
            clan_id: id,
            group_id: 1,
        },
    );
    assert_eq!(
        (
            r.result,
            r.match_record.group_id,
            r.match_record.group_match_win
        ),
        (SUCC, 1, 0)
    );
    let ranks: ZN2C_ResClanGroupRank = ask(&mut z, &mut a, &C2ZN_ReqClanGroupRank::default());
    assert!(ranks.records.is_empty());
    let quit = C2ZN_ReqQuitClanGroup { is_temporary: 0 };
    assert_eq!(
        ask::<ZN2C_ResQuitClanGroup>(&mut z, &mut a, &quit).result,
        CLAN_ERR_GROUP_CAPTAIN_FAIL
    );
    assert_eq!(
        ask::<ZN2C_ResQuitClanGroup>(&mut z, &mut b, &quit).result,
        SUCC
    );
    invite(&mut z, &mut a, &mut b, 0, 1);
    let del = C2ZN_ReqDelClanGroupMember {
        req_uin: LEAD,
        is_temporary: 0,
        del_member_count: 2,
        del_members: vec![MATE, LEAD],
    };
    assert_ne!(
        ask::<ZN2C_ResDelClanGroupMember>(&mut z, &mut a, &del).result,
        SUCC
    );
    assert_eq!(z.store.clan_group(id, 1).unwrap().unwrap().members.len(), 5);
    let del = C2ZN_ReqDelClanGroupMember {
        del_member_count: 1,
        del_members: vec![MATE],
        ..del
    };
    assert_eq!(
        ask::<ZN2C_ResDelClanGroupMember>(&mut z, &mut a, &del).result,
        SUCC
    );
    assert_eq!(z.member_of(id, b.uin).unwrap().unwrap().group_id, 0);
    z.rooms.take_outbox(a.uin);
    let dis = C2ZN_ReqDismissClanGroup {
        clan_group_id: 1,
        is_temporary: 0,
    };
    assert_eq!(
        ask::<ZN2C_ResDismissClanGroup>(&mut z, &mut a, &dis).clan_group_name,
        "Owls"
    );
    let notice: ZN2C_NtfRefreshPlayer = pushed(&mut z, &a);
    assert_eq!(
        (
            notice.refresh_type,
            notice.player_info_a.group_id,
            notice.player_info_a.group_role
        ),
        (ECLANPLAYERREFRESH_QUITGROUP, 1, ECLANGROUPROLE_CAPTAIN)
    );
    assert!(
        ask::<ZN2C_ResClanGroupList>(&mut z, &mut b, &get)
            .clan_group_list
            .is_empty()
    );
}
fn add_item(z: &mut ZoneService, c: &mut Client, hours: i32) -> u64 {
    let s = c.session.as_mut().unwrap();
    let gid = s.state.alloc_gid(s.ids.template_uin);
    s.state.props.push(af_game::Prop {
        gid,
        item_id: 100001,
        owner_gid: 0,
        location: 0,
        durability: 967,
        durability_max: 2160,
        avail_hours: hours,
        validity: 1,
        gain_type: 0,
        obtained_at: z.now(),
        expires_at: if hours > 0 {
            z.now() + i64::from(hours) * 3600
        } else {
            0
        },
        stack: 1,
    });
    z.store.save_player(&s.state, &[], "test").unwrap();
    s.ids.to_wire(gid)
}
#[test]
fn warehouse_transfers_preserve_items_and_use_script_rank() {
    let (mut z, mut a, mut b, id) = team();
    z.clock = || 1797987082;
    let gid = add_item(&mut z, &mut b, 2);
    let donate = C2ZN_ReqDonateProp {
        gid,
        store_room_id: 1,
    };
    let frames = send(&mut z, &mut b, &donate);
    let d: ZN2C_ResDonateProp = one(&frames[..1]);
    assert_eq!((d.result, d.ctrb_get), (SUCC as u16, 0));
    let n: NtfUpdatePlayerProperty = one(&frames[1..]);
    assert_eq!(
        (n.reason, n.props[0].op_type, n.props[0].prop.gid),
        (CLAN_STORE_PROP, update_op::DEL, gid)
    );
    assert_eq!(
        z.store.load_player(b.uin).unwrap().unwrap(),
        b.session.as_ref().unwrap().state
    );
    assert_eq!(
        ask::<ZN2C_ResDonateProp>(&mut z, &mut b, &donate).result,
        FAIL as u16
    );
    assert_eq!(
        ask::<ZN2C_ResDismissClan>(
            &mut z,
            &mut a,
            &C2ZN_ReqDismissClan {
                uin: LEAD,
                safe_code: String::new()
            }
        )
        .error_code,
        FAIL
    );
    let rooms: ZN2C_ResClanStores = ask(&mut z, &mut a, &C2ZN_ReqClanStores::default());
    assert_eq!(
        (
            rooms.store_room_count,
            rooms.store_room[1].capacity,
            rooms.store_room[1].prop_count
        ),
        (2, 50, 1)
    );
    let props = C2ZN_ReqStoreProps { store_room_id: 1 };
    let items: ZN2C_ResStoreProps = ask(&mut z, &mut b, &props);
    assert_eq!(items.prop[0].avaiable_hour, 2);
    let stock = items.prop[0].gid;
    let draw = C2ZN_ReqDrawProp { gid: stock };
    let mv = C2ZN_ReqMoveProp {
        gid: stock,
        old_room_id: 1,
        new_room_id: 2,
    };
    assert_eq!(
        ask::<ZN2C_ResMoveProp>(&mut z, &mut a, &mv).result,
        FAIL as u16
    );
    assert_eq!(
        ask::<ZN2C_ResMoveProp>(&mut z, &mut b, &mv).result,
        NO_PRIORITY as u16
    );
    let mut other = player(&mut z, 10003, "North");
    create(&mut z, &mut other, "Other");
    assert_eq!(
        ask::<ZN2C_ResDrawProp>(&mut z, &mut other, &draw).result,
        FAIL as u16
    );
    let auth = C2ZN_ReqSetStoreRoomAuth {
        store_room_id: 1,
        store_role: 2,
    };
    assert_eq!(
        ask::<ZN2C_ResSetStoreRoomAuth>(&mut z, &mut b, &auth).result,
        NO_PRIORITY as u16
    );
    assert_eq!(
        ask::<ZN2C_ResSetStoreRoomAuth>(&mut z, &mut a, &auth).result,
        SUCC as u16
    );
    let notice: ZN2C_NtfRefreshPlayer = pushed(&mut z, &b);
    assert_eq!(
        (
            notice.refresh_type,
            notice.player_info_a.group_id,
            notice.player_info_a.role
        ),
        (
            ECLANPLAYERREFRESH_SETSTOREAUTH,
            1,
            clan_role::HONORARYCAPTAIN
        )
    );
    assert_eq!(
        z.store.clan_of(a.uin).unwrap().unwrap().1,
        clan_role::CAPTAIN
    );
    z.store
        .set_clan_role(b.uin, clan_role::VICECAPTAIN)
        .unwrap();
    assert_eq!(
        ask::<ZN2C_ResDrawProp>(&mut z, &mut b, &draw).result,
        NO_PRIORITY as u16
    );
    z.store
        .set_clan_role(b.uin, clan_role::HONORARYCAPTAIN)
        .unwrap();
    let frames = send(&mut z, &mut b, &draw);
    let r: ZN2C_ResDrawProp = one(&frames[..1]);
    assert_eq!((r.result, r.prop.gid, r.ctrb_cost), (SUCC as u16, stock, 0));
    let n: NtfUpdatePlayerProperty = one(&frames[1..]);
    assert_eq!(
        (n.reason, n.props[0].op_type),
        (CLAN_STORE_PROP, update_op::ADD)
    );
    let item = &n.props[0].prop;
    assert_ne!(item.gid, gid);
    assert_eq!(
        (item.gid >> 32, item.durability, item.obtain_time),
        (MATE, 967, z.now())
    );
    assert_eq!(
        z.store.load_player(b.uin).unwrap().unwrap(),
        b.session.as_ref().unwrap().state
    );
    assert!(z.store.clan_stock(id, z.now()).unwrap().is_empty());
    assert_eq!(
        ask::<ZN2C_ResDrawProp>(&mut z, &mut a, &draw).result,
        FAIL as u16
    );
}
#[test]
fn warehouse_blocks_invalid_and_stale_transfers_and_expiry() {
    let (mut z, mut a, mut b, id) = team();
    z.clock = || 1797987082;
    let short = add_item(&mut z, &mut a, 1);
    let gid = add_item(&mut z, &mut a, 3);
    let equipped = a.session.as_ref().unwrap().state.current_role_gid;
    for (gid, store_room_id) in [(short, 1), (gid, 0), (gid, 2), (equipped, 1), (0, 1)] {
        assert_eq!(
            ask::<ZN2C_ResDonateProp>(&mut z, &mut a, &C2ZN_ReqDonateProp { gid, store_room_id })
                .result,
            FAIL as u16
        );
    }
    let mut saved = z.store.load_player(a.uin).unwrap().unwrap();
    saved.wallet.gp += 1;
    z.store.save_player(&saved, &[], "concurrent").unwrap();
    let donate = C2ZN_ReqDonateProp {
        gid,
        store_room_id: 1,
    };
    assert_eq!(
        ask::<ZN2C_ResDonateProp>(&mut z, &mut a, &donate).result,
        FAIL as u16
    );
    assert!(z.store.clan_stock(id, z.now()).unwrap().is_empty());
    a.session.as_mut().unwrap().state = saved;
    assert_eq!(send(&mut z, &mut a, &donate).len(), 2);
    let stock = z.store.clan_stock(id, z.now()).unwrap()[0].1.gid;
    assert!(z.store.move_stock(id, stock, 1, 2, z.now()).unwrap());
    assert!(!z.store.move_stock(id, stock, 1, 2, z.now()).unwrap());
    assert!(z.store.move_stock(id, stock, 2, 1, z.now()).unwrap());
    z.clock = || 1797987082 + 3 * 3600;
    assert_eq!(
        ask::<ZN2C_ResDrawProp>(&mut z, &mut a, &C2ZN_ReqDrawProp { gid: stock }).result,
        FAIL as u16
    );
    assert_eq!(
        ask::<ZN2C_ResStoreProps>(&mut z, &mut b, &C2ZN_ReqStoreProps { store_room_id: 1 }).count,
        0
    );
}

#[test]
fn roster_limit_scope_and_stale_offers() {
    let (mut z, mut a, mut b, id) = team();
    let mut outside = player(&mut z, 10009, "Nine");
    let request = C2ZN_ReqInviteJoinClanGroup {
        is_temporary: 1,
        invited_uin: 10009,
    };
    let err: ZN2C_ResInviteJoinClanGroup = ask(&mut z, &mut a, &request);
    assert_eq!((err.result, err.flag), (NO_PRIORITY, 1));
    z.store
        .add_clan_member(id, outside.uin, clan_role::PLAYER, 1)
        .unwrap();
    assert!(send(&mut z, &mut a, &request).is_empty());
    assert_eq!(
        ask::<ZN2C_ResInviteJoinClanGroup>(&mut z, &mut a, &request).result,
        CLAN_ERR_SEND_TOO_FAST
    );
    z.store.remove_clan_member(outside.uin).unwrap();
    z.store
        .add_clan_member(id, outside.uin, clan_role::PLAYER, 2)
        .unwrap();
    assert!(
        send(
            &mut z,
            &mut outside,
            &C2ZN_ResConfirmJoinClanGroupInvite {
                is_temporary: 1,
                is_agree: 1,
                req_uin: LEAD
            }
        )
        .is_empty()
    );
    invite(&mut z, &mut a, &mut b, 1, 1);
    for u in 10003..=10008 {
        let mut c = player(&mut z, u, &format!("Member{u}"));
        z.store
            .add_clan_member(id, u, clan_role::PLAYER, 1)
            .unwrap();
        invite(&mut z, &mut a, &mut c, 1, 1);
    }
    assert_eq!(
        ask::<ZN2C_ResInviteJoinClanGroup>(&mut z, &mut a, &request).result,
        CLAN_ERR_INVALID_MEMBER_COUNT
    );
    let forged = C2ZN_ReqCreateClanGroup {
        clan_group_name: "Group".into(),
        member_count: 8,
        members: vec![LEAD, MATE, 10003, 10004, 10005, 10006, 10007, 10009],
    };
    assert_eq!(
        ask::<ZN2C_ResCreateClanGroup>(&mut z, &mut a, &forged).result,
        CLAN_ERR_INVALID_MEMBER_COUNT
    );
    assert_eq!(
        z.store.clan_group_of(a.uin).unwrap().unwrap().members.len(),
        8
    );
}

#[test]
fn full_warehouse_never_consumes_an_extra_item() {
    let (mut z, mut a, _, id) = team();
    for _ in 0..MAX_CLANSTORE_ROOM_PROP_COUNT {
        let gid = add_item(&mut z, &mut a, -1);
        let frames = send(
            &mut z,
            &mut a,
            &C2ZN_ReqDonateProp {
                gid,
                store_room_id: 1,
            },
        );
        assert_eq!(frames.len(), 2);
    }
    let gid = add_item(&mut z, &mut a, -1);
    let before = a.session.as_ref().unwrap().state.clone();
    assert_eq!(
        ask::<ZN2C_ResDonateProp>(
            &mut z,
            &mut a,
            &C2ZN_ReqDonateProp {
                gid,
                store_room_id: 1
            }
        )
        .result,
        FAIL as u16
    );
    assert_eq!(z.store.clan_stock(id, z.now()).unwrap().len(), 50);
    assert_eq!(a.session.as_ref().unwrap().state, before);
    assert_eq!(z.store.load_player(a.uin).unwrap().unwrap(), before);
}
