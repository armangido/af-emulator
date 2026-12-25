//! Friend extras. See the parent module for policy boundaries.
use super::*;
use af_proto::friend::sns_err;
use af_store::{
    mail::{Mail, NewMail},
    settings::Impression,
};
use af_tdr::TdrDateTime;

impl ZoneService {
    pub(super) fn social_settings(&mut self, c: &Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let me = c.uin;
        let body = &req.frame.body;
        let frame = match req.frame.cmd {
            // GfxMovie_PlayerDetailInfo.OnGetFriendsImpression calls
            // TGOnlineClient.GetMutilPlayerNickName. 0x14c290c zeroes ReqUin
            // and Flag; 0x14c2a6b writes each ID and type 1.
            C2ZN_ReqQueryNameList::CMD => {
                let r = decode::<C2ZN_ReqQueryNameList>(body)?;
                // OnGetChatTargetNameList appends the returned nicknames.
                // INFERRED: preserve order and query context, use NAME_* per
                // row. NOT DERIVED: other namespaces and CreateTime semantics.
                let mut reply = ZN2C_ResQueryNameList {
                    res_uin: r.req_uin,
                    flag: r.flag,
                    count: r.count,
                    ..Default::default()
                };
                for mut entry in r.name_info {
                    entry.name.clear();
                    let result = if entry.type_ != 1 {
                        NAME_FAIL_INVALID_ID
                    } else if let Ok(id) = u32::try_from(entry.id) {
                        if let Some(nick) = self.store.nickname_of(id)? {
                            entry.name = nick;
                            NAME_SUCCESS
                        } else {
                            NAME_FAIL_NOT_EXIST
                        }
                    } else {
                        NAME_FAIL_INVALID_ID
                    };
                    reply.result.push(result);
                    reply.name_info.push(entry);
                    reply.create_time.push(TdrDateTime::default());
                }
                reply.frame()?
            }
            // TGUI_FriendList.FriendMark -> SetFriendRemark (0x151a235).
            // INFERRED: A323.SnsInfo.Remark is private to this friendship.
            C2ZN_NtfSetFriendRemark::CMD => {
                let r = decode::<C2ZN_NtfSetFriendRemark>(body)?;
                if let Ok(friend) = u32::try_from(r.friend_uin) {
                    self.store.set_friend_remark(me, friend, &r.remark)?;
                }
                return Ok(vec![]);
            }
            // GfxMovie_PlayerDetailInfo.OnChooseImpression / OnSetFriendsImpression.
            // 0x151a402 checks SNS_ERR_SUCC then uses the target and ID.
            C2ZN_ReqSetFriendMaluation::CMD => {
                let r = decode::<C2ZN_ReqSetFriendMaluation>(body)?;
                // INFERRED: nonzero ID as index in the 256-bit mask. The
                // script skips zero in NewImpIdList. NOT DERIVED: config
                // whitelist and reset periods. Limit applies per friendship.
                let result = if !(1..256).contains(&r.id) {
                    SNS_FAIL_WRONG_FMID
                } else if let Ok(friend) = u32::try_from(r.friend_uin) {
                    match self.store.impress(me, friend, r.id as u8)? {
                        Impression::Added => sns_err::SUCC,
                        Impression::Full => SNS_FAIL_WRONG_FM_FULL,
                        Impression::Duplicate => SNS_FAIL_WRONG_FM_DONE,
                        Impression::NotFriend => sns_err::FAIL,
                    }
                } else {
                    sns_err::FAIL
                };
                ZN2C_ResSetFriendMaluation {
                    result,
                    friend_uin: r.friend_uin,
                    id: r.id,
                }
                .frame()?
            }
            // OnGetPlayerImpression requests the displayed player, including
            // self. 0x151eb48 scans 4 low-bit-first words, 0x151ed82 indexes
            // the byte counts by set bit, 0x151ee1f reads ten ID/UIN pairs.
            C2ZN_ReqGetFriendMaluation::CMD => {
                let r = decode::<C2ZN_ReqGetFriendMaluation>(body)?;
                let mut reply = ZN2C_ResGetFriendMaluation {
                    result: sns_err::FAIL,
                    friend_uin: r.friend_uin,
                    ..Default::default()
                };
                if let Ok(u) = u32::try_from(r.friend_uin)
                    && self.store.nickname_of(u)?.is_some()
                {
                    reply.result = sns_err::SUCC;
                    let m = &mut reply.friend_maluation;
                    m.maluation_flags = vec![0; 4];
                    m.maluation_times = vec![0; 256];
                    // INFERRED: newest first and saturate rather than wrap.
                    for (author, id) in self.store.impressions(u)? {
                        let i = usize::from(id);
                        m.maluation_flags[i / 64] |= 1 << (i % 64);
                        m.maluation_times[i] = m.maluation_times[i].saturating_add(1);
                        if m.new_uin.len() < 10 {
                            m.new_maluation.push(id.into());
                            m.new_uin.push(author.into());
                        }
                    }
                }
                reply.frame()?
            }
            // TGUI_FriendCardList.ReqFriendCardList includes friends and
            // non-self team members. GetFirendCardList -> UpdateFriendCardList.
            C2ZN_ReqSnsCardInfo::CMD => {
                let r = decode::<C2ZN_ReqSnsCardInfo>(body)?;
                let mut reply = ZN2C_ResSnsCardInfo {
                    now: self.now().try_into().unwrap_or_default(),
                    ..Default::default()
                };
                // INFERRED: PH team here is the clan roster. Use profile XP
                // and actual profile login/disconnect seconds; absent times zero.
                for id in r.friend_uin {
                    if let Ok(u) = u32::try_from(id)
                        && u != me
                        && self.friend_or_teammate(me, u)?
                        && let Some((experience, last_login_time, last_logout_time)) = self.store.card_profile(u)?
                    {
                        reply.friend_uin.push(id);
                        reply.info.push(SnsCardInfo {
                            experience,
                            last_login_time,
                            last_logout_time,
                            offline_stolen_sns_card: 0,
                        });
                    }
                }
                reply.count = reply.info.len() as i32;
                reply.frame()?
            }
            // TGUI_FriendCardList.StealFriendCard only sends on "full".
            // NOT DERIVED: authoritative accrual and reward. StealFriendCardResult
            // explicitly handles SNS_SCERR_FAIL without credit or a refresh loop.
            C2ZN_ReqStealSnsCard::CMD => {
                let r = decode::<C2ZN_ReqStealSnsCard>(body)?;
                ZN2C_ResStealSnsCard {
                    result: SNS_SCERR_FAIL,
                    friend_uin: r.friend_uin,
                }
                .frame()?
            }
            C2ZN_ReqQQFriend::CMD => {
                decode::<C2ZN_ReqQQFriend>(body)?;
                return self.qq_contacts(me);
            }
            // InviteFriendGameTip 0x14c27ca chooses 1 for QQ, 2 for return;
            // 0x14d60f0 and TGUI_QQFriendList.OnResInviteFriendGameTip.
            // NOT DERIVED: external tips/quota, so never report a tip sent.
            // INFERRED: local accounts already play, noncontacts fail the
            // friend check, and return invitations fail generically.
            C2ZN_ReqQQTips::CMD => {
                let r = decode::<C2ZN_ReqQQTips>(body)?;
                let result = if let Ok(u) = u32::try_from(r.friend_uin)
                    && self.store.is_friend(me, u)?
                {
                    if r.type_ == 1 { QI_ERR_ACCOUNT_EXIST } else { QI_ERR_FAIL }
                } else {
                    QI_ERR_NOT_QQFRIEND
                };
                ZN2C_ResQQTips {
                    result,
                    type_: r.type_,
                    friend_uin: r.friend_uin,
                }
                .frame()?
            }
            C2ZN_ReqFriendDemand::CMD => return self.demand(c, decode(body)?),
            C2ZN_ResFriendDemand::CMD => return self.refusal(c, decode(body)?),
            other => return Err(ZoneError::Unhandled(other)),
        };
        Ok(vec![frame])
    }

