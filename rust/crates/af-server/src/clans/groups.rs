//! PH Team pages. TGOnlineTeamRoom handles roster folders, handover and
//! warehouse. TGOnlineTeamGame handles match groups. See the handlers for
//! ScriptText entry points. All wire fields and error numbers use PH metalib.
//!
//! INFERRED: bind owner fields to this connection, scope reads to the clan,
//! require same-clan targets, reject invalid roles/IDs and stale offers. Bit
//! positions follow TeamSomeRight and PostRightArray as in extra::post.
//! INFERRED: B01D goes to online clan members, subject A, actor B. Unknown
//! fields remain empty. Only live offers survive until reply or disconnect.
//! NOT DERIVED: server filtering, timers, freeze policy, exact failure codes
//! outside explicit client branches, native notification ordering and pricing.
use super::*;
use af_proto::clan::clan_err::*;
use af_proto::clan_extra::CLAN_ERR_INVALID_MEMBER_COUNT;
use af_proto::clan_groups::*;
use af_store::clan_groups::MatchGroup;
mod matches;
#[cfg(test)]
mod tests;
mod warehouse;

pub const GROUP_HANDLED: &[u16] = &[
    C2ZN_ReqTransferAdmin::CMD,
    C2ZN_ResTransferAdmin::CMD,
    C2ZN_ReqCombineClan::CMD,
    C2ZN_ResConfirmCombine::CMD,
    C2ZN_ResCombineClan::CMD,
    C2ZN_ReqInviteJoinClanGroup::CMD,
    C2ZN_ResConfirmJoinClanGroupInvite::CMD,
    C2ZN_ReqCreateClanGroup::CMD,
    C2ZN_ReqDismissClanGroup::CMD,
    C2ZN_ReqVeriyClanGroupName::CMD,
    C2ZN_ReqClanGroupInfo::CMD,
    C2ZN_ReqDelClanGroupMember::CMD,
    C2ZN_ReqSetClanGroupPosition::CMD,
    C2ZN_ReqQuitClanGroup::CMD,
    C2ZN_ReqClanGroupList::CMD,
    C2ZN_ReqClanGroupMatchRecord::CMD,
    C2ZN_ReqClanMatchDetailRecord::CMD,
    C2ZN_ReqClanGroupRank::CMD,
    C2ZN_ReqClanQtId::CMD,
    C2ZN_ReqModClanQtId::CMD,
    C2ZN_ReqCreateSubteam::CMD,
    C2ZN_ReqDismissSubteam::CMD,
    C2ZN_ReqChangePlayerSubteam::CMD,
    C2ZN_ReqSubteams::CMD,
    C2ZN_ReqModSubteam::CMD,
    C2ZN_ReqClanStores::CMD,
    C2ZN_ReqStoreProps::CMD,
    C2ZN_ReqDrawProp::CMD,
    C2ZN_ReqDonateProp::CMD,
    C2ZN_ReqMoveProp::CMD,
    C2ZN_ReqSetStoreRoomAuth::CMD,
];

#[derive(Clone, Copy)]
struct Actor {
    uin: u32,
    clan: u64,
    role: u8,
}
impl Actor {
    fn check(self, owner: u64, right: Option<u8>) -> i32 {
        if self.clan == 0 {
            NO_CLAN
        } else if owner != u64::from(self.uin)
            || right.is_some_and(|bit| extra::post(self.role).1 & (1 << bit) == 0)
        {
            NO_PRIORITY
        } else {
            SUCC
        }
    }
    fn member(self) -> i32 {
        self.check(self.uin.into(), None)
    }
}
fn reply(m: impl Message) -> Result<Vec<AppFrame>> {
    Ok(vec![m.frame()?])
}

impl ZoneService {
    fn group_refresh(&mut self, a: Actor, who: u32, kind: u8) -> Result<()> {
        if let Some(subject) = self.member_of(a.clan, who)? {
            let actor = if a.uin == who {
                None
            } else {
                self.member_of(a.clan, a.uin)?
            };
            self.refresh_members(a.clan, kind, &subject, actor.as_ref(), &[])?;
        }
        Ok(())
    }

