use super::super::tests::{create, one, player, send, svc};
use super::*;
use af_proto::{NtfMoneyFlow, NtfUpdatePlayerProperty, ShopCommodity};

fn team() -> (ZoneService, Client, Client, u64) {
    let mut z = svc();
    let mut a = player(&mut z, 10001, "Lead");
    let b = player(&mut z, 10002, "Mate");
    let id = create(&mut z, &mut a, "Clan");
    assert!(
        z.store
            .add_clan_member(id, b.uin, clan_role::PLAYER, z.now())
            .unwrap()
    );
    (z, a, b, id)
}

fn reply<M: Message>(frames: &[AppFrame]) -> M {
    assert_eq!(frames[0].cmd, M::CMD);
    M::from_bytes(&frames[0].body).unwrap()
}

fn debit(frames: &[AppFrame], flag: i32, amount: i32) -> NtfUpdatePlayerProperty {
    let update = reply::<NtfUpdatePlayerProperty>(&frames[1..]);
    assert_eq!(update.update_flag, flag);
    let flow = reply::<NtfMoneyFlow>(&frames[2..]);
    assert_eq!(flow.records.len(), 1);
    assert_eq!(flow.records[0].number, -amount);
    assert_eq!(flow.records[0].reason, EMONEYFLOW_CLANCONSUME);
    update
}

#[test]
fn board_reaches_only_online_members_and_survives_reads() {
    let (mut z, mut a, mut b, id) = team();
    let _other = player(&mut z, 10003, "Other");
    z.store
        .add_clan_member(id, 10004, clan_role::PLAYER, 1)
        .unwrap();
    let post = C2ZN_ReqPublishClanMsg {
        uin: 10002,
        msg: "Tonight".into(),
    };
    let r: ZN2C_ResPublishClanMsg = one(&send(&mut z, &mut b, &post));
    assert_eq!(r.result, clan_err::SUCC);
    for who in [10001, 10002] {
        let ntf: ZN2C_NtfRefreshPlayer = one(&z.rooms.take_outbox(who));
        assert_eq!(
            (ntf.refresh_type, ntf.player_info_a.uin, ntf.extend.as_str()),
            (ECLANPLAYERREFRESH_ADDMESSAGE, 10002, "Tonight")
        );
    }
    let get = C2ZN_ReqClanMsg { uin: 10001 };
    let board: ZN2C_ResClanMsg = one(&send(&mut z, &mut a, &get));
    assert_eq!(
        (board.msg.count, board.msg.msg.len()),
        (1, MAX_CLAN_MSG_COUNT)
    );
    let m = &board.msg.msg[0];
    assert_eq!(
        (m.nick_name.as_str(), m.msg.as_str(), m.uin),
        ("Mate", "Tonight", 10002)
    );
    let del = C2ZN_ReqDelClanMsg {
        uin: 10001,
        msg_id: m.msg_id,
    };
    let r: ZN2C_ResDelClanMsg = one(&send(&mut z, &mut a, &del));
    assert_eq!((r.result, r.msg_id), (clan_err::SUCC, m.msg_id));
    let ntf: ZN2C_NtfRefreshPlayer = one(&z.rooms.take_outbox(10002));
    assert_eq!(
        (ntf.refresh_type, ntf.extend),
        (ECLANPLAYERREFRESH_DELMESSAGE, m.msg_id.to_string())
    );
    let board: ZN2C_ResClanMsg = one(&send(&mut z, &mut a, &get));
    assert_eq!(board.msg.count, 0);
    let r: ZN2C_ResDelClanMsg = one(&send(&mut z, &mut a, &del));
    assert_eq!(r.result, CLAN_ERR_INDEXINVALID);
    for who in [10003, 10004] {
        assert!(z.rooms.take_outbox(who).is_empty())
    }
}

