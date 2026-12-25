//! PH Team management. See af_proto::clan_extra for generated wire fields and IDs.
//! TGOnlineTeamRoom declares the native requests and Res* delegates. The corresponding
//! UI functions are cited at each dispatch arm. B011/12 only have macros. The script
//! comments out SearchTeamByCondition and the metalib supplies no body for either.
//!
//! Inferred where native code hides the mapping:
//! * QueryPostRight is native. We interpret SomeRight as a bit per script right.
//!   A noncaptain rename requires the right and a configured, matching code.
//!   Badge purchase/renewal uses the same right as packing.
//! * the board uses ascending IDs, a compacted 100-entry list and author or moderator
//!   deletion. Its UI buttons are commented out. Empty/control text is refused, with
//!   no PH dirty-word dictionary. Clan mutes also block posts.
//! * B01D carries subject A, operator B, and message text, deleted ID, new name or
//!   notice in Extend. Send to online members including the actor except own notice.
//!   Reply before wallet update and flow, then badge state. Setting a badge
//!   also sends packed slots to other online members. No offline message codec.
//! * UTC notice quota, clan payment reason codes, identical notice retry detection,
//!   exact mail matching, optional YYYYMMDD recovery date, basic email syntax,
//!   and rejection codes for malformed/unauthorized operations.
//! * Badge Type follows the UI subtype, obtain time is Unix seconds, GID is the
//!   persistent row ID, and 0/-1 clear a packed slot. Use the existing clan level.
//! * recruiting shows named online nonmembers by UIN, no personal rank. Contribution
//!   history is empty until a source of awards exists. No renewable PH badge rows.
//!
//! INFERRED: apply the TeamRoom Flash expansion permission to the paying
//! caller, treat pending dismissal as frozen, reuse the clan TP debit sequence.
//! NOT DERIVED: TGame 0x158b23d reads a converted team member's +0x48.
//! No verified wire mapping for expansion B01D, prayer eligibility or reset time.

use super::*;
use af_game::{Cost, debit_rows};
use af_proto::clan_extra::*;
use af_proto::ids::{err, live, update_reason};
use af_store::clan_extra::{Badge, Purchase};

pub const EXTRA_HANDLED: &[u16] = &[
    C2ZN_ReqPublishClanMsg::CMD,
    C2ZN_ReqDelClanMsg::CMD,
    C2ZN_ReqClanCaptainNotice::CMD,
    C2ZN_ReqRecruitPlayerList::CMD,
    C2ZN_ReqForbidChat::CMD,
    C2ZN_ReqCancelForbidChat::CMD,
    C2ZN_ReqModClanName::CMD,
    C2ZN_ReqModClanSafeCode::CMD,
    C2ZN_ReqFindBackClanSafeCode::CMD,
    C2ZN_ReqModClanCertifiedMail::CMD,
    C2ZN_ReqExpandClan::CMD,
    C2ZN_ReqBuyClanBadge::CMD,
    C2ZN_ReqBadgeAddAvaildPeriod::CMD,
    C2ZN_ReqSetClanBadge::CMD,
    C2ZN_ReqPray::CMD,
    C2ZN_ReqPlayerCtrbList::CMD,
];

// UTGame.u Default__TGOnlineTeamData.PostRightArray.SomeRight, indexed by
// TeamSomeRight in QueryPostRight (GfxMovie_TeamRoom.OpenInputDialog).
// TeamPlayerPost order differs from ECLANROLE.
pub(super) fn post(role: u8) -> (u8, u32) {
    match role {
        clan_role::CAPTAIN => (1, 0xffffe),
        clan_role::HONORARYCAPTAIN => (2, 0x703e7),
        clan_role::VICECAPTAIN => (3, 0x60387),
        clan_role::INSTRUCTOR => (4, 0x4103),
        clan_role::PLAYER => (5, 0x4001),
        clan_role::RESERVEPLAYER => (6, 1),
        _ => (0, 0),
    }
}

pub(super) fn can_recruit(role: u8) -> bool {
    post(role).1 & (1 << 1) != 0
}

