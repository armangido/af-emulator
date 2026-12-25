//! INFERRED from PH callbacks: reply first, A00A for each inventory
//! change, then money flow. Stage frames before the atomic shop save.
//! One usable, unmounted stack per function resource. No expiry is
//! specified for bullets. Use the shop's permanent representation.
//! NOT DERIVED: automatic merging of multiple existing stacks or
//! extension of an existing timed reward. Reject ambiguous cases.
use super::*;
use crate::ZoneSession;
use crate::lobby::valid_nickname;
use af_catalog::{Bind, Catalog};
use af_game::{Cost, MoneyFlowRow, Prop, debit_rows, inventory::Inventory, shop::build_commodity_props};
use af_proto::{ids::update_op, login::login_err};
use af_store::DailyChange;

// TGResManager.EFunctionItemType and EClearRecordType. TGAvatarChar_Data
// resource accessors 0x1462160/70/80. Require actual resource words.
const CHANGE_NAME: u8 = 9;
const CLEAR_RECORD: u8 = 10;
const LUCKY_RANGE: u8 = 20;
const PARTS: u8 = 4; // Default__GfxMovie_LotteryUI.EquipValueToolID

fn function_item(catalog: &Catalog, kind: u8, subtype: u8) -> Option<i32> {
    let mut matches = catalog
        .items
        .values()
        .filter(|i| i.bind() == Some(Bind::Function) && i.subtype() == Some(kind) && i.family() == Some(subtype));
    let id = matches.next()?.id;
    matches.next().is_none().then_some(id)
}

fn owned(s: &ZoneSession, item: i32, now: i64) -> Option<usize> {
    let mut matches = s.state.props.iter().enumerate().filter(|(_, p)| p.item_id == item);
    let (i, p) = matches.next()?;
    (matches.next().is_none()
        && p.in_storage()
        && !p.is_expired(now)
        && p.stack > 0
        && !s.state.props.iter().any(|child| child.owner_gid == p.gid))
    .then_some(i)
}

fn consume(s: &mut ZoneSession, catalog: &Catalog, i: usize, n: i32) -> Option<(u16, Prop)> {
    let p = &mut s.state.props[i];
    if n <= 0 || p.stack < n {
        return None;
    }
    if p.stack == n {
        let gid = p.gid;
        let removed = Inventory::new(&mut s.state, catalog).remove_tree(&[gid]);
        return Some((update_op::DEL, removed.into_iter().next()?));
    }
    p.stack -= n;
    Some((update_op::MOD_STACKNUM, p.clone()))
}

impl ZoneService {
    fn staged(&self, c: &Client) -> Option<ZoneSession> {
        let s = c.session.as_ref()?;
        if s.state.nickname.is_none() || s.state.uin != c.uin {
            return None;
        }
        Some(ZoneSession {
            state: s.state.clone(),
            ids: s.ids,
            mission_day: s.mission_day,
        })
    }

    fn settle_daily(&mut self, c: &mut Client, next: ZoneSession, flow: &[MoneyFlowRow], change: DailyChange) -> bool {
        let current = c.session.as_mut().expect("staged session");
        match self.store.commit_daily(&current.state, &next.state, flow, change) {
            Ok(true) => {
                current.state = next.state;
                true
            }
            Ok(false) => false,
            Err(e) => {
                eprintln!("[af-server] daily transaction rolled back: {e}");
                false
            }
        }
    }

