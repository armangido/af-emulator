//! Clans ("Team" in the PH client UI): create, look up, join, approve, invite, roles, quit,
//! transfer, dismiss, bulletin, introduction and the lists the clan page asks for.
//!
//! Layouts and IDs come from PH's `proto_c2zn.tdr` (`af_proto::clan`). Which request the client
//! sends when, and which result codes it expects, were read from the game's own UnrealScript
//! source stored in `UTGame.u` / `TGameGfxUI.u` (`TGOnlineTeamRoom`, `TGOnlineTeamData`,
//! `GfxMovie_TeamRoom`): e.g. a join answers `CLAN_ERR_SUCC_JOIN` for a public clan and
//! `CLAN_ERR_SUCC_APPROVE` when the captain must approve, and opening the clan page sends
//! B009 (details) and B069 (team groups), then B02D (bulletin) and B050 (badges).
//!
//! Inferred, not read from the game:
//! * `ClanMembersInfo.Status` uses the client's `FriendStateType` (0 offline, 1 online);
//! * a dismissal takes effect at once (the game has a cancel step, B03B, which then finds no clan);
//! * new clans hold 50 players and recruit with approval (`ECLANRECRUITTYPE_CHECK`);
//! * in `ZN2C_NtfRefreshPlayer`, PlayerInfoA is the player the change is about, PlayerInfoB the one
//!   who made it.

pub mod extra;

use std::collections::HashSet;

use af_proto::clan::*;
use af_proto::{Message, TdrStruct};
use af_store::{Clan, ClanMember};
use af_tdr::TdrDateTime;
use af_tdr::frame::{AppFrame, ClientFrame};

use crate::lobby::{Client, valid_nickname};
use crate::{Result, ZoneError, ZoneService};

/// Commands handled here.
pub const CLAN_HANDLED: &[u16] = &[
    C2ZN_ReqCreateClan::CMD,
    C2ZN_ReqVerifyClanName::CMD,
    C2ZN_ReqSearchClanByName::CMD,
    C2ZN_ReqRecruitList::CMD,
    C2ZN_ReqPublishRecruit::CMD,
    C2ZN_ReqClanDetail::CMD,
    C2ZN_ReqClanMembers::CMD,
    C2ZN_ReqClanCommon::CMD,
    C2ZN_ReqJoinClan::CMD,
    C2ZN_ReqApproveList::CMD,
    C2ZN_ReqApproveJoin::CMD,
    C2ZN_ReqConfirmJoin::CMD,
    C2ZN_ReqInviteJoin::CMD,
    C2ZN_ReqFireClanPlayer::CMD,
    C2ZN_ReqPromoteClanPlayer::CMD,
    C2ZN_ReqDemoteClanPlayer::CMD,
    C2ZN_NtfQuitClan::CMD,
    C2ZN_ReqTransferAdmin::CMD,
    C2ZN_ReqClanPost::CMD,
    C2ZN_ReqUpdateClanPost::CMD,
    C2ZN_ReqDismissClan::CMD,
    C2ZN_ReqCancelDismissClan::CMD,
    C2ZN_ReqPlayerClanName::CMD,
    C2ZN_ReqModClanIntroduction::CMD,
    C2ZN_ReqSubteams::CMD,
    C2ZN_ReqClanGroupList::CMD,
    C2ZN_ReqClanBadge::CMD,
    C2ZN_ReqClanBadgeList::CMD,
    C2ZN_ReqClanMsg::CMD,
    C2ZN_ReqClanNews::CMD,
    C2ZN_ReqClanRankList::CMD,
];

/// Capacity of a new clan (inferred).
pub const NEW_CLAN_MAX_MEMBERS: u16 = 50;
const STATUS_OFFLINE: u8 = 0;
const STATUS_ONLINE: u8 = 1;

fn is_manager(role: u8) -> bool {
    matches!(role, clan_role::CAPTAIN | clan_role::VICECAPTAIN)
}

/// `CreateTime` is a date written as a number, 19000101 style.
fn yyyymmdd(ts: i64) -> i32 {
    let d = TdrDateTime::from_unix_utc(ts);
    i32::from(d.year) * 10_000 + i32::from(d.month) * 100 + i32::from(d.day)
}

fn record() -> ClanRecord {
    ClanRecord { level: 1, ..Default::default() }
}

fn decode<T: TdrStruct>(body: &[u8]) -> Result<T> {
    T::from_bytes(body).map_err(|source| ZoneError::Decode { name: T::SPEC.name, source })
}

fn uin32(v: u64) -> u32 {
    u32::try_from(v).unwrap_or(0)
}

impl ZoneService {
    pub(crate) fn clan_player(&self, m: &ClanMember) -> ClanPlayer {
        let now = self.now();
        ClanPlayer {
            uin: u64::from(m.uin),
            nickname: m.nickname.clone(),
            role: m.role,
            last_login_date: TdrDateTime::from_unix_utc(if self.online.contains(&m.uin) { now } else { m.joined_at }),
            join_clan_time: TdrDateTime::from_unix_utc(m.joined_at),
            muzzled: u8::from(m.muzzled),
            prestige_level: 1,
            ..Default::default()
        }
    }

    fn member_of(&self, clan_id: u64, uin: u32) -> Result<Option<ClanMember>> {
        Ok(self.store.clan_members(clan_id)?.into_iter().find(|m| m.uin == uin))
    }

