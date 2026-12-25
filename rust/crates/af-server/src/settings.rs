//! PH settings, room helpers, social extensions and one-way notifications.
//! Evidence is local to each branch. INFERRED: login CRC suppression and order,
//! setter results, room fanout and idle selection, name errors, speaker consumption,
//! local friends as QQ contacts, impression indexing, presence times, demand mail,
//! expiry list replay, private record visibility, failure codes, notification order,
//! and per-viewer gift trimming. NOT DERIVED: skill consumers, external providers,
//! card economy, impression whitelist/reset, paid demand completion, GM authorization
//! on this transport or analytics processing.
//! There is no client-triggered GM action, file delivery, or award path.

mod social;
pub(crate) use social::demand_mail;
#[cfg(test)]
mod tests;

use crate::{Result, ZoneError, ZoneService, decode, lobby::Client};
use af_proto::ids::{err, update_op};
use af_proto::settings::*;
use af_proto::{Message, TdrStruct};
use af_tdr::frame::{AppFrame, ClientFrame};

pub(crate) const SETTINGS_HANDLED: &[u16] = &[
    C2ZN_NtfNetBarKey::CMD,
    C2ZN_ReqJoinLive::CMD,
    C2ZN_NtfQuitLive::CMD,
    C2ZN_NtfPrecisionPushEffect::CMD,
    C2ZN_ReqSetPlayerPreference::CMD,
    C2ZN_ReqSwitchZoneLogin::CMD,
    C2ZN_ReqSetSkillLevel::CMD,
    C2ZN_ReqKickPlayerOutofRoom::CMD,
    C2ZN_ReqSetPlayerSystem::CMD,
    C2ZN_ReqLocalIdlePlayerList::CMD,
    C2ZN_ReqSetPlayerMatchSettings::CMD,
    C2ZN_ReqFriendDemand::CMD,
    C2ZN_ResFriendDemand::CMD,
    C2ZN_ReqQueryNameList::CMD,
    C2ZN_NtfExpireItem::CMD,
    C2ZN_ReqTromba::CMD,
    C2ZN_ReqFileVerify::CMD,
    C2ZN_ReqUpdateCommodifyFile::CMD,
    C2ZN_NtfDeleteGift::CMD,
    C2ZN_ReqQQFriend::CMD,
    C2ZN_ReqQQTips::CMD,
    C2ZN_ReqGetFriendMaluation::CMD,
    C2ZN_ReqSetFriendMaluation::CMD,
    C2ZN_NtfSetFriendRemark::CMD,
    C2ZN_ReqSnsCardInfo::CMD,
    C2ZN_ReqStealSnsCard::CMD,
    C2ZN_NtfGMBanned::CMD,
    C2ZN_NtfGMFreeze::CMD,
    C2ZN_NtfGMCloseRoom::CMD,
    C2ZN_NtfGMKickoff::CMD,
    C2ZN_ReqListPlayer::CMD,
    C2ZN_NtfOLRecordPrivate::CMD,
    C2ZN_NtfClientSetting::CMD,
    C2ZN_NtfPlayerRecordStat::CMD,
];

fn discard<M: Message>(body: &[u8]) -> Result<Vec<AppFrame>> {
    decode::<M>(body)?;
    Ok(vec![])
}

impl ZoneService {
    // TGOnlineClient.QuickGameSetting, GfxMovie_LoginLobby.OnNtfSystemSettings
    // -> TGOnlineSystemSettings.UpdatePlayerKeyBind. A000 carries both CRCs
    // (0x149f601); A134 carries both structures plus the A366 expiry list.
    // INFERRED: publish the saved pair once with the profile if either changed.
    // A resumed connection has no CRCs. Never invent a binding or chat limit.
    pub(crate) fn settings_login(&self, c: &Client) -> Result<Option<AppFrame>> {
        let preference = self.store.setting::<C2ZN_ReqSetPlayerPreference>(c.uin)?;
        let system = self.store.setting::<C2ZN_ReqSetPlayerSystem>(c.uin)?;
        let expiry = self.store.setting::<C2ZN_NtfExpireItem>(c.uin)?;
        let need_pref = preference
            .as_ref()
            .is_some_and(|r| c.setting_crcs.is_none_or(|(crc, _)| crc != r.preference.crc_value));
        let need_sys = system
            .as_ref()
            .is_some_and(|r| c.setting_crcs.is_none_or(|(_, crc)| crc != r.system.crc_value));
        let expiry = expiry.unwrap_or_default();
        if !need_pref && !need_sys && expiry.expire_count == 0 {
            return Ok(None);
        }
        Ok(Some(
            ZN2C_NtfPlayerSettings {
                preference: preference.unwrap_or_default().preference,
                system: system.unwrap_or_default().system,
                expire_item: ItemExpireInfo {
                    expire_count: expiry.expire_count,
                    expire_item_id: expiry.expire_item_id,
                },
                ..Default::default()
            }
            .frame()?,
        ))
    }

