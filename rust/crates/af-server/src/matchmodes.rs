//! PH matchmaking. See TGOnlinePersonalGame, TGOnlineTechnicalGame,
//! TGOnlineHappyMatch, TGOnlineMatch and the Win32 handlers cited below.
//!
//! NOT DERIVED: schedules, eligibility, fees, pool definitions, pairing, map
//! selection and tournament provisioning. The zone accepts explicit server
//! inputs only. No client can create a pool, choose a DS or supply a roster.
//! INFERRED: one pending selection per UIN, cancelled at disconnect. Respond
//! to the requester, with no broadcasts except the VS peer updates and F107.
//! NOT DERIVED: legacy clan and winner messages have layouts only. No clan
//! group or winner changes. E008/E00D/E00F have no PH C2ZNPkgBody arms.
//! 0x15c4ee2 consumes E009/E00E/E010 without invoking a handler. The live
//! TGOnlineTechnicalGame ready/cancel senders use BT_ 1210/1212 instead.
//! INFERRED: echo selections, count authenticated members per pool, advertise
//! one IPv4 region and enforce an existing F122 suspension on entry. The
//! successful exchange response precedes a balance update. See vs.rs for
//! inferred umpire permissions and notification recipients.

#[cfg(test)]
mod tests;
mod vs;

use std::collections::{BTreeMap, HashMap, HashSet};

use af_proto::matchmodes::{codes::*, *};
use af_proto::{Message, NtfUpdatePlayerProperty};
use af_tdr::frame::{AppFrame, ClientFrame};

use crate::lobby::Client;
use crate::rooms::Room;
use crate::{Result, ZoneError, ZoneService, decode};

pub const MATCHMODES_HANDLED: &[u16] = &[
    C2ZN_ReqPlayerJoinInVSRoom::CMD,
    C2ZN_ReqPlayerExitVSRoom::CMD,
    C2ZN_ReqSetReadyStatInVSRoom::CMD,
    C2ZN_ReqStartOnlineMatch::CMD,
    C2ZN_ReqKickPlayerInVSRoom::CMD,
    C2ZN_ReqCloseVSRoom::CMD,
    C2ZN_ReqGetOnlineMatch::CMD,
    C2ZN_ReqGetVSList::CMD,
    C2ZN_ReqChangeMap::CMD,
    C2ZN_ReqSetVSRoomWiner::CMD,
    C2ZN_ReqEnterHappyMatch::CMD,
    C2ZN_ReqLeaveHappyMatch::CMD,
    C2ZN_ReqHappyDsListMatch::CMD,
    C2ZN_NotifyEnterHappyMatchMode::CMD,
    C2ZN_ReqCurrentPoolPLayerCount::CMD,
    C2ZN_ReqHappyTimeCheck::CMD,
    C2ZN_HappyMatchReqHappyPointExpChange::CMD,
    C2ZN_ReqBountyMatchDsList::CMD,
    C2ZN_ReqEnterBountyMatchPool::CMD,
    C2ZN_ReqQuitBountyMatchPool::CMD,
    C2ZN_ReqBountyMatchPlayerCount::CMD,
    C2ZN_ReqEnterPersonalMatch::CMD,
    C2ZN_ReqQuitPersonalMatch::CMD,
    C2ZN_ReqPersonalMatchTops::CMD,
    C2ZN_NtfEnterPersonalMatchPage::CMD,
    C2ZN_ReqEnterClanMatchPage::CMD,
    C2ZN_ReqInviteClanGroupMatch::CMD,
    C2ZN_ResInviteClanGroupMatch::CMD,
    C2ZN_ReqClanMatchSetReady::CMD,
    C2ZN_ReqClanMatchSetUnready::CMD,
    C2ZN_ReqStartClanMatch::CMD,
    C2ZN_ReqQuitClanMatchPage::CMD,
    C2ZN_ReqQuitClanMatch::CMD,
    C2ZN_ReqPLMatchDsList::CMD,
    C2ZN_ReqPLMatchDropOutRecord::CMD,
];