    fn detailed(&self, c: &Clan) -> Result<ClanDetailedInfo> {
        let [packed_icn, packed_frm, packed_bkg] = self.packed_badges(c.id)?;
        Ok(ClanDetailedInfo {
            clanid: c.id,
            clan_name: c.name.clone(),
            max_members: c.max_members,
            packed_icn,
            packed_bkg,
            packed_frm,
            clan_record: record(),
            introduction: c.introduction.clone(),
            recruit_type: c.recruit_type,
            level_limit: c.level_limit,
            count: self.store.clan_member_count(c.id)?,
            create_time: yyyymmdd(c.created_at),
            ..Default::default()
        })
    }

    fn common(&self, c: &Clan) -> Result<ClanCommonInfo> {
        let [packed_icn, packed_frm, packed_bkg] = self.packed_badges(c.id)?;
        Ok(ClanCommonInfo {
            clan_id: c.id,
            clan_name: c.name.clone(),
            captain_id: u64::from(c.captain_uin),
            max_members: c.max_members,
            cur_members: self.store.clan_member_count(c.id)?,
            packed_icn,
            packed_bkg,
            packed_frm,
            clan_record: record(),
            recruit_type: c.recruit_type,
            level_limit: c.level_limit,
            introduction: c.introduction.clone(),
            create_time: yyyymmdd(c.created_at),
            ..Default::default()
        })
    }

    /// Tell the online members of `clan_id` (except `skip`) that a member changed.
    fn refresh_members(&mut self, clan_id: u64, kind: u8, a: &ClanMember, b: Option<&ClanMember>, skip: &[u32]) -> Result<()> {
        let ntf = ZN2C_NtfRefreshPlayer {
            player_info_a: self.clan_player(a),
            player_info_b: b.map(|b| self.clan_player(b)).unwrap_or_default(),
            refresh_type: kind,
            ..Default::default()
        }
        .frame()?;
        let targets: HashSet<u32> = self.store.clan_members(clan_id)?.iter().map(|m| m.uin).chain(std::iter::once(a.uin)).collect();
        for u in targets {
            if !skip.contains(&u) && self.online.contains(&u) {
                self.rooms.push(u, ntf.clone());
            }
        }
        Ok(())
    }

    fn me(&self, c: &Client) -> ClanMember {
        ClanMember {
            uin: c.uin,
            nickname: c.session.as_ref().and_then(|s| s.state.nickname.clone()).unwrap_or_default(),
            role: clan_role::PLAYER,
            joined_at: self.now(),
            muzzled: false,
        }
    }

