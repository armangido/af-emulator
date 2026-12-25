//! PH room selection. The client sends explicit search criteria. A1FD belongs
//! to TGOnlineMultiGameRoom.GameSettingsPlus and is never a room flag mask.
//! INFERRED: retain the zone's room-ID order, first admissible quick candidate
//! and local-only scope. NOT DERIVED: server ranking, ping weights or retries.
//! GfxMovie_ChanelRoomList.OnSortRoomList sorts the received list locally.
//! TGOnlineChannelController.OnSortFindRoomList_Ping leaves local rows in order.

use super::{Room, main_for_sub};
use crate::{Result, ZoneService};
use af_proto::Message;
use af_proto::ids::err;
use af_proto::player_filters::{ALREADY_IN_ROOM, C2ZN_ReqEnterMatchRoomQuickly, ROOM_BATCH, SPECULATABLE_ENABLED};
use af_proto::room::{
    MatchRoomFilterInfo, ROOM_LIST_FIRST, ROOM_LIST_LAST, ReqCreateMatchRoom, ReqMatchRoomList, ResEnterMatchRoom,
    ResMatchRoomList, room_err,
};
use af_proto::room_extras::{C2ZN_ReqSelectedRoomQuickly, SelectRule, flag, vacancy};
use af_tdr::frame::AppFrame;

impl ZoneService {
    // TGDataStore_RoomList.RequestServerData sends row offset and cache size.
    // GfxMovie_ChanelRoomList.ReqRoomList polls (0,20). TGame.exe 0x1508368
    // passes both through. A102 0x152217d clears on FIRST, 0x15226a9 redraws
    // on LAST, even for an empty snapshot. The TDR cap is per packet.
    pub(super) fn room_page(&self, uin: u32, r: ReqMatchRoomList) -> Result<Vec<AppFrame>> {
        let channel = self.player_channel(uin);
        // NOT DERIVED: nonpositive counts / negative offsets. Keep prior defaults.
        let start = usize::try_from(r.start_index).unwrap_or(0);
        let count = usize::try_from(r.room_count).unwrap_or(ROOM_BATCH).max(1);
        let mut rows = self
            .rooms
            .rooms
            .values()
            .filter(|room| room.sub_channel == channel && room.matches_channel(&r.filter))
            .skip(start)
            .take(count)
            .peekable();
        let mut frames = Vec::new();
        let mut flags = ROOM_LIST_FIRST;
        loop {
            let rooms = rows.by_ref().take(ROOM_BATCH).map(Room::basic).collect();
            if rows.peek().is_none() {
                flags |= ROOM_LIST_LAST;
            }
            frames.push(ResMatchRoomList { result: err::ZONE_SUCC, flags, rooms }.frame()?);
            if flags & ROOM_LIST_LAST != 0 {
                return Ok(frames);
            }
            flags = 0;
        }
    }

    // GfxMovie_QuickGame.RequestQuickGame and GfxMovie_NewGuide.RequestQuickGame
    // both stop in a room. INFERRED: check A12E admission before choosing a
    // candidate as well as at entry. An A393 offer does not reserve a seat.
    pub(super) fn quick_room(&self, uin: u32, matches: impl Fn(&Room) -> bool) -> Result<Option<(&Room, u16)>> {
        if self.rooms.room_of(uin).is_some() {
            return Ok(None);
        }
        let mains = self.cfg.main_channels();
        for room in self.rooms.rooms.values().filter(|room| matches(room)) {
            let Some(main) = main_for_sub(&mains, room.sub_channel) else {
                continue;
            };
            if self.channel_admission(uin, main, room.sub_channel)? == err::ZONE_SUCC {
                return Ok(Some((room, main.id)));
            }
        }
        Ok(None)
    }

