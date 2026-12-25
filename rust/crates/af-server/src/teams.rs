//! Transient PH parties. TGOnlinePersonalGame (PM), TGOnlineTechnicalGame (BT),
//! TGOnlineTeamGame (CT) and TGOnlineModeGuide (GT) expose separate native
//! senders and delegates. See wire.rs for their TDR bindings.
//!
//! INFERRED: one party per connected player, leader first, session-scoped
//! party IDs and disconnect as leave/dismiss. Fan-out follows the separate
//! response and notification delegates. Native-only ordering isn't visible.
//! NOT DERIVED: rank/season eligibility, scores, fees, group administration,
//! queue estimates, opponent and map selection. No charges or synthetic opponents.
//! Allocation policy and the external match assignment boundary are in allocation.rs.

mod allocation;
#[cfg(test)]
mod tests;
mod wire;

use crate::{Result, ZoneError, ZoneService, lobby::Client};
use af_proto::{Message, TdrStruct, teams::*};
use af_tdr::frame::{AppFrame, ClientFrame};
use std::collections::{HashMap, HashSet};
pub use wire::TEAMS_HANDLED;
use wire::{Action, Change};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Personal,
    Bounty,
    Clan,
    Guide,
}
use Kind::*;

#[derive(Default)]
pub(crate) struct Teams {
    next: u32,
    sequence: u64,
    // None identifies solo A3A0. Retain ownership through leader disconnect
    // so peers can release their own tickets even after the party is gone.
    active: HashMap<u32, Option<(Kind, u32)>>,
    parties: HashMap<u32, Party>,
    solo: HashMap<u32, (u64, Player, C2ZN_ReqStartRoomAlloc)>,
}

#[derive(Clone)]
struct Player {
    id: u32,
    name: String,
    level: u8,
    exp: i32,
    state: u8,
    record_flag: i32,
}

#[derive(Default)]
struct Options {
    bounty: BTeamPlayerInfo,
    pay: u8,
    pad: GTeamMatchInfo,
}

struct Party {
    kind: Kind,
    id: u32,
    members: Vec<Player>,
    invited: HashSet<u32>,
    options: Options,
    search: Option<(u64, Search)>,
}

/// Keep the actual filters until a match assignment or a stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Search {
    Personal(C2ZN_Req_StartMatch),
    Bounty(C2ZN_Req_BT_StartMatch),
    Clan(C2ZN_Req_CT_StartMatch),
    Guide(C2ZN_Req_GT_StartMatch),
}

impl Party {
    fn leader(&self) -> u32 {
        self.members[0].id
    }
    fn member(&self, id: u32) -> Option<&Player> {
        self.members.iter().find(|m| m.id == id)
    }
    fn busy(&self) -> Option<u16> {
        if self.search.is_some() || self.members[0].state == STATE_LAEADER_PLMATCH {
            Some(self.kind.errors().matching)
        } else if self.members.iter().any(|m| m.state == STATE_FIGHTING) {
            Some(self.kind.errors().fighting)
        } else {
            None
        }
    }
    // INFERRED: fan out a complete JoinTeam snapshot (Cnt+Team) and
    // incremental notifications thereafter, never a second ack to the actor.
    fn notify(&self, out: &mut Deliveries, skip: Option<u32>, frame: AppFrame) {
        for m in &self.members {
            if Some(m.id) != skip {
                out.push((m.id, frame.clone()));
            }
        }
    }
}

type Deliveries = Vec<(u32, AppFrame)>;

impl Teams {
    fn party_of(&self, u: u32) -> Option<u32> {
        self.parties.values().find(|p| p.member(u).is_some()).map(|p| p.id)
    }
    // TGOnlineLocalPersonalGameData.InitPMTeamId, TGOnlineLocalTechnicalGameData.InitTMTeamId and
    // TGModeGuideData.InitMGTeamId all match TEAMID_INIT.
    fn new_id(&mut self) -> u32 {
        loop {
            self.next = self.next % (TEAMID_INIT - 1) + 1;
            if !self.parties.contains_key(&self.next) {
                return self.next;
            }
        }
    }
}

