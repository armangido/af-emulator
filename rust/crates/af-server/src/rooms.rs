//! Channel switch, match rooms and the hand-off to the dedicated server.
//!
//! Message layouts and IDs come from PH's `proto_c2zn.tdr` (see `af_proto::room`). What the
//! metalib does not say, and is therefore inferred, is marked as such below:
//! * the order A10B then A105 after a create (the Python server found it live; A106 alone was
//!   ignored by the creator);
//! * first-free ordering inside each camp, observer placement and rounding odd capacities
//!   towards camp 1. The two banks of 16 are from PH's CheckCampPlayerCount.
//! * Direct cross-channel room entry uses A12E admission rules, transferring
//!   membership only when a seat is available. See GfxMovie_QuickGame.
//! * `ZN2C_NtfSetReady.ReadyState` carries the `EPlayerState_*` value.

pub(crate) mod room_extras;
mod allocation;
#[cfg(test)]
mod dsm_tests;

use std::collections::{BTreeMap, HashMap};
use std::net::Ipv4Addr;

use af_proto::ids::err;
use af_proto::login::wire_ip;
use af_proto::match_results::ZN2C_NtfSyncMatchRoomState;
use af_proto::room::{cmd, player, room_err, *};
use af_proto::room_extras::ZN2C_ResSetMatchSettings;
use af_proto::{Message, TdrStruct};
use af_tdr::frame::{AppFrame, ClientFrame};

use crate::lobby::Client;
use crate::tickets::{self, Entry, MatchTickets};
use crate::{Result, ZoneError, ZoneService};

/// Commands handled here.
pub const ROOM_HANDLED: &[u16] = &[
    cmd::REQ_SWITCHLOCALCHANNEL,
    cmd::REQ_MATCHROOMLIST,
    cmd::REQ_CREATEMATCHROOM,
    cmd::REQ_ENTERMATCHROOMBYID,
    cmd::REQ_ENTERMATCHROOMQUICKLY,
    cmd::REQ_LEAVEMATCHROOM,
    cmd::REQ_CHANGEMATCHROOMCAMP,
    cmd::REQ_SETREADYTOMATCH,
    REQ_SETREADYTOOBSERVE,
    cmd::REQ_SETMATCHSETTINGS,
    cmd::REQ_STARTMATCH,
    cmd::REQ_JOINMATCH,
];

/// `ID_C2ZN_REQ_SETREADYTOOBSERVE`; same empty body as A110.
pub const REQ_SETREADYTOOBSERVE: u16 = 0xA111;
const STATE_READY_TO_OBSERVE: i32 = 0xA;

#[derive(Debug, Clone)]
pub struct Member {
    pub uin: u32,
    pub nickname: String,
    pub seat: i16,
    pub state: i32,
}

#[derive(Debug, Clone)]
pub struct Room {
    pub id: u64,
    pub name: String,
    pub password: String,
    pub owner: u32,
    pub settings: MatchSettings,
    pub fighter_capacity: u8,
    pub observer_capacity: u8,
    pub members: Vec<Member>,
    pub playing: bool,
    /// The sub-channel it was created in; the room list shows each sub-channel's own rooms.
    pub sub_channel: u32,
    /// Keys of the running match when join tickets are on.
    pub tickets: Option<MatchTickets>,
}

impl Room {
    fn fighters(&self) -> u8 {
        self.members.iter().filter(|m| self.is_fighter(m.seat)).count() as u8
    }

    fn observers(&self) -> u8 {
        self.members.len() as u8 - self.fighters()
    }

    pub(crate) fn member(&self, uin: u32) -> Option<&Member> {
        self.members.iter().find(|m| m.uin == uin)
    }

    fn member_mut(&mut self, uin: u32) -> Option<&mut Member> {
        self.members.iter_mut().find(|m| m.uin == uin)
    }

    fn waiting_if_empty_match(&mut self) -> bool {
        if !self.playing || self.members.iter().any(|m| m.state == player::STATE_IN_MATCH) {
            return false;
        }
        // Inferred from the zone's participant tracking. Only an empty match releases its tickets.
        self.playing = false;
        self.tickets = None;
        true
    }

    fn seat_free(&self, seat: i16) -> bool {
        !self.members.iter().any(|m| m.seat == seat)
    }

    /// First free seat in `range`, if any.
    fn free_in(&self, range: std::ops::Range<i16>) -> Option<i16> {
        range.into_iter().find(|&s| self.seat_free(s))
    }

    // GfxMovie_MultiPlayerRoom.CheckCampPlayerCount and TGame.exe 0x152b690:
    // each 16-seat bank begins with half the fighters. TGOnlineMultiGameRoom.
    // TGOnlineDelegateHandler_NotifyStartMatch passes Team=1 for seats 0..15, else 0.
    pub(crate) fn camp_seats(&self, camp: u8) -> std::ops::Range<i16> {
        let f = i16::from(self.fighter_capacity);
        if camp == 1 { 0..(f + 1) / 2 } else { 16..16 + f / 2 }
    }

    pub(crate) fn is_fighter(&self, seat: i16) -> bool {
        self.camp_seats(1).contains(&seat) || self.camp_seats(0).contains(&seat)
    }

    fn free_fighter(&self) -> Option<i16> {
        self.free_in(self.camp_seats(1)).or_else(|| self.free_in(self.camp_seats(0)))
    }

    fn free_observer(&self) -> Option<i16> {
        if self.observers() >= self.observer_capacity {
            return None;
        }
        self.free_in(self.camp_seats(1).end..16).or_else(|| self.free_in(self.camp_seats(0).end..32))
    }

    fn free_seat(&self) -> Option<i16> {
        self.free_fighter().or_else(|| self.free_observer())
    }

    fn player_info(&self, m: &Member) -> MatchRoomPlayerInfo {
        MatchRoomPlayerInfo {
            uin: u64::from(m.uin),
            nickname: m.nickname.clone(),
            state: m.state,
            flags: if m.uin == self.owner { player::FLAG_ROOM_OWNER } else { 0 },
            seat_index: m.seat,
            spec_equip_flags: 0,
        }
    }

    fn info(&self) -> MatchRoomInfo {
        MatchRoomInfo {
            room_id: self.id,
            display_id: display_id(self.id),
            qq_talk_room_id: 0,
            sub_channel_id: self.sub_channel,
            name: self.name.clone(),
            // A105 installs SubChannelId (0x15439cb) and MatchSettings.Flags
            // (0x153d715). GfxMovie_MultiPlayerRoom.SetRoomInfoShow reads LOCKED.
            settings: self.list_settings(),
            fighter_capacity: self.fighter_capacity,
            observer_capacity: self.observer_capacity,
            fighter_count: self.fighters(),
            observer_count: self.observers(),
            players: self.members.iter().map(|m| self.player_info(m)).collect(),
        }
    }

    fn basic(&self) -> BasicMatchRoomInfo {
        BasicMatchRoomInfo {
            id: self.id,
            display_id: display_id(self.id),
            qq_talk_room_id: 0,
            name: self.name.clone(),
            owner_name: self.member(self.owner).map(|m| m.nickname.clone()).unwrap_or_default(),
            settings: self.list_settings(),
            fighter_capacity: self.fighter_capacity,
            observer_capacity: self.observer_capacity,
            fighter_count: self.fighters(),
            observer_count: self.observers(),
        }
    }
}

/// Room number shown in the lobby, 1..=9999.
fn display_id(id: u64) -> i16 {
    ((id - 1) % 9999 + 1) as i16
}