#[test]
fn board_permissions_and_capacity() {
    let (mut z, mut a, mut b, id) = team();
    for i in 0..=MAX_CLAN_MSG_COUNT {
        let r: ZN2C_ResPublishClanMsg = one(&send(
            &mut z,
            &mut a,
            &C2ZN_ReqPublishClanMsg {
                uin: 10001,
                msg: i.to_string(),
            },
        ));
        assert_eq!(r.result, clan_err::SUCC);
    }
    let board = z.store.clan_board(id).unwrap();
    assert_eq!(board.messages.len(), MAX_CLAN_MSG_COUNT);
    assert_eq!(board.messages[0].content, "1");
    let r: ZN2C_ResDelClanMsg = one(&send(
        &mut z,
        &mut b,
        &C2ZN_ReqDelClanMsg {
            uin: 10002,
            msg_id: board.messages[0].id,
        },
    ));
    assert_eq!(r.result, clan_err::NO_PRIORITY);
    let r: ZN2C_ResPublishClanMsg = one(&send(
        &mut z,
        &mut b,
        &C2ZN_ReqPublishClanMsg {
            uin: 10001,
            msg: "spoof".into(),
        },
    ));
    assert_eq!(r.result, clan_err::NO_PRIORITY);
    let r: ZN2C_ResPublishClanMsg = one(&send(
        &mut z,
        &mut b,
        &C2ZN_ReqPublishClanMsg {
            uin: 10002,
            msg: " ".into(),
        },
    ));
    assert_eq!(r.result, CLAN_ERR_FAIL_DIRTY_MSG);
}

#[test]
fn ban_uses_post_order_and_member_list_tracks_cancel() {
    let (mut z, mut a, mut b, id) = team();
    let r: ZN2C_ResForbidChat = one(&send(
        &mut z,
        &mut b,
        &C2ZN_ReqForbidChat {
            uin: 10002,
            obj_uin: 10001,
        },
    ));
    assert_eq!(r.result, clan_err::NO_PRIORITY);
    z.store.set_clan_role(10002, clan_role::INSTRUCTOR).unwrap();
    let r: ZN2C_ResForbidChat = one(&send(
        &mut z,
        &mut b,
        &C2ZN_ReqForbidChat {
            uin: 10002,
            obj_uin: 10001,
        },
    ));
    assert_eq!(r.result, clan_err::NO_PRIORITY);
    let r: ZN2C_ResForbidChat = one(&send(
        &mut z,
        &mut a,
        &C2ZN_ReqForbidChat {
            uin: 10001,
            obj_uin: 10002,
        },
    ));
    assert_eq!((r.result, r.obj_uin), (clan_err::SUCC, 10002));
    let n: ZN2C_NtfRefreshPlayer = one(&z.rooms.take_outbox(10002));
    assert_eq!(
        (
            n.refresh_type,
            n.player_info_a.uin,
            n.player_info_b.uin,
            n.player_info_a.muzzled
        ),
        (ECLANPLAYERREFRESH_MUZZLED, 10002, 10001, 1)
    );
    let r: ZN2C_ResClanMembers = one(&send(
        &mut z,
        &mut b,
        &C2ZN_ReqClanMembers {
            uin: 10002,
            is_all: 1,
        },
    ));
    assert_eq!(r.member_info.clan_player_info[1].muzzled, 1);
    let post = C2ZN_ReqPublishClanMsg {
        uin: 10002,
        msg: "hi".into(),
    };
    assert_eq!(
        one::<ZN2C_ResPublishClanMsg>(&send(&mut z, &mut b, &post)).result,
        clan_err::NO_PRIORITY
    );
    let r: ZN2C_ResCancelForbidChat = one(&send(
        &mut z,
        &mut a,
        &C2ZN_ReqCancelForbidChat {
            uin: 10001,
            obj_uin: 10002,
        },
    ));
    assert_eq!(r.result, clan_err::SUCC);
    let n: ZN2C_NtfRefreshPlayer = one(&z.rooms.take_outbox(10002));
    assert_eq!(
        (n.refresh_type, n.player_info_a.muzzled),
        (ECLANPLAYERREFRESH_CANCLEMUZZLED, 0)
    );
    assert_eq!(
        one::<ZN2C_ResPublishClanMsg>(&send(&mut z, &mut b, &post)).result,
        clan_err::SUCC
    );
    z.store.mute_clan_member(10002, true).unwrap();
    z.store.remove_clan_member(10002).unwrap();
    z.store
        .add_clan_member(id, 10002, clan_role::PLAYER, 1)
        .unwrap();
    assert!(!z.member_of(id, 10002).unwrap().unwrap().muzzled);
}