    // TGUI_QQFriendList.ReqQQFriendList / CheckIfGetQQFriendList.
    // 0x14f957b and 0x14d6353 consume UIN/name lists; terminal AA09
    // (0x14e457d) and AA0A (0x14e47c0) set bits 1 and 2. Both are
    // required even when empty. INFERRED: use local SNS contacts for
    // both lists and their local groups, send groups first and times last
    // in aligned MAX_QQFRIEND_PER_PKG batches. 0x14e447a / 0x14e46db subtract
    // the timestamps from Now. NOT DERIVED: external QQ day boundary,
    // group sort key and tips. Use zero for both unknown fields.
    fn qq_contacts(&self, me: u32) -> Result<Vec<AppFrame>> {
        let friends = self.store.friends(me)?;
        let mut annotations = self.store.friend_annotations(me)?;
        let now = self.now().try_into().unwrap_or_default();
        // TGUI_QQFriendList.UpdateQQFriendList reads group names and IDs.
        // 0x14e0c1c reads GroupId, 0x14f964b takes the first group per friend.
        let groups: Vec<_> = self
            .store
            .friend_groups(me)?
            .into_iter()
            .filter_map(|(id, name)| {
                Some(QQGroup {
                    group_id: id.try_into().ok()?,
                    name,
                    sort_id: 0,
                })
            })
            .collect();
        let mut out = vec![
            ZN2C_NtfQQGroup {
                count: groups.len() as i32,
                qq_group: groups,
                today_begin: 0,
            }
            .frame()?,
        ];
        let batches = friends.len().div_ceil(MAX_QQFRIEND_PER_PKG).max(1);
        for i in 0..batches {
            let chunk = &friends[i * MAX_QQFRIEND_PER_PKG..friends.len().min((i + 1) * MAX_QQFRIEND_PER_PKG)];
            let count = chunk.len() as i32;
            let is_last_pkg = i8::from(i + 1 == batches);
            let ids: Vec<_> = chunk.iter().map(|f| f.uin).collect();
            let mut last_login_time = vec![];
            let mut friend_remark = vec![];
            for &id in &ids {
                let saved = annotations.remove(&id).unwrap_or_default();
                last_login_time.push(saved.last_login);
                friend_remark.push(saved.remark);
            }
            out.push(
                ZN2C_NtfQQFriend {
                    count,
                    is_last_pkg,
                    qq_friend: chunk
                        .iter()
                        .map(|f| QQFriend {
                            uin: f.uin,
                            group_num: 1,
                            group_id: vec![f.group_id.try_into().unwrap_or_default()],
                        })
                        .collect(),
                }
                .frame()?,
            );
            out.push(
                ZN2C_NtfQQFriendName {
                    count,
                    is_last_pkg,
                    friend_uin: ids.clone(),
                    friend_name: chunk.iter().map(|f| f.nickname.clone()).collect(),
                }
                .frame()?,
            );
            // 0x14d6595 compares Status with 1. 0x14d6681..0x14d671e
            // looks up each friend and copies their remark before completion.
            out.push(
                ZN2C_NtfQQStatus {
                    count,
                    is_last_pkg,
                    friend_uin: ids.clone(),
                    friend_status: ids.iter().map(|u| i8::from(self.online.contains(u))).collect(),
                }
                .frame()?,
            );
            out.push(
                ZN2C_NtfQQRemark {
                    count,
                    is_last_pkg,
                    friend_uin: ids.clone(),
                    friend_remark,
                }
                .frame()?,
            );
            out.push(
                ZN2C_NtfQQFriendTime {
                    now,
                    count,
                    is_last_pkg,
                    friend_uin: ids.clone(),
                    friend_time: chunk.iter().map(|f| f.since.try_into().unwrap_or_default()).collect(),
                }
                .frame()?,
            );
            out.push(
                ZN2C_NtfPlayerOfQQFriend {
                    now,
                    count,
                    is_last_pkg,
                    friend_uin: ids,
                    last_login_time,
                }
                .frame()?,
            );
        }
        Ok(out)
    }

