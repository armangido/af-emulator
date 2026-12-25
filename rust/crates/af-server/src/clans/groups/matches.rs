//! TGTeamMatchController.GetOpenTeamMatchManagerInfo starts a temporary
//! group with the local player as leader and ID zero. A positive ID denotes
//! a permanent group (bHasMatchGroup). Only its leader can manage it.
//! INFERRED: use the TDR invite limit for pending offers and SEND_TOO_FAST
//! for duplicates. A temporary group is materialized on first acceptance. Only
//! the exact accepted roster may be promoted. Invitations expire on departure,
//! disconnect, disband or promotion. No guessed clock or group price.
//! NOT DERIVED: the script does not expose a group fee, season, rank or
//! scores. Reads have empty records and registration does not debit money.
//! NOT DERIVED: B070 sender and B071 record semantics. Validate only.
use super::*;

fn group_error(a: Actor, g: Option<&MatchGroup>, temp: i32, manage: bool) -> i32 {
    if a.clan == 0 {
        return NO_CLAN;
    }
    let Some(g) = g else { return CLAN_ERR_NO_GROUP };
    if i32::from(g.id == 0) != temp {
        CLAN_ERR_NO_GROUP
    } else if manage && g.leader != a.uin {
        NO_PRIORITY
    } else {
        SUCC
    }
}
impl ZoneService {
    // TGOnlineTeamRoom.DealWithMemberStateChange in TGame.exe 0x158aa1b
    // saves MemberInfoA. 0x158b81a..8e9 and 0x158b951..9ee distinguish
    // leader creation/dissolution by A.GroupPost and the previous GroupID.
    // 0x158b9f3 handles permanent kicks, 0x158baab and 0x158bb19 temporary
    // removal and disband. INFERRED: scope these events to the affected
    // roster, including the departing member. B is the initiator.
    fn match_refresh(&mut self, g: &MatchGroup, who: u32, by: u32, kind: u8) -> Result<()> {
        let roster = self.store.clan_members(g.clan)?;
        let Some(m) = roster.iter().find(|m| m.uin == who) else {
            return Ok(());
        };
        let mut subject = self.clan_player(m);
        subject.group_id = g.id;
        if let Some((_, role)) = g.members.iter().find(|(u, _)| *u == who) {
            subject.group_role = *role;
        }
        let frame = ZN2C_NtfRefreshPlayer {
            refresh_type: kind,
            player_info_a: subject,
            player_info_b: roster
                .iter()
                .find(|m| m.uin == by && by != who)
                .map(|m| self.clan_player(m))
                .unwrap_or_default(),
            ..Default::default()
        }
        .frame()?;
        for &(u, _) in &g.members {
            if self.online.contains(&u) {
                self.rooms.push(u, frame.clone());
            }
        }
        Ok(())
    }