#[test]
fn recruiter_sees_online_nonmembers_and_existing_recruit_page_works() {
    let (mut z, mut a, mut b, id) = team();
    let mut candidate = player(&mut z, 10003, "Available");
    let _away = player(&mut z, 10004, "Away");
    z.on_disconnect(10004);
    let req = C2ZN_ReqRecruitPlayerList::default();
    assert_eq!(
        one::<ZN2C_ResRecruitPlayerList>(&send(&mut z, &mut b, &req)).count,
        0
    );
    let r: ZN2C_ResRecruitPlayerList = one(&send(&mut z, &mut a, &req));
    assert_eq!(r.count, 1);
    assert_eq!(
        (r.players[0].uin, r.players[0].nickname.as_str()),
        (10003, "Available")
    );
    let r: ZN2C_ResRecruitList = one(&send(
        &mut z,
        &mut candidate,
        &C2ZN_ReqRecruitList {
            uin: 10003,
            page_index: 0,
        },
    ));
    assert_eq!(r.count, 1);
    assert_eq!(r.recruit_list[0].clanid, id);
    assert!(!EXTRA_HANDLED.contains(&ID_C2ZN_REQ_SEARCHRECRUITLIST));
    for i in 10005..10060 {
        let _ = player(&mut z, i, &format!("P{i}"));
    }
    let r: ZN2C_ResRecruitPlayerList = one(&send(&mut z, &mut a, &req));
    assert_eq!(r.players.len(), MAX_RECRUITPLAYER_NUM);
}

#[test]
fn rename_debits_ten_tp_per_member_once_and_missing_expansion_price_is_closed() {
    let (mut z, mut a, mut b, id) = team();
    let before = a.session.as_ref().unwrap().state.wallet;
    let name = C2ZN_ReqModClanName {
        safe_code: String::new(),
        new_clan_name: "Renamed".into(),
    };
    assert_eq!(
        one::<ZN2C_ResModClanName>(&send(&mut z, &mut b, &name)).result,
        clan_err::NO_PRIORITY
    );
    let f = send(&mut z, &mut a, &name);
    assert_eq!(reply::<ZN2C_ResModClanName>(&f).result, clan_err::SUCC);
    assert_eq!(
        debit(&f, live::UPDATE_FLAG_TP, 20).tgame_point as u32,
        before.ap - 20
    );
    assert_eq!(z.store.clan(id).unwrap().unwrap().name, "Renamed");
    let ntf: ZN2C_NtfRefreshPlayer = one(&z.rooms.take_outbox(10002));
    assert_eq!(
        (ntf.refresh_type, ntf.extend.as_str()),
        (ECLANPLAYERREFRESH_MODCLANNAME, "Renamed")
    );
    assert_eq!(
        one::<ZN2C_ResModClanName>(&send(&mut z, &mut a, &name)).result,
        clan_err::NAME_FAIL
    );
    let r: ZN2C_ResExpandClan = one(&send(
        &mut z,
        &mut a,
        &C2ZN_ReqExpandClan {
            uin: 10001,
            total_player_count: 100,
        },
    ));
    assert_eq!(r.result, CLAN_ERR_EXPAND_NO_MONEY);
    assert_eq!(
        z.store.clan(id).unwrap().unwrap().max_members,
        NEW_CLAN_MAX_MEMBERS
    );
    assert_eq!(z.store.load_moneyflow(10001, 10).unwrap().len(), 1);
    assert_eq!(
        z.store.load_player(10001).unwrap().unwrap().wallet.ap,
        before.ap - 20
    );
}