    pub fn handle_clan(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let body = &req.frame.body;
        let uin = c.uin;
        let now = self.now();
        let mine = self.store.clan_of(uin)?;
        let one = |m: &dyn Fn() -> Result<AppFrame>| -> Result<Vec<AppFrame>> { Ok(vec![m()?]) };
        match req.frame.cmd {
            C2ZN_ReqCreateClan::CMD => {
                let r: C2ZN_ReqCreateClan = decode(body)?;
                let name = r.clan_name.trim().to_string();
                let result = if mine.is_some() {
                    clan_err::HAVE_CLAN
                } else if !valid_nickname(&name) {
                    clan_err::NAME_FAIL
                } else {
                    let clan = Clan {
                        name: name.clone(),
                        captain_uin: uin,
                        max_members: NEW_CLAN_MAX_MEMBERS,
                        recruit_type: recruit_type::CHECK,
                        certified_mail: r.certified_mail,
                        created_at: now,
                        ..Default::default()
                    };
                    match self.store.create_clan_with_code(&clan, clan_role::CAPTAIN, &r.safe_code)? {
                        Some(id) => {
                            self.social_achievements(uin)?;
                            eprintln!("[af-server] B001 uin={uin} created clan {id} {name:?}");
                            clan_err::SUCC
                        }
                        None => clan_err::ALREADY_EXIST,
                    }
                };
                one(&|| Ok(ZN2C_ResCreateClan { result, clan_name: name.clone() }.frame()?))
            }
            C2ZN_ReqVerifyClanName::CMD => {
                let r: C2ZN_ReqVerifyClanName = decode(body)?;
                let name = r.clan_name.trim().to_string();
                let result = if !valid_nickname(&name) {
                    clan_err::NAME_FAIL
                } else if self.store.clan_by_name(&name)?.is_some() {
                    clan_err::ALREADY_EXIST
                } else {
                    clan_err::SUCC
                };
                one(&|| Ok(ZN2C_ResVerifyClanName { result, clan_name: r.clan_name.clone() }.frame()?))
            }
            C2ZN_ReqSearchClanByName::CMD => {
                let r: C2ZN_ReqSearchClanByName = decode(body)?;
                let want = r.clan_name.trim().to_lowercase();
                let found: Vec<Clan> = self.store.clans()?.into_iter().filter(|c| c.name.to_lowercase().contains(&want)).take(36).collect();
                let mut res = ZN2C_ResSearchClanByName { result: clan_err::SUCC, search_name: r.clan_name, count: found.len() as u8, clan_scale_type: r.clan_scale_type, ..Default::default() };
                for c in &found {
                    res.clan_id.push(c.id);
                    res.record.push(record());
                    res.clan_name.push(c.name.clone());
                    res.captain_name.push(self.store.nickname_of(c.captain_uin)?.unwrap_or_default());
                    res.cur_members.push(self.store.clan_member_count(c.id)?);
                    res.max_members.push(c.max_members);
                    res.clan_introduction.push(c.introduction.clone());
                    res.recruit_type.push(c.recruit_type);
                }
                Ok(vec![res.frame()?])
            }
            C2ZN_ReqClanRankList::CMD => {
                let r: C2ZN_ReqClanRankList = decode(body)?;
                const PAGE: usize = 11; // MAX_CLAN_RANK_PAGE_COUNT
                let all = self.store.clans()?;
                let pages = all.len().div_ceil(PAGE).max(1);
                let page = (r.index as usize).min(pages - 1);
                let mut res = ZN2C_ResClanRankList { result: clan_err::SUCC, index: page as u32, page_count: pages as u32, clan_scale_type: r.clan_scale_type, ..Default::default() };
                for (i, c) in all.iter().enumerate().skip(page * PAGE).take(PAGE) {
                    res.clan_id.push(c.id);
                    res.record.push(ClanRecord { rank: i as u32 + 1, ..record() });
                    res.clan_name.push(c.name.clone());
                    res.captain_name.push(self.store.nickname_of(c.captain_uin)?.unwrap_or_default());
                    res.cur_members.push(self.store.clan_member_count(c.id)?);
                    res.max_members.push(c.max_members);
                    res.clan_introduction.push(c.introduction.clone());
                    res.recruit_type.push(c.recruit_type);
                }
                res.count = res.clan_id.len() as u8;
                Ok(vec![res.frame()?])
            }
            C2ZN_ReqRecruitList::CMD => {
                let r: C2ZN_ReqRecruitList = decode(body)?;
                const PAGE: usize = 15; // MAX_CLAN_RECRUIT_PAGE_COUNT
                let open: Vec<Clan> = self.store.clans()?.into_iter().filter(|c| c.recruit_type != recruit_type::PRIVATE).collect();
                let pages = open.len().div_ceil(PAGE).max(1);
                let page = usize::from(r.page_index).min(pages - 1);
                let list: Vec<ClanRecruitInfo> = open
                    .iter()
                    .skip(page * PAGE)
                    .take(PAGE)
                    .map(|c| ClanRecruitInfo {
                        clanid: c.id,
                        clan_name: c.name.clone(),
                        recruit_msg: c.recruit_msg.clone(),
                        recruit_time: TdrDateTime::from_unix_utc(c.recruit_time.max(c.created_at)),
                        recruit_type: c.recruit_type,
                        level_limit: c.level_limit,
                    })
                    .collect();
                Ok(vec![ZN2C_ResRecruitList { result: clan_err::SUCC, page_count: pages as u16, page_index: page as u16, count: list.len() as u8, recruit_list: list }.frame()?])
            }
            C2ZN_ReqPublishRecruit::CMD => {
                let r: C2ZN_ReqPublishRecruit = decode(body)?;
                let result = match mine {
                    Some((id, role)) if is_manager(role) => {
                        let mut clan = self.store.clan(id)?.expect("member's clan");
                        clan.recruit_type = r.recruit_type.clamp(recruit_type::PUBLIC, recruit_type::PRIVATE);
                        clan.level_limit = r.level_limit;
                        clan.recruit_msg = r.recruit_msg;
                        clan.recruit_time = now;
                        self.store.update_clan(&clan)?;
                        clan_err::SUCC
                    }
                    Some(_) => clan_err::NO_PRIORITY,
                    None => clan_err::NO_CLAN,
                };
                one(&|| Ok(ZN2C_ResPublishRecruit { result, publish_type: r.publish_type }.frame()?))
            }
            C2ZN_ReqClanDetail::CMD => {
                let res = match mine {
                    Some((id, _)) => match self.store.clan(id)? {
                        Some(clan) => ZN2C_ResClanDetail { result: clan_err::SUCC, clan_detailed_info: self.detailed(&clan)? },
                        None => ZN2C_ResClanDetail { result: clan_err::NO_CLAN, ..Default::default() },
                    },
                    None => ZN2C_ResClanDetail { result: clan_err::NO_CLAN, ..Default::default() },
                };
                Ok(vec![res.frame()?])
            }
            C2ZN_ReqClanCommon::CMD => {
                let r: C2ZN_ReqClanCommon = decode(body)?;
                let res = match self.store.clan(r.clan_id)? {
                    Some(clan) => ZN2C_ResClanCommon {
                        result: clan_err::SUCC,
                        clan_common_info: self.common(&clan)?,
                        captain_uin: u64::from(clan.captain_uin),
                        captain_name: self.store.nickname_of(clan.captain_uin)?.unwrap_or_default(),
                    },
                    None => ZN2C_ResClanCommon { result: clan_err::NO_CLAN, ..Default::default() },
                };
                Ok(vec![res.frame()?])
            }
            C2ZN_ReqClanMembers::CMD => {
                let r: C2ZN_ReqClanMembers = decode(body)?;
                let Some((id, _)) = mine else {
                    return Ok(vec![ZN2C_ResClanMembers { result: clan_err::NO_CLAN, is_all: r.is_all, ..Default::default() }.frame()?]);
                };
                let members = self.store.clan_members(id)?;
                let chunks: Vec<&[ClanMember]> = if members.is_empty() { vec![&[][..]] } else { members.chunks(MAX_CLAN_PLAYERS_BATCHCOUNT).collect() };
                let last = chunks.len() - 1;
                let mut out = Vec::new();
                for (i, chunk) in chunks.into_iter().enumerate() {
                    // PackageFlag: bit 0 first packet, bit 1 last packet.
                    let flag = u8::from(i == 0) | (u8::from(i == last) << 1);
                    let info = ClanMembersInfo {
                        count: chunk.len() as u16,
                        clan_player_info: chunk.iter().map(|m| self.clan_player(m)).collect(),
                        status: chunk.iter().map(|m| if self.online.contains(&m.uin) { STATUS_ONLINE } else { STATUS_OFFLINE }).collect(),
                        next_level_prestige: vec![0; chunk.len()],
                    };
                    out.push(ZN2C_ResClanMembers { result: clan_err::SUCC, is_all: r.is_all, total_count: members.len() as i16, package_flag: flag, member_info: info }.frame()?);
                }
                Ok(out)
            }
            C2ZN_ReqJoinClan::CMD => {
                let r: C2ZN_ReqJoinClan = decode(body)?;
                let clan = self.store.clan(r.clan_id)?;
                let (result, name) = match (&clan, mine) {
                    (_, Some(_)) => (clan_err::HAVE_CLAN, String::new()),
                    (None, _) => (clan_err::NO_CLAN, String::new()),
                    (Some(cl), None) if cl.recruit_type == recruit_type::PUBLIC => {
                        if self.store.add_clan_member(cl.id, uin, clan_role::PLAYER, now)? {
                            self.social_achievements(uin)?;
                            let me = self.me(c);
                            self.refresh_members(cl.id, refresh::ADD, &me, None, &[uin])?;
                            (clan_err::SUCC_JOIN, cl.name.clone())
                        } else {
                            (clan_err::FAIL_NO_HEADCOUNT, cl.name.clone())
                        }
                    }
                    (Some(cl), None) if cl.recruit_type == recruit_type::PRIVATE => (clan_err::FAIL_NO_RECRUIT, cl.name.clone()),
                    (Some(cl), None) => {
                        let me = self.me(c);
                        self.store.add_clan_request(cl.id, uin, &me.nickname, &r.join_msg, now)?;
                        (clan_err::SUCC_APPROVE, cl.name.clone())
                    }
                };
                eprintln!("[af-server] B013 uin={uin} join clan {} => {result:#x}", r.clan_id);
                one(&|| Ok(ZN2C_ResJoinClan { result, clan_id: r.clan_id, clan_name: name.clone(), ..Default::default() }.frame()?))
            }
            C2ZN_ReqApproveList::CMD => {
                let res = match mine {
                    Some((id, role)) if is_manager(role) => {
                        let list: Vec<ClanApproveInfo> = self
                            .store
                            .clan_requests(id)?
                            .into_iter()
                            .take(100)
                            .map(|q| ClanApproveInfo {
                                clan_id: q.clan_id,
                                req_msg_id: q.id,
                                req_uin: u64::from(q.uin),
                                req_nickname: q.nickname,
                                req_time: q.at,
                                msg_content: q.msg.bytes().take(80).map(|b| b as i8).collect(),
                            })
                            .collect();
                        ZN2C_ResApproveList { result: clan_err::SUCC, count: list.len() as u16, clan_approve_list: list }
                    }
                    Some(_) => ZN2C_ResApproveList { result: clan_err::NO_PRIORITY, ..Default::default() },
                    None => ZN2C_ResApproveList { result: clan_err::NO_CLAN, ..Default::default() },
                };
                Ok(vec![res.frame()?])
            }
            C2ZN_ReqApproveJoin::CMD => {
                let r: C2ZN_ReqApproveJoin = decode(body)?;
                let mut out = Vec::new();
                for p in r.player_info_list.iter().take(usize::from(r.count)) {
                    let who = uin32(p.req_uin);
                    let result = match mine {
                        Some((id, role)) if is_manager(role) => {
                            let clan = self.store.clan(id)?.expect("member's clan");
                            if !self.store.remove_clan_request(id, who)? {
                                clan_err::FAIL
                            } else if p.is_agree == 0 {
                                self.notify_approval(who, &clan, false)?;
                                clan_err::SUCC
                            } else if self.store.clan_of(who)?.is_some() {
                                clan_err::HAVE_CLAN
                            } else if self.store.add_clan_member(id, who, clan_role::PLAYER, now)? {
                                self.social_achievements(who)?;
                                self.notify_approval(who, &clan, true)?;
                                let joined = self.member_of(id, who)?.expect("just added");
                                let me = self.member_of(id, uin)?.unwrap_or_else(|| self.me(c));
                                self.refresh_members(id, refresh::ADD, &joined, Some(&me), &[uin])?;
                                clan_err::SUCC
                            } else {
                                clan_err::FAIL_NO_HEADCOUNT
                            }
                        }
                        Some(_) => clan_err::NO_PRIORITY,
                        None => clan_err::NO_CLAN,
                    };
                    out.push(ZN2C_ResApproveJoin { result, req_uin: p.req_uin, req_msg_id: p.req_msg_id }.frame()?);
                }
                Ok(out)
            }
            C2ZN_ReqInviteJoin::CMD => {
                let r: C2ZN_ReqInviteJoin = decode(body)?;
                let who = uin32(r.invited_uin);
                let error_code = match mine {
                    Some((id, role)) if extra::can_recruit(role) => {
                        if !self.online.contains(&who) {
                            clan_err::INVITE_NO_ONLINE
                        } else if self.store.clan_of(who)?.is_some() {
                            clan_err::HAVE_CLAN
                        } else {
                            let clan = self.store.clan(id)?.expect("member's clan");
                            let invite = self.store.add_clan_invite(id, who, now)?;
                            let ntf = ZN2C_NtfInviteJoinClan { clan_id: id, clan_name: clan.name, invite_id: invite }.frame()?;
                            self.rooms.push(who, ntf);
                            clan_err::SUCC
                        }
                    }
                    Some(_) => clan_err::NO_PRIORITY,
                    None => clan_err::NO_CLAN,
                };
                one(&|| Ok(ZN2C_ResInviteJoin { invited_uin: r.invited_uin, error_code }.frame()?))
            }
            C2ZN_ReqConfirmJoin::CMD => {
                let r: C2ZN_ReqConfirmJoin = decode(body)?;
                let invited = self.store.take_clan_invite(r.invite_id, uin)?;
                let clan = match invited {
                    Some(id) if id == r.clan_id => self.store.clan(id)?,
                    _ => None,
                };
                let (result, name) = match clan {
                    None => (clan_err::FAIL, String::new()),
                    Some(cl) if r.is_agree == 0 => (clan_err::DISAGREE_SUCCESS, cl.name),
                    Some(_) if mine.is_some() => (clan_err::HAVE_CLAN, String::new()),
                    Some(cl) => {
                        if self.store.add_clan_member(cl.id, uin, clan_role::PLAYER, now)? {
                            self.social_achievements(uin)?;
                            let me = self.me(c);
                            self.refresh_members(cl.id, refresh::ADD, &me, None, &[uin])?;
                            (clan_err::SUCC, cl.name)
                        } else {
                            (clan_err::FAIL_NO_HEADCOUNT, cl.name)
                        }
                    }
                };
                one(&|| Ok(ZN2C_ResConfirmJoin { result, clan_id: r.clan_id, clan_name: name.clone(), ..Default::default() }.frame()?))
            }
            C2ZN_ReqFireClanPlayer::CMD => {
                let r: C2ZN_ReqFireClanPlayer = decode(body)?;
                let who = uin32(r.obj_uin);
                let mut nickname = String::new();
                let result = match mine {
                    Some((id, role)) if is_manager(role) => match self.member_of(id, who)? {
                        Some(t) if t.role > role => {
                            nickname = t.nickname.clone();
                            self.store.remove_clan_member(who)?;
                            let me = self.member_of(id, uin)?.unwrap_or_else(|| self.me(c));
                            self.refresh_members(id, refresh::FIRE, &t, Some(&me), &[uin])?;
                            clan_err::SUCC
                        }
                        Some(_) => clan_err::NO_PRIORITY,
                        None => clan_err::FAIL,
                    },
                    Some(_) => clan_err::NO_PRIORITY,
                    None => clan_err::NO_CLAN,
                };
                one(&|| Ok(ZN2C_ResFireClanPlayer { result, obj_uin: r.obj_uin, nickname: nickname.clone(), fire_player_count: 0 }.frame()?))
            }
            C2ZN_ReqPromoteClanPlayer::CMD | C2ZN_ReqDemoteClanPlayer::CMD => {
                let promote = req.frame.cmd == C2ZN_ReqPromoteClanPlayer::CMD;
                let (obj, new_role) = if promote {
                    let r: C2ZN_ReqPromoteClanPlayer = decode(body)?;
                    (r.obj_uin, r.player_new_role)
                } else {
                    let r: C2ZN_ReqDemoteClanPlayer = decode(body)?;
                    (r.obj_uin, r.player_new_role)
                };
                let who = uin32(obj);
                let result = match mine {
                    // Only the captain appoints, and never a second captain (that is B027).
                    Some((id, clan_role::CAPTAIN)) if (clan_role::VICECAPTAIN..=clan_role::HONORARYCAPTAIN).contains(&new_role) => match self.member_of(id, who)? {
                        Some(t) if t.uin != uin => {
                            self.store.set_clan_role(who, new_role)?;
                            let t = ClanMember { role: new_role, ..t };
                            let me = self.member_of(id, uin)?.unwrap_or_else(|| self.me(c));
                            self.refresh_members(id, if promote { refresh::PROMOTE } else { refresh::DEMOTE }, &t, Some(&me), &[uin])?;
                            clan_err::SUCC
                        }
                        _ => clan_err::FAIL,
                    },
                    Some(_) => clan_err::NO_PRIORITY,
                    None => clan_err::NO_CLAN,
                };
                if promote {
                    one(&|| Ok(ZN2C_ResPromoteClanPlayer { result, obj_uin: obj }.frame()?))
                } else {
                    one(&|| Ok(ZN2C_ResDemoteClanPlayer { result, obj_uin: obj }.frame()?))
                }
            }
            C2ZN_NtfQuitClan::CMD => {
                let result = match mine {
                    None => clan_err::NO_CLAN,
                    Some((id, clan_role::CAPTAIN)) if self.store.clan_member_count(id)? > 1 => clan_err::NO_PRIORITY,
                    Some((id, role)) => {
                        let me = self.member_of(id, uin)?.unwrap_or_else(|| self.me(c));
                        if role == clan_role::CAPTAIN {
                            self.store.delete_clan(id)?;
                        } else {
                            self.store.remove_clan_member(uin)?;
                            self.refresh_members(id, refresh::LEAVE, &me, None, &[uin])?;
                        }
                        clan_err::SUCC
                    }
                };
                one(&|| Ok(ZN2C_ResQuitClan { result }.frame()?))
            }
            C2ZN_ReqTransferAdmin::CMD => {
                let r: C2ZN_ReqTransferAdmin = decode(body)?;
                let who = uin32(r.receiver_uin);
                let error_code = match mine {
                    Some((id, clan_role::CAPTAIN)) => {
                        if !self.store.clan_code_matches(id, &r.safe_code)? {
                            clan_err::SAFECODE_ERROR
                        } else if let Some(t) = self.member_of(id, who)?.filter(|t| t.uin != uin) {
                            self.store.set_clan_role(who, clan_role::CAPTAIN)?;
                            self.store.set_clan_role(uin, clan_role::VICECAPTAIN)?;
                            self.store.set_clan_captain(id, who)?;
                            let t = ClanMember { role: clan_role::CAPTAIN, ..t };
                            let me = ClanMember { role: clan_role::VICECAPTAIN, ..self.member_of(id, uin)?.unwrap_or_else(|| self.me(c)) };
                            self.refresh_members(id, refresh::TRANSFERADMIN, &t, Some(&me), &[])?;
                            clan_err::SUCC
                        } else {
                            clan_err::FAIL
                        }
                    }
                    Some(_) => clan_err::NO_PRIORITY,
                    None => clan_err::NO_CLAN,
                };
                one(&|| Ok(ZN2C_ResTransferAdmin { receiver_uin: r.receiver_uin, error_code }.frame()?))
            }
            C2ZN_ReqClanPost::CMD => {
                let res = match mine.map(|(id, _)| self.store.clan(id)).transpose()?.flatten() {
                    Some(clan) => ZN2C_ResClanPost { result: clan_err::SUCC, post_count: 1, post: clan.post },
                    None => ZN2C_ResClanPost { result: clan_err::NO_CLAN, ..Default::default() },
                };
                Ok(vec![res.frame()?])
            }
            C2ZN_ReqUpdateClanPost::CMD => {
                let r: C2ZN_ReqUpdateClanPost = decode(body)?;
                let result = match mine {
                    Some((id, role)) if is_manager(role) => {
                        let mut clan = self.store.clan(id)?.expect("member's clan");
                        clan.post = r.post;
                        self.store.update_clan(&clan)?;
                        let me = self.member_of(id, uin)?.unwrap_or_else(|| self.me(c));
                        self.refresh_members(id, refresh::UPDATEPOST, &me, None, &[uin])?;
                        clan_err::SUCC
                    }
                    Some(_) => clan_err::NO_PRIORITY,
                    None => clan_err::NO_CLAN,
                };
                one(&|| Ok(ZN2C_ResUpdateClanPost { result, post_index: r.post_index }.frame()?))
            }
            C2ZN_ReqModClanIntroduction::CMD => {
                let r: C2ZN_ReqModClanIntroduction = decode(body)?;
                let result = match mine {
                    Some((id, role)) if is_manager(role) => {
                        let mut clan = self.store.clan(id)?.expect("member's clan");
                        clan.introduction = r.introduction.clone();
                        self.store.update_clan(&clan)?;
                        clan_err::SUCC
                    }
                    Some(_) => clan_err::NO_PRIORITY,
                    None => clan_err::NO_CLAN,
                };
                one(&|| Ok(ZN2C_ResModClanIntroduction { result: result as u16, introduction: r.introduction.clone() }.frame()?))
            }
            C2ZN_ReqDismissClan::CMD => {
                let r: C2ZN_ReqDismissClan = decode(body)?;
                let error_code = match mine {
                    Some((id, clan_role::CAPTAIN)) => {
                        if !self.store.clan_code_matches(id, &r.safe_code)? {
                            clan_err::SAFECODE_ERROR
                        } else {
                            let me = self.member_of(id, uin)?.unwrap_or_else(|| self.me(c));
                            self.refresh_members(id, refresh::CLANDISMISS, &me, None, &[uin])?;
                            self.store.delete_clan(id)?;
                            eprintln!("[af-server] B039 uin={uin} dismissed clan {id}");
                            clan_err::SUCC
                        }
                    }
                    Some(_) => clan_err::NO_PRIORITY,
                    None => clan_err::NO_CLAN,
                };
                one(&|| Ok(ZN2C_ResDismissClan { error_code }.frame()?))
            }
            C2ZN_ReqCancelDismissClan::CMD => {
                // Dismissal is immediate here, so there is never one to cancel.
                let error_code = if mine.is_some() { clan_err::FAIL } else { clan_err::NO_CLAN };
                one(&|| Ok(ZN2C_ResCancelDismissClan { error_code }.frame()?))
            }
            C2ZN_ReqPlayerClanName::CMD => {
                let r: C2ZN_ReqPlayerClanName = decode(body)?;
                let uins: Vec<u64> = r.uins.iter().take(usize::from(r.count)).copied().collect();
                let mut names = Vec::with_capacity(uins.len());
                for u in &uins {
                    let name = match self.store.clan_of(uin32(*u))? {
                        Some((id, _)) => self.store.clan(id)?.map(|c| c.name).unwrap_or_default(),
                        None => String::new(),
                    };
                    names.push(name);
                }
                Ok(vec![ZN2C_ResPlayerClanName { count: uins.len() as u16, uins, clan_names: names }.frame()?])
            }
            C2ZN_ReqSubteams::CMD => {
                let result = if mine.is_some() { clan_err::SUCC } else { clan_err::NO_CLAN };
                Ok(vec![ZN2C_ResSubteams { result: result as u16, ..Default::default() }.frame()?])
            }
            C2ZN_ReqClanGroupList::CMD => {
                let (result, clan_id) = match mine {
                    Some((id, _)) => (clan_err::SUCC, id),
                    None => (clan_err::NO_CLAN, 0),
                };
                Ok(vec![ZN2C_ResClanGroupList { result, clan_id, ..Default::default() }.frame()?])
            }
            C2ZN_ReqClanBadge::CMD => {
                let _: C2ZN_ReqClanBadge = decode(body)?;
                Ok(vec![self.badge_frame(mine.map_or(0, |m| m.0), false)?])
            }
            C2ZN_ReqClanBadgeList::CMD => {
                let r: C2ZN_ReqClanBadgeList = decode(body)?;
                let mut reply = ZN2C_ResClanBadgeList { count: r.count, uin_list: r.uin_list, ..Default::default() };
                for &u in &reply.uin_list {
                    let [icon, frame, background] = match self.store.clan_of(uin32(u))? {
                        Some((id, _)) => self.packed_badges(id)?,
                        None => [-1; 3],
                    };
                    reply.icn_id_list.push(icon);
                    reply.frm_id_list.push(frame);
                    reply.bkg_id_list.push(background);
                }
                Ok(vec![reply.frame()?])
            }
            C2ZN_ReqClanMsg::CMD => {
                let _: C2ZN_ReqClanMsg = decode(body)?;
                Ok(vec![self.board_frame(mine.map(|m| m.0))?])
            }
            C2ZN_ReqClanNews::CMD => {
                let result = if mine.is_some() { clan_err::SUCC } else { clan_err::NO_CLAN };
                Ok(vec![ZN2C_ResClanNews { result, ..Default::default() }.frame()?])
            }
            other => Err(ZoneError::Unhandled(other)),
        }
    }

