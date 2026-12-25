//! PH GfxMovie_CreateRoom.CreateRoom, GfxMovie_MultiPlayerRoom and
//! TGGame.CheckMatchSettings. INFERRED: apply sender/UI constraints at
//! admission, use ZONE_FAIL_PARAM_ERROR for invalid tuples, ZONE_ERR_FAIL
//! for blocked edits, reply before fanout. PH does not expose zone policy.
use super::{Result, Room, ZoneService};
use af_catalog::match_rules::{MatchRules, Selection};
use af_proto::Message;
use af_proto::ids::err;
use af_proto::room::*;
use af_proto::room_extras::{ZN2C_ResSetMatchSettings, flag, result};
use af_tdr::frame::AppFrame;

// TGOnlineMultiGameRoom.RF_* and CreateRoom, OnThrowWeaponChange,
// OnMatchTypeChanged, SetThrowSelectedInfo. The last three controls
// (flash/smoke, dynamic balance, throwing) share one checkbox.
const FRIENDLY: u32 = 0x10;
const HEADSHOT: u32 = 0x100;
// RF_ARMOR_DISABLED (0x200) is hidden by both PH movies.
const NO_THIRD_VIEW: u32 = 0x400;
const NO_FLASH_SMOKE: u32 = 0x800;
const THROW: u32 = 0x1000;
const OBSERVER_CONTROL: u32 = 0x2000;
const HIDE_RED_NAME: u32 = 0x8000;
const BALANCE: u32 = 0x10000;
const DEATH_PLAYBACK: u32 = 0x20000;
const OBSERVERS: u32 = flag::SPECULATABLE | OBSERVER_CONTROL;
const LIVE: u32 =
    flag::INMATCH | flag::FULL | flag::LOCKED | flag::HALF_JOINGAME | flag::NEARLYGAMEOVER;

fn check(
    rules: &MatchRules,
    settings: &mut MatchSettings,
    fighters: u8,
    observers: u8,
    old: Option<&MatchSettings>,
) -> bool {
    // TGame.exe 0x153d008..0x153d332 and 0x152bc6e..0x152bcfd zero
    // the packet and write only the seven fields consumed by 0x15345d0.
    // NOT DERIVED: other MapString, RecodeType or LiveDelaySec paths.
    if !settings.map_string.is_empty() || settings.recode_type != 0 || settings.live_delay_sec != 0
    {
        return false;
    }
    let s = Selection {
        mode: settings.mode_id,
        sub: settings.sub_mode_id,
        map: settings.map_id,
        kind: settings.kind,
        value: settings.value,
        respawn: settings.respawn_time,
    };
    let Some(c) = rules.validate(s, fighters, observers, old.map(|o| o.mode_id)) else {
        return false;
    };
    let mut bits = settings.flags & !LIVE;
    // A11E has no password or capacity. The observer chooser exists only
    // on CreateRoom. Preserve it even when the sender omits these bits.
    if let Some(old) = old {
        bits = (bits & !OBSERVERS) | (old.flags & OBSERVERS);
    } else if (bits & flag::SPECULATABLE != 0) != (observers > 0) {
        return false;
    }
    // CreateRoom.SetUIDefaultValue starts JoinableSelect unchecked
    // (RF_HALFWAYJOIN set), including when the control is disabled.
    // OnMatchTypeChanged clears it on switching into a disabled mode.
    let halfway =
        c.halfway || old.is_none_or(|o| o.mode_id == s.mode && o.flags & flag::HALFWAYJOIN != 0);
    let mut allowed = HIDE_RED_NAME | THROW | OBSERVERS;
    for (enabled, bit) in [
        (c.friendly, FRIENDLY),
        (c.headshots, HEADSHOT),
        (c.third_view, NO_THIRD_VIEW),
        (halfway, flag::HALFWAYJOIN),
        (c.flash_smoke, NO_FLASH_SMOKE),
        (!c.flash_smoke && c.dynamic_balance, BALANCE),
        // OnMatchTypeChanged hides the BM checkbox without clearing it.
        (
            s.mode == 4097 || old.is_some_and(|o| o.flags & DEATH_PLAYBACK != 0),
            DEATH_PLAYBACK,
        ),
        (
            rules.is_pve(s.mode) && s.sub == 4099,
            flag::ADVANCEDHERO_ENABLED,
        ),
    ] {
        if enabled {
            allowed |= bit;
        }
    }
    if !c.throwing || c.flash_smoke || c.dynamic_balance {
        bits |= THROW;
    }
    // NOT DERIVED: no room UI grant for RF_AUTOBLANCE_ENABLED or
    // RF_REPLACE_ROUND_INGNORE_CONFIG_ENABLED. Never honor a round bypass.
    // NOT DERIVED: bCanSetDifficultTypeByPVEMap and bCanEnterSuperHeroRoom
    // test per-map pass records. No proven zone record-to-map mapping.
    if bits & !allowed != 0 {
        return false;
    }
    settings.flags = bits;
    true
}

