//! TGOnlineMatchData and TGOnlineMatchController. NOT DERIVED: tournament
//! creation, applications and role assignment. Require a trusted roster.
//! INFERRED: scope by bus and room, notify joined peers of presence and
//! ready changes. A judge may moderate before start. Kick/close exits
//! include the departing players. Errors use PH ONLINEMATCH_ERR_* names.
//! NOT DERIVED: no live rule-refresh receiver, no winner authority.

use super::*;
use af_proto::TdrStruct;

const IN_ROOM: u64 = EM_ONLINE_MATCH_PLAYER_INROOM_FLAG as u64;
const ONLINE: u64 = EM_ONLINE_MATCH_PLAYER_ONLINE_FLAG as u64;
const READY: u64 = EM_ONLINE_MATCH_PLAYER_READY_FLAG as u64;

#[derive(Default)]
pub(super) struct Directory {
    rooms: BTreeMap<(i32, u64), Fixture>,
}

struct Fixture {
    event: OnlineMatchInfo,
    summary: OnlineMatchListVSInfo,
    detail: OnlineMatchDetailVSInfo,
    allocation: Allocation,
    started: bool,
}

fn members(d: &OnlineMatchDetailVSInfo) -> impl Iterator<Item = &OnlineMatchPlayerInfo> {
    d.team1
        .player_l_ist
        .iter()
        .chain(&d.team2.player_l_ist)
        .chain([&d.umpire_info, &d.directer_info])
        .chain(&d.ob_player_l_ist)
        .filter(|p| p.uin != 0)
}

impl Fixture {
    fn player(&mut self, uin: u32) -> Option<&mut OnlineMatchPlayerInfo> {
        let d = &mut self.detail;
        d.team1
            .player_l_ist
            .iter_mut()
            .chain(&mut d.team2.player_l_ist)
            .chain([&mut d.umpire_info, &mut d.directer_info])
            .chain(&mut d.ob_player_l_ist)
            .find(|p| p.uin == u64::from(uin))
    }

    fn peers(&self, except: u32) -> Vec<u32> {
        members(&self.detail)
            .filter(|p| p.state_flage & IN_ROOM != 0 && p.uin != u64::from(except))
            .filter_map(|p| u32::try_from(p.uin).ok())
            .collect()
    }

    // TGOnlineMatch.RequestStartMatch, ONLINEMATCH_ERR_JUST_UMPIRE_CAN_START,
    // ONE_TEAM_NO_PLAYER and NOT_ALL_READY. INFERRED: every assigned fighter
    // must be ready and every ticket recipient present.
    fn can_start(&self, uin: u32) -> i32 {
        let d = &self.detail;
        if d.umpire_info.uin != u64::from(uin) {
            return ONLINEMATCH_ERR_JUST_UMPIRE_CAN_START;
        }
        if self.started {
            return ONLINEMATCH_ERR_CURRENT_STAT_NOT_COMPARE;
        }
        if d.team1.player_count == 0 || d.team2.player_count == 0 {
            return ONLINEMATCH_ERR_ONE_TEAM_NO_PLAYER;
        }
        if d.team1
            .player_l_ist
            .iter()
            .chain(&d.team2.player_l_ist)
            .any(|p| p.state_flage & READY == 0)
            || members(d).any(|p| p.state_flage & IN_ROOM == 0)
        {
            return ONLINEMATCH_ERR_NOT_ALL_READY;
        }
        ONLINEMATCH_SUCESS
    }
}

impl Directory {
    // INFERRED: a finished one-shot fixture leaves the directory once
    // its last player has left. It must not prevent later applications.
    pub(super) fn retire_player(&mut self, uin: u32) {
        let Some(key) = self.key(uin) else { return };
        if let Some(v) = self.rooms.get_mut(&key).filter(|v| v.started) {
            v.player(uin).expect("joined").state_flage &= !(IN_ROOM | ONLINE | READY);
            if v.peers(uin).is_empty() {
                self.rooms.remove(&key);
            }
        }
    }

