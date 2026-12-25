//! Assault Fire PH zone chat. The generated A402–A406/A408 wire layouts, IDs and ECHATTYPE
//! values come from PH's proto_c2zn.tdr. UTGame.u's TGOnlineClient supplies the native API
//! signatures. TGameGfxUI.u's GfxMovie_Chat and GfxMovie_ChatInMatch supply the send calls
//! and the separate receive, send-back and error callbacks. See those references at each route.
//!
//! Native handler details still inferred from the metalib and script interfaces: script chat
//! indices translate to the matching ECHATTYPE names, ReqInMatch is a boolean for the sender,
//! and the two successful responses are independent. The client does not expose the server's
//! recipient selection, so broadcasts use the current channel, room, or clan roster on this
//! one-channel zone. Nickname fallback uses the zone's existing case-insensitive lookup.
//! The scripts filter enemies locally but expose no remote blacklist result. A blocked sender
//! gets the traced OFFLINE reply as a compatibility fallback. Invalid/unsupported requests
//! and clan chat without membership use the metalib's generic STATUS_ERROR; NOT_IN_ROOM is
//! used when room membership is missing. These specific server-side choices are inferred.
//! Chat forwards the achievement attachment carried by the client's native API without
//! interpreting its flags or awarding anything. The other union arms are outside player chat.

use af_proto::chat::*;
use af_proto::room::player;
use af_proto::{Message, TdrStruct};
use af_tdr::frame::{AppFrame, ClientFrame};

use crate::lobby::Client;
use crate::{Result, ZoneError, ZoneService};

pub const CHAT_HANDLED: &[u16] = &[C2ZN_ReqChatBroadcast::CMD, C2ZN_ReqChatP2P::CMD];

fn decode<T: TdrStruct>(body: &[u8]) -> Result<T> {
    T::from_bytes(body).map_err(|source| ZoneError::Decode {
        name: T::SPEC.name,
        source,
    })
}

pub(crate) fn valid_player_chat(chat: &ZN2C_ResChatCheck, nickname: &str) -> bool {
    // GfxMovie_Chat.ChatSend rejects empty text and sends AchiInChatData from
    // TGOnlineChatManager.GetAchievements. The metalib labels the other arms as system events.
    !nickname.is_empty()
        && !chat.chat_msg_buf.is_empty()
        && chat
            .chat_pkg
            .iter()
            .all(|p| matches!(p.chat_info, ChatInfo::AchieveForChat(_)))
}

pub(crate) fn chat_error(
    chat: ZN2C_ResChatCheck,
    recipient_nickname: String,
    error_info: u32,
) -> Result<Vec<AppFrame>> {
    // TGOnlineClient.OnTGOnlineDelegate_ChatError gives both movies the error, target UIN,
    // text, tactic ID and ban hours. Echo the matching A402 fields and the request's chat context.
    // The scripts do not expose A402's nickname, type or packages to that callback.
    Ok(vec![
        ZN2C_ResChatError {
            chat_type: chat.chat_type,
            recipient_uin: chat.recipient_uin,
            recipient_nickname,
            error_info,
            chat_msg_buf: chat.chat_msg_buf,
            pkg_count: chat.pkg_count,
            chat_pkg: chat.chat_pkg,
            tactic_id: chat.tactic_id,
            banned_left: 0,
        }
        .frame()?,
    ])
}

impl ZoneService {
    pub fn handle_chat(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let nickname = Self::my_nickname(c);
        // A404/A406 ReqInMatch refers to the requisitioner. GfxMovie_ChatInMatch submits
        // the same native requests as the lobby movie. Use the sender's own zone room state.
        let in_match = self.rooms.room_of(c.uin).is_some_and(|room| {
            room.members
                .iter()
                .any(|m| m.uin == c.uin && m.state == player::STATE_IN_MATCH)
        });
        match req.frame.cmd {
            C2ZN_ReqChatBroadcast::CMD => {
                self.chat_broadcast(c.uin, nickname, in_match, decode(&req.frame.body)?)
            }
            C2ZN_ReqChatP2P::CMD => {
                self.chat_p2p(c.uin, nickname, in_match, decode(&req.frame.body)?)
            }
            cmd => Err(ZoneError::Unhandled(cmd)),
        }
    }