impl ZoneService {
    pub(crate) fn handle_team(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let u = c.uin;
        let mut out = vec![];
        let cmd = req.frame.cmd;
        let body = &req.frame.body;
        if !self.online.contains(&u) {
            return Ok(vec![]);
        }
        self.ensure_session(c)?;
        let state = &c.session.as_ref().unwrap().state;
        let player = Player {
            id: u,
            name: state.nickname.clone().unwrap_or_default(),
            level: self.catalog.rank_level(state.experience) as u8,
            exp: state.experience,
            state: STATE_INIT,
            record_flag: 0,
        };
        if (0xa3a0..=0xa3a8).contains(&cmd) {
            self.room_alloc(player, cmd, body, &mut out)?;
        } else if let Some((kind, id, action)) = wire::decode_action(cmd, body, u)? {
            match action {
                Action::Invite(targets, options) => self.invite(kind, id, player, targets, options, &mut out)?,
                Action::Answer(agree, reason) => self.answer(kind, id, player, agree, reason, &mut out)?,
                Action::Start(search) => self.start_search(kind, id, u, search, &mut out)?,
                other => self.party_action(kind, id, u, other, &mut out)?,
            }
        }
        let mut direct = vec![];
        for (to, f) in out {
            if to == u { direct.push(f) } else { self.rooms.push(to, f) }
        }
        Ok(direct)
    }

    // GfxMovie_InvitePlayers.InvitePlayers, TGTeamMatchController.ReqInviteJoinTeamMatchGame,
    // TGModeGuideController.OnRequest_InviteTeamPlayer. CT selects clan members only.
    // TechnicalMatch.FLASH_OnChangePayType uses LEADER_PAY=0 and MEMBER_PAY=1.
    fn invite(&mut self, k: Kind, id: u32, leader: Player, targets: Vec<u64>, options: Options, out: &mut Deliveries) -> Result<()> {
        let u = leader.id;
        let e = k.errors();
        // GfxMovie_InvitePlayers.InvitePlayers returns for two empty lists.
        if targets.is_empty() {
            return Ok(());
        }
        // INFERRED: use same-clan membership for CT. Group authority and
        // cross-clan policy are not visible in the invitation packet.
        let clan = if k == Clan { self.store.clan_of(u)?.map(|x| x.0) } else { None };
        let error = if self.teams.solo.contains_key(&u) || self.rooms.allocated(u) {
            Some(e.matching)
        } else if k == Clan && clan.is_none() {
            Some(e.not_leader)
        } else if k == Bounty && options.pay > 1 {
            Some(BTEAM_ERR_PAYTYPE)
        } else if id == TEAMID_INIT {
            self.teams.party_of(u).map(|_| e.already)
        } else {
            match self.teams.parties.get(&id).filter(|p| p.kind == k) {
                None => Some(e.missing),
                Some(p) if p.leader() != u => Some(e.not_leader),
                Some(p) if p.members.len() >= k.limit() => Some(e.full),
                Some(p) => p.busy(),
            }
        };
        if let Some(err) = error {
            out.push((u, k.team_id(u, id, err)?));
            return Ok(());
        }
        // NOT DERIVED: no offline delivery or expiry interval is shown.
        // Collapse duplicate UINs and never redirect an oversized UIN by truncation.
        let mut eligible = Vec::new();
        for target in targets {
            let Ok(v) = u32::try_from(target) else { continue };
            if v == u || !self.online.contains(&v) || eligible.contains(&v) {
                continue;
            }
            if k == Clan && self.store.clan_of(v)?.map(|x| x.0) != clan {
                continue;
            }
            eligible.push(v);
        }
        let creating = id == TEAMID_INIT;
        let id = if creating {
            let id = self.teams.new_id();
            self.teams.parties.insert(
                id,
                Party {
                    kind: k,
                    id,
                    members: vec![leader],
                    options,
                    invited: HashSet::new(),
                    search: None,
                },
            );
            id
        } else {
            id
        };
        let party = self.teams.parties.get_mut(&id).unwrap();
        // TGame.exe 0x1516f50 creates the local GT leader on Teamid
        // success (append at 0x1517091). INFERRED: send successful Teamid
        // only for creation.
        if creating {
            out.push((u, k.team_id(u, id, e.ok)?));
        }
        for v in eligible {
            if party.member(v).is_none() && party.invited.insert(v) {
                out.push((v, party.invitation()?));
            }
        }
        Ok(())
    }

