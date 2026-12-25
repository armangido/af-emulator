//! Friends ("SNS" in the game's own files): the friend list and blacklist, friend groups, adding
//! and removing friends, finding a player, inviting a friend to your room, following a friend
//! into theirs, and online/offline notices.
//!
//! Layouts and IDs come from PH's `proto_c2zn.tdr` (`af_proto::friend`). Which result codes the
//! client acts on were read from the game's own UnrealScript source in `UTGame.u` /
//! `TGameGfxUI.u` (`TGOnlineClient`, `TGOnlineFriendData`, `GfxMovie_AddFriend`,
//! `GfxMovie_GeneralPlayerList`, `GfxMovie_LoginLobby`, `TGUI_FriendList`): an accepted friend
//! request answers `SNS_ADDFRID_AGREE`, a refused one `SNS_ADDFRID_REFUSE`; a refused room invite
//! `SNS_INVITEFRIEND_REFUSE`, an offline target `SNS_ERR_NOTLOGIN`, the same room
//! `SNS_ERR_SAMEADDR`; following answers `SNS_ERR_SUCC` and the client then sends A120 with the
//! room id; the add-friend search compares its result with `ZONE_ERR_SUCC`; `ADDFRIENDBYUIN` is 1
//! and `ADDFRIENDBYNICKNAME` 2; `SnsInfo.Type` is `ID_FRIEND` (1) or `ID_ENEMY` (0).
//!
//! Inferred, not read from the game (the client's handlers for these are native code):
//! * the friend list goes out at login as A323 (`ZN2C_NtfSnsInfoList`) followed by A340
//!   (`ZN2C_NtfFriendName`) for the names, and again to both players when a request is accepted;
//! * `FriendStatus.Status` carries the client's `FriendStateType` value (0 offline, 1 online,
//!   2 in a match);
//! * the add-friend search passes its result straight through, so it answers `ZONE_ERR_SUCC`;
//! * a room invite to idle players (A14C) names the inviter in `InviteeUin`/`InviteeNickname`;
//! * following needs the friend's privacy bit `PF_bAllowFollowbyFriend` only once they have set
//!   their privacy flags.

use std::collections::HashMap;

use af_proto::friend::*;
use af_proto::ids::err;
use af_proto::{Message, TdrStruct};
use af_store::Contact;
use af_tdr::TdrDateTime;
use af_tdr::frame::{AppFrame, ClientFrame};

use crate::lobby::Client;
use crate::{Result, ZoneError, ZoneService};

/// Commands handled here.
pub const FRIEND_HANDLED: &[u16] = &[
    C2ZN_ReqFriendsStatus::CMD,
    C2ZN_ReqAddFriend::CMD,
    C2ZN_ResAddFriend::CMD,
    C2ZN_ReqDelFriend::CMD,
    C2ZN_ReqAddEnemy::CMD,
    C2ZN_ReqDelEnemy::CMD,
    C2ZN_ReqFindFriend::CMD,
    C2ZN_ReqModFriendGroup::CMD,
    C2ZN_ReqInviteFriend::CMD,
    C2ZN_ResInviteFriend::CMD,
    C2ZN_ReqTrackFriend::CMD,
    C2ZN_ReqAddGroup::CMD,
    C2ZN_NtfDeleteGroup::CMD,
    C2ZN_ReqRenameGroup::CMD,
    C2ZN_NtfSetPrivacyStatus::CMD,
    C2ZN_ReqPlayerExp::CMD,
    C2ZN_ReqPlayerOnline::CMD,
    C2ZN_ReqInviteLocalPlayer::CMD,
    C2ZN_ReqTraceEnterMatchRoom::CMD,
];

/// `ADDFRIENDBYUIN` / `ADDFRIENDBYNICKNAME` (client script).
const FIND_BY_UIN: u16 = 1;
const MAX_ENEMY_NUM: usize = 100;
const MAX_ONLINE_LIST: usize = 20;
/// The server's single main and sub channel (see `lobby.rs`).
const MAIN_CHANNEL: u32 = 1;
const SUB_CHANNEL: u32 = 1;

/// Friend requests and room invites waiting for an answer, by request id.
#[derive(Debug, Default)]
pub struct Pending {
    next: u32,
    /// request id -> (proposer, respondent)
    add: HashMap<u32, (u32, u32)>,
    /// request id -> (inviter, invitee, room)
    invite: HashMap<u32, (u32, u32, u64)>,
    /// A14C has no request id.
    local_invite: HashMap<(u32, u32), u64>,
}

impl Pending {
    pub(crate) fn clear_room_invites(&mut self, uin: u32) {
        self.invite.retain(|_, (from, to, _)| *from != uin && *to != uin);
        self.local_invite.retain(|&(from, to), _| from != uin && to != uin);
    }

    pub(crate) fn consume_room_invites(&mut self, uin: u32, room: u64) {
        self.invite.retain(|_, (_, to, id)| (*to, *id) != (uin, room));
        self.local_invite.retain(|&(_, to), id| (to, *id) != (uin, room));
    }

