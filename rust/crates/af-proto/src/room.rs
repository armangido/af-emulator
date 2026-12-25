//! Channel switch, match rooms and the hand-off to a dedicated server (`proto_c2zn.tdr`).
//!
//! Every layout and command ID here was read from PH's own `TGame/TDR/proto_c2zn.tdr` and is
//! checked by [`crate::verify`] at start. Only the messages the room flow needs are modelled.

use crate::{Message, Spec, TdrStruct, arr, f, fixed, nest, s};
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrError, Writer};

pub mod launch;

pub mod cmd {
    pub const REQ_MATCHROOMLIST: u16 = 0xA100;
    pub const RES_MATCHROOMLIST: u16 = 0xA102;
    pub const REQ_ENTERMATCHROOMBYID: u16 = 0xA103;
    pub const REQ_ENTERMATCHROOMQUICKLY: u16 = 0xA104;
    pub const RES_ENTERMATCHROOM: u16 = 0xA105;
    pub const NTF_ENTERMATCHROOM: u16 = 0xA106;
    pub const REQ_LEAVEMATCHROOM: u16 = 0xA107;
    pub const RES_LEAVEMATCHROOM: u16 = 0xA108;
    pub const NTF_LEAVEMATCHROOM: u16 = 0xA109;
    pub const REQ_CREATEMATCHROOM: u16 = 0xA10A;
    pub const RES_CREATEMATCHROOM: u16 = 0xA10B;
    pub const NTF_CHANGEMATCHROOMOWNER: u16 = 0xA10C;
    pub const REQ_CHANGEMATCHROOMCAMP: u16 = 0xA10D;
    pub const RES_CHANGEMATCHROOMCAMP: u16 = 0xA10E;
    pub const NTF_CHANGEMATCHROOMCAMP: u16 = 0xA10F;
    pub const REQ_SETREADYTOMATCH: u16 = 0xA110;
    pub const NTF_SETREADY: u16 = 0xA112;
    pub const REQ_STARTMATCH: u16 = 0xA113;
    pub const RES_STARTMATCH: u16 = 0xA114;
    pub const REQ_JOINMATCH: u16 = 0xA115;
    pub const RES_JOINMATCH: u16 = 0xA116;
    pub const REQ_QUITMATCH: u16 = 0xA117;
    pub const RES_QUITMATCH: u16 = 0xA118;
    pub const NTF_STARTMATCH: u16 = 0xA11A;
    pub const REQ_SETINMATCH: u16 = 0xA11C;
    pub const NTF_SETINMATCH: u16 = 0xA11D;
    pub const REQ_SETMATCHSETTINGS: u16 = 0xA11E;
    pub const NTF_SETMATCHSETTINGS: u16 = 0xA11F;
    pub const NTF_DSEXIT: u16 = 0xA12D;
    pub const REQ_SWITCHLOCALCHANNEL: u16 = 0xA12E;
    pub const RES_SWITCHLOCALCHANNEL: u16 = 0xA12F;
}

/// `EPlayerState_*` and `EPlayerFlag_*` values from the metalib.
pub mod player {
    pub const STATE_UNREADY: i32 = 0x8;
    pub const STATE_READY_TO_MATCH: i32 = 0x9;
    pub const STATE_READY_TO_OBSERVE: i32 = 0xA;
    pub const STATE_IN_MATCH: i32 = 0xC;
    pub const FLAG_ROOM_OWNER: u16 = 0x4;
}

/// Zone result codes used by the room flow (metalib macros).
pub mod room_err {
    pub const BADROOMID: u16 = 0x105;
    pub const CHANNEL_ROOM_FULL: u16 = 0x150;
    pub const CHANNEL_BADID: u16 = 0x151;
    pub const CHANNEL_FULL: u16 = 0x152;
    pub const CHANNEL_NOT_JOIN_CLAN: u16 = 0x156;
    pub const CANNOT_FIND_DSAGENT: u16 = 0x19C;
    pub const ROOM_FULL: u16 = 0x190;
    pub const ROOM_PWD_ERROR: u16 = 0x191;
    pub const ROOM_FORBID_HALF_JOIN: u16 = 0x193;
    pub const GAME_READY_COUNT_NOT_BALANCED: u16 = 0x196;
    pub const GAME_FORBID_HALF_JOINGAME: u16 = 0x19e;
    pub const GAME_NO_PLAYER_READY_TO_FIGHT: u16 = 0x19f;
    pub const ROOM_NEED_PWD: u16 = 0x192;
}

