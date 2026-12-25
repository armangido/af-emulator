//! The four families have distinct generated types, even where the delegates
//! have identical arguments. PH TGame.exe receive switches at 0x155cb4b,
//! 0x15c4cde, 0x15872db and 0x152026b cover PM/BT/CT/GT respectively.
//! INFERRED: nonzero IsAgree means accept (OnlineRequest_JoinPMTeam,
//! OnlineRequest_JoinTMTeam, OnlineRequest_ResInviteJoinTeamMatch and
//! OnlineRequest_AcceptOrRefuseJoinTeam take booleans).
use super::*;
pub const TEAMS_HANDLED: &[u16] = &[
    C2ZN_ReqStartRoomAlloc::CMD,
    C2ZN_ReqQuitRoomAlloc::CMD,
    C2ZN_ResDscPingInfo::CMD,
    C2ZN_NtfQuitRAMatch::CMD,
    C2ZN_Req_InviteJoinTeam::CMD,
    C2ZN_Res_InviteJoinTeam::CMD,
    C2ZN_Ntf_ExitTeam::CMD,
    C2ZN_Ntf_RemoveMember::CMD,
    C2ZN_Ntf_ReadyFight::CMD,
    C2ZN_Req_CancelReady::CMD,
    C2ZN_Req_StartMatch::CMD,
    C2ZN_Req_StopMatch::CMD,
    C2ZN_Ntf_Leader2PLMatch::CMD,
    C2ZN_Ntf_LeaderBack2Team::CMD,
    C2ZN_Ntf_Fighting::CMD,
    C2ZN_Ntf_BreakFighting::CMD,
    C2ZN_Ntf_FightOver::CMD,
    C2ZN_Ntf_DismissTeam::CMD,
    C2ZN_Req_BT_InviteJoinTeam::CMD,
    C2ZN_Res_BT_InviteJoinTeam::CMD,
    C2ZN_Ntf_BT_ExitTeam::CMD,
    C2ZN_Ntf_BT_RemoveMember::CMD,
    C2ZN_Ntf_BT_ReadyFight::CMD,
    C2ZN_Req_BT_CancelReady::CMD,
    C2ZN_Ntf_BT_ChangePayType::CMD,
    C2ZN_Ntf_BT_ChangeMatchMode::CMD,
    C2ZN_Req_BT_StartMatch::CMD,
    C2ZN_Req_BT_StopMatch::CMD,
    C2ZN_Ntf_BT_Fighting::CMD,
    C2ZN_Ntf_BT_BreakFighting::CMD,
    C2ZN_Ntf_BT_FightOver::CMD,
    C2ZN_Ntf_BT_DismissTeam::CMD,
    C2ZN_Req_CT_InviteJoinTeam::CMD,
    C2ZN_Res_CT_InviteJoinTeam::CMD,
    C2ZN_Ntf_CT_ExitTeam::CMD,
    C2ZN_Req_CT_RemoveMember::CMD,
    C2ZN_Ntf_CT_ReadyFight::CMD,
    C2ZN_Req_CT_CancelReady::CMD,
    C2ZN_Req_CT_StartMatch::CMD,
    C2ZN_Req_CT_StopMatch::CMD,
    C2ZN_Ntf_CT_Fighting::CMD,
    C2ZN_Ntf_CT_BreakFighting::CMD,
    C2ZN_Ntf_CT_FightOver::CMD,
    C2ZN_Ntf_CT_DismissTeam::CMD,
    C2ZN_Req_GT_InviteJoinTeam::CMD,
    C2ZN_Res_GT_InviteJoinTeam::CMD,
    C2ZN_Ntf_GT_ExitTeam::CMD,
    C2ZN_Req_GT_RemoveMember::CMD,
    C2ZN_Ntf_GT_ReadyFight::CMD,
    C2ZN_Req_GT_CancelReady::CMD,
    C2ZN_Ntf_GT_ChangeMatchMode::CMD,
    C2ZN_Req_GT_StartMatch::CMD,
    C2ZN_Req_GT_StopMatch::CMD,
    C2ZN_Ntf_GT_Fighting::CMD,
    C2ZN_Ntf_GT_BreakFighting::CMD,
    C2ZN_Ntf_GT_FightOver::CMD,
    C2ZN_Ntf_GT_DismissTeam::CMD,
];