#[test]
fn notice_price_quota_and_replay() {
    let (mut z, mut a, mut b, _) = team();
    let mut req = C2ZN_ReqClanCaptainNotice {
        uin: 10002,
        content: "First".into(),
    };
    assert_eq!(
        one::<ZN2C_ResClanCaptainNotice>(&send(&mut z, &mut b, &req)).result,
        clan_err::NO_PRIORITY
    );
    req.uin = 10001;
    let gp = a.session.as_ref().unwrap().state.wallet.gp;
    let f = send(&mut z, &mut a, &req);
    assert_eq!(
        reply::<ZN2C_ResClanCaptainNotice>(&f).result,
        clan_err::SUCC
    );
    assert_eq!(
        debit(&f, live::UPDATE_FLAG_GP, 50).gold_point as u32,
        gp - 50
    );
    assert_eq!(
        one::<ZN2C_ResClanCaptainNotice>(&send(&mut z, &mut a, &req)).result,
        clan_err::SUCC
    );
    let n: ZN2C_NtfRefreshPlayer = one(&z.rooms.take_outbox(10002));
    assert_eq!(
        (n.refresh_type, n.extend),
        (ECLANPLAYERREFRESH_CAPTAINNOTICE, req.content.clone())
    );
    assert!(z.rooms.take_outbox(10001).is_empty());
    for i in 1..MAX_CLAN_CAPTIAN_NOTICE_DAILY_COUNT {
        req.content = i.to_string();
        assert_eq!(
            reply::<ZN2C_ResClanCaptainNotice>(&send(&mut z, &mut a, &req)).result,
            clan_err::SUCC
        );
    }
    req.content = "Over".into();
    assert_eq!(
        one::<ZN2C_ResClanCaptainNotice>(&send(&mut z, &mut a, &req)).result,
        CLAN_ERR_EXCEEDS_MAX_NOTICE_COUNT
    );
    assert_eq!(
        z.store.load_player(10001).unwrap().unwrap().wallet.gp,
        gp - 50 * MAX_CLAN_CAPTIAN_NOTICE_DAILY_COUNT
    );
}

fn buy() -> C2ZN_ReqBuyClanBadge {
    C2ZN_ReqBuyClanBadge {
        uin: 10001,
        pay_type: live::PAY_GP,
        count: 1,
        commodity_list: vec![ShopCommodity {
            commodity_id: 200042,
            price: 0,
            ..Default::default()
        }],
    }
}