    // GfxMovie_GeneralPlayerList.OnNtfInviteJoin{PMTeam,TMTeam,TeamMatch,ModeMatchTeam}
    // and TGTeamMatchController.OnResResInviteJoinTeamMatch distinguish the
    // refusing player from the invitation's sender. Never trust a guessed ID.
    fn answer(&mut self, k: Kind, id: u32, who: Player, agree: bool, reason: u16, out: &mut Deliveries) -> Result<()> {
        let u = who.id;
        let e = k.errors();
        let busy = self.teams.party_of(u).is_some() || self.teams.solo.contains_key(&u) || self.rooms.allocated(u);
        let Some(p) = self.teams.parties.get_mut(&id).filter(|p| p.kind == k) else {
            if agree {
                out.push((u, k.join_failed(id, e.missing)?));
            }
            return Ok(());
        };
        if !p.invited.remove(&u) {
            return Ok(());
        }
        if !agree {
            out.push((p.leader(), k.refusal(id, &who, reason)?));
            return Ok(());
        }
        let error = if busy {
            Some(e.already)
        } else if k == Clan && !matches!((self.store.clan_of(u)?,self.store.clan_of(p.leader())?),(Some((a,_)),Some((b,_))) if a==b) {
            Some(e.missing)
        } else if p.members.len() >= k.limit() {
            Some(e.full)
        } else {
            p.busy()
        };
        if let Some(err) = error {
            out.push((u, k.join_failed(id, err)?));
            return Ok(());
        }
        p.members.push(who);
        p.notify(out, None, p.roster()?);
        Ok(())
    }