    fn invitation_check(&self, a: Actor, guest: u32, temp: i32) -> Result<i32> {
        if a.clan == 0 {
            return Ok(NO_CLAN);
        }
        if guest == a.uin || !matches!(temp, 0 | 1) || self.member_of(a.clan, guest)?.is_none() {
            return Ok(NO_PRIORITY);
        }
        if !self.online.contains(&guest) {
            return Ok(INVITE_NO_ONLINE);
        }
        let g = self.store.clan_group_of(a.uin)?;
        if g.is_some() || temp != 1 {
            let result = group_error(a, g.as_ref(), temp, true);
            if result != SUCC {
                return Ok(result);
            }
        }
        if g.is_some_and(|g| g.members.len() >= MAX_CLAN_GROUP_MEMBERS) {
            return Ok(CLAN_ERR_INVALID_MEMBER_COUNT);
        }
        Ok(match self.store.clan_group_of(guest)? {
            Some(g) if g.id == 0 => CLAN_ERR_ALREADY_IN_TEMP_GROUP,
            Some(_) => CLAN_ERR_ALREADY_JOIN_GROUP,
            None => SUCC,
        })
    }
    // TGTeamMatchController.OnCreateGroupBtnClicked and OnVeriyTeamGroupName.
    // INFERRED: reject blank/control text and case-insensitive clan-local duplicates.
    fn verify_group(&self, a: Actor, name: &str) -> Result<i32> {
        if a.clan == 0 {
            return Ok(NO_CLAN);
        }
        if !extra::clean(name)
            || self
                .store
                .clan_group_list(a.clan)?
                .iter()
                .any(|(_, n)| n.eq_ignore_ascii_case(name))
        {
            return Ok(NAME_FAIL);
        }
        Ok(SUCC)
    }
    fn create_group(
        &mut self,
        a: Actor,
        r: C2ZN_ReqCreateClanGroup,
    ) -> Result<ZN2C_ResCreateClanGroup> {
        let mut res = ZN2C_ResCreateClanGroup {
            result: self.verify_group(a, &r.clan_group_name)?,
            clan_group_name: r.clan_group_name,
            ..Default::default()
        };
        if res.result != SUCC {
            return Ok(res);
        }
        // Default__TGOnlineLocalTeamGameData.MATCHPALYERCOUNT_MIN/MAX = 5/8.
        // TGame.exe 0x15608c3..0x15608e7 caps the local roster at eight,
        // 0x15609d5..0x1560a04 serializes each player starting at index 0.
        // GfxMovie_TeamMatchManager.OnCreateTeamGroup consumes failed UINs.
        let requested: HashSet<_> = r.members.iter().copied().collect();
        if !(5..=MAX_CLAN_GROUP_MEMBERS).contains(&requested.len())
            || requested.len() != r.members.len()
            || !requested.contains(&u64::from(a.uin))
        {
            res.result = CLAN_ERR_INVALID_MEMBER_COUNT;
            return Ok(res);
        }
        let g = self.store.clan_group_of(a.uin)?;
        for &v in &r.members {
            if self
                .store
                .clan_group_of(uin32(v))?
                .is_some_and(|m| m.id != 0 || m.leader != a.uin)
            {
                res.fail_members.push(v);
            }
        }
        res.fail_member_count = res.fail_members.len() as i32;
        if !res.fail_members.is_empty() {
            res.result = CLAN_ERR_ALREADY_JOIN_GROUP;
            return Ok(res);
        }
        let Some(g) = g.filter(|g| {
            g.leader == a.uin
                && g.id == 0
                && g.members.len() == requested.len()
                && g.members
                    .iter()
                    .all(|(u, _)| requested.contains(&u64::from(*u)))
        }) else {
            res.result = CLAN_ERR_INVALID_MEMBER_COUNT;
            return Ok(res);
        };
        let list = self.store.clan_group_list(a.clan)?;
        // INFERRED: lowest unused ID, scoped to clan.
        if let Some(id) = (1..=MAX_CLAN_GROUP_COUNT).find(|id| !list.iter().any(|(n, _)| n == id))
            && self
                .store
                .promote_temp_group(&g, id, &res.clan_group_name)?
        {
            res.clan_group_id = id;
            let promoted = MatchGroup { id, ..g };
            self.match_refresh(&promoted, a.uin, a.uin, ECLANPLAYERREFRESH_JOINGROUP)?;
        } else {
            res.result = FAIL
        }
        Ok(res)
    }
    pub(super) fn match_group(&mut self, a: Actor, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let body = &req.frame.body;
        let clan = a.clan;
        match req.frame.cmd {
            // TGTeamMatchController.ReqInviteJoinTeamMatchGroup, OnResInviteJoinTeamGroup.
            C2ZN_ReqInviteJoinClanGroup::CMD => {
                let r: C2ZN_ReqInviteJoinClanGroup = decode(body)?;
                let guest = uin32(r.invited_uin);
                let mut result = self.invitation_check(a, guest, r.is_temporary)?;
                if result == SUCC {
                    if self.store.invite_group(a.uin, guest, r.is_temporary == 1)? {
                        self.rooms.push(
                            guest,
                            ZN2C_ReqConfirmJoinClanGroupInvite {
                                req_uin: a.uin.into(),
                                is_temporary: r.is_temporary,
                            }
                            .frame()?,
                        );
                        return Ok(vec![]);
                    }
                    result = CLAN_ERR_SEND_TOO_FAST;
                }
                reply(ZN2C_ResInviteJoinClanGroup {
                    req_uin: a.uin.into(),
                    invited_uin: r.invited_uin,
                    is_temporary: r.is_temporary,
                    result,
                    flag: 1,
                })
            }
            // TGTeamMatchController.OnAcceptTeamMatchGroupInvited/OnRefuseTeamMatchGroupInvited
            // and OnResInviteJoinTeamGroup. TGame.exe 0x1575b3f..0x1575b8c sets
            // bInvited = Flag == 0, selecting ReqUin for the guest, InvitedUin
            // otherwise. 0x1560c49..63 writes boolean IsAgree and IsTemporary.
            // INFERRED: use 1 for the nonzero sender flag. Refusal is
            // successful for the responder and DISAGREE for the sender.
            C2ZN_ResConfirmJoinClanGroupInvite::CMD => {
                let r: C2ZN_ResConfirmJoinClanGroupInvite = decode(body)?;
                let leader = uin32(r.req_uin);
                let temp = r.is_temporary == 1;
                if r.is_agree > 1
                    || !matches!(r.is_temporary, 0 | 1)
                    || !self.store.take_group_invite(leader, a.uin, temp)?
                {
                    return Ok(vec![]);
                }
                let inviter = Actor { uin: leader, ..a };
                let mut result = self.invitation_check(inviter, a.uin, r.is_temporary)?;
                if result == SUCC
                    && r.is_agree == 1
                    && !self.store.join_group(clan, leader, a.uin, temp)?
                {
                    result = FAIL
                }
                let mut res = ZN2C_ResInviteJoinClanGroup {
                    result,
                    is_temporary: r.is_temporary,
                    req_uin: r.req_uin,
                    invited_uin: a.uin.into(),
                    flag: 1,
                };
                if result == SUCC && r.is_agree == 0 {
                    res.result = DISAGREE;
                }
                self.rooms.push(leader, res.frame()?);
                if res.result == SUCC
                    && let Some(g) = self.store.clan_group_of(a.uin)?
                {
                    // 0x158b71a handles confirmation in the provisional roster.
                    let kind = if temp {
                        ECLANPLAYERREFRESH_CONFIRMJOINGROUP
                    } else {
                        ECLANPLAYERREFRESH_JOINGROUP
                    };
                    self.match_refresh(&g, a.uin, leader, kind)?;
                }
                res.flag = 0;
                res.result = result;
                reply(res)
            }
            // TGTeamMatchController.OnVeriyTeamGroupName -> OnlineRequest_CreateTeamGroup.
            C2ZN_ReqVeriyClanGroupName::CMD => {
                let r: C2ZN_ReqVeriyClanGroupName = decode(body)?;
                reply(ZN2C_ResVeriyClanGroupName {
                    result: self.verify_group(a, &r.clan_group_name)?,
                    clan_group_name: r.clan_group_name,
                })
            }
            C2ZN_ReqCreateClanGroup::CMD => reply(self.create_group(a, decode(body)?)?),
            // TGUI_TeamGroup.OnResGetTeamGroupList shows permanent groups.
            C2ZN_ReqClanGroupList::CMD => {
                let _: C2ZN_ReqClanGroupList = decode(body)?;
                let list: Vec<_> = self
                    .store
                    .clan_group_list(clan)?
                    .into_iter()
                    .map(|(clan_group_id, clan_group_name)| ClanGroupCommonInfo {
                        clan_group_id,
                        clan_group_name,
                        ..Default::default()
                    })
                    .collect();
                reply(ZN2C_ResClanGroupList {
                    result: a.member(),
                    clan_id: clan,
                    clan_group_count: list.len() as u8,
                    clan_group_list: list,
                })
            }
            // TGTeamMatchController.GetOpenTeamMatchInfo requests ID zero for self.
            // TGUI_TeamGroup.OnResGetTeamGroupInfo also reads another group by ID.
            // TGame.exe 0x155f131..150 sets IsTemporary for IDs <= 0.
            // INFERRED: parallel statuses as in B00B.
            C2ZN_ReqClanGroupInfo::CMD => {
                let r: C2ZN_ReqClanGroupInfo = decode(body)?;
                let mut res = ZN2C_ResClanGroupInfo {
                    clan_id: r.clan_id,
                    clan_group_id: r.clan_group_id,
                    is_temporary: r.is_temporary,
                    result: a.member(),
                    ..Default::default()
                };
                if res.result == SUCC {
                    if r.clan_id != clan || r.is_temporary != i32::from(r.clan_group_id == 0) {
                        res.result = NO_PRIORITY
                    } else {
                        let group = if r.clan_group_id == 0 {
                            self.store.clan_group_of(a.uin)?.filter(|g| g.id == 0)
                        } else {
                            self.store.clan_group(clan, r.clan_group_id)?
                        };
                        if let Some(g) = group {
                            res.clan_group_name = g.name;
                            res.clan_group_id = g.id;
                            res.is_temporary = i32::from(g.id == 0);
                            let roster = self.store.clan_members(clan)?;
                            let info = &mut res.group_members_info;
                            for (u, post) in g.members {
                                if let Some(m) = roster.iter().find(|m| m.uin == u) {
                                    let mut p = self.clan_player(m);
                                    p.group_role = post;
                                    info.clan_player_info.push(p);
                                    info.status.push(u8::from(self.online.contains(&u)));
                                }
                            }
                            info.count = info.clan_player_info.len() as u16;
                        } else {
                            res.result = CLAN_ERR_NO_GROUP
                        }
                    }
                }
                reply(res)
            }
            // TGTeamMatchController.OnDissolvedGroupBtnClicked/OnConfrimDissolvedGroup,
            // GfxMovie_TeamMatchManager.OnResDissolveTeamGroup.
            C2ZN_ReqDismissClanGroup::CMD => {
                let r: C2ZN_ReqDismissClanGroup = decode(body)?;
                let g = self.store.clan_group_of(a.uin)?;
                let mut result = group_error(a, g.as_ref(), r.is_temporary, true);
                let mut name = String::new();
                if result == SUCC
                    && let Some(g) = g
                {
                    if g.id != r.clan_group_id {
                        result = CLAN_ERR_NO_GROUP
                    } else {
                        self.store.dismiss_group(&g)?;
                        let kind = if g.id == 0 {
                            ECLANPLAYERREFRESH_DELTEMPGROUP
                        } else {
                            ECLANPLAYERREFRESH_QUITGROUP
                        };
                        self.match_refresh(&g, a.uin, a.uin, kind)?;
                        name = g.name;
                    }
                }
                reply(ZN2C_ResDismissClanGroup {
                    result,
                    clan_group_id: r.clan_group_id,
                    is_temporary: r.is_temporary,
                    clan_group_name: name,
                })
            }
            // TGTeamMatchController.OnDeletePlayerFromGroupBtnClicked and
            // GfxMovie_TeamMatchManager.ResDeleteTeamGroupMember consume arrays.
            C2ZN_ReqDelClanGroupMember::CMD => {
                let r: C2ZN_ReqDelClanGroupMember = decode(body)?;
                let g = self.store.clan_group_of(a.uin)?;
                let mut result = group_error(a, g.as_ref(), r.is_temporary, true);
                let players: Vec<_> = r.del_members.iter().copied().map(uin32).collect();
                if result == SUCC
                    && let Some(g) = g
                {
                    if r.req_uin != u64::from(a.uin)
                        || players.is_empty()
                        || !self.store.leave_group(&g, &players)?
                    {
                        result = NO_PRIORITY
                    } else {
                        for u in players {
                            let kind = if g.id == 0 {
                                ECLANPLAYERREFRESH_DELGROUPMEMBER
                            } else {
                                ECLANPLAYERREFRESH_FIREGROUP
                            };
                            self.match_refresh(&g, u, a.uin, kind)?;
                        }
                    }
                }
                reply(ZN2C_ResDelClanGroupMember {
                    result,
                    is_temporary: r.is_temporary,
                    del_member_count: r.del_member_count,
                    del_members: r.del_members,
                })
            }
            // TGOnlineTeamGame.OnlineRequest_SetTeamGroupPost, TGOnlineTeamData.GroupPost_*.
            // NOT DERIVED: no active handover caller. Only vice/member edits by leader.
            C2ZN_ReqSetClanGroupPosition::CMD => {
                let r: C2ZN_ReqSetClanGroupPosition = decode(body)?;
                let g = self.store.clan_group_of(a.uin)?;
                let mut result = group_error(a, g.as_ref(), 0, true);
                if result == SUCC
                    && let Some(g) = g
                {
                    let u = uin32(r.dest_uin);
                    if !matches!(
                        r.group_role,
                        ECLANGROUPROLE_VICECAPTAIN | ECLANGROUPROLE_PLAYER
                    ) || !self.store.set_group_post(&g, u, r.group_role)?
                    {
                        result = NO_PRIORITY
                    } else {
                        self.group_refresh(a, u, ECLANPLAYERREFRESH_GROUPPOSCHANGE)?;
                    }
                }
                reply(ZN2C_ResSetClanGroupPosition {
                    result,
                    dest_uin: r.dest_uin,
                    group_role: r.group_role,
                })
            }
            // TGTeamMatchController.OnQuitGroupBtnClicked, OnConfrimQuitGroup,
            // GfxMovie_TeamMatchManager.OnResQuitTeamGroup. Leader uses dissolve.
            C2ZN_ReqQuitClanGroup::CMD => {
                let r: C2ZN_ReqQuitClanGroup = decode(body)?;
                let g = self.store.clan_group_of(a.uin)?;
                let mut result = group_error(a, g.as_ref(), r.is_temporary, false);
                if result == SUCC
                    && let Some(g) = g
                {
                    if !self.store.leave_group(&g, &[a.uin])? {
                        result = CLAN_ERR_GROUP_CAPTAIN_FAIL
                    } else {
                        self.match_refresh(&g, a.uin, a.uin, ECLANPLAYERREFRESH_QUITGROUP)?;
                    }
                }
                reply(ZN2C_ResQuitClanGroup {
                    result,
                    is_temporary: r.is_temporary,
                })
            }
            // GfxMovie_TeamMatch.OnResGetTeamMatchRecord and OnGetTeamGroupRankList.
            C2ZN_ReqClanGroupMatchRecord::CMD => {
                let r: C2ZN_ReqClanGroupMatchRecord = decode(body)?;
                let result = if clan == 0 {
                    NO_CLAN
                } else if clan != r.clan_id || self.store.clan_group(clan, r.group_id)?.is_none() {
                    CLAN_ERR_NO_GROUP
                } else {
                    SUCC
                };
                reply(ZN2C_ResClanGroupMatchRecord {
                    result,
                    match_record: ClanGroupMatchRecord {
                        clan_id: r.clan_id,
                        group_id: r.group_id,
                        ..Default::default()
                    },
                })
            }
            // PH C2ZNPkgBody B070 contains only DestUin. TGame.exe 0x1587497
            // routes B071 to the default return at 0x158759e. TGOnlineTeamGame
            // sends B06E at 0x155e6f4 for GetTeamMatchRecord, a separate query.
            C2ZN_ReqClanMatchDetailRecord::CMD => {
                let _: C2ZN_ReqClanMatchDetailRecord = decode(body)?;
                Ok(Vec::new())
            }
            C2ZN_ReqClanGroupRank::CMD => {
                let _: C2ZN_ReqClanGroupRank = decode(body)?;
                reply(ZN2C_ResClanGroupRank::default())
            }
            _ => Err(ZoneError::Unhandled(req.frame.cmd)),
        }
    }
}