#[test]
fn permanent_badge_bought_once_packed_and_visible() {
    let (mut z, mut a, mut b, id) = team();
    z.catalog=af_catalog::Catalog::from_plaintext(crate::tests::ITEMS,b"RawCommodityDatas=(nCommodityID=200042, sCommodityType=\"GP\", nPriceArray=(1), nAvailPreiodArray=(-1), nItemIDArray=(210001), nBuyGrade=1)\n").unwrap();
    let gp = a.session.as_ref().unwrap().state.wallet.gp;
    let mut r = buy();
    r.uin = 10002;
    assert_eq!(
        one::<ZN2C_ResBuyClanBadge>(&send(&mut z, &mut b, &r)).result,
        clan_err::NO_PRIORITY
    );
    r.uin = 10001;
    r.pay_type = live::PAY_TP;
    assert_eq!(
        one::<ZN2C_ResBuyClanBadge>(&send(&mut z, &mut a, &r)).result,
        i32::from(err::SHOP_PAYTYPE_INVALID)
    );
    r = buy();
    r.commodity_list[0].price_index = 1;
    assert_eq!(
        one::<ZN2C_ResBuyClanBadge>(&send(&mut z, &mut a, &r)).result,
        i32::from(err::SHOP_COMMODITY_PERIODINVALID)
    );
    let f = send(&mut z, &mut a, &buy());
    assert_eq!(reply::<ZN2C_ResBuyClanBadge>(&f).result, clan_err::SUCC);
    assert_eq!(debit(&f, live::UPDATE_FLAG_GP, 1).gold_point as u32, gp - 1);
    let props = reply::<ZN2C_NtfClanBadgeProps>(&f[3..]);
    assert_eq!((props.ntf_type, props.count), (0, 1));
    let p = &props.badge_prop_list[0];
    assert_eq!((p.item_id, p.type_, p.availbility_hour), (210001, 0, -1));
    assert_eq!(
        one::<ZN2C_NtfRefreshPlayer>(&z.rooms.take_outbox(10002)).refresh_type,
        ECLANPLAYERREFRESH_BUYBADGE
    );
    assert_ne!(
        one::<ZN2C_ResBuyClanBadge>(&send(&mut z, &mut a, &buy())).result,
        clan_err::SUCC
    );
    let renewal = C2ZN_ReqBadgeAddAvaildPeriod {
        pay_type: live::PAY_GP,
        badge_prop: p.clone(),
        commodity_id: 200042,
        price_index: 0,
    };
    assert_eq!(
        one::<ZN2C_ResBadgeAddAvaildPeriod>(&send(&mut z, &mut a, &renewal)).result,
        i32::from(err::SHOP_COMMODITY_PERIODINVALID)
    );
    let mut pack = C2ZN_ReqSetClanBadge {
        uin: 10001,
        count: 1,
        packed_icn: 0,
        packed_frm: 210001,
        packed_bkg: 0,
    };
    assert_eq!(
        one::<ZN2C_ResSetClanBadge>(&send(&mut z, &mut a, &pack)).result,
        clan_err::FAIL
    );
    pack.packed_icn = 210001;
    pack.packed_frm = 0;
    let f = send(&mut z, &mut a, &pack);
    assert_eq!(reply::<ZN2C_ResSetClanBadge>(&f).result, clan_err::SUCC);
    let props = reply::<ZN2C_NtfClanBadgeProps>(&f[1..]);
    assert_eq!((props.ntf_type, props.packed_icn), (1, 210001));
    let member_updates = z.rooms.take_outbox(10002);
    assert_eq!(reply::<ZN2C_NtfClanBadgeProps>(&member_updates), props);
    assert_eq!(
        one::<ZN2C_NtfRefreshPlayer>(&member_updates[1..]).refresh_type,
        ECLANPLAYERREFRESH_SETBADGE
    );
    let get: ZN2C_NtfClanBadgeProps = one(&send(&mut z, &mut b, &C2ZN_ReqClanBadge { uin: 10002 }));
    assert_eq!((get.count, get.packed_icn), (1, 210001));
    let list: ZN2C_ResClanBadgeList = one(&send(
        &mut z,
        &mut b,
        &C2ZN_ReqClanBadgeList {
            req_uin: 10002,
            count: 2,
            uin_list: vec![10001, 10003],
        },
    ));
    assert_eq!(list.icn_id_list, [210001, -1]);
    let clan = z.store.clan(id).unwrap().unwrap();
    assert_eq!(z.detailed(&clan).unwrap().packed_icn, 210001);
    assert_eq!(z.common(&clan).unwrap().packed_icn, 210001);
    assert_eq!(
        z.store.load_player(10001).unwrap().unwrap().wallet.gp,
        gp - 1
    );
    let flow = z.store.load_moneyflow(10001, 10).unwrap();
    assert_eq!(flow.len(), 1);
    assert_eq!(flow[0].commodity_ids, [200042]);
}