    // A104 0x14ccf85, 0x14ccfe6, 0x14cd181..0x14cd2a6. QuickGame forces
    // cross-channel, NewGuide supplies one map and sets IsInChannel.
    // TGOnlineMultiGameRoom.OnServerEnterRoom consumes the A105 result.
    pub(super) fn enter_quickly(
        &mut self,
        uin: u32,
        nickname: String,
        r: C2ZN_ReqEnterMatchRoomQuickly,
    ) -> Result<Vec<AppFrame>> {
        // 0x152b480 QuickEnterRoom clears the entire body, ignoring its Filter.
        // NOT DERIVED: a default mode/map for this path. Avoid creating a
        // zero-mode room. INFERRED: OnServerEnterRoom handles BADROOMID.
        // INFERRED: PH normally suppresses the request when already seated.
        // Use the TDR ALLREADY_IN_ROOM result without changing membership.
        let refused = if self.rooms.room_of(uin).is_some() {
            Some(ALREADY_IN_ROOM)
        } else if r == C2ZN_ReqEnterMatchRoomQuickly::default() {
            Some(room_err::BADROOMID)
        } else {
            None
        };
        if let Some(result) = refused {
            return Ok(vec![ResEnterMatchRoom { result, ..Default::default() }.frame()?]);
        }
        let channel = self.player_channel(uin);
        let found =
            self.quick_room(uin, |room| (r.is_in_channel == 0 || room.sub_channel == channel) && room.matches_quick_entry(&r))?;
        if let Some((room, _)) = found {
            return self.enter(uin, nickname, room.id, Some(""));
        }

        // INFERRED: retain A104's existing create-on-miss with the supplied
        // room template. A392 instead returns an offer or a miss (0x14c8c10).
        let req = ReqCreateMatchRoom {
            name: r.room_name,
            settings: r.match_settings,
            fighter_capacity: r.fighter_capacity,
            observer_capacity: r.observer_capacity,
            ..Default::default()
        };
        let room = self.rooms.create(uin, nickname, channel, req).info();
        Ok(vec![ResEnterMatchRoom { result: err::ZONE_SUCC, room }.frame()?])
    }
}

impl Room {
    fn matches_channel(&self, f: &MatchRoomFilterInfo) -> bool {
        // OnRoomFlagSpeculatable sets both bits for "only spectatable" and
        // clears *only* RF_SPECULATABLE for "all". Other flag controls are
        // commented out in PH. NOT DERIVED: their enable masks, left inactive.
        let spectate = SPECULATABLE_ENABLED | flag::SPECULATABLE;
        // INFERRED: MultiGameRoomFilter.AtLeastPlayerCount uses PlayerCount
        // (A102 0x1522308 fighter count), separate from SpeculatorCount.
        (f.mode_id <= 0 || self.settings.mode_id == f.mode_id)
            && (f.map_id <= 0 || self.settings.map_id == f.map_id)
            && (f.at_least_count <= 0 || self.fighters() >= f.at_least_count as u8)
            && (u32::from(f.flags) & spectate != spectate || self.settings.flags & flag::SPECULATABLE != 0)
    }

    pub(super) fn matches_rule(&self, r: &SelectRule) -> bool {
        // A390 GfxMovie_FindRoomList.OnRepFindRoomList. 0x15157fd/0x1515905
        // normalize unrestricted map, type and target. Game vs NearlyOver
        // uses both state bits. The UI separately tests whether a row can join.
        let s = &self.settings;
        let state = flag::INMATCH | flag::NEARLYGAMEOVER;
        let flags = self.list_flags();
        let options = r.flags & !state;
        // GetCurrentPVESubModeData offers separate Hero and SuperHero.
        // 0x15158eb encodes both as 0x1003, differing by 0x40000.
        const PVE_HERO: i32 = 0x1003;
        (r.mode_id == 0 || r.mode_id == s.mode_id)
            && (r.sub_mode_id == 0 || r.sub_mode_id == s.sub_mode_id)
            && (r.sub_mode_id != PVE_HERO || (flags ^ r.flags) & flag::ADVANCEDHERO_ENABLED == 0)
            && (r.map_id == 0 || r.map_id == s.map_id)
            && (r.type_ == 0 || (r.type_ == s.kind && (r.value == 0 || r.value == s.value)))
            && (r.is_ignore_game_state != 0 || flags & state == r.flags & state)
            // INFERRED: requested option bits are required, other options
            // unrestricted. Vacancies count fighters, not observers.
            && flags & options == options
            && matches_vacancy(r.empty_seat_type, self.fighter_capacity - self.fighters())
    }