    pub(crate) fn handle_clan_group(
        &mut self,
        c: &mut Client,
        req: &ClientFrame,
    ) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let (clan, role) = self.store.clan_of(c.uin)?.unwrap_or_default();
        let a = Actor {
            uin: c.uin,
            clan,
            role,
        };
        let body = &req.frame.body;
        match req.frame.cmd {
            // TGOnlineTeamData.OnReqHandOverTeam, OnNotifyDealHandOver,
            // OnResHandOverTeam. INFERRED: B029 now, B028 to sender on decision.
            C2ZN_ReqTransferAdmin::CMD => {
                let r: C2ZN_ReqTransferAdmin = decode(body)?;
                let who = uin32(r.receiver_uin);
                let mut error_code = a.check(r.captain_uin, Some(11));
                if error_code == SUCC {
                    error_code = if !self.store.clan_code_matches(clan, &r.safe_code)? {
                        SAFECODE_ERROR
                    } else if who == a.uin || self.member_of(clan, who)?.is_none() {
                        FAIL
                    } else if !self.online.contains(&who) {
                        TRANSFER_NO_ONLINE
                    } else if self.rooms.spot_of(who).is_some_and(|s| s.playing) {
                        CLAN_ERR_TRANSFER_INGAME
                    } else if !self.store.offer_transfer(clan, a.uin, who)? {
                        FAIL
                    } else {
                        self.rooms.push(
                            who,
                            ZN2C_ReqTransferAdmin {
                                captain_uin: r.captain_uin,
                            }
                            .frame()?,
                        );
                        return Ok(vec![]);
                    };
                }
                reply(ZN2C_ResTransferAdmin {
                    receiver_uin: r.receiver_uin,
                    error_code,
                })
            }
            // TGOnlineTeamData.EnterNewString, OnDisagreeWith, OnResHandOverTeam.
            // TGame.exe 0x1562785..0x1562799 writes Result as a bool.
            // INFERRED: new code follows GfxMovie_Input limits.
            // Clear previous recovery address so it cannot reset the new captain's code.
            C2ZN_ResTransferAdmin::CMD => {
                let r: C2ZN_ResTransferAdmin = decode(body)?;
                let old = uin32(r.captain_uin);
                if a.check(r.receiver_uin, None) != SUCC
                    || r.result > 1
                    || self.store.clan_of(old)? != Some((clan, clan_role::CAPTAIN))
                {
                    return Ok(vec![]);
                }
                let error_code = if r.result == 0 {
                    DISAGREE
                } else if !extra::code_valid(&r.new_safe_code) {
                    SAFECODE_ERROR
                } else {
                    SUCC
                };
                if self.store.finish_transfer(
                    clan,
                    old,
                    a.uin,
                    (error_code == SUCC).then_some(r.new_safe_code.as_str()),
                )? {
                    self.rooms.push(
                        old,
                        ZN2C_ResTransferAdmin {
                            receiver_uin: r.receiver_uin,
                            error_code,
                        }
                        .frame()?,
                    );
                    if error_code == SUCC {
                        self.group_refresh(Actor { uin: old, ..a }, a.uin, refresh::TRANSFERADMIN)?;
                    }
                }
                Ok(vec![])
            }
            // TGOnlineTeamData.EnterNewString, OnNotifyMergeCost, OnResMergeTeam.
            // INFERRED: use the captain's handover right, check combined headcount,
            // require online seller and refuse to quote if the price is unknown.
            C2ZN_ReqCombineClan::CMD => {
                let r: C2ZN_ReqCombineClan = decode(body)?;
                let mut res = ZN2C_ResCombineClan {
                    buyer_clan_id: clan,
                    seller_clan_name: r.receive_clan_name,
                    error_code: a.check(r.buyer_uin, Some(11)),
                    ..Default::default()
                };
                if res.error_code == SUCC
                    && let Some(buyer) = self.store.clan(clan)?
                {
                    res.buyer_clan_name = buyer.name;
                    res.error_code =
                        if let Some(seller) = self.store.clan_by_name(&res.seller_clan_name)? {
                            res.seller_clan_id = seller.id;
                            res.seller_clan_name = seller.name;
                            if seller.id == clan {
                                NAME_FAIL
                            } else if !self.online.contains(&seller.captain_uin) {
                                CLAN_ERR_SELLER_CAPTAIN_NOT_ONLINE
                            } else if u32::from(self.store.clan_member_count(clan)?)
                                + u32::from(self.store.clan_member_count(seller.id)?)
                                > u32::from(buyer.max_members)
                            {
                                CLAN_ERR_BUYER_CLAN_NOTBIGENOUTH
                            } else {
                                // NOT DERIVED: MergeTeamCostRate=1000 GP per CostQB does not give CostQB.
                                // Never issue an unpriced B03F quote or a B041 seller prompt.
                                CLAN_ERR_COMBINE_NO_MONEY
                            }
                        } else {
                            NAME_FAIL
                        };
                }
                reply(res)
            }
            // TGOnlineTeamData.OnAgreeWithIt/OnDisagreeWith. No outstanding B03F/B041.
            C2ZN_ResConfirmCombine::CMD => {
                let _: C2ZN_ResConfirmCombine = decode(body)?;
                Ok(vec![])
            }
            C2ZN_ResCombineClan::CMD => {
                let _: C2ZN_ResCombineClan = decode(body)?;
                Ok(vec![])
            }
            // GfxMovie_QTalkPanel.OnLoad calls GetMyTeamQTID(0). TGWithCross.BindTeamQTalk
            // lists room, subroom, last room. NOT DERIVED: no other Type mapping.
            C2ZN_ReqClanQtId::CMD => {
                let r: C2ZN_ReqClanQtId = decode(body)?;
                let result = if r.type_ == 0 { a.member() } else { FAIL };
                let [qt_id0, qt_id1, qt_id2] = if result == SUCC {
                    self.store.clan_qt(clan)?
                } else {
                    [0; 3]
                };
                reply(ZN2C_ResClanQtId {
                    result: result as u16,
                    type_: r.type_,
                    qt_id0,
                    qt_id1,
                    qt_id2,
                })
            }
            // TGOnlineClient.OnlineRequest_TeamBindQTalk, TGame.exe 0x14c9b73..0x14c9c0f
            // writes type zero, converts three strings in order. INFERRED: captain only,
            // nonnegative IDs in BindTeamQTalk order, zeros represent unbound.
            C2ZN_ReqModClanQtId::CMD => {
                let r: C2ZN_ReqModClanQtId = decode(body)?;
                let ids = [r.qt_id0, r.qt_id1, r.qt_id2];
                let mut result = a.member();
                if result == SUCC {
                    if role != clan_role::CAPTAIN {
                        result = NO_PRIORITY
                    } else if r.type_ != 0 || ids.iter().any(|v| *v < 0) {
                        result = FAIL
                    } else {
                        self.store.set_clan_qt(clan, ids)?;
                        self.group_refresh(a, a.uin, ECLANPLAYERREFRESH_MODCLANQTID)?;
                    }
                }
                reply(ZN2C_ResModClanQtId {
                    result: result as u16,
                    type_: r.type_,
                })
            }
            // GfxMovie_TeamRoom.OnReqAddNewMemberGroup/OnResCreateNewTeamMemberGroup.
            // TGOnlineTeamData initializes slot zero locally. CDO max 8 includes it.
            // TGame.exe 0x157493a reads 9000 and the subteam ID at +2.
            C2ZN_ReqCreateSubteam::CMD => {
                let r: C2ZN_ReqCreateSubteam = decode(body)?;
                let mut result = a.check(r.manager_uin, Some(16));
                let mut id = 0;
                if result == SUCC {
                    let teams = self.store.clan_subteams(clan)?;
                    // INFERRED: allocate the lowest free nonzero slot.
                    if let Some(n) = (1..8).find(|&n| !teams.iter().any(|t| t.subteam_id == n))
                        && self.store.add_subteam(clan, n)?
                    {
                        id = n
                    } else {
                        result = CLAN_ERR_EXCEEDS_MAX_SUBTEAM_COUNT
                    }
                }
                reply(ZN2C_ResCreateSubteam {
                    result: result as u16,
                    subteam_id: id,
                    subteam_name: String::new(),
                })
            }
            // GfxMovie_TeamRoom.OnConfirmDeleteMemberGroup/OnResDismissTeamMemberGroup.
            C2ZN_ReqDismissSubteam::CMD => {
                let r: C2ZN_ReqDismissSubteam = decode(body)?;
                let mut result = a.check(r.manager_uin, Some(16));
                let mut name = String::new();
                if result == SUCC {
                    if let Some(t) = self
                        .store
                        .clan_subteams(clan)?
                        .into_iter()
                        .find(|t| t.subteam_id == r.subteam_id)
                        && self.store.edit_subteam(clan, r.subteam_id, None)?
                    {
                        name = t.subteam_name
                    } else {
                        result = CLAN_ERR_NO_SUBTEAM
                    }
                }
                reply(ZN2C_ResDismissSubteam {
                    result: result as u16,
                    subteam_id: r.subteam_id,
                    subteam_name: name,
                })
            }
            // GfxMovie_TeamRoom.OnChangeTeamMemberGroup/OnResChangeTeamMemberInOtherGroup.
            C2ZN_ReqChangePlayerSubteam::CMD => {
                let r: C2ZN_ReqChangePlayerSubteam = decode(body)?;
                let mut result = a.check(r.manager_uin, Some(17));
                let who = uin32(r.player_uin);
                if result == SUCC {
                    if self.member_of(clan, who)?.is_none() {
                        result = NO_PRIORITY
                    } else if !self.store.assign_subteam(clan, who, r.new_subteam_id)? {
                        result = CLAN_ERR_NO_SUBTEAM
                    } else {
                        self.group_refresh(a, who, ECLANPLAYERREFRESH_CHANGEPLAYERSUBTEAM)?;
                    }
                }
                reply(ZN2C_ResChangePlayerSubteam {
                    result: result as u16,
                    player_uin: r.player_uin,
                    new_subteam_id: r.new_subteam_id,
                })
            }
            // GfxMovie_TeamRoom.OnResGetTeamMemberGroupList, UpdateMemberGroupList.
            C2ZN_ReqSubteams::CMD => {
                let r: C2ZN_ReqSubteams = decode(body)?;
                let result = a.check(r.uin, None);
                let subteams = if result == SUCC {
                    self.store.clan_subteams(clan)?
                } else {
                    vec![]
                };
                reply(ZN2C_ResSubteams {
                    result: result as u16,
                    count: subteams.len() as u16,
                    subteams,
                })
            }
            // GfxMovie_TeamRoom.OnModifyMemberGroupName/OnResChangeTeamMemberGroupInfo.
            C2ZN_ReqModSubteam::CMD => {
                let r: C2ZN_ReqModSubteam = decode(body)?;
                let mut result = a.check(r.manager_uin, Some(16));
                if result == SUCC {
                    if !extra::clean(&r.subteam_name) || r.subteam_name.encode_utf16().count() > 8 {
                        result = NAME_FAIL
                    } else if !self
                        .store
                        .edit_subteam(clan, r.subteam_id, Some(&r.subteam_name))?
                    {
                        result = CLAN_ERR_NO_SUBTEAM
                    }
                }
                reply(ZN2C_ResModSubteam {
                    result: result as u16,
                    subteam_id: r.subteam_id,
                    subteam_name: r.subteam_name,
                })
            }
            C2ZN_ReqClanStores::CMD
            | C2ZN_ReqStoreProps::CMD
            | C2ZN_ReqDrawProp::CMD
            | C2ZN_ReqDonateProp::CMD
            | C2ZN_ReqMoveProp::CMD
            | C2ZN_ReqSetStoreRoomAuth::CMD => self.warehouse(a, c, req),
            _ => self.match_group(a, req),
        }
    }
}