pub const ROOM_MACROS: &[(&str, i32)] = &[
    ("ID_C2ZN_REQ_MATCHROOMLIST", cmd::REQ_MATCHROOMLIST as i32),
    ("ID_ZN2C_RES_MATCHROOMLIST", cmd::RES_MATCHROOMLIST as i32),
    ("ID_C2ZN_REQ_ENTERMATCHROOMBYID", cmd::REQ_ENTERMATCHROOMBYID as i32),
    ("ID_C2ZN_REQ_ENTERMATCHROOMQUICKLY", cmd::REQ_ENTERMATCHROOMQUICKLY as i32),
    ("ID_ZN2C_RES_ENTERMATCHROOM", cmd::RES_ENTERMATCHROOM as i32),
    ("ID_ZN2C_NTF_ENTERMATCHROOM", cmd::NTF_ENTERMATCHROOM as i32),
    ("ID_C2ZN_REQ_LEAVEMATCHROOM", cmd::REQ_LEAVEMATCHROOM as i32),
    ("ID_ZN2C_RES_LEAVEMATCHROOM", cmd::RES_LEAVEMATCHROOM as i32),
    ("ID_ZN2C_NTF_LEAVEMATCHROOM", cmd::NTF_LEAVEMATCHROOM as i32),
    ("ID_C2ZN_REQ_CREATEMATCHROOM", cmd::REQ_CREATEMATCHROOM as i32),
    ("ID_ZN2C_RES_CREATEMATCHROOM", cmd::RES_CREATEMATCHROOM as i32),
    ("ID_ZN2C_NTF_CHANGEMATCHROOMOWNER", cmd::NTF_CHANGEMATCHROOMOWNER as i32),
    ("ID_C2ZN_REQ_CHANGEMATCHROOMCAMP", cmd::REQ_CHANGEMATCHROOMCAMP as i32),
    ("ID_ZN2C_RES_CHANGEMATCHROOMCAMP", cmd::RES_CHANGEMATCHROOMCAMP as i32),
    ("ID_ZN2C_NTF_CHANGEMATCHROOMCAMP", cmd::NTF_CHANGEMATCHROOMCAMP as i32),
    ("ID_C2ZN_REQ_SETREADYTOMATCH", cmd::REQ_SETREADYTOMATCH as i32),
    ("ID_ZN2C_NTF_SETREADY", cmd::NTF_SETREADY as i32),
    ("ID_C2ZN_REQ_STARTMATCH", cmd::REQ_STARTMATCH as i32),
    ("ID_ZN2C_RES_STARTMATCH", cmd::RES_STARTMATCH as i32),
    ("ID_C2ZN_REQ_JOINMATCH", cmd::REQ_JOINMATCH as i32),
    ("ID_ZN2C_RES_JOINMATCH", cmd::RES_JOINMATCH as i32),
    ("ID_ZN2C_RES_QUITMATCH", cmd::RES_QUITMATCH as i32),
    ("ID_ZN2C_NTF_STARTMATCH", cmd::NTF_STARTMATCH as i32),
    ("ID_C2ZN_REQ_SETINMATCH", cmd::REQ_SETINMATCH as i32),
    ("ID_ZN2C_NTF_SETINMATCH", cmd::NTF_SETINMATCH as i32),
    ("ID_C2ZN_REQ_SETMATCHSETTINGS", cmd::REQ_SETMATCHSETTINGS as i32),
    ("ID_ZN2C_NTF_SETMATCHSETTINGS", cmd::NTF_SETMATCHSETTINGS as i32),
    ("ID_ZN2C_NTF_DSEXIT", cmd::NTF_DSEXIT as i32),
    ("ID_C2ZN_REQ_SWITCHLOCALCHANNEL", cmd::REQ_SWITCHLOCALCHANNEL as i32),
    ("ID_ZN2C_RES_SWITCHLOCALCHANNEL", cmd::RES_SWITCHLOCALCHANNEL as i32),
    ("EPlayerState_Unready", player::STATE_UNREADY),
    ("EPlayerState_ReadyToMatch", player::STATE_READY_TO_MATCH),
    ("EPlayerState_ReadyToObserve", player::STATE_READY_TO_OBSERVE),
    ("EPlayerState_InMatch", player::STATE_IN_MATCH),
    ("EPlayerFlag_RoomOwner", player::FLAG_ROOM_OWNER as i32),
    ("ZONE_FAIL_BADROOMID", room_err::BADROOMID as i32),
    ("ZONE_FAIL_CHANNEL_ROOM_FULL", room_err::CHANNEL_ROOM_FULL as i32),
    ("ZONE_FAIL_CHANNEL_BADID", room_err::CHANNEL_BADID as i32),
    ("ZONE_FAIL_CHANNEL_FULL", room_err::CHANNEL_FULL as i32),
    ("ZONE_FAIL_CHANNEL_NOT_JOIN_CLAN", room_err::CHANNEL_NOT_JOIN_CLAN as i32),
    ("ZONE_GAME_CANNOT_FIND_DSAGENT", room_err::CANNOT_FIND_DSAGENT as i32),
    ("ZONE_ROOM_ROOMFULL", room_err::ROOM_FULL as i32),
    ("ZONE_ROOM_PWD_ERROR", room_err::ROOM_PWD_ERROR as i32),
    ("ZONE_ROOM_FORBID_HALF_JOIN", room_err::ROOM_FORBID_HALF_JOIN as i32),
    ("ZONE_GAME_READY_COUNT_NOT_BALANCED", room_err::GAME_READY_COUNT_NOT_BALANCED as i32),
    ("ZONE_GAME_FORBID_HALF_JOINGAME", room_err::GAME_FORBID_HALF_JOINGAME as i32),
    ("ZONE_GAME_NO_PLAYER_READY_TO_FIGHT", room_err::GAME_NO_PLAYER_READY_TO_FIGHT as i32),
    ("ZONE_ROOM_NEED_PWD", room_err::ROOM_NEED_PWD as i32),
];

