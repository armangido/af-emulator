//! PM/BT/CT submit competitive filters without a world map. Their F107
//! assignment must supply that separately. GT and A3A0 carry explicit map
//! lists. No invented random pool, QoS threshold, countdown or map fallback.

use super::*;
use af_proto::room::MatchSettings;

impl Party {
    // GfxMovie_MatchWaitMovie.OnResStopMatchPMTeam / OnNtfStopMatchPMTeam,
    // GfxMovie_TechnicalMatch.OnNtfTeamMatchStoped, GfxMovie_TeamMatch.OnNtfQuitEnterTeamMatch,
    // TGUI_ModeGuide.OnNotifyTeamMatchStoped. INFERRED: abort on roster loss.
    pub(super) fn cancel_search(&mut self, out: &mut Deliveries) -> Result<()> {
        if self.search.take().is_some() {
            self.notify(out, Some(self.leader()), self.kind.stopped()?);
        }
        Ok(())
    }
}

// TGUI_ModeGuide.GetMapIdByIndex / GetMapIdListByIndexList return the
// selected map or a list. Only a single explicit map is unambiguous.
fn single_map(maps: &[u32]) -> Option<i16> {
    let [id] = maps else { return None };
    i16::try_from(*id).ok().filter(|x| *x > 0)
}
// TGame.exe 0x151b136 / 0x1516d49 set MapId for a single map;
// 0x151b17a / 0x1516d91 substitute 0x5000 for a contained mode.
// NOT DERIVED: contained-mode resolution. Do not launch that selector as a mode.
// INFERRED: restrict direct assignments to positive IDs representable in A3A5.
fn valid_maps(settings: &MatchSettings, maps: &[u32]) -> bool {
    settings.mode_id > 0 && settings.mode_id != 0x5000 && !maps.is_empty() && maps.iter().all(|m| (1..=i16::MAX as u32).contains(m))
}

impl ZoneService {
    // TGModeGuideController.OnRequest_StartSingleMatch / OnRequest_StopSingleMatch,
    // TGUI_ModeGuide.OnMatchResult / OnStopMatchResult. TGame.exe
    // 0x1513560 (A3A1) and 0x15135c0 (A3A2) both invoke OnMatchResult
    // with bTeam=false. INFERRED: send only the paired response A3A2.
    // A3A4 uses 0x1513620. GT 0x1513820/0x15139a0 pass bTeam=true.
    pub(super) fn room_alloc(&mut self, who: Player, cmd: u16, body: &[u8], out: &mut Deliveries) -> Result<()> {
        let u = who.id;
        match cmd {
            C2ZN_ReqStartRoomAlloc::CMD => {
                let r: C2ZN_ReqStartRoomAlloc = wire::decode(body)?;
                let ok = r.player_uin == u64::from(u)
                    && valid_maps(&r.match_settings, &r.map_ids)
                    && self.available(u)
                    && self.teams.party_of(u).is_none()
                    && self.ds_info().is_some();
                let result = if ok { ROOMALLOC_ERR_SUCC } else { ROOMALLOC_ERR_FAIL };
                out.push((u, ZN2C_ResStartRoomAlloc { result: result.into() }.frame()?));
                if ok {
                    if let Some(map) = single_map(&r.map_ids) {
                        self.handoff(
                            None,
                            &[who],
                            MatchSettings {
                                map_id: map,
                                ..r.match_settings
                            },
                            out,
                        )?;
                    } else {
                        self.teams.sequence += 1;
                        self.teams.solo.insert(u, (self.teams.sequence, who, r));
                    }
                }
            }
            C2ZN_ReqQuitRoomAlloc::CMD => {
                let r: C2ZN_ReqQuitRoomAlloc = wire::decode(body)?;
                let ok = r.player_uin == u64::from(u) && self.teams.solo.remove(&u).is_some();
                let result = if ok { ROOMALLOC_ERR_SUCC } else { ROOMALLOC_ERR_FAIL };
                out.push((u, ZN2C_ResQuitRoomAlloc { result: result.into() }.frame()?));
            }
            C2ZN_ResDscPingInfo::CMD => {
                // TGOnlineMultiGameLobby.ResponsePingResultToDSC, TGame.exe 0x1508bbe.
                // NOT DERIVED: no DSC groups/selection policy. Ignore unsolicited
                // reports, never use client addresses as destinations.
                let _: C2ZN_ResDscPingInfo = wire::decode(body)?;
            }
            C2ZN_NtfQuitRAMatch::CMD => {
                // TGGfxUISceneClient.ReturnModeMatchPanel -> OnNotify_QuitMatchGame(0).
                let _: C2ZN_NtfQuitRAMatch = wire::decode(body)?;
                self.teams.solo.remove(&u);
                // INFERRED: only release reservations owned by Mode Guide.
                if matches!(self.teams.active.get(&u), Some(None | Some((Guide, _)))) {
                    self.teams.active.remove(&u);
                    self.rooms.release_allocation(u);
                }
            }
            _ => return Err(ZoneError::Unhandled(cmd)),
        }
        Ok(())
    }