    /// B01B to an applicant who is online.
    fn notify_approval(&mut self, who: u32, clan: &Clan, agree: bool) -> Result<()> {
        if self.online.contains(&who) {
            let ntf = ZN2C_NtfApproveJoinClan { clan_id: clan.id, clan_name: clan.name.clone(), is_agree: u8::from(agree), ..Default::default() }.frame()?;
            self.rooms.push(who, ntf);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn svc() -> ZoneService {
        let cfg = af_config::ServerToml::parse("[game]\nverify_protocol = \"off\"\n").unwrap();
        let catalog = af_catalog::Catalog::from_plaintext(crate::tests::ITEMS, crate::tests::COMMS).unwrap();
        ZoneService::new(cfg, catalog, af_store::Store::in_memory().unwrap())
    }

    pub(super) fn player(z: &mut ZoneService, uin: u32, nick: &str) -> Client {
        let mut c = Client::new(uin);
        z.ensure_session(&mut c).unwrap();
        assert!(z.store.claim_nickname(uin, nick).unwrap());
        c.session.as_mut().unwrap().state.nickname = Some(nick.into());
        z.on_connect(uin);
        c
    }

    pub(super) fn send<M: Message>(z: &mut ZoneService, c: &mut Client, m: &M) -> Vec<AppFrame> {
        let req = ClientFrame { seq: 1, frame: m.frame().unwrap() };
        z.handle_client(c, &req).unwrap()
    }

    pub(super) fn one<T: TdrStruct>(f: &[AppFrame]) -> T {
        assert_eq!(f.len(), 1, "{:?}", f.iter().map(|f| f.cmd).collect::<Vec<_>>());
        T::from_bytes(&f[0].body).unwrap()
    }

    pub(super) fn create(z: &mut ZoneService, c: &mut Client, name: &str) -> u64 {
        let r: ZN2C_ResCreateClan = one(&send(z, c, &C2ZN_ReqCreateClan { uin: u64::from(c.uin), clan_name: name.into(), ..Default::default() }));
        assert_eq!(r.result, clan_err::SUCC);
        z.store.clan_of(c.uin).unwrap().unwrap().0
    }

    #[test]
    fn create_then_details_members_and_login_clan_id() {
        let mut z = svc();
        let mut a = player(&mut z, 10001, "Ana");
        let verify: ZN2C_ResVerifyClanName = one(&send(&mut z, &mut a, &C2ZN_ReqVerifyClanName { uin: 10001, clan_name: "Wolves".into() }));
        assert_eq!(verify.result, clan_err::SUCC);
        let id = create(&mut z, &mut a, "Wolves");
        let dup: ZN2C_ResCreateClan = one(&send(&mut z, &mut a, &C2ZN_ReqCreateClan { uin: 10001, clan_name: "Other".into(), ..Default::default() }));
        assert_eq!(dup.result, clan_err::HAVE_CLAN);

        let d: ZN2C_ResClanDetail = one(&send(&mut z, &mut a, &C2ZN_ReqClanDetail { uin: 10001 }));
        assert_eq!((d.result, d.clan_detailed_info.clanid, d.clan_detailed_info.clan_name.as_str(), d.clan_detailed_info.count), (clan_err::SUCC, id, "Wolves", 1));
        let m: ZN2C_ResClanMembers = one(&send(&mut z, &mut a, &C2ZN_ReqClanMembers { uin: 10001, is_all: 1 }));
        assert_eq!((m.total_count, m.package_flag, m.member_info.clan_player_info[0].role, m.member_info.status[0]), (1, 3, clan_role::CAPTAIN, STATUS_ONLINE));

        let s = a.session.as_ref().unwrap();
        let info = af_proto::login::NtfPlayerInfo::from_bytes(&z.player_info_frame(s, true).unwrap().body).unwrap();
        assert_eq!(info.info.clan_id, id);
    }

    #[test]
    fn apply_approve_quit() {
        let mut z = svc();
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let id = create(&mut z, &mut a, "Wolves");

        let found: ZN2C_ResSearchClanByName = one(&send(&mut z, &mut b, &C2ZN_ReqSearchClanByName { clan_name: "wol".into(), clan_scale_type: 0 }));
        assert_eq!((found.count, found.clan_id[0], found.captain_name[0].as_str()), (1, id, "Ana"));

        let j: ZN2C_ResJoinClan = one(&send(&mut z, &mut b, &C2ZN_ReqJoinClan { uin: 10002, clan_id: id, join_msg: "hi".into() }));
        assert_eq!(j.result, clan_err::SUCC_APPROVE);
        let list: ZN2C_ResApproveList = one(&send(&mut z, &mut a, &C2ZN_ReqApproveList { uin: 10001, nick_name: "Ana".into() }));
        assert_eq!((list.count, list.clan_approve_list[0].req_uin), (1, 10002));
        let q = &list.clan_approve_list[0];
        let approve = C2ZN_ReqApproveJoin { uin: 10001, count: 1, player_info_list: vec![C2ZN_ApprovePlayerInfo { is_agree: 1, req_uin: q.req_uin, req_msg_id: q.req_msg_id }] };
        let r: ZN2C_ResApproveJoin = one(&send(&mut z, &mut a, &approve));
        assert_eq!(r.result, clan_err::SUCC);
        let pushed: Vec<u16> = z.rooms.take_outbox(10002).iter().map(|f| f.cmd).collect();
        assert_eq!(pushed, [ZN2C_NtfApproveJoinClan::CMD, ZN2C_NtfRefreshPlayer::CMD]);
        assert_eq!(z.store.clan_member_count(id).unwrap(), 2);

        // A captain with members cannot quit; a member can.
        let r: ZN2C_ResQuitClan = one(&send(&mut z, &mut a, &C2ZN_NtfQuitClan { uin: 10001 }));
        assert_eq!(r.result, clan_err::NO_PRIORITY);
        let r: ZN2C_ResQuitClan = one(&send(&mut z, &mut b, &C2ZN_NtfQuitClan { uin: 10002 }));
        assert_eq!(r.result, clan_err::SUCC);
        assert_eq!(z.store.clan_of(10002).unwrap(), None);
    }

    #[test]
    fn invite_promote_transfer_dismiss() {
        let mut z = svc();
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let id = create(&mut z, &mut a, "Wolves");

        let r: ZN2C_ResInviteJoin = one(&send(&mut z, &mut a, &C2ZN_ReqInviteJoin { manager_uin: 10001, invited_uin: 10002 }));
        assert_eq!(r.error_code, clan_err::SUCC);
        let ntf: ZN2C_NtfInviteJoinClan = one(&z.rooms.take_outbox(10002));
        let r: ZN2C_ResConfirmJoin = one(&send(&mut z, &mut b, &C2ZN_ReqConfirmJoin { is_agree: 1, uin: 10002, clan_id: ntf.clan_id, invite_id: ntf.invite_id }));
        assert_eq!((r.result, r.clan_name.as_str()), (clan_err::SUCC, "Wolves"));

        let r: ZN2C_ResPromoteClanPlayer = one(&send(&mut z, &mut a, &C2ZN_ReqPromoteClanPlayer { uin: 10001, obj_uin: 10002, player_new_role: clan_role::VICECAPTAIN }));
        assert_eq!(r.result, clan_err::SUCC);
        assert_eq!(z.store.clan_of(10002).unwrap(), Some((id, clan_role::VICECAPTAIN)));

        let r: ZN2C_ResTransferAdmin = one(&send(&mut z, &mut a, &C2ZN_ReqTransferAdmin { captain_uin: 10001, receiver_uin: 10002, safe_code: String::new() }));
        assert_eq!(r.error_code, clan_err::SUCC);
        assert_eq!(z.store.clan(id).unwrap().unwrap().captain_uin, 10002);

        let r: ZN2C_ResDismissClan = one(&send(&mut z, &mut b, &C2ZN_ReqDismissClan { uin: 10002, safe_code: String::new() }));
        assert_eq!(r.error_code, clan_err::SUCC);
        assert!(z.store.clans().unwrap().is_empty());
        let r: ZN2C_ResClanDetail = one(&send(&mut z, &mut a, &C2ZN_ReqClanDetail { uin: 10001 }));
        assert_eq!(r.result, clan_err::NO_CLAN);
    }

    #[test]
    fn public_clan_joins_at_once_and_page_lists_answer() {
        let mut z = svc();
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let id = create(&mut z, &mut a, "Open");
        let r: ZN2C_ResPublishRecruit = one(&send(&mut z, &mut a, &C2ZN_ReqPublishRecruit { uin: 10001, publish_type: 1, recruit_type: recruit_type::PUBLIC, level_limit: 0, recruit_msg: "all welcome".into() }));
        assert_eq!(r.result, clan_err::SUCC);
        let rank: ZN2C_ResClanRankList = one(&send(&mut z, &mut b, &C2ZN_ReqClanRankList { uin: 10002, index: 0, flag: 0, clan_scale_type: 0 }));
        assert_eq!((rank.count, rank.clan_id[0]), (1, id));
        let j: ZN2C_ResJoinClan = one(&send(&mut z, &mut b, &C2ZN_ReqJoinClan { uin: 10002, clan_id: id, join_msg: String::new() }));
        assert_eq!(j.result, clan_err::SUCC_JOIN);

        for f in [
            send(&mut z, &mut b, &C2ZN_ReqClanGroupList { padding: 0 }),
            send(&mut z, &mut b, &C2ZN_ReqClanPost { uin: 10002 }),
            send(&mut z, &mut b, &C2ZN_ReqClanBadge { uin: 10002 }),
            send(&mut z, &mut b, &C2ZN_ReqSubteams { uin: 10002 }),
        ] {
            assert_eq!(f.len(), 1);
        }
        let names: ZN2C_ResPlayerClanName = one(&send(&mut z, &mut b, &C2ZN_ReqPlayerClanName { type_: 0, count: 2, uins: vec![10001, 10003] }));
        assert_eq!(names.clan_names, ["Open", ""]);
    }
}