/// All rooms on this zone, plus frames waiting for other players' connections.
#[derive(Debug, Default)]
pub struct Rooms {
    rooms: BTreeMap<u64, Room>,
    allocations: BTreeMap<u64, Room>,
    by_uin: HashMap<u32, u64>,
    next_id: u64,
    outbox: HashMap<u32, Vec<AppFrame>>,
}

impl Rooms {
    pub(crate) fn match_room(&self, id: u64) -> Option<&Room> {
        self.rooms.get(&id).or_else(|| self.allocations.get(&id))
    }

    pub fn room_of(&self, uin: u32) -> Option<&Room> {
        self.by_uin.get(&uin).and_then(|id| self.rooms.get(id))
    }

    pub fn len(&self) -> usize {
        self.rooms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rooms.is_empty()
    }

    /// Frames queued for `uin` by other players' actions.
    pub fn take_outbox(&mut self, uin: u32) -> Vec<AppFrame> {
        self.outbox.remove(&uin).unwrap_or_default()
    }

    pub(crate) fn push(&mut self, uin: u32, f: AppFrame) {
        self.outbox.entry(uin).or_default().push(f);
    }

    /// Queue `f` for every member of `room` except `skip`.
    pub(crate) fn notify(&mut self, room: u64, skip: Option<u32>, f: &AppFrame) {
        let uins: Vec<u32> = self.rooms.get(&room).map(|r| r.members.iter().map(|m| m.uin).filter(|u| Some(*u) != skip).collect()).unwrap_or_default();
        for u in uins {
            self.push(u, f.clone());
        }
    }

    pub(crate) fn leave_match(&mut self, uin: u32) -> Option<(u64, i16, bool)> {
        let id = *self.by_uin.get(&uin)?;
        let room = self.rooms.get_mut(&id)?;
        let member = room.member_mut(uin)?;
        if member.state != player::STATE_IN_MATCH {
            return None;
        }
        let seat = member.seat;
        // The A119 client handler (TGame.exe 0x1534570) sets this seat to PS_UNREADYTOMATCH.
        member.state = player::STATE_UNREADY;
        Some((id, seat, room.waiting_if_empty_match()))
    }

    fn create(&mut self, owner: u32, nickname: String, sub_channel: u32, req: ReqCreateMatchRoom) -> &Room {
        self.next_id += 1;
        let id = self.next_id;
        let room = Room {
            id,
            name: req.name,
            password: req.password,
            owner,
            settings: req.settings,
            fighter_capacity: req.fighter_capacity.clamp(1, 32),
            observer_capacity: req.observer_capacity.min(32 - req.fighter_capacity.clamp(1, 32)),
            members: vec![Member { uin: owner, nickname, seat: 0, state: player::STATE_UNREADY }],
            playing: false,
            sub_channel,
            tickets: None,
        };
        self.by_uin.insert(owner, id);
        self.rooms.entry(id).or_insert(room)
    }

    // GfxMovie_MultiPlayerRoom.OnOwnerChanged and TGame.exe 0x1533870
    // refresh both seats. Only the new owner installs CurPassword.
    fn change_owner(&mut self, id: u64, old_seat: i16, next: u32, caller: Option<u32>) -> Result<AppFrame> {
        let room = self.rooms.get_mut(&id).expect("indexed room");
        let new_seat = room.member(next).expect("new owner in room").seat;
        let mut notice = NtfChangeMatchRoomOwner { old_seat, new_seat, password: String::new() };
        let public = notice.frame()?;
        notice.password.clone_from(&room.password);
        let private = notice.frame()?;
        room.owner = next;
        let others: Vec<_> = room.members.iter().map(|m| m.uin).filter(|&u| Some(u) != caller && u != next).collect();
        self.push(next, private);
        for u in others {
            self.push(u, public.clone());
        }
        Ok(public)
    }

    /// Remove `uin` from its room. Tells the others (A109, and A10C if the owner left) and
    /// drops an empty room. Returns the room id it left.
    pub(crate) fn leave(&mut self, uin: u32, reason: u16) -> Result<Option<u64>> {
        let Some(id) = self.by_uin.remove(&uin) else { return Ok(None) };
        let Some(room) = self.rooms.get_mut(&id) else { return Ok(None) };
        let Some(pos) = room.members.iter().position(|m| m.uin == uin) else { return Ok(Some(id)) };
        let gone = room.members.remove(pos);
        if room.members.is_empty() {
            self.rooms.remove(&id);
            return Ok(Some(id));
        }
        let leave = NtfLeaveMatchRoom { seat_index: gone.seat, reason }.frame()?;
        let successor = (room.owner == uin).then(|| room.members[0].uin);
        // A122 bit 0 selects the room state (TGame.exe 0x15346d0).
        let waiting = room.waiting_if_empty_match();
        self.notify(id, None, &leave);
        if let Some(next) = successor {
            self.change_owner(id, gone.seat, next, None)?;
        }
        if waiting {
            self.notify(id, None, &ZN2C_NtfSyncMatchRoomState { room_flags: 0 }.frame()?);
        }
        Ok(Some(id))
    }
}

fn main_for_sub(mains: &[af_config::MainChannel], sub: u32) -> Option<&af_config::MainChannel> {
    mains.iter().find(|m| m.subs.iter().any(|s| s.0 == sub))
}

impl ZoneService {
    /// Preflight the configured DS or a connected DSM peer. The final
    /// per-room address and keys come from assign_ds.
    pub fn ds_info(&self) -> Option<GameServerInfo> {
        let ds = &self.cfg.dedicated_server;
        if self.cfg.dsm.enabled {
            // No fallback to tickets when a DSM match fails.
            return self.dsm.preview(ds.key_bytes().ok()?);
        }
        if !ds.enabled {
            return None;
        }
        let key = match ds.key_bytes() {
            Ok(k) => k,
            Err(e) => {
                eprintln!("[af-server] dedicated_server: {e}");
                return None;
            }
        };
        let host = if ds.host.is_empty() { self.cfg.server.host.to_string() } else { ds.host.clone() };
        let ip = if ds.use_domain { 0 } else { host.parse::<Ipv4Addr>().map(wire_ip).unwrap_or(0) };
        Some(GameServerInfo { ip, port: ds.port, ds_key: key, domain: if ds.use_domain { host } else { String::new() }, use_domain: ds.use_domain })
    }

    /// `ds` for each of `uins`. With join tickets the players are registered on the dedicated server first and get their own
    /// keys; otherwise all get the configured key. `None`: the server did not take them, so nobody may be sent.
    fn ds_for_players(&mut self, id: u64, uins: &[u32], new_match: bool, ds: &GameServerInfo) -> Option<Vec<(u32, GameServerInfo)>> {
        // Ordinary rooms and team room allocations (A3A0) share this path.
        let room = self.rooms.rooms.get(&id).or_else(|| self.rooms.allocations.get(&id))?;
        let mut tickets = room.tickets.clone();
        let infos = self.assign_ds(room, uins, new_match, ds, &mut tickets)?;
        self.rooms.rooms.get_mut(&id).or_else(|| self.rooms.allocations.get_mut(&id))?.tickets = tickets;
        Some(infos)
    }

