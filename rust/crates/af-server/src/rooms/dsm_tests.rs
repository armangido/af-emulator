use super::tests::{cmds, create, player, send, svc};
use super::*;
use crate::dsm::tests::Synthetic;
use af_proto::ds2dsm::{GameSettings, ReqUpdateGameSettings, ResUpdateGameSettings};

#[test]
fn dsm_start_requires_success_then_reuses_assignment_for_join() {
    let mut z = svc(
        "[dsm]\nenabled=true\nsynthetic_tcp=true\nresponse_timeout_ms=3000\n[dedicated_server]\nkey='0102030405060708090a0b0c0d0e0f10'\nsecret='unused-ticket-secret'",
    );
    let mut owner = player(&mut z, 10001, "Owner");
    let id = create(&mut z, &mut owner);
    let s = MatchSettings {
        mode_id: 2,
        map_id: 22,
        kind: 3,
        value: 40,
        respawn_time: 5,
        ..Default::default()
    };
    send(
        &mut z,
        &mut owner,
        cmd::REQ_SETMATCHSETTINGS,
        &ReqSetMatchSettings(s),
    );
    let start =
        |z: &mut ZoneService, c: &mut Client| send(z, c, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
    let refused = |out: &[AppFrame]| {
        assert_eq!(cmds(out), [cmd::RES_STARTMATCH]);
        assert_eq!(
            ResStartMatch::from_bytes(&out[0].body).unwrap().0,
            room_err::CANNOT_FIND_DSAGENT
        );
    };
    refused(&start(&mut z, &mut owner));
    let mut peer = Synthetic::connect(&z.dsm, 88);
    let ds = std::thread::spawn(move || {
        for result in [1, 0] {
            let req: ReqUpdateGameSettings = peer.read();
            assert_eq!(req.unique_id, 88);
            assert_eq!(
                req.game_settings,
                GameSettings {
                    target_kills: 40,
                    respawn_time: 5,
                    ..Default::default()
                }
            );
            peer.send(&ResUpdateGameSettings {
                unique_id: 88,
                result,
            });
        }
        peer
    });
    refused(&start(&mut z, &mut owner));
    assert!(!z.rooms.room_of(owner.uin).unwrap().playing);
    let out = start(&mut z, &mut owner);
    assert_eq!(cmds(&out), [cmd::RES_STARTMATCH, cmd::NTF_STARTMATCH]);
    assert_eq!(z.dsm.room_server(id).unwrap().unique_id, 88);
    let info = NtfStartMatch::from_bytes(&out[1].body).unwrap().ds;
    assert_eq!(
        (info.port, info.ip, info.ds_key[0]),
        (7812, wire_ip(Ipv4Addr::LOCALHOST), 1)
    );
    assert!(z.rooms.room_of(owner.uin).unwrap().tickets.is_none());
    let out = send(&mut z, &mut owner, cmd::REQ_JOINMATCH, &ReqJoinMatch(0));
    assert_eq!(ResJoinMatch::from_bytes(&out[0].body).unwrap().ds, info);
    ds.join().unwrap().close();
    assert!(z.dsm.room_server(id).is_none());
    let out = send(&mut z, &mut owner, cmd::REQ_JOINMATCH, &ReqJoinMatch(0));
    assert_eq!(
        ResJoinMatch::from_bytes(&out[0].body).unwrap().result,
        room_err::CANNOT_FIND_DSAGENT
    );
}