    fn matches_quick_entry(&self, r: &C2ZN_ReqEnterMatchRoomQuickly) -> bool {
        let s = &r.match_settings;
        // TGOnlineClient.GetCurrentQuickGameInfoByModeIndex rotates all
        // eligible maps and picks a separate random MapId for the template.
        // INFERRED: membership, not priority. NOT DERIVED: empty map list
        // semantics (retain unrestricted), rule/respawn/capacity filtering.
        (r.map_ids.is_empty() || r.map_ids.contains(&self.settings.map_id))
            && self.quick_fighter(s.mode_id, s.sub_mode_id, s.flags)
    }

    pub(super) fn quick_candidate(&self, r: &C2ZN_ReqSelectedRoomQuickly) -> bool {
        // A392 OnlineRequest_AllChannelQuickGame (0x14cfd7e, 0x14d1dc3).
        (r.is_ignore_map != 0 || r.map_id == self.settings.map_id) && self.quick_fighter(r.mode_id, r.sub_mode_id, r.flags)
    }

    fn quick_fighter(&self, mode: i32, sub_mode: i32, requested: u32) -> bool {
        // TGOnlineChannelController.bCanEnterRoom checks both join bits.
        // EnterRoomByIndex prompts on LOCKED, neither quick path sends a
        // password. Hero selectors: 0x14ce300 (A104), 0x14d0db5 (A392).
        // INFERRED: fighter only, skip ending rooms, require the transmitted
        // options (0x14ce0b9..0x14ce86d, 0x14d0ba4..0x14d10d4).
        let flags = self.list_flags();
        mode == self.settings.mode_id
            && (sub_mode == 0 || sub_mode == self.settings.sub_mode_id)
            && flags & (flag::LOCKED | flag::FULL | flag::NEARLYGAMEOVER) == 0
            && flags & flag::HALF_JOINGAME != 0
            && (flags & flag::INMATCH == 0 || flags & flag::HALFWAYJOIN != 0)
            && (flags ^ requested) & flag::ADVANCEDHERO_ENABLED == 0
            && flags & requested == requested
            && self.free_fighter().is_some()
    }
}