    /// Also used for F107 rosters, which never enter the ordinary room directory.
    pub(crate) fn assign_ds(&self, room: &Room, uins: &[u32], new_match: bool, ds: &GameServerInfo, assigned: &mut Option<MatchTickets>) -> Option<Vec<(u32, GameServerInfo)>> {
        let id = room.id;
        let cfg = &self.cfg.dedicated_server;
        if self.cfg.dsm.enabled {
            let binding = self.rooms.rooms.get(&id).or_else(|| self.rooms.allocations.get(&id))
                .filter(|r| std::ptr::eq(*r, room)).map(|r| r.id);
            let timeout = std::time::Duration::from_millis(self.cfg.dsm.response_timeout_ms.into());
            let info = self.dsm.assign(binding, &room.settings, new_match, timeout, ds.ds_key)?;
            return Some(uins.iter().map(|&u| (u, info.clone())).collect());
        }
        let secret = match cfg.ticket_secret() {
            Ok(Some(secret)) => secret,
            Ok(None) => return Some(uins.iter().map(|&u| (u, ds.clone())).collect()),
            Err(e) => {
                eprintln!("[af-server] dedicated_server: {e}");
                return None;
            }
        };
        // A single Linux server runs one match, and a new match removes the tickets of the old one. With a lobby manager every
        // match has its own port.
        // A separately allocated F107 roster can have the same numeric ID as a lobby room.
        if self.matchmodes.single_busy() || self.rooms.rooms.values().chain(self.rooms.allocations.values()).any(|r| {
            !std::ptr::eq(r, room) && r.playing && r.tickets.as_ref().is_some_and(|t| t.port.is_none())
                && r.members.iter().any(|m| m.state == player::STATE_IN_MATCH)
        }) {
            eprintln!("[af-server] room {id}: the dedicated server is used by another room");
            return None;
        }
        let host = if cfg.host.is_empty() { self.cfg.server.host.to_string() } else { cfg.host.clone() };
        let (port, now) = (cfg.lobby_port, (self.clock)());
        let mut players = Vec::new();
        for m in room.members.iter().filter(|m| uins.contains(&m.uin)) {
            let state = match self.store.load_player(m.uin) {
                Ok(state) => state,
                Err(e) => {
                    eprintln!("[af-server] room {id}: uin {} cannot be loaded: {e}", m.uin);
                    return None;
                }
            };
            let observer = !room.is_fighter(m.seat);
            players.push(Entry {
                uin: m.uin,
                name: m.nickname.clone(),
                camp: (!observer).then(|| u8::from(room.camp_seats(1).contains(&m.seat))),
                observer,
                owner: m.uin == room.owner,
                experience: state.as_ref().map_or(0, |s| s.experience),
                items: state.map(|s| s.props.iter().filter(|p| !p.is_expired(now)).map(|p| p.item_id).collect()),
            });
        }
        let mut tickets = if new_match { MatchTickets::default() } else { assigned.take().unwrap_or_default() };
        let start = tickets::Room { mode: room.settings.mode_id, map: room.settings.map_id, flags: room.settings.flags, max: room.fighter_capacity };
        if let Err(e) = tickets.send(&host, port, &secret, &players, new_match.then_some(&start)) {
            eprintln!("[af-server] room {id}: join tickets refused by {host}:{port}: {e}");
            return None;
        }
        let out = uins.iter().map(|&u| (u, GameServerInfo { ds_key: tickets.key(u), port: tickets.port.unwrap_or(ds.port), ..ds.clone() })).collect();
        *assigned = Some(tickets);
        Some(out)
    }

    /// A zone connection for `uin` is up.
    pub fn on_connect(&mut self, uin: u32) {
        let now = self.now();
        self.mission_since.entry(uin).or_insert(now);
        if self.online.insert(uin)
            && let Err(e) = self.announce_presence(uin, af_proto::friend::EFST_LOGIN)
        {
            eprintln!("[af-server] uin {uin}: telling friends about the login failed: {e}");
        }
    }

    /// The sub-channel `uin` is in: the last one it switched to, or the first configured one.
    pub fn player_channel(&self, uin: u32) -> u32 {
        self.channel_of.get(&uin).copied().unwrap_or_else(|| self.cfg.main_channels().first().and_then(|m| m.subs.first()).map_or(1, |s| s.0))
    }

    /// Connected players who switched to sub-channel `id`.
    pub fn channel_players(&self, id: u32) -> u32 {
        self.channel_of.iter().filter(|(u, c)| **c == id && self.online.contains(u)).count() as u32
    }

    /// A12E. Result codes are the client's own (`ZONE_FAIL_CHANNEL_*`, shown by
    /// GfxMovie_ChanelRoomList.OnResponseSwitchChannel). The client checks the rank ranges of
    /// rookie/master/expert channels itself (`OnCheckPlayerEnterMainChannel`) with its own table,
    /// so the server does not repeat that check.
    fn channel_admission(&self, uin: u32, main: &af_config::MainChannel, sub: u32) -> Result<u16> {
        if self.channel_of.get(&uin) == Some(&sub) {
            return Ok(err::ZONE_SUCC);
        }
        if self.channel_players(sub) >= main.sub_capacity {
            return Ok(room_err::CHANNEL_FULL);
        }
        if main.kind == af_config::MainChannelType::Clan && self.store.clan_of(uin)?.is_none() {
            return Ok(room_err::CHANNEL_NOT_JOIN_CLAN);
        }
        Ok(err::ZONE_SUCC)
    }

    fn switch_channel(&mut self, uin: u32, sub: u32) -> Result<u16> {
        let mains = self.cfg.main_channels();
        let Some(main) = main_for_sub(&mains, sub) else { return Ok(room_err::CHANNEL_BADID) };
        let result = self.channel_admission(uin, main, sub)?;
        if result == err::ZONE_SUCC {
            self.channel_of.insert(uin, sub);
        }
        Ok(result)
    }

    /// Drop a disconnected player from their room.
    pub fn on_disconnect(&mut self, uin: u32) {
        self.pending.disconnect(uin);
        self.ds_matches.refresh.remove(&uin);
        if let Err(e) = self.team_disconnect(uin) { eprintln!("[af-server] leaving party failed: {e}"); }
        // A005 LastLogoutTime (PH PlayerInfo). Only profile_frames records a
        // login and sets mail_ready. A transport alone has no matching login.
        if self.mail_ready.remove(&uin)
            && let Err(e) = self.store.sns_presence(uin, false, self.now().try_into().unwrap_or_default())
        {
            eprintln!("[af-server] SNS logout failed: {e}");
        }
        if let Err(e) = self.mission_disconnect(uin) {
            eprintln!("[af-server] mission checkpoint failed: {e}");
        }
        self.mission_since.remove(&uin);
        self.leave_matchmodes(uin);
        if let Err(e) = self.store.clan_disconnect(uin) {
            eprintln!("[af-server] clan disconnect failed: {e}");
        }
        self.channel_of.remove(&uin);
        if self.online.remove(&uin)
            && let Err(e) = self.announce_presence(uin, af_proto::friend::EFST_LOGOUT)
        {
            eprintln!("[af-server] uin {uin}: telling friends about the logout failed: {e}");
        }
        // A401/A404/A406 are live chat. AB02 restores persisted SNS messages
        // at login, so discard their in-flight copies as well.
        if let Some(outbox) = self.rooms.outbox.get_mut(&uin) {
            use af_proto::{chat, friend, mail, settings};
            outbox.retain(|f| !matches!(f.cmd,
                settings::ZN2C_NtfChatSystem::CMD | chat::ZN2C_NtfChatBroadcast::CMD | chat::ZN2C_NtfChatP2P::CMD
                // The next profile restores the current list and AB02 mailbox.
                | friend::ZN2C_ReqAddFriend::CMD | friend::ZN2C_ResAddFriend::CMD | friend::ZN2C_NtfBeDelFriend::CMD
                | friend::ZN2C_NtfFriendLoginOut::CMD | friend::ZN2C_NtfSnsInfoList::CMD | friend::ZN2C_NtfFriendName::CMD
                | friend::ZN2C_ReqInviteFriend::CMD | friend::ZN2C_ResInviteFriend::CMD | friend::ZN2C_NtfInvitedIntoRoom::CMD
                | mail::ZN2C_NtfPresentMessage::CMD
                | settings::ZN2C_ReqFriendDemand::CMD | settings::ZN2C_ResFriendDemand::CMD
            ));
        }
        if let Err(e) = self.rooms.leave(uin, 0) {
            eprintln!("[af-server] uin {uin}: leaving room on disconnect failed: {e}");
        }
    }