    fn available(&self, u: u32) -> bool {
        self.online.contains(&u) && !self.teams.solo.contains_key(&u) && self.rooms.room_of(u).is_none() && !self.rooms.allocated(u)
    }

    // NOT DERIVED: no difficulty, ranking, clan group or fee policy.
    // Preserve filters without interpreting them as an assignment.
    // GfxMovie_SinglePersonalMatch.GetClickEnterMatchType, GfxMovie_TechnicalMatch.FLASH_ReadyMatch,
    // TGTeamMatchController.OnEnterMatchBtnClicked, TGModeGuideController.CheckTeamMatch.
    pub(super) fn start_search(&mut self, k: Kind, id: u32, u: u32, search: Search, out: &mut Deliveries) -> Result<()> {
        let e = k.errors();
        let error = match self.teams.parties.get(&id).filter(|p| p.kind == k) {
            None => Some(e.missing),
            Some(p) if p.leader() != u => Some(e.not_leader),
            Some(p) if p.busy().is_some() => p.busy(),
            // INFERRED: CT min from MATCHPALYERCOUNT_MIN comment. The
            // other UIs distinguish single from team at >1 member.
            Some(p) if k == Clan && p.members.len() < 5 => Some(CTEAM_ERR_MEMBERCOUNT),
            Some(p) if p.members.len() < 2 => Some(match k {
                Bounty => BTEAM_ERR_MEMBERCOUNT,
                Guide => GTEAM_ERR_MEMBERCOUNT,
                _ => e.not_ready,
            }),
            Some(p) if p.members.iter().skip(1).any(|m| m.state != STATE_MEMBER_READYFIGHT) => Some(e.not_ready),
            Some(p) if matches!(&search,Search::Bounty(r) if r.pay_type!=p.options.pay) => Some(BTEAM_ERR_PAYTYPE),
            Some(_) if matches!(&search,Search::Guide(r) if !valid_maps(&r.match_settings,&r.map_ids)) => Some(ROOMALLOC_ERR_FAIL),
            // INFERRED: fail with the family send error for unavailable
            // allocation. Timeout flags are client-side stop reasons only.
            Some(p) if self.ds_info().is_none() || p.members.iter().any(|m| !self.available(m.id)) => Some(e.send),
            _ => None,
        };
        out.push((u, k.start_reply(error.unwrap_or(k.match_ok()))?));
        if error.is_some() {
            return Ok(());
        }
        let party = self.teams.parties.get_mut(&id).unwrap();
        party.notify(out, Some(u), k.matching()?);
        let selected = if let Search::Guide(r) = &search {
            single_map(&r.map_ids).map(|map_id| MatchSettings {
                map_id,
                ..r.match_settings.clone()
            })
        } else {
            None
        };
        self.teams.sequence += 1;
        party.search = Some((self.teams.sequence, search));
        // INFERRED: dispatch a single explicit map immediately, without inventing a wait.
        if let Some(settings) = selected {
            self.finish_search(id, settings, out)?;
        }
        Ok(())
    }

    /// The PH requests available to an authoritative match selector.
    /// NOT DERIVED: competitive map rotation, cross-party pairing and multi-map
    /// choice. Leave those filters pending until assigned or stopped.
    pub fn pending_team_matches(&self) -> impl Iterator<Item = (u64, &Search)> {
        self.teams
            .parties
            .values()
            .filter_map(|p| p.search.as_ref().map(|(token, s)| (*token, s)))
    }

    /// Complete an outstanding assignment, never a stopped or replaced request.
    pub fn assign_team_match(&mut self, token: u64, settings: MatchSettings) -> Result<bool> {
        let Some((id, expected)) = self.teams.parties.iter().find_map(|(&id, p)| {
            let (seq, s) = p.search.as_ref()?;
            (*seq == token).then_some((id, s))
        }) else {
            return Ok(false);
        };
        if settings.map_id <= 0 || settings.mode_id <= 0 || settings.mode_id == 0x5000 {
            return Ok(false);
        }
        let settings = if let Search::Guide(r) = expected {
            if !r.map_ids.contains(&(settings.map_id as u32)) {
                return Ok(false);
            }
            MatchSettings {
                map_id: settings.map_id,
                ..r.match_settings.clone()
            }
        } else {
            settings
        };
        let mut out = vec![];
        let ok = self.finish_search(id, settings, &mut out)?;
        for (u, f) in out {
            self.rooms.push(u, f)
        }
        Ok(ok)
    }

    pub fn pending_room_allocations(&self) -> impl Iterator<Item = (u64, &C2ZN_ReqStartRoomAlloc)> {
        self.teams.solo.values().map(|(seq, _, r)| (*seq, r))
    }