    pub(crate) fn handle_settings(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let body = &req.frame.body;
        // TGOnlineClient.OnlineRequest_GMBannedPlayer / GMFreezePlayer /
        // GMCloseRoom / GMEnforceOffline (0x14c231c, 0x14c243c, 0x14bb7b4,
        // 0x14c255c). NOT DERIVED: E805 sender and authorization. A zone
        // connection never acquires admin-panel privileges, even for listing.
        match req.frame.cmd {
            C2ZN_NtfGMBanned::CMD => return discard::<C2ZN_NtfGMBanned>(body),
            C2ZN_NtfGMFreeze::CMD => return discard::<C2ZN_NtfGMFreeze>(body),
            C2ZN_NtfGMCloseRoom::CMD => return discard::<C2ZN_NtfGMCloseRoom>(body),
            C2ZN_NtfGMKickoff::CMD => return discard::<C2ZN_NtfGMKickoff>(body),
            C2ZN_ReqListPlayer::CMD => {
                decode::<C2ZN_ReqListPlayer>(body)?;
                // NOT DERIVED: E806 has no error arm. End an empty list.
                return Ok(vec![
                    ZN2C_ResListPlayer {
                        is_last: 1,
                        ..Default::default()
                    }
                    .frame()?,
                ]);
            }
            // GfxMovie_PlayerExp.OnShowSkillLevel displays StrUpcoming.
            // NOT DERIVED: no PH sender or A13C consumer found. Validate
            // A13B without assigning a level or acknowledging a change.
            C2ZN_ReqSetSkillLevel::CMD => return discard::<C2ZN_ReqSetSkillLevel>(body),
            // TGOnlineClient.OnlineRequest_FileVerify and UpdateCommodifyFile
            // wrappers 0x13d1707 -> 0x1084290 (ret 12), 0x13b251f -> 0x897840
            // (ret 4). Neither sends or waits. No CRC assertions or file writes.
            C2ZN_ReqFileVerify::CMD => return discard::<C2ZN_ReqFileVerify>(body),
            C2ZN_ReqUpdateCommodifyFile::CMD => return discard::<C2ZN_ReqUpdateCommodifyFile>(body),
            // 0x14ba64c NetBarKey, 0x14bb054 NtfServerFromVedioRecord,
            // GfxMovie_RecommandWeapon -> 0x14ba754 NotifyPrecisionPushEffect.
            // NOT DERIVED: analytics/entitlements. Discard even valid keys.
            C2ZN_NtfNetBarKey::CMD => return discard::<C2ZN_NtfNetBarKey>(body),
            C2ZN_NtfPlayerRecordStat::CMD => return discard::<C2ZN_NtfPlayerRecordStat>(body),
            C2ZN_NtfPrecisionPushEffect::CMD => return discard::<C2ZN_NtfPrecisionPushEffect>(body),
            // TGOnlineMultiGameRoom.OnlineRequest_NotifyQuitLiveGame, 0x1530ed1.
            C2ZN_NtfQuitLive::CMD => return discard::<C2ZN_NtfQuitLive>(body),
            _ => {}
        }
        self.ensure_session(c)?;
        let me = c.uin;
        let response = match req.frame.cmd {
            // TGOnlineClient.OnlineRequest_SetPlayerPreferences (0x13b1c84),
            // CheckAndUpdatePlayerPreferences 0x15019e3. INFERRED: A136/A142
            // use ZONE_ERR_SUCC only after the complete request has been stored.
            C2ZN_ReqSetPlayerPreference::CMD => {
                self.store.save_setting(me, &decode::<C2ZN_ReqSetPlayerPreference>(body)?)?;
                ZN2C_ResSetPlayerPreference { result: err::ZONE_SUCC }.frame()?
            }
            // GfxMovie_SystemSettings.SaveAllSystemSetting, TGOnlineClient
            // OnTGOnlineDelegate_SetSystemSettings, native 0x14ed240.
            C2ZN_ReqSetPlayerSystem::CMD => {
                self.store.save_setting(me, &decode::<C2ZN_ReqSetPlayerSystem>(body)?)?;
                ZN2C_ResSetPlayerSystem { result: err::ZONE_SUCC }.frame()?
            }
            // TGOnlineClient.OnlineRequest_NtfClientSetting 0x14bab28.
            // NOT DERIVED: no corresponding fields in A134. Keep the four
            // client bytes separate from the actual key and mouse settings.
            C2ZN_NtfClientSetting::CMD => {
                self.store.save_setting(me, &decode::<C2ZN_NtfClientSetting>(body)?)?;
                return Ok(vec![]);
            }
            // TGOnlineMultiGameRoom.OnlineRequest_PlusGameSettings 0x13aed64
            // -> 0x152bff9 reads +0x210. A1FE 0x15355fa writes the same DWORD.
            // OnNtfStartOnlineMatch reads GameSettingsPlus bit 0 for recording.
            // INFERRED: retain per UIN and echo. NOT DERIVED: unsolicited replay.
            // A134 carries A135 PlayerPreference, not these or room option bits.
            C2ZN_ReqSetPlayerMatchSettings::CMD => {
                let r = decode::<C2ZN_ReqSetPlayerMatchSettings>(body)?;
                self.store.save_setting(me, &r)?;
                ZN2C_ResSetPlayerMatchSettings {
                    setting_flags: r.setting_flags,
                }
                .frame()?
            }
            // GfxMovie_PlayerDetailInfo.OnClose, TGOnlineMultiGameRoom.GameTypeTotal:
            // 0x14baf58 uses (gameType != 1), (private != 0), not EOLMATCH_*.
            C2ZN_NtfOLRecordPrivate::CMD => {
                let r = decode::<C2ZN_NtfOLRecordPrivate>(body)?;
                if r.ol_match_type <= 1 && r.is_private <= 1 {
                    self.store.set_match_private(me, r.ol_match_type, r.is_private != 0)?;
                }
                return Ok(vec![]);
            }
            // TGOnlineClient.OnlineRequest_NtfExpireCommodityInfo 0x14c1e22
            // copies up to 20 item IDs. INFERRED: A134.ExpireItem is that
            // display list. This cannot expire any owned prop.
            C2ZN_NtfExpireItem::CMD => {
                self.store.save_setting(me, &decode::<C2ZN_NtfExpireItem>(body)?)?;
                return Ok(vec![]);
            }
            // TGOnlineClient.OnlineRequest_NtfDeleteGifts 0x14dcb90..0x14dcce5.
            // INFERRED: hide overflow IDs in the sender's history only.
            C2ZN_NtfDeleteGift::CMD => {
                let r = decode::<C2ZN_NtfDeleteGift>(body)?;
                self.store.hide_gift_history(me, &r.prop_gids)?;
                return Ok(vec![]);
            }
            // OnSwitchingZoneConnectionInitialized 0x149f3f1 follows successful
            // second transport setup. INFERRED: reject unsolicited logins,
            // no target IDs (TGOnlineClient.OnTGOnlineDelegate_SwitchZone).
            C2ZN_ReqSwitchZoneLogin::CMD => {
                decode::<C2ZN_ReqSwitchZoneLogin>(body)?;
                ZN2C_ResSwitchZoneLogin {
                    result: err::ZONE_FAIL,
                    ..Default::default()
                }
                .frame()?
            }
            // GfxMovie_MultiPlayerRoom.OnResJoinLiveGame starts an MVS download
            // on ANY value except LIVE_ERR. NOT DERIVED: no MVS provider.
            C2ZN_ReqJoinLive::CMD => {
                let r = decode::<C2ZN_ReqJoinLive>(body)?;
                ZN2C_ResJoinLive {
                    result: LIVE_ERR,
                    room_id: r.room_id,
                    ..Default::default()
                }
                .frame()?
            }
            // TGUI_InvitePlayerList.OnResLocalIdlePlayerList (0x14e00f0)
            // pairs UIN and nickname. INFERRED: local = same subchannel,
            // idle = outside rooms. Stable UIN order, PH capacity ten.
            C2ZN_ReqLocalIdlePlayerList::CMD => {
                decode::<C2ZN_ReqLocalIdlePlayerList>(body)?;
                let mut online: Vec<_> = self.online.iter().copied().collect();
                online.sort_unstable();
                let mut players = vec![];
                for u in online {
                    if u != me
                        && self.player_channel(u) == self.player_channel(me)
                        && self.rooms.room_of(u).is_none()
                        && let Some(nickname) = self.store.nickname_of(u)?
                    {
                        players.push(PlayerIdleInfo { uin: u.into(), nickname });
                        if players.len() == 10 {
                            break;
                        }
                    }
                }
                ZN2C_ResLocalIdlePlayerList {
                    count: players.len() as u16,
                    players,
                }
                .frame()?
            }
            C2ZN_ReqKickPlayerOutofRoom::CMD => {
                let target = decode::<C2ZN_ReqKickPlayerOutofRoom>(body)?.player_uin;
                ZN2C_ResKickPlayerOutofRoom {
                    result: self.kick_player(me, target)?,
                }
                .frame()?
            }
            C2ZN_ReqTromba::CMD => return self.speaker(c, decode(body)?),
            _ => return self.social_settings(c, req),
        };
        Ok(vec![response])
    }

