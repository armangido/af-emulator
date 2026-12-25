//! PH match launch. A105/A11F install MatchSettings before travel. A114 has
//! only Result, A11A/A116 add GameServerInfo (TGame.exe 0x1533ddd, 0x1533ed5,
//! 0x15341d0). TGOnlineMultiGameRoom opens SAP with player options only.
//! NOT DERIVED: transport for the full native room update, GM privileges,
//! progression/score gates and DS progress updates. Use stored flags only.

use super::*;
use af_proto::ds2dsm::GameSettings;
use af_proto::room::launch::{
    C2ZN_ReqSetReadyToMatch, C2ZN_ReqSetReadyToObserve, C2ZN_ReqStartMatch,
};
use af_proto::room_extras::{flag, result};

// 0x1504fb0 HandleMessage_UpdateRoomSettings reads the packed MatchSettings
// at +9. Jump table 0x150527c selects one limit. 0x1504f04 reads exactly
// these four i32s from DSM after UniqueID. TGGame.CheckMatchSettingsRule,
// TGIndMatch/TGTeamMatch.UpdateGameSpecificSettings: minutes, seconds.
// INFERRED: use the same conversion for DSM, whose wire omits RuleType.
pub(crate) fn rules(s: &MatchSettings) -> Option<GameSettings> {
    // INFERRED: retain DSM's negative-input rejection for both transports.
    // Room validation owns the allowed combinations and their config ranges.
    if s.respawn_time < 0 || s.value < 0 {
        return None;
    }
    let mut game = GameSettings {
        respawn_time: s.respawn_time.into(),
        ..Default::default()
    };
    match s.kind {
        0 if s.value == 0 => (),
        // Fallbacks at 0x15050eb and 0x1505153. A nonpositive kill goal
        // takes the fatal path at 0x150518b. Never forward that case.
        1 => game.time_limit = if s.value == 0 { 10 } else { s.value.into() },
        2 => game.target_rounds = if s.value == 0 { 9 } else { s.value.into() },
        3 if s.value > 0 => game.target_kills = s.value.into(),
        _ => return None,
    }
    Some(game)
}

// 0x15051a9..0x1505227 packs TGGame.GameSpecificSettings's eight bools
// in declaration order. Only bCanUseThrowWeapon is inverted.
fn options(flags: u32) -> u8 {
    let bits = [
        0x10, 0x1000, 0x800, 0x100, 0x200, 0x10000, 0x100000, 0x200000,
    ];
    bits.iter().enumerate().fold(0, |out, (i, mask)| {
        out | (u8::from((flags ^ 0x800) & mask != 0) << i)
    })
}

impl Room {
    pub(super) fn ticket_room(&self) -> Option<tickets::Room> {
        let s = &self.settings;
        Some(tickets::Room {
            mode: s.mode_id,
            map: s.map_id,
            flags: s.flags,
            max: self.fighter_capacity,
            sub_mode: s.sub_mode_id,
            rule_type: s.kind,
            rule_value: s.value,
            game: rules(s)?,
            options: options(s.flags),
        })
    }

    fn pve(&self) -> bool {
        // TGOnlineMultiGameRoom.IsPVEGame and PH DefaultEngine.ini
        // TGOtherPVEModeIdArrayMappings.ModeIdArray = (259).
        self.settings.mode_id & 0x2000 != 0 || self.settings.mode_id == 259
    }

    pub(super) fn observation_enabled(&self) -> bool {
        // GfxMovie_CreateRoom.CreateRoom always sets 0x2000. Only the
        // checkbox sets RF_SPECULATABLE, read by MultiPlayerRoom.SetRoomInfoShow.
        self.settings.flags & flag::SPECULATABLE != 0 && self.observer_capacity > 0
    }

    fn role_allowed(&self, observe: bool) -> bool {
        !observe || (self.observation_enabled() && self.observers() <= self.observer_capacity)
    }