fn permitted(cmd: u16, role: u8) -> bool {
    let (rank, rights) = post(role);
    match cmd {
        C2ZN_ReqRecruitPlayerList::CMD => can_recruit(role),
        C2ZN_ReqForbidChat::CMD | C2ZN_ReqCancelForbidChat::CMD => rights & (1 << 8) != 0,
        C2ZN_ReqBuyClanBadge::CMD
        | C2ZN_ReqBadgeAddAvaildPeriod::CMD
        | C2ZN_ReqSetClanBadge::CMD => rights & (1 << 12) != 0,
        C2ZN_ReqModClanName::CMD => rights & (1 << 14) != 0,
        C2ZN_ReqModClanSafeCode::CMD
        | C2ZN_ReqFindBackClanSafeCode::CMD
        | C2ZN_ReqModClanCertifiedMail::CMD => rights & (1 << 15) != 0,
        C2ZN_ReqClanCaptainNotice::CMD => (1..3).contains(&rank),
        // TeamRoom GFX 230840..230899, 442533..442610, 444389..444466:
        // disable ExpansionTeam_btn for Position > TeamMember or bFreeze.
        C2ZN_ReqExpandClan::CMD => (1..=5).contains(&rank),
        _ => rank != 0,
    }
}

pub(super) fn clean(s: &str) -> bool {
    !s.trim().is_empty() && !s.chars().any(char::is_control)
}

// GfxMovie_Input applies GfxMovie_TGBase limits inside the larger TDR fields.
pub(super) fn code_valid(s: &str) -> bool {
    (4..=10).contains(&s.chars().count()) && clean(s)
}
fn mail_error(clan: &Clan, old: &str) -> i32 {
    if clan.certified_mail.is_empty() {
        CLAN_ERR_CERTIFIED_MAIL_EMPTY
    } else if old != clan.certified_mail {
        CLAN_ERR_CERTIFIED_MAIL_ERROR
    } else {
        clan_err::SUCC
    }
}

fn packed(rows: &[Badge]) -> [i32; 3] {
    let mut ids = [-1; 3];
    for b in rows.iter().filter(|b| b.packed) {
        if let Some(slot) = ids.get_mut(b.kind as usize) {
            *slot = b.item
        }
    }
    ids
}

impl ZoneService {
    // TGOnlineTeamData.LeaveMessage and ClanMsg.Msg[MaxCount]. Count is the
    // number of live messages, not the number of slots encoded on the wire.
    pub(super) fn board_frame(&self, id: Option<u64>) -> Result<AppFrame> {
        let board = match id {
            Some(id) => self.store.clan_board(id)?,
            None => Default::default(),
        };
        let msg: Vec<_> = board
            .messages
            .into_iter()
            .map(|m| ClanMsgInfo {
                msg_id: m.id,
                msg: m.content,
                msg_time: TdrDateTime::from_unix_utc(m.posted),
                uin: m.uin.into(),
                nick_name: m.nickname,
            })
            .collect();
        Ok(ZN2C_ResClanMsg {
            result: if id.is_some() {
                clan_err::SUCC
            } else {
                clan_err::NO_CLAN
            },
            msg: ClanMsg {
                max_count: MAX_CLAN_MSG_COUNT as u16,
                count: msg.len() as u16,
                next_index: (msg.len() % MAX_CLAN_MSG_COUNT) as u16,
                msg_id_base: board.serial as u16,
                msg,
            },
        }
        .frame()?)
    }

    pub(super) fn packed_badges(&self, id: u64) -> Result<[i32; 3]> {
        Ok(packed(&self.store.clan_badges(id)?))
    }