    pub fn assign_room_map(&mut self, token: u64, map_id: i16) -> Result<bool> {
        let Some((&u, _)) = self
            .teams
            .solo
            .iter()
            .find(|(_, (seq, _, r))| *seq == token && r.map_ids.contains(&(map_id as u32)))
        else {
            return Ok(false);
        };
        let (_, who, r) = self.teams.solo.remove(&u).unwrap();
        let mut out = vec![];
        let ok = self.handoff(
            None,
            &[who],
            MatchSettings {
                map_id,
                ..r.match_settings
            },
            &mut out,
        )?;
        for (u, f) in out {
            self.rooms.push(u, f)
        }
        Ok(ok)
    }

    fn finish_search(&mut self, id: u32, settings: MatchSettings, out: &mut Deliveries) -> Result<bool> {
        let p = &self.teams.parties[&id];
        let (kind, members) = (p.kind, p.members.clone());
        let ok = self.handoff(Some((kind, id)), &members, settings, out)?;
        let p = self.teams.parties.get_mut(&id).unwrap();
        p.search = None;
        if ok {
            for m in &mut p.members {
                m.state = STATE_FIGHTING;
            }
        }
        Ok(ok)
    }

    // TGame.exe 0x15451a0 (A3A5) checks AC00, 0x1545600 (F107) AA00.
    // TGOnlineMultiGameRoom.OnNtfStartAllModeMatch / OnNtfStartOnlineMatch,
    // GfxMovie_MatchWaitMovie.OnNtfStartModeMatch / OnNtfStartOnlineMatch.
    // INFERRED: one response per admission, followed by the matching NTF
    // for peers and one private DSInfo per player. NOT DERIVED: no QTalk
    // assignment, alias or champion data; leave those fields zero/empty.
    fn handoff(&mut self, party: Option<(Kind, u32)>, players: &[Player], settings: MatchSettings, out: &mut Deliveries) -> Result<bool> {
        let k = party.map(|(kind, _)| kind);
        let (mode_id, sub_mode_id, map_id) = (settings.mode_id, settings.sub_mode_id, settings.map_id);
        let roster = players.iter().map(|m| (m.id, m.name.clone())).collect::<Vec<_>>();
        let Some((room_id, infos)) = self.allocate_match(settings, &roster) else {
            // INFERRED: map a refused ticket to the family failure callback.
            // TeamMatch.OnNtfEnterTeamMatchResult and TGUI_ModeGuide.OnNotifyTeamMatchFailed
            // show errors unconditionally. Never send those messages for success.
            let f = match k {
                None => ZN2C_NtfStartRoomAllocMatch {
                    result: ROOMALLOC_ERR_FAIL,
                    ..Default::default()
                }
                .frame()?,
                Some(Guide) => ZN2C_Ntf_GT_MatchResult {
                    result: ROOMALLOC_ERR_FAIL.into(),
                }
                .frame()?,
                Some(Clan) => ZN2C_Ntf_CT_MatchResult {
                    result: CTEAM_ERR_SEND2CMATCHFAIL.into(),
                }
                .frame()?,
                Some(Bounty) => ZN2C_Ntf_BT_MatchResult {
                    result: BTEAM_ERR_SEND2BMATCHFAIL.into(),
                }
                .frame()?,
                Some(Personal) => ZN2C_NtfStartOnlineMatch {
                    result: TEAM_ERR_SEND2MATCHFAIL,
                    online_match_type: ONLINEMATCH_TYPE_PERSON,
                    ..Default::default()
                }
                .frame()?,
            };
            for (u, _) in roster {
                out.push((u, f.clone()));
            }
            return Ok(false);
        };
        let members = roster
            .iter()
            .map(|(u, n)| PersonMatch_LodingMember {
                uin: (*u).into(),
                nickname: n.clone(),
                camp: self.allocated_camp(room_id, *u),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        let count = members.len() as u32;
        for (u, ds_info) in infos {
            let frame = match k {
                None | Some(Guide) => ZN2C_NtfStartRoomAllocMatch {
                    result: ROOMALLOC_ERR_SUCC,
                    mode_id,
                    sub_mode_id,
                    map_id,
                    qt_room_id: 0,
                    ds_info,
                    count,
                    room_capacity: count,
                    members: members.clone(),
                }
                .frame()?,
                Some(kind) => {
                    let online_match_type = match kind {
                        Personal => ONLINEMATCH_TYPE_PERSON,
                        Clan => ONLINEMATCH_TYPE_CLAN,
                        Bounty => ONLINEMATCH_TYPE_BOUNTY,
                        Guide => unreachable!(),
                    };
                    ZN2C_NtfStartOnlineMatch {
                        result: MATCH_ERR_SUCC,
                        mode_id,
                        sub_mode_id,
                        map_id,
                        room_id,
                        ds_info,
                        online_match_type,
                        count,
                        members: members.clone(),
                    }
                    .frame()?
                }
            };
            self.teams.active.insert(u, party);
            out.push((u, frame));
        }
        Ok(true)
    }
}