    fn halfway(&self, observe: bool) -> bool {
        // TGOnlineChannelController.bCanEnterRoom: the host veto comes first.
        // INFERRED: when the game gate closes in PvE, the remaining
        // spectator slots allow observers only. Recheck at A115 as well.
        let flags = self.settings.flags;
        flags & flag::HALFWAYJOIN != 0
            && (flags & flag::HALF_JOINGAME != 0 || (observe && self.pve()))
    }

    pub(super) fn entry_seat(&self) -> std::result::Result<i16, u16> {
        // GfxMovie_ChanelRoomList.OnServerEnterRoom handles 403. Password
        // admission happens in join_room before reserving a seat.
        if self.playing && !self.halfway(false) {
            if self.halfway(true)
                && let Some(seat) = self.free_observer()
            {
                return Ok(seat);
            }
            return Err(room_err::ROOM_FORBID_HALF_JOIN);
        }
        self.free_fighter()
            .or_else(|| self.free_observer())
            .ok_or(room_err::ROOM_FULL)
    }

    fn launch_roster(&self) -> std::result::Result<Vec<u32>, u16> {
        // TGOnlineDelegateHandler_NotifyStartMatch opens only for the owner
        // or a ready member. GfxMovie_MultiPlayerRoom.bCanStartWatchMatch
        // requires a ready fighter when the owner watches.
        let mut roster = Vec::new();
        let mut fighter = false;
        for m in &self.members {
            let observe = !self.is_fighter(m.seat);
            let ready = if observe {
                player::STATE_READY_TO_OBSERVE
            } else {
                player::STATE_READY_TO_MATCH
            };
            if self.owner == m.uin || m.state == ready {
                if !self.role_allowed(observe) {
                    return Err(result::ROOM_PLAYMODE_FULL);
                }
                fighter |= !observe;
                roster.push(m.uin);
            } else if !observe && self.pve() {
                // GfxMovie_MultiPlayerRoom.CanStartMatch excludes unready
                // PvE fighters. INFERRED: use the PvE ready-count error.
                return Err(room_err::GAME_READY_COUNT_NOT_BALANCED);
            } else if m.state != player::STATE_UNREADY {
                // INFERRED: reject a stale ready role after a seat change.
                return Err(err::ZONE_FAIL);
            }
        }
        if !fighter {
            return Err(room_err::GAME_NO_PLAYER_READY_TO_FIGHT);
        }
        Ok(roster)
    }
}

impl ZoneService {
    pub(super) fn ready_for_match(&mut self, uin: u32, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        // ReadyGame / ReadySpector and 0x152b864. Watch while playing
        // sends JoinMatch(1) instead. A112 is a notice, no failure field.
        let observe = req.frame.cmd == REQ_SETREADYTOOBSERVE;
        let want = if observe {
            decode::<C2ZN_ReqSetReadyToObserve>(&req.frame.body)?;
            player::STATE_READY_TO_OBSERVE
        } else {
            decode::<C2ZN_ReqSetReadyToMatch>(&req.frame.body)?;
            player::STATE_READY_TO_MATCH
        };
        let Some(&id) = self.rooms.by_uin.get(&uin) else {
            return Ok(vec![]);
        };
        let room = self.rooms.rooms.get_mut(&id).expect("indexed room");
        let Some(m) = room.member(uin) else {
            return Ok(vec![]);
        };
        // GfxMovie_MultiPlayerRoom.UpdatePlayerState: the owner starts instead
        // of readying, and an in-match seat has no ready buttons.
        if room.playing
            || room.owner == uin
            || m.state == player::STATE_IN_MATCH
            || observe == room.is_fighter(m.seat)
            || !room.role_allowed(observe)
        {
            return Ok(vec![]);
        }
        // INFERRED: retain toggle and room broadcast. OnPlayerReady
        // displays PS_UNREADYTOMATCH, PS_READYTOMATCH or PS_READYTOOBSERVE.
        let m = room.member_mut(uin).unwrap();
        m.state = if m.state == want {
            player::STATE_UNREADY
        } else {
            want
        };
        let frame = NtfSetReady {
            seat_index: m.seat,
            ready_state: m.state,
        }
        .frame()?;
        self.rooms.notify(id, Some(uin), &frame);
        Ok(vec![frame])
    }