macro_rules! message {
    ($t:ty, $id:expr, $macro:literal) => {
        impl Message for $t {
            const CMD: u16 = $id;
            const CMD_MACRO: &'static str = $macro;
        }
    };
}

/// A struct with one fixed-size field of a scalar type.
macro_rules! one_field {
    ($t:ident, $name:literal, $field:literal, $ty:ty, $tid:expr, $size:expr, $w:ident, $r:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub struct $t(pub $ty);
        impl TdrStruct for $t {
            const SPEC: Spec = Spec { name: $name, native_size: $size, fields: &[f($field, $tid, $size)] };
            fn encode(&self, w: &mut Writer) -> Result<()> {
                w.$w(self.0);
                Ok(())
            }
            fn decode(r: &mut Reader<'_>) -> Result<Self> {
                Ok(Self(r.$r()?))
            }
        }
    };
}

// ---------------------------------------------------------------- A12E / A12F

one_field!(ReqSwitchLocalChannel, "C2ZN_ReqSwitchLocalChannel", "SubChannelId", u32, U32, 4, u32, u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResSwitchLocalChannel {
    pub result: u16,
    pub sub_channel_id: u32,
}

impl TdrStruct for ResSwitchLocalChannel {
    const SPEC: Spec = Spec { name: "ZN2C_ResSwitchLocalChannel", native_size: 6, fields: &[f("Result", U16, 2), f("SubChannelId", U32, 4)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result).u32(self.sub_channel_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, sub_channel_id: r.u32()? })
    }
}
message!(ResSwitchLocalChannel, cmd::RES_SWITCHLOCALCHANNEL, "ID_ZN2C_RES_SWITCHLOCALCHANNEL");

// ---------------------------------------------------------------- shared structs

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MatchSettings {
    pub mode_id: i32,
    pub map_id: i16,
    pub map_string: String,
    pub sub_mode_id: i32,
    pub flags: u32,
    pub kind: i16,
    pub value: i16,
    pub respawn_time: i16,
    pub recode_type: i16,
    pub live_delay_sec: i16,
}

impl TdrStruct for MatchSettings {
    const SPEC: Spec = Spec {
        name: "MatchSettings",
        native_size: 25,
        fields: &[
            f("ModeId", I32, 4),
            f("MapId", I16, 2),
            s("MapString", 32),
            f("SubModeId", I32, 4),
            f("Flags", U32, 4),
            f("Type", I16, 2),
            f("Value", I16, 2),
            f("RespawnTime", I16, 2),
            f("RecodeType", I16, 2),
            f("LiveDelaySec", I16, 2),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.mode_id).i16(self.map_id).string(&self.map_string, 32)?;
        w.i32(self.sub_mode_id).u32(self.flags).i16(self.kind).i16(self.value);
        w.i16(self.respawn_time).i16(self.recode_type).i16(self.live_delay_sec);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            mode_id: r.i32()?,
            map_id: r.i16()?,
            map_string: r.string(32)?,
            sub_mode_id: r.i32()?,
            flags: r.u32()?,
            kind: r.i16()?,
            value: r.i16()?,
            respawn_time: r.i16()?,
            recode_type: r.i16()?,
            live_delay_sec: r.i16()?,
        })
    }
}

/// Where the client connects for the match. `ip` uses [`crate::login::wire_ip`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GameServerInfo {
    pub ip: u32,
    pub port: u16,
    /// AES-128 key for the client's UDP socket to the dedicated server.
    pub ds_key: [u8; 16],
    pub domain: String,
    pub use_domain: bool,
}