    pub fn handle_room(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let body = &req.frame.body;
        let uin = c.uin;
        let nickname = {
            self.ensure_session(c)?;
            c.session.as_ref().and_then(|s| s.state.nickname.clone()).unwrap_or_default()
        };
        match req.frame.cmd {
            cmd::REQ_SWITCHLOCALCHANNEL => {
                let r: ReqSwitchLocalChannel = decode(body)?;
                let result = self.switch_channel(uin, r.0)?;
                let now = self.player_channel(uin);
                eprintln!("[af-server] A12E uin={uin} sub_channel={} => {result:#06x} (now in {now})", r.0);
                Ok(vec![ResSwitchLocalChannel { result, sub_channel_id: if result == err::ZONE_SUCC { r.0 } else { now } }.frame()?])
            }
            cmd::REQ_MATCHROOMLIST => {
                let r: ReqMatchRoomList = decode(body)?;
                let channel = self.player_channel(uin);
                let start = usize::try_from(r.start_index).unwrap_or(0);
                let count = usize::try_from(r.room_count).unwrap_or(32).clamp(1, 32);
                let rooms: Vec<BasicMatchRoomInfo> = self
                    .rooms
                    .rooms
                    .values()
                    .filter(|room| room.sub_channel == channel)
                    .filter(|room| r.filter.mode_id <= 0 || room.settings.mode_id == r.filter.mode_id)
                    .filter(|room| r.filter.map_id <= 0 || room.settings.map_id == r.filter.map_id)
                    .skip(start)
                    .take(count)
                    .map(|room| room.basic())
                    .collect();
                // GfxMovie_ChanelRoomList.ReqRoomListByTimer polls every 4s. Even
                // an empty snapshot must clear (0x152217d) and redraw (0x15226a9).
                Ok(vec![ResMatchRoomList { result: err::ZONE_SUCC, flags: ROOM_LIST_FIRST | ROOM_LIST_LAST, rooms }.frame()?])
            }
            cmd::REQ_CREATEMATCHROOM => {
                let r: ReqCreateMatchRoom = decode(body)?;
                let mut out = self.leave_first(uin)?;
                eprintln!(
                    "[af-server] A10A uin={uin} name={:?} mode={:#x} map={} {:?} fighters={} observers={}",
                    r.name, r.settings.mode_id, r.settings.map_id, r.settings.map_string, r.fighter_capacity, r.observer_capacity
                );
                let channel = self.player_channel(uin);
                let info = self.rooms.create(uin, nickname, channel, r).info();
                out.push(ResCreateMatchRoom(err::ZONE_SUCC).frame()?);
                out.push(ResEnterMatchRoom { result: err::ZONE_SUCC, room: info }.frame()?);
                Ok(out)
            }
            cmd::REQ_ENTERMATCHROOMBYID => {
                let r: ReqEnterMatchRoomById = decode(body)?;
                self.enter(uin, nickname, r.room_id, Some(&r.password))
            }
            cmd::REQ_ENTERMATCHROOMQUICKLY => {
                // Mode filter only; the request's map list is ignored.
                let mut rd = af_tdr::Reader::new(body);
                let name = rd.string(64).unwrap_or_default();
                let settings = MatchSettings::decode(&mut rd).unwrap_or_default();
                let fighters = rd.u8().unwrap_or(8);
                let observers = rd.u8().unwrap_or(0);
                let channel = self.player_channel(uin);
                let found = self
                    .rooms
                    .rooms
                    .values()
                    .find(|room| room.sub_channel == channel && room.password.is_empty() && room.settings.mode_id == settings.mode_id && room.free_seat().is_some() && room.member(uin).is_none())
                    .map(|room| room.id);
                match found {
                    Some(id) => self.enter(uin, nickname, id, None),
                    None => {
                        let mut out = self.leave_first(uin)?;
                        let req = ReqCreateMatchRoom { name, settings, fighter_capacity: fighters, observer_capacity: observers, password: String::new(), game_server: GameServerInfo::default() };
                        let info = self.rooms.create(uin, nickname, channel, req).info();
                        out.push(ResEnterMatchRoom { result: err::ZONE_SUCC, room: info }.frame()?);
                        Ok(out)
                    }
                }
            }
            cmd::REQ_LEAVEMATCHROOM => {
                let r: ReqLeaveMatchRoom = decode(body)?;
                let left = self.rooms.leave(uin, r.0)?;
                self.pending.left_room(uin);
                let result = if left.is_some() { err::ZONE_SUCC } else { room_err::BADROOMID };
                Ok(vec![ResLeaveMatchRoom { result, reason: r.0 }.frame()?])
            }
            cmd::REQ_CHANGEMATCHROOMCAMP => {
                let r: ReqChangeMatchRoomCamp = decode(body)?;
                let Some(&id) = self.rooms.by_uin.get(&uin) else {
                    return Ok(vec![ResChangeMatchRoomCamp(room_err::BADROOMID).frame()?]);
                };
                let room = self.rooms.rooms.get_mut(&id).expect("indexed room");
                let old = room.member(uin).map_or(0, |m| m.seat);
                let Some(new) = room.free_in(room.camp_seats(r.0)) else {
                    return Ok(vec![ResChangeMatchRoomCamp(room_err::CHANNEL_ROOM_FULL).frame()?]);
                };
                if let Some(m) = room.member_mut(uin) {
                    m.seat = new;
                }
                let ntf = NtfChangeMatchRoomCamp { old_seat: old, new_seat: new }.frame()?;
                self.rooms.notify(id, Some(uin), &ntf);
                Ok(vec![ResChangeMatchRoomCamp(err::ZONE_SUCC).frame()?, ntf])
            }
            cmd::REQ_SETREADYTOMATCH | REQ_SETREADYTOOBSERVE => {
                let want = if req.frame.cmd == cmd::REQ_SETREADYTOMATCH { player::STATE_READY_TO_MATCH } else { STATE_READY_TO_OBSERVE };
                let Some(&id) = self.rooms.by_uin.get(&uin) else { return Ok(Vec::new()) };
                let room = self.rooms.rooms.get_mut(&id).expect("indexed room");
                let Some(m) = room.member_mut(uin) else { return Ok(Vec::new()) };
                // A second press takes the ready back.
                m.state = if m.state == want { player::STATE_UNREADY } else { want };
                let ntf = NtfSetReady { seat_index: m.seat, ready_state: m.state }.frame()?;
                self.rooms.notify(id, Some(uin), &ntf);
                Ok(vec![ntf])
            }
            cmd::REQ_SETMATCHSETTINGS => {
                let r: ReqSetMatchSettings = decode(body)?;
                // GfxMovie_MultiPlayerRoom.RequestRoomSettingsChange is host-only.
                // A330 restores the authoritative settings on failure (TGame.exe
                // 0x1536310, OnResSetMatchSettings). A11F drives OnRoomSettingsReturn.
                let Some(&id) = self.rooms.by_uin.get(&uin) else {
                    return Ok(vec![ZN2C_ResSetMatchSettings { result: room_err::BADROOMID, ..Default::default() }.frame()?]);
                };
                let room = self.rooms.rooms.get_mut(&id).expect("indexed room");
                if room.owner != uin {
                    return Ok(vec![ZN2C_ResSetMatchSettings { result: err::ZONE_FAIL, match_settings: room.settings.clone() }.frame()?]);
                }
                let response = ZN2C_ResSetMatchSettings { result: err::ZONE_SUCC, match_settings: r.0.clone() }.frame()?;
                let ntf = NtfSetMatchSettings(r.0.clone()).frame()?;
                room.settings = r.0;
                self.rooms.notify(id, Some(uin), &ntf);
                Ok(vec![response, ntf])
            }
            cmd::REQ_STARTMATCH => {
                let Some(&id) = self.rooms.by_uin.get(&uin) else { return Ok(vec![ResStartMatch(room_err::BADROOMID).frame()?]) };
                if self.rooms.rooms.get(&id).is_some_and(|r| r.owner != uin) {
                    return Ok(vec![ResStartMatch(room_err::BADROOMID).frame()?]);
                }
                let Some(ds) = self.ds_info() else {
                    eprintln!("[af-server] A113 uin={uin}: no dedicated server available, start refused");
                    return Ok(vec![ResStartMatch(room_err::CANNOT_FIND_DSAGENT).frame()?]);
                };
                let uins: Vec<u32> = self.rooms.rooms[&id].members.iter().map(|m| m.uin).collect();
                let Some(infos) = self.ds_for_players(id, &uins, true, &ds) else {
                    return Ok(vec![ResStartMatch(room_err::CANNOT_FIND_DSAGENT).frame()?]);
                };
                let room = self.rooms.rooms.get_mut(&id).expect("indexed room");
                room.playing = true;
                for m in &mut room.members {
                    m.state = player::STATE_IN_MATCH;
                }
                let ds = infos.first().map_or(&ds, |(_, info)| info);
                eprintln!(
                    "[af-server] A113 uin={uin} room={id} -> A11A {}:{} ({} players)",
                    if ds.use_domain { ds.domain.clone() } else { Ipv4Addr::from(ds.ip.to_le_bytes()).to_string() },
                    ds.port,
                    room.members.len()
                );
                let mut out = vec![ResStartMatch(err::ZONE_SUCC).frame()?];
                for (member, ds) in infos {
                    let ntf = NtfStartMatch { result: err::ZONE_SUCC, ds }.frame()?;
                    if member == uin { out.push(ntf) } else { self.rooms.push(member, ntf) }
                }
                Ok(out)
            }
            cmd::REQ_JOINMATCH => {
                let playing = self.rooms.room_of(uin).is_some_and(|r| r.playing);
                match (playing, self.ds_info()) {
                    (true, Some(ds)) => {
                        let id = self.rooms.by_uin[&uin];
                        let Some((_, ds)) = self.ds_for_players(id, &[uin], false, &ds).and_then(|mut v| v.pop()) else {
                            return Ok(vec![ResJoinMatch { result: room_err::CANNOT_FIND_DSAGENT, ds: GameServerInfo::default() }.frame()?]);
                        };
                        if let Some(m) = self.rooms.rooms.get_mut(&id).and_then(|r| r.member_mut(uin)) {
                            m.state = player::STATE_IN_MATCH;
                        }
                        Ok(vec![ResJoinMatch { result: err::ZONE_SUCC, ds }.frame()?])
                    }
                    (_, None) => Ok(vec![ResJoinMatch { result: room_err::CANNOT_FIND_DSAGENT, ds: GameServerInfo::default() }.frame()?]),
                    (false, _) => Ok(vec![ResJoinMatch { result: room_err::BADROOMID, ds: GameServerInfo::default() }.frame()?]),
                }
            }
            other => Err(ZoneError::Unhandled(other)),
        }
    }