impl ZoneService {
    // A10A -> A10B, then A105 on success. OnCreateRoomResult and
    // OnServerEnterRoom. Validate before leave_first to keep refusals atomic.
    pub(super) fn check_creation(
        &self,
        uin: u32,
        req: &mut ReqCreateMatchRoom,
    ) -> std::result::Result<(), u16> {
        if self.rooms.room_of(uin).is_some_and(|room| room.playing) {
            return Err(err::ZONE_FAIL);
        }
        // Catalog::load_dir requires DefaultEngine.ini. Item-only catalogs
        // have no PH tables and retain the existing synthetic room behavior.
        let Some(rules) = &self.catalog.match_rules else {
            return Ok(());
        };
        if req.name.is_empty() {
            return Err(result::ROOM_NAME_FAIL);
        }
        if !check(
            rules,
            &mut req.settings,
            req.fighter_capacity,
            req.observer_capacity,
            None,
        ) {
            return Err(err::ZONE_FAIL_PARAM_ERROR);
        }
        Ok(())
    }

    pub(super) fn set_room_settings(
        &mut self,
        uin: u32,
        ReqSetMatchSettings(mut proposed): ReqSetMatchSettings,
    ) -> Result<Vec<AppFrame>> {
        let Some(room) = self.rooms.room_of(uin) else {
            return Ok(vec![
                ZN2C_ResSetMatchSettings {
                    result: room_err::BADROOMID,
                    ..Default::default()
                }
                .frame()?,
            ]);
        };
        let id = room.id;
        let result = if !room.may_edit(uin) {
            err::ZONE_FAIL
        } else if let Some(rules) = &self.catalog.match_rules
            && !check(
                rules,
                &mut proposed,
                room.fighter_capacity,
                room.observer_capacity,
                Some(&room.settings),
            )
        {
            err::ZONE_FAIL_PARAM_ERROR
        } else {
            err::ZONE_SUCC
        };
        // A330 0x153633b installs the returned fields on failure, then
        // OnResSetMatchSettings corrects the host. A11F 0x15345d0 calls
        // OnRoomSettingsReturn on changes. Include the live lock/full bits.
        let current = if self.catalog.match_rules.is_some() {
            room.list_settings()
        } else {
            room.settings.clone()
        };
        if result != err::ZONE_SUCC {
            return Ok(vec![
                ZN2C_ResSetMatchSettings {
                    result,
                    match_settings: current,
                }
                .frame()?,
            ]);
        }
        let mut sent = proposed.clone();
        sent.flags |= current.flags & LIVE;
        let ack = ZN2C_ResSetMatchSettings {
            result,
            match_settings: sent.clone(),
        }
        .frame()?;
        let notice = NtfSetMatchSettings(sent).frame()?;
        // SetCampRoleRule + TGUI_Movies.MultiPlayerRoom.SetCamp change
        // camp controls in place. NOT DERIVED: no A10F reseating or A112
        // ready reset in the A11F handler. Preserve both seat banks/states.
        self.rooms
            .rooms
            .get_mut(&id)
            .expect("indexed room")
            .settings = proposed;
        self.rooms.notify(id, Some(uin), &notice);
        Ok(vec![ack, notice])
    }