    pub(super) fn start_match(&mut self, uin: u32, body: &[u8]) -> Result<Vec<AppFrame>> {
        // OnlineRequest_StartMatch 0x152b95b. INFERRED: preserve A114
        // before A11A and send no duplicate allocation for a playing room.
        decode::<C2ZN_ReqStartMatch>(body)?;
        let Some(room) = self.rooms.room_of(uin).filter(|r| r.owner == uin) else {
            return Ok(vec![ResStartMatch(room_err::BADROOMID).frame()?]);
        };
        if room.playing {
            return Ok(vec![ResStartMatch(err::ZONE_FAIL).frame()?]);
        }
        let id = room.id;
        let roster = match room.launch_roster() {
            Ok(players) => players,
            Err(result) => {
                // NotifyStartMatch displays the ready-count and no-fighter
                // messages. INFERRED: report a rejected start to the host only.
                return Ok(vec![
                    ResStartMatch(result).frame()?,
                    NtfStartMatch {
                        result,
                        ds: GameServerInfo::default(),
                    }
                    .frame()?,
                ]);
            }
        };
        let Some(infos) = self
            .ds_info()
            .and_then(|ds| self.ds_for_players(id, &roster, true, &ds))
        else {
            return Ok(vec![ResStartMatch(room_err::CANNOT_FIND_DSAGENT).frame()?]);
        };
        let room = self.rooms.rooms.get_mut(&id).expect("indexed room");
        room.playing = true;
        let mut out = vec![ResStartMatch(err::ZONE_SUCC).frame()?];
        let mut peers = Vec::new();
        for m in &mut room.members {
            // GfxMovie_MultiPlayerRoom.OnStartMatch puts unready seats on
            // Join/Watch. INFERRED: send the notice without a DS credential
            // for those seats until A115 actually admits them.
            let ds = if let Some((_, info)) = infos.iter().find(|(u, _)| *u == m.uin) {
                m.state = player::STATE_IN_MATCH;
                info.clone()
            } else {
                GameServerInfo::default()
            };
            let frame = NtfStartMatch {
                result: err::ZONE_SUCC,
                ds,
            }
            .frame()?;
            if m.uin == uin {
                out.push(frame)
            } else {
                peers.push((m.uin, frame))
            }
        }
        for (peer, frame) in peers {
            self.rooms.push(peer, frame);
        }
        Ok(out)
    }