/// Client selections, distinct from the mode and map supplied at launch.
/// TechnicalMatch.OnContinueGame also sends a price. No paid pool is enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pool {
    Personal(i32),
    Bounty(i32),
    Happy(i32),
}

#[derive(Default)]
pub struct MatchModes {
    /// Authoritative pools and ExpectedTime (seconds for personal).
    /// NOT DERIVED: no default schedule, wait estimate or open pool.
    pub pools: BTreeMap<Pool, i32>,
    pub happy_time: ZN2C_ResHappyTimeCheck,
    /// TGOnlinePersonalGame.OnlineRequest_GetPersonalMatchTopList.
    /// NOT DERIVED: only supplied standings, never synthesize ranks.
    pub tops: ZN2C_ResPersonalMatchTops,
    waiting: HashMap<u32, Pool>,
    running: HashMap<u32, Running>,
    vs: vs::Directory,
}

#[derive(Clone, Copy)]
struct Running {
    pool: Option<Pool>,
    single: bool,
}

impl MatchModes {
    // TGOnlineFriendData.FriendStateType. No separate bounty/VS state.
    pub(crate) fn friend_state(&self, uin: u32) -> Option<i16> {
        use af_proto::friend::state;
        Some(match self.running.get(&uin)?.pool {
            Some(Pool::Personal(_)) => state::IN_PERSONAL,
            Some(Pool::Happy(_)) => state::IN_HAPPY,
            _ => state::IN_GAME,
        })
    }

    pub(crate) fn single_busy(&self) -> bool {
        self.running.values().any(|r| r.single)
    }

    pub(crate) fn finish_player(&mut self, uin: u32) {
        if self.running.remove(&uin).is_some_and(|r| r.pool.is_none()) {
            self.vs.retire_player(uin);
        }
    }

    fn cancel(&mut self, uin: u32, accepts: impl FnOnce(Pool) -> bool) -> bool {
        if self.waiting.get(&uin).copied().is_some_and(accepts) {
            self.waiting.remove(&uin);
            true
        } else {
            false
        }
    }

    // GfxMovie_TechnicalMatch.GetPlayerCountByModel distinguishes type, mode,
    // cost and InMatchCount. Only solo pools appear here (BT_ is separate).
    fn bounty_counts(&self) -> ZN2C_ResBountyMatchPlayerCount {
        let match_player_count_info: Vec<_> = self
            .pools
            .keys()
            .filter_map(|&pool| {
                let Pool::Bounty(mode) = pool else { return None };
                Some(BountyMatchPlayerCountInfo {
                    bounty_match_type: PERSONALBOUNTYMATCH,
                    bounty_match_mode: mode,
                    charge_tp: 0,
                    matching_count: self.waiting.values().filter(|&&p| p == pool).count() as i32,
                    in_match_count: self.running.values().filter(|r| r.pool == Some(pool)).count() as i32,
                })
            })
            .take(MAX_BOUNTYMATCH_POOL_COUNT as usize)
            .collect(); // PH MAX_BOUNTYMATCH_POOL_COUNT
        ZN2C_ResBountyMatchPlayerCount {
            result: BOUNTYMATCH_ERR_SUCC,
            cnt: match_player_count_info.len() as u8,
            match_player_count_info,
        }
    }
}

impl ZoneService {
    fn busy(&self, uin: u32) -> bool {
        self.rooms.room_of(uin).is_some()
            || self.matchmodes.running.contains_key(&uin)
            || self.matchmodes.waiting.contains_key(&uin)
            || self.matchmodes.vs.joined(uin)
    }

    // F120 0x153c74c and E001 0x15a25f3 ping BOTH addresses for each bus.
    // INFERRED: advertise the configured IPv4 twice for a single endpoint.
    // Domains have no literal IP to advertise. F120 uses the session UIN.
    // NOT DERIVED: no bus routing or latency estimate. Leave both fields zero.
    fn regions(&self) -> Vec<PLMatchDsRegionInfo> {
        self.ds_info()
            .filter(|ds| ds.ip != 0)
            .map(|ds| PLMatchDsRegionInfo {
                ds_ip1: ds.ip,
                ds_ip2: ds.ip,
                ..Default::default()
            })
            .into_iter()
            .collect()
    }