    // TGOnlineTeamData.OnNotifyBadgePropsBadge, TeamBadgeUpdateType and
    // BadgeCommoditySubType. Only Badge_UpdateAll replaces the owned list.
    pub(super) fn badge_frame(&self, id: u64, packed_only: bool) -> Result<AppFrame> {
        let rows = self.store.clan_badges(id)?;
        let [packed_icn, packed_frm, packed_bkg] = packed(&rows);
        let badge_prop_list: Vec<_> = rows
            .into_iter()
            .filter(|_| !packed_only)
            .map(|b| ClanPropInfo {
                gid: b.gid,
                item_id: b.item,
                obtain_time: b.obtained,
                availbility_hour: -1,
                type_: b.kind,
            })
            .collect();
        Ok(ZN2C_NtfClanBadgeProps {
            ntf_type: u8::from(packed_only),
            count: badge_prop_list.len() as u16,
            badge_prop_list,
            packed_icn,
            packed_frm,
            packed_bkg,
        }
        .frame()?)
    }

    // TGOnlineTeamData.OnNotifyMemberStateChange, GfxMovie_Chat.OnNotifyMemberStateChange.
    // ECLANPLAYERREFRESH values are wire IDs, distinct from script Message_*.
    fn tell_clan(&mut self, id: u64, actor: &ClanMember, kind: u8, extend: String) -> Result<()> {
        let ntf = ZN2C_NtfRefreshPlayer {
            player_info_a: self.clan_player(actor),
            refresh_type: kind,
            extend,
            ..Default::default()
        }
        .frame()?;
        for m in self.store.clan_members(id)? {
            if self.online.contains(&m.uin)
                && (kind != ECLANPLAYERREFRESH_CAPTAINNOTICE || m.uin != actor.uin)
            {
                self.rooms.push(m.uin, ntf.clone());
            }
        }
        Ok(())
    }

    // GfxMovie_AddTeammate.OnResRecruitMemberList, UpdateRecruitList and
    // TGOnlineTeamData.RecruitMemberInfo. B079 has no Result field.
    fn recruits(&self, allowed: bool) -> Result<AppFrame> {
        let mut players = Vec::new();
        if allowed {
            let mut online: Vec<_> = self.online.iter().copied().collect();
            online.sort_unstable();
            for uin in online {
                if self.store.clan_of(uin)?.is_some() {
                    continue;
                }
                if let Some(nickname) = self.store.nickname_of(uin)?.filter(|n| !n.is_empty()) {
                    players.push(RecruitPlayerInfo {
                        uin: uin.into(),
                        nickname,
                        experience: self.store.experience_of(uin)?,
                        pm_level: 0, // TGOnlinePersonalGame.MatchLevelType.MATCHLEVEL_NONE
                    });
                    if players.len() == MAX_RECRUITPLAYER_NUM {
                        break;
                    }
                }
            }
        }
        Ok(ZN2C_ResRecruitPlayerList {
            count: players.len() as u16,
            players,
        }
        .frame()?)
    }

    // Same A00A / Consumer List sequence as the shop. Stage the wallet copy
    // until the clan purchase and debit have both committed.
    fn pay_clan(
        &mut self,
        c: &mut Client,
        id: u64,
        purchase: Purchase<'_>,
        cost: Cost,
        no_money: i32,
    ) -> Result<(i32, Vec<AppFrame>)> {
        let session = c.session.as_mut().expect("session ensured");
        let before = session.state.wallet;
        let mut after = before;
        if !after.pay(cost) {
            return Ok((no_money, vec![]));
        }
        let (label, reason, ids) = match purchase {
            Purchase::Rename(_) => ("Clan rename", update_reason::TPBALANCE, vec![]),
            Purchase::Expand { .. } => ("Clan expansion", update_reason::TPBALANCE, vec![]),
            Purchase::Notice { .. } => ("Clan notice", CLAN_GP, vec![]),
            Purchase::Badge { commodity, .. } => {
                ("Clan badge", update_reason::BUY, vec![commodity])
            }
        };
        let rename = matches!(purchase, Purchase::Rename(_));
        let rows = debit_rows(cost, after, EMONEYFLOW_CLANCONSUME, self.now(), label, &ids);
        if !self
            .store
            .buy_for_clan(id, c.uin, purchase, before, after, &rows)?
        {
            return Ok((
                if rename {
                    CLAN_ERR_UPDATE_NAME_FAIL
                } else {
                    clan_err::FAIL
                },
                vec![],
            ));
        }
        session.state.wallet = after;
        let mut frames = self.update_frames(session, reason, 0, &[], cost)?;
        frames.extend(self.moneyflow_frames(session, &rows)?);
        Ok((clan_err::SUCC, frames))
    }

