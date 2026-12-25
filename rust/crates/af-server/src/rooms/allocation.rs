//! A3A5/F107 send DSInfo directly. TGOnlineMultiGameRoom.OnNtfStartAllModeMatch
//! and OnNtfStartOnlineMatch don't go through the A105 lobby room screen.
//! INFERRED: keep a private Room for ticket lifetime and seat accounting only.
//! No room-list entry, public join path or A106/A11A for allocated players.

use super::*;

impl Rooms {
    pub(crate) fn allocated(&self, u: u32) -> bool {
        self.allocations.values().any(|r| r.member(u).is_some())
    }

    pub(crate) fn release_allocation(&mut self, u: u32) {
        self.allocations.retain(|_, r| {
            r.members.retain(|m| m.uin != u);
            !r.members.is_empty()
        });
    }

    pub(crate) fn clear_team_outbox(&mut self, u: u32) {
        if let Some(frames) = self.outbox.get_mut(&u) {
            frames.retain(|f| !af_proto::teams::TEAMS_MACROS.iter().any(|(_, cmd)| *cmd == i32::from(f.cmd)));
        }
    }
}

impl ZoneService {
    pub(crate) fn allocate_match(
        &mut self,
        settings: MatchSettings,
        players: &[(u32, String)],
    ) -> Option<(u64, Vec<(u32, GameServerInfo)>)> {
        let ds = self.ds_info()?;
        // Fail before sending tickets if the configured address cannot fit DSInfo.
        ds.to_bytes().ok()?;
        let owner = players.first()?.0;
        if players.len() > 32
            || players
                .iter()
                .any(|(u, _)| !self.online.contains(u) || self.rooms.room_of(*u).is_some() || self.rooms.allocated(*u))
        {
            return None;
        }
        self.rooms.next_id += 1;
        let id = self.rooms.next_id;
        // NOT DERIVED: no allocation capacity or side policy in the request.
        // Use exactly the supplied roster and the existing fighter seat banks.
        let mut room = Room {
            id,
            owner,
            settings,
            playing: true,
            fighter_capacity: players.len() as u8,
            observer_capacity: 0,
            sub_channel: self.player_channel(owner),
            members: vec![],
            tickets: None,
            name: String::new(),
            password: String::new(),
        };
        for (uin, name) in players {
            let seat = room.free_fighter()?;
            room.members.push(Member {
                uin: *uin,
                nickname: name.clone(),
                seat,
                state: player::STATE_IN_MATCH,
            });
        }
        let uins = players.iter().map(|x| x.0).collect::<Vec<_>>();
        self.rooms.allocations.insert(id, room);
        let Some(infos) = self.ds_for_players(id, &uins, true, &ds) else {
            self.rooms.allocations.remove(&id);
            return None;
        };
        Some((id, infos))
    }

    pub(crate) fn allocated_camp(&self, id: u64, u: u32) -> u8 {
        let room = &self.rooms.allocations[&id];
        u8::from(room.camp_seats(1).contains(&room.member(u).unwrap().seat))
    }
}