    // GfxMovie_MultiPlayerRoom.KickPlayer / OnResKickPlayer (0x153359b).
    // INFERRED: fail invalid host/self requests, A108 to the removed seat
    // (0x1533791, OnLeaveRoomResult), A109 to remaining seats (OnPlayerLeave).
    fn kick_player(&mut self, me: u32, target: u64) -> Result<u16> {
        let (Some(room), Ok(target)) = (self.rooms.room_of(me), u32::try_from(target)) else {
            return Ok(ZONE_ROOM_PLAYER_NOT_INROOM);
        };
        if room.owner != me || target == me {
            return Ok(err::ZONE_FAIL);
        }
        if room.member(target).is_none() {
            return Ok(ZONE_ROOM_PLAYER_NOT_INROOM);
        }
        if room.playing {
            return Ok(ZONE_ROOM_FORBID_KICKOUT_INMATCH);
        }
        let reason = ZONE_KICKOUTOFROOM_BY_ROOMOWNER;
        self.rooms.leave(target, reason)?;
        self.rooms.push(
            target,
            af_proto::room::ResLeaveMatchRoom {
                result: err::ZONE_SUCC,
                reason,
            }
            .frame()?,
        );
        Ok(err::ZONE_SUCC)
    }

    // GfxMovie_Chat.ChatSend / CheckSpeakerNum sends normal speaker 0.
    // SetSpeakerTipsText displays the remaining StackNumber.
    // TGAvatarChar_Data.GetSpeakerNum checks Bind_FunctionItem, FIT_Speaker (6)
    // and ESpeakerType_NormalSpeaker (0), TGResManager. The exec wrappers
    // 0x13ad08e / 0x13ac69e call 0x1462170 / 0x1462180 respectively.
    fn speaker(&mut self, c: &mut Client, r: C2ZN_ReqTromba) -> Result<Vec<AppFrame>> {
        use crate::chat::{chat_error, valid_player_chat};
        use af_proto::chat::{STATUS_ERROR, ZN2C_ResChatCheck};
        let nick = Self::my_nickname(c);
        let chat = ZN2C_ResChatCheck {
            chat_type: 0,
            chat_msg_buf: r.info,
            pkg_count: r.pkg_count,
            chat_pkg: r.chat_pkg,
            ..Default::default()
        };
        let s = c.session.as_mut().expect("session");
        let now = self.now();
        // The zone lock serializes requests, but another connection may
        // have spent this prop or changed the wallet since session open.
        let Some(persisted) = self.store.load_player(c.uin)? else {
            return chat_error(chat, String::new(), STATUS_ERROR);
        };
        let pos = persisted.props.iter().position(|p| {
            !p.is_expired(now)
                && self
                    .catalog
                    .item(p.item_id)
                    .is_some_and(|i| i.bind() == Some(af_catalog::Bind::Function) && i.subtype() == Some(6) && i.family() == Some(0))
        });
        // INFERRED: generic OnChatError for invalid/absent speaker. Restrict
        // attachments as for normal chat and enforce ChatInputMaxChar_SpeakerRestrict.
        let Some(pos) = pos.filter(|_| r.type_ == 0 && valid_player_chat(&chat, &nick) && chat.chat_msg_buf.chars().count() <= 40) else {
            return chat_error(chat, String::new(), STATUS_ERROR);
        };
        // GfxMovie_Chat.OnChatSendBack CHATBROADCAST_SYSTEM (0),
        // OnChatReceivedSystemBroadcast SysNtf_SmallTromba (10).
        // OnNtfUpdatePlayerProperty shows PropConsumeEmpty for
        // CONSUMESTACK with a deleted prop.
        // INFERRED: one unit per send (current inventory publishes StackNum=1),
        // A00A then A408 to sender, A401 to other online zone players.
        let notice = ZN2C_NtfChatSystem {
            type_: 10,
            uin: c.uin.into(),
            nick_name: nick,
            info: chat.chat_msg_buf.clone(),
            pkg_count: chat.pkg_count,
            chat_pkg: chat.chat_pkg.clone(),
            ntf_time: af_tdr::TdrDateTime::from_unix_utc(now),
            ..Default::default()
        }
        .frame()?;
        let mut out = self.update_frames(
            s,
            enums::EUpdatePropertyType_CONSUMESTACK,
            update_op::DEL,
            &persisted.props[pos..=pos],
            af_game::Cost::default(),
        )?;
        out.push(chat.frame()?);
        let before = std::mem::replace(&mut s.state, persisted);
        s.state.props.remove(pos);
        if !self.commit(s, before, &[], "speaker")? {
            return chat_error(chat, String::new(), STATUS_ERROR);
        }
        for &uin in &self.online {
            if uin != c.uin {
                self.rooms.push(uin, notice.clone())
            }
        }
        Ok(out)
    }
}