    // TGOnlineMatchData.ONLINE_MATCH_PLAYER_STATE_FLAG_JUDGE. INFERRED:
    // accept pre-start moderation only by the roster's designated judge.
    // No client field can grant that role or direct the command to another bus.
    fn umpire(&self, uin: u32, bus: i32, id: u64) -> Option<(i32, u64)> {
        let key = self.key(uin)?;
        let v = &self.rooms[&key];
        (key.0 == bus
            && (id == 0 || key.1 == id)
            && !v.started
            && v.detail.umpire_info.uin == u64::from(uin)
            && v.detail.umpire_info.state_flage & EM_ONLINE_MATCH_PLAYER_UMPIRE_FLAG as u64 != 0)
            .then_some(key)
    }

    pub(super) fn joined(&self, uin: u32) -> bool {
        self.key(uin).is_some()
    }
    fn key(&self, uin: u32) -> Option<(i32, u64)> {
        self.rooms
            .iter()
            .find(|(_, v)| members(&v.detail).any(|p| p.uin == u64::from(uin) && p.state_flage & IN_ROOM != 0))
            .map(|(&k, _)| k)
    }
}

impl MatchModes {
    /// Publish a scheduled room. Accept only representable, internally consistent
    /// snapshots. Neither a join request nor a ready flag grants a role.
    pub fn publish_vs(
        &mut self,
        event: OnlineMatchInfo,
        summary: OnlineMatchListVSInfo,
        detail: OnlineMatchDetailVSInfo,
        allocation: Allocation,
    ) -> Result<bool> {
        let key = (event.online_match_bus_ip, detail.vs_room_id);
        let mut roster = HashSet::new();
        let room = &allocation.room;
        if self.vs.rooms.contains_key(&key)
            || self.vs.rooms.len() >= 1024
            || summary.vs_room_id != key.1
            || (detail.umpire_info.uin != 0 && detail.umpire_info.state_flage & EM_ONLINE_MATCH_PLAYER_UMPIRE_FLAG as u64 == 0)
            || room.id != key.1
            || self
                .vs
                .rooms
                .values()
                .any(|f| f.event.match_uid == event.match_uid && f.event != event)
            || detail.team1.team_uid != summary.team_uid1
            || detail.team2.team_uid != summary.team_uid2
            || !detail
                .vs_room_settings_list
                .iter()
                .any(|r| r.map_rule_id == detail.current_map_rule_id && r.map_rule_setting == room.settings)
            || members(&detail).any(|p| {
                !roster.insert(p.uin)
                    || p.state_flage & (IN_ROOM | READY) != 0
                    || !room.members.iter().any(|m| u64::from(m.uin) == p.uin)
            })
            || roster.len() != room.members.len()
            || detail
                .team1
                .player_l_ist
                .iter()
                .chain(&detail.team2.player_l_ist)
                .any(|p| !room.members.iter().any(|m| u64::from(m.uin) == p.uin && room.is_fighter(m.seat)))
        {
            return Ok(false);
        }
        // Generated refer counts must preserve the entire snapshot.
        if OnlineMatchDetailVSInfo::from_bytes(&detail.to_bytes()?)? != detail {
            return Ok(false);
        }
        event.to_bytes()?;
        summary.to_bytes()?;
        self.vs.rooms.insert(
            key,
            Fixture {
                event,
                summary,
                detail,
                allocation,
                started: false,
            },
        );
        Ok(true)
    }
}

impl ZoneService {
    fn vs_peers(&mut self, recipients: &[u32], frame: AppFrame) {
        for &peer in recipients {
            self.rooms.push(peer, frame.clone());
        }
    }

    // 0x151a560 checks result and current room, then looks up the exiting UIN.
    // INFERRED: disconnect clears the same transient bits as a self exit.
    pub(super) fn leave_vs(&mut self, uin: u32) {
        let Some(key) = self.matchmodes.vs.key(uin) else { return };
        let v = self.matchmodes.vs.rooms.get_mut(&key).expect("joined VS");
        v.player(uin).expect("joined player").state_flage &= !(IN_ROOM | ONLINE | READY);
        let peers = v.peers(uin);
        if peers.is_empty() && v.started {
            self.matchmodes.vs.rooms.remove(&key);
        }
        let notice = ZN2C_NotifyPlayerExitVSRoom {
            result_code: ONLINEMATCH_SUCESS,
            vs_room_id: key.1,
            uin: uin.into(),
            reason: EM_ONLINE_MATCH_REASON_SELF_LEAVE,
        };
        self.vs_peers(&peers, notice.frame().expect("fixed fields"));
    }