#[test]
fn safe_code_and_recovery_are_private_to_the_captain() {
    let (mut z, mut a, mut b, id) = team();
    let change = C2ZN_ReqModClanSafeCode {
        old_safe_code: String::new(),
        new_safe_code: "1234".into(),
    };
    let r: ZN2C_ResModClanSafeCode = one(&send(&mut z, &mut b, &change));
    assert_eq!(r.result, clan_err::NO_PRIORITY);
    assert!(r.new_safe_code.is_empty());
    let r: ZN2C_ResModClanSafeCode = one(&send(&mut z, &mut a, &change));
    assert_eq!(r.result, clan_err::SUCC);
    assert!(r.new_safe_code == change.new_safe_code);
    let r: ZN2C_ResModClanSafeCode = one(&send(&mut z, &mut a, &change));
    assert_eq!(r.result, clan_err::SAFECODE_ERROR);
    assert!(r.new_safe_code.is_empty());
    let mut reset = C2ZN_ReqFindBackClanSafeCode {
        creat_date: 0,
        certified_mail: "new@example.org".into(),
        new_safecode: "5678".into(),
    };
    let r: ZN2C_ResFindBackClanSafeCode = one(&send(&mut z, &mut a, &reset));
    assert_eq!(i32::from(r.result), CLAN_ERR_CERTIFIED_MAIL_EMPTY);
    let mut clan = z.store.clan(id).unwrap().unwrap();
    clan.certified_mail = "old@example.org".into();
    z.store.update_clan(&clan).unwrap();
    let mut mail = C2ZN_ReqModClanCertifiedMail {
        old_certified_mail: "wrong@example.org".into(),
        new_certified_mail: reset.certified_mail.clone(),
    };
    let r: ZN2C_ResModClanCertifiedMail = one(&send(&mut z, &mut a, &mail));
    assert_eq!(i32::from(r.result), CLAN_ERR_CERTIFIED_MAIL_ERROR);
    mail.old_certified_mail = clan.certified_mail;
    let r: ZN2C_ResModClanCertifiedMail = one(&send(&mut z, &mut a, &mail));
    assert_eq!(i32::from(r.result), clan_err::SUCC);
    assert_eq!(r.new_certified_mail, reset.certified_mail);
    reset.creat_date = 1;
    let r: ZN2C_ResFindBackClanSafeCode = one(&send(&mut z, &mut a, &reset));
    assert_eq!(i32::from(r.result), CLAN_ERR_CERTIFIED_MAIL_ERROR);
    assert!(r.new_safecode.is_empty());
    reset.creat_date = yyyymmdd(clan.created_at);
    let r: ZN2C_ResFindBackClanSafeCode = one(&send(&mut z, &mut a, &reset));
    assert_eq!(i32::from(r.result), clan_err::SUCC);
    assert!(r.new_safecode == reset.new_safecode);
    assert!(z.store.clan_code_matches(id, &reset.new_safecode).unwrap());
    assert!(z.rooms.take_outbox(10002).is_empty());
}

#[test]
fn prayer_refused_and_self_history_is_fixed_length() {
    let (mut z, _, mut b, _) = team();
    let mut free = player(&mut z, 10003, "Free");
    let p: ZN2C_ResPray = one(&send(&mut z, &mut free, &C2ZN_ReqPray { uin: 10003 }));
    assert_eq!(i32::from(p.result), clan_err::NO_CLAN);
    let p: ZN2C_ResPray = one(&send(&mut z, &mut b, &C2ZN_ReqPray { uin: 10002 }));
    assert_eq!((i32::from(p.result), p.next_pray_time), (clan_err::FAIL, 0));
    assert!(z.store.load_moneyflow(10002, 10).unwrap().is_empty());
    let r: ZN2C_ResPlayerCtrbList = one(&send(&mut z, &mut b, &C2ZN_ReqPlayerCtrbList::default()));
    assert_eq!(
        (i32::from(r.result), r.player_ctrb.uin),
        (clan_err::SUCC, 10002)
    );
    assert_eq!(r.player_ctrb.ctrb_infos, vec![PlayerCtrbInfo::default(); 5]);
}

