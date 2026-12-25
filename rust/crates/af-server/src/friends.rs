//! PH SNS. See proto_c2zn.tdr and the script/native consumers at each branch.
//! INFERRED: mailbox identity/replay, duplicate and capacity policy, default
//! group allocation, privacy enforcement, invitation routing, online-list
//! ordering, link refresh timing, UTC calendar and mapping member states to FST.
//! NOT DERIVED: automatic consent, default privacy, invite expiration,
//! chummy accrual and unsolicited status pushes outside login/logout.

use std::collections::HashMap;

use af_proto::friend::*;
use af_proto::ids::err;
use af_proto::mail::{EOMI_ADDFRIEND, EOMI_ADDFRIEND_FAIL, EOMI_ADDFRIEND_SUCC, EOMI_DELFREIND};
use af_proto::{Message, TdrStruct};
use af_store::{Contact, mail::NewMail};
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
const FIND_BY_NICKNAME: u16 = 2;
const MAX_ONLINE_LIST: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Invite {
    inviter: u32,
    invitee: u32,
    room: u64,
    trace_type: u16,
}
impl Invite {
    fn between(self, a: u32, b: u32) -> bool {
        (self.inviter, self.invitee) == (a, b) || (self.inviter, self.invitee) == (b, a)
    }
}

#[derive(Debug, Default)]
pub struct Pending {
    next: u32,
    invite: HashMap<u32, Invite>,
}

impl Pending {
    fn record(&mut self, inviter: u32, invitee: u32, room: u64, trace_type: u16) -> u32 {
        self.invite.retain(|_, i| (i.inviter, i.invitee, i.trace_type) != (inviter, invitee, trace_type));
        loop {
            self.next = self.next.wrapping_add(1).max(1);
            if let std::collections::hash_map::Entry::Vacant(slot) = self.invite.entry(self.next) {
                slot.insert(Invite { inviter, invitee, room, trace_type });
                return self.next;
            }
        }
    }

    pub(crate) fn left_room(&mut self, uin: u32) {
        // Keep incoming invitations when the player leaves to accept one.
        self.invite.retain(|_, i| i.inviter != uin);
    }

    /// Entering a room uses up the invitations to it (launch branch).
    pub(crate) fn consume_room_invites(&mut self, uin: u32, room: u64) {
        self.invite.retain(|_, i| i.invitee != uin || i.room != room);
    }

    pub(crate) fn disconnect(&mut self, uin: u32) {
        self.invite.retain(|_, i| i.inviter != uin && i.invitee != uin);
    }
}

fn decode<T: TdrStruct>(body: &[u8]) -> Result<T> {
    T::from_bytes(body).map_err(|source| ZoneError::Decode { name: T::SPEC.name, source })
}

fn uin32(v: u64) -> u32 {
    u32::try_from(v).unwrap_or(0)
}