impl TdrStruct for GameServerInfo {
    const SPEC: Spec = Spec {
        name: "GameServerInfo",
        native_size: 24,
        fields: &[f("Ip", IP, 4), f("Port", I16, 2), fixed("DSKey", U8, 1, 16), s("Domain", 128), f("IsUseDomain", U8, 1)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.ip).u16(self.port).bytes(&self.ds_key).string(&self.domain, 128)?.u8(u8::from(self.use_domain));
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let ip = r.u32()?;
        let port = r.u16()?;
        let ds_key: [u8; 16] = r.bytes(16)?.try_into().expect("16 bytes");
        Ok(Self { ip, port, ds_key, domain: r.string(128)?, use_domain: r.u8()? != 0 })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MatchRoomPlayerInfo {
    pub uin: u64,
    pub nickname: String,
    pub state: i32,
    pub flags: u16,
    pub seat_index: i16,
    pub spec_equip_flags: u32,
}

impl TdrStruct for MatchRoomPlayerInfo {
    const SPEC: Spec = Spec {
        name: "MatchRoomPlayerInfo",
        native_size: 21,
        fields: &[f("Uin", U64, 8), s("NickName", 32), f("State", I32, 4), f("Flags", U16, 2), f("SeatIndex", I16, 2), f("SpecEquipFlags", U32, 4)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin).string(&self.nickname, 32)?.i32(self.state).u16(self.flags).i16(self.seat_index).u32(self.spec_equip_flags);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            uin: r.u64()?,
            nickname: r.string(32)?,
            state: r.i32()?,
            flags: r.u16()?,
            seat_index: r.i16()?,
            spec_equip_flags: r.u32()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BasicMatchRoomInfo {
    pub id: u64,
    pub display_id: i16,
    pub qq_talk_room_id: u64,
    pub name: String,
    pub owner_name: String,
    pub settings: MatchSettings,
    pub fighter_capacity: u8,
    pub observer_capacity: u8,
    pub fighter_count: u8,
    pub observer_count: u8,
}

impl TdrStruct for BasicMatchRoomInfo {
    const SPEC: Spec = Spec {
        name: "BasicMatchRoomInfo",
        native_size: 49,
        fields: &[
            f("Id", U64, 8),
            f("DisplayeId", I16, 2),
            f("QQTalkRoomId", U64, 8),
            s("Name", 64),
            s("OwnerName", 32),
            nest("MatchSettings", 56, "MatchSettings"),
            f("FighterCapacity", U8, 1),
            f("ObserverCapacity", U8, 1),
            f("FighterCount", U8, 1),
            f("ObserverCount", U8, 1),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.id).i16(self.display_id).u64(self.qq_talk_room_id).string(&self.name, 64)?.string(&self.owner_name, 32)?;
        self.settings.encode(w)?;
        w.u8(self.fighter_capacity).u8(self.observer_capacity).u8(self.fighter_count).u8(self.observer_count);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            id: r.u64()?,
            display_id: r.i16()?,
            qq_talk_room_id: r.u64()?,
            name: r.string(64)?,
            owner_name: r.string(32)?,
            settings: MatchSettings::decode(r)?,
            fighter_capacity: r.u8()?,
            observer_capacity: r.u8()?,
            fighter_count: r.u8()?,
            observer_count: r.u8()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MatchRoomInfo {
    pub room_id: u64,
    pub display_id: i16,
    pub qq_talk_room_id: u64,
    pub sub_channel_id: u32,
    pub name: String,
    pub settings: MatchSettings,
    pub fighter_capacity: u8,
    pub observer_capacity: u8,
    pub fighter_count: u8,
    pub observer_count: u8,
    pub players: Vec<MatchRoomPlayerInfo>,
}

impl TdrStruct for MatchRoomInfo {
    const SPEC: Spec = Spec {
        name: "MatchRoomInfo",
        native_size: 725,
        fields: &[
            f("RoomId", U64, 8),
            f("DisplayeId", I16, 2),
            f("QQTalkRoomId", U64, 8),
            f("SubChannelId", U32, 4),
            s("Name", 64),
            nest("MatchSettings", 56, "MatchSettings"),
            f("FighterCapacity", U8, 1),
            f("ObserverCapacity", U8, 1),
            f("FighterCount", U8, 1),
            f("ObserverCount", U8, 1),
            f("PlayerCount", U8, 1),
            arr("PlayerInfos", STRUCT, 52, 32, "PlayerCount", Some("MatchRoomPlayerInfo")),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        if self.players.len() > 32 {
            return Err(TdrError::ArrayTooLong { field: "PlayerInfos", count: self.players.len(), cap: 32 });
        }
        w.u64(self.room_id).i16(self.display_id).u64(self.qq_talk_room_id).u32(self.sub_channel_id).string(&self.name, 64)?;
        self.settings.encode(w)?;
        w.u8(self.fighter_capacity).u8(self.observer_capacity).u8(self.fighter_count).u8(self.observer_count);
        w.u8(self.players.len() as u8);
        for p in &self.players {
            p.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let room_id = r.u64()?;
        let display_id = r.i16()?;
        let qq_talk_room_id = r.u64()?;
        let sub_channel_id = r.u32()?;
        let name = r.string(64)?;
        let settings = MatchSettings::decode(r)?;
        let (fighter_capacity, observer_capacity, fighter_count, observer_count) = (r.u8()?, r.u8()?, r.u8()?, r.u8()?);
        let n = r.u8()?;
        let n = r.count("PlayerInfos", usize::from(n), 32)?;
        let players = (0..n).map(|_| MatchRoomPlayerInfo::decode(r)).collect::<Result<_>>()?;
        Ok(Self { room_id, display_id, qq_talk_room_id, sub_channel_id, name, settings, fighter_capacity, observer_capacity, fighter_count, observer_count, players })
    }
}

// ---------------------------------------------------------------- A100 / A102

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MatchRoomFilterInfo {
    pub mode_id: i32,
    pub map_id: i16,
    pub flags: u16,
    pub at_least_count: i8,
}

impl TdrStruct for MatchRoomFilterInfo {
    const SPEC: Spec = Spec {
        name: "MatchRoomFilterInfo",
        native_size: 9,
        fields: &[f("ModeId", I32, 4), f("MapId", I16, 2), f("Flags", U16, 2), f("AtLeastCount", I8, 1)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.mode_id).i16(self.map_id).u16(self.flags).i8(self.at_least_count);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { mode_id: r.i32()?, map_id: r.i16()?, flags: r.u16()?, at_least_count: r.i8()? })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReqMatchRoomList {
    pub filter: MatchRoomFilterInfo,
    pub start_index: i16,
    pub room_count: i16,
}

impl TdrStruct for ReqMatchRoomList {
    const SPEC: Spec = Spec {
        name: "C2ZN_ReqMatchRoomList",
        native_size: 13,
        fields: &[nest("FilterInfo", 9, "MatchRoomFilterInfo"), f("StartIndex", I16, 2), f("RoomCount", I16, 2)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        self.filter.encode(w)?;
        w.i16(self.start_index).i16(self.room_count);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { filter: MatchRoomFilterInfo::decode(r)?, start_index: r.i16()?, room_count: r.i16()? })
    }
}

/// [`ResMatchRoomList::flags`]: first packet of a list (the client drops the rooms it had).
pub const ROOM_LIST_FIRST: i16 = 0x1;
/// [`ResMatchRoomList::flags`]: last packet of a list (the client redraws the room list).
pub const ROOM_LIST_LAST: i16 = 0x2;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResMatchRoomList {
    pub result: u16,
    /// Named `TotalRoomNum` in the metalib, but TGame.exe's A102 handler (around 0x152216b) reads
    /// it as bits: [`ROOM_LIST_FIRST`] clears the list it holds before adding these rooms, and
    /// [`ROOM_LIST_LAST`] tells the room list screen (`OnTGOnlineDelegate_QueryRoomList`) to redraw.
    /// Without the second bit the screen never shows the rooms.
    pub flags: i16,
    pub rooms: Vec<BasicMatchRoomInfo>,
}

impl TdrStruct for ResMatchRoomList {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResMatchRoomList",
        native_size: 1574,
        fields: &[
            f("Result", U16, 2),
            f("TotalRoomNum", I16, 2),
            f("RoomCount", I16, 2),
            arr("RoomInfos", STRUCT, 174, 32, "RoomCount", Some("BasicMatchRoomInfo")),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        if self.rooms.len() > 32 {
            return Err(TdrError::ArrayTooLong { field: "RoomInfos", count: self.rooms.len(), cap: 32 });
        }
        w.u16(self.result).i16(self.flags).i16(self.rooms.len() as i16);
        for room in &self.rooms {
            room.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let flags = r.i16()?;
        let n = r.i16()?;
        let n = r.count("RoomInfos", usize::try_from(n).unwrap_or(usize::MAX), 32)?;
        Ok(Self { result, flags, rooms: (0..n).map(|_| BasicMatchRoomInfo::decode(r)).collect::<Result<_>>()? })
    }
}
message!(ResMatchRoomList, cmd::RES_MATCHROOMLIST, "ID_ZN2C_RES_MATCHROOMLIST");

// ---------------------------------------------------------------- A10A / A10B / A105 / A106

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReqCreateMatchRoom {
    pub name: String,
    pub settings: MatchSettings,
    pub fighter_capacity: u8,
    pub observer_capacity: u8,
    pub password: String,
    /// What the client proposes for the server; the zone answers with its own in A11A.
    pub game_server: GameServerInfo,
}

impl TdrStruct for ReqCreateMatchRoom {
    const SPEC: Spec = Spec {
        name: "C2ZN_ReqCreateMatchRoom",
        native_size: 53,
        fields: &[
            s("Name", 64),
            nest("MatchSettings", 56, "MatchSettings"),
            f("FighterCapacity", U8, 1),
            f("ObserverCapacity", U8, 1),
            s("Password", 8),
            nest("GameServerInfo", 151, "GameServerInfo"),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.string(&self.name, 64)?;
        self.settings.encode(w)?;
        w.u8(self.fighter_capacity).u8(self.observer_capacity).string(&self.password, 8)?;
        self.game_server.encode(w)
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            name: r.string(64)?,
            settings: MatchSettings::decode(r)?,
            fighter_capacity: r.u8()?,
            observer_capacity: r.u8()?,
            password: r.string(8)?,
            game_server: GameServerInfo::decode(r)?,
        })
    }
}

one_field!(ResCreateMatchRoom, "ZN2C_ResCreateMatchRoom", "Result", u16, U16, 2, u16, u16);
message!(ResCreateMatchRoom, cmd::RES_CREATEMATCHROOM, "ID_ZN2C_RES_CREATEMATCHROOM");

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReqEnterMatchRoomById {
    pub room_id: u64,
    pub password: String,
    pub is_tracing: i8,
}

impl TdrStruct for ReqEnterMatchRoomById {
    const SPEC: Spec = Spec {
        name: "C2ZN_ReqEnterMatchRoomById",
        native_size: 10,
        fields: &[f("RoomId", U64, 8), s("Password", 8), f("IsTracing", I8, 1)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.room_id).string(&self.password, 8)?.i8(self.is_tracing);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { room_id: r.u64()?, password: r.string(8)?, is_tracing: r.i8()? })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResEnterMatchRoom {
    pub result: u16,
    pub room: MatchRoomInfo,
}

impl TdrStruct for ResEnterMatchRoom {
    const SPEC: Spec = Spec { name: "ZN2C_ResEnterMatchRoom", native_size: 727, fields: &[f("Result", U16, 2), nest("RoomInfo", 1811, "MatchRoomInfo")] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        self.room.encode(w)
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, room: MatchRoomInfo::decode(r)? })
    }
}
message!(ResEnterMatchRoom, cmd::RES_ENTERMATCHROOM, "ID_ZN2C_RES_ENTERMATCHROOM");

/// A106: another player came into the room.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NtfEnterMatchRoom(pub MatchRoomPlayerInfo);

impl TdrStruct for NtfEnterMatchRoom {
    const SPEC: Spec = Spec { name: "ZN2C_NtfEnterMatchRoom", native_size: 21, fields: &[nest("PlayerInfo", 52, "MatchRoomPlayerInfo")] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        self.0.encode(w)
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self(MatchRoomPlayerInfo::decode(r)?))
    }
}
message!(NtfEnterMatchRoom, cmd::NTF_ENTERMATCHROOM, "ID_ZN2C_NTF_ENTERMATCHROOM");

// ---------------------------------------------------------------- A107 / A108 / A109

one_field!(ReqLeaveMatchRoom, "C2ZN_ReqLeaveMatchRoom", "Reason", u16, U16, 2, u16, u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResLeaveMatchRoom {
    pub result: u16,
    pub reason: u16,
}

impl TdrStruct for ResLeaveMatchRoom {
    const SPEC: Spec = Spec { name: "ZN2C_ResLeaveMatchRoom", native_size: 4, fields: &[f("Result", U16, 2), f("Reason", U16, 2)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result).u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, reason: r.u16()? })
    }
}
message!(ResLeaveMatchRoom, cmd::RES_LEAVEMATCHROOM, "ID_ZN2C_RES_LEAVEMATCHROOM");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NtfLeaveMatchRoom {
    pub seat_index: i16,
    pub reason: u16,
}

impl TdrStruct for NtfLeaveMatchRoom {
    const SPEC: Spec = Spec { name: "ZN2C_NtfLeaveMatchRoom", native_size: 4, fields: &[f("SeatIndex", I16, 2), f("Reason", U16, 2)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.seat_index).u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { seat_index: r.i16()?, reason: r.u16()? })
    }
}
message!(NtfLeaveMatchRoom, cmd::NTF_LEAVEMATCHROOM, "ID_ZN2C_NTF_LEAVEMATCHROOM");

// ---------------------------------------------------------------- settings / ready

/// A11E and A11F carry the same body.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReqSetMatchSettings(pub MatchSettings);

impl TdrStruct for ReqSetMatchSettings {
    const SPEC: Spec = Spec { name: "C2ZN_ReqSetMatchSettings", native_size: 25, fields: &[nest("MatchSettings", 56, "MatchSettings")] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        self.0.encode(w)
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self(MatchSettings::decode(r)?))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NtfSetMatchSettings(pub MatchSettings);

impl TdrStruct for NtfSetMatchSettings {
    const SPEC: Spec = Spec { name: "ZN2C_NtfSetMatchSettings", native_size: 25, fields: &[nest("MatchSettings", 56, "MatchSettings")] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        self.0.encode(w)
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self(MatchSettings::decode(r)?))
    }
}
message!(NtfSetMatchSettings, cmd::NTF_SETMATCHSETTINGS, "ID_ZN2C_NTF_SETMATCHSETTINGS");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NtfSetReady {
    pub seat_index: i16,
    pub ready_state: i32,
}

impl TdrStruct for NtfSetReady {
    const SPEC: Spec = Spec { name: "ZN2C_NtfSetReady", native_size: 6, fields: &[f("SeatIndex", I16, 2), f("ReadyState", I32, 4)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.seat_index).i32(self.ready_state);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { seat_index: r.i16()?, ready_state: r.i32()? })
    }
}
message!(NtfSetReady, cmd::NTF_SETREADY, "ID_ZN2C_NTF_SETREADY");

// ---------------------------------------------------------------- A113 / A114 / A11A / A116 / A12D

one_field!(ResStartMatch, "ZN2C_ResStartMatch", "Result", u16, U16, 2, u16, u16);
message!(ResStartMatch, cmd::RES_STARTMATCH, "ID_ZN2C_RES_STARTMATCH");

/// A11A: the room's match started; connect to `ds`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NtfStartMatch {
    pub result: u16,
    pub ds: GameServerInfo,
}

impl TdrStruct for NtfStartMatch {
    const SPEC: Spec = Spec { name: "ZN2C_NtfStartMatch", native_size: 26, fields: &[f("Result", U16, 2), nest("DSInfo", 151, "GameServerInfo")] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        self.ds.encode(w)
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, ds: GameServerInfo::decode(r)? })
    }
}
message!(NtfStartMatch, cmd::NTF_STARTMATCH, "ID_ZN2C_NTF_STARTMATCH");

one_field!(ReqJoinMatch, "C2ZN_ReqJoinMatch", "PlayMode", i16, I16, 2, i16, i16);

/// A116: answer to a late join into a running match; same server info as A11A.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResJoinMatch {
    pub result: u16,
    pub ds: GameServerInfo,
}

