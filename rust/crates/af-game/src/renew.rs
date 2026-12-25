//! Renewing props.
//!
//! The client has two paths (both are `UTGOnlineClient` natives in TGame.exe):
//!
//! * `OnlineRequest_PropRenew(PropIdList, PropNum)` -> `C2ZN_ReqPropRenew` (0xA50B): repair a list
//!   of props. The response only carries `ConsumeTP`/`ConsumeGP`, which matches the two
//!   durability cost types in the metalib (`ERENEWCOSTTYPE_GPDURABILITY`/`TPDURABILITY`).
//! * `OnlineRequest_PropAddAvaildPeriod(PropId, PriceIndex, PayType, ...)` ->
//!   `C2ZN_ReqPropAddAvaildPeriod` (0xA509): buy more time for one time-limited prop. For time
//!   items the item library's `nRepairPrice` is the renewal commodity ID (e.g. AK47-R 100002
//!   -> commodity 200002), and that commodity's price/period arrays give the options.
//!
//! The repair price formula is inferred, not decompiled: the client computes the displayed
//! price in the UnrealScript event `GetCurrentRepairPriceValue` (UTGame.u, compressed), so
//! the server charges `ceil(nRepairPrice * missing / DurableMax)`, i.e. the full catalog repair
//! price for a fully broken item and proportionally less otherwise.

use crate::{Cost, MoneyFlowRow, PlayerState, debit_rows};
use af_catalog::{Catalog, Currency};
use af_proto::ids::{err, live, moneyflow, renew_cost};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenewOutcome {
    pub result: u16,
    /// Canonical GIDs that were repaired.
    pub renewed: Vec<u64>,
    pub cost: Cost,
    pub moneyflow: Vec<MoneyFlowRow>,
    pub detail: String,
}

impl RenewOutcome {
    fn reject(result: u16, detail: impl Into<String>) -> Self {
        Self { result, renewed: Vec::new(), cost: Cost::default(), moneyflow: Vec::new(), detail: detail.into() }
    }
}

/// Price to repair one prop back to full durability.
pub fn repair_price(repair_price: i32, durability: i32, durability_max: i32) -> u32 {
    if repair_price <= 0 || durability_max <= 0 || durability >= durability_max {
        return 0;
    }
    let missing = i64::from(durability_max - durability.max(0));
    let num = i64::from(repair_price) * missing;
    let den = i64::from(durability_max);
    ((num + den - 1) / den) as u32
}

