//! Trusted zone/DS entry points only. No client dispatch, listener or automatic rewards.
//! PH ships TWO formats. proto_zn2ds v8 defines 205/206/201. TGame.exe
//! 0x15052f0 builds a different buffer for TGOnlineDS.DsaNetHandler.
//! The latter dispatches player updates via 0x1504b90 case 0 to
//! 0x15230c0 (1568 bytes, reply 4), outside the v8 protocol.
//! TGGame.PreLogin requires QueryPlayerWeaponIds, Login consumes DsPlayerInfo.
//! Never treat a public zone frame or an arbitrary command 1 as that buffer.
//!
//! INFERRED integration rules: bind one immutable active roster per authenticated
//! assignment, require an exact successful v8 acknowledgement, settle once per
//! assignment, deliver A11B then personal progress after commit. A117/A11C
//! remain responsible for departures. NOT DERIVED: v8-to-DSA negotiation,
//! fragmentation, secret keys, bonus formula, wear and non-PvP settlement.

use crate::{Result, ZoneError, ZoneService, ZoneSession, decode};
use af_game::GidSpace;
use af_proto::{Message, TdrStruct, room::player, zn2ds::*};
use af_store::StoreError;
pub use af_store::zn2ds::DsId;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};

mod settlement;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct Matches {
    active: HashMap<DsId, Assignment>,
    pub(super) refresh: HashSet<u32>,
}

struct Assignment {
    mode: i32,
    map: i32,
    fighters: BTreeMap<u32, u8>,
    observers: HashSet<u32>,
    mission_gids: HashSet<u64>,
    state: State,
}
enum State {
    Native,
    Pending,
    Synced,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Sync(Vec<SyncPlayerInfoResult>),
    Settled,
    Duplicate,
}

fn invalid(reason: &str) -> ZoneError {
    StoreError::Invalid(format!("DS: {reason}")).into()
}

impl ZoneService {
    fn assignment(&self, ds: DsId, state: State) -> Result<Assignment> {
        let room = self
            .rooms
            .match_room(ds.game_room_key)
            .filter(|r| r.playing)
            .ok_or_else(|| invalid("room is not playing"))?;
        if self.ds_matches.active.keys().any(|k| k.game_room_key == ds.game_room_key) || self.store.report_digest(ds)?.is_some() {
            return Err(invalid("duplicate assignment"));
        }
        let mut fighters = BTreeMap::new();
        let mut observers = HashSet::new();
        for m in room.members.iter().filter(|m| m.state == player::STATE_IN_MATCH) {
            if room.is_fighter(m.seat) {
                // TGOnlineMultiGameRoom.TGOnlineDelegateHandler_NotifyStartMatch
                // builds ?Team=1 for the first bank, ?Team=0 for the second.
                fighters.insert(m.uin, u8::from(room.camp_seats(1).contains(&m.seat)));
            } else {
                observers.insert(m.uin);
            }
        }
        if fighters.is_empty() {
            return Err(invalid("empty roster"));
        }
        // INFERRED: credit only the acceptances active before this assignment.
        // A drop and reaccept in the same second has a different GID.
        let mut mission_gids = HashSet::new();
        for &uin in fighters.keys() {
            mission_gids.extend(self.store.missions(uin)?.into_iter().map(|m| m.gid));
        }
        Ok(Assignment {
            mode: room.settings.mode_id,
            map: i32::from(room.settings.map_id),
            fighters,
            observers,
            mission_gids,
            state,
        })
    }

    /// For the separate TGOnlineDS game-over buffer, after transport assignment.
    pub fn begin_native_match(&mut self, ds: DsId) -> Result<()> {
        let a = self.assignment(ds, State::Native)?;
        self.ds_matches.active.insert(ds, a);
        Ok(())
    }

    /// Call on cancellation or transport teardown.
    pub fn cancel_ds_match(&mut self, ds: DsId) {
        self.ds_matches.active.remove(&ds);
    }

    /// Return the complete v8 ZN2DSPkg for DSMForwadingPacket.Buff.
    pub fn build_sync_player_info(&mut self, ds: DsId) -> Result<Vec<u8>> {
        let a = self.assignment(ds, State::Pending)?;
        if !a.observers.is_empty() {
            return Err(invalid("v8 has no spectator flag"));
        }
        let now = self.now();
        let mut player_list = Vec::new();
        for &uin in a.fighters.keys() {
            let st = self.store.load_player(uin)?.ok_or_else(|| invalid("missing sync profile"))?;
            let ids = GidSpace {
                template_uin: self.cfg.player.template_uin,
                session_uin: uin,
            };
            // proto_zn2ds.SyncPlayerInfo.ItemList -> ItemInfo. INFERRED:
            // same player-visible GIDs as PH PropInfo, current unexpired inventory.
            // DefaultItemLibrary.RawItemDatas.bDroppable and RepairType
            // (durability repair 2/3) supply the item capabilities.
            let mut item_list = Vec::new();
            for p in st.props.iter().filter(|p| !p.is_expired(now)) {
                let item = self.catalog.item(p.item_id);
                item_list.push(ItemInfo {
                    uin: uin.into(),
                    gid: ids.to_wire(p.gid),
                    item_id: p.item_id,
                    stack_num: p.stack,
                    obtain_time: p.obtained_at.try_into().map_err(|_| invalid("obtain time outside v8"))?,
                    // ItemInfo.Availbility comment: -1 permanent. NOT DERIVED:
                    // finite unit and weapon Level/PotentialLevel, leave zero.
                    availbility: if p.is_permanent() { -1 } else { 0 },
                    droppable: item.is_some_and(|i| i.droppable).into(),
                    repairable: item.is_some_and(|i| matches!(i.repair_type, 2 | 3)).into(),
                    durability: p.durability,
                    equipped_to: ids.to_wire(p.owner_gid),
                    location: p.location,
                    ..Default::default()
                });
            }
            // NOT DERIVED: License. Camp/RoleID occur in the result only.
            // No key field in this request. Do not append a client DSKey.
            player_list.push(SyncPlayerInfo {
                uin: uin.into(),
                nick_name: st.nickname.ok_or_else(|| invalid("no nickname"))?,
                experience: st.experience,
                item_num: item_list.len() as i32,
                item_list,
                ..Default::default()
            });
        }
        let req = SyncPlayerInfoReq {
            player_num: player_list.len() as i32,
            player_list,
        };
        let packet = forwarding_bytes(SyncPlayerInfoReq::CMD, &req.to_bytes()?)?;
        self.ds_matches.active.insert(ds, a);
        Ok(packet)
    }