#[test]
fn insufficient_funds_and_stale_wallet_roll_back_clan_edits() {
    let (mut z, mut a, _, id) = team();
    let before = a.session.as_ref().unwrap().state.wallet;
    a.session.as_mut().unwrap().state.wallet = Default::default();
    let rename = C2ZN_ReqModClanName {
        safe_code: String::new(),
        new_clan_name: "Other".into(),
    };
    assert_eq!(
        one::<ZN2C_ResModClanName>(&send(&mut z, &mut a, &rename)).result,
        CLAN_ERR_MODNAME_NO_MONEY
    );
    let req = C2ZN_ReqClanCaptainNotice {
        uin: 10001,
        content: "Hello".into(),
    };
    assert_eq!(
        one::<ZN2C_ResClanCaptainNotice>(&send(&mut z, &mut a, &req)).result,
        CLAN_ERR_NOTICE_NOT_ENOUGH_MONEY
    );
    a.session.as_mut().unwrap().state.wallet.ap = before.ap + 1;
    assert_eq!(
        one::<ZN2C_ResModClanName>(&send(&mut z, &mut a, &rename)).result,
        CLAN_ERR_UPDATE_NAME_FAIL
    );
    assert_eq!(z.store.clan(id).unwrap().unwrap().name, "Clan");
    assert_eq!(z.store.load_player(10001).unwrap().unwrap().wallet, before);
    assert!(z.store.load_moneyflow(10001, 10).unwrap().is_empty());
    assert!(z.rooms.take_outbox(10002).is_empty());
}

#[test]
fn script_post_order_and_rights() {
    use clan_role::*;
    for (i, role) in [
        CAPTAIN,
        HONORARYCAPTAIN,
        VICECAPTAIN,
        INSTRUCTOR,
        PLAYER,
        RESERVEPLAYER,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(post(role).0 as usize, i + 1);
        assert_eq!(can_recruit(role), i < 4);
        assert_eq!(permitted(C2ZN_ReqExpandClan::CMD, role), i < 5);
        assert_eq!(permitted(C2ZN_ReqForbidChat::CMD, role), i < 4);
        assert_eq!(permitted(C2ZN_ReqClanCaptainNotice::CMD, role), i < 2);
        assert_eq!(
            permitted(C2ZN_ReqModClanName::CMD, role),
            matches!(role, CAPTAIN | INSTRUCTOR | PLAYER)
        );
        for cmd in [
            C2ZN_ReqSetClanBadge::CMD,
            C2ZN_ReqModClanSafeCode::CMD,
            C2ZN_ReqFindBackClanSafeCode::CMD,
            C2ZN_ReqModClanCertifiedMail::CMD,
        ] {
            assert_eq!(permitted(cmd, role), role == CAPTAIN);
        }
    }
    assert!(!code_valid("123"));
    assert!(!code_valid("12345678901"));
}

#[test]
fn badge_catalog_rejects_drift_and_level_locks() {
    let data=b"RawCommodityDatas=(nCommodityID=200032,sCommodityType=\"GP\",nPriceArray=(1),nAvailPreiodArray=(-1),nItemIDArray=(200001),nBuyGrade=1)\n\
RawCommodityDatas=(nCommodityID=200052,sCommodityType=\"GP\",nPriceArray=(2),nAvailPreiodArray=(-1),nItemIDArray=(220001),nBuyGrade=1)\n\
RawCommodityDatas=(nCommodityID=200221,sCommodityType=\"GP\",nPriceArray=(1),nAvailPreiodArray=(-1),nItemIDArray=(210011),nBuyGrade=3)\n";
    let catalog = af_catalog::Catalog::from_plaintext(crate::tests::ITEMS, data).unwrap();
    let offer = |commodity_id| {
        badge_offer(
            &catalog,
            &ShopCommodity {
                commodity_id,
                ..Default::default()
            },
            live::PAY_GP,
        )
    };
    assert_eq!(offer(200032), Ok((200001, 1)));
    assert_eq!(offer(200052), Err(err::SHOP_COMMODITY_OFFSALE));
    assert_eq!(offer(200221), Err(err::SHOP_LEVEL_LESS));
    assert_eq!(offer(200001), Err(err::SHOP_COMMODITY_NOTEXIST));
}