    fn chat_broadcast(
        &mut self,
        sender: u32,
        nickname: String,
        in_match: bool,
        req: C2ZN_ReqChatBroadcast,
    ) -> Result<Vec<AppFrame>> {
        // GfxMovie_Chat.ChatSend -> TGOnlineClient.OnlineRequest_ChatBroadcast(type, text,
        // achievements, optional tactic ID). OnChatSendBack renders the sender's A408.
        // TGOnlineClient's ResCheckChat delegate exposes CheckReplaced as bDirty.
        let chat = ZN2C_ResChatCheck {
            chat_type: req.c2_zn_broadcast_type,
            check_replaced: 0,
            recipient_uin: 0,
            chat_msg_buf: req.chat_msg_buf,
            pkg_count: req.pkg_count,
            chat_pkg: req.chat_pkg,
            tactic_id: req.tactic_id,
        };
        if !valid_player_chat(&chat, &nickname) {
            return chat_error(chat, String::new(), STATUS_ERROR);
        }

        // TGOnlineChatManager.OnEnterLobby/OnEnterRoom and GfxMovie_Chat.ChatSend
        // expose lobby, room and Team choices. Zone membership uses login's single channel.
        // Room and Team destinations come from server state and never from the message body.
        let recipients: Vec<_> = match chat.chat_type {
            BRD_CHANNEL => self.online.iter().copied().collect(),
            BRD_ROOM => {
                let Some(room) = self.rooms.room_of(sender) else {
                    return chat_error(chat, String::new(), NOT_IN_ROOM);
                };
                room.members.iter().map(|m| m.uin).collect()
            }
            BRD_CLAN => {
                // GfxMovie_Chat.ChatSend requires LocalPlayerData.bJoinedTeam for Team chat.
                let Some((clan, _)) = self.store.clan_of(sender)? else {
                    return chat_error(chat, String::new(), STATUS_ERROR);
                };
                self.store
                    .clan_members(clan)?
                    .into_iter()
                    .map(|m| m.uin)
                    .collect()
            }
            _ => return chat_error(chat, String::new(), STATUS_ERROR),
        };
        let reply = chat.frame()?;
        // Both movies' OnChatReceivedBroadcast callbacks take the sender's UIN and nickname,
        // text, achievements and tactic. They apply recipient-side filters in the client.
        let ntf = ZN2C_NtfChatBroadcast {
            zn2_c_broadcast_type: chat.chat_type,
            requisitioner_uin: u64::from(sender),
            requisitioner_nickname: nickname,
            chat_msg_buf: chat.chat_msg_buf,
            pkg_count: chat.pkg_count,
            chat_pkg: chat.chat_pkg,
            req_in_match: u8::from(in_match),
            tactic_id: chat.tactic_id,
        }
        .frame()?;
        for uin in recipients {
            if uin != sender && self.online.contains(&uin) {
                self.rooms.push(uin, ntf.clone());
            }
        }
        Ok(vec![reply])
    }

