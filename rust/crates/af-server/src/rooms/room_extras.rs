//! PH room actions and local candidates for the client's all-channel searches.
//! See GfxMovie_MultiPlayerRoom, GfxMovie_FindRoomList and GfxMovie_QuickGame.
//!
//! Inferred zone policy (the client cannot prove the original server's decisions):
//! * reply before notifying all members, including the caller. Only the new owner
//!   receives the password. Use ZONE_ERR_FAIL for locally blocked actions such as
//!   non-host edits, self-transfer or an in-match target. Use BADROOMID outside a
//!   room and NAME_FAIL for empty names. GfxMovie_TGBase declares these result
//!   values but no specific non-owner code. No profanity dictionary is available.
//! * The same result/order conventions apply to A11E in rooms.rs. Seat moves use
//!   the first free seat, preserve readiness and leave a repeated selection alone.
//!   Reject invalid and in-match moves and mismatched list UINs with ZONE_ERR_FAIL.
//! * Search in room ID order on this zone's single channel. Match positive IDs,
//!   requested option bits and vacant fighter counts. Waiting rooms allow entry.
//!   Quick game requires an open fighter seat and skips restricted/ending rooms.
//!   No ping ranking, cross-zone routing or progression checks. Empty lists succeed.
//!   Use the session UIN, configured IP, local channel 1/1 and default data on
//!   quick misses. The TDR names ZONE_NO_SELECTED_ROOM_FOUND. The native client
//!   checks only for success and does not single out that particular failure.
//! * A407 omitted. GfxMovie_Chat.CheckSpeakerNum establishes a purchase offer,
//!   but TGAvatarChar_Data.GetSpeakerNum does not establish the debit.

use af_proto::Message;
use af_proto::ids::err;
use af_proto::login::wire_ip;
use af_proto::room::{MatchSettings, NtfChangeMatchRoomCamp, player, room_err};
use af_proto::room_extras::*;
use af_tdr::frame::{AppFrame, ClientFrame};

use super::Room;
use crate::lobby::Client;
use crate::{Result, ZoneError, ZoneService, decode};

pub(crate) const ROOM_EXTRAS_HANDLED: &[u16] = &[
    C2ZN_ReqRenameMatchRoom::CMD,
    C2ZN_ReqChangeMatchRoomOwner::CMD,
    C2ZN_ReqChangePlayMode::CMD,
    C2ZN_ReqSelectedRoomList::CMD,
    C2ZN_ReqSelectedRoomQuickly::CMD,
];