    // GfxMovie_GeneralPlayerList.OnAcceptPublicInvited, TraceEnterRoom:
    // A120 supplies the inviter and room for types 2 (friend) and 3 (local).
    // INFERRED: only a matching, unconsumed invitation waives the password.
    fn invited(&self, kind: u16, from: u32, to: u32, room: u64) -> bool {
        match kind {
            2 => self.invite.values().any(|&v| v == (from, to, room)),
            3 => self.local_invite.get(&(from, to)) == Some(&room),
            _ => false,
        }
    }

    fn id(&mut self) -> u32 {
        self.next = self.next.wrapping_add(1).max(1);
        self.next
    }
}

fn decode<T: TdrStruct>(body: &[u8]) -> Result<T> {
    T::from_bytes(body).map_err(|source| ZoneError::Decode { name: T::SPEC.name, source })
}

fn uin32(v: u64) -> u32 {
    u32::try_from(v).unwrap_or(0)
}

fn valid_group_name(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty() && n == name && name.len() < 16 && !name.chars().any(|c| c.is_control())
}

fn sns(c: &Contact, kind: u16) -> SnsInfo {
    SnsInfo {
        uin: u64::from(c.uin),
        group_id: c.group_id,
        chummy_degree: c.chummy,
        type_: kind,
        be_friend_time: TdrDateTime::from_unix_utc(c.since),
        remark: String::new(),
        maluation: vec![0; 3],
    }
}

fn names(kind: u16, list: &[Contact]) -> ZN2C_NtfFriendName {
    ZN2C_NtfFriendName {
        type_: kind,
        friend_count: list.len() as u16,
        friend_uins: list.iter().map(|c| u64::from(c.uin)).collect(),
        friend_names: list.iter().map(|c| c.nickname.clone()).collect(),
    }
}

impl ZoneService {
    pub(crate) fn my_nickname(c: &Client) -> String {
        c.session.as_ref().and_then(|s| s.state.nickname.clone()).unwrap_or_default()
    }

    /// Where `uin` is and what it is doing, as `FriendStatus` carries it.
    pub(crate) fn friend_status(&self, uin: u32) -> FriendStatus {
        let online = self.online.contains(&uin);
        let spot = if online { self.rooms.spot_of(uin) } else { None };
        let status = match (online, spot) {
            (false, _) => state::OFFLINE,
            (true, Some(s)) if s.playing => state::IN_GAME,
            _ => state::ONLINE,
        };
        FriendStatus { friend_uin: u64::from(uin), address: self.address(uin), status }
    }

    fn address(&self, uin: u32) -> PlayerAddress {
        if !self.online.contains(&uin) {
            return PlayerAddress::default();
        }
        let s = self.rooms.spot_of(uin).unwrap_or_default();
        PlayerAddress { main_channel_id: MAIN_CHANNEL, sub_channel_id: SUB_CHANNEL, room_id: s.room_id, display_id: s.display_id, mode_id: s.mode_id, map_id: s.map_id }
    }

    /// The friend list, blacklist and groups (A323) and the names to go with them (A340).
    pub(crate) fn sns_frames(&self, uin: u32) -> Result<Vec<AppFrame>> {
        let friends = self.store.friends(uin)?;
        let mut annotations = self.store.friend_annotations(uin)?;
        let enemies = self.store.enemies(uin)?;
        let groups = self.store.friend_groups(uin)?;
        let mut out = vec![
            ZN2C_NtfSnsInfoList {
                friend_count: friends.len() as u32,
                // TGUI_FriendList.FriendMark / GfxMovie_PlayerDetailInfo.OnChooseImpression.
                // INFERRED: A323 returns only this viewer's saved annotations.
                friend_list: friends.iter().map(|c| {
                    let mut info = sns(c, ID_FRIEND);
                    if let Some(saved) = annotations.remove(&c.uin) {
                        info.remark = saved.remark;
                        info.maluation = saved.impressions;
                    }
                    info
                }).collect(),
                enemy_count: enemies.len() as u32,
                enemy_list: enemies.iter().map(|c| sns(c, ID_ENEMY)).collect(),
                group_count: groups.len() as u32,
                group_list: groups.into_iter().map(|(group_id, group_name)| SnsGroupInfo { group_id, group_name }).collect(),
            }
            .frame()?,
        ];
        if !friends.is_empty() {
            out.push(names(ID_FRIEND, &friends).frame()?);
        }
        if !enemies.is_empty() {
            out.push(names(ID_ENEMY, &enemies).frame()?);
        }
        Ok(out)
    }

    /// Tell `uin`'s online friends that it logged in or out (A326).
    pub(crate) fn announce_presence(&mut self, uin: u32, kind: i32) -> Result<()> {
        let ntf = ZN2C_NtfFriendLoginOut { friend_uin: u64::from(uin), type_: kind }.frame()?;
        for f in self.store.friends(uin)? {
            if self.online.contains(&f.uin) {
                self.rooms.push(f.uin, ntf.clone());
            }
        }
        Ok(())
    }