    fn chat_p2p(
        &mut self,
        sender: u32,
        nickname: String,
        in_match: bool,
        req: C2ZN_ReqChatP2P,
    ) -> Result<Vec<AppFrame>> {
        // TGOnlineClient.OnlineRequest_ChatP2P(type, UinTo, NickNameTo, text, achievements).
        // GfxMovie_Chat.ChatSend resolves a nickname to UIN; TGOnlineChatManager.GetPlayerUINByNickName
        // returns "0" when unknown. GfxMovie_FriendWhisper.OnConfirm supplies both for a friend.
        let target = self.resolve(req.recipient_uin, &req.recipient_nick_name)?;
        let chat = ZN2C_ResChatCheck {
            chat_type: req.c2_znp2_p_type,
            check_replaced: 0,
            recipient_uin: target.map(u64::from).unwrap_or(req.recipient_uin),
            chat_msg_buf: req.chat_msg_buf,
            pkg_count: req.pkg_count,
            chat_pkg: req.chat_pkg,
            tactic_id: 0,
        };
        if !matches!(chat.chat_type, P2P_FRIEND | P2P_CLAN | P2P_STRANGER)
            || !valid_player_chat(&chat, &nickname)
        {
            return chat_error(chat, req.recipient_nick_name, STATUS_ERROR);
        }
        // Both movies' OnChatError compares the offline code (269). ChatSend/ChatSendP2P
        // suppress sending to enemies; OnChatReceivedP2P suppresses a blacklisted sender.
        // The remote blacklist reply is inferred: reuse the offline reply without delivering.
        let Some(target) = target.filter(|u| self.online.contains(u)) else {
            return chat_error(chat, req.recipient_nick_name, OFFLINE);
        };
        if self.store.is_enemy(target, sender)? || self.store.is_enemy(sender, target)? {
            return chat_error(chat, req.recipient_nick_name, OFFLINE);
        }

        // TGOnlineChatManager.GetPlayerRelationShipByUIN prefers friend, then Team member,
        // then stranger. OnChatReceivedP2P checks stranger privacy before reclassifying the
        // sender, so derive the recipient-facing type using persisted membership.
        let chat_type = if self.store.is_friend(target, sender)? {
            P2P_FRIEND
        } else if let Some((clan, _)) = self.store.clan_of(sender)?
            && self
                .store
                .clan_of(target)?
                .is_some_and(|(id, _)| id == clan)
        {
            P2P_CLAN
        } else {
            P2P_STRANGER
        };
        // OnChatSendBack uses target UIN for the sender's echo. OnChatReceivedP2P expects
        // UINFrom and NickNameFrom, so populate A406 only with the authenticated sender.
        // The sender already displays A408, including when the target is their own UIN.
        let reply = chat.frame()?;
        let ntf = ZN2C_NtfChatP2P {
            zn2_cp2_p_type: chat_type,
            requisitioner_uin: u64::from(sender),
            requisitioner_nickname: nickname,
            chat_msg_buf: chat.chat_msg_buf,
            pkg_count: chat.pkg_count,
            chat_pkg: chat.chat_pkg,
            req_in_match: u8::from(in_match),
        }
        .frame()?;
        if target != sender {
            self.rooms.push(target, ntf);
        }
        Ok(vec![reply])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_proto::clan::clan_role;
    use af_proto::room::{
        ReqCreateMatchRoom, ReqEnterMatchRoomById, ReqSetInMatch, ResEnterMatchRoom, cmd,
    };
    use af_store::{Clan, Store};

    fn service() -> ZoneService {
        let cfg = af_config::ServerToml::parse(
            "[game]\nverify_protocol = 'off'\n[dedicated_server]\nenabled = true\nhost = \"127.0.0.1\"\nport = 7790\nkey = \"000102030405060708090a0b0c0d0e0f\"\n",
        )
        .unwrap();
        let catalog =
            af_catalog::Catalog::from_plaintext(crate::tests::ITEMS, crate::tests::COMMS).unwrap();
        ZoneService::new(cfg, catalog, Store::in_memory().unwrap())
    }

    fn player(zone: &mut ZoneService, uin: u32, nickname: &str) -> Client {
        let mut c = Client::new(uin);
        zone.ensure_session(&mut c).unwrap();
        assert!(zone.store.claim_nickname(uin, nickname).unwrap());
        c.session.as_mut().unwrap().state.nickname = Some(nickname.into());
        zone.on_connect(uin);
        c
    }

    fn send<M: Message>(zone: &mut ZoneService, client: &mut Client, msg: M) -> Vec<AppFrame> {
        zone.handle_client(
            client,
            &ClientFrame {
                seq: 1,
                frame: msg.frame().unwrap(),
            },
        )
        .unwrap()
    }

    fn send_room<M: TdrStruct>(
        zone: &mut ZoneService,
        client: &mut Client,
        cmd: u16,
        msg: M,
    ) -> Vec<AppFrame> {
        let frame = AppFrame::zone(cmd, msg.to_bytes().unwrap());
        zone.handle_client(client, &ClientFrame { seq: 1, frame })
            .unwrap()
    }

    fn one<M: Message>(out: Vec<AppFrame>) -> M {
        assert_eq!(out.iter().map(|f| f.cmd).collect::<Vec<_>>(), [M::CMD]);
        M::from_bytes(&out[0].body).unwrap()
    }

    fn broadcast(chat_type: u16) -> C2ZN_ReqChatBroadcast {
        C2ZN_ReqChatBroadcast {
            c2_zn_broadcast_type: chat_type,
            chat_msg_buf: "hello channel".into(),
            ..Default::default()
        }
    }

    fn direct(chat_type: u16, target: u32, nickname: &str) -> C2ZN_ReqChatP2P {
        C2ZN_ReqChatP2P {
            c2_znp2_p_type: chat_type,
            recipient_uin: target.into(),
            recipient_nick_name: nickname.into(),
            chat_msg_buf: "hello there".into(),
            ..Default::default()
        }
    }

    fn create_room(zone: &mut ZoneService, owner: &mut Client) -> u64 {
        let out = send_room(
            zone,
            owner,
            cmd::REQ_CREATEMATCHROOM,
            ReqCreateMatchRoom {
                name: "Chat Room".into(),
                fighter_capacity: 8,
                ..Default::default()
            },
        );
        assert_eq!(out[1].cmd, ResEnterMatchRoom::CMD);
        ResEnterMatchRoom::from_bytes(&out[1].body)
            .unwrap()
            .room
            .room_id
    }

    #[test]
    fn channel_chat_reaches_other_online_players_in_the_single_channel() {
        let mut zone = service();
        let mut a = player(&mut zone, 10001, "Ana");
        let mut b = player(&mut zone, 10002, "Ben");
        let c = player(&mut zone, 10003, "Cora");
        let d = player(&mut zone, 10004, "Dan");
        zone.on_disconnect(d.uin);
        create_room(&mut zone, &mut b);

        let mut req = broadcast(BRD_CHANNEL);
        req.pkg_count = 1;
        req.chat_pkg = vec![ChatPkg {
            chat_info_type: 1,
            chat_info: ChatInfo::AchieveForChat(AchieveForChat {
                id: 42,
                nick_name: "Ana".into(),
                ..Default::default()
            }),
        }];
        let ack: ZN2C_ResChatCheck = one(send(&mut zone, &mut a, req.clone()));
        assert_eq!(
            ack,
            ZN2C_ResChatCheck {
                chat_type: BRD_CHANNEL,
                chat_msg_buf: req.chat_msg_buf.clone(),
                pkg_count: 1,
                chat_pkg: req.chat_pkg.clone(),
                ..Default::default()
            }
        );
        for uin in [b.uin, c.uin] {
            let ntf: ZN2C_NtfChatBroadcast = one(zone.rooms.take_outbox(uin));
            assert_eq!(
                ntf,
                ZN2C_NtfChatBroadcast {
                    zn2_c_broadcast_type: BRD_CHANNEL,
                    requisitioner_uin: a.uin.into(),
                    requisitioner_nickname: "Ana".into(),
                    chat_msg_buf: req.chat_msg_buf.clone(),
                    pkg_count: 1,
                    chat_pkg: req.chat_pkg.clone(),
                    ..Default::default()
                }
            );
        }
        assert!(zone.rooms.take_outbox(a.uin).is_empty());
        assert!(zone.rooms.take_outbox(d.uin).is_empty());
    }

    #[test]
    fn room_chat_reaches_only_its_room_and_reports_missing_membership() {
        let mut zone = service();
        let mut a = player(&mut zone, 10001, "Ana");
        let mut b = player(&mut zone, 10002, "Ben");
        let mut c = player(&mut zone, 10003, "Cora");
        let mut d = player(&mut zone, 10004, "Dan");
        let room_id = create_room(&mut zone, &mut a);
        create_room(&mut zone, &mut d);
        send_room(
            &mut zone,
            &mut b,
            cmd::REQ_ENTERMATCHROOMBYID,
            ReqEnterMatchRoomById {
                room_id,
                ..Default::default()
            },
        );
        zone.rooms.take_outbox(a.uin);

        // A match counts as running only after the owner starts it (see match_results).
        send_room(&mut zone, &mut a, cmd::REQ_STARTMATCH, ReqSetInMatch(0));
        zone.rooms.take_outbox(b.uin);
        let mut req = broadcast(BRD_ROOM);
        req.tactic_id = 34;
        let ack: ZN2C_ResChatCheck = one(send(&mut zone, &mut a, req));
        assert_eq!((ack.chat_type, ack.tactic_id), (BRD_ROOM, 34));
        let ntf: ZN2C_NtfChatBroadcast = one(zone.rooms.take_outbox(b.uin));
        assert_eq!((ntf.req_in_match, ntf.tactic_id), (1, 34));
        assert_eq!(
            (ntf.zn2_c_broadcast_type, ntf.requisitioner_uin),
            (BRD_ROOM, a.uin.into())
        );

        let error: ZN2C_ResChatError = one(send(&mut zone, &mut c, broadcast(BRD_ROOM)));
        assert_eq!((error.error_info, error.chat_type), (NOT_IN_ROOM, BRD_ROOM));
        for uin in [a.uin, b.uin, c.uin, d.uin] {
            assert!(zone.rooms.take_outbox(uin).is_empty());
        }
    }

    #[test]
    fn whisper_by_nickname_reaches_only_its_target_and_uses_the_actual_relationship() {
        let mut zone = service();
        let mut a = player(&mut zone, 10001, "Ana");
        let b = player(&mut zone, 10002, "Ben");
        let c = player(&mut zone, 10003, "Cora");

        let ack: ZN2C_ResChatCheck = one(send(&mut zone, &mut a, direct(P2P_FRIEND, 0, "ben")));
        assert_eq!(
            (
                ack.chat_type,
                ack.recipient_uin,
                ack.check_replaced,
                ack.chat_msg_buf.as_str()
            ),
            (P2P_FRIEND, b.uin.into(), 0, "hello there")
        );
        let ntf: ZN2C_NtfChatP2P = one(zone.rooms.take_outbox(b.uin));
        assert_eq!(
            ntf,
            ZN2C_NtfChatP2P {
                zn2_cp2_p_type: P2P_STRANGER,
                requisitioner_uin: a.uin.into(),
                requisitioner_nickname: "Ana".into(),
                chat_msg_buf: "hello there".into(),
                ..Default::default()
            }
        );
        assert!(zone.rooms.take_outbox(a.uin).is_empty());
        assert!(zone.rooms.take_outbox(c.uin).is_empty());

        zone.store.add_friends(a.uin, b.uin, 0).unwrap();
        let ack: ZN2C_ResChatCheck = one(send(&mut zone, &mut a, direct(P2P_FRIEND, b.uin, "Ben")));
        assert_eq!(ack.recipient_uin, b.uin.into());
        let ntf: ZN2C_NtfChatP2P = one(zone.rooms.take_outbox(b.uin));
        assert_eq!(ntf.zn2_cp2_p_type, P2P_FRIEND);
    }

    #[test]
    fn self_whisper_only_gets_a_sender_echo() {
        let mut zone = service();
        let mut a = player(&mut zone, 10001, "Ana");
        let a_uin = a.uin;
        let ack: ZN2C_ResChatCheck =
            one(send(&mut zone, &mut a, direct(P2P_STRANGER, a_uin, "Ana")));
        assert_eq!(ack.recipient_uin, u64::from(a_uin));
        assert!(zone.rooms.take_outbox(a_uin).is_empty());
    }

    #[test]
    fn empty_or_system_payloads_are_rejected() {
        let mut zone = service();
        let mut a = player(&mut zone, 10001, "Ana");
        let b = player(&mut zone, 10002, "Ben");
        let mut empty = broadcast(BRD_CHANNEL);
        empty.chat_msg_buf.clear();
        let error: ZN2C_ResChatError = one(send(&mut zone, &mut a, empty));
        assert_eq!(error.error_info, STATUS_ERROR);

        let mut system = direct(P2P_STRANGER, b.uin, "Ben");
        system.pkg_count = 1;
        system.chat_pkg = vec![ChatPkg {
            chat_info_type: 2,
            chat_info: ChatInfo::LotteryForChat(LotteryForChat::default()),
        }];
        let error: ZN2C_ResChatError = one(send(&mut zone, &mut a, system));
        assert_eq!(error.error_info, STATUS_ERROR);
        assert!(zone.rooms.take_outbox(b.uin).is_empty());
    }

    #[test]
    fn offline_whisper_reports_the_target_and_does_not_replay_queued_chat() {
        let mut zone = service();
        let mut a = player(&mut zone, 10001, "Ana");
        let b = player(&mut zone, 10002, "Ben");
        let req = direct(P2P_STRANGER, b.uin, "Ben");
        one::<ZN2C_ResChatCheck>(send(&mut zone, &mut a, req.clone()));
        zone.on_disconnect(b.uin);

        let error: ZN2C_ResChatError = one(send(&mut zone, &mut a, req));
        assert_eq!(
            error,
            ZN2C_ResChatError {
                chat_type: P2P_STRANGER,
                recipient_uin: b.uin.into(),
                recipient_nickname: "Ben".into(),
                error_info: OFFLINE,
                chat_msg_buf: "hello there".into(),
                ..Default::default()
            }
        );
        zone.on_connect(b.uin);
        assert!(zone.rooms.take_outbox(b.uin).is_empty());
    }

    #[test]
    fn blacklisted_sender_gets_the_offline_reply_and_recipient_gets_nothing() {
        let mut zone = service();
        let mut a = player(&mut zone, 10001, "Ana");
        let mut b = player(&mut zone, 10002, "Ben");
        zone.store.add_enemy(b.uin, a.uin, 0).unwrap();

        let error: ZN2C_ResChatError =
            one(send(&mut zone, &mut a, direct(P2P_STRANGER, b.uin, "Ben")));
        assert_eq!(
            (error.error_info, error.recipient_uin),
            (OFFLINE, b.uin.into())
        );
        assert!(zone.rooms.take_outbox(b.uin).is_empty());

        let error: ZN2C_ResChatError =
            one(send(&mut zone, &mut b, direct(P2P_STRANGER, a.uin, "Ana")));
        assert_eq!(
            (error.error_info, error.recipient_uin),
            (OFFLINE, a.uin.into())
        );
        assert!(zone.rooms.take_outbox(a.uin).is_empty());
    }

    #[test]
    fn team_chat_reaches_online_clan_members_and_classifies_their_whispers() {
        let mut zone = service();
        let mut a = player(&mut zone, 10001, "Ana");
        let b = player(&mut zone, 10002, "Ben");
        let mut c = player(&mut zone, 10003, "Cora");
        let d = player(&mut zone, 10004, "Dan");
        zone.on_disconnect(d.uin);
        let clan = Clan {
            id: 0,
            name: "Team".into(),
            captain_uin: a.uin,
            max_members: 10,
            recruit_type: 0,
            level_limit: 0,
            recruit_msg: String::new(),
            recruit_time: 0,
            introduction: String::new(),
            post: String::new(),
            safe_code: String::new(),
            certified_mail: String::new(),
            created_at: 0,
            dismiss_at: 0,
        };
        let id = zone
            .store
            .create_clan(&clan, clan_role::CAPTAIN)
            .unwrap()
            .unwrap();
        for uin in [b.uin, d.uin] {
            assert!(
                zone.store
                    .add_clan_member(id, uin, clan_role::PLAYER, 0)
                    .unwrap()
            );
        }

        let ack: ZN2C_ResChatCheck = one(send(&mut zone, &mut a, broadcast(BRD_CLAN)));
        assert_eq!(ack.chat_type, BRD_CLAN);
        let ntf: ZN2C_NtfChatBroadcast = one(zone.rooms.take_outbox(b.uin));
        assert_eq!(ntf.zn2_c_broadcast_type, BRD_CLAN);

        let error: ZN2C_ResChatError = one(send(&mut zone, &mut c, broadcast(BRD_CLAN)));
        assert_eq!(error.error_info, STATUS_ERROR);
        for uin in [a.uin, b.uin, c.uin, d.uin] {
            assert!(zone.rooms.take_outbox(uin).is_empty());
        }

        one::<ZN2C_ResChatCheck>(send(&mut zone, &mut a, direct(P2P_CLAN, b.uin, "Ben")));
        let ntf: ZN2C_NtfChatP2P = one(zone.rooms.take_outbox(b.uin));
        assert_eq!(ntf.zn2_cp2_p_type, P2P_CLAN);
    }
}
