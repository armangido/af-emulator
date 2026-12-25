//! Zone-side inventory and shop service.
//!
//! [`ZoneService::handle`] takes one decrypted client application frame and returns the frames
//! to send back, in order. It is transport-agnostic: the TGame TCP framing/crypto port feeds it
//! decrypted frames and encrypts what it returns.

pub mod achievements;
pub mod boot;
pub mod chat;
pub mod clans;
pub mod friends;
pub mod lobby;
pub mod mail;
mod match_results;
pub mod missions;
mod records;
pub mod net;
pub mod rooms;
pub mod tickets;
pub mod web;

use af_catalog::Catalog;
use af_config::{PropNotifyCmd, ServerToml};
use af_game::inventory::{Inventory, canonical_op, wire_op};
use af_game::renew::{AddPeriodRequest, add_period, renew};
use af_game::shop::{BuyRequest, ShopRules, buy};
use af_game::{Cost, GidSpace, MoneyFlowRow, PlayerState, Prop, Wallet, to_prop_info};
use af_proto::ids::{cmd, err, live, update_op, update_reason};
use af_proto::*;
use af_store::Store;
use af_tdr::frame::{AppFrame, ClientFrame};
use af_tdr::{TdrDateTime, TdrError};

#[derive(Debug, thiserror::Error)]
pub enum ZoneError {
    #[error("malformed {name} body: {source}")]
    Decode { name: &'static str, source: TdrError },
    #[error("encode failed: {0}")]
    Encode(#[from] TdrError),
    #[error("persistence failed: {0}")]
    Store(#[from] af_store::StoreError),
    #[error("command {0:#06x} is not handled by the inventory/shop service")]
    Unhandled(u16),
}

pub type Result<T> = std::result::Result<T, ZoneError>;

/// One logged-in player on the zone connection.
pub struct ZoneSession {
    pub ids: GidSpace,
    pub state: PlayerState,
    mission_day: i64,
}

pub struct ZoneService {
    pub cfg: ServerToml,
    pub catalog: Catalog,
    pub store: Store,
    /// Wall clock, injectable for tests.
    pub clock: fn() -> i64,
    /// Match rooms on this zone.
    pub rooms: rooms::Rooms,
    /// UINs with a live zone connection.
    pub online: std::collections::HashSet<u32>,
    /// Friend requests and room invites waiting for an answer.
    pub pending: friends::Pending,
    /// Connected players whose profile has published their mailbox.
    mail_ready: std::collections::HashSet<u32>,
    /// The sub-channel each connected player last switched to (A12E).
    pub channel_of: std::collections::HashMap<u32, u32>,
    mission_since: std::collections::HashMap<u32, i64>,
}

fn system_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Commands this service owns.
pub const HANDLED: &[u16] = &[
    cmd::REQ_PROPOPERATION,
    cmd::REQ_PROPRENEW,
    cmd::REQ_PROPADDAVAILDPERIOD,
    cmd::REQ_BUYCOMMODITY,
    cmd::REQ_SHOPCONFHASH,
    cmd::REQ_DROPPROP,
    cmd::REQ_TPBALANCE,
];

fn decode<T: TdrStruct>(body: &[u8]) -> Result<T> {
    T::from_bytes(body).map_err(|source| ZoneError::Decode { name: T::SPEC.name, source })
}

impl ZoneService {
    pub fn new(cfg: ServerToml, catalog: Catalog, store: Store) -> Self {
        Self { cfg, catalog, store, clock: system_now, rooms: rooms::Rooms::default(), online: Default::default(), pending: Default::default(), mail_ready: Default::default(), channel_of: Default::default(), mission_since: Default::default() }
    }

    pub(crate) fn now(&self) -> i64 {
        (self.clock)()
    }

    /// Load (or create) a player and run login-time expiry.
    pub fn open_session(&mut self, uin: u32) -> Result<ZoneSession> {
        let template = self.cfg.player.template_uin;
        let now = self.now();
        let mut state = match self.store.load_player(uin)? {
            Some(s) => s,
            None => {
                let p = &self.cfg.player;
                let wallet = Wallet { ap: p.starting_ap, gp: p.starting_gp, mp: p.starting_mp };
                let cat = &self.catalog;
                let s = af_game::starter::new_player(uin, template, wallet, self.cfg.inventory.starter_avail_hours, now, |i| {
                    cat.item(i).map_or(0, |x| x.durable_max)
                });
                self.store.save_player(&s, &[], "new-account")?;
                s
            }
        };
        let mut inv = Inventory::new(&mut state, &self.catalog);
        let expired = inv.expire(now);
        let bag_fix = inv.set_current_bag(None);
        if !expired.is_empty() || bag_fix > 0 {
            self.store.save_player(&state, &[], "login-normalize")?;
        }
        Ok(ZoneSession { ids: GidSpace { template_uin: template, session_uin: uin }, state, mission_day: now.div_euclid(86_400) })
    }

    /// Frames for the login inventory publish: A006 chunks, wallet refresh, Consumer List replay.
    pub fn login_frames(&self, s: &ZoneSession) -> Result<Vec<AppFrame>> {
        let now = self.now();
        let mut out = self.player_props_frames(s, now)?;
        out.push(self.wallet_frame(s, live::UPDATE_FLAG_TP | live::UPDATE_FLAG_GP | live::UPDATE_FLAG_MP, update_reason::TPBALANCE, Vec::new())?);
        let rows = self.store.load_moneyflow(s.state.uin, self.cfg.shop.moneyflow_replay_limit)?;
        out.extend(self.moneyflow_frames(s, &rows)?);
        Ok(out)
    }

    /// `ConsumeType = 1` in the item library: the client shows time left from ObtainTime.
    fn is_timed(&self, item_id: i32) -> bool {
        self.catalog.item(item_id).is_some_and(|i| i.consume_type == 1)
    }

    pub fn player_props_frames(&self, s: &ZoneSession, now: i64) -> Result<Vec<AppFrame>> {
        let per = self.cfg.inventory.player_props_per_packet;
        let rows: Vec<PropInfo> = s.state.props.iter().map(|p| to_prop_info(p, s.ids, now, self.is_timed(p.item_id))).collect();
        let chunks: Vec<&[PropInfo]> = if rows.is_empty() { vec![&[][..]] } else { rows.chunks(per).collect() };
        let n = chunks.len();
        chunks
            .into_iter()
            .enumerate()
            .map(|(i, c)| Ok(NtfPlayerProps { result: err::ZONE_SUCC, is_last_pkg: i + 1 == n, props: c.to_vec() }.frame()?))
            .collect()
    }

    fn wallet_frame(&self, s: &ZoneSession, flag: i32, reason: u16, props: Vec<UpdateProp>) -> Result<AppFrame> {
        let w = s.state.wallet;
        let flag = if props.is_empty() { flag } else { flag | live::UPDATE_FLAG_PROP };
        Ok(NtfUpdatePlayerProperty {
            update_flag: flag,
            reason,
            tgame_point: w.ap.min(i32::MAX as u32) as i32,
            gold_point: w.gp.min(i32::MAX as u32) as i32,
            month_point: w.mp.min(i32::MAX as u32) as i32,
            experience: if flag & live::UPDATE_FLAG_EXP != 0 { s.state.experience } else { 0 },
            props,
            ..Default::default()
        }
        .frame()?)
    }

    /// A00A notifications carrying changed props (chunked) and the post-transaction wallet.
    fn update_frames(&self, s: &ZoneSession, reason: u16, op_type: u16, props: &[Prop], cost: Cost) -> Result<Vec<AppFrame>> {
        let now = self.now();
        let mut flag = 0;
        if cost.tp > 0 {
            flag |= live::UPDATE_FLAG_TP;
        }
        if cost.gp > 0 {
            flag |= live::UPDATE_FLAG_GP;
        }
        if cost.mp > 0 {
            flag |= live::UPDATE_FLAG_MP;
        }
        let rows: Vec<UpdateProp> = props.iter().map(|p| UpdateProp { op_type, prop: to_prop_info(p, s.ids, now, self.is_timed(p.item_id)) }).collect();
        let mut out = Vec::new();
        for chunk in rows.chunks(self.cfg.inventory.update_props_per_packet) {
            out.push(self.wallet_frame(s, flag, reason, chunk.to_vec())?);
        }
        if out.is_empty() && flag != 0 {
            out.push(self.wallet_frame(s, flag, reason, Vec::new())?);
        }
        Ok(out)
    }

    fn moneyflow_frames(&self, s: &ZoneSession, rows: &[MoneyFlowRow]) -> Result<Vec<AppFrame>> {
        rows.chunks(MONEYFLOW_PER_PACKET)
            .map(|c| {
                let records = c
                    .iter()
                    .map(|r| PlayerMoneyFlow {
                        uin: u64::from(s.state.uin),
                        time: TdrDateTime::from_unix_utc(r.occurred_at),
                        money_type: r.money_type,
                        number: r.number,
                        current: r.current,
                        reason: r.reason,
                    })
                    .collect();
                Ok(NtfMoneyFlow { records }.frame()?)
            })
            .collect()
    }

    /// Commit or roll back: on save failure the in-memory state is restored.
    fn commit(&mut self, s: &mut ZoneSession, before: PlayerState, flow: &[MoneyFlowRow], reason: &str) -> Result<bool> {
        match self.store.save_player(&s.state, flow, reason) {
            Ok(()) => Ok(true),
            Err(e) => {
                s.state = before;
                eprintln!("[af-server] save failed ({reason}), rolled back: {e}");
                Ok(false)
            }
        }
    }

    pub fn handle(&mut self, s: &mut ZoneSession, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let body = &req.frame.body;
        match req.frame.cmd {
            cmd::REQ_PROPOPERATION => self.on_prop_operation(s, decode(body)?),
            cmd::REQ_PROPRENEW => self.on_renew(s, decode(body)?),
            cmd::REQ_PROPADDAVAILDPERIOD => self.on_add_period(s, decode(body)?),
            cmd::REQ_BUYCOMMODITY => self.on_buy(s, decode(body)?),
            cmd::REQ_SHOPCONFHASH => self.on_shop_conf_hash(decode(body)?),
            cmd::REQ_DROPPROP => self.on_drop(s, decode(body)?),
            cmd::REQ_TPBALANCE => {
                let _: ReqTpBalance = decode(body)?;
                Ok(vec![self.wallet_frame(s, live::UPDATE_FLAG_TP, update_reason::TPBALANCE, Vec::new())?])
            }
            other => Err(ZoneError::Unhandled(other)),
        }
    }

    fn on_prop_operation(&mut self, s: &mut ZoneSession, req: ReqPropOperation) -> Result<Vec<AppFrame>> {
        let before = s.state.clone();
        let op = canonical_op(req.0, s.ids);
        let out = Inventory::new(&mut s.state, &self.catalog).apply(op);
        let mut result = out.result;
        if out.changed && !self.commit(s, before.clone(), &[], "A008-prop-operation")? {
            result = err::ZONE_FAIL;
        }
        let effective = if result == err::ZONE_SUCC { out.effective } else { req.0 };
        let wire = if result == err::ZONE_SUCC { wire_op(effective, s.ids) } else { req.0 };
        eprintln!("[af-server] A008 uin={} {:?} => {} ({:#06x})", s.state.uin, req.0, out.action, result);
        let mut frames = vec![ResPropOperation { result, op: wire }.frame()?];
        if result == err::ZONE_SUCC && out.changed {
            match self.cfg.inventory.prop_operation_notify {
                PropNotifyCmd::Metalib => frames.push(NtfPropOperation(wire).frame()?),
                PropNotifyCmd::LegacyA00a => frames.push(AppFrame::zone(cmd::NTF_UPDATEPLAYERPROPERTY, NtfPropOperation(wire).to_bytes()?)),
                PropNotifyCmd::None => {}
            }
            frames.extend(self.storage_achievement(&s.state)?);
        }
        Ok(frames)
    }

    fn on_renew(&mut self, s: &mut ZoneSession, req: ReqPropRenew) -> Result<Vec<AppFrame>> {
        if !self.cfg.features.enable_renew {
            return Ok(vec![ResPropRenew { result: err::SHOP_CANNOT_RENEW, ..Default::default() }.frame()?]);
        }
        let before = s.state.clone();
        let now = self.now();
        let gids: Vec<u64> = req.prop_gids.iter().map(|g| s.ids.to_canonical(*g)).collect();
        let mut out = renew(&mut s.state, &self.catalog, &gids, now);
        if out.result == err::SHOP_SUCC && !self.commit(s, before, &out.moneyflow, "A50B-renew")? {
            out.result = err::SHOP_FAIL;
        }
        eprintln!("[af-server] A50B uin={} gids={} => {} ({:#06x})", s.state.uin, req.prop_gids.len(), out.detail, out.result);
        if out.result != err::SHOP_SUCC {
            return Ok(vec![ResPropRenew { result: out.result, prop_gids: req.prop_gids, ..Default::default() }.frame()?]);
        }
        let props: Vec<Prop> = out.renewed.iter().filter_map(|g| s.state.prop(*g).cloned()).collect();
        let mut frames = vec![
            ResPropRenew {
                result: out.result,
                prop_gids: out.renewed.iter().map(|g| s.ids.to_wire(*g)).collect(),
                consume_tp: out.cost.tp,
                consume_gp: out.cost.gp,
            }
            .frame()?,
        ];
        frames.extend(self.update_frames(s, update_reason::RENEW, update_op::MOD, &props, out.cost)?);
        frames.extend(self.moneyflow_frames(s, &out.moneyflow)?);
        frames.extend(self.spending_achievements(s.state.uin)?);
        Ok(frames)
    }

    fn on_add_period(&mut self, s: &mut ZoneSession, req: ReqPropAddAvaildPeriod) -> Result<Vec<AppFrame>> {
        let fail = |result| ResPropAddAvaildPeriod { result, prop_gid: req.prop_gid, pay_type: req.pay_type, ..Default::default() };
        if !self.cfg.features.enable_add_period {
            return Ok(vec![fail(err::SHOP_CANNOT_RENEW).frame()?]);
        }
        let before = s.state.clone();
        let now = self.now();
        let r = AddPeriodRequest {
            gid: s.ids.to_canonical(req.prop_gid),
            price_index: req.price_index,
            pay_type: req.pay_type,
            commodity_id: req.commodity_id,
            convert_mp: req.convert_mp,
            voucher_id: req.voucher_id,
        };
        let mut out = add_period(&mut s.state, &self.catalog, r, now);
        if out.result == err::SHOP_SUCC && !self.commit(s, before, &out.moneyflow, "A509-add-period")? {
            out.result = err::SHOP_FAIL;
        }
        eprintln!("[af-server] A509 uin={} gid={:#018x} => {} ({:#06x})", s.state.uin, req.prop_gid, out.detail, out.result);
        if out.result != err::SHOP_SUCC {
            return Ok(vec![fail(out.result).frame()?]);
        }
        let mut frames = vec![
            ResPropAddAvaildPeriod {
                result: out.result,
                prop_gid: req.prop_gid,
                available_hour: out.available_hour,
                pay_type: req.pay_type,
                consume_tp: out.cost.tp,
                tp_balance: s.state.wallet.ap,
                consume_gp: out.cost.gp,
                consume_mp: out.cost.mp,
            }
            .frame()?,
        ];
        let props: Vec<Prop> = s.state.prop(r.gid).cloned().into_iter().collect();
        frames.extend(self.update_frames(s, update_reason::ADDAVAILD, update_op::MOD, &props, out.cost)?);
        frames.extend(self.moneyflow_frames(s, &out.moneyflow)?);
        frames.extend(self.spending_achievements(s.state.uin)?);
        Ok(frames)
    }

    fn on_buy(&mut self, s: &mut ZoneSession, req: ReqBuyCommodity) -> Result<Vec<AppFrame>> {
        let mut res = ResBuyCommodity {
            buy_type: req.buy_type,
            pay_type: req.pay_type,
            consignee_nickname: req.consignee_nickname.clone(),
            consignee_uin: if req.consignee == 0 { u64::from(s.state.uin) } else { req.consignee },
            ..Default::default()
        };
        if !self.cfg.features.enable_mall {
            res.result = err::SHOP_FAIL;
            res.tp_balance = s.state.wallet.ap;
            return Ok(vec![res.frame()?]);
        }
        // TGOnlineShopData.OnBuyComplete treats GiveSingle/GiveCart as gifts.
        if matches!(req.buy_type, af_proto::mail::EBUY_PRESENT_SINGLE | af_proto::mail::EBUY_PRESENT_CAR) {
            return self.buy_gift(s, req, res);
        }
        let before = s.state.clone();
        let now = self.now();
        let rules = ShopRules { template_uin: self.cfg.player.template_uin, allow_gifts: self.cfg.features.enable_gifts };
        let breq = BuyRequest { consignee: req.consignee, pay_type: req.pay_type, convert_mp: req.convert_mp, commodities: &req.commodities };
        let mut out = buy(&mut s.state, &self.catalog, &rules, &breq, now);
        if out.result == err::SHOP_SUCC && !self.commit(s, before, &out.moneyflow, "A505-buy")? {
            out.result = err::SHOP_FAIL;
        }
        eprintln!("[af-server] A505 uin={} lines={} => {} ({:#06x})", s.state.uin, req.commodities.len(), out.detail, out.result);
        res.result = out.result;
        res.tp_balance = s.state.wallet.ap;
        if out.result != err::SHOP_SUCC {
            return Ok(vec![res.frame()?]);
        }
        res.consume_tp = out.cost.tp;
        res.consume_gp = out.cost.gp;
        res.consume_mp = out.cost.mp;
        res.commodities = out
            .bought
            .iter()
            .map(|b| ShopResBuyCommodity {
                commodity_id: b.commodity_id,
                price_index: b.price_index,
                props: b
                    .props
                    .iter()
                    .take(SHOP_PROPS_PER_COMMODITY)
                    .map(|p| ShopResBuyProp { gid: s.ids.to_wire(p.gid), item_id: p.item_id, avail_hour: p.avail_hours })
                    .collect(),
            })
            .collect();
        let new_props: Vec<Prop> = out.bought.iter().flat_map(|b| b.props.iter().cloned()).collect();
        let mut frames = vec![res.frame()?];
        frames.extend(self.update_frames(s, update_reason::BUY, update_op::ADD, &new_props, out.cost)?);
        frames.extend(self.moneyflow_frames(s, &out.moneyflow)?);
        frames.extend(self.storage_achievement(&s.state)?);
        frames.extend(self.spending_achievements(s.state.uin)?);
        Ok(frames)
    }

    fn on_shop_conf_hash(&self, req: ReqShopConfHash) -> Result<Vec<AppFrame>> {
        let server_hash = if self.cfg.shop.echo_client_hash { req.client_hash } else { self.catalog.content_hash() };
        Ok(vec![ResShopConfHash { result: err::SHOP_SUCC, server_hash, url: self.cfg.shop.conf_url.clone() }.frame()?])
    }

    fn on_drop(&mut self, s: &mut ZoneSession, req: ReqDropProp) -> Result<Vec<AppFrame>> {
        let gid = s.ids.to_canonical(req.prop_gid);
        let item_id = s.state.prop(gid).map_or(0, |p| p.item_id);
        let before = s.state.clone();
        let op = PropOperation { operation: af_proto::ids::prop_op::DROP, subject_gid: gid, target_gid: 0, location: -1 };
        let out = Inventory::new(&mut s.state, &self.catalog).apply(op);
        let mut result = if out.changed { err::ZONE_SUCC } else { err::ZONE_FAIL };
        if out.changed && !self.commit(s, before.clone(), &[], "A363-drop")? {
            result = err::ZONE_FAIL;
        }
        eprintln!("[af-server] A363 uin={} gid={:#018x} => {} ({:#06x})", s.state.uin, req.prop_gid, out.action, result);
        let mut frames = vec![ResDropProp { result, prop_gid: req.prop_gid, item_id, add_gp: 0 }.frame()?];
        if result == err::ZONE_SUCC
            && let Some(p) = before.prop(gid)
        {
            frames.extend(self.update_frames(s, update_reason::DROPPROP, update_op::DEL, std::slice::from_ref(p), Cost::default())?);
        }
        Ok(frames)
    }

    /// Expire props for an online player; returns the A00A DEL notifications to send.
    pub fn tick_expiry(&mut self, s: &mut ZoneSession) -> Result<Vec<AppFrame>> {
        let before = s.state.clone();
        let removed = Inventory::new(&mut s.state, &self.catalog).expire(self.now());
        if removed.is_empty() || !self.commit(s, before, &[], "item-expiration")? {
            return Ok(Vec::new());
        }
        self.update_frames(s, update_reason::EXPIRE_ONLINE, update_op::DEL, &removed, Cost::default())
    }
}

#[cfg(test)]
mod net_tests;
#[cfg(test)]
mod tests;