pub(super) enum Setting {
    Pay(u8),
    Bounty(i32, i32),
    Guide(GTeamMatchInfo),
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    Exit,
    Kick,
    Ready,
    Cancel,
    Fight,
    Break,
    Over,
    Dismiss,
}
pub(super) enum Action {
    Disconnect,
    Invite(Vec<u64>, Options),
    Answer(bool, u16),
    Exit,
    Kick(u64),
    Ready(i32),
    Cancel,
    Set(Setting),
    Start(Search),
    Stop,
    Solo(bool),
    Fight(Change),
    Dismiss,
}

pub(super) fn decode<T: TdrStruct>(body: &[u8]) -> Result<T> {
    T::from_bytes(body).map_err(|source| ZoneError::Decode {
        name: T::SPEC.name,
        source,
    })
}

// TGOnline{PersonalGame,TechnicalGame,TeamGame,ModeGuide}.OnlineRequest_*:
// Kick names the target. The other UINs are the local player's. Responses
// to invitations carry no UIN: the connection and outstanding invite bind it.
pub(super) fn decode_action(cmd: u16, body: &[u8], u: u32) -> Result<Option<(Kind, u32, Action)>> {
    macro_rules! actor {
        ($r:ident,$k:ident,$a:expr) => {{
            if $r.uin != u64::from(u) {
                return Ok(None);
            }
            ($k, $r.team_id, $a)
        }};
    }
    macro_rules! invite {
        ($r:ident,$k:ident,$leader:expr,$targets:expr,$opts:expr) => {{
            if $leader != u64::from(u) {
                return Ok(None);
            }
            ($k, $r.team_id, Action::Invite($targets, $opts))
        }};
    }
    fn both(mut a: UinList, b: UinList) -> Vec<u64> {
        a.uin.extend(b.uin);
        a.uin
    }
    macro_rules! commands {
        ($($t:ident => |$r:ident| $a:expr),+ $(,)?)=>{
            match cmd {
                $($t::CMD=>{let $r:$t=decode(body)?;$a},)+
                _=>return Err(ZoneError::Unhandled(cmd))
            }
        }
    }
    Ok(Some(commands! {
        // TGOnlinePersonalGame PMTeam delegates, GfxMovie_SinglePersonalMatch
        C2ZN_Req_InviteJoinTeam => |r| invite!(r,Personal,r.leader,both(r.inv_fri_list,r.inv_clan_list),Options::default()),
        C2ZN_Res_InviteJoinTeam => |r| (Personal,r.team_id,Action::Answer(r.is_agree!=0,r.reason)),
        C2ZN_Ntf_ExitTeam => |r| actor!(r,Personal,Action::Exit),
        C2ZN_Ntf_RemoveMember => |r| (Personal,r.team_id,Action::Kick(r.uin)),
        C2ZN_Ntf_ReadyFight => |r| actor!(r,Personal,Action::Ready(r.record_flag)),
        C2ZN_Req_CancelReady => |r| actor!(r,Personal,Action::Cancel),
        C2ZN_Req_StartMatch => |r| actor!(r,Personal,Action::Start(Search::Personal(r))),
        C2ZN_Req_StopMatch => |r| actor!(r,Personal,Action::Stop),
        C2ZN_Ntf_Leader2PLMatch => |r| actor!(r,Personal,Action::Solo(true)),
        C2ZN_Ntf_LeaderBack2Team => |r| actor!(r,Personal,Action::Solo(false)),
        C2ZN_Ntf_Fighting => |r| actor!(r,Personal,Action::Fight(Change::Fight)),
        C2ZN_Ntf_BreakFighting => |r| actor!(r,Personal,Action::Fight(Change::Break)),
        C2ZN_Ntf_FightOver => |r| actor!(r,Personal,Action::Fight(Change::Over)),
        C2ZN_Ntf_DismissTeam => |r| actor!(r,Personal,Action::Dismiss),
        // TGOnlineTechnicalGame TMTeam delegates, GfxMovie_TechnicalMatch
        C2ZN_Req_BT_InviteJoinTeam => |r| invite!(r,Bounty,r.leader_info.uin,both(r.inv_fri_list,r.inv_clan_list),Options{bounty:r.leader_info,pay:r.pay_type,..Default::default()}),
        C2ZN_Res_BT_InviteJoinTeam => |r| (Bounty,r.team_id,Action::Answer(r.is_agree!=0,r.reason)),
        C2ZN_Ntf_BT_ExitTeam => |r| actor!(r,Bounty,Action::Exit),
        C2ZN_Ntf_BT_RemoveMember => |r| (Bounty,r.team_id,Action::Kick(r.uin)),
        C2ZN_Ntf_BT_ReadyFight => |r| actor!(r,Bounty,Action::Ready(0)),
        C2ZN_Req_BT_CancelReady => |r| actor!(r,Bounty,Action::Cancel),
        C2ZN_Ntf_BT_ChangePayType => |r| (Bounty,r.team_id,Action::Set(Setting::Pay(r.pay_type))),
        C2ZN_Ntf_BT_ChangeMatchMode => |r| (Bounty,r.team_id,Action::Set(Setting::Bounty(r.bounty_match_mode,r.charge_tp))),
        C2ZN_Req_BT_StartMatch => |r| actor!(r,Bounty,Action::Start(Search::Bounty(r))),
        C2ZN_Req_BT_StopMatch => |r| actor!(r,Bounty,Action::Stop),
        C2ZN_Ntf_BT_Fighting => |r| actor!(r,Bounty,Action::Fight(Change::Fight)),
        C2ZN_Ntf_BT_BreakFighting => |r| actor!(r,Bounty,Action::Fight(Change::Break)),
        C2ZN_Ntf_BT_FightOver => |r| actor!(r,Bounty,Action::Fight(Change::Over)),
        C2ZN_Ntf_BT_DismissTeam => |r| actor!(r,Bounty,Action::Dismiss),
        // TGOnlineTeamGame, TGTeamMatchController, GfxMovie_TeamMatch
        C2ZN_Req_CT_InviteJoinTeam => |r| invite!(r,Clan,r.leader_info.uin,r.inv_clan_list.uin,Options::default()),
        C2ZN_Res_CT_InviteJoinTeam => |r| (Clan,r.team_id,Action::Answer(r.is_agree!=0,r.reason)),
        C2ZN_Ntf_CT_ExitTeam => |r| actor!(r,Clan,Action::Exit),
        C2ZN_Req_CT_RemoveMember => |r| (Clan,r.team_id,Action::Kick(r.uin)),
        C2ZN_Ntf_CT_ReadyFight => |r| actor!(r,Clan,Action::Ready(0)),
        C2ZN_Req_CT_CancelReady => |r| actor!(r,Clan,Action::Cancel),
        C2ZN_Req_CT_StartMatch => |r| actor!(r,Clan,Action::Start(Search::Clan(r))),
        C2ZN_Req_CT_StopMatch => |r| actor!(r,Clan,Action::Stop),
        C2ZN_Ntf_CT_Fighting => |r| actor!(r,Clan,Action::Fight(Change::Fight)),
        C2ZN_Ntf_CT_BreakFighting => |r| actor!(r,Clan,Action::Fight(Change::Break)),
        C2ZN_Ntf_CT_FightOver => |r| actor!(r,Clan,Action::Fight(Change::Over)),
        C2ZN_Ntf_CT_DismissTeam => |r| actor!(r,Clan,Action::Dismiss),
        // TGOnlineModeGuide, TGModeGuideController, TGUI_ModeGuide
        C2ZN_Req_GT_InviteJoinTeam => |r| invite!(r,Guide,r.leader_info.uin,both(r.inv_fri_list,r.inv_clan_list),Options{pad:r.match_pad,..Default::default()}),
        C2ZN_Res_GT_InviteJoinTeam => |r| (Guide,r.team_id,Action::Answer(r.is_agree!=0,r.reason)),
        C2ZN_Ntf_GT_ExitTeam => |r| actor!(r,Guide,Action::Exit),
        C2ZN_Req_GT_RemoveMember => |r| (Guide,r.team_id,Action::Kick(r.uin)),
        // TGUI_ModeGuide.OnReadyMatchGame supplies MapId only for PVE.
        // NOT DERIVED: admission policy for the mode/hard-level fields.
        C2ZN_Ntf_GT_ReadyFight => |r| actor!(r,Guide,Action::Ready(0)),
        C2ZN_Req_GT_CancelReady => |r| actor!(r,Guide,Action::Cancel),
        C2ZN_Ntf_GT_ChangeMatchMode => |r| (Guide,r.team_id,Action::Set(Setting::Guide(r.match_pad))),
        C2ZN_Req_GT_StartMatch => |r| actor!(r,Guide,Action::Start(Search::Guide(r))),
        C2ZN_Req_GT_StopMatch => |r| actor!(r,Guide,Action::Stop),
        C2ZN_Ntf_GT_Fighting => |r| actor!(r,Guide,Action::Fight(Change::Fight)),
        C2ZN_Ntf_GT_BreakFighting => |r| actor!(r,Guide,Action::Fight(Change::Break)),
        C2ZN_Ntf_GT_FightOver => |r| actor!(r,Guide,Action::Fight(Change::Over)),
        C2ZN_Ntf_GT_DismissTeam => |r| actor!(r,Guide,Action::Dismiss),
    }))
}