    fn party_action(&mut self, k: Kind, id: u32, u: u32, a: Action, out: &mut Deliveries) -> Result<()> {
        let e = k.errors();
        if matches!(a, Action::Fight(Change::Break | Change::Over)) && self.teams.active.get(&u) == Some(&Some((k, id))) {
            self.teams.active.remove(&u);
            self.rooms.release_allocation(u);
        }
        let Some(p) = self.teams.parties.get_mut(&id).filter(|p| p.kind == k && p.member(u).is_some()) else {
            match a {
                Action::Cancel => out.push((u, k.cancel_reply(false)?)),
                Action::Stop => out.push((u, k.stop_reply(e.missing)?)),
                Action::Kick(target) => k.kick_reply(out, u, id, target, e.missing)?,
                _ => {}
            }
            return Ok(());
        };
        let leader = u == p.leader();
        match a {
            // GfxMovie_SinglePersonalMatch.OnDealQuitPMTeam, GfxMovie_TechnicalMatch.ExitTechnicalMatch,
            // TGTeamMatchController and TGUI_ModeGuide.OnExitTeam split leader dismissal
            // from member exit. INFERRED: a departing leader cannot orphan the party.
            Action::Dismiss if !leader => (),
            Action::Exit | Action::Dismiss | Action::Disconnect => {
                // OnDealQuitPMTeam blocks ready, matching and playing exits.
                // INFERRED: block voluntary exits during active searches/games across variants.
                if !matches!(a, Action::Disconnect) && (p.busy().is_some() || (k == Personal && p.member(u).unwrap().state != STATE_INIT)) {
                    return Ok(());
                }
                // INFERRED: roster loss cancels matching for the leader too.
                if !leader && p.search.is_some() {
                    out.push((p.leader(), k.stop_reply(k.match_ok())?));
                }
                p.cancel_search(out)?;
                if leader {
                    p.notify(out, Some(u), k.update(Change::Dismiss, u)?);
                    self.teams.parties.remove(&id);
                } else {
                    // TeamMatch.OnNtfQuitTeamMatchUI handles a self exit.
                    p.notify(out, (k != Clan).then_some(u), k.update(Change::Exit, u)?);
                    p.members.retain(|m| m.id != u);
                }
            }
            // SinglePersonalMatch.OnRemoveBtnClicked and TechnicalMatch.FLASH_OnRemovePlayer remove locally. TGModeGuideController.OnResRemoveSomeone
            // removes on success. TGTeamMatchController.OnKickBtnClicked requires idle.
            Action::Kick(v) => {
                let target = u32::try_from(v).ok().and_then(|v| p.member(v));
                let reason = if !leader || v == u64::from(u) {
                    e.not_leader
                } else if target.is_none() {
                    e.missing
                } else if let Some(err) = p.busy() {
                    err
                } else if target.is_some_and(|m| m.state == STATE_MEMBER_READYFIGHT) && matches!(k, Personal | Clan) {
                    if k == Clan { CTEAM_ERR_MEMBERISREADY } else { return Ok(()) }
                } else {
                    e.ok
                };
                k.kick_reply(out, u, id, v, reason)?;
                if reason == e.ok {
                    p.notify(out, Some(u), k.update(Change::Kick, v as u32)?);
                    p.members.retain(|m| u64::from(m.id) != v);
                }
            }
            // SinglePersonalMatch.OnNtfReadyPMTeam / OnResCancelReadyPMTeam,
            // TechnicalMatch.OnPlayerStatusChanged, TeamMatch.OnNtfSetReady,
            // TGModeGuideController.OnRequest_ReadyTeamMatch / OnResCancelReady.
            Action::Ready(record) if !leader && p.busy().is_none() => {
                let m = p.members.iter_mut().find(|m| m.id == u).unwrap();
                if m.state == STATE_INIT {
                    m.state = STATE_MEMBER_READYFIGHT;
                    m.record_flag = record;
                    // INFERRED: PM.OnReadyBtnClicked, BT.FLASH_ReadyMatch and GT.OnRequest_ReadyTeamMatch
                    // mark self ready locally. CT.OnNtfSetReady refreshes self on receipt.
                    p.notify(out, (k != Clan).then_some(u), k.update(Change::Ready, u)?);
                }
            }
            Action::Cancel => {
                let ok = !leader && p.busy().is_none() && p.member(u).unwrap().state == STATE_MEMBER_READYFIGHT;
                out.push((u, k.cancel_reply(ok)?));
                if ok {
                    p.members.iter_mut().find(|m| m.id == u).unwrap().state = STATE_INIT;
                    p.notify(out, Some(u), k.update(Change::Cancel, u)?);
                }
            }
            // GfxMovie_TechnicalMatch.OnNtfPayTypeChanged / OnNtfPayModeChanged,
            // TGUI_ModeGuide.OnNotifyModeGameChange clear the member ready control.
            // NOT DERIVED: pass the leader's display settings through without billing.
            Action::Set(change) if leader && p.busy().is_none() => {
                let f = match change {
                    wire::Setting::Pay(pay) if pay <= 1 => {
                        p.options.pay = pay;
                        ZN2C_Ntf_BT_ChangePayType { pay_type: pay }.frame()?
                    }
                    wire::Setting::Bounty(mode, cost) => {
                        p.options.bounty.bounty_match_mode = mode;
                        p.options.bounty.charge_tp = cost;
                        ZN2C_Ntf_BT_ChangeMatchMode {
                            bounty_match_mode: mode,
                            charge_tp: cost,
                        }
                        .frame()?
                    }
                    wire::Setting::Guide(pad) => {
                        p.options.pad = pad.clone();
                        ZN2C_Ntf_GT_ChangeMatchMode { match_pad: pad }.frame()?
                    }
                    _ => return Ok(()),
                };
                for m in &mut p.members {
                    m.state = STATE_INIT;
                }
                p.notify(out, Some(u), f);
            }
            // GfxMovie_SinglePersonalMatch.OnNtfLeaderPMMatchState.
            Action::Solo(enter) if leader && p.search.is_none() && p.members[0].state != STATE_FIGHTING => {
                p.members[0].state = if enter { STATE_LAEADER_PLMATCH } else { STATE_INIT };
                let uin = u.into();
                let f = if enter {
                    ZN2C_Ntf_Leader2PLMatch { team_id: id, uin }.frame()?
                } else {
                    ZN2C_Ntf_LeaderBack2Team { team_id: id, uin }.frame()?
                };
                p.notify(out, Some(u), f);
            }
            // TGOnlineMultiGameRoom.OnNtfStartOnlineMatch, TGUI_ModeGuide.OnNtfStartModeMatch,
            // GfxMovie_QuitOption (escape), TGGfxUISceneClient.EndMatch. State only, no awards.
            Action::Fight(change) if p.search.is_none() => {
                p.members.iter_mut().find(|m| m.id == u).unwrap().state = if change == Change::Fight { STATE_FIGHTING } else { STATE_INIT };
                p.notify(out, Some(u), k.update(change, u)?);
            }
            Action::Stop => {
                let result = if !leader {
                    e.not_leader
                } else if p.search.is_none() {
                    e.not_matching
                } else {
                    k.match_ok()
                };
                out.push((u, k.stop_reply(result)?));
                if result == k.match_ok() {
                    p.cancel_search(out)?;
                }
            }
            _ => (),
        }
        Ok(())
    }

    pub(crate) fn team_disconnect(&mut self, u: u32) -> Result<()> {
        self.rooms.clear_team_outbox(u);
        self.teams.active.remove(&u);
        self.teams.solo.remove(&u);
        self.rooms.release_allocation(u);
        for p in self.teams.parties.values_mut() {
            p.invited.remove(&u);
        }
        if let Some(id) = self.teams.party_of(u) {
            let mut out = vec![];
            self.party_action(self.teams.parties[&id].kind, id, u, Action::Disconnect, &mut out)?;
            for (v, f) in out {
                if v != u {
                    self.rooms.push(v, f);
                }
            }
        }
        Ok(())
    }
}