    // GfxMovie_MultiPlayerRoom.UpdatePlayerState, ReadyGame, ReadySpector,
    // OnTimerStartGame. A110/111 have no payload (0x152b7b4/0x152b864).
    // INFERRED: keep second-press cancellation and ignore unavailable actions.
    // A112 OnPlayerReady updates the local and remote seat displays.
    pub(super) fn ready_in_room(&mut self, uin: u32, cmd: u16) -> Result<Vec<AppFrame>> {
        let Some(&id) = self.rooms.by_uin.get(&uin) else {
            return Ok(vec![]);
        };
        let room = self.rooms.rooms.get_mut(&id).expect("indexed room");
        let member = room.member(uin).expect("indexed member");
        let fight = cmd == cmd::REQ_SETREADYTOMATCH;
        if room.playing
            || room.owner == uin
            || member.state == player::STATE_IN_MATCH
            || room.is_fighter(member.seat) != fight
        {
            return Ok(vec![]);
        }
        let want = if fight {
            player::STATE_READY_TO_MATCH
        } else {
            super::STATE_READY_TO_OBSERVE
        };
        let ready_state = if member.state == want {
            player::STATE_UNREADY
        } else {
            want
        };
        let ntf = NtfSetReady {
            seat_index: member.seat,
            ready_state,
        }
        .frame()?;
        room.member_mut(uin).expect("indexed member").state = ready_state;
        self.rooms.notify(id, Some(uin), &ntf);
        Ok(vec![ntf])
    }

    // TGame.exe 0x152b59b, RequestChangeCamp, RequestChangeToSpectator
    // (ECAMP_REBEL=0, REGULAR=1, OBSERVER=2), OnPlayerChangeCamp.
    pub(super) fn change_camp(
        &mut self,
        uin: u32,
        ReqChangeMatchRoomCamp(camp): ReqChangeMatchRoomCamp,
    ) -> Result<Vec<AppFrame>> {
        let no_camp = self.catalog.match_rules.as_ref().is_some_and(|rules| {
            self.rooms
                .room_of(uin)
                .is_some_and(|room| rules.no_camp(room.settings.mode_id, room.settings.sub_mode_id))
        });
        let (code, notice) = self.edit_room(uin, |room| {
            let target = match camp {
                0 | 1 if !no_camp => Seat::Camp(camp),
                2 => Seat::Observer,
                _ => return Ok((err::ZONE_FAIL, None)),
            };
            room.move_member(uin, target)
        })?;
        let mut frames = vec![ResChangeMatchRoomCamp(code).frame()?];
        frames.extend(notice);
        Ok(frames)
    }

    // A601 0x152bdd5, OnChangeToFightModel / OnChangeToWatchModel.
    pub(super) fn change_play_mode(
        &mut self,
        uin: u32,
        mode: i16,
    ) -> Result<(u16, Option<AppFrame>)> {
        self.edit_room(uin, |room| {
            let target = match mode {
                0 => Seat::Fighter,
                1 => Seat::Observer,
                _ => return Ok((err::ZONE_FAIL, None)),
            };
            room.move_member(uin, target)
        })
    }
}

enum Seat {
    Camp(u8),
    Fighter,
    Observer,
}

impl Room {
    // RequestRoomSettingsChange, RefreshHostGameSetting, OnChangeRoomNameClicked.
    pub(super) fn may_edit(&self, uin: u32) -> bool {
        self.owner == uin
            && !self.playing
            && self
                .member(uin)
                .is_some_and(|m| m.state != player::STATE_IN_MATCH)
    }