impl ZoneService {
    pub(crate) fn handle_room_extras(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let uin = c.uin;
        let body = &req.frame.body;
        match req.frame.cmd {
            C2ZN_ReqRenameMatchRoom::CMD => {
                // GfxMovie_MultiPlayerRoom.RefreshHostGameSetting / OnChangeRoomNameClicked,
                // OnResChangeRoomName (0x1536210) and OnNtfChangeRoomName (0x15360f0).
                // Only A212 carries the new text, including for the sender.
                let r: C2ZN_ReqRenameMatchRoom = decode(body)?;
                let (result, notice) = self.edit_room(uin, |room| {
                    if room.owner != uin {
                        return Ok((err::ZONE_FAIL, None));
                    }
                    if r.new_room_name.is_empty() {
                        return Ok((result::ROOM_NAME_FAIL, None));
                    }
                    let notice = ZN2C_NtfMatchRoomRenamed { new_room_name: r.new_room_name.clone() }.frame()?;
                    room.name = r.new_room_name;
                    Ok((err::ZONE_SUCC, Some(notice)))
                })?;
                with_notice(ZN2C_ResRenameMatchRoom { result }, notice)
            }
            C2ZN_ReqChangeMatchRoomOwner::CMD => {
                // GfxMovie_MultiPlayerRoom.OnHandOverHostBtnClicked sends NewOwnerUin.
                // TGame.exe 0x1535620 passes A604 Result through unchanged.
                // OnResChangeRoomOwner distinguishes a missing target from general failure.
                let r: C2ZN_ReqChangeMatchRoomOwner = decode(body)?;
                let (result, notice) = self.transfer_host(uin, r.new_owner_uin)?;
                with_notice(ZN2C_ResChangeMatchRoomOwner { result }, notice)
            }
            C2ZN_ReqChangePlayMode::CMD => {
                // GfxMovie_MultiPlayerRoom.OnChangeToFightModel / OnChangeToWatchModel
                // send EPLAYMODE_MATCH (0) or EPLAYMODE_OBSERVE (1) for the caller.
                // A602 only delivers Result
                // (0x15347f0, OnResChangePlayerMode). A10F applies the actual move
                // (0x1533ae0 -> 0x152b690, OnNotifyPlayerChangeCampWith32).
                let r: C2ZN_ReqChangePlayMode = decode(body)?;
                let (result, notice) = self.edit_room(uin, |room| {
                    let member = room.member(uin).expect("indexed room member");
                    let old_seat = member.seat;
                    if member.state == player::STATE_IN_MATCH || !matches!(r.play_mode, 0 | 1) {
                        return Ok((err::ZONE_FAIL, None));
                    }
                    let fighter = r.play_mode == 0;
                    if fighter == room.is_fighter(old_seat) {
                        return Ok((err::ZONE_SUCC, None));
                    }
                    let seat = if fighter { room.free_fighter() } else { room.free_observer() };
                    let Some(new_seat) = seat else {
                        // TGOnlineChannelController.ZONE_ROOM_PLAYMODE_FULL (no seats in this mode).
                        return Ok((result::ROOM_PLAYMODE_FULL, None));
                    };
                    let notice = NtfChangeMatchRoomCamp { old_seat, new_seat }.frame()?;
                    room.member_mut(uin).expect("indexed room member").seat = new_seat;
                    Ok((err::ZONE_SUCC, Some(notice)))
                })?;
                with_notice(ZN2C_ResChangePlayMode { result }, notice)
            }
            C2ZN_ReqSelectedRoomList::CMD => {
                // TGOnlineChannelController.OnRepFindRoomList passes LocalPlayerData.UINString.
                // TGame.exe 0x1520500 reads successful RoomCount entries (TDR capacity 15).
                let r: C2ZN_ReqSelectedRoomList = decode(body)?;
                if r.uin != u64::from(uin) {
                    return Ok(vec![
                        ZN2C_ResSelectedRoomList { result: err::ZONE_FAIL, uin: u64::from(uin), ..Default::default() }.frame()?,
                    ]);
                }
                let room_list: Vec<_> =
                    self.rooms.rooms.values().filter(|room| room.matches_rule(&r.rule)).take(15).map(|room| self.selected(room)).collect();
                Ok(vec![
                    ZN2C_ResSelectedRoomList { result: err::ZONE_SUCC, uin: u64::from(uin), room_count: room_list.len() as i16, room_list }
                        .frame()?,
                ])
            }
            C2ZN_ReqSelectedRoomQuickly::CMD => {
                // GfxMovie_QuickGame.RequestQuickGame won't run in a room.
                // OnReponseAllChannelQuickGame switches channel or sends A103 itself.
                // TGame.exe 0x14c8c10 takes the create-room path on any non-success.
                let r: C2ZN_ReqSelectedRoomQuickly = decode(body)?;
                let candidate =
                    if self.rooms.room_of(uin).is_none() { self.rooms.rooms.values().find(|room| room.quick_candidate(&r)) } else { None };
                Ok(vec![
                    ZN2C_ResSelectedRoomQuickly {
                        result: if candidate.is_some() { err::ZONE_SUCC } else { result::NO_SELECTED_ROOM_FOUND },
                        uin: u64::from(uin),
                        room_info: candidate.map(|room| self.selected(room)).unwrap_or_default(),
                    }
                    .frame()?,
                ])
            }
            other => Err(ZoneError::Unhandled(other)),
        }
    }

