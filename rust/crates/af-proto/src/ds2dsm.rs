// @generated from PH proto_ds2dsm.tdr by gen_tdr_structs.py (see tools/ds2dsm.py).
#![allow(non_camel_case_types, clippy::all)]
use crate::{FieldSpec, Message, Spec, TdrStruct, count_of};
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrError, Writer};

pub const PROTOCOL_MAGIC: i32 = 12867;
pub const _ERROR_NO_ERROR: i32 = 0;
pub const MAX_DSM_FORWARDING_LEN: i32 = 4096;
pub const _DS_STATE_READY: i32 = 0;
pub const _DS_STATE_PLAYING: i32 = 1;
pub const _DS_STATE_REPORTING: i32 = 2;
pub const _DS_STATE_ENDING: i32 = 3;
pub const _DS_STATE_RESTARTING: i32 = 4;
pub const _DS_STATE_ABNORMAL: i32 = 5;
pub const CONTROL_CMD_RESTART_GAME: i32 = 1;
pub const CONTROL_CMD_EXIT: i32 = 2;
pub const CONTROL_CMD_CHECK_RESTART_GAME: i32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DSDSMPkgHead {
    pub magic: u16,
    pub cmd: u16,
    pub head_len: u16,
    pub body_len: u16,
}

impl TdrStruct for DSDSMPkgHead {
    const SPEC: Spec = Spec { name: "DSDSMPkgHead", native_size: 8, fields: &[
        FieldSpec { name: "Magic", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Cmd", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "HeadLen", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "BodyLen", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.magic);
        w.u16(self.cmd);
        w.u16(self.head_len);
        w.u16(self.body_len);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let magic = r.u16()?;
        let cmd = r.u16()?;
        let head_len = r.u16()?;
        let body_len = r.u16()?;
        Ok(Self { magic, cmd, head_len, body_len })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DSMForwadingPacket {
    pub lease_id: i32,
    pub game_room_key: u64,
    pub dsid: i32,
    pub unique_id: i32,
    pub buff_len: i32,
    pub buff: Vec<i8>,
}

impl TdrStruct for DSMForwadingPacket {
    const SPEC: Spec = Spec { name: "DSMForwadingPacket", native_size: 4120, fields: &[
        FieldSpec { name: "LeaseID", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "GameRoomKey", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DSID", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "UniqueID", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "BuffLen", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Buff", type_id: I8, element_size: 1, capacity: 4096, string_capacity: 0, refer: Some("BuffLen"), nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.lease_id);
        w.u64(self.game_room_key);
        w.i32(self.dsid);
        w.i32(self.unique_id);
        w.i32(self.buff_len);
        let n = count_of(i64::from(self.buff_len), "Buff", 4096)?;
        if self.buff.len() > 4096 { return Err(TdrError::ArrayTooLong { field: "Buff", count: self.buff.len(), cap: 4096 }); }
        for i in 0..n { match self.buff.get(i) { Some(v) => { w.i8(*v); } None => { let v = 0; w.i8(v); } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let lease_id = r.i32()?;
        let game_room_key = r.u64()?;
        let dsid = r.i32()?;
        let unique_id = r.i32()?;
        let buff_len = r.i32()?;
        let n = r.count("Buff", usize::try_from(i64::from(buff_len)).unwrap_or(usize::MAX), 4096)?;
        let buff = (0..n).map(|_| Ok(r.i8()?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { lease_id, game_room_key, dsid, unique_id, buff_len, buff })
    }
}

impl Message for DSMForwadingPacket { const CMD: u16 = 0x0001; const CMD_MACRO: &'static str = "ID_DSM_FORWARDING_PACKET"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DSBasicInfo {
    pub ip: i32,
    pub port: u16,
    pub game_map: i32,
    pub game_mode: i32,
    pub player_num: i8,
    pub max_player_num: i8,
}

impl TdrStruct for DSBasicInfo {
    const SPEC: Spec = Spec { name: "DSBasicInfo", native_size: 16, fields: &[
        FieldSpec { name: "IP", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Port", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "GameMap", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "GameMode", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PlayerNum", type_id: I8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MaxPlayerNum", type_id: I8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.ip);
        w.u16(self.port);
        w.i32(self.game_map);
        w.i32(self.game_mode);
        w.i8(self.player_num);
        w.i8(self.max_player_num);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let ip = r.i32()?;
        let port = r.u16()?;
        let game_map = r.i32()?;
        let game_mode = r.i32()?;
        let player_num = r.i8()?;
        let max_player_num = r.i8()?;
        Ok(Self { ip, port, game_map, game_mode, player_num, max_player_num })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DSInfo {
    pub ds_basic_info: DSBasicInfo,
    pub game_map: String,
    pub time_limit: i32,
    pub state: i8,
    pub unique_id: i32,
}

impl TdrStruct for DSInfo {
    const SPEC: Spec = Spec { name: "DSInfo", native_size: 26, fields: &[
        FieldSpec { name: "DSBasicInfo", type_id: STRUCT, element_size: 16, capacity: 1, string_capacity: 0, refer: None, nested: Some("DSBasicInfo") },
        FieldSpec { name: "GameMap", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 128, refer: None, nested: None },
        FieldSpec { name: "TimeLimit", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "State", type_id: I8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "UniqueID", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        self.ds_basic_info.encode(w)?;
        w.string(&self.game_map, 128)?;
        w.i32(self.time_limit);
        w.i8(self.state);
        w.i32(self.unique_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let ds_basic_info = DSBasicInfo::decode(r)?;
        let game_map = r.string(128)?;
        let time_limit = r.i32()?;
        let state = r.i8()?;
        let unique_id = r.i32()?;
        Ok(Self { ds_basic_info, game_map, time_limit, state, unique_id })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DSDSMHeartBeat {
    pub ds_info: DSInfo,
}

impl TdrStruct for DSDSMHeartBeat {
    const SPEC: Spec = Spec { name: "DSDSMHeartBeat", native_size: 26, fields: &[
        FieldSpec { name: "DSInfo", type_id: STRUCT, element_size: 26, capacity: 1, string_capacity: 0, refer: None, nested: Some("DSInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        self.ds_info.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let ds_info = DSInfo::decode(r)?;
        Ok(Self { ds_info })
    }
}

impl Message for DSDSMHeartBeat { const CMD: u16 = 0x0002; const CMD_MACRO: &'static str = "ID_DS2DSM_HEART_BEAT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DSM2DSControlInfo {
    pub unique_id: i32,
    pub control_cmd: i32,
}

impl TdrStruct for DSM2DSControlInfo {
    const SPEC: Spec = Spec { name: "DSM2DSControlInfo", native_size: 8, fields: &[
        FieldSpec { name: "UniqueID", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ControlCmd", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.unique_id);
        w.i32(self.control_cmd);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let unique_id = r.i32()?;
        let control_cmd = r.i32()?;
        Ok(Self { unique_id, control_cmd })
    }
}

impl Message for DSM2DSControlInfo { const CMD: u16 = 0x0003; const CMD_MACRO: &'static str = "ID_DSM2DS_CONTROL_CMD"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GameSettings {
    pub target_rounds: i32,
    pub target_kills: i32,
    pub time_limit: i32,
    pub respawn_time: i32,
}

impl TdrStruct for GameSettings {
    const SPEC: Spec = Spec { name: "GameSettings", native_size: 16, fields: &[
        FieldSpec { name: "TargetRounds", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetKills", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TimeLimit", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "RespawnTime", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.target_rounds);
        w.i32(self.target_kills);
        w.i32(self.time_limit);
        w.i32(self.respawn_time);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let target_rounds = r.i32()?;
        let target_kills = r.i32()?;
        let time_limit = r.i32()?;
        let respawn_time = r.i32()?;
        Ok(Self { target_rounds, target_kills, time_limit, respawn_time })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReqUpdateGameSettings {
    pub unique_id: i32,
    pub game_settings: GameSettings,
}

impl TdrStruct for ReqUpdateGameSettings {
    const SPEC: Spec = Spec { name: "ReqUpdateGameSettings", native_size: 20, fields: &[
        FieldSpec { name: "UniqueID", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "GameSettings", type_id: STRUCT, element_size: 16, capacity: 1, string_capacity: 0, refer: None, nested: Some("GameSettings") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.unique_id);
        self.game_settings.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let unique_id = r.i32()?;
        let game_settings = GameSettings::decode(r)?;
        Ok(Self { unique_id, game_settings })
    }
}

impl Message for ReqUpdateGameSettings { const CMD: u16 = 0x0004; const CMD_MACRO: &'static str = "ID_DSM2DS_REQ_UPDATE_GAME_SETTINGS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResUpdateGameSettings {
    pub result: i32,
    pub unique_id: i32,
}

impl TdrStruct for ResUpdateGameSettings {
    const SPEC: Spec = Spec { name: "ResUpdateGameSettings", native_size: 8, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "UniqueID", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        w.i32(self.unique_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        let unique_id = r.i32()?;
        Ok(Self { result, unique_id })
    }
}

impl Message for ResUpdateGameSettings { const CMD: u16 = 0x0005; const CMD_MACRO: &'static str = "ID_DS2DSM_RES_UPDATE_GAME_SETTINGS"; }

pub const DS2DSM_SPECS: &[Spec] = &[
    DSDSMPkgHead::SPEC,
    DSMForwadingPacket::SPEC,
    DSBasicInfo::SPEC,
    DSInfo::SPEC,
    DSDSMHeartBeat::SPEC,
    DSM2DSControlInfo::SPEC,
    GameSettings::SPEC,
    ReqUpdateGameSettings::SPEC,
    ResUpdateGameSettings::SPEC,
];

pub const DS2DSM_MACROS: &[(&str, i32)] = &[
    ("ID_DSM_FORWARDING_PACKET", 0x0001),
    ("ID_DS2DSM_HEART_BEAT", 0x0002),
    ("ID_DSM2DS_CONTROL_CMD", 0x0003),
    ("ID_DSM2DS_REQ_UPDATE_GAME_SETTINGS", 0x0004),
    ("ID_DS2DSM_RES_UPDATE_GAME_SETTINGS", 0x0005),
    ("PROTOCOL_MAGIC", PROTOCOL_MAGIC),
    ("_ERROR_NO_ERROR", _ERROR_NO_ERROR),
    ("MAX_DSM_FORWARDING_LEN", MAX_DSM_FORWARDING_LEN),
    ("_DS_STATE_READY", _DS_STATE_READY),
    ("_DS_STATE_PLAYING", _DS_STATE_PLAYING),
    ("_DS_STATE_REPORTING", _DS_STATE_REPORTING),
    ("_DS_STATE_ENDING", _DS_STATE_ENDING),
    ("_DS_STATE_RESTARTING", _DS_STATE_RESTARTING),
    ("_DS_STATE_ABNORMAL", _DS_STATE_ABNORMAL),
    ("CONTROL_CMD_RESTART_GAME", CONTROL_CMD_RESTART_GAME),
    ("CONTROL_CMD_EXIT", CONTROL_CMD_EXIT),
    ("CONTROL_CMD_CHECK_RESTART_GAME", CONTROL_CMD_CHECK_RESTART_GAME),
];