    /// Leave the current room before creating or entering another (the leaver gets A108).
    fn leave_first(&mut self, uin: u32) -> Result<Vec<AppFrame>> {
        self.pending.left_room(uin);
        Ok(match self.rooms.leave(uin, 0)? {
            Some(_) => vec![ResLeaveMatchRoom { result: err::ZONE_SUCC, reason: 0 }.frame()?],
            None => Vec::new(),
        })
    }

    fn enter(&mut self, uin: u32, nickname: String, id: u64, password: Option<&str>) -> Result<Vec<AppFrame>> {
        let (mut out, result, room) = self.join_room(uin, nickname, id, password)?;
        out.push(ResEnterMatchRoom { result, room: room.unwrap_or_default() }.frame()?);
        Ok(out)
    }

    /// Seat `uin` in room `id` (leaving any other room first). `password` `None` skips the
    /// password check (an invited or following player). Returns the frames for leaving the old
    /// room, the result code and the room as the newcomer sees it.
    pub(crate) fn join_room(&mut self, uin: u32, nickname: String, id: u64, password: Option<&str>) -> Result<(Vec<AppFrame>, u16, Option<MatchRoomInfo>)> {
        if self.rooms.room_of(uin).is_some_and(|r| r.id == id) {
            return Ok((Vec::new(), err::ZONE_SUCC, Some(self.rooms.rooms[&id].info())));
        }
        let Some(room) = self.rooms.rooms.get(&id) else { return Ok((Vec::new(), room_err::BADROOMID, None)) };
        if let Some(p) = password
            && !room.password.is_empty()
            && room.password != p
        {
            return Ok((Vec::new(), if p.is_empty() { room_err::ROOM_NEED_PWD } else { room_err::ROOM_PWD_ERROR }, None));
        }
        let Some(seat) = room.free_seat() else { return Ok((Vec::new(), room_err::CHANNEL_ROOM_FULL, None)) };
        // GfxMovie_QuickGame.QuickGameNeedChangeChannel tests *equality*.
        // A different local sub-channel can go directly to A103. Recheck
        // capacity and clan access before leaving the old room.
        let sub = room.sub_channel;
        let mains = self.cfg.main_channels();
        let Some(main) = main_for_sub(&mains, sub) else { return Ok((Vec::new(), room_err::CHANNEL_BADID, None)) };
        let result = self.channel_admission(uin, main, sub)?;
        if result != err::ZONE_SUCC {
            return Ok((Vec::new(), result, None));
        }
        let out = self.leave_first(uin)?;
        self.channel_of.insert(uin, sub);
        let room = self.rooms.rooms.get_mut(&id).expect("room checked above");
        let member = Member { uin, nickname, seat, state: player::STATE_UNREADY };
        let ntf = NtfEnterMatchRoom(room.player_info(&member)).frame()?;
        room.members.push(member);
        let info = room.info();
        self.rooms.by_uin.insert(uin, id);
        self.rooms.notify(id, Some(uin), &ntf);
        eprintln!("[af-server] uin={uin} entered room {id} seat {seat}");
        Ok((out, err::ZONE_SUCC, Some(info)))
    }
}

/// Where a player is, for friend status and following.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoomSpot {
    pub room_id: u64,
    pub display_id: i16,
    pub mode_id: i32,
    pub map_id: i16,
    pub playing: bool,
}

impl Rooms {
    pub fn spot_of(&self, uin: u32) -> Option<RoomSpot> {
        self.room_of(uin).map(|r| RoomSpot { room_id: r.id, display_id: display_id(r.id), mode_id: r.settings.mode_id, map_id: r.settings.map_id, playing: r.playing })
    }

    /// The lobby summary of the room `uin` is in.
    pub fn basic_of(&self, uin: u32) -> Option<BasicMatchRoomInfo> {
        self.room_of(uin).map(Room::basic)
    }
}

