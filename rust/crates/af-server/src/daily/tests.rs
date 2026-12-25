use super::*;
use af_catalog::daily::{CardOffers, Lottery};
use af_game::shop::build_commodity_props;
use af_proto::{
    NtfPlayerInfo, NtfPlayerProps, NtfUpdatePlayerProperty, TdrStruct,
    ids::{cmd, update_op},
    records::*,
};

const A: u32 = 10001;
const B: u32 = 10002;

fn setup() -> (ZoneService, Client) {
    let mut z = crate::tests::service();
    for (uin, name) in [(A, "Alpha"), (B, "Bravo")] {
        z.open_session(uin).unwrap();
        assert!(z.store.claim_nickname(uin, name).unwrap());
    }
    let mut c = Client::new(A);
    z.ensure_session(&mut c).unwrap();
    (z, c)
}
fn send(z: &mut ZoneService, c: &mut Client, m: &impl Message) -> Vec<AppFrame> {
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
fn one<M: Message>(z: &mut ZoneService, c: &mut Client, m: &impl Message) -> M {
    let out = send(z, c, m);
    assert_eq!(out.len(), 1);
    read(&out[0])
}
fn profile(z: &ZoneService, c: &Client) -> af_proto::PlayerInfo {
    read::<NtfPlayerInfo>(&z.player_info_frame(c.session.as_ref().unwrap(), true).unwrap()).info
}

#[test]
fn all_commands_require_complete_bodies_and_a200_has_no_layout() {
    let (mut z, mut c) = setup();
    assert_eq!(DAILY_HANDLED.len(), 29);
    for &cmd in DAILY_HANDLED {
        let mut frame = C2ZN_ReqCalendar::default().frame().unwrap();
        frame.cmd = cmd;
        frame.body.clear();
        assert!(
            matches!(
                z.handle_client(&mut c, &ClientFrame { seq: 0, frame }),
                Err(ZoneError::Decode { .. })
            ),
            "{cmd:x}"
        );
    }
    assert!(!DAILY_HANDLED.contains(&ID_C2ZN_REQ_ITEM_OPERATION));
}

#[test]
fn daily_and_total_ranks_use_profile_and_mode_data() {
    let (mut z, mut c) = setup();
    for (uin, exp) in [(A, 5), (B, 8)] {
        let mut st = z.store.load_player(uin).unwrap().unwrap();
        st.experience = exp;
        z.store.save_player(&st, &[], "test").unwrap();
        let mut d = ZN2C_ResDailyRecord::default();
        d.daily_record.exp_win = 10 - exp as u32;
        d.daily_record.nz_consume = exp as u32;
        z.store.save_player_record(uin, &d).unwrap();
    }
    let req = C2ZN_Req_RankTotal {
        uin: A.into(),
        type_: RANK_EXP,
    };
    let res: ZN2C_Res_RankTotal = one(&mut z, &mut c, &req);
    assert_eq!((res.uin, res.type_, res.cnt), (A.into(), RANK_EXP, 2));
    assert_eq!(
        (res.list[0].nick.as_str(), res.list[0].value, res.list[0].expe),
        ("Bravo", 8, 8)
    );
    for (type_, date, values) in [(20, 1, vec![5, 2]), (22, 1, vec![8, 5]), (20, 2, vec![]), (0, 1, vec![])] {
        let r: ZN2C_Res_RankDaily = one(
            &mut z,
            &mut c,
            &C2ZN_Req_RankDaily {
                uin: A.into(),
                type_,
                date,
            },
        );
        assert_eq!((r.date, r.type_, r.uin), (date, type_, A.into()));
        assert_eq!(r.list.iter().map(|p| p.value).collect::<Vec<_>>(), values);
    }
    let mut r = ZN2C_ResPlayerPVPRecord::default();
    r.pvp_record.times_kill = 2;
    r.pvp_record.times_headshot = 12;
    r.pvp_record.times_kill_by_bomb = 18;
    r.pvp_record.times_kill_by_melee = 19;
    r.pvp_kill_record = PVPGunKillRecord {
        times_rifle: 13,
        times_snipe: 14,
        times_smg: 15,
        times_emmagee: 16,
        times_pistol: 17,
    };
    z.store.save_player_record(A, &r).unwrap();
    let mut v = ZN2C_ResPlayerPVERecord::default();
    for (game_mode, top_record) in [(8193, 3), (8194, 4), (8195, 6)] {
        v.pve_record.mode_record.push(PVEModeRecord {
            game_mode,
            mode_record: vec![
                PVESubModeRecord {
                    top_record,
                    ..Default::default()
                },
                PVESubModeRecord {
                    top_record: 1,
                    ..Default::default()
                },
            ],
        });
    }
    z.store.save_player_record(A, &v).unwrap();
    let mut m = ZN2C_ResPlayerPVMRecord::default();
    m.pvm_record.exp = 9;
    z.store.save_player_record(A, &m).unwrap();
    for k in [2, 3, 4, 6, 9, 12, 13, 14, 15, 16, 17, 18, 19] {
        let list = z.rank_list(k, None).unwrap();
        assert_eq!((list[0].uin, list[0].value), (A.into(), u64::from(k)));
    }
    assert!(z.rank_list(RANK_ACH, None).unwrap().is_empty());
    assert!(z.rank_list(255, None).unwrap().is_empty());
}

#[test]
fn no_rank_grants_or_fictitious_activity_completion() {
    let (mut z, mut c) = setup();
    let uin = A.into();
    let a: ZN2C_Res_DailyAward = one(
        &mut z,
        &mut c,
        &C2ZN_Req_DailyAward {
            uin,
            type_: 20,
            date: 1,
            pos: 0,
        },
    );
    assert_eq!(
        a,
        ZN2C_Res_DailyAward {
            uin,
            type_: 20,
            date: 1,
            result: RANK_FAIL,
            award: 0
        }
    );
    let b: ZN2C_Res_IsAwardedDaily = one(
        &mut z,
        &mut c,
        &C2ZN_Req_IsAwardedDaily {
            uin,
            type_: 20,
            date: 1,
            pos: 0,
        },
    );
    assert_eq!(
        b,
        ZN2C_Res_IsAwardedDaily {
            uin,
            type_: 20,
            date: 1,
            awarded: 0
        }
    );
    let cal: ZN2C_NtfCalendar = one(&mut z, &mut c, &C2ZN_ReqCalendar::default());
    let acts: ZN2C_NtfPlayerActvList = one(&mut z, &mut c, &C2ZN_ReqPlayerActvList::default());
    assert!(cal.calendar.is_empty() && acts.actv_list.is_empty());
    let no = ZN2C_ResCheckActv {
        id: 18,
        stage: 3,
        delta_value: 0,
        result: 0xa13,
    };
    assert_eq!(
        one::<ZN2C_ResCheckActv>(&mut z, &mut c, &C2ZN_ReqCheckActv { id: 18, stage: 3 }),
        no
    );
    for type_ in 0..=7 {
        let out = send(&mut z, &mut c, &C2ZN_NtfButton { type_, id: 18, stage: 3 });
        if matches!(type_, 4 | 7) {
            assert_eq!(out, vec![no.frame().unwrap()])
        } else {
            assert!(out.is_empty())
        }
    }
    assert!(send(&mut z, &mut c, &C2ZN_NtfDailyNoticeFill::default()).is_empty());
}

#[test]
fn pve_mode_selects_the_exact_union_and_map() {
    let (mut z, mut c) = setup();
    for game_type in [259, 8193, 8194, 8195, 8197] {
        let r: ZN2C_ResPVETopRecord = one(&mut z, &mut c, &C2ZN_ReqPVETopRecord { game_type, map_id: 77 });
        assert_eq!(r.game_type, game_type);
        use ZN2CPVETopStatis::*;
        let (tag, id, n) = match r.record {
            SV3TopRecord(v) => (259, v.map_id, v.record.len()),
            SVTopRecord(v) => (8193, v.map_id, v.record.len()),
            IFTopRecord(v) => (8194, v.map_id, v.record.len()),
            LDTopRecord(v) => (8195, v.map_id, v.record.len()),
            ATDTopRecord(v) => (8197, v.map_id, v.record.len()),
        };
        assert_eq!((tag, id, n), (game_type, 77, 3));
    }
    assert!(send(&mut z, &mut c, &C2ZN_ReqPVETopRecord::default()).is_empty());
    let wrong = ZN2C_ResPVETopRecord {
        game_type: 8194,
        ..Default::default()
    };
    assert!(wrong.to_bytes().is_err());
}

#[test]
fn votes_lock_both_answers_count_only_yes_and_restore_flags() {
    let (mut z, mut c) = setup();
    let mut b = Client::new(B);
    for (mode_id, is_will) in [(3, 0), (3, 1), (31, 1), (31, 1), (32, 1), (2, 2)] {
        assert!(send(&mut z, &mut c, &C2ZN_NtfNewModeVote { mode_id, is_will }).is_empty());
    }
    send(&mut z, &mut b, &C2ZN_NtfNewModeVote { mode_id: 31, is_will: 1 });
    let out: ZN2C_ResNewModeVoteStat = one(&mut z, &mut c, &C2ZN_ReqNewModeVoteStat { uin: A.into() });
    assert_eq!(out.count, 2);
    assert_eq!(
        out.vote,
        vec![VoteStat { mode_id: 3, vote: 0 }, VoteStat { mode_id: 31, vote: 2 }]
    );
    assert_eq!(profile(&z, &c).vote_status, 0x80000008);
    assert!(
        send(
            &mut z,
            &mut c,
            &C2ZN_NtfCommitVote {
                type_: 1,
                vote: vec![1, 0, 1]
            }
        )
        .is_empty()
    );
    assert!(
        send(
            &mut z,
            &mut c,
            &C2ZN_NtfSuggestion {
                type_: 3,
                content: "test".into()
            }
        )
        .is_empty()
    );
    assert!(
        send(
            &mut z,
            &mut c,
            &C2ZN_NtfComplaint {
                complained_uin: B.into(),
                room_id: 8,
                world_time: 9,
                type_: 2,
                content: "test".into()
            }
        )
        .is_empty()
    );
    assert!(z.rooms.take_outbox(B).is_empty());
}

#[test]
fn no_rewards_or_costs_on_disabled_or_unverified_paths() {
    let (mut z, mut c) = setup();
    let before = c.session.as_ref().unwrap().state.clone();
    let start: ZN2C_ResStartLuckyDraw = one(&mut z, &mut c, &C2ZN_ReqStartLuckyDraw { uin: A.into() });
    assert_eq!(start, ZN2C_ResStartLuckyDraw::default());
    let draw: ZN2C_ResLuckyDrawing = one(&mut z, &mut c, &C2ZN_ReqLuckyDrawing { valid_id: 55, box_id: 2 });
    assert_eq!(
        draw,
        ZN2C_ResLuckyDrawing {
            valid_id: 55,
            box_id: 2,
            ..Default::default()
        }
    );
    assert!(send(&mut z, &mut c, &C2ZN_NtfStopLuckyDraw { valid_id: 55 }).is_empty());
    let fire: ZN2C_ResLotteryFire = one(&mut z, &mut c, &C2ZN_ReqLotteryFire { lottery_bullet: 1 });
    assert_eq!(fire, ZN2C_ResLotteryFire::default());
    let marquee: ZN2C_ResLotteryMarquee = one(&mut z, &mut c, &C2ZN_ReqLotteryMarquee::default());
    assert!(marquee.lottery_marquee.is_empty());
    assert_eq!(
        one::<ZN2C_ResLotteryBuyBullet>(&mut z, &mut c, &C2ZN_ReqLotteryBuyBullet { lottery_buy_bullet: 1 }).buy_result,
        0
    );
    assert_eq!(
        one::<ZN2C_ResLotteryExchange>(&mut z, &mut c, &C2ZN_ReqLotteryExchange { index: 1 }).exchange_result,
        0
    );
    assert_eq!(
        one::<ZN2C_ResPropExchange>(
            &mut z,
            &mut c,
            &C2ZN_ReqPropExchange {
                item_gid: 1,
                stack_num: -1
            }
        )
        .result,
        err::ZONE_FAIL
    );
    assert_eq!(
        one::<ZN2C_ResFortuneExchange>(&mut z, &mut c, &C2ZN_ReqFortuneExchange { fortune_key_count: -1 }).result,
        EXCHANGE_ERR_FAIL
    );
    let card: ZN2C_ResUseCard = one(
        &mut z,
        &mut c,
        &C2ZN_ReqUseCard {
            func_type: 2,
            sub_func_type: 8,
        },
    );
    assert_eq!((card.result, card.func_type, card.sub_func_type), (err::ZONE_FAIL, 2, 8));
    assert_eq!(
        one::<ZN2C_ResResetRecord>(&mut z, &mut c, &C2ZN_ReqResetRecord::default()).result,
        err::ZONE_FAIL
    );
    assert_eq!(
        one::<ZN2C_ResResetPVPWinLose>(&mut z, &mut c, &C2ZN_ReqResetPVPWinLose::default()).result,
        err::ZONE_FAIL
    );
    assert_eq!(
        one::<ZN2C_ResChangeRoleName>(
            &mut z,
            &mut c,
            &C2ZN_ReqChangeRoleName {
                new_nick_name: "Next".into()
            }
        )
        .result,
        err::ZONE_FAIL
    );
    assert_eq!(z.store.load_player(A).unwrap().unwrap(), before);
    assert_eq!(c.session.unwrap().state, before);
}

// Small synthetic catalogs exercise the same indexing and resource selectors
// as DefaultLotteryLibrary, DefaultItemLibrary and DefaultUI.
fn shop() -> (ZoneService, Client) {
    let (mut z, mut c) = setup();
    for (id, kind, sub) in [(100254, 20, 0), (100258, 20, 4), (100181, 9, 0), (100196, 10, 1)] {
        z.catalog.items.insert(
            id,
            af_catalog::Item {
                id,
                location: -1,
                resource_id: Some((5u64 << 60) | (kind << 52) | (sub << 16) | 1),
                ..Default::default()
            },
        );
    }
    z.catalog.lottery=Lottery::parse(b"BulletTypeCountValueDataArray=(Area=0,TP=25,MP=0,Count=1)\nBulletTypeCountValueDataArray=(Area=0,TP=115,MP=0,Count=5)\nExchangeToolsArray=(Id=7,PropId=100001,PropCount=1,PropPeriod=168,DepartCount=5)  \r\n",b"PropCount_Max = 700");
    z.catalog.card_offers=CardOffers::parse(b"[TGameGfxUI.GfxMovie_PVEEncouragement]\n.SVFinishGameThingsArray = (FG_Item[0]=(thingsId=100002,costTicket=3,useTime=168),FG_Item[1]=(thingsId=100001,costTicket=2,useTime=72))");
    z.cfg.daily.account_cards = true;
    z.cfg.daily.lottery_purchases = true;
    z.cfg.daily.part_exchanges = true;
    z.cfg.daily.reward_card_exchanges = true;
    c.session.as_mut().unwrap().state.wallet.ap = 140;
    save(&mut z, &c);
    (z, c)
}
fn save(z: &mut ZoneService, c: &Client) {
    z.store
        .save_player(&c.session.as_ref().unwrap().state, &[], "fixture")
        .unwrap();
}
fn give(z: &mut ZoneService, c: &mut Client, item: i32, count: i32) {
    let st = &mut c.session.as_mut().unwrap().state;
    let mut props = build_commodity_props(st, &z.catalog, z.cfg.player.template_uin, &[item], -1, z.now());
    props[0].stack = count;
    st.props.extend(props);
    save(z, c);
}

#[test]
fn packs_charge_the_indexed_price_and_preserve_stack_across_login() {
    let (mut z, mut c) = shop();
    for (index, quantity, balance, op) in [(2, 5, 25, update_op::ADD), (1, 6, 0, update_op::MOD_STACKNUM)] {
        let out = send(
            &mut z,
            &mut c,
            &C2ZN_ReqLotteryBuyBullet {
                lottery_buy_bullet: index,
            },
        );
        assert_eq!(read::<ZN2C_ResLotteryBuyBullet>(&out[0]).buy_result, 1);
        let delta = read::<NtfUpdatePlayerProperty>(&out[1]);
        assert_eq!((delta.reason, delta.tgame_point, delta.props[0].op_type), (0x24, balance, op));
        assert_eq!(
            (delta.props[0].prop.item_id, delta.props[0].prop.stack_num),
            (100254, quantity)
        );
        assert_eq!(out[2].cmd, cmd::NTF_MONEYFLOW);
        c.session = Some(z.open_session(A).unwrap());
    }
    for index in [i32::MIN, 0, 1, 3, i32::MAX] {
        let r: ZN2C_ResLotteryBuyBullet = one(
            &mut z,
            &mut c,
            &C2ZN_ReqLotteryBuyBullet {
                lottery_buy_bullet: index,
            },
        );
        assert_eq!(r.buy_result, 0);
    }
    let flow = z.store.load_moneyflow(A, 10).unwrap();
    assert_eq!(flow.iter().map(|f| f.number).sum::<i32>(), -140);
    assert!(flow.iter().all(|f| f.reason == EMONEYFLOW_LOTTERYTP));
    let frames = z.player_props_frames(c.session.as_ref().unwrap(), z.now()).unwrap();
    let p = frames
        .iter()
        .flat_map(|f| read::<NtfPlayerProps>(f).props)
        .find(|p| p.item_id == 100254)
        .unwrap();
    assert_eq!(p.stack_num, 6);
}

#[test]
fn no_charge_when_full_or_state_is_stale() {
    let (mut z, mut c) = shop();
    let req = C2ZN_ReqLotteryBuyBullet { lottery_buy_bullet: 2 };
    z.catalog.lottery.prop_limit = 11;
    assert_eq!(one::<ZN2C_ResLotteryBuyBullet>(&mut z, &mut c, &req).buy_result, 0);
    z.catalog.lottery.prop_limit = 700;
    let mut newer = z.store.load_player(A).unwrap().unwrap();
    newer.wallet.ap = 9;
    z.store.save_player(&newer, &[], "concurrent").unwrap();
    assert_eq!(one::<ZN2C_ResLotteryBuyBullet>(&mut z, &mut c, &req).buy_result, 0);
    assert_eq!(z.store.load_player(A).unwrap().unwrap(), newer);
    assert_eq!(c.session.unwrap().state.wallet.ap, 140);
    assert!(z.store.load_moneyflow(A, 10).unwrap().is_empty());
}

#[test]
fn parts_spend_only_the_configured_quantity_and_grant_timed_item() {
    for count in [4, 5, 7] {
        let (mut z, mut c) = shop();
        give(&mut z, &mut c, 100258, count);
        let req = C2ZN_ReqLotteryExchange { index: 7 };
        let out = send(&mut z, &mut c, &req);
        let r = read::<ZN2C_ResLotteryExchange>(&out[0]);
        assert_eq!((r.exchange_result, r.index), (i32::from(count >= 5), 7));
        if count >= 5 {
            let d = read::<NtfUpdatePlayerProperty>(&out[1]);
            assert_eq!(d.reason, 0x28);
            assert_eq!(
                d.props[0].op_type,
                if count == 5 { update_op::DEL } else { update_op::MOD_STACKNUM }
            );
            let reward = read::<NtfUpdatePlayerProperty>(&out[2]);
            assert_eq!(
                (
                    reward.reason,
                    reward.props[0].prop.item_id,
                    reward.props[0].prop.availability_hour
                ),
                (0x27, 100001, 168)
            );
        }
        let st = z.store.load_player(A).unwrap().unwrap();
        assert_eq!(
            st.props.iter().find(|p| p.item_id == 100258).map_or(0, |p| p.stack),
            if count < 5 { count } else { count - 5 }
        );
        assert_eq!(st.props.iter().any(|p| p.item_id == 100001), count >= 5);
        assert_eq!(one::<ZN2C_ResLotteryExchange>(&mut z, &mut c, &req).exchange_result, 0);
    }
}

#[test]
fn reward_card_exchange_matches_every_field_and_reports_the_balance() {
    let (mut z, mut c) = shop();
    let req = C2ZN_ReqRewardCardExchange {
        card_type: 1,
        item_id: 100001,
        cost: 2,
        available_hour: 72,
    };
    assert_eq!(
        one::<ZN2C_ResRewardCardExchange>(&mut z, &mut c, &req).result,
        EXCHANGE_ERR_FAIL
    );
    z.store.set_reward_cards(A, 1, 4).unwrap();
    for bad in [
        C2ZN_ReqRewardCardExchange { cost: 0, ..req },
        C2ZN_ReqRewardCardExchange { card_type: 2, ..req },
        C2ZN_ReqRewardCardExchange {
            available_hour: -1,
            ..req
        },
        C2ZN_ReqRewardCardExchange { item_id: 100002, ..req },
    ] {
        assert_eq!(
            one::<ZN2C_ResRewardCardExchange>(&mut z, &mut c, &bad).result,
            EXCHANGE_ERR_FAIL
        );
    }
    assert_eq!(profile(&z, &c).sv_reward_card, 4);
    let out = send(&mut z, &mut c, &req);
    assert_eq!(
        read::<ZN2C_ResRewardCardExchange>(&out[0]),
        ZN2C_ResRewardCardExchange {
            result: 0x701,
            card_type: 1,
            cost: 2
        }
    );
    let d = read::<NtfUpdatePlayerProperty>(&out[1]);
    assert_eq!(
        (d.update_flag, d.reason, d.card_point, d.props[0].prop.item_id),
        (0x28, 0x32, 2, 100001)
    );
    assert_eq!(
        one::<ZN2C_ResRewardCardExchange>(&mut z, &mut c, &req).result,
        EXCHANGE_ERR_FAIL
    );
    assert_eq!(profile(&z, &c).sv_reward_card, 2);
}

#[test]
fn rename_requires_an_owned_card_and_unique_valid_name() {
    let (mut z, mut c) = shop();
    let req = |name: &str| C2ZN_ReqChangeRoleName {
        new_nick_name: name.into(),
    };
    assert_eq!(
        one::<ZN2C_ResChangeRoleName>(&mut z, &mut c, &req("New")).result,
        ZONE_FAIL_NOCONSUMEPROP
    );
    give(&mut z, &mut c, 100181, 1);
    for (name, result) in [(" name", 0x101), ("bravo", 0x103)] {
        assert_eq!(one::<ZN2C_ResChangeRoleName>(&mut z, &mut c, &req(name)).result, result);
    }
    let out = send(&mut z, &mut c, &req("New"));
    assert_eq!(read::<ZN2C_ResChangeRoleName>(&out[0]).result, err::ZONE_SUCC);
    assert_eq!(read::<NtfUpdatePlayerProperty>(&out[1]).props[0].op_type, update_op::DEL);
    assert_eq!(profile(&z, &c).nickname, "New");
    assert_eq!(z.store.nickname_owner("new").unwrap(), Some(A));
    assert_eq!(z.store.nickname_owner("Alpha").unwrap(), None);
    assert!(
        !z.store
            .load_player(A)
            .unwrap()
            .unwrap()
            .props
            .iter()
            .any(|p| p.item_id == 100181)
    );
}

#[test]
fn win_loss_card_clears_only_pvp_wins_and_losses() {
    let (mut z, mut c) = shop();
    give(&mut z, &mut c, 100196, 1);
    let mut p = ZN2C_ResPlayerPVPRecord::default();
    p.pvp_record.times_win = 8;
    p.pvp_record.times_lose = 4;
    p.pvp_record.times_draw = 1;
    p.pvp_record.times_kill = 23;
    p.pvp_record.mode_record.push(PVPModeRecord {
        times_lose: 4,
        ..Default::default()
    });
    p.pvp_ext1_record.mode_record.push(PVPModeRecord {
        times_win: 8,
        ..Default::default()
    });
    z.store.save_player_record(A, &p).unwrap();
    let req = C2ZN_ReqResetPVPWinLose::default();
    let out = send(&mut z, &mut c, &req);
    assert_eq!(read::<ZN2C_ResResetPVPWinLose>(&out[0]).result, err::ZONE_SUCC);
    let r = z.store.player_record::<ZN2C_ResPlayerPVPRecord>(A).unwrap();
    let v = r.pvp_record;
    assert_eq!((v.times_win, v.times_lose, v.times_draw, v.times_kill), (0, 0, 1, 23));
    assert_eq!(
        (v.mode_record[0].times_lose, r.pvp_ext1_record.mode_record[0].times_win),
        (0, 0)
    );
    assert_eq!(one::<ZN2C_ResResetPVPWinLose>(&mut z, &mut c, &req).result, err::ZONE_FAIL);
}

// Optional private PH catalog smoke test, no files or database written.
#[test]
#[ignore = "set AF_PH_CONFIG_DIR to the installed PH TGame/Config"]
fn ph_catalog_offers_work_in_memory() {
    let (mut z, mut c) = setup();
    let path = std::env::var_os("AF_PH_CONFIG_DIR").unwrap();
    z.catalog = af_catalog::Catalog::load_dir(std::path::Path::new(&path)).unwrap();
    let t = &z.catalog.lottery;
    assert_eq!(t.bullet_packs.iter().flatten().count(), 20);
    assert_eq!(t.exchanges.values().flatten().count(), 9);
    assert_eq!(t.prop_limit, 700);
    assert_eq!(z.catalog.card_offers.cost(1, 100207, 168), Some(3));
    assert_eq!(z.catalog.card_offers.cost(1, 100058, 168), None);
    let total: u32 = t.bullet_packs.iter().flatten().map(|p| p.tp).sum();
    z.cfg.daily.lottery_purchases = true;
    z.cfg.daily.part_exchanges = true;
    z.cfg.daily.reward_card_exchanges = true;
    z.cfg.daily.account_cards = true;
    c.session.as_mut().unwrap().state.wallet.ap = total;
    save(&mut z, &c);
    for slot in 1..=20 {
        let out = send(
            &mut z,
            &mut c,
            &C2ZN_ReqLotteryBuyBullet {
                lottery_buy_bullet: slot,
            },
        );
        assert_eq!(read::<ZN2C_ResLotteryBuyBullet>(&out[0]).buy_result, 1, "slot {slot}");
    }
    assert_eq!(c.session.as_ref().unwrap().state.wallet.ap, 0);
    give(&mut z, &mut c, 100258, 5);
    let out = send(&mut z, &mut c, &C2ZN_ReqLotteryExchange { index: 1 });
    assert_eq!(read::<ZN2C_ResLotteryExchange>(&out[0]).exchange_result, 1);
    z.store.set_reward_cards(A, 1, 3).unwrap();
    let out = send(
        &mut z,
        &mut c,
        &C2ZN_ReqRewardCardExchange {
            card_type: 1,
            item_id: 100207,
            cost: 3,
            available_hour: 168,
        },
    );
    assert_eq!(read::<ZN2C_ResRewardCardExchange>(&out[0]).result, EXCHANGE_ERR_SUCC);
    give(&mut z, &mut c, 100181, 1);
    let out = send(
        &mut z,
        &mut c,
        &C2ZN_ReqChangeRoleName {
            new_nick_name: "Test".into(),
        },
    );
    assert_eq!(read::<ZN2C_ResChangeRoleName>(&out[0]).result, err::ZONE_SUCC);
}

#[test]
fn native_mode_rank_indices_mission_counts_and_public_pl_only() {
    let (mut z, c) = setup();
    let mut ctm = ZN2C_ResPlayerCTMRecord::default();
    ctm.ctm_record.kill_times = 5;
    let mut ttm = ZN2C_ResPlayerTTMRecord::default();
    ttm.ttm_record.kill_times = 8;
    let mut mdm = ZN2C_ResPlayerMDMRecord::default();
    mdm.mdm_record.top_score = 7;
    let mut bio = ZN2C_ResPlayerBIORecord::default();
    bio.bio_record.times_kill = (1 << 32) + 10;
    z.store.save_player_record(A, &ctm).unwrap();
    z.store.save_player_record(A, &ttm).unwrap();
    z.store.save_player_record(A, &mdm).unwrap();
    z.store.save_player_record(A, &bio).unwrap();
    for kind in [5, 7, 8, 10] {
        assert_eq!(z.rank_list(kind, None).unwrap()[0].value, u64::from(kind));
    }
    let wallet = c.session.unwrap().state.wallet;
    let m = z.store.accept_mission(A, 1, 1, z.now(), 1, 0).unwrap();
    z.store
        .finish_mission(&m, None, z.now(), wallet, wallet, &[])
        .unwrap()
        .unwrap();
    assert_eq!(z.rank_list(RANK_MIS, None).unwrap()[0].value, 1);
    let mut pl = ZN2C_ResPlayerPLRecord::default();
    pl.pm_record.fight_score = 450;
    pl.pm_record.times_kill = 3;
    pl.pm_record.times_head_shot = 1;
    z.store.save_player_record(A, &pl).unwrap();
    assert!(z.rank_list(RANK_PL, None).unwrap().is_empty());
    pl.pm_record.is_available = 1;
    z.store.save_player_record(A, &pl).unwrap();
    for (kind, value) in [(96, 450), (97, 255), (98, 33)] {
        assert_eq!(z.rank_list(kind, None).unwrap()[0].value, value);
    }
    pl.pm_record.times_be_killed = 2;
    z.store.save_player_record(A, &pl).unwrap();
    assert_eq!(z.rank_list(97, None).unwrap()[0].value, 150);
}

#[test]
fn ties_use_uin_order_within_the_metalib_limit() {
    let (mut z, mut c) = setup();
    let mut state = c.session.as_ref().unwrap().state.clone();
    state.experience = 11;
    for uin in A..=A + 100 {
        state.uin = uin;
        state.nickname = Some(format!("player{uin}"));
        z.store.save_player(&state, &[], "test").unwrap();
    }
    let rank: ZN2C_Res_RankTotal = one(
        &mut z,
        &mut c,
        &C2ZN_Req_RankTotal {
            uin: A.into(),
            type_: RANK_EXP,
        },
    );
    assert_eq!(rank.cnt, 100);
    assert_eq!(rank.list.len(), 100);
    assert_eq!(rank.list[99].uin, u64::from(A + 99));
}

#[test]
fn disabled_transactions_and_expired_consumables_preserve_state() {
    let (mut z, mut c) = shop();
    give(&mut z, &mut c, 100181, 1);
    give(&mut z, &mut c, 100258, 5);
    z.store.set_reward_cards(A, 1, 2).unwrap();
    z.cfg.daily = Default::default();
    let before = z.store.load_player(A).unwrap();
    assert_eq!(
        one::<ZN2C_ResRewardCardExchange>(
            &mut z,
            &mut c,
            &C2ZN_ReqRewardCardExchange {
                card_type: 1,
                item_id: 100001,
                cost: 2,
                available_hour: 72
            }
        )
        .result,
        EXCHANGE_ERR_FAIL
    );
    assert_eq!(
        one::<ZN2C_ResLotteryExchange>(&mut z, &mut c, &C2ZN_ReqLotteryExchange { index: 7 }).exchange_result,
        0
    );
    assert_eq!(
        one::<ZN2C_ResLotteryBuyBullet>(&mut z, &mut c, &C2ZN_ReqLotteryBuyBullet { lottery_buy_bullet: 2 }).buy_result,
        0
    );
    let rename = C2ZN_ReqChangeRoleName {
        new_nick_name: "New".into(),
    };
    assert_eq!(one::<ZN2C_ResChangeRoleName>(&mut z, &mut c, &rename).result, err::ZONE_FAIL);
    assert_eq!(z.store.load_player(A).unwrap(), before);
    assert_eq!(z.store.reward_cards(A).unwrap(), [2, 0, 0, 0]);
    z.cfg.daily.account_cards = true;
    c.session
        .as_mut()
        .unwrap()
        .state
        .props
        .iter_mut()
        .find(|p| p.item_id == 100181)
        .unwrap()
        .expires_at = z.now();
    save(&mut z, &c);
    assert_eq!(
        one::<ZN2C_ResChangeRoleName>(&mut z, &mut c, &rename).result,
        ZONE_FAIL_NOCONSUMEPROP
    );
}