    // GfxMovie_LotteryUI.OnBuyBulletConfirm / GetTP_MP_BulletFromType
    // / OnLotteryBuyBulletReturn: 1 means success (TGame 0x14c9c88
    // forwards the raw result). OnNtfUpdatePlayerProperty reads StackNumber.
    pub(super) fn buy_bullets(&mut self, c: &mut Client, r: C2ZN_ReqLotteryBuyBullet) -> Result<Vec<AppFrame>> {
        let fail = || -> Result<_> { Ok(vec![ZN2C_ResLotteryBuyBullet::default().frame()?]) };
        if !self.cfg.daily.lottery_purchases || !self.cfg.features.enable_mall {
            return fail();
        }
        let Some(mut s) = self.staged(c) else {
            return fail();
        };
        let table = &self.catalog.lottery;
        let Some(pack) = usize::try_from(r.lottery_buy_bullet)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| table.bullet_packs.get(n))
            .and_then(Option::as_ref)
        else {
            return fail();
        };
        let Some(item) = function_item(&self.catalog, LUCKY_RANGE, pack.subtype) else {
            return fail();
        };
        let cost = Cost {
            tp: pack.tp,
            mp: pack.mp,
            gp: 0,
        };
        if s.state.props.len() >= table.prop_limit || !s.state.wallet.pay(cost) {
            return fail();
        }
        let now = self.now();
        let (op, p) = if s.state.props.iter().any(|p| p.item_id == item) {
            let Some(i) = owned(&s, item, now) else {
                return fail();
            };
            let p = &mut s.state.props[i];
            if !p.is_permanent() {
                return fail();
            }
            let Some(count) = p.stack.checked_add(pack.count) else {
                return fail();
            };
            p.stack = count;
            (update_op::MOD_STACKNUM, p.clone())
        } else {
            let mut p =
                build_commodity_props(&mut s.state, &self.catalog, self.cfg.player.template_uin, &[item], -1, now).remove(0);
            p.stack = pack.count;
            s.state.props.push(p.clone());
            (update_op::ADD, p)
        };
        let mut flow = debit_rows(
            Cost {
                tp: cost.tp,
                ..Default::default()
            },
            s.state.wallet,
            EMONEYFLOW_LOTTERYTP,
            now,
            "",
            &[],
        );
        flow.extend(debit_rows(
            Cost {
                mp: cost.mp,
                ..Default::default()
            },
            s.state.wallet,
            EMONEYFLOW_LOTTERYMP,
            now,
            "",
            &[],
        ));
        let mut out = vec![ZN2C_ResLotteryBuyBullet { buy_result: 1 }.frame()?];
        out.extend(self.update_frames(&s, EUpdatePropertyType_LOTTERYBULLET, op, &[p], cost)?);
        out.extend(self.moneyflow_frames(&s, &flow)?);
        if self.settle_daily(c, s, &flow, DailyChange::Inventory) {
            Ok(out)
        } else {
            fail()
        }
    }

    // GfxMovie_LotteryUI.OnExchange / OnPartExchageReturn (sic).
    // 0x14c9cd0 passes result and Id unchanged. GetExchangeDataByIndex
    // and OnNtfUpdatePlayerProperty distinguish reward and parts changes.
    pub(super) fn exchange_parts(&mut self, c: &mut Client, r: C2ZN_ReqLotteryExchange) -> Result<Vec<AppFrame>> {
        let index = r.index;
        let response = |exchange_result| ZN2C_ResLotteryExchange { exchange_result, index }.frame();
        let fail = || -> Result<_> { Ok(vec![response(0)?]) };
        if !self.cfg.daily.part_exchanges {
            return fail();
        }
        let Some(mut s) = self.staged(c) else {
            return fail();
        };
        let table = &self.catalog.lottery;
        let Some(Some(offer)) = table.exchanges.get(&index) else {
            return fail();
        };
        if self.catalog.item(offer.item).is_none()
            || offer.hours > af_game::MAX_WIRE_HOURS
            || s.state.props.iter().any(|p| p.item_id == offer.item)
        {
            return fail();
        }
        let Some(parts) = function_item(&self.catalog, LUCKY_RANGE, PARTS) else {
            return fail();
        };
        let now = self.now();
        let Some(i) = owned(&s, parts, now) else {
            return fail();
        };
        let Some((op, spent)) = consume(&mut s, &self.catalog, i, offer.parts) else {
            return fail();
        };
        if s.state.props.len() >= table.prop_limit {
            return fail();
        }
        let reward = build_commodity_props(
            &mut s.state,
            &self.catalog,
            self.cfg.player.template_uin,
            &[offer.item],
            offer.hours,
            now,
        );
        s.state.props.extend_from_slice(&reward);
        let mut out = vec![response(1)?];
        out.extend(self.update_frames(&s, EUpdatePropertyType_LOTTERYUSECOMPONENT, op, &[spent], Cost::default())?);
        out.extend(self.update_frames(
            &s,
            EUpdatePropertyType_LOTTEREXCHANGEPROP,
            update_op::ADD,
            &reward,
            Cost::default(),
        )?);
        if self.settle_daily(c, s, &[], DailyChange::Inventory) {
            Ok(out)
        } else {
            fail()
        }
    }

    // TGOnlineShopData.EquipTheChangeName / OnChangeNickName and
    // TGOnlineLocalPlayerData.OnChangeNickName name each error below.
    // INFERRED: reuse lobby validation and consume one FIT_ChangeName.
    pub(super) fn rename(&mut self, c: &mut Client, r: C2ZN_ReqChangeRoleName) -> Result<Vec<AppFrame>> {
        let name = r.new_nick_name;
        let response = |result| {
            ZN2C_ResChangeRoleName {
                result,
                new_nick_name: name.clone(),
            }
            .frame()
        };
        let fail = |code| -> Result<_> { Ok(vec![response(code)?]) };
        if !self.cfg.daily.account_cards {
            return fail(err::ZONE_FAIL);
        }
        let Some(mut s) = self.staged(c) else {
            return fail(err::ZONE_FAIL);
        };
        if !valid_nickname(&name) {
            return fail(login_err::BADNICKNAME);
        }
        if self.store.nickname_owner(&name)?.is_some() {
            return fail(login_err::NICKNAMEEXIST);
        }
        let Some((op, card)) = self.take_card(&mut s, CHANGE_NAME, 0) else {
            return fail(ZONE_FAIL_NOCONSUMEPROP);
        };
        s.state.nickname = Some(name.clone());
        let mut out = vec![response(err::ZONE_SUCC)?];
        // INFERRED: EUpdatePropertyType_USED for account consumables.
        out.extend(self.update_frames(&s, EUpdatePropertyType_USED, op, &[card], Cost::default())?);
        if self.settle_daily(c, s, &[], DailyChange::Inventory) {
            Ok(out)
        } else {
            fail(err::ZONE_FAIL)
        }
    }

    // TGOnlineShopData.EquipTheClearWinLose selects EClearRecordType_WinLose
    // (1). TGOnlineLocalPlayerData.OnClearMatchWinLoseData checks ZONE_ERR_SUCC.
    pub(super) fn reset_win_loss(&mut self, c: &mut Client) -> Result<Vec<AppFrame>> {
        let fail = || -> Result<_> { Ok(vec![ZN2C_ResResetPVPWinLose { result: err::ZONE_FAIL }.frame()?]) };
        if !self.cfg.daily.account_cards {
            return fail();
        }
        let Some(mut s) = self.staged(c) else {
            return fail();
        };
        let Some((op, card)) = self.take_card(&mut s, CLEAR_RECORD, 1) else {
            return fail();
        };
        let mut out = vec![ZN2C_ResResetPVPWinLose { result: err::ZONE_SUCC }.frame()?];
        out.extend(self.update_frames(&s, EUpdatePropertyType_USED, op, &[card], Cost::default())?);
        if self.settle_daily(c, s, &[], DailyChange::WinLoss) {
            Ok(out)
        } else {
            fail()
        }
    }

    fn take_card(&self, s: &mut ZoneSession, kind: u8, sub: u8) -> Option<(u16, Prop)> {
        let item = function_item(&self.catalog, kind, sub)?;
        let i = owned(s, item, self.now())?;
        consume(s, &self.catalog, i, 1)
    }
}