// GfxMovie_{SinglePersonalMatch,TechnicalMatch,TeamMatch} and TGUI_ModeGuide
// error branches (TEAM_ERR_*, BTEAM_ERR_*, CTEAM_ERR_*, GTEAM_ERR_*).
pub(super) struct Errors {
    pub ok: u16,
    pub already: u16,
    pub not_ready: u16,
    pub missing: u16,
    pub not_leader: u16,
    pub matching: u16,
    pub fighting: u16,
    pub not_matching: u16,
    pub full: u16,
    pub send: u16,
}
impl Kind {
    pub(super) fn errors(self) -> Errors {
        match self {
            Personal => Errors {
                ok: TEAM_ERR_SUCC,
                already: TEAM_ERR_ALREADYINTEAM,
                not_ready: TEAM_ERR_NOTALLREADY,
                missing: TEAM_ERR_TEAMNOTEXIST,
                not_leader: TEAM_ERR_NOTLEADER,
                matching: TEAM_ERR_TEAMINMATCHING,
                fighting: TEAM_ERR_TEAMINFIGHTING,
                not_matching: TEAM_ERR_LEADERNOTMATCHING,
                full: TEAM_ERR_THETEAMFULL,
                send: TEAM_ERR_SEND2MATCHFAIL,
            },
            Bounty => Errors {
                ok: BTEAM_ERR_SUCC,
                already: BTEAM_ERR_ALREADYINTEAM,
                not_ready: BTEAM_ERR_NOTALLREADY,
                missing: BTEAM_ERR_TEAMNOTEXIST,
                not_leader: BTEAM_ERR_NOTLEADER,
                matching: BTEAM_ERR_TEAMINMATCHING,
                fighting: BTEAM_ERR_TEAMINFIGHTING,
                not_matching: BTEAM_ERR_LEADERNOTMATCHING,
                full: BTEAM_ERR_THETEAMFULL,
                send: BTEAM_ERR_SEND2BMATCHFAIL,
            },
            Clan => Errors {
                ok: CTEAM_ERR_SUCC,
                already: CTEAM_ERR_ALREADYINTEAM,
                not_ready: CTEAM_ERR_NOTALLREADY,
                missing: CTEAM_ERR_TEAMNOTEXIST,
                not_leader: CTEAM_ERR_NOTLEADER,
                matching: CTEAM_ERR_TEAMINMATCHING,
                fighting: CTEAM_ERR_TEAMINFIGHTING,
                not_matching: CTEAM_ERR_LEADERNOTMATCHING,
                full: CTEAM_ERR_THETEAMFULL,
                send: CTEAM_ERR_SEND2CMATCHFAIL,
            },
            Guide => Errors {
                ok: GTEAM_ERR_SUCC,
                already: GTEAM_ERR_ALREADYINTEAM,
                not_ready: GTEAM_ERR_NOTALLREADY,
                missing: GTEAM_ERR_TEAMNOTEXIST,
                not_leader: GTEAM_ERR_NOTLEADER,
                matching: GTEAM_ERR_TEAMINMATCHING,
                fighting: GTEAM_ERR_TEAMINFIGHTING,
                not_matching: GTEAM_ERR_LEADERNOTMATCHING,
                full: GTEAM_ERR_THETEAMFULL,
                send: GTEAM_ERR_SEND2ROOMALLOCFAIL,
            },
        }
    }

