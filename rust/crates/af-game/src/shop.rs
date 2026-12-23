//! Mall purchases (`C2ZN_ReqBuyCommodity` 0xA505).
//!
//! Ported from `_v140_plan_purchase` / `_v140_commit_purchase` / `_v140_build_commodity_props`
//! with prices, periods and bundles read from the game's DefaultCommodityLibrary.ini. The
//! client's own `Price` field is never trusted. Result codes are the metalib values
//! (`SHOP_ERR_*` = 0x02xx); the Python server used 0x82xx for failures.

use crate::{Cost, MoneyFlowRow, PlayerState, Prop, debit_rows};
use af_catalog::Catalog;
use af_proto::ids::{err, location, moneyflow};
use af_proto::ShopCommodity;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoughtCommodity {
    pub commodity_id: i32,
    pub price_index: u16,
    pub name: String,
    /// New props, canonical GIDs.
    pub props: Vec<Prop>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuyOutcome {
    pub result: u16,
    pub bought: Vec<BoughtCommodity>,
    pub cost: Cost,
    pub moneyflow: Vec<MoneyFlowRow>,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct BuyRequest<'a> {
    pub consignee: u64,
    pub pay_type: u16,
    pub convert_mp: u32,
    pub commodities: &'a [ShopCommodity],
}

pub struct ShopRules {
    pub template_uin: u32,
    pub allow_gifts: bool,
}

/// Plan and apply a purchase. On any rejection the state is left untouched.
pub fn buy(state: &mut PlayerState, catalog: &Catalog, rules: &ShopRules, req: &BuyRequest<'_>, now: i64) -> BuyOutcome {
    let reject = |result: u16, detail: String| BuyOutcome { result, bought: Vec::new(), cost: Cost::default(), moneyflow: Vec::new(), detail };
    if req.commodities.is_empty() {
        return reject(err::SHOP_SHOPCART_EMPTY, "empty cart".into());
    }
    let me = u64::from(state.uin);
    if req.consignee != 0 && req.consignee != me && !rules.allow_gifts {
        return reject(err::SHOP_FAIL, format!("gift to {} is not enabled", req.consignee));
    }
    if req.consignee != 0 && req.consignee != me {
        return reject(err::SHOP_FAIL, "gifting is not implemented yet".into());
    }
    if req.convert_mp != 0 {
        return reject(err::SHOP_PAYTYPE_INVALID, format!("ConvertMP={} is not implemented", req.convert_mp));
    }

    let mut cost = Cost::default();
    let mut lines = Vec::with_capacity(req.commodities.len());
    for row in req.commodities {
        let Some(c) = catalog.commodity(row.commodity_id) else {
            return reject(err::SHOP_COMMODITY_NOTEXIST, format!("commodity {} unknown", row.commodity_id));
        };
        if c.item_ids.is_empty() {
            return reject(err::SHOP_COMMODITY_NOTEXIST, format!("commodity {} has no items", c.id));
        }
        let idx = usize::from(row.price_index);
        let (Some(price), Some(hours)) = (c.price(idx), c.period(idx)) else {
            return reject(err::SHOP_COMMODITY_PERIODINVALID, format!("commodity {} has no price index {idx}", c.id));
        };
        if req.pay_type != crate::renew::pay_type_for(c.currency) {
            return reject(err::SHOP_PAYTYPE_INVALID, format!("commodity {} is sold in {:?}; pay type {}", c.id, c.currency, req.pay_type));
        }
        if row.voucher_id != 0 {
            return reject(err::SHOP_PAYTYPE_INVALID, format!("voucher {} is not implemented", row.voucher_id));
        }
        if cost.add(c.currency, price.max(0) as u32).is_none() {
            return reject(err::SHOP_FAIL, "cart total overflow".into());
        }
        lines.push((c, row.price_index, hours));
    }
    if !state.wallet.can_pay(cost) {
        return reject(err::SHOP_NOTENOUGHMONEY, format!("need TP {} GP {} MP {}", cost.tp, cost.gp, cost.mp));
    }

    let mut bought = Vec::with_capacity(lines.len());
    let mut snapshot = state.clone();
    for (c, price_index, hours) in lines {
        let props = build_commodity_props(&mut snapshot, catalog, rules.template_uin, &c.item_ids, hours, now);
        snapshot.props.extend(props.iter().cloned());
        bought.push(BoughtCommodity { commodity_id: c.id, price_index, name: c.name.clone(), props });
    }
    snapshot.wallet.pay(cost);
    *state = snapshot;
    let names: Vec<&str> = bought.iter().map(|b| b.name.as_str()).filter(|n| !n.is_empty()).collect();
    let ids: Vec<i32> = bought.iter().map(|b| b.commodity_id).collect();
    let moneyflow = debit_rows(cost, state.wallet, moneyflow::BUY, now, &names.join("; "), &ids);
    BuyOutcome { result: err::SHOP_SUCC, detail: format!("bought {} commodity(ies)", bought.len()), bought, cost, moneyflow }
}

/// Allocate every item of one commodity. A character root goes to storage and owns the bundle
/// parts that follow it, so equipping the character later brings its full appearance.
pub fn build_commodity_props(state: &mut PlayerState, catalog: &Catalog, template_uin: u32, item_ids: &[i32], hours: i32, now: i64) -> Vec<Prop> {
    let mut out: Vec<Prop> = Vec::with_capacity(item_ids.len());
    let mut role_root = 0u64;
    for &item_id in item_ids {
        let gid = loop {
            let g = state.alloc_gid(template_uin);
            if !out.iter().any(|p| p.gid == g) {
                break g;
            }
        };
        let item = catalog.item(item_id);
        let default_loc = item.map_or(-1, |i| i.location);
        let (owner_gid, loc) = if catalog.is_role(item_id) {
            role_root = gid;
            (0, location::BAG)
        } else if role_root != 0 {
            (role_root, if default_loc < 0 { location::NULL } else { default_loc as i8 })
        } else {
            (0, location::BAG)
        };
        let durability = if owner_gid != 0 || catalog.is_role(item_id) { 0 } else { item.map_or(0, |i| i.durable_max.max(0)) };
        out.push(Prop {
            gid,
            item_id,
            owner_gid,
            location: loc,
            durability,
            durability_max: durability,
            avail_hours: hours,
            validity: hours,
            gain_type: 1,
            obtained_at: now,
            expires_at: if hours > 0 { now + i64::from(hours) * 3600 } else { 0 },
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::tests::{T, catalog, player};
    use af_proto::ids::live;

    fn rules() -> ShopRules {
        ShopRules { template_uin: T, allow_gifts: false }
    }

    fn line(id: i32, idx: u16) -> ShopCommodity {
        ShopCommodity { commodity_id: id, price_index: idx, price: 1, voucher_id: 0 }
    }

    #[test]
    fn buys_and_charges_catalog_price_not_client_price() {
        let cat = catalog();
        let mut st = player(&cat);
        let mp = st.wallet.mp;
        let cart = [line(200002, 1)];
        let req = BuyRequest { consignee: u64::from(T), pay_type: live::PAY_MP, convert_mp: 0, commodities: &cart };
        let out = buy(&mut st, &cat, &rules(), &req, 1_000);
        assert_eq!(out.result, err::SHOP_SUCC, "{}", out.detail);
        assert_eq!(st.wallet.mp, mp - 1500);
        let p = &out.bought[0].props[0];
        assert_eq!((p.item_id, p.avail_hours, p.expires_at), (100002, 168, 1_000 + 168 * 3600));
        assert!(st.prop(p.gid).is_some());
        assert_eq!(out.moneyflow[0].number, -1500);
        assert_eq!(out.moneyflow[0].reason, moneyflow::BUY);
    }

    #[test]
    fn durability_comes_from_item_library() {
        let cat = catalog();
        let mut st = player(&cat);
        let cart = [line(200001, 0)];
        let out = buy(&mut st, &cat, &rules(), &BuyRequest { consignee: 0, pay_type: live::PAY_GP, convert_mp: 0, commodities: &cart }, 1);
        let p = &out.bought[0].props[0];
        assert_eq!((p.durability, p.durability_max, p.avail_hours, p.expires_at), (2160, 2160, -1, 0));
    }

    #[test]
    fn character_bundle_parts_belong_to_new_root() {
        let cat = catalog();
        let mut st = player(&cat);
        let cart = [line(200593, 0)];
        let out = buy(&mut st, &cat, &rules(), &BuyRequest { consignee: 0, pay_type: live::PAY_TP, convert_mp: 0, commodities: &cart }, 1);
        let props = &out.bought[0].props;
        assert_eq!(props.len(), 4);
        let root = props[0].gid;
        assert!(props[0].in_storage());
        assert!(props[1..].iter().all(|p| p.owner_gid == root));
        assert_eq!(props[1].location, location::NULL);
        assert_eq!(props[3].location, 0);
    }

    #[test]
    fn rejections_leave_state_untouched() {
        let cat = catalog();
        let mut st = player(&cat);
        let before = st.clone();
        let r = rules();
        let cases: [(Vec<ShopCommodity>, u16, u16); 5] = [
            (vec![], live::PAY_GP, err::SHOP_SHOPCART_EMPTY),
            (vec![line(999, 0)], live::PAY_GP, err::SHOP_COMMODITY_NOTEXIST),
            (vec![line(200002, 7)], live::PAY_MP, err::SHOP_COMMODITY_PERIODINVALID),
            (vec![line(200002, 0)], live::PAY_GP, err::SHOP_PAYTYPE_INVALID),
            (vec![line(200593, 0); 20], live::PAY_TP, err::SHOP_NOTENOUGHMONEY),
        ];
        for (cart, pay, want) in cases {
            let out = buy(&mut st, &cat, &r, &BuyRequest { consignee: 0, pay_type: pay, convert_mp: 0, commodities: &cart }, 1);
            assert_eq!(out.result, want, "{}", out.detail);
            assert_eq!(st, before);
        }
        let cart = [line(200001, 0)];
        let gift = buy(&mut st, &cat, &r, &BuyRequest { consignee: 99_999, pay_type: live::PAY_GP, convert_mp: 0, commodities: &cart }, 1);
        assert_eq!(gift.result, err::SHOP_FAIL);
        assert_eq!(st, before);
    }

    #[test]
    fn mixed_currency_cart_is_rejected_like_python() {
        // One PayType covers the whole cart.
        let cat = catalog();
        let mut st = player(&cat);
        let cart = [line(200001, 0), line(200002, 0)];
        let out = buy(&mut st, &cat, &rules(), &BuyRequest { consignee: 0, pay_type: live::PAY_GP, convert_mp: 0, commodities: &cart }, 1);
        assert_eq!(out.result, err::SHOP_PAYTYPE_INVALID);
    }
}