impl TdrStruct for ResJoinMatch {
    const SPEC: Spec = Spec { name: "ZN2C_ResJoinMatch", native_size: 26, fields: &[f("Result", U16, 2), nest("DSInfo", 151, "GameServerInfo")] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        self.ds.encode(w)
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, ds: GameServerInfo::decode(r)? })
    }
}
message!(ResJoinMatch, cmd::RES_JOINMATCH, "ID_ZN2C_RES_JOINMATCH");

one_field!(ResQuitMatch, "ZN2C_ResQuitMatch", "Result", u16, U16, 2, u16, u16);
message!(ResQuitMatch, cmd::RES_QUITMATCH, "ID_ZN2C_RES_QUITMATCH");

one_field!(NtfDsExit, "ZN2C_NtfDSExit", "Result", u16, U16, 2, u16, u16);
message!(NtfDsExit, cmd::NTF_DSEXIT, "ID_ZN2C_NTF_DSEXIT");

// ---------------------------------------------------------------- owner / camp / in-match

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NtfChangeMatchRoomOwner {
    pub old_seat: i16,
    pub new_seat: i16,
    pub password: String,
}

impl TdrStruct for NtfChangeMatchRoomOwner {
    const SPEC: Spec = Spec {
        name: "ZN2C_NtfChangeMatchRoomOwner",
        native_size: 5,
        fields: &[f("OldSeatIndex", I16, 2), f("NewSeatIndex", I16, 2), s("Password", 8)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.old_seat).i16(self.new_seat).string(&self.password, 8)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { old_seat: r.i16()?, new_seat: r.i16()?, password: r.string(8)? })
    }
}
message!(NtfChangeMatchRoomOwner, cmd::NTF_CHANGEMATCHROOMOWNER, "ID_ZN2C_NTF_CHANGEMATCHROOMOWNER");