    // GfxMovie_SinglePersonalMatch.PMTEAMPLAYERNUMMAX, TechnicalMatch.FLASH_OnInvitePlayer,
    // TGOnlineLocalTeamGameData.MATCHPALYERCOUNT_MAX (config comment), TGUI_ModeGuide's
    // InvitePlayerCount=7 excluding the leader. INFERRED: enforce UI ceilings at join.
    pub(super) fn limit(self) -> usize {
        match self {
            Personal | Clan => 6,
            Bounty => 5,
            Guide => 8,
        }
    }
    // OnResEnterMatchPMTeam (0x15497e4), OnResEnterTeamMatch (0x156aa43), OnResTeamStopMatchGame,
    // TGUI_ModeGuide.OnMatchResult use match codes, not the invitation codes.
    pub(super) fn match_ok(self) -> u16 {
        match self {
            Personal | Clan => STAT_ERR_SUCC,
            Bounty => BOUNTYMATCH_ERR_SUCC,
            Guide => ROOMALLOC_ERR_SUCC,
        }
    }

    pub(super) fn team_id(self, leader: u32, team_id: u32, result: u16) -> Result<AppFrame> {
        Ok(match self {
            Personal => ZN2C_Res_Teamid {
                team_id,
                uin: leader.into(),
                result,
                prohibit: Default::default(),
            }
            .frame()?,
            Bounty => ZN2C_Res_BT_Teamid {
                team_id,
                uin: leader.into(),
                result,
            }
            .frame()?,
            Clan => ZN2C_Res_CT_Teamid {
                team_id,
                uin: leader.into(),
                result,
            }
            .frame()?,
            Guide => ZN2C_Res_GT_Teamid {
                team_id,
                uin: leader.into(),
                result,
            }
            .frame()?,
        })
    }
    pub(super) fn refusal(self, team_id: u32, who: &Player, reason: u16) -> Result<AppFrame> {
        Ok(match self {
            Personal => ZN2C_Res_RefuseJoinTeam {
                team_id,
                uin: who.id.into(),
                nick_name: who.name.clone(),
                reason,
            }
            .frame()?,
            Bounty => ZN2C_Res_BT_RefuseJoinTeam {
                team_id,
                uin: who.id.into(),
                nick_name: who.name.clone(),
                reason,
            }
            .frame()?,
            Clan => ZN2C_Res_CT_RefuseJoinTeam {
                team_id,
                uin: who.id.into(),
                nick_name: who.name.clone(),
                reason,
            }
            .frame()?,
            Guide => ZN2C_Res_GT_RefuseJoinTeam {
                team_id,
                uin: who.id.into(),
                nick_name: who.name.clone(),
                reason,
            }
            .frame()?,
        })
    }
    pub(super) fn join_failed(self, team_id: u32, reason: u16) -> Result<AppFrame> {
        Ok(match self {
            Personal => ZN2C_Ntf_JoinTeamFail { team_id, reason }.frame()?,
            Bounty => ZN2C_Ntf_BT_JoinTeamFail { team_id, reason }.frame()?,
            Clan => ZN2C_Ntf_CT_JoinTeamFail { team_id, reason }.frame()?,
            Guide => ZN2C_Ntf_GT_JoinTeamFail { team_id, reason }.frame()?,
        })
    }
    pub(super) fn cancel_reply(self, ok: bool) -> Result<AppFrame> {
        Ok(match self {
            Personal => ZN2C_Res_CancelReady { is_agree: u8::from(ok) }.frame()?,
            Bounty => ZN2C_Res_BT_CancelReady { is_agree: u8::from(ok) }.frame()?,
            Clan => ZN2C_Res_CT_CancelReady { is_agree: u8::from(ok) }.frame()?,
            Guide => ZN2C_Res_GT_CancelReady { is_agree: u8::from(ok) }.frame()?,
        })
    }
    // NOT DERIVED: no queue estimate, no prohibition list. No invented wait timer.
    pub(super) fn start_reply(self, code: u16) -> Result<AppFrame> {
        Ok(match self {
            Personal => ZN2C_Res_StartMatch {
                result: code.into(),
                expect_time: 0,
                prohibit: Default::default(),
            }
            .frame()?,
            Bounty => ZN2C_Res_BT_StartMatch {
                result: code.into(),
                expect_time: 0,
            }
            .frame()?,
            Clan => ZN2C_Res_CT_StartMatch {
                result: code.into(),
                expect_time: 0,
            }
            .frame()?,
            Guide => ZN2C_Res_GT_StartMatch {
                result: code.into(),
                expect_time: 0,
            }
            .frame()?,
        })
    }
    pub(super) fn matching(self) -> Result<AppFrame> {
        Ok(match self {
            Personal => ZN2C_Ntf_Matching { expect_time: 0 }.frame()?,
            Bounty => ZN2C_Ntf_BT_Matching { expect_time: 0 }.frame()?,
            Clan => ZN2C_Ntf_CT_Matching { expect_time: 0 }.frame()?,
            Guide => ZN2C_Ntf_GT_Matching { expect_time: 0 }.frame()?,
        })
    }
    pub(super) fn stop_reply(self, code: u16) -> Result<AppFrame> {
        Ok(match self {
            Personal => ZN2C_Res_StopMatch { result: code.into() }.frame()?,
            Bounty => ZN2C_Res_BT_StopMatch { result: code.into() }.frame()?,
            Clan => ZN2C_Res_CT_StopMatch { result: code.into() }.frame()?,
            Guide => ZN2C_Res_GT_StopMatch { result: code.into() }.frame()?,
        })
    }
    pub(super) fn stopped(self) -> Result<AppFrame> {
        Ok(match self {
            Personal => ZN2C_Ntf_MatchStopped {
                result: self.match_ok().into(),
            }
            .frame()?,
            Bounty => ZN2C_Ntf_BT_MatchStopped {
                result: self.match_ok().into(),
            }
            .frame()?,
            Clan => ZN2C_Ntf_CT_MatchStopped {
                result: self.match_ok().into(),
            }
            .frame()?,
            Guide => ZN2C_Ntf_GT_MatchStopped {
                result: self.match_ok().into(),
            }
            .frame()?,
        })
    }