    // 0x1539d8d..0x1539db6, TGOnlineLocalPersonalGameData.GetProhibitSecondsOfPersonalMatch
    // and GfxMovie_SinglePersonalMatch.SetDisabledMatch. INFERRED: enforce
    // the supplied snapshot on F101. No penalty duration or daily reset inferred.
    fn personal_prohibited(&self, uin: u32) -> Result<bool> {
        let r = self.store.player_record::<ZN2C_ResPLMatchDropOutRecord>(uin)?;
        let duration = i64::from(r.prohibit_end_time) - i64::from(r.prohibit_start_time);
        Ok(duration > 0 && duration > i64::from(r.prohibit_passed_time))
    }

    pub(crate) fn handle_matchmodes(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let uin = c.uin;
        let body = &req.frame.body;
        let frame = match req.frame.cmd {
            // TGOnlinePersonalGame.OnlineRequest_PMMatchDSList 0x1531e2f.
            // GfxMovie_SinglePersonalMatch passes the owner's UIN, never a lookup target.
            C2ZN_ReqPLMatchDsList::CMD => {
                let _: C2ZN_ReqPLMatchDsList = decode(body)?;
                let ds_list = self.regions();
                ZN2C_ResPLMatchDsList {
                    uin: uin.into(),
                    cnt: ds_list.len() as u8,
                    ds_list,
                }
                .frame()?
            }
            // NotifyServerEnterSingleMatch 0x152c4a4 (F10A), no response.
            C2ZN_NtfEnterPersonalMatchPage::CMD => {
                let _: C2ZN_NtfEnterPersonalMatchPage = decode(body)?;
                return Ok(vec![]);
            }
            // GetPersonalMatchTopList 0x152c3b4 -> 0x1545b66 loops RecordCount.
            C2ZN_ReqPersonalMatchTops::CMD => {
                let _: C2ZN_ReqPersonalMatchTops = decode(body)?;
                self.matchmodes.tops.frame()?
            }
            // GetProhibitPMMatchInfo 0x152c6c7 -> 0x1539d70. NOT DERIVED:
            // no penalty calculation. Serve the stored F122 or zero fields.
            C2ZN_ReqPLMatchDropOutRecord::CMD => {
                let _: C2ZN_ReqPLMatchDropOutRecord = decode(body)?;
                self.store.player_record::<ZN2C_ResPLMatchDropOutRecord>(uin)?.frame()?
            }
            // 0x15367da -> 0x1537060, GfxMovie_SinglePersonalMatch.OnResReadyPersonalMatch.
            // The movie starts its own timeout. INFERRED: unavailable without an
            // explicit pool/DS, busy across modes. Ping and record policy NOT DERIVED.
            C2ZN_ReqEnterPersonalMatch::CMD => {
                let r: C2ZN_ReqEnterPersonalMatch = decode(body)?;
                let pool = Pool::Personal(r.match_mode);
                let mut reply = ZN2C_ResEnterPersonalMatch::default();
                reply.result = if matches!(self.matchmodes.waiting.get(&uin), Some(Pool::Personal(_))) {
                    STAT_ERR_FAIL_ALREADYJOIN
                } else if self.busy(uin) {
                    STAT_ERR_FAIL_BUSY
                } else if self.personal_prohibited(uin)? {
                    STAT_ERR_FAIL_PROHIBIT
                } else if let Some(&eta) = self.matchmodes.pools.get(&pool)
                    && self.ds_info().is_some()
                {
                    self.matchmodes.waiting.insert(uin, pool);
                    reply.expect_time = eta;
                    STAT_ERR_SUCC
                } else {
                    STAT_ERR_FAIL_UNAVAILABLE
                };
                reply.frame()?
            }
            // 0x153c3a2 -> 0x15370d0. ReqQuitPersonalMatch sends both manual
            // and timer cancellation. INFERRED: missing entry = NOTEXIST.
            C2ZN_ReqQuitPersonalMatch::CMD => {
                let _: C2ZN_ReqQuitPersonalMatch = decode(body)?;
                let removed = self.matchmodes.cancel(uin, |p| matches!(p, Pool::Personal(_)));
                ZN2C_ResQuitPersonalMatch {
                    result: if removed { STAT_ERR_SUCC } else { STAT_ERR_FAIL_NOTEXIST },
                }
                .frame()?
            }
            // TGOnlineTechnicalGame.OnlineRequest_TMMatchDSList 0x158efd4.
            // 0x15c4eac reads count. INFERRED: success even for an empty list.
            C2ZN_ReqBountyMatchDsList::CMD => {
                let _: C2ZN_ReqBountyMatchDsList = decode(body)?;
                let ds_list = self.regions();
                ZN2C_ResBountyMatchDsList {
                    result: BOUNTYMATCH_ERR_SUCC,
                    cnt: ds_list.len() as u8,
                    ds_list,
                }
                .frame()?
            }
            // 0x1599071 -> 0x1599a40 (0x2106 triggers E000 again).
            // GfxMovie_TechnicalMatch.OnContinueGame/OnResMatchGame/AllMatchFailedTips.
            // INFERRED: echo selection and reject an unconfigured price or type.
            C2ZN_ReqEnterBountyMatchPool::CMD => {
                let r: C2ZN_ReqEnterBountyMatchPool = decode(body)?;
                let pool = Pool::Bounty(r.bounty_match_mode);
                let result = if self.ds_info().is_none() {
                    BOUNTYMATCH_ERR_UNAVAILABLE_MATCHSERVER
                } else if r.bounty_match_type != PERSONALBOUNTYMATCH || r.charge_tp != 0 || !self.matchmodes.pools.contains_key(&pool)
                {
                    BOUNTYMATCH_ERR_INVALID_MATCHPOOL
                } else if self.busy(uin) {
                    BOUNTYMATCH_ERR_DUPLICATE_MATCHPLAYER
                } else {
                    self.matchmodes.waiting.insert(uin, pool);
                    BOUNTYMATCH_ERR_SUCC
                };
                ZN2C_ResEnterBountyMatchPool {
                    result,
                    bounty_match_type: r.bounty_match_type,
                    bounty_match_mode: r.bounty_match_mode,
                    charge_tp: r.charge_tp,
                }
                .frame()?
            }
            // RequestCancelMatchGame 0x158f0c4 reuses the last type/mode.
            // 0x1599b98 reads Result. INFERRED: echo the reason and require that pool.
            C2ZN_ReqQuitBountyMatchPool::CMD => {
                let r: C2ZN_ReqQuitBountyMatchPool = decode(body)?;
                let removed = r.bounty_match_type == PERSONALBOUNTYMATCH
                    && self.matchmodes.cancel(uin, |p| p == Pool::Bounty(r.bounty_match_mode));
                ZN2C_ResQuitBountyMatchPool {
                    result: if removed {
                        BOUNTYMATCH_ERR_SUCC
                    } else {
                        BOUNTYMATCH_ERR_NOTEXIST_MATCHPLAYER
                    },
                    bounty_match_type: r.bounty_match_type,
                    bounty_match_mode: r.bounty_match_mode,
                    reason: r.reason,
                }
                .frame()?
            }
            // RequestGetPlayerCount 0x158f1d4 -> 0x159c043, OnUpdateUIShow.
            C2ZN_ReqBountyMatchPlayerCount::CMD => {
                let _: C2ZN_ReqBountyMatchPlayerCount = decode(body)?;
                self.matchmodes.bounty_counts().frame()?
            }
            // TGOnlineHappyMatch.OnlineRequest_NtfEnterHappyMatchMode 0x15076d3.
            // NOT DERIVED: Add500Flag/OnNtfUpdatePlayerProperty show a recharge,
            // but no entitlement or daily limit. A UI open cannot award points.
            C2ZN_NotifyEnterHappyMatchMode::CMD => {
                let _: C2ZN_NotifyEnterHappyMatchMode = decode(body)?;
                return Ok(vec![]);
            }
            // GfxMovie_HappyMatch.OnPing 0x1507593 -> 0x150fc89 (up to 16).
            C2ZN_ReqHappyDsListMatch::CMD => {
                let _: C2ZN_ReqHappyDsListMatch = decode(body)?;
                let pairs: Vec<_> = self
                    .regions()
                    .into_iter()
                    .map(|r| DsIpAndMatchPair {
                        ds_ip: r.ds_ip1,
                        match_bus_ip: r.match_bus_ip,
                        delay: 0,
                    })
                    .collect();
                ZN2C_ResHappyDsListMatch {
                    pair_count: pairs.len() as u32,
                    ds_ip_and_match_pair: pairs,
                }
                .frame()?
            }
            // 0x1507773 -> 0x15046c0. TGHappyMatchController.OnResCheckHappyMatchTime
            // consumes seconds since midnight. NOT DERIVED: closed unless supplied.
            C2ZN_ReqHappyTimeCheck::CMD => {
                let _: C2ZN_ReqHappyTimeCheck = decode(body)?;
                self.matchmodes.happy_time.frame()?
            }
            // 0x150af8e -> 0x1504630, GfxMovie_HappyMatch.OnBeginMatch/OnResBeginMatch.
            // TGHappyMatchController.CheckHappyPoint uses 1, but the PH macro and
            // failure text say 500. NOT DERIVED: positive-balance fee, no debit.
            C2ZN_ReqEnterHappyMatch::CMD => {
                let r: C2ZN_ReqEnterHappyMatch = decode(body)?;
                let pool = Pool::Happy(r.player_select_mode);
                let result_code = if self.matchmodes.happy_time.is_in_open_time != 1 {
                    HAPPYMATCH_ERR_NOT_IN_HAPPY_OPEN_TIME
                } else if self.store.happy_points(uin)? < 1 {
                    HAPPYMATCH_ERR_HAVE_CANT_PAY_HAPPY_POINT
                } else if matches!(self.matchmodes.waiting.get(&uin), Some(Pool::Happy(_))) {
                    HAPPYMATCH_ERR_HAVE_INHAPPYMATCH
                } else if self.busy(uin) || !self.matchmodes.pools.contains_key(&pool) || self.ds_info().is_none() {
                    HAPPYMATCH_ERR_INTERNAL_ERR
                } else {
                    self.matchmodes.waiting.insert(uin, pool);
                    HAPPYMATCH_SUCESS
                };
                ZN2C_ResEnterHappyMatch { result_code }.frame()?
            }
            // 0x1507633 -> 0x15046f0, GfxMovie_HappyMatch.OnResCancelMatch.
            C2ZN_ReqLeaveHappyMatch::CMD => {
                let _: C2ZN_ReqLeaveHappyMatch = decode(body)?;
                let removed = self.matchmodes.cancel(uin, |p| matches!(p, Pool::Happy(_)));
                ZN2C_ResLeaveHappyMatch {
                    result_code: if removed {
                        HAPPYMATCH_SUCESS
                    } else {
                        HAPPYMATCH_ERR_NOT_IN_INHAPPYMATCH
                    },
                }
                .frame()?
            }
            // 0x150b40c -> 0x150fae0. StartUpdateMatchingPlayerNum counts self.
            // INFERRED: count only the session's selected pool, never another UIN.
            C2ZN_ReqCurrentPoolPLayerCount::CMD => {
                let _: C2ZN_ReqCurrentPoolPLayerCount = decode(body)?;
                let (result_code, count) = match self.matchmodes.waiting.get(&uin) {
                    Some(pool @ Pool::Happy(_)) => (
                        HAPPYMATCH_SUCESS,
                        self.matchmodes.waiting.values().filter(|p| *p == pool).count() as i32,
                    ),
                    _ => (HAPPYMATCH_ERR_NOT_IN_INHAPPYMATCH, 0),
                };
                ZN2C_ResCurrentPoolPLayerCount {
                    result_code,
                    uin: uin.into(),
                    count,
                }
                .frame()?
            }
            C2ZN_HappyMatchReqHappyPointExpChange::CMD => {
                let r: C2ZN_HappyMatchReqHappyPointExpChange = decode(body)?;
                return self.exchange_happy(c, r.happy_point_to_exchange);
            }
            // NOT DERIVED: 0x155ccf6 skips these selectors. TGOnlineTeamGame
            // actually sends CT_ (0x1565ee1/0x1568d75/0x156a071), not F1xx.
            // Decode legacy bodies only. Never treat a clan as a match group.
            C2ZN_ReqEnterClanMatchPage::CMD => return silent::<C2ZN_ReqEnterClanMatchPage>(body),
            C2ZN_ReqInviteClanGroupMatch::CMD => return silent::<C2ZN_ReqInviteClanGroupMatch>(body),
            C2ZN_ResInviteClanGroupMatch::CMD => return silent::<C2ZN_ResInviteClanGroupMatch>(body),
            C2ZN_ReqClanMatchSetReady::CMD => return silent::<C2ZN_ReqClanMatchSetReady>(body),
            C2ZN_ReqClanMatchSetUnready::CMD => return silent::<C2ZN_ReqClanMatchSetUnready>(body),
            C2ZN_ReqStartClanMatch::CMD => return silent::<C2ZN_ReqStartClanMatch>(body),
            C2ZN_ReqQuitClanMatchPage::CMD => return silent::<C2ZN_ReqQuitClanMatchPage>(body),
            C2ZN_ReqQuitClanMatch::CMD => return silent::<C2ZN_ReqQuitClanMatch>(body),
            _ => return self.handle_vs(uin, req),
        };
        Ok(vec![frame])
    }