    pub(crate) fn handle_clan_extra(
        &mut self,
        c: &mut Client,
        req: &ClientFrame,
    ) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let body = &req.frame.body;
        let cmd = req.frame.cmd;
        let uin = c.uin;
        let now = self.now();
        let mine = self.store.clan_of(uin)?;
        let (id, role) = mine.unwrap_or_default();
        let allowed = mine.is_some() && permitted(cmd, role);
        let denied = if mine.is_none() {
            clan_err::NO_CLAN
        } else {
            clan_err::NO_PRIORITY
        };
        // The authenticated connection is authoritative. No operation trusts
        // an owner UIN or a client-computed balance in the body.
        let owner = |u: u64| allowed && u == u64::from(uin);
        let actor = |z: &Self| {
            z.member_of(id, uin)?.ok_or_else(|| {
                ZoneError::Store(af_store::StoreError::Invalid("missing clan member".into()))
            })
        };
        let mut tail = vec![];
        let reply = match cmd {
            // GfxMovie_TeamRoom.ReqWriteLeaveMessae/ReqDeleteLeaveMessage are
            // disabled. TGOnlineTeamData.LeaveMessage identifies MsgID and author.
            C2ZN_ReqPublishClanMsg::CMD => {
                let r: C2ZN_ReqPublishClanMsg = decode(body)?;
                let result = if !owner(r.uin) {
                    denied
                } else if !clean(&r.msg) {
                    CLAN_ERR_FAIL_DIRTY_MSG
                } else {
                    let me = actor(self)?;
                    if me.muzzled {
                        clan_err::NO_PRIORITY
                    } else {
                        self.store.post_clan_message(
                            id,
                            uin,
                            &me.nickname,
                            &r.msg,
                            now,
                            MAX_CLAN_MSG_COUNT,
                        )?;
                        self.tell_clan(id, &me, ECLANPLAYERREFRESH_ADDMESSAGE, r.msg)?;
                        clan_err::SUCC
                    }
                };
                ZN2C_ResPublishClanMsg { result }.frame()?
            }
            C2ZN_ReqDelClanMsg::CMD => {
                let r: C2ZN_ReqDelClanMsg = decode(body)?;
                let result = if !owner(r.uin) {
                    denied
                } else {
                    match self
                        .store
                        .clan_board(id)?
                        .messages
                        .iter()
                        .find(|m| m.id == r.msg_id)
                    {
                        None => CLAN_ERR_INDEXINVALID,
                        Some(m) if m.uin != uin && !is_manager(role) => clan_err::NO_PRIORITY,
                        Some(_) => {
                            let me = actor(self)?;
                            if self.store.delete_clan_message(id, r.msg_id)? {
                                self.tell_clan(
                                    id,
                                    &me,
                                    ECLANPLAYERREFRESH_DELMESSAGE,
                                    r.msg_id.to_string(),
                                )?;
                                clan_err::SUCC
                            } else {
                                CLAN_ERR_INDEXINVALID
                            }
                        }
                    }
                };
                ZN2C_ResDelClanMsg {
                    result,
                    msg_id: r.msg_id,
                }
                .frame()?
            }
            // TGUI_TeamMemberList.ReqBanCommons compares script posts, not
            // role IDs. TGOnlineTeamRoom.Res[Cancel]BanSpeech returns ObjUin.
            C2ZN_ReqForbidChat::CMD | C2ZN_ReqCancelForbidChat::CMD => {
                let mute = cmd == C2ZN_ReqForbidChat::CMD;
                let (sender, obj_uin) = if mute {
                    let r: C2ZN_ReqForbidChat = decode(body)?;
                    (r.uin, r.obj_uin)
                } else {
                    let r: C2ZN_ReqCancelForbidChat = decode(body)?;
                    (r.uin, r.obj_uin)
                };
                let result = if !owner(sender) {
                    denied
                } else {
                    match self.member_of(id, uin32(obj_uin))? {
                        Some(mut target) if post(role).0 < post(target.role).0 => {
                            let me = actor(self)?;
                            self.store.mute_clan_member(target.uin, mute)?;
                            target.muzzled = mute;
                            let kind = if mute {
                                ECLANPLAYERREFRESH_MUZZLED
                            } else {
                                ECLANPLAYERREFRESH_CANCLEMUZZLED
                            };
                            self.refresh_members(id, kind, &target, Some(&me), &[])?;
                            clan_err::SUCC
                        }
                        _ => clan_err::NO_PRIORITY,
                    }
                };
                if mute {
                    ZN2C_ResForbidChat { result, obj_uin }.frame()?
                } else {
                    ZN2C_ResCancelForbidChat { result, obj_uin }.frame()?
                }
            }
            C2ZN_ReqRecruitPlayerList::CMD => {
                let _: C2ZN_ReqRecruitPlayerList = decode(body)?;
                self.recruits(allowed)?
            }
            // TGOnlineTeamData.EnterNewString, OnChangeSafeCode and
            // OnResResetSafeCode. Return only the caller's successful input.
            C2ZN_ReqModClanSafeCode::CMD => {
                let r: C2ZN_ReqModClanSafeCode = decode(body)?;
                let result = if !allowed {
                    denied
                } else if !code_valid(&r.new_safe_code)
                    || !self.store.clan_code_matches(id, &r.old_safe_code)?
                {
                    clan_err::SAFECODE_ERROR
                } else {
                    self.store.set_clan_code(id, &r.new_safe_code)?;
                    clan_err::SUCC
                };
                ZN2C_ResModClanSafeCode {
                    result,
                    new_safe_code: if result == clan_err::SUCC {
                        r.new_safe_code
                    } else {
                        String::new()
                    },
                }
                .frame()?
            }
            C2ZN_ReqFindBackClanSafeCode::CMD => {
                let r: C2ZN_ReqFindBackClanSafeCode = decode(body)?;
                let mut result = denied;
                if allowed && let Some(clan) = self.store.clan(id)? {
                    result = mail_error(&clan, &r.certified_mail);
                    // OnlineRequest_ResetSafeCode supplies only mail + code.
                    if r.creat_date != 0 && r.creat_date != yyyymmdd(clan.created_at) {
                        result = CLAN_ERR_CERTIFIED_MAIL_ERROR
                    }
                    if result == clan_err::SUCC {
                        if code_valid(&r.new_safecode) {
                            self.store.set_clan_code(id, &r.new_safecode)?
                        } else {
                            result = clan_err::SAFECODE_ERROR
                        }
                    }
                }
                ZN2C_ResFindBackClanSafeCode {
                    result: result as u16,
                    new_safecode: if result == clan_err::SUCC {
                        r.new_safecode
                    } else {
                        String::new()
                    },
                }
                .frame()?
            }
            // TGOnlineTeamData.OnResChangeCertifiedEmail echoes the new address.
            // EnterNewString passes NEW then OLD to the
            // native ChangeCertifiedEmail. TDR names the fields in reverse order.
            C2ZN_ReqModClanCertifiedMail::CMD => {
                let r: C2ZN_ReqModClanCertifiedMail = decode(body)?;
                let mut result = denied;
                if allowed && let Some(mut clan) = self.store.clan(id)? {
                    result = mail_error(&clan, &r.old_certified_mail);
                    if result == clan_err::SUCC {
                        if r.new_certified_mail.chars().count() < 5
                            || !clean(&r.new_certified_mail)
                            || !r.new_certified_mail.contains('@')
                        {
                            result = CLAN_ERR_CERTIFIED_MAIL_ERROR
                        } else {
                            clan.certified_mail = r.new_certified_mail.clone();
                            self.store.update_clan(&clan)?;
                        }
                    }
                }
                ZN2C_ResModClanCertifiedMail {
                    result: result as u16,
                    new_certified_mail: if result == clan_err::SUCC {
                        r.new_certified_mail
                    } else {
                        String::new()
                    },
                }
                .frame()?
            }
            // TGOnlineTeamData.EnterInputString, OnChangeTeamName. The
            // serialized Default__TGOnlineTeamData.TeamCostRateMapping has
            // TeamNameCostRate=10 TP per current member (not capacity).
            C2ZN_ReqModClanName::CMD => {
                let r: C2ZN_ReqModClanName = decode(body)?;
                let name = r.new_clan_name;
                let result = if !allowed || (role != clan_role::CAPTAIN && r.safe_code.is_empty()) {
                    denied
                } else if !self.store.clan_code_matches(id, &r.safe_code)? {
                    clan_err::SAFECODE_ERROR
                } else if !(4..=16).contains(&name.chars().count())
                    || !valid_nickname(&name)
                    || self.store.clan_by_name(&name)?.is_some()
                {
                    clan_err::NAME_FAIL
                } else {
                    let me = actor(self)?;
                    let cost = Cost {
                        tp: 10 * u32::from(self.store.clan_member_count(id)?),
                        ..Default::default()
                    };
                    let (result, updates) = self.pay_clan(
                        c,
                        id,
                        Purchase::Rename(&name),
                        cost,
                        CLAN_ERR_MODNAME_NO_MONEY,
                    )?;
                    if result == clan_err::SUCC {
                        self.tell_clan(id, &me, ECLANPLAYERREFRESH_MODCLANNAME, name.clone())?;
                        tail = updates;
                    }
                    result
                };
                ZN2C_ResModClanName {
                    result,
                    new_clan_name: name,
                }
                .frame()?
            }
            // GfxMovie_TeamRoom.ReqTeamLeaveMessage: post before ViceTeamLeader,
            // >1 member, SendMessagePerMoney=50 GP per other member.
            // GfxMovie_LeaveMessage.OnOK / OnResTeamLeaderNotice.
            C2ZN_ReqClanCaptainNotice::CMD => {
                let r: C2ZN_ReqClanCaptainNotice = decode(body)?;
                let day = yyyymmdd(now);
                let limit = MAX_CLAN_CAPTIAN_NOTICE_DAILY_COUNT;
                let result = if !owner(r.uin) {
                    denied
                } else if !clean(&r.content) {
                    CLAN_ERR_FAIL_DIRTY_MSG
                } else if c
                    .last_clan_notice
                    .as_ref()
                    .is_some_and(|(clan, seq, text)| {
                        *clan == id && *seq == req.seq && text == &r.content
                    })
                {
                    clan_err::SUCC
                } else if self.store.notice_count(id, day)? >= limit {
                    CLAN_ERR_EXCEEDS_MAX_NOTICE_COUNT
                } else {
                    let count = self.store.clan_member_count(id)?;
                    if count <= 1 {
                        CLAN_ERR_INVALID_MEMBER_COUNT
                    } else {
                        let me = actor(self)?;
                        let cost = Cost {
                            gp: 50 * u32::from(count - 1),
                            ..Default::default()
                        };
                        let (result, updates) = self.pay_clan(
                            c,
                            id,
                            Purchase::Notice { day, limit },
                            cost,
                            CLAN_ERR_NOTICE_NOT_ENOUGH_MONEY,
                        )?;
                        if result == clan_err::SUCC {
                            c.last_clan_notice = Some((id, req.seq, r.content.clone()));
                            self.tell_clan(id, &me, ECLANPLAYERREFRESH_CAPTAINNOTICE, r.content)?;
                            tail = updates;
                        }
                        result
                    }
                };
                ZN2C_ResClanCaptainNotice {
                    result,
                    uin: uin.into(),
                }
                .frame()?
            }
            // TeamRoom.ExpansionTeamPanel -> GfxMovie_TeamRoom.ReqExtendTeam
            // -> TGUI_TeamMemberList.ReqExtendTeam. TGame 0x156242c..0x156247d
            // sends B025 with the absolute total. TGOnlineTeamData.OnResExtendTeam
            // applies that total on CLAN_ERR_SUCC. TGOnlineShopData.bCheckEnoughMoney
            // identifies GfxMovie_TeamRoom.OnConfigUI's GamePoint as TP.
            C2ZN_ReqExpandClan::CMD => {
                let r: C2ZN_ReqExpandClan = decode(body)?;
                let total = r.total_player_count;
                let result = if !owner(r.uin) {
                    denied
                } else if let Some(clan) = self.store.clan(id)? {
                    let previous = clan.max_members;
                    if total <= previous || usize::from(total) > MAX_CLAN_PLAYERS_COUNT {
                        CLAN_ERR_INVALID_MEMBER_COUNT
                    } else if clan.dismiss_at != 0 {
                        clan_err::FAIL
                    } else if let Some(tp) = self.catalog.gamedata.expansion_cost(previous, total) {
                        let (result, updates) = self.pay_clan(
                            c,
                            id,
                            Purchase::Expand {
                                previous,
                                total,
                                role,
                            },
                            Cost {
                                tp,
                                ..Default::default()
                            },
                            CLAN_ERR_EXPAND_NO_MONEY,
                        )?;
                        tail = updates;
                        result
                    } else {
                        // NOT DERIVED: unknown movie revision. Never debit without a quote.
                        CLAN_ERR_EXPAND_NO_MONEY
                    }
                } else {
                    clan_err::NO_CLAN
                };
                ZN2C_ResExpandClan {
                    result,
                    total_player_count: r.total_player_count,
                }
                .frame()?
            }
            // GfxMovie_TeamBadgeSystem.ReqConfirmBuyBadge sends one purchase.
            // TGOnlineTeamData.OnResBuyBadge uses SHOP errors and CLAN success.
            C2ZN_ReqBuyClanBadge::CMD => {
                let r: C2ZN_ReqBuyClanBadge = decode(body)?;
                let result = if !owner(r.uin) {
                    denied
                } else if let [line] = r.commodity_list.as_slice() {
                    match badge_offer(&self.catalog, line, r.pay_type) {
                        Err(error) => i32::from(error),
                        Ok((item, kind)) => {
                            let me = actor(self)?;
                            let cost = Cost {
                                gp: 1,
                                ..Default::default()
                            };
                            let (result, updates) = self.pay_clan(
                                c,
                                id,
                                Purchase::Badge {
                                    item,
                                    kind,
                                    now,
                                    commodity: line.commodity_id,
                                },
                                cost,
                                i32::from(err::SHOP_NOTENOUGHMONEY),
                            )?;
                            if result == clan_err::SUCC {
                                tail = updates;
                                tail.push(self.badge_frame(id, false)?);
                                self.tell_clan(
                                    id,
                                    &me,
                                    ECLANPLAYERREFRESH_BUYBADGE,
                                    String::new(),
                                )?;
                            }
                            result
                        }
                    }
                } else {
                    i32::from(err::SHOP_COMMODITY_NOTEXIST)
                };
                ZN2C_ResBuyClanBadge { result }.frame()?
            }
            // TGOnlineTeamData.OnResBadgeRenew: every PH badge has a single
            // permanent period. A client-supplied GID cannot create a timed one.
            C2ZN_ReqBadgeAddAvaildPeriod::CMD => {
                let _: C2ZN_ReqBadgeAddAvaildPeriod = decode(body)?;
                ZN2C_ResBadgeAddAvaildPeriod {
                    result: if allowed {
                        i32::from(err::SHOP_COMMODITY_PERIODINVALID)
                    } else {
                        denied
                    },
                }
                .frame()?
            }
            // GfxMovie_TeamBadgeSystem.ReqSetBadge checks bBuyed by slot.
            // TGOnlineTeamData.OnResSetBadge and OnNotifyBadgePropsBadge.
            C2ZN_ReqSetClanBadge::CMD => {
                let r: C2ZN_ReqSetClanBadge = decode(body)?;
                let result = if !owner(r.uin) {
                    denied
                } else {
                    let items = [r.packed_icn, r.packed_frm, r.packed_bkg];
                    let rows = self.store.clan_badges(id)?;
                    if r.count > MAX_CLAN_BADGE_PACK_PROP_COUNT
                        || !items.iter().enumerate().all(|(i, &v)| {
                            v == 0
                                || v == -1
                                || rows.iter().any(|b| b.item == v && b.kind as usize == i)
                        })
                    {
                        clan_err::FAIL
                    } else {
                        let me = actor(self)?;
                        self.store.pack_clan_badges(id, items)?;
                        // OnNotifyBadgePropsBadge(Badge_UpdatePacked) is the
                        // handler that actually reads the three changed slots.
                        let packed = self.badge_frame(id, true)?;
                        for member in self.store.clan_members(id)? {
                            if member.uin != uin && self.online.contains(&member.uin) {
                                self.rooms.push(member.uin, packed.clone());
                            }
                        }
                        tail.push(packed);
                        self.tell_clan(id, &me, ECLANPLAYERREFRESH_SETBADGE, String::new())?;
                        clan_err::SUCC
                    }
                };
                ZN2C_ResSetClanBadge { result }.frame()?
            }
            // GfxMovie_TeamRoom.PrayBtnClicked / OnResTeamPray. TGTeamSystem.int
            // PrayHelpTip supplies tier rewards and days. NOT DERIVED: trusted
            // personal reputation and NextTeamPrayTime. Never pay the placeholder level.
            C2ZN_ReqPray::CMD => {
                let r: C2ZN_ReqPray = decode(body)?;
                let result = if owner(r.uin) { clan_err::FAIL } else { denied };
                ZN2C_ResPray {
                    result: result as u16,
                    next_pray_time: 0,
                }
                .frame()?
            }
            // GfxMovie_TeamDataRecord.OnResGetSelfReputationList reads self
            // history. TDR encodes five fixed records even with no awards.
            C2ZN_ReqPlayerCtrbList::CMD => {
                let _: C2ZN_ReqPlayerCtrbList = decode(body)?;
                let result = if allowed { clan_err::SUCC } else { denied };
                ZN2C_ResPlayerCtrbList {
                    result: result as u16,
                    player_ctrb: PlayerCtrbList {
                        uin: uin.into(),
                        ..Default::default()
                    },
                }
                .frame()?
            }
            _ => return Err(ZoneError::Unhandled(cmd)),
        };
        tail.insert(0, reply);
        Ok(tail)
    }
}