    // 0x1515025 and TGModeGuideController.OnResRemoveSomeone take a bool and reason;
    // 0x157adeb maps nonzero to CTEAM_ERR_SUCC for TeamMatch.OnResKickTeamMatchMember.
    pub(super) fn kick_reply(self, out: &mut Deliveries, u: u32, team_id: u32, uin: u64, reason: u16) -> Result<()> {
        let result = u8::from(reason == self.errors().ok);
        let f = match self {
            Clan => ZN2C_Res_CT_RemoveMember {
                team_id,
                uin,
                result,
                reason,
            }
            .frame()?,
            Guide => ZN2C_Res_GT_RemoveMember {
                team_id,
                uin,
                result,
                reason,
            }
            .frame()?,
            _ => return Ok(()),
        };
        out.push((u, f));
        Ok(())
    }
    // Native TGOnline* Ntf* delegates identify the affected player.
    // NOT DERIVED: no BT/GT cancellation reason for voluntary cancellation.
    pub(super) fn update(self, op: Change, v: u32) -> Result<AppFrame> {
        let uin = v.into();
        Ok(match (self, op) {
            (Personal, Change::Exit) => ZN2C_Ntf_ExitTeam { uin }.frame()?,
            (Personal, Change::Kick) => ZN2C_Ntf_RemoveMember { uin }.frame()?,
            (Personal, Change::Ready) => ZN2C_Ntf_ReadyFight { uin }.frame()?,
            (Personal, Change::Cancel) => ZN2C_Ntf_CancelReady { uin }.frame()?,
            (Personal, Change::Fight) => ZN2C_Ntf_Fighting { uin }.frame()?,
            (Personal, Change::Break) => ZN2C_Ntf_BreakFighting { uin }.frame()?,
            (Personal, Change::Over) => ZN2C_Ntf_FightOver { uin }.frame()?,
            (Personal, Change::Dismiss) => ZN2C_Ntf_TeamDismissed { uin }.frame()?,
            (Bounty, Change::Exit) => ZN2C_Ntf_BT_ExitTeam { uin }.frame()?,
            (Bounty, Change::Kick) => ZN2C_Ntf_BT_RemoveMember { uin }.frame()?,
            (Bounty, Change::Ready) => ZN2C_Ntf_BT_ReadyFight { uin }.frame()?,
            (Bounty, Change::Cancel) => ZN2C_Ntf_BT_CancelReady { uin, reason: 0 }.frame()?,
            (Bounty, Change::Fight) => ZN2C_Ntf_BT_Fighting { uin }.frame()?,
            (Bounty, Change::Break) => ZN2C_Ntf_BT_BreakFighting { uin }.frame()?,
            (Bounty, Change::Over) => ZN2C_Ntf_BT_FightOver { uin }.frame()?,
            (Bounty, Change::Dismiss) => ZN2C_Ntf_BT_TeamDismissed { uin }.frame()?,
            (Clan, Change::Exit) => ZN2C_Ntf_CT_ExitTeam { uin }.frame()?,
            (Clan, Change::Kick) => ZN2C_Ntf_CT_RemoveMember { uin }.frame()?,
            (Clan, Change::Ready) => ZN2C_Ntf_CT_ReadyFight { uin }.frame()?,
            (Clan, Change::Cancel) => ZN2C_Ntf_CT_CancelReady { uin }.frame()?,
            (Clan, Change::Fight) => ZN2C_Ntf_CT_Fighting { uin }.frame()?,
            (Clan, Change::Break) => ZN2C_Ntf_CT_BreakFighting { uin }.frame()?,
            (Clan, Change::Over) => ZN2C_Ntf_CT_FightOver { uin }.frame()?,
            (Clan, Change::Dismiss) => ZN2C_Ntf_CT_TeamDismissed { uin }.frame()?,
            (Guide, Change::Exit) => ZN2C_Ntf_GT_ExitTeam { uin }.frame()?,
            (Guide, Change::Kick) => ZN2C_Ntf_GT_RemoveMember { uin }.frame()?,
            (Guide, Change::Ready) => ZN2C_Ntf_GT_ReadyFight { uin }.frame()?,
            (Guide, Change::Cancel) => ZN2C_Ntf_GT_CancelReady { uin, reason: 0 }.frame()?,
            (Guide, Change::Fight) => ZN2C_Ntf_GT_Fighting { uin }.frame()?,
            (Guide, Change::Break) => ZN2C_Ntf_GT_BreakFighting { uin }.frame()?,
            (Guide, Change::Over) => ZN2C_Ntf_GT_FightOver { uin }.frame()?,
            (Guide, Change::Dismiss) => ZN2C_Ntf_GT_TeamDismissed { uin }.frame()?,
        })
    }
}