    fn transfer_host(&mut self, uin: u32, target: u64) -> Result<(u16, Option<AppFrame>)> {
        let Some(room) = self.rooms.room_of(uin) else {
            return Ok((room_err::BADROOMID, None));
        };
        if room.owner != uin || target == u64::from(uin) {
            return Ok((err::ZONE_FAIL, None));
        }
        let Some(next) = room.members.iter().find(|m| u64::from(m.uin) == target) else {
            return Ok((result::ROOM_PLAYER_NOT_INROOM, None));
        };
        if next.state == player::STATE_IN_MATCH {
            return Ok((err::ZONE_FAIL, None));
        }
        let old_seat = room.member(uin).expect("room owner").seat;
        let frame = self.rooms.change_owner(room.id, old_seat, next.uin, Some(uin))?;
        Ok((err::ZONE_SUCC, Some(frame)))
    }

    fn edit_room(&mut self, uin: u32, edit: impl FnOnce(&mut Room) -> Result<(u16, Option<AppFrame>)>) -> Result<(u16, Option<AppFrame>)> {
        let Some(&id) = self.rooms.by_uin.get(&uin) else {
            return Ok((room_err::BADROOMID, None));
        };
        let room = self.rooms.rooms.get_mut(&id).expect("indexed room");
        let (code, notice) = edit(room)?;
        if let Some(frame) = &notice {
            self.rooms.notify(id, Some(uin), frame);
        }
        Ok((code, notice))
    }

    // TGame.exe 0x14c8c79 copies zone, local flag, channel pair and room ID.
    // TGOnlineChannelController.EnterRoomByIndex_FindRoomList uses that same route.
    fn selected(&self, room: &Room) -> SelectedRoomInfo {
        SelectedRoomInfo {
            zone_ip: wire_ip(self.cfg.server.host) as i32,
            is_in_local_zone: 1,
            main_channel_id: 1,
            sub_channel_id: 1,
            room_info: room.basic(),
        }
    }
}

fn with_notice(reply: impl Message, notice: Option<AppFrame>) -> Result<Vec<AppFrame>> {
    let mut frames = vec![reply.frame()?];
    frames.extend(notice);
    Ok(frames)
}

impl Room {
    // TGOnlineChannelController.bCanEnterRoom and OnDataChanged_FindRoomList use
    // live flags as well as seat counts. Do not save derived bits back into settings.
    pub(super) fn list_settings(&self) -> MatchSettings {
        MatchSettings { flags: self.list_flags(), ..self.settings.clone() }
    }

    fn list_flags(&self) -> u32 {
        let mut flags = self.settings.flags;
        if self.playing {
            flags |= flag::INMATCH;
        }
        if flags & flag::INMATCH == 0 {
            flags |= flag::HALF_JOINGAME;
        }
        if !self.password.is_empty() {
            flags |= flag::LOCKED;
        }
        if self.members.len() == usize::from(self.fighter_capacity + self.observer_capacity) {
            flags |= flag::FULL;
        }
        flags
    }

    fn matches_rule(&self, r: &SelectRule) -> bool {
        // GfxMovie_FindRoomList.OnRepFindRoomList builds the rule. TGame.exe
        // 0x1515730 normalizes unrestricted map, rule and value to zero.
        let s = &self.settings;
        let state = flag::INMATCH | flag::NEARLYGAMEOVER;
        let flags = self.list_flags();
        let options = r.flags & !state;
        (r.mode_id == 0 || r.mode_id == s.mode_id)
            && (r.sub_mode_id == 0 || r.sub_mode_id == s.sub_mode_id)
            && (r.map_id == 0 || r.map_id == s.map_id)
            && (r.type_ == 0 || (r.type_ == s.kind && (r.value == 0 || r.value == s.value)))
            && (r.is_ignore_game_state != 0 || flags & state == r.flags & state)
            && flags & options == options
            && matches_vacancy(r.empty_seat_type, self.fighter_capacity - self.fighters())
    }