one_field!(ReqChangeMatchRoomCamp, "C2ZN_ReqChangeMatchRoomCamp", "Camp", u8, U8, 1, u8, u8);
one_field!(ResChangeMatchRoomCamp, "ZN2C_ResChangeMatchRoomCamp", "Result", u16, U16, 2, u16, u16);
message!(ResChangeMatchRoomCamp, cmd::RES_CHANGEMATCHROOMCAMP, "ID_ZN2C_RES_CHANGEMATCHROOMCAMP");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NtfChangeMatchRoomCamp {
    pub old_seat: i16,
    pub new_seat: i16,
}

impl TdrStruct for NtfChangeMatchRoomCamp {
    const SPEC: Spec = Spec { name: "ZN2C_NtfChangeMatchRoomCamp", native_size: 4, fields: &[f("OldSeatIndex", I16, 2), f("NewSeatIndex", I16, 2)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.old_seat).i16(self.new_seat);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { old_seat: r.i16()?, new_seat: r.i16()? })
    }
}
message!(NtfChangeMatchRoomCamp, cmd::NTF_CHANGEMATCHROOMCAMP, "ID_ZN2C_NTF_CHANGEMATCHROOMCAMP");

one_field!(ReqSetInMatch, "C2ZN_ReqSetInMatch", "IsInMatch", i8, I8, 1, i8, i8);
one_field!(NtfSetInMatch, "ZN2C_NtfSetInMatch", "SeatIndex", i16, I16, 2, i16, i16);
message!(NtfSetInMatch, cmd::NTF_SETINMATCH, "ID_ZN2C_NTF_SETINMATCH");