fn decode<T: TdrStruct>(body: &[u8]) -> Result<T> {
    T::from_bytes(body).map_err(|source| ZoneError::Decode { name: T::SPEC.name, source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_tdr::frame::ClientFrame;
    use af_proto::login::cmd as lcmd;

    pub(super) fn svc(ds: &str) -> ZoneService {
        let cfg = af_config::ServerToml::parse(&format!("[game]\nverify_protocol = \"off\"\n[server]\nhost = \"10.0.0.2\"\n{ds}")).unwrap();
        let catalog = af_catalog::Catalog::from_plaintext(crate::tests::ITEMS, crate::tests::COMMS).unwrap();
        ZoneService::new(cfg, catalog, af_store::Store::in_memory().unwrap())
    }

    pub(super) fn player(z: &mut ZoneService, uin: u32, nick: &str) -> Client {
        let mut c = Client::new(uin);
        z.on_connect(uin);
        z.ensure_session(&mut c).unwrap();
        c.session.as_mut().unwrap().state.nickname = Some(nick.into());
        c
    }

    pub(super) fn send<M: TdrStruct>(z: &mut ZoneService, c: &mut Client, cmd: u16, m: &M) -> Vec<AppFrame> {
        let req = ClientFrame { seq: 1, frame: AppFrame::zone(cmd, m.to_bytes().unwrap()) };
        z.handle_client(c, &req).unwrap()
    }

    fn send_i32(z: &mut ZoneService, c: &mut Client, cmd: u16, v: i32) -> Vec<AppFrame> {
        let mut w = af_tdr::Writer::new();
        w.i32(v);
        let req = ClientFrame { seq: 1, frame: AppFrame::zone(cmd, w.into_bytes()) };
        z.handle_client(c, &req).unwrap()
    }

    pub(super) fn cmds(f: &[AppFrame]) -> Vec<u16> {
        f.iter().map(|f| f.cmd).collect()
    }

    pub(super) fn create(z: &mut ZoneService, c: &mut Client) -> u64 {
        let req = ReqCreateMatchRoom {
            name: "room".into(),
            settings: MatchSettings { mode_id: 2, map_id: 22, ..Default::default() },
            fighter_capacity: 8,
            observer_capacity: 2,
            ..Default::default()
        };
        let out = send(z, c, cmd::REQ_CREATEMATCHROOM, &req);
        assert_eq!(cmds(&out), [cmd::RES_CREATEMATCHROOM, cmd::RES_ENTERMATCHROOM]);
        let res = ResEnterMatchRoom::from_bytes(&out[1].body).unwrap();
        assert_eq!(res.result, err::ZONE_SUCC);
        assert_eq!(res.room.players.len(), 1);
        assert_eq!(res.room.players[0].flags, player::FLAG_ROOM_OWNER);
        res.room.room_id
    }

    #[test]
    fn channels_come_from_server_toml_and_split_the_room_list() {
        let mut z = svc("[[channels]]\nname = \"Normal\"\nsub_channels = [\"One\", \"Two\"]\nsub_capacity = 1\n[[channels]]\nname = \"Clans\"\ntype = \"clan\"\nsub_channels = [\"Clan 1\"]\n");
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let switch = |z: &mut ZoneService, c: &mut Client, sub: u32| {
            let out = send(z, c, cmd::REQ_SWITCHLOCALCHANNEL, &ReqSwitchLocalChannel(sub));
            let r = ResSwitchLocalChannel::from_bytes(&out[0].body).unwrap();
            (r.result, r.sub_channel_id)
        };
        // Sub-channel IDs run across main channels: One = 1, Two = 2, Clan 1 = 3.
        assert_eq!(switch(&mut z, &mut a, 1), (err::ZONE_SUCC, 1));
        assert_eq!(switch(&mut z, &mut b, 1), (room_err::CHANNEL_FULL, 1), "one player per sub-channel here");
        assert_eq!(switch(&mut z, &mut b, 9), (room_err::CHANNEL_BADID, 1));
        assert_eq!(switch(&mut z, &mut b, 3), (room_err::CHANNEL_NOT_JOIN_CLAN, 1));
        assert_eq!(switch(&mut z, &mut b, 2), (err::ZONE_SUCC, 2));

        // A room lives in its creator's sub-channel.
        let id = create(&mut z, &mut a);
        let list = |z: &mut ZoneService, c: &mut Client| {
            let out = send(z, c, cmd::REQ_MATCHROOMLIST, &ReqMatchRoomList { room_count: 20, ..Default::default() });
            ResMatchRoomList::from_bytes(&out[0].body).unwrap()
        };
        let other = list(&mut z, &mut b);
        assert_eq!((other.flags, other.rooms.len()), (ROOM_LIST_FIRST | ROOM_LIST_LAST, 0), "an empty list still redraws");
        let own = list(&mut z, &mut a);
        assert_eq!((own.rooms.len(), own.rooms[0].id), (1, id));
        assert_eq!(z.rooms.room_of(10001).unwrap().info().sub_channel_id, 1);

        // The channel lists count the players in each sub-channel.
        let out = send_i32(&mut z, &mut b, lcmd::REQ_ZONECHANNEL_LIST, 1);
        let zones = af_proto::login::ResZoneChannelList::from_bytes(&out[0].body).unwrap().zones;
        assert_eq!(zones.len(), 1);
        let subs: Vec<(u32, &str, u32)> = zones[0].channels.iter().map(|c| (c.id, c.name.as_str(), c.players)).collect();
        assert_eq!(subs, [(1, "One", 1), (2, "Two", 1)]);
        let out = send_i32(&mut z, &mut b, lcmd::REQ_MAINCHNLLIST, 0);
        let mains = af_proto::login::ResMainChnlList::from_bytes(&out[0].body).unwrap().channels;
        let mains: Vec<(u16, u16, &str, u32)> = mains.iter().map(|m| (m.id, m.kind, m.name.as_str(), m.players)).collect();
        assert_eq!(mains, [(1, 2, "Normal", 2), (2, 4, "Clans", 0)]);

        // Leaving the game frees the place in the sub-channel.
        z.on_disconnect(10001);
        let mut c = player(&mut z, 10003, "Cy");
        assert_eq!(switch(&mut z, &mut c, 1), (err::ZONE_SUCC, 1));
    }

    #[test]
    fn default_channels_are_one_main_with_two_subs() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Ana");
        let out = send_i32(&mut z, &mut a, lcmd::REQ_ZONECHANNEL_LIST, 1);
        let zones = af_proto::login::ResZoneChannelList::from_bytes(&out[0].body).unwrap().zones;
        let subs: Vec<(u32, &str)> = zones[0].channels.iter().map(|c| (c.id, c.name.as_str())).collect();
        assert_eq!(subs, [(1, "Channel 1"), (2, "Channel 2")]);
        assert_eq!((zones[0].domain.as_str(), zones[0].port), ("10.0.0.2", z.cfg.network.zone_port));
        assert_eq!(z.player_channel(10001), 1, "before any switch a player is in the first sub-channel");
    }

    #[test]
    fn create_list_enter_leave() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let id = create(&mut z, &mut a);

        let out = send(&mut z, &mut b, cmd::REQ_MATCHROOMLIST, &ReqMatchRoomList { room_count: 10, ..Default::default() });
        let list = ResMatchRoomList::from_bytes(&out[0].body).unwrap();
        assert_eq!((list.flags, list.rooms[0].id, list.rooms[0].owner_name.as_str()), (ROOM_LIST_FIRST | ROOM_LIST_LAST, id, "Ana"));

        let out = send(&mut z, &mut b, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id: id, ..Default::default() });
        let res = ResEnterMatchRoom::from_bytes(&out[0].body).unwrap();
        assert_eq!((res.result, res.room.players.len(), res.room.players[1].seat_index), (err::ZONE_SUCC, 2, 1));
        let pushed = z.rooms.take_outbox(10001);
        assert_eq!(cmds(&pushed), [cmd::NTF_ENTERMATCHROOM]);
        assert_eq!(NtfEnterMatchRoom::from_bytes(&pushed[0].body).unwrap().0.nickname, "Ben");

        // The owner leaves: Ben gets A109 and becomes owner (A10C).
        let out = send(&mut z, &mut a, cmd::REQ_LEAVEMATCHROOM, &ReqLeaveMatchRoom(0));
        assert_eq!(ResLeaveMatchRoom::from_bytes(&out[0].body).unwrap().result, err::ZONE_SUCC);
        assert_eq!(cmds(&z.rooms.take_outbox(10002)), [cmd::NTF_LEAVEMATCHROOM, cmd::NTF_CHANGEMATCHROOMOWNER]);
        assert_eq!(z.rooms.room_of(10002).unwrap().owner, 10002);

        z.on_disconnect(10002);
        assert!(z.rooms.is_empty());
    }

    #[test]
    fn password_and_missing_room() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let req = ReqCreateMatchRoom { name: "x".into(), fighter_capacity: 4, password: "pw".into(), ..Default::default() };
        send(&mut z, &mut a, cmd::REQ_CREATEMATCHROOM, &req);
        let id = z.rooms.room_of(10001).unwrap().id;
        let code = |out: Vec<AppFrame>| ResEnterMatchRoom::from_bytes(&out[0].body).unwrap().result;
        assert_eq!(code(send(&mut z, &mut b, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id: id, ..Default::default() })), room_err::ROOM_NEED_PWD);
        assert_eq!(code(send(&mut z, &mut b, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id: id, password: "no".into(), is_tracing: 0 })), room_err::ROOM_PWD_ERROR);
        assert_eq!(code(send(&mut z, &mut b, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id: 99, ..Default::default() })), room_err::BADROOMID);
        assert_eq!(code(send(&mut z, &mut b, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id: id, password: "pw".into(), is_tracing: 0 })), err::ZONE_SUCC);
    }

    #[test]
    fn start_without_dedicated_server_is_refused() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Ana");
        create(&mut z, &mut a);
        let out = send(&mut z, &mut a, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
        assert_eq!(ResStartMatch::from_bytes(&out[0].body).unwrap().0, room_err::CANNOT_FIND_DSAGENT);
    }

    #[test]
    fn start_hands_every_member_to_the_dedicated_server() {
        let mut z = svc("[dedicated_server]\nenabled = true\nhost = \"192.168.70.78\"\nport = 7790\nkey = \"000102030405060708090a0b0c0d0e0f\"\n");
        let mut a = player(&mut z, 10001, "Ana");
        let mut b = player(&mut z, 10002, "Ben");
        let id = create(&mut z, &mut a);
        send(&mut z, &mut b, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id: id, ..Default::default() });
        z.rooms.take_outbox(10001);

        // Only the owner can start.
        let out = send(&mut z, &mut b, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
        assert_ne!(ResStartMatch::from_bytes(&out[0].body).unwrap().0, err::ZONE_SUCC);

        let out = send(&mut z, &mut a, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
        assert_eq!(cmds(&out), [cmd::RES_STARTMATCH, cmd::NTF_STARTMATCH]);
        let ntf = NtfStartMatch::from_bytes(&out[1].body).unwrap();
        assert_eq!(ntf.result, err::ZONE_SUCC);
        assert_eq!(ntf.ds.ip, wire_ip("192.168.70.78".parse().unwrap()));
        assert_eq!(ntf.ds.port, 7790);
        assert_eq!(ntf.ds.ds_key[15], 15);
        assert_eq!(cmds(&z.rooms.take_outbox(10002)), [cmd::NTF_STARTMATCH]);

        // A late joiner gets the same server.
        let mut c = player(&mut z, 10003, "Cy");
        send(&mut z, &mut c, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id: id, ..Default::default() });
        let out = send(&mut z, &mut c, cmd::REQ_JOINMATCH, &ReqJoinMatch(0));
        let r = ResJoinMatch::from_bytes(&out[0].body).unwrap();
        assert_eq!((r.result, r.ds.port), (err::ZONE_SUCC, 7790));
    }

    #[test]
    fn join_tickets_give_every_player_an_own_key() {
        let (port, server) = crate::tickets::tests::fake_server("the-right-secret-1", 2);
        let mut z = svc(&format!("[dedicated_server]\nenabled = true\nhost = \"127.0.0.1\"\nport = 7790\nsecret = \"the-right-secret-1\"\nlobby_port = {port}\n"));
        let (mut a, mut b, mut c) = (player(&mut z, 10001, "Ana"), player(&mut z, 10002, "Ben"), player(&mut z, 10003, "Cy"));
        let id = create(&mut z, &mut a);
        send(&mut z, &mut b, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id: id, ..Default::default() });
        z.rooms.take_outbox(10002);
        let key = |f: &AppFrame| NtfStartMatch::from_bytes(&f.body).unwrap().ds.ds_key;
        let out = send(&mut z, &mut a, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
        assert_eq!(cmds(&out), [cmd::RES_STARTMATCH, cmd::NTF_STARTMATCH]);
        let other = z.rooms.take_outbox(10002);
        assert_eq!(cmds(&other), [cmd::NTF_STARTMATCH]);
        assert_ne!(key(&out[1]), key(&other[0]));

        // Another room cannot take the server while the match runs.
        create(&mut z, &mut c);
        let refused = send(&mut z, &mut c, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
        assert_eq!(ResStartMatch::from_bytes(&refused[0].body).unwrap().0, room_err::CANNOT_FIND_DSAGENT);

        // Joining the same match again keeps the key.
        let again = send(&mut z, &mut b, cmd::REQ_JOINMATCH, &ReqJoinMatch(0));
        assert_eq!(ResJoinMatch::from_bytes(&again[0].body).unwrap().ds.ds_key, key(&other[0]));
        let texts = server.join().unwrap();
        assert_eq!(texts[0].lines().count(), 4);
        assert_eq!(texts[0].lines().nth(1), Some("room mode=2 map=22 flags=0 max=8"));
        assert_eq!(texts[1].lines().count(), 2);
        assert_eq!(texts[0].lines().next(), texts[1].lines().next());

        // The server does not answer any more: nobody is sent.
        let out = send(&mut z, &mut a, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
        assert_eq!(ResStartMatch::from_bytes(&out[0].body).unwrap().0, room_err::CANNOT_FIND_DSAGENT);
    }

    /// With a lobby manager two rooms play at the same time, each on the port the manager names.
    #[test]
    fn a_lobby_manager_gives_every_room_a_port() {
        let (port, server) = crate::tickets::tests::fake_lobbies("the-right-secret-1", &[Some(7801), Some(7802), Some(7801)]);
        let mut z = svc(&format!("[dedicated_server]\nenabled = true\nhost = \"127.0.0.1\"\nport = 7790\nsecret = \"the-right-secret-1\"\nlobby_port = {port}\n"));
        let (mut a, mut b, mut c) = (player(&mut z, 10001, "Ana"), player(&mut z, 10002, "Ben"), player(&mut z, 10003, "Cy"));
        let id = create(&mut z, &mut a);
        create(&mut z, &mut b);
        for (who, want) in [(&mut a, 7801), (&mut b, 7802)] {
            let out = send(&mut z, who, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
            assert_eq!(cmds(&out), [cmd::RES_STARTMATCH, cmd::NTF_STARTMATCH]);
            assert_eq!(NtfStartMatch::from_bytes(&out[1].body).unwrap().ds.port, want);
        }
        send(&mut z, &mut c, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id: id, ..Default::default() });
        let late = send(&mut z, &mut c, cmd::REQ_JOINMATCH, &ReqJoinMatch(0));
        assert_eq!(ResJoinMatch::from_bytes(&late[0].body).unwrap().ds.port, 7801);
        let texts = server.join().unwrap();
        assert!(!texts[2].contains("room "));
        assert_eq!(texts[0].lines().next(), texts[2].lines().next());
    }

    #[test]
    fn match_exit_updates_the_room_and_keeps_the_profile() {
        use af_proto::match_results::{C2ZN_ReqQuitMatch, ZN2C_NtfQuitMatch};

        let (port, dedicated) = crate::tickets::tests::fake_server("match-exit-secret", 1);
        let mut z = svc(&format!("[dedicated_server]\nenabled = true\nhost = \"127.0.0.1\"\nsecret = \"match-exit-secret\"\nlobby_port = {port}\n"));
        let (mut a, mut b, mut c, mut other) = (
            player(&mut z, 10001, "Ana"),
            player(&mut z, 10002, "Ben"),
            player(&mut z, 10003, "Cy"),
            player(&mut z, 10004, "Dan"),
        );
        let room_id = create(&mut z, &mut a);
        create(&mut z, &mut other);
        send(&mut z, &mut b, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id, ..Default::default() });
        send(&mut z, &mut a, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
        dedicated.join().unwrap();
        send(&mut z, &mut c, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id, ..Default::default() });
        z.rooms.take_outbox(a.uin);
        z.rooms.take_outbox(b.uin);
        assert!(z.rooms.room_of(a.uin).unwrap().tickets.is_some());
        let before = z.store.load_player(a.uin).unwrap().unwrap();

        let out = send(&mut z, &mut a, cmd::REQ_SETINMATCH, &ReqSetInMatch(1));
        assert!(out.is_empty());
        for uin in [b.uin, c.uin] {
            let pushed = z.rooms.take_outbox(uin);
            assert_eq!(cmds(&pushed), [cmd::NTF_SETINMATCH]);
            assert_eq!(NtfSetInMatch::from_bytes(&pushed[0].body).unwrap().0, 0);
        }

        let out = send(&mut z, &mut a, C2ZN_ReqQuitMatch::CMD, &C2ZN_ReqQuitMatch { padding: 1 });
        assert_eq!(cmds(&out), [cmd::RES_QUITMATCH, ZN2C_NtfQuitMatch::CMD]);
        assert_eq!(ResQuitMatch::from_bytes(&out[0].body).unwrap().0, err::ZONE_SUCC);
        assert_eq!(ZN2C_NtfQuitMatch::from_bytes(&out[1].body).unwrap().seat_index, 0);
        for uin in [b.uin, c.uin] {
            assert_eq!(z.rooms.take_outbox(uin), [out[1].clone()]);
        }
        let room = z.rooms.room_of(a.uin).unwrap();
        assert!(room.playing && room.tickets.is_some());
        // A returned participant and a late arrival are both waiting.
        assert_eq!(z.friend_status(a.uin).status, af_proto::friend::state::ONLINE);
        assert_eq!(z.friend_status(b.uin).status, af_proto::friend::state::IN_GAME);
        assert_eq!(z.friend_status(c.uin).status, af_proto::friend::state::ONLINE);
        assert_eq!(room.member(b.uin).unwrap().state, player::STATE_IN_MATCH);
        assert_eq!(room.member(a.uin).unwrap().state, player::STATE_UNREADY);

        let out = send(&mut z, &mut b, cmd::REQ_SETINMATCH, &ReqSetInMatch(0));
        assert_eq!(cmds(&out), [ZN2C_NtfQuitMatch::CMD, ZN2C_NtfSyncMatchRoomState::CMD]);
        assert_eq!(ZN2C_NtfQuitMatch::from_bytes(&out[0].body).unwrap().seat_index, 1);
        assert_eq!(ZN2C_NtfSyncMatchRoomState::from_bytes(&out[1].body).unwrap().room_flags, 0);
        for uin in [a.uin, c.uin] {
            assert_eq!(z.rooms.take_outbox(uin), out);
        }
        assert!(z.rooms.take_outbox(other.uin).is_empty());
        let room = z.rooms.room_of(a.uin).unwrap();
        assert!(!room.playing && room.tickets.is_none());
        assert!(room.members.iter().all(|m| m.state == player::STATE_UNREADY));
        let after = z.store.load_player(a.uin).unwrap().unwrap();
        assert_eq!((after.experience, after.wallet), (before.experience, before.wallet));

        assert!(send(&mut z, &mut b, cmd::REQ_SETINMATCH, &ReqSetInMatch(1)).is_empty());
        let duplicate = send(&mut z, &mut a, C2ZN_ReqQuitMatch::CMD, &C2ZN_ReqQuitMatch::default());
        assert_eq!(cmds(&duplicate), [cmd::RES_QUITMATCH]);
        assert!(z.rooms.take_outbox(b.uin).is_empty());
    }

    #[test]
    fn last_active_member_disconnect_returns_late_arrival_to_waiting_room() {
        let mut z = svc("[dedicated_server]\nenabled = true\nhost = \"127.0.0.1\"\n");
        let (mut a, mut b) = (player(&mut z, 10001, "Ana"), player(&mut z, 10002, "Ben"));
        let room_id = create(&mut z, &mut a);
        send(&mut z, &mut a, cmd::REQ_STARTMATCH, &ReqSetInMatch(0));
        send(&mut z, &mut b, cmd::REQ_ENTERMATCHROOMBYID, &ReqEnterMatchRoomById { room_id, ..Default::default() });
        let out = send(&mut z, &mut b, cmd::REQ_SETINMATCH, &ReqSetInMatch(1));
        assert!(out.is_empty());
        assert_eq!(cmds(&z.rooms.take_outbox(a.uin)), [cmd::NTF_ENTERMATCHROOM]);

        z.on_disconnect(a.uin);
        let out = z.rooms.take_outbox(b.uin);
        assert_eq!(cmds(&out), [cmd::NTF_LEAVEMATCHROOM, cmd::NTF_CHANGEMATCHROOMOWNER, ZN2C_NtfSyncMatchRoomState::CMD]);
        let room = z.rooms.room_of(b.uin).unwrap();
        assert_eq!(room.owner, b.uin);
        assert!(!room.playing);
        let out = send(&mut z, &mut b, cmd::REQ_JOINMATCH, &ReqJoinMatch(0));
        assert_eq!(ResJoinMatch::from_bytes(&out[0].body).unwrap().result, room_err::BADROOMID);
    }

    #[test]
    fn camp_change_moves_to_the_other_half() {
        let mut z = svc("");
        let mut a = player(&mut z, 10001, "Ana");
        create(&mut z, &mut a);
        let out = send(&mut z, &mut a, cmd::REQ_CHANGEMATCHROOMCAMP, &ReqChangeMatchRoomCamp(0));
        assert_eq!(cmds(&out), [cmd::RES_CHANGEMATCHROOMCAMP, cmd::NTF_CHANGEMATCHROOMCAMP]);
        let n = NtfChangeMatchRoomCamp::from_bytes(&out[1].body).unwrap();
        assert_eq!((n.old_seat, n.new_seat), (0, 16));
    }
}