    // GfxMovie_ShopGiveSingle.OnConfrimAskForGift selects a friend to pay.
    // GfxMovie_GeneralPlayerList.OnAskBuyCommodity opens the purchase for
    // the requester. Native 0x156f4b6 rejects invalid price selectors.
    fn demand(&mut self, c: &Client, r: C2ZN_ReqFriendDemand) -> Result<Vec<AppFrame>> {
        let nickname = Self::my_nickname(c);
        let Ok(payer) = u32::try_from(r.payer_uin) else { return Ok(vec![]) };
        if nickname.is_empty() || payer == c.uin {
            return Ok(vec![]);
        }
        let time = self.now();
        // INFERRED: reject missing relationships/invalid carts before delivery.
        let failure = if !self.store.is_friend(c.uin, payer)? {
            Some(SNS_FRIENDDEMAND_NOTFRIEND)
        } else if self.store.nickname_of(payer)?.is_none()
            || !self.catalog.commodity(r.commodity_id).is_some_and(|item| {
                item.can_gift && item.price(usize::from(r.price_index)).is_some() && item.period(usize::from(r.price_index)).is_some()
            })
        {
            Some(sns_err::FAIL)
        } else {
            None
        };
        if let Some(result) = failure {
            return Ok(vec![
                ZN2C_ResFriendDemand {
                    result,
                    payer_uin: r.payer_uin,
                    commodity_id: r.commodity_id,
                    price_index: r.price_index,
                    time: TdrDateTime::from_unix_utc(time),
                    ..Default::default()
                }
                .frame()?,
            ]);
        }
        let content = r.to_bytes()?;
        let id = self.store.save_demand(&NewMail {
            receiver: payer,
            sender: c.uin,
            sender_nickname: &nickname,
            operator_id: EOMI_FRIENDDEMAND,
            content: &content,
            sent_at: time,
        })?;
        let frame = demand_frame(id, c.uin, nickname, time, r, false)?;
        self.push_mail(payer, [frame]);
        Ok(vec![])
    }