// TGOnlineChannelController.GetIdlePlayerCountData labels the ranges. Native
// 0x151581b remaps UI indices 4..6 and 7..9 to the TDR E_* values below.
pub(super) fn matches_vacancy(kind: i16, free: u8) -> bool {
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
    use crate::lobby::Client;
    use crate::rooms::tests::{cmds, create, player, send, svc};
    use af_proto::TdrStruct;
    use af_proto::room::{MatchSettings, ReqSwitchLocalChannel, cmd};
    use af_proto::room_extras::{C2ZN_ReqSelectedRoomList, ZN2C_ResSelectedRoomList, ZN2C_ResSelectedRoomQuickly};
    use af_proto::settings::C2ZN_ReqSetPlayerMatchSettings;
    use af_tdr::frame::ClientFrame;

    fn quick() -> C2ZN_ReqEnterMatchRoomQuickly {
        C2ZN_ReqEnterMatchRoomQuickly {
            room_name: "Quick".into(),
            match_settings: MatchSettings { mode_id: 2, map_id: 22, sub_mode_id: 4, flags: 0x3008, ..Default::default() },
            fighter_capacity: 8,
            observer_capacity: 2,
            is_in_channel: 1,
            map_count: 2,
            map_ids: vec![22, 23],
        }
    }

    fn enter(z: &mut ZoneService, c: &mut Client, r: &C2ZN_ReqEnterMatchRoomQuickly) -> ResEnterMatchRoom {
        let frames = send(z, c, C2ZN_ReqEnterMatchRoomQuickly::CMD, r);
        assert_eq!(cmds(&frames), [cmd::RES_ENTERMATCHROOM]);
        ResEnterMatchRoom::from_bytes(&frames[0].body).unwrap()
    }

    #[test]
    fn a104_rejects_partial_oversized_and_trailing_data_before_seating() {
        let mut z = svc("");
        let mut c = player(&mut z, 10099, "Guest");
        let r = quick();
        let bytes = r.to_bytes().unwrap();
        let mut too_many = bytes.clone();
        let start = bytes.len() - 6;
        too_many[start..start + 2].fill(0xff);
        for body in [bytes[..start - 1].to_vec(), bytes[..bytes.len() - 1].to_vec(), too_many, [bytes, vec![0]].concat()] {
            let req = ClientFrame { seq: 1, frame: AppFrame::zone(cmd::REQ_ENTERMATCHROOMQUICKLY, body) };
            assert!(matches!(z.handle_client(&mut c, &req), Err(crate::ZoneError::Decode { .. })));
        }
        assert_eq!(enter(&mut z, &mut c, &Default::default()).result, room_err::BADROOMID);
        assert!(z.rooms.rooms.is_empty());
        let mut max = r;
        max.map_ids = (1..=32).collect();
        max.map_count = 32;
        assert_eq!(C2ZN_ReqEnterMatchRoomQuickly::from_bytes(&max.to_bytes().unwrap()).unwrap(), max);
    }

    #[test]
    fn a104_applies_map_set_submode_options_password_and_live_fighter_gates() {
        let mut z = svc("");
        let mut c = player(&mut z, 10099, "Guest");
        let r = quick();
        for n in 1..=12 {
            let mut a = player(&mut z, 10000 + n, "Owner");
            let id = create(&mut z, &mut a);
            let room = z.rooms.rooms.get_mut(&id).unwrap();
            room.settings = r.match_settings.clone();
            match n {
                1 => room.settings.mode_id += 1,
                2 => room.settings.map_id = 24,
                3 => room.settings.sub_mode_id += 1,
                4 => room.password = "locked".into(),
                5 => room.fighter_capacity = 1,
                6 => room.settings.flags |= flag::NEARLYGAMEOVER,
                7 => room.settings.flags |= flag::ADVANCEDHERO_ENABLED,
                8 => room.settings.flags &= !0x1000,
                9 => room.playing = true,
                10 => {
                    room.playing = true;
                    room.settings.flags = flag::HALF_JOINGAME | 0x3000;
                }
                11 => {
                    room.playing = true;
                    room.settings.flags |= flag::HALF_JOINGAME;
                    room.settings.map_id = 23;
                }
                _ => (),
            }
        }
        let res = enter(&mut z, &mut c, &r);
        assert_eq!((res.result, res.room.room_id, res.room.settings.map_id, res.room.fighter_count), (err::ZONE_SUCC, 11, 23, 2));
        assert_eq!(cmds(&z.rooms.take_outbox(10011)), [cmd::NTF_ENTERMATCHROOM]);
        assert_eq!(enter(&mut z, &mut c, &r).result, ALREADY_IN_ROOM);
        assert_eq!(z.rooms.room_of(c.uin).unwrap().id, 11);
    }

    #[test]
    fn a104_channel_scope_admission_and_creation_use_client_template() {
        let mut z = svc("[[channels]]\nname='Normal'\nsub_channels=['One','Two','Three']\nsub_capacity=2\n");
        let mut r = quick();
        r.match_settings.kind = 1;
        r.match_settings.value = 30;
        for (uin, sub) in [(10001, 2), (10002, 2), (10003, 3)] {
            let mut host = player(&mut z, uin, "Owner");
            send(&mut z, &mut host, cmd::REQ_SWITCHLOCALCHANNEL, &ReqSwitchLocalChannel(sub));
            let id = create(&mut z, &mut host);
            z.rooms.rooms.get_mut(&id).unwrap().settings = r.match_settings.clone();
        }
        let mut c = player(&mut z, 10004, "Guest");
        let made = enter(&mut z, &mut c, &r).room;
        assert_eq!((made.room_id, made.sub_channel_id, made.fighter_capacity, made.observer_capacity), (4, 1, 8, 2));
        assert_eq!(made.name, r.room_name);
        assert_eq!(z.rooms.rooms[&made.room_id].settings, r.match_settings);
        assert_eq!(made.settings.flags, r.match_settings.flags | flag::HALF_JOINGAME);
        r.is_in_channel = 0;
        let mut b = player(&mut z, 10005, "Other");
        let joined = enter(&mut z, &mut b, &r).room;
        assert_eq!((joined.room_id, joined.sub_channel_id, z.player_channel(b.uin)), (3, 3, 3));
    }

    #[test]
    fn a100_spectator_toggle_and_minimum_count_use_distinct_fields() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Host");
        let id = create(&mut z, &mut a);
        let room = z.rooms.rooms.get_mut(&id).unwrap();
        room.playing = true;
        room.password = "pw".into();
        room.members.push(crate::rooms::Member { uin: 10002, nickname: "Viewer".into(), seat: 4, state: 0 });
        let mut f = MatchRoomFilterInfo { mode_id: 2, map_id: 22, flags: 0, at_least_count: 2 };
        assert!(!room.matches_channel(&f));
        f.at_least_count = 1;
        f.flags = SPECULATABLE_ENABLED as u16;
        assert!(room.matches_channel(&f));
        f.flags |= flag::SPECULATABLE as u16;
        assert!(!room.matches_channel(&f));
        room.settings.flags = flag::SPECULATABLE;
        assert!(room.matches_channel(&f));
        assert!(!room.matches_channel(&MatchRoomFilterInfo { mode_id: 3, ..f }));
        assert!(!room.matches_channel(&MatchRoomFilterInfo { map_id: 23, ..f }));
        assert_eq!(room.settings.flags, flag::SPECULATABLE);
    }

    #[test]
    fn a100_filters_before_offset_and_batches_one_snapshot_including_empty_pages() {
        let mut z = svc("");
        let mut c = player(&mut z, 10099, "Guest");
        for n in 1..=69 {
            let mut owner = player(&mut z, 10000 + n, "Owner");
            let id = create(&mut z, &mut owner);
            if n == 2 {
                z.rooms.rooms.get_mut(&id).unwrap().settings.map_id = 21;
            }
        }
        let mut page = |start_index, room_count| {
            let req =
                ReqMatchRoomList { filter: MatchRoomFilterInfo { map_id: 22, ..Default::default() }, start_index, room_count };
            send(&mut z, &mut c, cmd::REQ_MATCHROOMLIST, &req)
                .into_iter()
                .map(|f| {
                    assert_eq!(f.cmd, cmd::RES_MATCHROOMLIST);
                    let p = ResMatchRoomList::from_bytes(&f.body).unwrap();
                    assert_eq!(p.result, err::ZONE_SUCC);
                    p
                })
                .collect::<Vec<_>>()
        };
        let rows = page(2, 65);
        assert_eq!(rows.iter().map(|p| (p.flags, p.rooms.len())).collect::<Vec<_>>(), [(1, 32), (0, 32), (2, 1)]);
        assert_eq!(rows.iter().flat_map(|p| p.rooms.iter().map(|r| r.id)).collect::<Vec<_>>(), (4..=68).collect::<Vec<_>>());
        for (start, count, expected) in [(0, 20, 20), (0, 32, 32), (67, 32, 1), (68, 32, 0)] {
            let p = page(start, count);
            assert_eq!((p.len(), p[0].flags, p[0].rooms.len()), (1, 3, expected));
        }
    }

    #[test]
    fn a390_distinguishes_hero_state_and_options_without_hiding_locked_rows() {
        let mut z = svc("");
        let mut viewer = player(&mut z, 10099, "Guest");
        for n in 1..=3 {
            let mut owner = player(&mut z, 10000 + n, "Owner");
            let id = create(&mut z, &mut owner);
            let room = z.rooms.rooms.get_mut(&id).unwrap();
            room.settings.sub_mode_id = 0x1003;
            room.playing = true;
            room.settings.flags = 0x10 | 0x1000 | 0x8000 | 0x20000;
            match n {
                1 => room.settings.flags |= flag::ADVANCEDHERO_ENABLED,
                2 => room.password = "pw".into(),
                _ => room.settings.flags |= flag::NEARLYGAMEOVER,
            }
        }
        let mut filter = |sub_mode_id, flags, is_ignore_game_state| {
            let r = C2ZN_ReqSelectedRoomList {
                uin: u64::from(viewer.uin),
                rule: SelectRule { sub_mode_id, flags, is_ignore_game_state, ..Default::default() },
            };
            let frames = send(&mut z, &mut viewer, C2ZN_ReqSelectedRoomList::CMD, &r);
            ZN2C_ResSelectedRoomList::from_bytes(&frames[0].body)
                .unwrap()
                .room_list
                .into_iter()
                .map(|row| row.room_info.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(filter(0x1003, flag::INMATCH | 0x29010, 0), [2]);
        assert_eq!(filter(0x1003, flag::INMATCH | flag::ADVANCEDHERO_ENABLED, 0), [1]);
        assert_eq!(filter(0x1003, flag::INMATCH | flag::NEARLYGAMEOVER, 0), [3]);
        assert_eq!(filter(0, 0, 1), [1, 2, 3]);
        assert!(filter(0, 0, 0).is_empty());
    }

    #[test]
    fn a1fd_recording_and_other_bits_never_leak_into_search_or_quick_entry() {
        let mut z = svc("");
        let mut owner = player(&mut z, 10001, "Owner");
        let id = create(&mut z, &mut owner);
        let mut c = player(&mut z, 10002, "Guest");
        let r = quick();
        z.rooms.rooms.get_mut(&id).unwrap().settings = r.match_settings.clone();
        let plus = C2ZN_ReqSetPlayerMatchSettings { setting_flags: u32::MAX };
        send(&mut z, &mut c, C2ZN_ReqSetPlayerMatchSettings::CMD, &plus);
        let list = C2ZN_ReqSelectedRoomList { uin: c.uin.into(), ..Default::default() };
        let frames = send(&mut z, &mut c, C2ZN_ReqSelectedRoomList::CMD, &list);
        assert_eq!(ZN2C_ResSelectedRoomList::from_bytes(&frames[0].body).unwrap().room_count, 1);
        let offer = C2ZN_ReqSelectedRoomQuickly { mode_id: 2, map_id: 22, sub_mode_id: 4, flags: 0x3008, ..Default::default() };
        let frames = send(&mut z, &mut c, C2ZN_ReqSelectedRoomQuickly::CMD, &offer);
        assert_eq!(ZN2C_ResSelectedRoomQuickly::from_bytes(&frames[0].body).unwrap().room_info.room_info.id, id);
        let joined = enter(&mut z, &mut c, &r);
        assert_eq!(joined.room.room_id, id);
        assert_eq!(z.rooms.rooms[&id].settings, r.match_settings);
        assert_eq!(z.store.setting(c.uin).unwrap(), Some(plus));
        assert_eq!(z.store.setting::<C2ZN_ReqSetPlayerMatchSettings>(owner.uin).unwrap(), None);
    }
}