/// `C2ZN_ReqPropRenew`: all-or-nothing durability repair. `gids` are canonical.
pub fn renew(state: &mut PlayerState, catalog: &Catalog, gids: &[u64], now: i64) -> RenewOutcome {
    if gids.is_empty() {
        return RenewOutcome::reject(err::SHOP_FAIL, "empty renew list");
    }
    let mut cost = Cost::default();
    let mut plan = Vec::with_capacity(gids.len());
    for &gid in gids {
        if plan.iter().any(|(g, _)| *g == gid) {
            continue; // duplicate entry in the client's list
        }
        let Some(p) = state.prop(gid) else {
            return RenewOutcome::reject(err::SHOP_FAIL, format!("prop {gid:#018x} not owned"));
        };
        let Some(item) = catalog.item(p.item_id) else {
            return RenewOutcome::reject(err::SHOP_CANNOT_RENEW, format!("item {} not in item library", p.item_id));
        };
        let max = if p.durability_max > 0 { p.durability_max } else { item.durable_max };
        let currency = match item.repair_type {
            renew_cost::GP_DURABILITY => Currency::Gp,
            renew_cost::TP_DURABILITY => Currency::Tp,
            renew_cost::FREE if max > 0 => Currency::Gp, // free repair: price is zero
            other => {
                return RenewOutcome::reject(
                    err::SHOP_CANNOT_RENEW,
                    format!("item {} has RepairType {other}; time items renew through 0xA509", p.item_id),
                );
            }
        };
        let price = if item.repair_type == renew_cost::FREE { 0 } else { repair_price(item.repair_price, p.durability, max) };
        if cost.add(currency, price).is_none() {
            return RenewOutcome::reject(err::SHOP_FAIL, "repair total overflow");
        }
        plan.push((gid, max));
    }
    if !state.wallet.pay(cost) {
        return RenewOutcome::reject(err::SHOP_NOTENOUGHMONEY, format!("need TP {} GP {}", cost.tp, cost.gp));
    }
    for (gid, max) in &plan {
        let p = state.prop_mut(*gid).expect("planned prop exists");
        p.durability = *max;
        p.durability_max = *max;
    }
    let renewed: Vec<u64> = plan.iter().map(|(g, _)| *g).collect();
    let moneyflow = debit_rows(cost, state.wallet, moneyflow::RENEW, now, "repair", &[]);
    RenewOutcome { result: err::SHOP_SUCC, detail: format!("repaired {} prop(s)", renewed.len()), renewed, cost, moneyflow }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddPeriodOutcome {
    pub result: u16,
    pub gid: u64,
    /// New `AvailableHour` to report (total hours since `obtained_at`, -1 = permanent).
    pub available_hour: i32,
    pub cost: Cost,
    pub moneyflow: Vec<MoneyFlowRow>,
    pub detail: String,
}

/// Inputs of `C2ZN_ReqPropAddAvaildPeriod` with the GID already canonical.
#[derive(Debug, Clone, Copy)]
pub struct AddPeriodRequest {
    pub gid: u64,
    pub price_index: u16,
    pub pay_type: u16,
    pub commodity_id: i32,
    pub convert_mp: u32,
    pub voucher_id: i32,
}

pub fn pay_type_for(currency: Currency) -> u16 {
    match currency {
        Currency::Gp => live::PAY_GP,
        Currency::Tp => live::PAY_TP,
        Currency::Mp => live::PAY_MP,
    }
}

/// `C2ZN_ReqPropAddAvaildPeriod`: extend a time-limited prop.
pub fn add_period(state: &mut PlayerState, catalog: &Catalog, req: AddPeriodRequest, now: i64) -> AddPeriodOutcome {
    let current_hours = state.prop(req.gid).map_or(0, |p| p.avail_hours);
    let reject = |result: u16, detail: String| AddPeriodOutcome {
        result,
        gid: req.gid,
        available_hour: current_hours,
        cost: Cost::default(),
        moneyflow: Vec::new(),
        detail,
    };
    let Some(p) = state.prop(req.gid).cloned() else {
        return reject(err::SHOP_FAIL, format!("prop {:#018x} not owned", req.gid));
    };
    let Some(item) = catalog.item(p.item_id) else {
        return reject(err::SHOP_CANNOT_RENEW, format!("item {} not in item library", p.item_id));
    };
    if !matches!(item.repair_type, renew_cost::TP_TIME | renew_cost::MP_TIME | renew_cost::GP_TIME) {
        return reject(err::SHOP_CANNOT_RENEW, format!("item {} RepairType {} is not a time renewal", p.item_id, item.repair_type));
    }
    if p.is_permanent() {
        return reject(err::SHOP_CANNOT_RENEW, "prop is already permanent".into());
    }
    if req.voucher_id != 0 || req.convert_mp != 0 {
        return reject(err::SHOP_PAYTYPE_INVALID, "vouchers and mixed MP payment are not implemented".into());
    }
    // The client names the commodity; fall back to the item's own renewal commodity.
    let commodity_id = if req.commodity_id != 0 { req.commodity_id } else { item.repair_price };
    let Some(c) = catalog.commodity(commodity_id) else {
        return reject(err::SHOP_COMMODITY_NOTEXIST, format!("commodity {commodity_id} unknown"));
    };
    if !c.item_ids.contains(&p.item_id) {
        return reject(err::SHOP_COMMODITY_NOTEXIST, format!("commodity {commodity_id} does not sell item {}", p.item_id));
    }
    let idx = usize::from(req.price_index);
    let (Some(price), Some(hours)) = (c.price(idx), c.period(idx)) else {
        return reject(err::SHOP_COMMODITY_PERIODINVALID, format!("commodity {commodity_id} has no price index {idx}"));
    };
    if req.pay_type != pay_type_for(c.currency) {
        return reject(err::SHOP_PAYTYPE_INVALID, format!("commodity {commodity_id} needs pay type {}", pay_type_for(c.currency)));
    }
    let mut cost = Cost::default();
    cost.add(c.currency, price.max(0) as u32);
    if !state.wallet.can_pay(cost) {
        return reject(err::SHOP_NOTENOUGHMONEY, format!("need {price} {:?}", c.currency));
    }
    state.wallet.pay(cost);
    let prop = state.prop_mut(req.gid).expect("exists");
    if hours <= 0 {
        prop.avail_hours = -1;
        prop.validity = -1;
        prop.expires_at = 0;
    } else if prop.is_expired(now) || prop.obtained_at == 0 {
        prop.obtained_at = now;
        prop.avail_hours = hours;
        prop.validity = hours;
        prop.expires_at = now + i64::from(hours) * 3600;
    } else {
        prop.avail_hours = prop.avail_hours.saturating_add(hours);
        prop.validity = prop.avail_hours;
        prop.expires_at = prop.obtained_at + i64::from(prop.avail_hours) * 3600;
    }
    let available_hour = prop.avail_hours;
    let moneyflow = debit_rows(cost, state.wallet, moneyflow::RENEW, now, &c.name, &[commodity_id]);
    AddPeriodOutcome {
        result: err::SHOP_SUCC,
        gid: req.gid,
        available_hour,
        cost,
        moneyflow,
        detail: format!("extended by {hours}h via commodity {commodity_id}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Prop;
    use crate::inventory::tests::{T, catalog, player};
    use crate::starter::starter_gid;

    fn gun(gid: u64, item: i32, dur: i32, max: i32, hours: i32, obtained: i64) -> Prop {
        Prop {
            gid,
            item_id: item,
            owner_gid: 0,
            location: 12,
            durability: dur,
            durability_max: max,
            avail_hours: hours,
            validity: hours,
            stack: 1,
            gain_type: 1,
            obtained_at: obtained,
            expires_at: if hours > 0 { obtained + i64::from(hours) * 3600 } else { 0 },
        }
    }

    #[test]
    fn repair_price_is_proportional_and_rounds_up() {
        assert_eq!(repair_price(11250, 0, 2160), 11250);
        assert_eq!(repair_price(11250, 1080, 2160), 5625);
        assert_eq!(repair_price(11250, 2159, 2160), 6);
        assert_eq!(repair_price(11250, 2160, 2160), 0);
    }

    #[test]
    fn renew_repairs_and_charges_gp() {
        let cat = catalog();
        let mut st = player(&cat);
        let g = starter_gid(T, 0x100);
        st.props.push(gun(g, 100001, 1080, 2160, -1, 0));
        let gp = st.wallet.gp;
        let out = renew(&mut st, &cat, &[g], 50);
        assert_eq!(out.result, err::SHOP_SUCC);
        assert_eq!(out.cost.gp, 5625);
        assert_eq!(st.wallet.gp, gp - 5625);
        assert_eq!(st.prop(g).unwrap().durability, 2160);
        assert_eq!(out.moneyflow.len(), 1);
        assert_eq!(out.moneyflow[0].number, -5625);
        assert_eq!(out.moneyflow[0].reason, moneyflow::RENEW);
    }

    #[test]
    fn renew_is_all_or_nothing() {
        let cat = catalog();
        let mut st = player(&cat);
        st.wallet.gp = 100;
        let g = starter_gid(T, 0x100);
        st.props.push(gun(g, 100001, 0, 2160, -1, 0));
        let before = st.clone();
        let out = renew(&mut st, &cat, &[g], 50);
        assert_eq!(out.result, err::SHOP_NOTENOUGHMONEY);
        assert_eq!(st, before);
        let out = renew(&mut st, &cat, &[g, 0xDEAD], 50);
        assert_eq!(out.result, err::SHOP_FAIL);
        assert_eq!(st, before);
    }

    #[test]
    fn time_items_cannot_use_durability_renew() {
        let cat = catalog();
        let mut st = player(&cat);
        let g = starter_gid(T, 0x100);
        st.props.push(gun(g, 100002, 0, 0, 72, 0));
        assert_eq!(renew(&mut st, &cat, &[g], 50).result, err::SHOP_CANNOT_RENEW);
    }

    #[test]
    fn add_period_extends_from_current_expiry() {
        let cat = catalog();
        let mut st = player(&cat);
        let g = starter_gid(T, 0x100);
        st.props.push(gun(g, 100002, 0, 0, 72, 1_000));
        let mp = st.wallet.mp;
        let req = AddPeriodRequest { gid: g, price_index: 1, pay_type: live::PAY_MP, commodity_id: 0, convert_mp: 0, voucher_id: 0 };
        let out = add_period(&mut st, &cat, req, 2_000);
        assert_eq!(out.result, err::SHOP_SUCC, "{}", out.detail);
        assert_eq!(out.available_hour, 72 + 168);
        assert_eq!(st.wallet.mp, mp - 1500);
        assert_eq!(st.prop(g).unwrap().expires_at, 1_000 + 240 * 3600);
    }

    #[test]
    fn add_period_restarts_an_expired_prop() {
        let cat = catalog();
        let mut st = player(&cat);
        let g = starter_gid(T, 0x100);
        st.props.push(gun(g, 100002, 0, 0, 72, 1_000));
        let now = 1_000 + 100 * 3600;
        let req = AddPeriodRequest { gid: g, price_index: 0, pay_type: live::PAY_MP, commodity_id: 200002, convert_mp: 0, voucher_id: 0 };
        let out = add_period(&mut st, &cat, req, now);
        assert_eq!(out.available_hour, 72);
        assert_eq!(st.prop(g).unwrap().obtained_at, now);
    }

    #[test]
    fn add_period_checks_pay_type_and_commodity() {
        let cat = catalog();
        let mut st = player(&cat);
        let g = starter_gid(T, 0x100);
        st.props.push(gun(g, 100002, 0, 0, 72, 1_000));
        let mut req = AddPeriodRequest { gid: g, price_index: 0, pay_type: live::PAY_GP, commodity_id: 0, convert_mp: 0, voucher_id: 0 };
        assert_eq!(add_period(&mut st, &cat, req, 2_000).result, err::SHOP_PAYTYPE_INVALID);
        req.pay_type = live::PAY_MP;
        req.commodity_id = 200001; // sells a different item
        assert_eq!(add_period(&mut st, &cat, req, 2_000).result, err::SHOP_COMMODITY_NOTEXIST);
        req.commodity_id = 0;
        req.price_index = 9;
        assert_eq!(add_period(&mut st, &cat, req, 2_000).result, err::SHOP_COMMODITY_PERIODINVALID);
    }
}