// PM 0x154c01c and BT 0x15aa0cf test Role==0 for bIsLeader and
// translate State 2/3/4 to ready/matching/gaming. CT 0x157a5d1
// reads State. GT 0x151b509 reads State and Role directly.
// INFERRED: member role 1 and the same role split for CT.
// NOT DERIVED: daily/skill/ladder values stay empty. Never relay client
// claims for another player's name, score, experience or rank.
impl Player {
    fn personal(&self, leader: u32) -> TeamPlayerInfo {
        TeamPlayerInfo {
            uin: self.id.into(),
            nick_name: self.name.clone(),
            level: self.level,
            role: u8::from(self.id != leader),
            state: TeamPlayerState { value: self.state },
            record_flag: self.record_flag,
            ..Default::default()
        }
    }
    fn bounty(&self, p: &Party) -> BTeamPlayerInfo {
        // GfxMovie_TechnicalMatch.OnNtfPayModeChanged reads the leader's mode/cost.
        let mut info = BTeamPlayerInfo {
            uin: self.id.into(),
            nick_name: self.name.clone(),
            level: self.level,
            role: u8::from(self.id != p.leader()),
            state: self.state,
            ..Default::default()
        };
        if self.id == p.leader() {
            info.bounty_match_mode = p.options.bounty.bounty_match_mode;
            info.bounty_match_type = p.options.bounty.bounty_match_type;
            info.charge_tp = p.options.bounty.charge_tp;
        }
        info
    }
    fn clan(&self, leader: u32) -> CTeamPlayerInfo {
        CTeamPlayerInfo {
            uin: self.id.into(),
            nick_name: self.name.clone(),
            level: self.level,
            role: u8::from(self.id != leader),
            state: self.state,
        }
    }
    fn guide(&self, leader: u32) -> GTeamPlayerInfo {
        GTeamPlayerInfo {
            uin: self.id.into(),
            nick_name: self.name.clone(),
            exp: self.exp,
            role: u8::from(self.id != leader),
            // TGame.exe 0x1517085/89 initializes the local leader's role
            // and state to 0/1. TGModeGuideData.MGSTATUS_LEADER is 1.
            state: if self.id == leader && self.state == STATE_INIT {
                1
            } else {
                self.state
            },
            ..Default::default()
        }
    }
}
impl Party {
    // INFERRED: GfxMovie_GeneralPlayerList.OnNtfInviteJoinPMTeam calls the
    // sender InviteUin; use that same identity alongside LeaderInfo.
    // PM 0x153717f, BT 0x15a269d, CT 0x1568ae9, GT 0x151711c
    // read LeaderInfo.Uin at +8. The independent InvUin isn't confirmed.
    pub(super) fn invitation(&self) -> Result<AppFrame> {
        let l = &self.members[0];
        let inv_uin = l.id.into();
        let team_id = self.id;
        Ok(match self.kind {
            Personal => ZN2C_Req_InviteJoinTeam {
                team_id,
                inv_uin,
                leader_info: l.personal(l.id),
            }
            .frame()?,
            Bounty => ZN2C_Req_BT_InviteJoinTeam {
                team_id,
                inv_uin,
                leader_info: l.bounty(self),
                pay_type: self.options.pay,
            }
            .frame()?,
            Clan => ZN2C_Req_CT_InviteJoinTeam {
                team_id,
                inv_uin,
                leader_info: l.clan(l.id),
            }
            .frame()?,
            Guide => ZN2C_Req_GT_InviteJoinTeam {
                team_id,
                inv_uin,
                leader_info: l.guide(l.id),
                match_pad: self.options.pad.clone(),
            }
            .frame()?,
        })
    }
    // GT 0x151b5e8 reads all four MatchPad indices after the fixed roster.
    // GfxMovie_SinglePersonalMatch.OnNtfJoinPMTeam, TechnicalMatch.OnNtfJoinTMTeam,
    // TeamMatch.OnNtfJoinTeamMatch, TGModeGuideController.OnNotifyTeamPlayerChange.
    pub(super) fn roster(&self) -> Result<AppFrame> {
        let team_id = self.id;
        let cnt = self.members.len() as u8;
        Ok(match self.kind {
            Personal => ZN2C_Ntf_JoinTeam {
                team_id,
                cnt,
                team: self.members.iter().map(|m| m.personal(self.leader())).collect(),
            }
            .frame()?,
            Bounty => ZN2C_Ntf_BT_JoinTeam {
                team_id,
                cnt,
                team: self.members.iter().map(|m| m.bounty(self)).collect(),
                pay_type: self.options.pay,
            }
            .frame()?,
            Clan => ZN2C_Ntf_CT_JoinTeam {
                team_id,
                cnt,
                team: self.members.iter().map(|m| m.clan(self.leader())).collect(),
            }
            .frame()?,
            Guide => ZN2C_Ntf_GT_JoinTeam {
                team_id,
                cnt,
                team: self.members.iter().map(|m| m.guide(self.leader())).collect(),
                match_pad: self.options.pad.clone(),
            }
            .frame()?,
        })
    }
}