    pub(super) fn join_match(&mut self, uin: u32, req: ReqJoinMatch) -> Result<Vec<AppFrame>> {
        // TGame.exe 0x152bad5..0x152baea writes PlayMode only. OnJoinGame
        // uses 0 for a fighter, ReadySpector uses 1 for an observer. The
        // password was checked at room entry, never supplied by A115.
        let refuse = |result| {
            Ok(vec![
                ResJoinMatch {
                    result,
                    ds: GameServerInfo::default(),
                }
                .frame()?,
            ])
        };
        let Some(room) = self.rooms.room_of(uin).filter(|r| r.playing) else {
            return refuse(room_err::BADROOMID);
        };
        let m = room.member(uin).expect("indexed room member");
        let observe = !room.is_fighter(m.seat);
        if req.0 != i16::from(observe) || !room.role_allowed(observe) {
            // INFERRED: do not change seats through JoinMatch.
            return refuse(result::ROOM_PLAYMODE_FULL);
        }
        // INFERRED: an already active seat retrying the same travel is
        // not a new arrival. TGOnlineDelegateHandler_JoinMatch handles 414.
        if m.state != player::STATE_IN_MATCH && !room.halfway(observe) {
            return refuse(room_err::GAME_FORBID_HALF_JOINGAME);
        }
        let id = room.id;
        let Some((_, ds)) = self
            .ds_info()
            .and_then(|ds| self.ds_for_players(id, &[uin], false, &ds))
            .and_then(|mut v| v.pop())
        else {
            return refuse(room_err::CANNOT_FIND_DSAGENT);
        };
        self.rooms
            .rooms
            .get_mut(&id)
            .unwrap()
            .member_mut(uin)
            .unwrap()
            .state = player::STATE_IN_MATCH;
        Ok(vec![
            ResJoinMatch {
                result: err::ZONE_SUCC,
                ds,
            }
            .frame()?,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rooms::tests::{cmds, create, player, send, svc};
    use af_proto::friend::{
        C2ZN_ReqInviteLocalPlayer, C2ZN_ReqTraceEnterMatchRoom, ZN2C_ResTraceEnterMatchRoom,
    };

    const OPEN: u32 = flag::HALFWAYJOIN | flag::HALF_JOINGAME;
    const DS: &str = "[dedicated_server]\nenabled=true\nhost='127.0.0.1'\nport=7790\n";

    fn setup(flags: u32) -> (ZoneService, Client, Client, u64) {
        let mut z = svc(DS);
        let mut a = player(&mut z, 10001, "Ana");
        let b = player(&mut z, 10002, "Ben");
        let id = create(&mut z, &mut a);
        z.rooms.rooms.get_mut(&id).unwrap().settings.flags = flags;
        (z, a, b, id)
    }

    fn start(z: &mut ZoneService, a: &mut Client) -> Vec<AppFrame> {
        send(z, a, cmd::REQ_STARTMATCH, &C2ZN_ReqStartMatch::default())
    }

    fn join(z: &mut ZoneService, b: &mut Client, role: i16) -> ResJoinMatch {
        let frames = send(z, b, cmd::REQ_JOINMATCH, &ReqJoinMatch(role));
        assert_eq!(cmds(&frames), [0xa116]);
        let answer = ResJoinMatch::from_bytes(&frames[0].body).unwrap();
        if answer.result != err::ZONE_SUCC {
            assert_eq!(answer.ds, GameServerInfo::default());
        }
        answer
    }

    #[test]
    fn native_flag_projection_preserves_polarity_and_ignores_room_state() {
        assert_eq!(options(0), 4);
        for (flag, changed) in [
            (0x10, 1),
            (0x1000, 2),
            (0x800, 4),
            (0x100, 8),
            (0x200, 16),
            (0x10000, 32),
            (0x100000, 64),
            (0x200000, 128),
        ] {
            assert_eq!(options(flag), 4 ^ changed);
        }
        assert_eq!(
            options(OPEN | flag::SPECULATABLE | flag::LOCKED | flag::INMATCH),
            4
        );
        assert_eq!(options(u32::MAX), 251);
    }

    #[test]
    fn limit_fallbacks_and_unsupported_rules() {
        let project = |kind, value| {
            rules(&MatchSettings {
                kind,
                value,
                ..Default::default()
            })
        };
        assert_eq!(project(1, 0).unwrap().time_limit, 10);
        assert_eq!(project(2, 0).unwrap().target_rounds, 9);
        assert!(project(3, 0).is_none());
        assert!(project(4, 9).is_none());
    }

    #[test]
    fn ticket_uses_final_settings_and_only_travelling_seats() {
        let (port, server) = crate::tickets::tests::fake_server("the-right-secret-1", 2);
        let mut z = svc(&format!(
            "{DS}secret='the-right-secret-1'\nlobby_port={port}\n"
        ));
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let id = create(&mut z, &mut a);
        let settings = MatchSettings {
            mode_id: 4098,
            map_id: 75,
            sub_mode_id: 5,
            kind: 1,
            value: 8,
            respawn_time: 3,
            flags: OPEN | 0x1000,
            ..Default::default()
        };
        send(
            &mut z,
            &mut a,
            cmd::REQ_SETMATCHSETTINGS,
            &ReqSetMatchSettings(settings),
        );
        z.join_room(b.uin, "Ben".into(), id, Some("")).unwrap();
        assert_eq!(cmds(&start(&mut z, &mut a)), [0xa114, 0xa11a]);
        let notice = z.rooms.take_outbox(b.uin);
        assert_eq!(cmds(&notice), [0xa11a]);
        assert_eq!(
            NtfStartMatch::from_bytes(&notice[0].body).unwrap().ds,
            GameServerInfo::default()
        );
        assert_eq!(
            z.rooms.room_of(b.uin).unwrap().member(b.uin).unwrap().state,
            player::STATE_UNREADY
        );
        assert_eq!(cmds(&start(&mut z, &mut a)), [0xa114]);
        for role in [-1, 1, 2] {
            assert_eq!(
                join(&mut z, &mut b, role).result,
                result::ROOM_PLAYMODE_FULL
            );
        }
        assert_eq!(join(&mut z, &mut b, 0).result, err::ZONE_SUCC);
        let texts = server.join().unwrap();
        assert_eq!(
            texts[0].lines().nth(1),
            Some(
                "room mode=4098 map=75 flags=20488 max=8 submode=5 ruletype=1 rulevalue=8 respawn=3 timelimit=8 rounds=0 kills=0 options=6"
            )
        );
        assert!(!texts[0].contains("uin=10002"));
        assert!(!texts[1].contains("room "));
        assert!(texts[1].contains("uin=10002"));
    }

    #[test]
    fn halfway_veto_applies_at_entry_and_again_at_join() {
        for flags in [
            0,
            flag::HALFWAYJOIN,
            flag::HALF_JOINGAME,
            flag::SPECULATABLE,
        ] {
            let (mut z, mut a, mut b, id) = setup(flags);
            z.join_room(b.uin, "Ben".into(), id, Some("")).unwrap();
            start(&mut z, &mut a);
            let mut c = player(&mut z, 10003, "Cy");
            let old = create(&mut z, &mut c);
            assert_eq!(
                z.join_room(c.uin, "Cy".into(), id, Some("")).unwrap().1,
                room_err::ROOM_FORBID_HALF_JOIN
            );
            assert_eq!(z.rooms.room_of(c.uin).unwrap().id, old);
            assert_eq!(
                join(&mut z, &mut b, 0).result,
                room_err::GAME_FORBID_HALF_JOINGAME
            );
            assert_eq!(join(&mut z, &mut a, 0).result, err::ZONE_SUCC);
            assert_eq!(join(&mut z, &mut a, 1).result, result::ROOM_PLAYMODE_FULL);
        }
    }

    #[test]
    fn pve_game_gate_allows_only_an_available_observer_including_configured_mode() {
        for mode in [8193, 259] {
            let (mut z, mut a, mut b, id) = setup(flag::HALFWAYJOIN | flag::SPECULATABLE);
            let room = z.rooms.rooms.get_mut(&id).unwrap();
            room.settings.mode_id = mode;
            room.observer_capacity = 1;
            room.password = "pw".into();
            start(&mut z, &mut a);
            assert_eq!(
                z.join_room(b.uin, "Ben".into(), id, Some("")).unwrap().1,
                room_err::ROOM_NEED_PWD
            );
            assert_eq!(
                z.join_room(b.uin, "Ben".into(), id, Some("wrong"))
                    .unwrap()
                    .1,
                room_err::ROOM_PWD_ERROR
            );
            assert_eq!(join(&mut z, &mut b, 1).result, room_err::BADROOMID);
            assert_eq!(
                z.join_room(b.uin, "Ben".into(), id, Some("pw")).unwrap().1,
                err::ZONE_SUCC
            );
            assert_eq!(z.rooms.room_of(b.uin).unwrap().observers(), 1);
            assert_eq!(join(&mut z, &mut b, 0).result, result::ROOM_PLAYMODE_FULL);
            assert_eq!(join(&mut z, &mut b, 1).result, err::ZONE_SUCC);
            assert_eq!(
                z.join_room(10003, "Cy".into(), id, Some("pw")).unwrap().1,
                room_err::ROOM_FORBID_HALF_JOIN
            );
            assert!(
                send(
                    &mut z,
                    &mut b,
                    REQ_SETREADYTOOBSERVE,
                    &C2ZN_ReqSetReadyToObserve::default()
                )
                .is_empty()
            );
            assert_eq!(
                z.rooms.room_of(b.uin).unwrap().member(b.uin).unwrap().state,
                player::STATE_IN_MATCH
            );
        }
    }

    #[test]
    fn malformed_requests_never_start_or_allocate() {
        let (mut z, mut a, _, id) = setup(OPEN);
        for (cmd, body) in [
            (0xa110, vec![]),
            (0xa111, vec![0, 0]),
            (0xa113, vec![]),
            (0xa115, vec![0]),
            (0xa115, vec![0, 0, 0]),
        ] {
            let request = ClientFrame {
                seq: 1,
                frame: AppFrame::zone(cmd, body),
            };
            assert!(matches!(
                z.handle_client(&mut a, &request),
                Err(ZoneError::Decode { .. })
            ));
        }
        assert!(!z.rooms.rooms[&id].playing);
        assert_eq!(z.rooms.rooms[&id].members[0].state, player::STATE_UNREADY);
    }

    #[test]
    fn ready_observer_gets_a_watch_ticket_without_a_camp() {
        use af_proto::room_extras::C2ZN_ReqChangePlayMode;
        let (port, server) = crate::tickets::tests::fake_server("the-right-secret-1", 1);
        let mut z = svc(&format!(
            "{DS}secret='the-right-secret-1'\nlobby_port={port}\n"
        ));
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let id = create(&mut z, &mut a);
        z.rooms.rooms.get_mut(&id).unwrap().settings.flags = flag::SPECULATABLE;
        z.join_room(b.uin, "Ben".into(), id, Some("")).unwrap();
        send(
            &mut z,
            &mut b,
            cmd::REQ_CHANGEMATCHROOMCAMP,
            &ReqChangeMatchRoomCamp(2),
        );
        send(
            &mut z,
            &mut b,
            REQ_SETREADYTOOBSERVE,
            &C2ZN_ReqSetReadyToObserve::default(),
        );
        let change = send(
            &mut z,
            &mut b,
            cmd::REQ_CHANGEMATCHROOMCAMP,
            &ReqChangeMatchRoomCamp(0),
        );
        assert_eq!(cmds(&change), [0xa10e]);
        let change = send(
            &mut z,
            &mut b,
            C2ZN_ReqChangePlayMode::CMD,
            &C2ZN_ReqChangePlayMode { play_mode: 0 },
        );
        assert_eq!(cmds(&change), [0xa602]);
        assert_eq!(cmds(&start(&mut z, &mut a)), [0xa114, 0xa11a]);
        let texts = server.join().unwrap();
        let observer = texts[0]
            .lines()
            .find(|line| line.starts_with("player uin=10002 "))
            .unwrap();
        assert!(observer.contains(" observer=1 owner=0 "));
        assert!(!observer.contains(" camp="));
        assert_eq!(
            z.rooms.room_of(b.uin).unwrap().member(b.uin).unwrap().state,
            player::STATE_IN_MATCH
        );
    }

    #[test]
    fn observation_needs_the_checkbox_and_a_slot() {
        for (flags, slots) in [(0x2000, 2), (flag::SPECULATABLE, 0)] {
            let (mut z, mut a, b, id) = setup(flags);
            let room = z.rooms.rooms.get_mut(&id).unwrap();
            room.fighter_capacity = 1;
            room.observer_capacity = slots;
            assert_eq!(
                z.join_room(b.uin, "Ben".into(), id, Some("")).unwrap().1,
                room_err::ROOM_FULL
            );
            assert!(
                send(
                    &mut z,
                    &mut a,
                    REQ_SETREADYTOOBSERVE,
                    &C2ZN_ReqSetReadyToObserve::default()
                )
                .is_empty()
            );
        }
    }

    #[test]
    fn watch_ready_toggle_broadcast_and_observer_host_needs_a_fighter() {
        let (mut z, mut a, mut b, id) = setup(flag::SPECULATABLE);
        z.join_room(b.uin, "Ben".into(), id, Some("")).unwrap();
        let watch = |z: &mut ZoneService, c: &mut Client| {
            send(
                z,
                c,
                REQ_SETREADYTOOBSERVE,
                &C2ZN_ReqSetReadyToObserve::default(),
            )
        };
        let fight = |z: &mut ZoneService, c: &mut Client| {
            send(
                z,
                c,
                cmd::REQ_SETREADYTOMATCH,
                &C2ZN_ReqSetReadyToMatch::default(),
            )
        };
        assert!(watch(&mut z, &mut b).is_empty());
        send(
            &mut z,
            &mut a,
            cmd::REQ_CHANGEMATCHROOMCAMP,
            &ReqChangeMatchRoomCamp(2),
        );
        z.rooms.take_outbox(b.uin);
        assert!(fight(&mut z, &mut a).is_empty());
        for expected in [10, 8] {
            let frames = watch(&mut z, &mut a);
            assert_eq!(cmds(&frames), [0xa112]);
            assert_eq!(z.rooms.take_outbox(b.uin), frames);
            assert_eq!(
                NtfSetReady::from_bytes(&frames[0].body).unwrap(),
                NtfSetReady {
                    seat_index: 4,
                    ready_state: expected
                }
            );
        }
        let failed = start(&mut z, &mut a);
        assert_eq!(
            NtfStartMatch::from_bytes(&failed[1].body).unwrap().result,
            room_err::GAME_NO_PLAYER_READY_TO_FIGHT
        );
        fight(&mut z, &mut b);
        assert_eq!(cmds(&start(&mut z, &mut a)), [0xa114, 0xa11a]);
        assert_eq!(join(&mut z, &mut a, 1).result, err::ZONE_SUCC);
    }

    #[test]
    fn pve_requires_ready_fighters_but_waiting_observers_do_not_block() {
        let (mut z, mut a, mut b, id) = setup(flag::SPECULATABLE);
        z.rooms.rooms.get_mut(&id).unwrap().settings.mode_id = 8193;
        z.join_room(b.uin, "Ben".into(), id, Some("")).unwrap();
        let out = start(&mut z, &mut a);
        assert_eq!(
            ResStartMatch::from_bytes(&out[0].body).unwrap().0,
            room_err::GAME_READY_COUNT_NOT_BALANCED
        );
        assert!(!z.rooms.room_of(a.uin).unwrap().playing);
        send(
            &mut z,
            &mut b,
            cmd::REQ_CHANGEMATCHROOMCAMP,
            &ReqChangeMatchRoomCamp(2),
        );
        assert_eq!(cmds(&start(&mut z, &mut a)), [0xa114, 0xa11a]);
        assert_eq!(
            join(&mut z, &mut b, 1).result,
            room_err::GAME_FORBID_HALF_JOINGAME
        );
    }

    #[test]
    fn local_invitation_is_bound_to_a_room_and_consumed_once() {
        let (mut z, mut a, mut b, id) = setup(OPEN);
        z.rooms.rooms.get_mut(&id).unwrap().password = "secret".into();
        start(&mut z, &mut a);
        let trace = |z: &mut ZoneService, c: &mut Client, kind| {
            let frames = send(
                z,
                c,
                C2ZN_ReqTraceEnterMatchRoom::CMD,
                &C2ZN_ReqTraceEnterMatchRoom {
                    room_id: id,
                    type_: kind,
                    friend_uin: 10001,
                    password: String::new(),
                },
            );
            ZN2C_ResTraceEnterMatchRoom::from_bytes(&frames.last().unwrap().body)
                .unwrap()
                .result
        };
        assert_eq!(trace(&mut z, &mut b, 3), room_err::ROOM_NEED_PWD);
        send(
            &mut z,
            &mut a,
            C2ZN_ReqInviteLocalPlayer::CMD,
            &C2ZN_ReqInviteLocalPlayer {
                count: 1,
                uins: vec![10002],
            },
        );
        assert_eq!(trace(&mut z, &mut b, 2), room_err::ROOM_NEED_PWD);
        assert_eq!(trace(&mut z, &mut b, 3), err::ZONE_SUCC);
        z.rooms.leave(b.uin, 0).unwrap();
        assert_eq!(trace(&mut z, &mut b, 3), room_err::ROOM_NEED_PWD);
    }
}