    fn push_frames(&mut self, uin: u32, frames: Vec<AppFrame>) {
        for f in frames {
            self.rooms.push(uin, f);
        }
    }

    /// `uin` given directly, or else the owner of `nickname`.
    pub(crate) fn resolve(&self, uin: u64, nickname: &str) -> Result<Option<u32>> {
        if uin != 0 {
            return Ok(Some(uin32(uin)).filter(|u| *u != 0));
        }
        if nickname.trim().is_empty() {
            return Ok(None);
        }
        Ok(self.store.nickname_owner(nickname)?)
    }

    fn group_list(&self, uin: u32) -> Result<Vec<SnsGroupInfo>> {
        Ok(self.store.friend_groups(uin)?.into_iter().map(|(group_id, group_name)| SnsGroupInfo { group_id, group_name }).collect())
    }

    pub fn handle_friend(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let body = &req.frame.body;
        let me = c.uin;
        let my_nick = Self::my_nickname(c);
        let now = self.now();
        let time = TdrDateTime::from_unix_utc(now);
        match req.frame.cmd {
            C2ZN_ReqFriendsStatus::CMD => {
                let r: C2ZN_ReqFriendsStatus = decode(body)?;
                let uins: Vec<u32> = if r.friend_uin_lst.is_empty() {
                    self.store.friends(me)?.iter().map(|f| f.uin).collect()
                } else {
                    r.friend_uin_lst.iter().map(|u| uin32(*u)).collect()
                };
                let list: Vec<FriendStatus> = uins.into_iter().take(MAX_FRIEND_NUM).map(|u| self.friend_status(u)).collect();
                Ok(vec![ZN2C_ResFriendStatus { count: list.len() as i16, type_: r.type_, friend_status_lst: list }.frame()?])
            }
            C2ZN_ReqAddFriend::CMD => {
                let r: C2ZN_ReqAddFriend = decode(body)?;
                let target = self.resolve(r.respondent_uin, &r.respondent_nickname)?;
                let target_nick = match target {
                    Some(t) => self.store.nickname_of(t)?.unwrap_or(r.respondent_nickname.clone()),
                    None => r.respondent_nickname.clone(),
                };
                let fail = |result: u16| -> Result<Vec<AppFrame>> {
                    Ok(vec![ZN2C_ResAddFriend { result, respondent_uin: target.map_or(r.respondent_uin, u64::from), respondent_nick_name: target_nick.clone(), time, msg_id: 0 }.frame()?])
                };
                let Some(t) = target.filter(|t| *t != me) else { return fail(sns_err::FAIL) };
                if self.store.is_friend(me, t)? {
                    return fail(sns_err::FRIEND_ALREADY_EXIST);
                }
                if self.store.friends(me)?.len() >= MAX_FRIEND_NUM {
                    return fail(sns_err::BEYOND_FRIEND_LIMIT);
                }
                if !self.online.contains(&t) {
                    return fail(sns_err::NOT_LOGIN);
                }
                if self.store.is_enemy(t, me)? {
                    return fail(sns_err::ADDFRIEND_REFUSE);
                }
                let id = self.pending.id();
                self.pending.add.insert(id, (me, t));
                let ask = ZN2C_ReqAddFriend { request_id: id, proposer_uin: u64::from(me), proposer_nickname: my_nick, remark: r.remark, time, msg_id: u64::from(id) }.frame()?;
                self.rooms.push(t, ask);
                eprintln!("[af-server] A305 uin={me} asks {t} to be friends (request {id})");
                Ok(Vec::new())
            }
            C2ZN_ResAddFriend::CMD => {
                let r: C2ZN_ResAddFriend = decode(body)?;
                let Some((proposer, respondent)) = self.pending.add.remove(&r.request_id) else { return Ok(Vec::new()) };
                if respondent != me {
                    return Ok(Vec::new());
                }
                let mut result = r.result;
                if result == sns_err::ADDFRIEND_AGREE {
                    if self.store.friends(proposer)?.len() >= MAX_FRIEND_NUM || self.store.friends(me)?.len() >= MAX_FRIEND_NUM {
                        result = sns_err::BEYOND_FRIEND_LIMIT;
                    } else {
                        self.store.add_friends(proposer, me, now)?;
                        self.social_achievements(proposer)?;
                        self.social_achievements(me)?;
                    }
                } else {
                    result = sns_err::ADDFRIEND_REFUSE;
                }
                eprintln!("[af-server] A307 uin={me} answers friend request {} from {proposer}: {result:#06x}", r.request_id);
                if self.online.contains(&proposer) {
                    let res = ZN2C_ResAddFriend { result, respondent_uin: u64::from(me), respondent_nick_name: my_nick, time, msg_id: u64::from(r.request_id) }.frame()?;
                    self.rooms.push(proposer, res);
                    if result == sns_err::ADDFRIEND_AGREE {
                        let list = self.sns_frames(proposer)?;
                        self.push_frames(proposer, list);
                    }
                }
                if result == sns_err::ADDFRIEND_AGREE { self.sns_frames(me) } else { Ok(Vec::new()) }
            }
            C2ZN_ReqDelFriend::CMD => {
                let r: C2ZN_ReqDelFriend = decode(body)?;
                let other = uin32(r.friend_uin);
                let had = self.store.remove_friends(me, other)?;
                if had && self.online.contains(&other) {
                    let ntf = ZN2C_NtfBeDelFriend { friend_uin: u64::from(me), friend_nickname: my_nick, time, msg_id: 0 }.frame()?;
                    self.rooms.push(other, ntf);
                }
                Ok(vec![ZN2C_ResDelFriend { del_friend_uin: r.friend_uin, result: if had { sns_err::SUCC } else { sns_err::FAIL } }.frame()?])
            }
            C2ZN_ReqAddEnemy::CMD => {
                let r: C2ZN_ReqAddEnemy = decode(body)?;
                let target = self.resolve(r.enemy_uin, &r.enemy_nick_name)?.filter(|t| *t != me);
                let result = match target {
                    None => sns_err::FAIL,
                    Some(t) if self.store.is_enemy(me, t)? => sns_err::ENEMY_ALREADY_EXIST,
                    Some(_) if self.store.enemies(me)?.len() >= MAX_ENEMY_NUM => sns_err::BEYOND_ENEMY_LIMIT,
                    Some(t) => {
                        let was_friend = self.store.is_friend(me, t)?;
                        self.store.add_enemy(me, t, now)?;
                        if was_friend && self.online.contains(&t) {
                            let ntf = ZN2C_NtfBeDelFriend { friend_uin: u64::from(me), friend_nickname: my_nick.clone(), time, msg_id: 0 }.frame()?;
                            self.rooms.push(t, ntf);
                        }
                        sns_err::SUCC
                    }
                };
                Ok(vec![ZN2C_ResAddEnemy { add_enemy_uin: target.map_or(r.enemy_uin, u64::from), result }.frame()?])
            }
            C2ZN_ReqDelEnemy::CMD => {
                let r: C2ZN_ReqDelEnemy = decode(body)?;
                let ok = self.store.remove_enemy(me, uin32(r.enemy_uin))?;
                Ok(vec![ZN2C_ResDelEnemy { del_enemy_uin: r.enemy_uin, result: if ok { sns_err::SUCC } else { sns_err::FAIL } }.frame()?])
            }
            C2ZN_ReqFindFriend::CMD => {
                let r: C2ZN_ReqFindFriend = decode(body)?;
                let found = if r.type_ == FIND_BY_UIN { self.resolve(r.friend_uin, "")? } else { self.resolve(0, &r.friend_nick_name)? };
                let found = match found {
                    Some(u) => self.store.nickname_of(u)?.map(|n| (u, n)),
                    None => None,
                };
                Ok(vec![
                    match found {
                        Some((u, nick)) => ZN2C_ResFindFriend {
                            result: err::ZONE_SUCC,
                            friend_uin: u64::from(u),
                            friend_nick_name: nick,
                            friend_exp: self.store.experience_of(u)?,
                            friend_privacy_flags: self.store.sns_privacy(u)?.unwrap_or(0),
                        },
                        None => ZN2C_ResFindFriend { result: err::ZONE_FAIL, friend_uin: r.friend_uin, friend_nick_name: r.friend_nick_name, ..Default::default() },
                    }
                    .frame()?,
                ])
            }
            C2ZN_ReqModFriendGroup::CMD => {
                let r: C2ZN_ReqModFriendGroup = decode(body)?;
                let group_ok = r.new_group_id == 0 || self.store.friend_groups(me)?.iter().any(|(g, _)| *g == r.new_group_id);
                let ok = group_ok && self.store.set_friend_group(me, uin32(r.friend_uin), r.new_group_id)?;
                Ok(vec![ZN2C_ResModFriendGroup { friend_uin: r.friend_uin, result: if ok { sns_err::SUCC } else { sns_err::FAIL } }.frame()?])
            }
            C2ZN_ReqAddGroup::CMD => {
                let r: C2ZN_ReqAddGroup = decode(body)?;
                let name = r.group_name;
                let result = if !valid_group_name(&name) || self.store.friend_groups(me)?.iter().any(|(_, n)| n.eq_ignore_ascii_case(&name)) {
                    sns_err::BAD_GROUP_NAME
                } else if self.store.add_friend_group(me, &name, MAX_FRIENDGROUP_NUM)?.is_some() {
                    sns_err::SUCC
                } else {
                    sns_err::FAIL
                };
                let groups = self.group_list(me)?;
                Ok(vec![ZN2C_ResAddGroup { result, count: groups.len() as u16, sns_group_info: groups }.frame()?])
            }
            C2ZN_NtfDeleteGroup::CMD => {
                let r: C2ZN_NtfDeleteGroup = decode(body)?;
                self.store.delete_friend_group(me, r.group_id)?;
                Ok(Vec::new())
            }
            C2ZN_ReqRenameGroup::CMD => {
                let r: C2ZN_ReqRenameGroup = decode(body)?;
                let g = r.sns_group_info;
                let taken = self.store.friend_groups(me)?.iter().any(|(id, n)| *id != g.group_id && n.eq_ignore_ascii_case(&g.group_name));
                let result = if !valid_group_name(&g.group_name) || taken {
                    sns_err::BAD_GROUP_NAME
                } else if self.store.rename_friend_group(me, g.group_id, &g.group_name)? {
                    sns_err::SUCC
                } else {
                    sns_err::FAIL
                };
                Ok(vec![ZN2C_ResRenameGroup { result, sns_group_info: g }.frame()?])
            }
            C2ZN_NtfSetPrivacyStatus::CMD => {
                let r: C2ZN_NtfSetPrivacyStatus = decode(body)?;
                self.store.set_sns_privacy(me, r.privacy_flags)?;
                Ok(Vec::new())
            }
            C2ZN_ReqInviteFriend::CMD => {
                let r: C2ZN_ReqInviteFriend = decode(body)?;
                let t = uin32(r.friend_uin);
                let t_nick = self.store.nickname_of(t)?.unwrap_or_default();
                let fail = |result: u16| -> Result<Vec<AppFrame>> { Ok(vec![ZN2C_ResInviteFriend { friend_nick_name: t_nick.clone(), result, reason: 0 }.frame()?]) };
                let Some(room) = self.rooms.basic_of(me) else { return fail(sns_err::FAIL) };
                if !self.online.contains(&t) {
                    return fail(sns_err::NOT_LOGIN);
                }
                if self.rooms.spot_of(t).is_some_and(|s| s.room_id == room.id) {
                    return fail(sns_err::SAME_ADDR);
                }
                let id = self.pending.id();
                let room_id = room.id;
                let ask = ZN2C_ReqInviteFriend {
                    request_id: id,
                    invite_uin: u64::from(me),
                    invite_nick_name: my_nick,
                    invite_address: InviteAddress { main_channel_id: MAIN_CHANNEL, sub_channel_id: SUB_CHANNEL, room_info: room },
                }
                .frame()?;
                self.pending.invite.insert(id, (me, t, room_id));
                self.rooms.push(t, ask);
                eprintln!("[af-server] A313 uin={me} invites {t} to its room (request {id})");
                Ok(Vec::new())
            }
            C2ZN_ResInviteFriend::CMD => {
                let r: C2ZN_ResInviteFriend = decode(body)?;
                // OnRefusePublicInvited sends a refusal. Acceptance goes through A120.
                let Some(&(inviter, invitee, _)) = self.pending.invite.get(&r.request_id) else { return Ok(Vec::new()) };
                if invitee != me || r.result == sns_err::INVITE_AGREE { return Ok(Vec::new()) }
                self.pending.invite.remove(&r.request_id);
                if self.online.contains(&inviter) {
                    let res = ZN2C_ResInviteFriend { friend_nick_name: my_nick, result: r.result, reason: r.reason }.frame()?;
                    self.rooms.push(inviter, res);
                }
                Ok(Vec::new())
            }
            C2ZN_ReqTrackFriend::CMD => {
                let r: C2ZN_ReqTrackFriend = decode(body)?;
                let t = uin32(r.friend_uin);
                let result = if !self.online.contains(&t) {
                    sns_err::NOT_LOGIN
                } else if self.store.is_enemy(t, me)? || self.store.sns_privacy(t)?.is_some_and(|f| f & PF_ALLOW_FOLLOW_BY_FRIEND == 0) {
                    sns_err::TRACK_REFUSE
                } else {
                    sns_err::SUCC
                };
                let friend_address = if result == sns_err::SUCC { self.address(t) } else { PlayerAddress::default() };
                Ok(vec![ZN2C_ResTrackFriend { friend_uin: r.friend_uin, friend_address, result }.frame()?])
            }
            C2ZN_ReqTraceEnterMatchRoom::CMD => {
                let r: C2ZN_ReqTraceEnterMatchRoom = decode(body)?;
                let from = uin32(r.friend_uin);
                let invited = self.rooms.room_of(from).is_some_and(|room| room.id == r.room_id)
                    && self.pending.invited(r.type_, from, me, r.room_id);
                let (mut out, result, room) = self.join_room(me, my_nick, r.room_id, (!invited).then_some(r.password.as_str()))?;
                eprintln!("[af-server] A120 uin={me} follows into room {} (type {}): {result:#06x}", r.room_id, r.type_);
                out.push(ZN2C_ResTraceEnterMatchRoom { result, room_info: room.unwrap_or_default() }.frame()?);
                Ok(out)
            }
            C2ZN_ReqInviteLocalPlayer::CMD => {
                let r: C2ZN_ReqInviteLocalPlayer = decode(body)?;
                let Some(room) = self.rooms.basic_of(me) else { return Ok(Vec::new()) };
                let id = room.id;
                let ntf = ZN2C_NtfInvitedIntoRoom { invitee_uin: u64::from(me), invitee_nickname: my_nick, sub_channel_id: SUB_CHANNEL, room_info: room }.frame()?;
                for u in r.uins.iter().map(|u| uin32(*u)) {
                    if u != me && self.online.contains(&u) && !self.store.is_enemy(u, me)? {
                        self.pending.local_invite.insert((me, u), id);
                        self.rooms.push(u, ntf.clone());
                    }
                }
                Ok(Vec::new())
            }
            C2ZN_ReqPlayerExp::CMD => {
                let r: C2ZN_ReqPlayerExp = decode(body)?;
                let exps = r.uins.iter().map(|u| self.store.experience_of(uin32(*u))).collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(vec![ZN2C_ResPlayerExp { type_: r.type_, count: r.uins.len() as u16, uins: r.uins, exps }.frame()?])
            }
            C2ZN_ReqPlayerOnline::CMD => {
                let mut uins: Vec<u32> = self.online.iter().copied().filter(|u| *u != me).collect();
                uins.sort_unstable();
                let mut players = Vec::new();
                for u in uins.into_iter().take(MAX_ONLINE_LIST) {
                    let Some(nickname) = self.store.nickname_of(u)? else { continue };
                    players.push(PlayerOnlineInfo { uin: u64::from(u), nickname, experience: self.store.experience_of(u)?, status: self.friend_status(u).status });
                }
                Ok(vec![ZN2C_ResPlayerOnline { count: players.len() as u16, players }.frame()?])
            }
            other => Err(ZoneError::Unhandled(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_proto::room::{ReqCreateMatchRoom, cmd as room_cmd};

    fn svc() -> ZoneService {
        let cfg = af_config::ServerToml::parse("[game]\nverify_protocol = \"off\"\n").unwrap();
        let catalog = af_catalog::Catalog::from_plaintext(crate::tests::ITEMS, crate::tests::COMMS).unwrap();
        ZoneService::new(cfg, catalog, af_store::Store::in_memory().unwrap())
    }

    fn player(z: &mut ZoneService, uin: u32, nick: &str) -> Client {
        let mut c = Client::new(uin);
        z.ensure_session(&mut c).unwrap();
        assert!(z.store.claim_nickname(uin, nick).unwrap());
        c.session.as_mut().unwrap().state.nickname = Some(nick.into());
        z.on_connect(uin);
        z.rooms.take_outbox(uin);
        c
    }

    fn send<M: TdrStruct>(z: &mut ZoneService, c: &mut Client, cmd: u16, m: &M) -> Vec<AppFrame> {
        let req = ClientFrame { seq: 1, frame: AppFrame::zone(cmd, m.to_bytes().unwrap()) };
        z.handle_client(c, &req).unwrap()
    }

    fn one<T: TdrStruct>(frames: &[AppFrame], cmd: u16) -> T {
        let f = frames.iter().find(|f| f.cmd == cmd).unwrap_or_else(|| panic!("no {cmd:#06x} in {:?}", frames.iter().map(|f| f.cmd).collect::<Vec<_>>()));
        T::from_bytes(&f.body).unwrap()
    }

    fn befriend(z: &mut ZoneService, a: &mut Client, b: &mut Client) {
        send(z, a, C2ZN_ReqAddFriend::CMD, &C2ZN_ReqAddFriend { respondent_nickname: "Bravo".into(), ..Default::default() });
        let ask: ZN2C_ReqAddFriend = one(&z.rooms.take_outbox(b.uin), ZN2C_ReqAddFriend::CMD);
        assert_eq!((ask.proposer_uin, ask.proposer_nickname.as_str()), (u64::from(a.uin), "Alpha"));
        let out = send(z, b, C2ZN_ResAddFriend::CMD, &C2ZN_ResAddFriend { request_id: ask.request_id, result: sns_err::ADDFRIEND_AGREE, proposer_uin: ask.proposer_uin, ..Default::default() });
        let list: ZN2C_NtfSnsInfoList = one(&out, ZN2C_NtfSnsInfoList::CMD);
        assert_eq!((list.friend_count, list.friend_list[0].uin, list.friend_list[0].type_), (1, u64::from(a.uin), ID_FRIEND));
        let pushed = z.rooms.take_outbox(a.uin);
        let res: ZN2C_ResAddFriend = one(&pushed, ZN2C_ResAddFriend::CMD);
        assert_eq!((res.result, res.respondent_nick_name.as_str()), (sns_err::ADDFRIEND_AGREE, "Bravo"));
        let n: ZN2C_NtfFriendName = one(&pushed, ZN2C_NtfFriendName::CMD);
        assert_eq!(n.friend_names, vec!["Bravo".to_string()]);
    }

    #[test]
    fn add_accept_status_delete() {
        let mut z = svc();
        let mut a = player(&mut z, 10001, "Alpha");
        let mut b = player(&mut z, 10002, "Bravo");
        befriend(&mut z, &mut a, &mut b);

        let out = send(&mut z, &mut a, C2ZN_ReqFriendsStatus::CMD, &C2ZN_ReqFriendsStatus { count: 1, type_: 0, friend_uin_lst: vec![10002] });
        let st: ZN2C_ResFriendStatus = one(&out, ZN2C_ResFriendStatus::CMD);
        assert_eq!((st.count, st.friend_status_lst[0].status), (1, state::ONLINE));

        let again = send(&mut z, &mut a, C2ZN_ReqAddFriend::CMD, &C2ZN_ReqAddFriend { respondent_uin: 10002, ..Default::default() });
        assert_eq!(one::<ZN2C_ResAddFriend>(&again, ZN2C_ResAddFriend::CMD).result, sns_err::FRIEND_ALREADY_EXIST);

        z.on_disconnect(10002);
        let gone: ZN2C_NtfFriendLoginOut = one(&z.rooms.take_outbox(10001), ZN2C_NtfFriendLoginOut::CMD);
        assert_eq!((gone.friend_uin, gone.type_), (10002, EFST_LOGOUT));
        z.on_connect(10002);
        assert_eq!(one::<ZN2C_NtfFriendLoginOut>(&z.rooms.take_outbox(10001), ZN2C_NtfFriendLoginOut::CMD).type_, EFST_LOGIN);

        let out = send(&mut z, &mut a, C2ZN_ReqDelFriend::CMD, &C2ZN_ReqDelFriend { friend_uin: 10002 });
        assert_eq!(one::<ZN2C_ResDelFriend>(&out, ZN2C_ResDelFriend::CMD).result, sns_err::SUCC);
        assert_eq!(one::<ZN2C_NtfBeDelFriend>(&z.rooms.take_outbox(10002), ZN2C_NtfBeDelFriend::CMD).friend_nickname, "Alpha");
        assert!(z.store.friends(10002).unwrap().is_empty());
    }

    #[test]
    fn refused_and_offline_requests() {
        let mut z = svc();
        let mut a = player(&mut z, 10001, "Alpha");
        let mut b = player(&mut z, 10002, "Bravo");
        send(&mut z, &mut a, C2ZN_ReqAddFriend::CMD, &C2ZN_ReqAddFriend { respondent_uin: 10002, ..Default::default() });
        let ask: ZN2C_ReqAddFriend = one(&z.rooms.take_outbox(10002), ZN2C_ReqAddFriend::CMD);
        send(&mut z, &mut b, C2ZN_ResAddFriend::CMD, &C2ZN_ResAddFriend { request_id: ask.request_id, result: sns_err::ADDFRIEND_REFUSE, ..Default::default() });
        assert_eq!(one::<ZN2C_ResAddFriend>(&z.rooms.take_outbox(10001), ZN2C_ResAddFriend::CMD).result, sns_err::ADDFRIEND_REFUSE);
        player(&mut z, 10003, "Charlie");
        z.on_disconnect(10003);
        let out = send(&mut z, &mut a, C2ZN_ReqAddFriend::CMD, &C2ZN_ReqAddFriend { respondent_nickname: "charlie".into(), ..Default::default() });
        assert_eq!(one::<ZN2C_ResAddFriend>(&out, ZN2C_ResAddFriend::CMD).result, sns_err::NOT_LOGIN);
    }

    #[test]
    fn find_groups_and_blacklist() {
        let mut z = svc();
        let mut a = player(&mut z, 10001, "Alpha");
        let mut b = player(&mut z, 10002, "Bravo");
        let out = send(&mut z, &mut a, C2ZN_ReqFindFriend::CMD, &C2ZN_ReqFindFriend { type_: 2, friend_nick_name: "BRAVO".into(), ..Default::default() });
        let f: ZN2C_ResFindFriend = one(&out, ZN2C_ResFindFriend::CMD);
        assert_eq!((f.result, f.friend_uin), (err::ZONE_SUCC, 10002));
        let out = send(&mut z, &mut a, C2ZN_ReqFindFriend::CMD, &C2ZN_ReqFindFriend { type_: 1, friend_uin: 4242, ..Default::default() });
        assert_eq!(one::<ZN2C_ResFindFriend>(&out, ZN2C_ResFindFriend::CMD).result, err::ZONE_FAIL);

        befriend(&mut z, &mut a, &mut b);
        let out = send(&mut z, &mut a, C2ZN_ReqAddGroup::CMD, &C2ZN_ReqAddGroup { group_name: "Squad".into() });
        let g: ZN2C_ResAddGroup = one(&out, ZN2C_ResAddGroup::CMD);
        assert_eq!((g.result, g.count, g.sns_group_info[0].group_id), (sns_err::SUCC, 1, 1));
        let out = send(&mut z, &mut a, C2ZN_ReqModFriendGroup::CMD, &C2ZN_ReqModFriendGroup { friend_uin: 10002, new_group_id: 1 });
        assert_eq!(one::<ZN2C_ResModFriendGroup>(&out, ZN2C_ResModFriendGroup::CMD).result, sns_err::SUCC);
        let out = send(&mut z, &mut a, C2ZN_ReqModFriendGroup::CMD, &C2ZN_ReqModFriendGroup { friend_uin: 10002, new_group_id: 7 });
        assert_eq!(one::<ZN2C_ResModFriendGroup>(&out, ZN2C_ResModFriendGroup::CMD).result, sns_err::FAIL);

        let out = send(&mut z, &mut b, C2ZN_ReqAddEnemy::CMD, &C2ZN_ReqAddEnemy { enemy_uin: 10001, ..Default::default() });
        assert_eq!(one::<ZN2C_ResAddEnemy>(&out, ZN2C_ResAddEnemy::CMD).result, sns_err::SUCC);
        assert!(z.store.friends(10001).unwrap().is_empty());
        let list: ZN2C_NtfSnsInfoList = one(&z.sns_frames(10002).unwrap(), ZN2C_NtfSnsInfoList::CMD);
        assert_eq!((list.friend_count, list.enemy_count, list.enemy_list[0].type_), (0, 1, ID_ENEMY));
    }

    #[test]
    fn invite_and_follow_into_a_room() {
        let mut z = svc();
        let mut a = player(&mut z, 10001, "Alpha");
        let mut b = player(&mut z, 10002, "Bravo");
        befriend(&mut z, &mut a, &mut b);

        let out = send(&mut z, &mut a, C2ZN_ReqInviteFriend::CMD, &C2ZN_ReqInviteFriend { friend_uin: 10002 });
        assert_eq!(one::<ZN2C_ResInviteFriend>(&out, ZN2C_ResInviteFriend::CMD).result, sns_err::FAIL, "not in a room");

        let create = ReqCreateMatchRoom { name: "Room".into(), password: "pw".into(), fighter_capacity: 8, observer_capacity: 0, ..Default::default() };
        send(&mut z, &mut a, room_cmd::REQ_CREATEMATCHROOM, &create);
        let room_id = z.rooms.spot_of(10001).unwrap().room_id;

        send(&mut z, &mut a, C2ZN_ReqInviteFriend::CMD, &C2ZN_ReqInviteFriend { friend_uin: 10002 });
        let ask: ZN2C_ReqInviteFriend = one(&z.rooms.take_outbox(10002), ZN2C_ReqInviteFriend::CMD);
        assert_eq!((ask.invite_nick_name.as_str(), ask.invite_address.room_info.id), ("Alpha", room_id));
        send(&mut z, &mut b, C2ZN_ResInviteFriend::CMD, &C2ZN_ResInviteFriend { request_id: ask.request_id, invite_uin: 10001, result: sns_err::INVITE_REFUSE, reason: 0 });
        let refused: ZN2C_ResInviteFriend = one(&z.rooms.take_outbox(10001), ZN2C_ResInviteFriend::CMD);
        assert_eq!((refused.result, refused.friend_nick_name.as_str()), (sns_err::INVITE_REFUSE, "Bravo"));

        let out = send(&mut z, &mut b, C2ZN_ReqTrackFriend::CMD, &C2ZN_ReqTrackFriend { type_: 0, friend_uin: 10001 });
        let t: ZN2C_ResTrackFriend = one(&out, ZN2C_ResTrackFriend::CMD);
        assert_eq!((t.result, t.friend_address.room_id), (sns_err::SUCC, room_id));

        let out = send(&mut z, &mut b, C2ZN_ReqTraceEnterMatchRoom::CMD, &C2ZN_ReqTraceEnterMatchRoom { room_id, password: String::new(), type_: 1, friend_uin: 10001 });
        assert_ne!(one::<ZN2C_ResTraceEnterMatchRoom>(&out, ZN2C_ResTraceEnterMatchRoom::CMD).result, err::ZONE_SUCC, "following still needs the password");
        let out = send(&mut z, &mut b, C2ZN_ReqTraceEnterMatchRoom::CMD, &C2ZN_ReqTraceEnterMatchRoom { room_id, password: String::new(), type_: 2, friend_uin: 10001 });
        assert_ne!(one::<ZN2C_ResTraceEnterMatchRoom>(&out, ZN2C_ResTraceEnterMatchRoom::CMD).result, err::ZONE_SUCC, "refused invitation");
        send(&mut z, &mut a, C2ZN_ReqInviteFriend::CMD, &C2ZN_ReqInviteFriend { friend_uin: 10002 });
        z.rooms.take_outbox(10002);
        let out = send(&mut z, &mut b, C2ZN_ReqTraceEnterMatchRoom::CMD, &C2ZN_ReqTraceEnterMatchRoom { room_id, password: String::new(), type_: 2, friend_uin: 10001 });
        let r: ZN2C_ResTraceEnterMatchRoom = one(&out, ZN2C_ResTraceEnterMatchRoom::CMD);
        assert_eq!((r.result, r.room_info.players.len()), (err::ZONE_SUCC, 2));

        z.store.set_sns_privacy(10001, 0).unwrap();
        let out = send(&mut z, &mut b, C2ZN_ReqTrackFriend::CMD, &C2ZN_ReqTrackFriend { type_: 0, friend_uin: 10001 });
        assert_eq!(one::<ZN2C_ResTrackFriend>(&out, ZN2C_ResTrackFriend::CMD).result, sns_err::TRACK_REFUSE);
    }
}