    // GfxMovie_GeneralPlayerList.OnRejectAskforCommodity and
    // TGOnlineShopData.OnBuyComplete send A31B for refusal/failure only.
    // NOT DERIVED: successful purchase correlation. Never trust a
    // claimed success in A31B to create a present or charge a wallet.
    fn refusal(&mut self, c: &Client, r: C2ZN_ResFriendDemand) -> Result<Vec<AppFrame>> {
        if r.result != SNS_FRIENDDEMAND_REFUSE {
            return Ok(vec![]);
        }
        let Ok(requester) = u32::try_from(r.consignee_uin) else {
            return Ok(vec![]);
        };
        let nick = Self::my_nickname(c);
        let time = self.now();
        let demand = C2ZN_ReqFriendDemand {
            payer_uin: c.uin.into(),
            commodity_id: r.commodity_id,
            price_index: r.price_index,
            remark: r.remark,
        };
        if let Some(id) = self.store.refuse_demand(c.uin, &nick, r.request_id, requester, &demand, time)? {
            self.push_mail(requester, [demand_frame(id, c.uin, nick, time, demand, true)?]);
        }
        Ok(vec![])
    }
}

// INFERRED: TGUI_FriendList.GetMessageDetail and the EOMI_FRIENDDEMAND
// mailbox types identify persisted requests/refusals. Use the mailbox ID
// as RequestId, original timestamp, unread replay via the same A31A/A31C.
pub(crate) fn demand_mail(row: Mail) -> Result<AppFrame> {
    demand_frame(
        row.id,
        row.sender,
        row.sender_nickname,
        row.sent_at,
        C2ZN_ReqFriendDemand::from_bytes(&row.content)?,
        row.operator_id == EOMI_FRIENDDEMAND_FAIL,
    )
}

fn demand_frame(id: u64, sender: u32, nickname: String, time: i64, r: C2ZN_ReqFriendDemand, refused: bool) -> Result<AppFrame> {
    let time = TdrDateTime::from_unix_utc(time);
    if refused {
        Ok(ZN2C_ResFriendDemand {
            result: SNS_FRIENDDEMAND_REFUSE,
            payer_uin: sender.into(),
            payer_nick_name: nickname,
            commodity_id: r.commodity_id,
            price_index: r.price_index,
            remark: r.remark,
            time,
            msg_id: id,
        }
        .frame()?)
    } else {
        let request_id = u32::try_from(id).map_err(|_| af_store::StoreError::Invalid("demand request ID overflow".into()))?;
        Ok(ZN2C_ReqFriendDemand {
            request_id,
            consignee_uin: sender.into(),
            consignee_nickname: nickname,
            commodity_id: r.commodity_id,
            price_index: r.price_index,
            remark: r.remark,
            time,
            msg_id: id,
        }
        .frame()?)
    }
}