impl ZoneService {
    // GfxMovie_PVEEncouragement.OnConvertThings / OnResConvertThings:
    // TGame 0x1536292..0x15362ba tests 0x701 and forwards CardType and Cost.
    pub(super) fn exchange_cards(&mut self, c: &mut Client, r: C2ZN_ReqRewardCardExchange) -> Result<Vec<AppFrame>> {
        let response = |result, cost| {
            ZN2C_ResRewardCardExchange {
                result,
                card_type: r.card_type,
                cost,
            }
            .frame()
        };
        let fail = || -> Result<_> { Ok(vec![response(EXCHANGE_ERR_FAIL, 0)?]) };
        if !self.cfg.daily.reward_card_exchanges {
            return fail();
        }
        let Some(mut s) = self.staged(c) else { return fail() };
        let kind = r.card_type;
        let flag = match kind {
            1 => EUpdatePropertyFlag_SVCARD,
            2 => EUpdatePropertyFlag_IFCARD,
            3 => EUpdatePropertyFlag_LDCARD,
            4 => EUpdatePropertyFlag_ATDCARD,
            _ => return fail(),
        };
        let Some(cost) = self.catalog.card_offers.cost(kind, r.item_id, r.available_hour) else {
            return fail();
        };
        let before = self.store.reward_cards(c.uin)?[usize::from(kind - 1)];
        if i32::from(cost) != r.cost
            || cost > before
            || r.available_hour > af_game::MAX_WIRE_HOURS
            || self.catalog.item(r.item_id).is_none()
            || s.state.props.len() >= self.catalog.lottery.prop_limit
            || s.state.props.iter().any(|p| p.item_id == r.item_id)
        {
            return fail();
        }
        let reward = build_commodity_props(
            &mut s.state,
            &self.catalog,
            self.cfg.player.template_uin,
            &[r.item_id],
            r.available_hour,
            self.now(),
        );
        s.state.props.extend_from_slice(&reward);
        // INFERRED: A00A CardPoint carries the remaining balance for the
        // selected flag. OnNtfUpdatePlayerProperty refreshes all four totals.
        let prop = af_game::to_prop_info(&reward[0], s.ids, self.now(), self.is_timed(r.item_id));
        let update = af_proto::NtfUpdatePlayerProperty {
            update_flag: flag | af_proto::ids::live::UPDATE_FLAG_PROP,
            reason: EUpdatePropertyType_EXCHANGE_REWARDCARD,
            card_point: i32::from(before - cost),
            props: vec![af_proto::UpdateProp {
                op_type: update_op::ADD,
                prop,
            }],
            ..Default::default()
        };
        let out = vec![response(EXCHANGE_ERR_SUCC, r.cost)?, update.frame()?];
        if self.settle_daily(c, s, &[], DailyChange::Cards { kind, before, cost }) {
            Ok(out)
        } else {
            fail()
        }
    }
}