    // CheckCampPlayerCount disables moves for both ready states. A10F
    // (0x1533ae0 -> 0x152b690) is the move, not the result packet.
    // INFERRED: first free, repeated selection succeeds without fanout,
    // ROOM_PLAYMODE_FULL on exhaustion. No moves during an active match.
    fn move_member(&mut self, uin: u32, target: Seat) -> Result<(u16, Option<AppFrame>)> {
        let member = self.member(uin).expect("indexed member");
        if self.playing || member.state != player::STATE_UNREADY {
            return Ok((err::ZONE_FAIL, None));
        }
        let old_seat = member.seat;
        let new = match target {
            Seat::Camp(c) if !self.camp_seats(c).contains(&old_seat) => {
                self.free_in(self.camp_seats(c))
            }
            Seat::Fighter if !self.is_fighter(old_seat) => self.free_fighter(),
            Seat::Observer if self.is_fighter(old_seat) => self.free_observer(),
            _ => return Ok((err::ZONE_SUCC, None)),
        };
        let Some(new_seat) = new else {
            return Ok((result::ROOM_PLAYMODE_FULL, None));
        };
        let frame = NtfChangeMatchRoomCamp { old_seat, new_seat }.frame()?;
        self.member_mut(uin).expect("indexed member").seat = new_seat;
        Ok((err::ZONE_SUCC, Some(frame)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lobby::Client;
    use crate::rooms::tests::{cmds, player, send, svc};
    use af_proto::TdrStruct;
    use af_proto::room_extras::{
        C2ZN_ReqChangePlayMode, C2ZN_ReqRenameMatchRoom, ZN2C_ResChangePlayMode,
        ZN2C_ResRenameMatchRoom,
    };
    use std::path::PathBuf;

    fn ph() -> Option<ZoneService> {
        let dir = std::env::var_os("AF_PH_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/mnt/media/AssaultFirePH/TGame/Config"));
        if !dir.is_dir() {
            return None;
        }
        let mut z = svc("");
        let engine = af_catalog::decrypt(
            &std::fs::read(dir.join("DefaultEngine.ini")).unwrap(),
            "DefaultEngine.ini",
        )
        .unwrap();
        z.catalog.match_rules = Some(MatchRules::parse(&engine).unwrap());
        Some(z)
    }

    fn team() -> ReqCreateMatchRoom {
        ReqCreateMatchRoom {
            name: "PH".into(),
            password: "pw".into(),
            fighter_capacity: 8,
            observer_capacity: 2,
            settings: MatchSettings {
                mode_id: 4098,
                map_id: 3,
                kind: 3,
                value: 100,
                respawn_time: 5,
                flags: OBSERVERS | flag::HALFWAYJOIN,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    fn individual() -> MatchSettings {
        MatchSettings {
            mode_id: 4100,
            map_id: 17,
            sub_mode_id: 8192,
            kind: 1,
            value: 8,
            respawn_time: 3,
            ..Default::default()
        }
    }
    fn change(z: &mut ZoneService, c: &mut Client, s: MatchSettings) -> Vec<AppFrame> {
        send(z, c, cmd::REQ_SETMATCHSETTINGS, &ReqSetMatchSettings(s))
    }
    fn enter(z: &mut ZoneService, c: &mut Client, id: u64) -> MatchRoomInfo {
        let out = send(
            z,
            c,
            cmd::REQ_ENTERMATCHROOMBYID,
            &ReqEnterMatchRoomById {
                room_id: id,
                password: "pw".into(),
                ..Default::default()
            },
        );
        ResEnterMatchRoom::from_bytes(&out[0].body).unwrap().room
    }
    fn setup(z: &mut ZoneService) -> (Client, Client, u64) {
        let mut a = player(z, 10001, "Ana");
        let mut b = player(z, 10002, "Ben");
        let out = send(z, &mut a, cmd::REQ_CREATEMATCHROOM, &team());
        assert_eq!(cmds(&out), [0xa10b, 0xa105]);
        let room = ResEnterMatchRoom::from_bytes(&out[1].body).unwrap().room;
        assert_ne!(room.settings.flags & flag::LOCKED, 0);
        assert_eq!(enter(z, &mut b, room.room_id).settings, room.settings);
        z.rooms.take_outbox(a.uin);
        (a, b, room.room_id)
    }

    #[test]
    fn refused_creates_and_changes_leave_the_room_intact() {
        let Some(mut z) = ph() else { return };
        let (mut a, mut b, id) = setup(&mut z);
        let before = z.rooms.room_of(a.uin).unwrap().info();
        let nameless = ReqCreateMatchRoom {
            name: String::new(),
            ..team()
        };
        let refused = send(&mut z, &mut a, cmd::REQ_CREATEMATCHROOM, &nameless);
        assert_eq!(
            ResCreateMatchRoom::from_bytes(&refused[0].body).unwrap().0,
            result::ROOM_NAME_FAIL
        );
        let mut bad = team();
        bad.settings.map_id = 2;
        for req in [
            bad,
            ReqCreateMatchRoom {
                fighter_capacity: 0,
                ..team()
            },
            ReqCreateMatchRoom {
                observer_capacity: 0,
                ..team()
            },
            ReqCreateMatchRoom {
                observer_capacity: 9,
                ..team()
            },
        ] {
            let out = send(&mut z, &mut a, cmd::REQ_CREATEMATCHROOM, &req);
            assert_eq!(cmds(&out), [0xa10b]);
            assert_eq!(
                ResCreateMatchRoom::from_bytes(&out[0].body).unwrap().0,
                err::ZONE_FAIL_PARAM_ERROR
            );
        }
        for s in [
            MatchSettings {
                value: 9,
                ..individual()
            },
            MatchSettings {
                flags: FRIENDLY,
                ..individual()
            },
            MatchSettings {
                flags: 0x200000,
                ..individual()
            },
            MatchSettings {
                live_delay_sec: 3,
                ..individual()
            },
            MatchSettings {
                recode_type: 1,
                ..individual()
            },
            MatchSettings {
                map_string: "unknown".into(),
                ..individual()
            },
            MatchSettings {
                mode_id: 8193,
                map_id: 7,
                sub_mode_id: 4097,
                ..Default::default()
            },
        ] {
            let out = change(&mut z, &mut a, s);
            assert_eq!(cmds(&out), [0xa330]);
            let res = ZN2C_ResSetMatchSettings::from_bytes(&out[0].body).unwrap();
            assert_eq!(res.result, err::ZONE_FAIL_PARAM_ERROR);
            assert_eq!(res.match_settings, before.settings);
        }
        let out = change(&mut z, &mut b, individual());
        let res = ZN2C_ResSetMatchSettings::from_bytes(&out[0].body).unwrap();
        assert_eq!(
            (res.result, res.match_settings),
            (err::ZONE_FAIL, before.settings.clone())
        );
        assert_eq!(z.rooms.room_of(a.uin).unwrap().info(), before);
        assert_eq!(z.rooms.room_of(b.uin).unwrap().id, id);
        assert!(z.rooms.take_outbox(a.uin).is_empty() && z.rooms.take_outbox(b.uin).is_empty());
    }

    fn ready(z: &mut ZoneService, c: &mut Client, cmd: u16) -> Vec<AppFrame> {
        z.handle_client(
            c,
            &af_tdr::frame::ClientFrame {
                seq: 1,
                frame: AppFrame::zone(cmd, vec![]),
            },
        )
        .unwrap()
    }

    #[test]
    fn settings_fanout_snapshots_and_camp_presentation() {
        let Some(mut z) = ph() else { return };
        let (mut a, mut b, id) = setup(&mut z);
        let mut c = player(&mut z, 10003, "Cy");
        let moved = send(
            &mut z,
            &mut b,
            cmd::REQ_CHANGEMATCHROOMCAMP,
            &ReqChangeMatchRoomCamp(0),
        );
        assert_eq!(cmds(&moved), [0xa10e, 0xa10f]);
        assert_eq!(z.rooms.take_outbox(a.uin), moved[1..]);
        assert!(ready(&mut z, &mut a, cmd::REQ_SETREADYTOMATCH).is_empty());
        assert!(ready(&mut z, &mut b, crate::rooms::REQ_SETREADYTOOBSERVE).is_empty());
        let notify = ready(&mut z, &mut b, cmd::REQ_SETREADYTOMATCH);
        assert_eq!(cmds(&notify), [0xa112]);
        assert_eq!(z.rooms.take_outbox(a.uin), notify);
        let out = change(&mut z, &mut a, individual());
        assert_eq!(cmds(&out), [0xa330, 0xa11f]);
        assert_eq!(z.rooms.take_outbox(b.uin), out[1..]);
        assert!(z.rooms.take_outbox(c.uin).is_empty());
        let sent = NtfSetMatchSettings::from_bytes(&out[1].body).unwrap().0;
        let res = ZN2C_ResSetMatchSettings::from_bytes(&out[0].body).unwrap();
        assert_eq!(
            (res.result, res.match_settings),
            (err::ZONE_SUCC, sent.clone())
        );
        assert_eq!(
            sent.flags,
            flag::LOCKED | flag::HALF_JOINGAME | OBSERVERS | THROW
        );
        let room = z.rooms.room_of(a.uin).unwrap();
        assert_eq!(room.password, "pw");
        assert_eq!((room.fighter_capacity, room.observer_capacity), (8, 2));
        let member = room.member(b.uin).unwrap();
        assert_eq!(
            (member.seat, member.state),
            (16, player::STATE_READY_TO_MATCH)
        );
        let list = send(
            &mut z,
            &mut c,
            cmd::REQ_MATCHROOMLIST,
            &ReqMatchRoomList {
                room_count: 10,
                ..Default::default()
            },
        );
        assert_eq!(cmds(&list), [0xa102]);
        assert_eq!(
            ResMatchRoomList::from_bytes(&list[0].body).unwrap().rooms[0].settings,
            sent
        );
        assert_eq!(enter(&mut z, &mut c, id).settings, sent);
        let move_camp = |z: &mut ZoneService, c: &mut Client| {
            send(
                z,
                c,
                cmd::REQ_CHANGEMATCHROOMCAMP,
                &ReqChangeMatchRoomCamp(0),
            )
        };
        let denied = move_camp(&mut z, &mut a);
        assert_eq!(
            ResChangeMatchRoomCamp::from_bytes(&denied[0].body)
                .unwrap()
                .0,
            err::ZONE_FAIL
        );
        z.rooms.take_outbox(b.uin);
        let back = change(&mut z, &mut a, team().settings);
        assert_eq!(z.rooms.take_outbox(b.uin), back[1..]);
        assert_eq!(z.rooms.take_outbox(c.uin), back[1..]);
        assert_eq!(cmds(&move_camp(&mut z, &mut a)), [0xa10e, 0xa10f]);
    }

    #[test]
    fn observer_ready_and_active_room_guards() {
        let Some(mut z) = ph() else { return };
        let (mut a, mut b, id) = setup(&mut z);
        let camp = |z: &mut ZoneService, c: &mut Client, n| {
            send(
                z,
                c,
                cmd::REQ_CHANGEMATCHROOMCAMP,
                &ReqChangeMatchRoomCamp(n),
            )
        };
        let play = |z: &mut ZoneService, c: &mut Client, n| {
            send(
                z,
                c,
                C2ZN_ReqChangePlayMode::CMD,
                &C2ZN_ReqChangePlayMode { play_mode: n },
            )
        };
        assert_eq!(cmds(&camp(&mut z, &mut b, 3)), [0xa10e]);
        let out = camp(&mut z, &mut b, 2);
        let moved = NtfChangeMatchRoomCamp::from_bytes(&out[1].body).unwrap();
        assert_eq!((moved.old_seat, moved.new_seat), (1, 4));
        for (cmd, state, seat) in [
            (
                crate::rooms::REQ_SETREADYTOOBSERVE,
                crate::rooms::STATE_READY_TO_OBSERVE,
                4,
            ),
            (cmd::REQ_SETREADYTOMATCH, player::STATE_READY_TO_MATCH, 1),
        ] {
            let ntf = ready(&mut z, &mut b, cmd);
            assert_eq!(
                NtfSetReady::from_bytes(&ntf[0].body).unwrap(),
                NtfSetReady {
                    seat_index: seat,
                    ready_state: state
                }
            );
            assert_eq!(cmds(&camp(&mut z, &mut b, 0)), [0xa10e]);
            assert_eq!(cmds(&play(&mut z, &mut b, i16::from(seat == 1))), [0xa602]);
            let reset = ready(&mut z, &mut b, cmd);
            assert_eq!(
                NtfSetReady::from_bytes(&reset[0].body).unwrap().ready_state,
                player::STATE_UNREADY
            );
            if seat == 4 {
                assert_eq!(cmds(&play(&mut z, &mut b, 0)), [0xa602, 0xa10f]);
            }
        }
        z.rooms.rooms.get_mut(&id).unwrap().playing = true;
        assert!(ready(&mut z, &mut b, cmd::REQ_SETREADYTOMATCH).is_empty());
        assert_eq!(
            cmds(&send(&mut z, &mut a, cmd::REQ_CREATEMATCHROOM, &team())),
            [0xa10b]
        );
        let out = change(&mut z, &mut a, individual());
        let res = ZN2C_ResSetMatchSettings::from_bytes(&out[0].body).unwrap();
        assert_eq!(res.result, err::ZONE_FAIL);
        assert_ne!(res.match_settings.flags & flag::INMATCH, 0);
        let out = send(
            &mut z,
            &mut a,
            C2ZN_ReqRenameMatchRoom::CMD,
            &C2ZN_ReqRenameMatchRoom {
                new_room_name: "new".into(),
            },
        );
        assert_eq!(
            ZN2C_ResRenameMatchRoom::from_bytes(&out[0].body)
                .unwrap()
                .result,
            err::ZONE_FAIL
        );
        assert_eq!(z.rooms.room_of(a.uin).unwrap().name, "PH");
        let out = play(&mut z, &mut a, 1);
        assert_eq!(
            ZN2C_ResChangePlayMode::from_bytes(&out[0].body)
                .unwrap()
                .result,
            err::ZONE_FAIL
        );
        assert_eq!(cmds(&camp(&mut z, &mut a, 0)), [0xa10e]);
    }

    #[test]
    fn ph_capacity_changes_require_a_new_room() {
        let Some(mut z) = ph() else { return };
        let mut host = player(&mut z, 10001, "Ana");
        let req = ReqCreateMatchRoom {
            fighter_capacity: 16,
            observer_capacity: 2,
            ..team()
        };
        let created = send(&mut z, &mut host, cmd::REQ_CREATEMATCHROOM, &req);
        assert_eq!(cmds(&created), [0xa10b, 0xa105]);
        let before = z.rooms.room_of(host.uin).unwrap().info();
        let denied = change(&mut z, &mut host, individual());
        assert_eq!(cmds(&denied), [0xa330]);
        assert_eq!(
            ZN2C_ResSetMatchSettings::from_bytes(&denied[0].body)
                .unwrap()
                .match_settings,
            before.settings
        );
        let mut edit = req.settings;
        edit.map_id = 19;
        edit.flags = flag::FULL | flag::INMATCH | flag::NEARLYGAMEOVER;
        let out = change(&mut z, &mut host, edit);
        assert_eq!(cmds(&out), [0xa330, 0xa11f]);
        let after = z.rooms.room_of(host.uin).unwrap().info();
        assert_eq!(
            (
                after.fighter_capacity,
                after.observer_capacity,
                after.settings.map_id
            ),
            (16, 2, 19)
        );
        assert_eq!(
            after.settings.flags,
            flag::LOCKED | flag::HALF_JOINGAME | OBSERVERS
        );
        assert_eq!(after.players, before.players);
    }

    #[test]
    fn ph_controls_and_server_flags() {
        let Some(z) = ph() else { return };
        let rules = z.catalog.match_rules.unwrap();
        let valid = |mut s: MatchSettings, f| check(&rules, &mut s, f, 0, None).then_some(s.flags);
        let bm = MatchSettings {
            mode_id: 4097,
            map_id: 2,
            kind: 2,
            value: 7,
            ..Default::default()
        };
        let flags = FRIENDLY | NO_THIRD_VIEW | flag::HALFWAYJOIN | DEATH_PLAYBACK | HIDE_RED_NAME;
        assert_eq!(
            valid(
                MatchSettings {
                    flags: flags | LIVE,
                    ..bm.clone()
                },
                8
            ),
            Some(flags | THROW)
        );
        for flags in [
            0x200,
            HEADSHOT,
            BALANCE,
            NO_FLASH_SMOKE,
            flag::ADVANCEDHERO_ENABLED,
            0x100000,
            0x80000000,
        ] {
            assert!(
                valid(
                    MatchSettings {
                        flags,
                        ..bm.clone()
                    },
                    8
                )
                .is_none()
            );
        }
        assert!(
            valid(
                MatchSettings {
                    mode_id: 516,
                    map_id: 39,
                    kind: 2,
                    value: 9,
                    flags: NO_FLASH_SMOKE,
                    ..Default::default()
                },
                8
            )
            .is_some()
        );
        assert!(
            valid(
                MatchSettings {
                    mode_id: 36865,
                    map_id: 93,
                    sub_mode_id: 4098,
                    kind: 3,
                    value: 10,
                    flags: HEADSHOT | flag::HALFWAYJOIN,
                    ..Default::default()
                },
                2
            )
            .is_some()
        );
        for (sub, ok) in [(4099, true), (4098, false)] {
            let s = MatchSettings {
                mode_id: 8193,
                map_id: 7,
                sub_mode_id: sub,
                flags: flag::ADVANCEDHERO_ENABLED,
                ..Default::default()
            };
            assert_eq!(valid(s, 4).is_some(), ok);
        }
    }
}