// UTGame.u Default__TGFPSCommodityLibrary.RawCommodityDatas, all 40 SaleType
// 10 rows. TGOnlineTeamData.GetBadgeCommodityList maps subtypes 0/1/2 to
// logo/frame/background. GfxMovie_TeamBadgeSystem.GetBadgeCommodityPrice
// calls TGOnlineShopData.GetCommonPrice (100% rebate factor on every row).
// Reject catalog drift, unrelated shop items and client price overrides.
fn badge_offer(
    catalog: &af_catalog::Catalog,
    line: &af_proto::ShopCommodity,
    pay: u16,
) -> std::result::Result<(i32, u8), u16> {
    let id = line.commodity_id;
    let (item, kind) = match id {
        200032..=200041 => (200001 + (id - 200032), 1),
        200042..=200051 => (210001 + (id - 200042), 0),
        200052..=200061 => (220001 + (id - 200052), 2),
        200221..=200230 => (210011 + (id - 200221), 0),
        _ => return Err(err::SHOP_COMMODITY_NOTEXIST),
    };
    let row = catalog.commodity(id).ok_or(err::SHOP_COMMODITY_NOTEXIST)?;
    if row.item_ids != [item]
        || row.currency != af_catalog::Currency::Gp
        || row.prices != [1]
        || row.periods != [-1]
    {
        return Err(err::SHOP_COMMODITY_OFFSALE);
    }
    if line.price_index != 0 {
        return Err(err::SHOP_COMMODITY_PERIODINVALID);
    }
    if pay != live::PAY_GP {
        return Err(err::SHOP_PAYTYPE_INVALID);
    }
    // ResShowTeamBadges tests TeamLevel + 1 against BadgeBuyLimit.
    if row.buy_grade > i32::from(record().level) + 1 {
        return Err(err::SHOP_LEVEL_LESS);
    }
    Ok((item, kind))
}

#[cfg(test)]
mod tests;