#[test]
fn ph_expansion_charges_only_the_difference_once() {
    let path = std::env::var_os("AF_PH_CONFIG_DIR");
    let dir = path
        .as_deref()
        .map(std::path::Path::new)
        .unwrap_or_else(|| std::path::Path::new("/mnt/media/AssaultFirePH/TGame/Config"));
    if path.is_none() && !dir.is_dir() {
        return;
    }
    let (mut z, mut a, mut b, id) = team();
    z.catalog = af_catalog::Catalog::load_dir(dir).unwrap();
    let before = a.session.as_ref().unwrap().state.wallet;
    let req = C2ZN_ReqExpandClan {
        uin: 10001,
        total_player_count: 51,
    };
    assert_eq!(
        one::<ZN2C_ResExpandClan>(&send(&mut z, &mut b, &req)).result,
        clan_err::NO_PRIORITY
    );
    let mut clan = z.store.clan(id).unwrap().unwrap();
    clan.dismiss_at = z.now() + 1;
    z.store.update_clan(&clan).unwrap();
    assert_eq!(
        one::<ZN2C_ResExpandClan>(&send(&mut z, &mut a, &req)).result,
        clan_err::FAIL
    );
    clan.dismiss_at = 0;
    z.store.update_clan(&clan).unwrap();
    let frames = send(&mut z, &mut a, &req);
    let reply = reply::<ZN2C_ResExpandClan>(&frames);
    assert_eq!(
        (reply.result, reply.total_player_count),
        (clan_err::SUCC, 51)
    );
    assert_eq!(
        debit(&frames, live::UPDATE_FLAG_TP, 10).tgame_point as u32,
        before.ap - 10
    );
    for total in [50, 51, 1001, u16::MAX] {
        let r = one::<ZN2C_ResExpandClan>(&send(
            &mut z,
            &mut a,
            &C2ZN_ReqExpandClan {
                total_player_count: total,
                ..req
            },
        ));
        assert_eq!(r.result, CLAN_ERR_INVALID_MEMBER_COUNT);
    }
    assert_eq!(z.store.load_moneyflow(10001, 10).unwrap().len(), 1);
    assert_eq!(z.store.clan(id).unwrap().unwrap().max_members, 51);
    let mut expected = before;
    expected.ap -= 10;
    assert_eq!(
        z.store.load_player(10001).unwrap().unwrap().wallet,
        expected
    );

    let request = C2ZN_ReqExpandClan {
        uin: 10002,
        total_player_count: 1000,
    };
    let wallet = b.session.as_ref().unwrap().state.wallet;
    z.store
        .set_clan_role(10002, clan_role::RESERVEPLAYER)
        .unwrap();
    assert_eq!(
        one::<ZN2C_ResExpandClan>(&send(&mut z, &mut b, &request)).result,
        clan_err::NO_PRIORITY
    );
    z.store.set_clan_role(10002, clan_role::PLAYER).unwrap();
    for (ap, result) in [
        (9489, CLAN_ERR_EXPAND_NO_MONEY),
        (wallet.ap + 1, clan_err::FAIL),
    ] {
        b.session.as_mut().unwrap().state.wallet.ap = ap;
        assert_eq!(
            one::<ZN2C_ResExpandClan>(&send(&mut z, &mut b, &request)).result,
            result
        );
        assert_eq!(z.store.clan(id).unwrap().unwrap().max_members, 51);
        assert_eq!(z.store.load_player(10002).unwrap().unwrap().wallet, wallet);
        assert!(z.store.load_moneyflow(10002, 10).unwrap().is_empty());
    }
    b.session.as_mut().unwrap().state.wallet = wallet;
    let frames = send(&mut z, &mut b, &request);
    assert_eq!(
        debit(&frames, live::UPDATE_FLAG_TP, 9490).tgame_point as u32,
        wallet.ap - 9490
    );
    assert_eq!(z.store.clan(id).unwrap().unwrap().max_members, 1000);
}