    // 0x1507813 -> 0x150fb90. GfxMovie_HappyMatch.OnResExchangeExperience
    // distinguishes success, insufficient and generic failure. INFERRED:
    // invalid tier/overflow = internal error, then on success publish A00A
    // after 1491 with reason 53 (OnNtfUpdatePlayerProperty refreshes balances).
    fn exchange_happy(&mut self, c: &mut Client, amount: u32) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let reply = |result_code| {
            ZN2C_HappyMatchResHappyPointExpChange {
                result_code,
                uin: c.uin.into(),
            }
            .frame()
        };
        match self.store.exchange_happy_points(c.uin, amount) {
            Ok(Some((happy_point, experience))) => {
                c.session.as_mut().expect("session").state.experience = experience;
                Ok(vec![
                    reply(HAPPYMATCH_SUCESS)?,
                    NtfUpdatePlayerProperty {
                        update_flag: EUpdatePropertyFlag_EXP | EUpdatePropertyFlag_HAPPYPOINT,
                        reason: EUpdatePropertyType_CHANGE_HAPPYPOINT as u16,
                        happy_point,
                        experience,
                        ..Default::default()
                    }
                    .frame()?,
                ])
            }
            Ok(None) => Ok(vec![reply(HAPPYMATCH_ERR_HAVE_NO_ENOUGH_HAPPYPOINT)?]),
            Err(_) => Ok(vec![reply(HAPPYMATCH_ERR_INTERNAL_ERR)?]),
        }
    }

    /// Called only by the server with a complete allocation. The PH client
    /// supplies a selection, never the actual map, camps or loading aliases.
    pub fn start_queued_match(&mut self, pool: Pool, allocation: &Allocation) -> Result<bool> {
        if !self.matchmodes.pools.contains_key(&pool)
            || allocation
                .room
                .members
                .iter()
                .any(|m| self.matchmodes.waiting.get(&m.uin) != Some(&pool) || !allocation.room.is_fighter(m.seat))
        {
            return Ok(false);
        }
        self.start_allocated(Some(pool), allocation)
    }

    // TGOnlineMultiGameRoom.OnNtfStartOnlineMatch/OnStartOnlineMatch.
    // INFERRED: issue one F107 per participant after ticket acceptance,
    // using the same fighter camps as room tickets. A117, failed A11C and
    // disconnect release participation. No gameplay result is implied.
    // TGame 0x15456bd tests MATCH_ERR_SUCC, 0x15457ed reads map, mode,
    // submode and DSKey, 0x154585b consumes the loading roster. At 0x15458df
    // types 3/4 use nicknames, the others use aliases. Both come from the allocator.
    fn start_allocated(&mut self, pool: Option<Pool>, allocation: &Allocation) -> Result<bool> {
        let room = &allocation.room;
        let (kind, max) = match pool {
            Some(Pool::Personal(_)) => (ONLINEMATCH_TYPE_PERSON, MAX_PLMATCH_PLAYER_COUNT),
            Some(Pool::Bounty(_)) => (ONLINEMATCH_TYPE_BOUNTY, MAX_BOUNTYMATCH_PLAYER_COUNT),
            Some(Pool::Happy(_)) => (ONLINEMATCH_TYPE_HAPPY, MAX_HAPPYMATCH_PLAYER_COUNT),
            None => (ONLINEMATCH_TYPE_ONLINE, MAX_ONLINEMATCH_PLAYER_COUNT),
        };
        let Some(ds) = self.ds_info() else { return Ok(false) };
        let mut seen = HashSet::new();
        let mut seats = HashSet::new();
        let uins: Vec<_> = room.members.iter().map(|m| m.uin).collect();
        if uins.is_empty()
            || uins.len() > max as usize
            || allocation.loading.len() != uins.len()
            || room.playing
            || room.tickets.is_some()
            || room.fighter_capacity == 0
            || room.fighter_capacity > 32
            || room.members.iter().any(|m| {
                !seen.insert(m.uin)
                    || !seats.insert(m.seat)
                    || !(0..32).contains(&m.seat)
                    || !self.online.contains(&m.uin)
                    || self.rooms.room_of(m.uin).is_some()
                    || self.matchmodes.running.contains_key(&m.uin)
                    || !allocation.loading.iter().any(|p| {
                        p.uin == u64::from(m.uin)
                            && (!room.is_fighter(m.seat) || p.camp == u8::from(room.camp_seats(1).contains(&m.seat)))
                    })
            })
        {
            return Ok(false);
        }

        let mut start = ZN2C_NtfStartOnlineMatch {
            result: MATCH_ERR_SUCC as u16,
            mode_id: room.settings.mode_id,
            sub_mode_id: room.settings.sub_mode_id,
            room_id: room.id,
            map_id: room.settings.map_id,
            ds_info: ds.clone(),
            online_match_type: kind,
            count: uins.len() as u32,
            members: allocation.loading.clone(),
        };
        // Preflight all variable fields before a ticket server sees this match.
        start.frame()?;
        let mut tickets = None;
        let Some(infos) = self.assign_ds(room, &uins, true, &ds, &mut tickets) else {
            return Ok(false);
        };
        let single = tickets.is_some_and(|t| t.port.is_none());
        for (uin, info) in infos {
            start.ds_info = info;
            self.rooms.push(uin, start.frame()?);
            self.matchmodes.waiting.remove(&uin);
            self.matchmodes.running.insert(uin, Running { pool, single });
        }
        Ok(true)
    }

    pub(crate) fn leave_matchmodes(&mut self, uin: u32) {
        self.matchmodes.waiting.remove(&uin);
        self.leave_vs(uin);
        self.matchmodes.finish_player(uin);
        // A reconnect must not inherit an old DS key or VS update.
        let mut frames = self.rooms.take_outbox(uin);
        frames.retain(|f| {
            !matches!(
                f.cmd,
                ZN2C_NtfStartOnlineMatch::CMD
                    | ZN2C_NotifyPlayerJoinInVSRoom::CMD
                    | ZN2C_NotifyPlayerExitVSRoom::CMD
                    | ZN2C_NotifyPlayerStat::CMD
            )
        });
        for f in frames {
            self.rooms.push(uin, f);
        }
    }
}

/// Supplied by trusted server code only. Never inserted into the A100 directory.
#[derive(Clone)]
pub struct Allocation {
    pub room: Room,
    pub loading: Vec<PersonMatch_LodingMember>,
}

fn silent<M: Message>(body: &[u8]) -> Result<Vec<AppFrame>> {
    let _: M = decode(body)?;
    Ok(vec![])
}