pub const ROOM_SPECS: &[Spec] = &[
    ReqSwitchLocalChannel::SPEC,
    ResSwitchLocalChannel::SPEC,
    MatchSettings::SPEC,
    GameServerInfo::SPEC,
    MatchRoomPlayerInfo::SPEC,
    BasicMatchRoomInfo::SPEC,
    MatchRoomInfo::SPEC,
    MatchRoomFilterInfo::SPEC,
    ReqMatchRoomList::SPEC,
    ResMatchRoomList::SPEC,
    ReqCreateMatchRoom::SPEC,
    ResCreateMatchRoom::SPEC,
    ReqEnterMatchRoomById::SPEC,
    ResEnterMatchRoom::SPEC,
    NtfEnterMatchRoom::SPEC,
    ReqLeaveMatchRoom::SPEC,
    ResLeaveMatchRoom::SPEC,
    NtfLeaveMatchRoom::SPEC,
    ReqSetMatchSettings::SPEC,
    NtfSetMatchSettings::SPEC,
    NtfSetReady::SPEC,
    ResStartMatch::SPEC,
    NtfStartMatch::SPEC,
    ReqJoinMatch::SPEC,
    ResJoinMatch::SPEC,
    ResQuitMatch::SPEC,
    NtfDsExit::SPEC,
    NtfChangeMatchRoomOwner::SPEC,
    ReqChangeMatchRoomCamp::SPEC,
    ResChangeMatchRoomCamp::SPEC,
    NtfChangeMatchRoomCamp::SPEC,
    ReqSetInMatch::SPEC,
    NtfSetInMatch::SPEC,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_server_info_round_trip_and_size() {
        let g = GameServerInfo { ip: crate::login::wire_ip("192.168.1.5".parse().unwrap()), port: 7790, ds_key: [7; 16], domain: String::new(), use_domain: false };
        let b = g.to_bytes().unwrap();
        // ip 4 + port 2 + key 16 + empty string (u32 len 1 + NUL) + flag 1
        assert_eq!(b.len(), 28);
        assert_eq!(&b[..4], &[5, 1, 168, 192]);
        assert_eq!(GameServerInfo::from_bytes(&b).unwrap(), g);
    }

    #[test]
    fn create_room_round_trip() {
        let r = ReqCreateMatchRoom {
            name: "room".into(),
            settings: MatchSettings { mode_id: 3, map_id: 22, map_string: "Bio-Factory_22".into(), ..Default::default() },
            fighter_capacity: 8,
            observer_capacity: 2,
            password: String::new(),
            game_server: GameServerInfo { ip: u32::MAX, port: 7777, ..Default::default() },
        };
        assert_eq!(ReqCreateMatchRoom::from_bytes(&r.to_bytes().unwrap()).unwrap(), r);
    }
}