    pub(super) fn handle_vs(&mut self, uin: u32, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let body = &req.frame.body;
        let reply = match req.frame.cmd {
            // RequestMatchList 0x1507bdc sends zero. 0x151ff11 and
            // TGOnlineMatchController.OnDataChanged_MatchList consume count + entries.
            C2ZN_ReqGetOnlineMatch::CMD => {
                let _: C2ZN_ReqGetOnlineMatch = decode(body)?;
                let mut seen = HashSet::new();
                let online_matchs: Vec<_> = self
                    .matchmodes
                    .vs
                    .rooms
                    .values()
                    .filter(|v| !v.started && seen.insert(v.event.match_uid))
                    .map(|v| v.event.clone())
                    .collect();
                ZN2C_ResGetOnlineMatch {
                    result_code: ONLINEMATCH_SUCESS,
                    count: online_matchs.len() as i32,
                    online_matchs,
                }
                .frame()?
            }
            // RefreshRoomList 0x1507c7d -> 0x15200b4. INFERRED: echo BusIP.
            C2ZN_ReqGetVSList::CMD => {
                let r: C2ZN_ReqGetVSList = decode(body)?;
                let online_match_vs_list: Vec<_> = self
                    .matchmodes
                    .vs
                    .rooms
                    .values()
                    .filter(|v| !v.started && v.event.match_uid == r.match_uid && v.event.online_match_bus_ip == r.online_match_bus_ip)
                    .map(|v| v.summary.clone())
                    .collect();
                ZN2C_ResGetVSList {
                    result_code: if online_match_vs_list.is_empty() {
                        ONLINEMATCH_ERR_MATCH_ID_NOT_EXIT
                    } else {
                        ONLINEMATCH_SUCESS
                    },
                    online_match_bus_ip: r.online_match_bus_ip,
                    count: online_match_vs_list.len() as i32,
                    online_match_vs_list,
                }
                .frame()?
            }
            // RequestJoinRoom 0x1507d2d -> 0x152780a. 0x1512d68 checks
            // room/result before applying the peer's OnlineMatchPlayerInfo.
            C2ZN_ReqPlayerJoinInVSRoom::CMD => {
                let r: C2ZN_ReqPlayerJoinInVSRoom = decode(body)?;
                let key = (r.online_match_bus_ip, r.vs_room_id);
                let mut reply = ZN2C_ResPlayerJoinInVSRoom::default();
                reply.result_code = if self.busy(uin) {
                    ONLINEMATCH_PLAYER_HAVE_IN_ONE_ROOM
                } else if let Some(v) = self.matchmodes.vs.rooms.get_mut(&key) {
                    if v.started {
                        ONLINEMATCH_ERR_CURRENT_STAT_NOT_COMPARE
                    } else if let Some(p) = v.player(uin).filter(|p| {
                        // GfxMovie_OnlineMatch.OnEnterMatchRoom, TGOnlineMatchController
                        // displays judges among observers. A player cannot request elevation.
                        let judge = p.state_flage & EM_ONLINE_MATCH_PLAYER_UMPIRE_FLAG as u64 != 0;
                        let observer = p.state_flage & EM_ONLINE_MATCH_PLAYER_OB_FLAG as u64 != 0;
                        r.is_ob_server <= 1 && (judge || r.is_ob_server == u8::from(observer))
                    }) {
                        p.state_flage |= IN_ROOM | ONLINE;
                        let notice = ZN2C_NotifyPlayerJoinInVSRoom {
                            vs_room_id: key.1,
                            result_code: ONLINEMATCH_SUCESS,
                            add_in_player_info: p.clone(),
                        };
                        reply.vs_room_detail_info = v.detail.clone();
                        let peers = v.peers(uin);
                        self.vs_peers(&peers, notice.frame()?);
                        ONLINEMATCH_SUCESS
                    } else {
                        ONLINEMATCH_ERR_NOT_APPLY
                    }
                } else {
                    ONLINEMATCH_ERR_VS_ROOM_NOT_EXIT
                };
                reply.frame()?
            }
            // TGOnlineMatchController.QuitRoom 0x1507ded -> 0x151248f.
            C2ZN_ReqPlayerExitVSRoom::CMD => {
                let r: C2ZN_ReqPlayerExitVSRoom = decode(body)?;
                let result_code = if self.matchmodes.vs.key(uin) == Some((r.online_match_bus_ip, r.vs_room_id)) {
                    self.leave_vs(uin);
                    ONLINEMATCH_SUCESS
                } else {
                    ONLINEMATCH_ERR_NOT_IN_TO_EXIT_ROOM
                };
                ZN2C_ResPlayerExitVSRoom {
                    result_code,
                    vs_room_id: r.vs_room_id,
                }
                .frame()?
            }
            // SwitchReadyState sends 0/1 at 0x1507e9d. 0x151254d uses
            // ResFlag, 0x15126b8 and OnDataChanged_CurrentRoomPlayerList use bit 4.
            C2ZN_ReqSetReadyStatInVSRoom::CMD => {
                let r: C2ZN_ReqSetReadyStatInVSRoom = decode(body)?;
                let key = (r.online_match_bus_ip, r.vs_room_id);
                let result_code = if self.matchmodes.vs.key(uin) != Some(key) {
                    ONLINEMATCH_ERR_NOT_IN_ROOM
                } else {
                    let v = self.matchmodes.vs.rooms.get_mut(&key).expect("joined VS");
                    if v.detail.umpire_info.uin == u64::from(uin) {
                        ONLINEMATCH_ERR_UMPIRE_NOT_NEED_SET_READY
                    } else if v.started || !matches!(i32::from(r.set_flag), EM_ONLINE_MATCH_SET_READY | EM_ONLINE_MATCH_SET_UNREADY) {
                        ONLINEMATCH_ERR_CURRENT_STAT_NOT_COMPARE
                    } else {
                        let p = v.player(uin).expect("joined player");
                        p.state_flage = (p.state_flage & !READY) | (READY * u64::from(r.set_flag));
                        let notice = ZN2C_NotifyPlayerStat {
                            vs_room_id: key.1,
                            result_code: ONLINEMATCH_SUCESS,
                            to_update_online_match_player_info: p.clone(),
                        };
                        let peers = v.peers(uin);
                        self.vs_peers(&peers, notice.frame()?);
                        ONLINEMATCH_SUCESS
                    }
                };
                ZN2C_ResSetReadyStatInVSRoom {
                    vs_room_id: key.1,
                    res_flag: r.set_flag,
                    result_code,
                }
                .frame()?
            }
            // RequestStartMatch 0x1507f10 clears the body and writes BusIP
            // only. Resolve zero ID via current membership. 136E is consumed
            // without a callback (0x1528d40). INFERRED: 136E before F107.
            C2ZN_ReqStartOnlineMatch::CMD => {
                let r: C2ZN_ReqStartOnlineMatch = decode(body)?;
                let key = self
                    .matchmodes
                    .vs
                    .key(uin)
                    .filter(|k| k.0 == r.online_match_bus_ip && (r.vs_room_id == 0 || k.1 == r.vs_room_id));
                let mut result_code = ONLINEMATCH_ERR_NOT_IN_ROOM;
                if let Some(k) = key {
                    let v = &self.matchmodes.vs.rooms[&k];
                    result_code = v.can_start(uin);
                    if result_code == ONLINEMATCH_SUCESS {
                        let a = v.allocation.clone();
                        if self.start_allocated(None, &a)? {
                            self.matchmodes.vs.rooms.get_mut(&k).expect("joined VS").started = true;
                        } else {
                            result_code = ONLINEMATCH_ERR_INTERAL_ERR;
                        }
                    }
                }
                C2ZN_ResStartOnlineMatch {
                    vs_room_id: key.map_or(r.vs_room_id, |k| k.1),
                    result_code,
                }
                .frame()?
            }
            // RequestKick 0x15080b9 sends RoomID + UIN + BusIP. 0x151a560
            // consumes 1367 by UIN. INFERRED: include the target, remove
            // presence only. NOT DERIVED: ban duration or replacement player.
            C2ZN_ReqKickPlayerInVSRoom::CMD => {
                let r: C2ZN_ReqKickPlayerInVSRoom = decode(body)?;
                if let Some(k) = self.matchmodes.vs.umpire(uin, r.online_match_bus_ip, r.vs_room_id)
                    && let Ok(target) = u32::try_from(r.uin)
                    && target != uin
                    && self.matchmodes.vs.key(target) == Some(k)
                {
                    let v = self.matchmodes.vs.rooms.get_mut(&k).expect("joined VS");
                    let recipients = v.peers(0);
                    v.player(target).expect("joined target").state_flage &= !(ONLINE | IN_ROOM | READY);
                    self.vs_peers(
                        &recipients,
                        ZN2C_NotifyPlayerExitVSRoom {
                            result_code: ONLINEMATCH_SUCESS,
                            vs_room_id: k.1,
                            uin: r.uin,
                            reason: EM_ONLINE_MATCH_REASON_KICK,
                        }
                        .frame()?,
                    );
                }
                // 0x1528c84 has no 1370/1372 cases and stops at 1376.
                return Ok(vec![]);
            }
            // RequestCloseRoom 0x150b51f writes BusIP and the judge's text.
            // INFERRED: 1367 for each departing player to all joined clients.
            // NOT DERIVED: persistence of the close description.
            C2ZN_ReqCloseVSRoom::CMD => {
                let r: C2ZN_ReqCloseVSRoom = decode(body)?;
                if let Some(k) = self.matchmodes.vs.umpire(uin, r.online_match_bus_ip, r.vs_room_id) {
                    let v = self.matchmodes.vs.rooms.remove(&k).expect("joined VS");
                    let recipients = v.peers(0);
                    for &departing in &recipients {
                        self.vs_peers(
                            &recipients,
                            ZN2C_NotifyPlayerExitVSRoom {
                                result_code: ONLINEMATCH_SUCESS,
                                vs_room_id: k.1,
                                uin: departing.into(),
                                reason: EM_ONLINE_MATCH_REASON_CLOSE_ROOM,
                            }
                            .frame()?,
                        );
                    }
                }
                return Ok(vec![]);
            }
            // RequestChangeMap 0x1507ffd writes MapRuleID and bus. Use only
            // the assigned MapRuleInfoClient, as in OnDataChanged_CurrentRoomInfo.
            // NOT DERIVED: no PH receive case for 1378/1379. The new selection
            // appears on subsequent joins and in F107, no speculative push.
            C2ZN_ReqChangeMap::CMD => {
                let r: C2ZN_ReqChangeMap = decode(body)?;
                if let Some(k) = self.matchmodes.vs.umpire(uin, r.online_match_bus_ip, r.vs_room_id) {
                    let v = self.matchmodes.vs.rooms.get_mut(&k).expect("joined VS");
                    if let Some(rule) = v.detail.vs_room_settings_list.iter().find(|rule| rule.map_rule_id == r.map_rule_id) {
                        v.detail.current_map_rule_id = rule.map_rule_id;
                        v.allocation.room.settings = rule.map_rule_setting.clone();
                    }
                }
                return Ok(vec![]);
            }
            // NOT DERIVED: neither a 1380 sender nor a winner receiver
            // in TGOnlineMatch / 0x1528c84. No client-directed adjudication.
            C2ZN_ReqSetVSRoomWiner::CMD => return silent::<C2ZN_ReqSetVSRoomWiner>(body),
            other => return Err(ZoneError::Unhandled(other)),
        };
        Ok(vec![reply])
    }
}