    fn quick_candidate(&self, r: &C2ZN_ReqSelectedRoomQuickly) -> bool {
        // TGOnlineChannelController.bCanEnterRoom, GfxMovie_ChanelRoomList.EnterRoomByIndex.
        // A103 has no password on this path. Require a free fighter seat.
        // TGOnlineClient.OnlineRequest_AllChannelQuickGame supplies ModeId, MapId,
        // SubModeId and bInoreMap. 0x14d10af also includes default option bits.
        // Native 0x14d0db5 selects advanced hero via Flags even when SubModeId is shared.
        let flags = self.list_flags();
        r.mode_id == self.settings.mode_id
            && (r.sub_mode_id == 0 || r.sub_mode_id == self.settings.sub_mode_id)
            && (r.is_ignore_map != 0 || r.map_id == self.settings.map_id)
            && flags & (flag::LOCKED | flag::FULL | flag::NEARLYGAMEOVER) == 0
            && flags & flag::HALF_JOINGAME != 0
            && (flags & flag::INMATCH == 0 || flags & flag::HALFWAYJOIN != 0)
            && (flags ^ r.flags) & flag::ADVANCEDHERO_ENABLED == 0
            && flags & r.flags == r.flags
            && self.free_fighter().is_some()
    }
}

// TGOnlineChannelController.GetIdlePlayerCountData labels the ranges. Native
// 0x151581b remaps UI indices 4..6 and 7..9 to the TDR E_* values below.
fn matches_vacancy(kind: i16, free: u8) -> bool {
    use vacancy::*;
    match kind {
        IGNORE_SEATNUM => true,
        MORETHAN_TEN_SEATNUM => free > 10,
        FIVE_TO_TEN_SEATNUM => (5..=10).contains(&free),
        LESSTHAN_FIVE_SEATNUM => free < 5,
        ONE_EMPTY_SEAT => free == 1,
        TWO_EMPTY_SEAT => free == 2,
        THREE_EMPTY_SEAT => free == 3,
        ONE_OR_TWO_EMPTY_SEAT => (1..=2).contains(&free),
        THREE_OR_FOUR_EMPTY_SEAT => (3..=4).contains(&free),
        ABOVE_FIVE_EMPTY_SEAT => free >= 5,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::tests::{cmds, create, player, send, svc};
    use af_proto::room::*;

    fn request(z: &mut ZoneService, c: &mut Client, msg: &impl Message) -> Vec<AppFrame> {
        let frame = msg.frame().unwrap();
        z.handle_client(c, &ClientFrame { seq: 1, frame }).unwrap()
    }

    fn reply<M: Message>(out: &[AppFrame]) -> M {
        assert_eq!(out[0].cmd, M::CMD);
        M::from_bytes(&out[0].body).unwrap()
    }

    fn enter(z: &mut ZoneService, c: &mut Client, room_id: u64, password: &str) -> MatchRoomInfo {
        let out =
            send(z, c, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id, password: password.into(), ..Default::default() });
        let answer = reply::<ResEnterMatchRoom>(&out);
        assert_eq!(answer.result, err::ZONE_SUCC);
        answer.room
    }

    fn list(z: &mut ZoneService, c: &mut Client) -> BasicMatchRoomInfo {
        let out = send(z, c, cmd::REQ_MATCHROOMLIST, &ReqMatchRoomList { room_count: 10, ..Default::default() });
        reply::<ResMatchRoomList>(&out).rooms.remove(0)
    }

    #[test]
    fn rename_and_transfer_reach_all_members_and_only_the_new_owner_gets_the_password() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let mut c = player(&mut z, 10003, "Cy");
        let mut d = player(&mut z, 10004, "Dan");
        let req = ReqCreateMatchRoom { fighter_capacity: 4, password: "pw".into(), ..Default::default() };
        send(&mut z, &mut a, cmd::REQ_CREATEMATCHROOM, &req);
        let id = z.rooms.room_of(10001).unwrap().id;
        enter(&mut z, &mut b, id, "pw");
        enter(&mut z, &mut c, id, "pw");
        z.rooms.take_outbox(10001);
        z.rooms.take_outbox(10002);

        let rename = C2ZN_ReqRenameMatchRoom { new_room_name: "New".into() };
        let give = C2ZN_ReqChangeMatchRoomOwner { new_owner_uin: 10003 };
        let denied = request(&mut z, &mut b, &rename);
        assert_eq!(cmds(&denied), [0xa211]);
        assert_eq!(reply::<ZN2C_ResRenameMatchRoom>(&denied).result, err::ZONE_FAIL);
        let denied = request(&mut z, &mut b, &give);
        assert_eq!(cmds(&denied), [0xa604]);
        assert_eq!(reply::<ZN2C_ResChangeMatchRoomOwner>(&denied).result, err::ZONE_FAIL);
        let empty = request(&mut z, &mut a, &C2ZN_ReqRenameMatchRoom::default());
        assert_eq!(reply::<ZN2C_ResRenameMatchRoom>(&empty).result, result::ROOM_NAME_FAIL);
        for (target, expected) in
            [(10001, err::ZONE_FAIL), (10004, result::ROOM_PLAYER_NOT_INROOM), ((1 << 32) + 10003, result::ROOM_PLAYER_NOT_INROOM)]
        {
            let out = request(&mut z, &mut a, &C2ZN_ReqChangeMatchRoomOwner { new_owner_uin: target });
            assert_eq!(reply::<ZN2C_ResChangeMatchRoomOwner>(&out).result, expected);
        }
        assert_eq!(list(&mut z, &mut d).name, "");
        let out = request(&mut z, &mut a, &rename);
        assert_eq!(cmds(&out), [0xa211, 0xa212]);
        assert_eq!(reply::<ZN2C_ResRenameMatchRoom>(&out).result, err::ZONE_SUCC);
        for notices in [out[1..].to_vec(), z.rooms.take_outbox(10002), z.rooms.take_outbox(10003)] {
            assert_eq!(cmds(&notices), [0xa212]);
            assert_eq!(reply::<ZN2C_NtfMatchRoomRenamed>(&notices).new_room_name, "New");
        }

        let out = request(&mut z, &mut a, &give);
        assert_eq!(cmds(&out), [0xa604, 0xa10c]);
        assert_eq!(reply::<ZN2C_ResChangeMatchRoomOwner>(&out).result, err::ZONE_SUCC);
        for (notices, pw) in [(out[1..].to_vec(), ""), (z.rooms.take_outbox(10002), ""), (z.rooms.take_outbox(10003), "pw")] {
            assert_eq!(cmds(&notices), [0xa10c]);
            let n = reply::<NtfChangeMatchRoomOwner>(&notices);
            assert_eq!((n.old_seat, n.new_seat, n.password.as_str()), (0, 16, pw));
        }
        assert!(z.rooms.take_outbox(10001).is_empty() && z.rooms.take_outbox(10004).is_empty());
        let summary = list(&mut z, &mut d);
        assert_eq!((summary.name.as_str(), summary.owner_name.as_str()), ("New", "Cy"));
        assert_ne!(summary.settings.flags & flag::LOCKED, 0);
        let old = request(&mut z, &mut a, &rename);
        assert_eq!(reply::<ZN2C_ResRenameMatchRoom>(&old).result, err::ZONE_FAIL);
        z.on_disconnect(c.uin);
        let notices = z.rooms.take_outbox(10001);
        assert_eq!(cmds(&notices), [0xa109, 0xa10c]);
        assert_eq!(reply::<NtfChangeMatchRoomOwner>(&notices[1..]).password, "pw");
        assert_eq!(reply::<NtfChangeMatchRoomOwner>(&z.rooms.take_outbox(10002)[1..]).password, "");
    }

    #[test]
    fn player_mode_moves_the_caller_and_room_settings_change_the_map() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let mut c = player(&mut z, 10003, "Cy");
        let req = ReqCreateMatchRoom { fighter_capacity: 2, observer_capacity: 1, ..Default::default() };
        send(&mut z, &mut a, cmd::REQ_CREATEMATCHROOM, &req);
        let id = z.rooms.room_of(10001).unwrap().id;
        enter(&mut z, &mut b, id, "");
        z.rooms.take_outbox(10001);
        let watch = C2ZN_ReqChangePlayMode { play_mode: 1 };
        let fight = C2ZN_ReqChangePlayMode { play_mode: 0 };
        let out = request(&mut z, &mut b, &watch);
        assert_eq!(cmds(&out), [0xa602, 0xa10f]);
        assert_eq!(reply::<ZN2C_ResChangePlayMode>(&out).result, err::ZONE_SUCC);
        let moved = reply::<NtfChangeMatchRoomCamp>(&out[1..]);
        assert_eq!((moved.old_seat, moved.new_seat), (16, 1));
        assert_eq!(reply::<NtfChangeMatchRoomCamp>(&z.rooms.take_outbox(10001)), moved);
        let summary = list(&mut z, &mut c);
        assert_eq!((summary.fighter_count, summary.observer_count), (1, 1));
        assert_eq!(cmds(&request(&mut z, &mut b, &watch)), [0xa602]);
        let full = request(&mut z, &mut a, &watch);
        assert_eq!(reply::<ZN2C_ResChangePlayMode>(&full).result, result::ROOM_PLAYMODE_FULL);
        enter(&mut z, &mut c, id, "");
        let full = request(&mut z, &mut b, &fight);
        assert_eq!(reply::<ZN2C_ResChangePlayMode>(&full).result, result::ROOM_PLAYMODE_FULL);
        assert_ne!(list(&mut z, &mut c).settings.flags & flag::FULL, 0);
        z.on_disconnect(c.uin);
        let out = request(&mut z, &mut b, &fight);
        assert_eq!(reply::<NtfChangeMatchRoomCamp>(&out[1..]).new_seat, 16);
        z.rooms.take_outbox(10002);
        let settings = MatchSettings { mode_id: 12, map_id: 29, map_string: "map".into(), sub_mode_id: 5, ..Default::default() };
        let change = ReqSetMatchSettings(settings.clone());
        let denied = send(&mut z, &mut b, cmd::REQ_SETMATCHSETTINGS, &change);
        let res = reply::<ZN2C_ResSetMatchSettings>(&denied);
        assert_eq!((res.result, res.match_settings), (err::ZONE_FAIL, MatchSettings::default()));
        let out = send(&mut z, &mut a, cmd::REQ_SETMATCHSETTINGS, &change);
        assert_eq!(cmds(&out), [0xa330, 0xa11f]);
        assert_eq!(reply::<ZN2C_ResSetMatchSettings>(&out).result, err::ZONE_SUCC);
        assert_eq!(reply::<NtfSetMatchSettings>(&out[1..]).0, settings);
        assert_eq!(reply::<NtfSetMatchSettings>(&z.rooms.take_outbox(10002)).0, settings);
        let summary = list(&mut z, &mut c);
        assert_eq!((summary.settings.mode_id, summary.settings.map_id, summary.settings.sub_mode_id), (12, 29, 5));
        assert_eq!((summary.fighter_count, summary.observer_count), (2, 0));
    }

    #[test]
    fn invalid_and_active_seats_cannot_move_or_take_ownership() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let id = create(&mut z, &mut a);
        let watch = C2ZN_ReqChangePlayMode { play_mode: 1 };
        let outside = request(&mut z, &mut b, &watch);
        assert_eq!(reply::<ZN2C_ResChangePlayMode>(&outside).result, room_err::BADROOMID);
        enter(&mut z, &mut b, id, "");
        z.rooms.take_outbox(a.uin);
        let invalid = request(&mut z, &mut b, &C2ZN_ReqChangePlayMode { play_mode: 2 });
        assert_eq!(reply::<ZN2C_ResChangePlayMode>(&invalid).result, err::ZONE_FAIL);
        let room = z.rooms.rooms.get_mut(&id).unwrap();
        room.playing = true;
        room.member_mut(b.uin).unwrap().state = player::STATE_IN_MATCH;
        let out = request(&mut z, &mut a, &C2ZN_ReqChangeMatchRoomOwner { new_owner_uin: u64::from(b.uin) });
        assert_eq!(reply::<ZN2C_ResChangeMatchRoomOwner>(&out).result, err::ZONE_FAIL);
        let out = request(&mut z, &mut b, &watch);
        assert_eq!(reply::<ZN2C_ResChangePlayMode>(&out).result, err::ZONE_FAIL);
        let room = z.rooms.room_of(b.uin).unwrap();
        assert_eq!((room.owner, room.member(b.uin).unwrap().seat), (a.uin, 1));
        assert!(z.rooms.take_outbox(a.uin).is_empty() && z.rooms.take_outbox(b.uin).is_empty());
    }

    #[test]
    fn vacancy_filters_use_the_wire_enum_and_include_the_boundaries() {
        // Expected ranges in TDR order, including the reversed UI groupings.
        for (kind, (lo, hi)) in
            [(0, 32), (11, 32), (5, 10), (0, 4), (1, 1), (2, 2), (3, 3), (1, 2), (3, 4), (5, 32)].into_iter().enumerate()
        {
            for free in 0..=32 {
                assert_eq!(matches_vacancy(kind as i16, free), (lo..=hi).contains(&free));
            }
        }
        assert!(!matches_vacancy(10, 3));
    }

    #[test]
    fn selected_list_filters_state_options_rule_and_fighter_vacancies_and_caps_results() {
        let mut z = svc("");
        let mut c = player(&mut z, 10099, "Cy");
        for uin in 1..=17 {
            let mut owner = player(&mut z, 10000 + uin, "Host");
            let id = create(&mut z, &mut owner);
            let room = z.rooms.rooms.get_mut(&id).unwrap();
            room.playing = uin == 1;
            room.settings.sub_mode_id = 7;
            room.settings.kind = 1;
            room.settings.value = 20;
            room.settings.flags = flag::HALFWAYJOIN;
        }
        let mut find = |rule| {
            let out = request(&mut z, &mut c, &C2ZN_ReqSelectedRoomList { uin: 10099, rule });
            let res = reply::<ZN2C_ResSelectedRoomList>(&out);
            assert_eq!((res.result, res.uin), (err::ZONE_SUCC, 10099));
            assert_eq!(res.room_count as usize, res.room_list.len());
            res.room_list
        };
        let rule = SelectRule {
            mode_id: 2,
            sub_mode_id: 7,
            map_id: 22,
            empty_seat_type: vacancy::FIVE_TO_TEN_SEATNUM,
            flags: flag::HALFWAYJOIN,
            type_: 1,
            value: 20,
            ..Default::default()
        };
        let rows = find(rule.clone());
        assert_eq!((rows.len(), rows[0].room_info.id), (15, 2));
        assert_eq!(find(SelectRule { is_ignore_game_state: 1, ..rule.clone() })[0].room_info.id, 1);
        let rows = find(SelectRule { flags: flag::INMATCH, ..rule.clone() });
        assert_eq!((rows.len(), rows[0].room_info.id), (1, 1));
        for miss in [
            SelectRule { mode_id: 3, ..rule.clone() },
            SelectRule { map_id: 23, ..rule.clone() },
            SelectRule { sub_mode_id: 8, ..rule.clone() },
            SelectRule { type_: 2, ..rule.clone() },
            SelectRule { value: 21, ..rule.clone() },
            SelectRule { flags: flag::ADVANCEDHERO_ENABLED, ..rule.clone() },
            SelectRule { empty_seat_type: vacancy::ONE_EMPTY_SEAT, ..rule },
        ] {
            assert!(find(miss).is_empty());
        }
        let spoof = request(&mut z, &mut c, &C2ZN_ReqSelectedRoomList { uin: 1, ..Default::default() });
        let res = reply::<ZN2C_ResSelectedRoomList>(&spoof);
        assert_eq!((res.result, res.uin, res.room_count), (err::ZONE_FAIL, 10099, 0));
    }

    #[test]
    fn quick_game_checks_both_late_join_flags_and_the_requested_options() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Ana");
        let id = create(&mut z, &mut a);
        let room = z.rooms.rooms.get_mut(&id).unwrap();
        let mut quick = C2ZN_ReqSelectedRoomQuickly { mode_id: 2, map_id: 22, ..Default::default() };
        room.playing = true;
        for flags in [0, flag::HALFWAYJOIN, flag::HALF_JOINGAME] {
            room.settings.flags = flags;
            assert!(!room.quick_candidate(&quick));
        }
        room.settings.flags = flag::HALFWAYJOIN | flag::HALF_JOINGAME;
        assert!(room.quick_candidate(&quick));
        quick.flags = flag::ADVANCEDHERO_ENABLED;
        assert!(!room.quick_candidate(&quick));
        room.settings.flags |= flag::ADVANCEDHERO_ENABLED;
        assert!(room.quick_candidate(&quick));
    }

    #[test]
    fn quick_game_returns_an_enterable_room_then_waits_for_a103() {
        let mut z = svc("");
        let mut c = player(&mut z, 10099, "Cy");
        for uin in 1..=9 {
            let mut a = player(&mut z, 10000 + uin, "Owner");
            let id = create(&mut z, &mut a);
            let room = z.rooms.rooms.get_mut(&id).unwrap();
            match uin {
                1 => room.password = "pw".into(),
                2 => room.fighter_capacity = 1, // only observers free
                3 => room.playing = true,
                4 => room.settings.flags = flag::NEARLYGAMEOVER,
                5 => room.settings.flags = flag::ADVANCEDHERO_ENABLED,
                6 => room.settings.mode_id = 3,
                7 => room.settings.map_id = 33,
                8 => room.settings.sub_mode_id = 5,
                _ => (),
            }
            if uin != 8 {
                room.settings.sub_mode_id = 4;
            }
        }
        let mut quick = C2ZN_ReqSelectedRoomQuickly { mode_id: 2, map_id: 22, sub_mode_id: 4, ..Default::default() };
        let out = request(&mut z, &mut c, &quick);
        assert_eq!(cmds(&out), [0xa393]);
        let res = reply::<ZN2C_ResSelectedRoomQuickly>(&out);
        assert_eq!((res.result, res.uin), (err::ZONE_SUCC, 10099));
        let room = res.room_info;
        assert_eq!((room.is_in_local_zone, room.main_channel_id, room.sub_channel_id, room.room_info.id), (1, 1, 1, 9));
        assert_eq!(room.zone_ip as u32, wire_ip(z.cfg.server.host));
        assert!(z.rooms.room_of(10099).is_none() && z.rooms.take_outbox(10009).is_empty());
        quick.map_id = 77;
        let miss = request(&mut z, &mut c, &quick);
        assert_eq!(reply::<ZN2C_ResSelectedRoomQuickly>(&miss).result, result::NO_SELECTED_ROOM_FOUND);
        quick.is_ignore_map = 1;
        let any = request(&mut z, &mut c, &quick);
        assert_eq!(reply::<ZN2C_ResSelectedRoomQuickly>(&any).room_info.room_info.id, 7);
        let entered = enter(&mut z, &mut c, room.room_info.id, "");
        assert_eq!(entered.fighter_count, 2);
        assert_eq!(cmds(&z.rooms.take_outbox(10009)), [cmd::NTF_ENTERMATCHROOM]);
        let again = request(&mut z, &mut c, &quick);
        assert_eq!(reply::<ZN2C_ResSelectedRoomQuickly>(&again).result, result::NO_SELECTED_ROOM_FOUND);
    }
}