fn valid_group_name(name: &str) -> bool {
    // Default__TGUI_FriendList.DefaultFriendGroupName is "Default".
    // TGUI_FriendList.AddFriendGroup / ModifyGroupName and PH INT
    // UTGameUI.TGFriendSystem. The TDR reader bounds the narrow string
    // to 15 bytes plus NUL. CanFriendGroup uses case-sensitive ==.
    !matches!(name, "" | "Default" | "default" | "Blacklist")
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

    // TGOnlineFriendData.FriendStateType and TGUI_FriendList. The
    // participant's state matters: a late arrival can be in a playing
    // room without being in the match.
    pub(crate) fn friend_status(&self, uin: u32) -> FriendStatus {
        let status = if !self.online.contains(&uin) {
            state::OFFLINE
        } else if let Some(status) = self.matchmodes.friend_state(uin) {
            status
        } else if self.rooms.room_of(uin).and_then(|r| r.member(uin)).is_some_and(|m| m.state == af_proto::room::player::STATE_IN_MATCH) {
            state::IN_GAME
        } else {
            state::ONLINE
        };
        FriendStatus { friend_uin: uin.into(), address: self.address(uin), status }
    }

    // GeneralPlayerList.OnReqInviteFriendComplete resolves the pair with
    // GetChannelNameInAllChannels. OnFollowFriendComplete compares both IDs.
    fn address(&self, uin: u32) -> PlayerAddress {
        if !self.online.contains(&uin) {
            return PlayerAddress::default();
        }
        let s = self.rooms.spot_of(uin).unwrap_or_default();
        let sub_channel_id = self.rooms.room_of(uin).map_or_else(|| self.player_channel(uin), |r| r.sub_channel);
        let main_channel_id =
            self.cfg.main_channels().iter().find(|m| m.subs.iter().any(|s| s.0 == sub_channel_id)).map_or(0, |m| u32::from(m.id));
        PlayerAddress {
            main_channel_id,
            sub_channel_id,
            room_id: s.room_id,
            display_id: s.display_id,
            mode_id: s.mode_id,
            map_id: s.map_id,
        }
    }

    /// TGame 0x14f7b76/0x14f7d02 looks up existing entries by type
    /// and UIN before filling names, hence A323 before A340.
    pub(crate) fn sns_frames(&self, uin: u32) -> Result<Vec<AppFrame>> {
        let friends = self.store.friends(uin)?;
        let mut annotations = self.store.friend_annotations(uin)?;
        let enemies = self.store.enemies(uin)?;
        let groups = self.group_list(uin)?;
        let mut out = vec![
            ZN2C_NtfSnsInfoList {
                friend_count: friends.len() as u32,
                // TGUI_FriendList.FriendMark / GfxMovie_PlayerDetailInfo.OnChooseImpression.
                // INFERRED: A323 returns only this viewer's saved annotations.
                friend_list: friends
                    .iter()
                    .map(|c| {
                        let mut info = sns(c, ID_FRIEND);
                        if let Some(saved) = annotations.remove(&c.uin) {
                            info.remark = saved.remark;
                            info.maluation = saved.impressions;
                        }
                        info
                    })
                    .collect(),
                enemy_count: enemies.len() as u32,
                enemy_list: enemies.iter().map(|c| sns(c, ID_ENEMY)).collect(),
                group_count: groups.len() as u32,
                group_list: groups,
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
            // GeneralPlayerList.OnNotifyFriendOnlineStatus refreshes the
            // list unconditionally. GfxMovie_Chat and ChatInMatch apply
            // PF_bRecieveFriendOnlineMessage only to their login text.
            if self.online.contains(&f.uin) {
                self.rooms.push(f.uin, ntf.clone());
            }
        }
        Ok(())
    }

    // TGUI_FriendList.GetMessageTitals -> FilterMessageList removes A306
    // when IdentitySetting is NONE. INFERRED: describe our A307 consent
    // flow as VERIFY for an unset word, so the recipient can answer.
    // NOT DERIVED: retail initial preferences. Never override a saved zero.
    pub(crate) fn friend_privacy(&self, uin: u32) -> Result<u16> {
        Ok(self.store.sns_privacy(uin)?.unwrap_or(PPT_ADD_BY_VERIFY))
    }

    // TGOnlinePlayerData.GetPlayerPrivateInfo. Only an explicitly saved
    // identity preference is authoritative. NOT DERIVED: initial policy or
    // automatic acceptance. Never create a friendship without A307.
    // INFERRED: keep unsaved numeric search and follow available until A325.
    fn add_error(&self, from: u32, to: u32) -> Result<Option<u16>> {
        Ok(if self.store.is_friend(from, to)? {
            Some(sns_err::FRIEND_ALREADY_EXIST)
        } else if self.store.is_enemy(from, to)? {
            Some(sns_err::FRIEND_IN_ENEMY_LIST)
        } else if self.store.is_enemy(to, from)? || self.store.sns_privacy(to)?.is_some_and(|f| f & PP_IDENTITY == PPT_ADD_BY_NONE) {
            Some(sns_err::ADDFRIEND_REFUSE)
        } else if self.store.friends(from)?.len() >= MAX_FRIEND_NUM || self.store.friends(to)?.len() >= MAX_FRIEND_NUM {
            Some(sns_err::BEYOND_FRIEND_LIMIT)
        } else {
            None
        })
    }

    // TDR A324 / EOMI_DELFREIND: the other side sees the remover's
    // name, time and message ID. No notification for a stranger.
    fn unlink_contact(&mut self, me: u32, other: u32, nick: &str, now: i64, block: bool) -> Result<bool> {
        let msg_id = self.store.end_friendship(
            &NewMail { receiver: other, sender: me, sender_nickname: nick, operator_id: EOMI_DELFREIND, sent_at: now, content: &[] },
            block,
        )?;
        if block {
            self.pending.invite.retain(|_, i| !i.between(me, other));
        }
        if let Some(id) = msg_id {
            self.push_mail(
                other,
                [ZN2C_NtfBeDelFriend {
                    friend_uin: me.into(),
                    friend_nickname: nick.into(),
                    time: TdrDateTime::from_unix_utc(now),
                    msg_id: id,
                }
                .frame()?],
            );
        }
        Ok(msg_id.is_some())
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

    // NOT DERIVED: whether the host sends a synthetic default group.
    // PH native has its own "default" references (0x1d972f0/0x1d97f8c).
    // INFERRED: keep the ten TDR slots for saved groups and group 0 on new contacts.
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
            // TGOnlineClient.OnlineRequest_GetFriendStatus. 0x14bf880
            // sets Count and 0x14bf9a6 the caller type. Empty A303 is
            // also observed from PH. INFERRED: only expand an empty SNS poll.
            C2ZN_ReqFriendsStatus::CMD => {
                let r: C2ZN_ReqFriendsStatus = decode(body)?;
                let uins: Vec<u32> = if r.friend_uin_lst.is_empty() && r.type_ == EGSTE_SNS {
                    self.store.friends(me)?.iter().map(|f| f.uin).collect()
                } else {
                    r.friend_uin_lst.iter().map(|u| uin32(*u)).collect()
                };
                let list: Vec<FriendStatus> = uins.into_iter().take(MAX_FRIEND_NUM).map(|u| self.friend_status(u)).collect();
                Ok(vec![ZN2C_ResFriendStatus { count: list.len() as i16, type_: r.type_, friend_status_lst: list }.frame()?])
            }
            // GfxMovie_AddFriend.AddFriend and TGMessageManager.bIsFriend:
            // check self, existing contacts, blacklist and list capacity.
            // 0x14cbd46 sends the UIN, nickname and remark, not an AddType.
            C2ZN_ReqAddFriend::CMD => {
                let r: C2ZN_ReqAddFriend = decode(body)?;
                let target = self.resolve(r.respondent_uin, &r.respondent_nickname)?;
                let nick = match target {
                    Some(t) => self.store.nickname_of(t)?,
                    None => None,
                };
                let fail = |result| -> Result<Vec<AppFrame>> {
                    Ok(vec![
                        ZN2C_ResAddFriend {
                            result,
                            respondent_uin: target.map_or(r.respondent_uin, u64::from),
                            respondent_nick_name: nick.clone().unwrap_or_else(|| r.respondent_nickname.clone()),
                            time,
                            msg_id: 0,
                        }
                        .frame()?,
                    ])
                };
                let Some(t) = target.filter(|t| *t != me && nick.is_some() && !my_nick.is_empty()) else {
                    return fail(sns_err::FAIL);
                };
                if let Some(result) = self.add_error(me, t)? {
                    return fail(result);
                }
                let Some(request_id) = self.store.request_friend(&NewMail {
                    receiver: t,
                    sender: me,
                    sender_nickname: &my_nick,
                    operator_id: EOMI_ADDFRIEND,
                    content: &r.to_bytes()?,
                    sent_at: now,
                })?
                else {
                    return Ok(vec![]);
                };
                // TGMessageManager.SingleMessage/MessageResponse_Ok. Once
                // profiled, deliver A306. Otherwise the login AB02 carries it.
                let ask = ZN2C_ReqAddFriend {
                    request_id,
                    proposer_uin: me.into(),
                    proposer_nickname: my_nick,
                    remark: r.remark,
                    time,
                    msg_id: request_id.into(),
                }
                .frame()?;
                self.push_mail(t, [ask]);
                Ok(vec![])
            }
            // 0x14cbfab..0x14cc027 copies result, proposer UIN and RequestId.
            // GfxMovie_LoginLobby.OnAddFriendComplete and GeneralPlayerList
            // refresh XP, team and status only for SNS_ADDFRID_AGREE.
            C2ZN_ResAddFriend::CMD => {
                let r: C2ZN_ResAddFriend = decode(body)?;
                let proposer = uin32(r.proposer_uin);
                if proposer == 0 || proposer == me || !matches!(r.result, sns_err::ADDFRIEND_AGREE | sns_err::ADDFRIEND_REFUSE) {
                    return Ok(vec![]);
                }
                let mut result = r.result;
                if result == sns_err::ADDFRIEND_AGREE
                    && let Some(e) = self.add_error(proposer, me)?
                {
                    result = e;
                }
                let accepted = result == sns_err::ADDFRIEND_AGREE;
                let Some(msg_id) = self.store.answer_friend(
                    r.request_id,
                    &NewMail {
                        receiver: proposer,
                        sender: me,
                        sender_nickname: &my_nick,
                        operator_id: if accepted { EOMI_ADDFRIEND_SUCC } else { EOMI_ADDFRIEND_FAIL },
                        content: &[],
                        sent_at: now,
                    },
                )?
                else {
                    return Ok(vec![]);
                };
                let res = ZN2C_ResAddFriend { result, respondent_uin: me.into(), respondent_nick_name: my_nick, time, msg_id }.frame()?;
                self.push_mail(proposer, [res]);
                if !accepted {
                    return Ok(vec![]);
                }
                self.social_achievements(proposer)?;
                self.social_achievements(me)?;
                // A307 -> A323 and A308 -> A323 observed in serve*.out.
                if self.mail_ready.contains(&proposer) {
                    self.push_mail(proposer, self.sns_frames(proposer)?);
                }
                self.sns_frames(me)
            }
            // TGUI_FriendList delete confirmation -> OnDeleteFriendComplete.
            C2ZN_ReqDelFriend::CMD => {
                let r: C2ZN_ReqDelFriend = decode(body)?;
                let had = self.unlink_contact(me, uin32(r.friend_uin), &my_nick, now, false)?;
                Ok(vec![
                    ZN2C_ResDelFriend { del_friend_uin: r.friend_uin, result: if had { sns_err::SUCC } else { sns_err::FAIL } }.frame()?,
                ])
            }
            // TGUI_FriendList.OnMoveFriendToBlackList_Confirm sends A30B
            // alone. GfxMovie_LoginLobby.OnAddEnemyCallback distinguishes
            // duplicate and full. No new contact for an unknown UIN.
            C2ZN_ReqAddEnemy::CMD => {
                let r: C2ZN_ReqAddEnemy = decode(body)?;
                let target = self.resolve(r.enemy_uin, &r.enemy_nick_name)?.filter(|t| *t != me);
                let result = match target {
                    None => sns_err::FAIL,
                    Some(t) if self.store.nickname_of(t)?.is_none() => sns_err::FAIL,
                    Some(t) if self.store.is_enemy(me, t)? => sns_err::ENEMY_ALREADY_EXIST,
                    Some(_) if self.store.enemies(me)?.len() >= MAX_ENEMY_NUM => sns_err::BEYOND_ENEMY_LIMIT,
                    Some(t) => {
                        self.unlink_contact(me, t, &my_nick, now, true)?;
                        sns_err::SUCC
                    }
                };
                Ok(vec![ZN2C_ResAddEnemy { add_enemy_uin: target.map_or(r.enemy_uin, u64::from), result }.frame()?])
            }
            // TGOnlineClient.OnlineRequest_DeleteEnemy, TGOnlineFriendData.RemoveEnemyInfo.
            C2ZN_ReqDelEnemy::CMD => {
                let r: C2ZN_ReqDelEnemy = decode(body)?;
                let ok = self.store.remove_enemy(me, uin32(r.enemy_uin))?;
                Ok(vec![ZN2C_ResDelEnemy { del_enemy_uin: r.enemy_uin, result: if ok { sns_err::SUCC } else { sns_err::FAIL } }.frame()?])
            }
            C2ZN_ReqFindFriend::CMD => {
                let r: C2ZN_ReqFindFriend = decode(body)?;
                // GfxMovie_AddFriend.QueryFriend / OnQueryFriendComplete.
                // TGOnlinePlayerData.PP_bCanBeFoundByUin gates numeric search only.
                let found = match r.type_ {
                    FIND_BY_UIN => self.resolve(r.friend_uin, "")?,
                    FIND_BY_NICKNAME => self.resolve(0, &r.friend_nick_name)?,
                    _ => None,
                };
                let found = match found {
                    Some(u) if r.type_ == FIND_BY_UIN && self.store.sns_privacy(u)?.is_some_and(|f| f & PP_FIND_BY_UIN == 0) => None,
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
                            friend_privacy_flags: self.friend_privacy(u)?,
                        },
                        None => ZN2C_ResFindFriend {
                            result: err::ZONE_FAIL,
                            friend_uin: r.friend_uin,
                            friend_nick_name: r.friend_nick_name,
                            ..Default::default()
                        },
                    }
                    .frame()?,
                ])
            }
            // TGUI_FriendList.ChangeGroup / OnModifyFriendGroupComplete.
            // TGOnlineFriendData.FFriendInfo initializes GroupID to zero.
            C2ZN_ReqModFriendGroup::CMD => {
                let r: C2ZN_ReqModFriendGroup = decode(body)?;
                let group_ok = r.new_group_id == 0 || self.store.friend_groups(me)?.iter().any(|(g, _)| *g == r.new_group_id);
                let ok = group_ok && self.store.set_friend_group(me, uin32(r.friend_uin), r.new_group_id)?;
                Ok(vec![
                    ZN2C_ResModFriendGroup { friend_uin: r.friend_uin, result: if ok { sns_err::SUCC } else { sns_err::FAIL } }.frame()?,
                ])
            }
            // TGUI_FriendList.AddFriendGroup / OnAddGroupComplete refreshes the list
            C2ZN_ReqAddGroup::CMD => {
                let r: C2ZN_ReqAddGroup = decode(body)?;
                let name = r.group_name;
                let result = if !valid_group_name(&name) || self.store.friend_groups(me)?.iter().any(|(_, n)| *n == name) {
                    sns_err::BAD_GROUP_NAME
                } else if self.store.add_friend_group(me, &name, MAX_FRIENDGROUP_NUM)?.is_some() {
                    sns_err::SUCC
                } else {
                    sns_err::FAIL
                };
                let groups = self.group_list(me)?;
                Ok(vec![ZN2C_ResAddGroup { result, count: groups.len() as u16, sns_group_info: groups }.frame()?])
            }
            // TGUI_FriendList.DelectGroup sends a one-way notification
            C2ZN_NtfDeleteGroup::CMD => {
                let r: C2ZN_NtfDeleteGroup = decode(body)?;
                self.store.delete_friend_group(me, r.group_id)?;
                Ok(Vec::new())
            }
            // TGUI_FriendList.ModifyGroupName / OnResRenameGroup (A346)
            C2ZN_ReqRenameGroup::CMD => {
                let r: C2ZN_ReqRenameGroup = decode(body)?;
                let g = r.sns_group_info;
                let taken = self.store.friend_groups(me)?.iter().any(|(_, n)| *n == g.group_name);
                let result = if !valid_group_name(&g.group_name) || taken {
                    sns_err::BAD_GROUP_NAME
                } else if self.store.rename_friend_group(me, g.group_id, &g.group_name)? {
                    sns_err::SUCC
                } else {
                    sns_err::FAIL
                };
                Ok(vec![ZN2C_ResRenameGroup { result, sns_group_info: g }.frame()?])
            }
            // TGUI_FriendList.SavePrivateSettings sends TGOnlinePlayerData.PrivateFlag
            C2ZN_NtfSetPrivacyStatus::CMD => {
                let r: C2ZN_NtfSetPrivacyStatus = decode(body)?;
                self.store.set_sns_privacy(me, r.privacy_flags)?;
                Ok(Vec::new())
            }
            // GfxMovie_GeneralPlayerList.InviteFriend / OnReqInviteFriendComplete.
            C2ZN_ReqInviteFriend::CMD => {
                let r: C2ZN_ReqInviteFriend = decode(body)?;
                let t = uin32(r.friend_uin);
                let t_nick = self.store.nickname_of(t)?.unwrap_or_default();
                let fail = |result| -> Result<Vec<AppFrame>> {
                    Ok(vec![ZN2C_ResInviteFriend { friend_nick_name: t_nick.clone(), result, reason: 0 }.frame()?])
                };
                let Some(room) = self.rooms.basic_of(me) else { return fail(sns_err::FAIL) };
                if !self.online.contains(&t) {
                    return fail(sns_err::NOT_LOGIN);
                }
                if self.rooms.spot_of(t).is_some_and(|s| s.room_id == room.id) {
                    return fail(sns_err::SAME_ADDR);
                }
                // INFERRED: mirror the explicit refusal when blocked.
                if self.store.is_enemy(t, me)? || self.store.is_enemy(me, t)? {
                    return fail(sns_err::INVITE_REFUSE);
                }
                let id = self.pending.record(me, t, room.id, 2);
                let addr = self.address(me);
                let ask = ZN2C_ReqInviteFriend {
                    request_id: id,
                    invite_uin: me.into(),
                    invite_nick_name: my_nick,
                    invite_address: InviteAddress {
                        main_channel_id: addr.main_channel_id,
                        sub_channel_id: addr.sub_channel_id,
                        room_info: room,
                    },
                }
                .frame()?;
                self.rooms.push(t, ask);
                Ok(vec![])
            }
            // GeneralPlayerList rejects with A315, LoginLobby also supplies
            // the special-panel reason. Acceptance goes directly to A120.
            C2ZN_ResInviteFriend::CMD => {
                let r: C2ZN_ResInviteFriend = decode(body)?;
                let Some(&inv) = self.pending.invite.get(&r.request_id) else { return Ok(vec![]) };
                if inv.invitee != me
                    || inv.trace_type != 2
                    || r.invite_uin != u64::from(inv.inviter)
                    || !matches!(r.result, sns_err::INVITE_REFUSE | sns_err::INVITE_SPECIAL_PANEL)
                {
                    return Ok(vec![]);
                }
                self.pending.invite.remove(&r.request_id);
                if self.online.contains(&inv.inviter) && self.rooms.room_of(inv.inviter).is_some_and(|room| room.id == inv.room) {
                    self.rooms
                        .push(inv.inviter, ZN2C_ResInviteFriend { friend_nick_name: my_nick, result: r.result, reason: r.reason }.frame()?);
                }
                Ok(vec![])
            }
            // TGUI_FriendList.FollowFriend and GeneralPlayerList.FollowFriend
            // can target different relationships. Use the saved PP/PF word,
            // not a relationship asserted by the sender.
            C2ZN_ReqTrackFriend::CMD => {
                let r: C2ZN_ReqTrackFriend = decode(body)?;
                let t = uin32(r.friend_uin);
                let follow = if self.store.is_friend(t, me)? { PF_ALLOW_FOLLOW_BY_FRIEND } else { PF_ALLOW_FOLLOW_BY_STRANGER };
                let result = if !self.online.contains(&t) {
                    sns_err::NOT_LOGIN
                } else if self.store.is_enemy(t, me)?
                    || self.store.is_enemy(me, t)?
                    || self.store.sns_privacy(t)?.is_some_and(|f| f & follow == 0)
                {
                    sns_err::TRACK_REFUSE
                } else if self.matchmodes.friend_state(t) == Some(state::IN_PERSONAL) {
                    ZONE_FAIL_IN_PM_MATCH
                } else {
                    sns_err::SUCC
                };
                let friend_address = if result == sns_err::SUCC { self.address(t) } else { PlayerAddress::default() };
                Ok(vec![ZN2C_ResTrackFriend { friend_uin: r.friend_uin, friend_address, result }.frame()?])
            }
            // GeneralPlayerList.OnAcceptPublicInvited / TraceEnterRoom sends
            // room, type (2 friend, 3 local) and SNSUin. INFERRED: a refused, unrelated
            // or stale invitation cannot authorize a password-free join.
            C2ZN_ReqTraceEnterMatchRoom::CMD => {
                let r: C2ZN_ReqTraceEnterMatchRoom = decode(body)?;
                let inviter = uin32(r.friend_uin);
                let invite = Invite { inviter, invitee: me, room: r.room_id, trace_type: r.type_ };
                let invited = self.pending.invite.values().any(|i| *i == invite)
                    && self.rooms.room_of(inviter).is_some_and(|room| room.id == r.room_id);
                let (mut out, result, room) = self.join_room(me, my_nick, r.room_id, (!invited).then_some(r.password.as_str()))?;
                if result == err::ZONE_SUCC {
                    self.pending.invite.retain(|_, i| i.invitee != me || i.room != r.room_id);
                }
                out.push(ZN2C_ResTraceEnterMatchRoom { result, room_info: room.unwrap_or_default() }.frame()?);
                Ok(out)
            }
            // INFERRED: GeneralPlayerList stores InvitedPlayerUin as SNSUin and
            // uses EINVITEDBYROOMOWNER. No offline invitations.
            C2ZN_ReqInviteLocalPlayer::CMD => {
                let r: C2ZN_ReqInviteLocalPlayer = decode(body)?;
                let Some(room) = self.rooms.basic_of(me) else { return Ok(Vec::new()) };
                let room_id = room.id;
                let sub_channel_id = self.address(me).sub_channel_id;
                let ntf = ZN2C_NtfInvitedIntoRoom { invitee_uin: me.into(), invitee_nickname: my_nick, sub_channel_id, room_info: room }
                    .frame()?;
                for u in r.uins.iter().map(|u| uin32(*u)) {
                    // OnNtfInvitedPlayerIntoRoom returns immediately on a different sub-channel.
                    if u != me
                        && self.online.contains(&u)
                        && self.player_channel(u) == sub_channel_id
                        && !self.store.is_enemy(u, me)?
                        && !self.store.is_enemy(me, u)?
                    {
                        self.pending.record(me, u, room_id, 3);
                        self.rooms.push(u, ntf.clone());
                    }
                }
                Ok(Vec::new())
            }
            // GfxMovie_LoginLobby.ReqGetFriendExp batches UINs per system.
            C2ZN_ReqPlayerExp::CMD => {
                let r: C2ZN_ReqPlayerExp = decode(body)?;
                let exps = r.uins.iter().map(|u| self.store.experience_of(uin32(*u))).collect::<std::result::Result<Vec<_>, _>>()?;
                Ok(vec![ZN2C_ResPlayerExp { type_: r.type_, count: r.uins.len() as u16, uins: r.uins, exps }.frame()?])
            }
            // TGOnlineClient.OnlineRequest_GetOnlinePlayer, PH PlayerOnlineInfo.
            // NOT DERIVED: selection order. Keep the existing stable UIN order.
            C2ZN_ReqPlayerOnline::CMD => {
                decode::<C2ZN_ReqPlayerOnline>(body)?;
                let mut uins: Vec<u32> = self.online.iter().copied().filter(|u| *u != me).collect();
                uins.sort_unstable();
                let mut players = Vec::new();
                // TGUI_GeneralPlayerList.OnGetOnlinePlayerClanComplete
                // matches A33F rows by UIN. INFERRED: send after A33E.
                let mut clan_names = Vec::new();
                for u in uins {
                    if players.len() == MAX_ONLINE_LIST {
                        break;
                    }
                    let Some(nickname) = self.store.nickname_of(u)? else { continue };
                    let clan_name = match self.store.clan_of(u)? {
                        Some((id, _)) => self.store.clan(id)?.map(|c| c.name).unwrap_or_default(),
                        None => String::new(),
                    };
                    clan_names.push(PlayerClanName { uin: u.into(), clan_name });
                    players.push(PlayerOnlineInfo {
                        uin: u64::from(u),
                        nickname,
                        experience: self.store.experience_of(u)?,
                        status: self.friend_status(u).status,
                    });
                }
                let count = players.len() as u16;
                Ok(vec![ZN2C_ResPlayerOnline { count, players }.frame()?, ZN2C_ResPlayerOnlineClan { count, clan_names }.frame()?])
            }
            other => Err(ZoneError::Unhandled(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    mod flows;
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
        z.mail_ready.insert(uin);
        z.rooms.take_outbox(uin);
        c
    }

    fn send<M: TdrStruct>(z: &mut ZoneService, c: &mut Client, cmd: u16, m: &M) -> Vec<AppFrame> {
        let req = ClientFrame { seq: 1, frame: AppFrame::zone(cmd, m.to_bytes().unwrap()) };
        z.handle_client(c, &req).unwrap()
    }

    fn one<T: TdrStruct>(frames: &[AppFrame], cmd: u16) -> T {
        let f = frames
            .iter()
            .find(|f| f.cmd == cmd)
            .unwrap_or_else(|| panic!("no {cmd:#06x} in {:?}", frames.iter().map(|f| f.cmd).collect::<Vec<_>>()));
        T::from_bytes(&f.body).unwrap()
    }

    fn befriend(z: &mut ZoneService, a: &mut Client, b: &mut Client) {
        send(z, a, C2ZN_ReqAddFriend::CMD, &C2ZN_ReqAddFriend { respondent_nickname: "Bravo".into(), ..Default::default() });
        let ask: ZN2C_ReqAddFriend = one(&z.rooms.take_outbox(b.uin), ZN2C_ReqAddFriend::CMD);
        assert_eq!((ask.proposer_uin, ask.proposer_nickname.as_str()), (u64::from(a.uin), "Alpha"));
        let out = send(
            z,
            b,
            C2ZN_ResAddFriend::CMD,
            &C2ZN_ResAddFriend {
                request_id: ask.request_id,
                result: sns_err::ADDFRIEND_AGREE,
                proposer_uin: ask.proposer_uin,
                ..Default::default()
            },
        );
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

        let out =
            send(&mut z, &mut a, C2ZN_ReqFriendsStatus::CMD, &C2ZN_ReqFriendsStatus { count: 1, type_: 0, friend_uin_lst: vec![10002] });
        let st: ZN2C_ResFriendStatus = one(&out, ZN2C_ResFriendStatus::CMD);
        assert_eq!((st.count, st.friend_status_lst[0].status), (1, state::ONLINE));

        let again = send(&mut z, &mut a, C2ZN_ReqAddFriend::CMD, &C2ZN_ReqAddFriend { respondent_uin: 10002, ..Default::default() });
        assert_eq!(one::<ZN2C_ResAddFriend>(&again, ZN2C_ResAddFriend::CMD).result, sns_err::FRIEND_ALREADY_EXIST);

        z.on_disconnect(10002);
        let gone: ZN2C_NtfFriendLoginOut = one(&z.rooms.take_outbox(10001), ZN2C_NtfFriendLoginOut::CMD);
        assert_eq!((gone.friend_uin, gone.type_), (10002, EFST_LOGOUT));
        z.on_connect(10002);
        z.mail_ready.insert(10002);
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
        send(
            &mut z,
            &mut b,
            C2ZN_ResAddFriend::CMD,
            &C2ZN_ResAddFriend {
                request_id: ask.request_id,
                result: sns_err::ADDFRIEND_REFUSE,
                proposer_uin: ask.proposer_uin,
                ..Default::default()
            },
        );
        assert_eq!(one::<ZN2C_ResAddFriend>(&z.rooms.take_outbox(10001), ZN2C_ResAddFriend::CMD).result, sns_err::ADDFRIEND_REFUSE);
        player(&mut z, 10003, "Charlie");
        z.on_disconnect(10003);
        let out = send(
            &mut z,
            &mut a,
            C2ZN_ReqAddFriend::CMD,
            &C2ZN_ReqAddFriend { respondent_nickname: "charlie".into(), ..Default::default() },
        );
        assert!(out.is_empty());
        assert_eq!(z.store.mailbox(10003).unwrap()[0].operator_id, EOMI_ADDFRIEND);
    }

    #[test]
    fn find_groups_and_blacklist() {
        let mut z = svc();
        let mut a = player(&mut z, 10001, "Alpha");
        let mut b = player(&mut z, 10002, "Bravo");
        let out = send(
            &mut z,
            &mut a,
            C2ZN_ReqFindFriend::CMD,
            &C2ZN_ReqFindFriend { type_: 2, friend_nick_name: "BRAVO".into(), ..Default::default() },
        );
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

        let create = ReqCreateMatchRoom {
            name: "Room".into(),
            password: "pw".into(),
            fighter_capacity: 8,
            observer_capacity: 0,
            ..Default::default()
        };
        send(&mut z, &mut a, room_cmd::REQ_CREATEMATCHROOM, &create);
        let room_id = z.rooms.spot_of(10001).unwrap().room_id;

        send(&mut z, &mut a, C2ZN_ReqInviteFriend::CMD, &C2ZN_ReqInviteFriend { friend_uin: 10002 });
        let ask: ZN2C_ReqInviteFriend = one(&z.rooms.take_outbox(10002), ZN2C_ReqInviteFriend::CMD);
        assert_eq!((ask.invite_nick_name.as_str(), ask.invite_address.room_info.id), ("Alpha", room_id));
        send(
            &mut z,
            &mut b,
            C2ZN_ResInviteFriend::CMD,
            &C2ZN_ResInviteFriend { request_id: ask.request_id, invite_uin: 10001, result: sns_err::INVITE_REFUSE, reason: 0 },
        );
        let refused: ZN2C_ResInviteFriend = one(&z.rooms.take_outbox(10001), ZN2C_ResInviteFriend::CMD);
        assert_eq!((refused.result, refused.friend_nick_name.as_str()), (sns_err::INVITE_REFUSE, "Bravo"));

        let out = send(&mut z, &mut b, C2ZN_ReqTrackFriend::CMD, &C2ZN_ReqTrackFriend { type_: 0, friend_uin: 10001 });
        let t: ZN2C_ResTrackFriend = one(&out, ZN2C_ResTrackFriend::CMD);
        assert_eq!((t.result, t.friend_address.room_id), (sns_err::SUCC, room_id));

        let out = send(
            &mut z,
            &mut b,
            C2ZN_ReqTraceEnterMatchRoom::CMD,
            &C2ZN_ReqTraceEnterMatchRoom { room_id, password: String::new(), type_: 1, friend_uin: 10001 },
        );
        assert_ne!(
            one::<ZN2C_ResTraceEnterMatchRoom>(&out, ZN2C_ResTraceEnterMatchRoom::CMD).result,
            err::ZONE_SUCC,
            "following still needs the password"
        );
        let out = send(
            &mut z,
            &mut b,
            C2ZN_ReqTraceEnterMatchRoom::CMD,
            &C2ZN_ReqTraceEnterMatchRoom { room_id, password: String::new(), type_: 2, friend_uin: 10001 },
        );
        assert_ne!(one::<ZN2C_ResTraceEnterMatchRoom>(&out, ZN2C_ResTraceEnterMatchRoom::CMD).result, err::ZONE_SUCC, "already refused");
        send(&mut z, &mut a, C2ZN_ReqInviteFriend::CMD, &C2ZN_ReqInviteFriend { friend_uin: 10002 });
        let out = send(
            &mut z,
            &mut b,
            C2ZN_ReqTraceEnterMatchRoom::CMD,
            &C2ZN_ReqTraceEnterMatchRoom { room_id, password: String::new(), type_: 2, friend_uin: 10001 },
        );
        let r: ZN2C_ResTraceEnterMatchRoom = one(&out, ZN2C_ResTraceEnterMatchRoom::CMD);
        assert_eq!((r.result, r.room_info.players.len()), (err::ZONE_SUCC, 2));

        z.store.set_sns_privacy(10001, 0).unwrap();
        let out = send(&mut z, &mut b, C2ZN_ReqTrackFriend::CMD, &C2ZN_ReqTrackFriend { type_: 0, friend_uin: 10001 });
        assert_eq!(one::<ZN2C_ResTrackFriend>(&out, ZN2C_ResTrackFriend::CMD).result, sns_err::TRACK_REFUSE);
    }
}