    pub fn on_ds_packet(&mut self, ds: DsId, cmd: u16, body: &[u8]) -> Result<Outcome> {
        if body.len() > MAX_FORWARD - 8 {
            return Err(invalid("oversized forwarding body"));
        }
        match cmd {
            SyncPlayerInfoRes::CMD => {
                // v8 SyncPlayerInfoResult, _ERROR_NO_ERROR and _CAMP_TYPE_*.
                let rows = decode::<SyncPlayerInfoRes>(body)?.sync_player_info_result_list;
                let a = self.ds_matches.active.get_mut(&ds).ok_or_else(|| invalid("unassigned sync"))?;
                let mut seen = HashSet::new();
                if !matches!(a.state, State::Pending)
                    || rows.len() != a.fighters.len()
                    || rows.iter().any(|p| !seen.insert(p.uin) || a.fighters.get(&p.uin) != Some(&p.camp))
                {
                    return Err(invalid("unexpected sync roster"));
                }
                if rows.iter().all(|p| p.result == SYNC_OK) {
                    a.state = State::Synced;
                }
                Ok(Outcome::Sync(rows))
            }
            GameReportNotify::CMD => {
                let report = decode::<GameReportNotify>(body)?.report;
                self.finish_report(ds, cmd, body, |a| {
                    let State::Synced = &a.state else {
                        return Err(invalid("no successful sync"));
                    };
                    if a.fighters.len() != report.player_score_list.len() || report.game_mode_id != a.mode || report.game_map_id != a.map {
                        return Err(invalid("report does not match sync"));
                    }
                    settlement::from_v8(report)
                })
            }
            _ => Err(ZoneError::Unhandled(cmd)),
        }
    }

    /// Only for an authenticated adapter supplying the *in-memory* buffer at
    /// TGame.exe 0x1507420. NOT DERIVED: DSA wire transport or DSM encapsulation.
    pub fn on_game_over_buffer(&mut self, ds: DsId, buffer: &[u8]) -> Result<Outcome> {
        self.finish_report(ds, 1, buffer, |a| {
            if !matches!(a.state, State::Native) {
                return Err(invalid("wrong report format"));
            }
            let report = decode_game_over(a.mode, buffer)?;
            Ok((report, HashMap::new()))
        })
    }

    fn finish_report(
        &mut self,
        ds: DsId,
        cmd: u16,
        body: &[u8],
        parse: impl FnOnce(&Assignment) -> Result<settlement::Report>,
    ) -> Result<Outcome> {
        let digest: [u8; 32] = Sha256::new().chain_update(cmd.to_be_bytes()).chain_update(body).finalize().into();
        if let Some(old) = self.store.report_digest(ds)? {
            return if old == digest {
                Ok(Outcome::Duplicate)
            } else {
                Err(invalid("conflicting replay"))
            };
        }
        let a = self.ds_matches.active.get(&ds).ok_or_else(|| invalid("unassigned report"))?;
        if !PVP.contains(&a.mode) {
            return Err(invalid("unsupported mode"));
        }
        let (report, awards) = parse(a)?;
        let balance_changes = awards
            .iter()
            .filter_map(|(&uin, &(xp, gp))| (xp != 0 || gp != 0).then_some(uin))
            .collect::<Vec<_>>();
        let delivery = self.store.settle_report(ds, digest, || self.settle_pvp(a, report, awards))?;
        self.ds_matches.active.remove(&ds);
        let Some(delivery) = delivery else { return Ok(Outcome::Duplicate) };
        self.ds_matches
            .refresh
            .extend(balance_changes.into_iter().filter(|u| self.online.contains(u)));
        for (uin, frames) in delivery {
            if self.online.contains(&uin) {
                for frame in frames {
                    self.rooms.push(uin, frame);
                }
            }
        }
        Ok(Outcome::Settled)
    }

    // A socket owns its ZoneSession outside the service mutex. Refresh before
    // another inventory write (including the idle expiry timer) can restore old GP/XP.
    pub(crate) fn refresh_match_balances(&mut self, s: &mut ZoneSession) -> Result<()> {
        let uin = s.state.uin;
        if self.ds_matches.refresh.contains(&uin) {
            let st = self.store.load_player(uin)?.ok_or_else(|| invalid("missing settled player"))?;
            s.state.experience = st.experience;
            s.state.wallet.gp = st.wallet.gp;
            self.ds_matches.refresh.remove(&uin);
        }
        Ok(())
    }
}
