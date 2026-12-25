//! PH parties, mode guide allocation and online match assignment.
//! Generated from C2ZNPkgBody, including the TEAM-prefixed match ID aliases.
//! 1020 uses C2ZN_Req_StartMatch, distinct from A113 C2ZN_ReqStartMatch.
#![allow(non_camel_case_types, clippy::all)]

use crate::{FieldSpec, Message, Spec, TdrStruct, count_of};
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrError, Writer};

pub const STAT_ERR_SUCC: u16 = 0x9900;
pub const MATCH_ERR_SUCC: u16 = 0xaa00;
pub const ROOMALLOC_ERR_SUCC: u16 = 0xac00;
pub const ROOMALLOC_ERR_FAIL: u16 = 0x1c01;
pub const TEAM_ERR_SUCC: u16 = 0x2000;
pub const TEAM_ERR_ALREADYINTEAM: u16 = 0x2003;
pub const TEAM_ERR_NOTALLREADY: u16 = 0x2004;
pub const TEAM_ERR_LEADERNOTMATCHING: u16 = 0x2005;
pub const TEAM_ERR_TEAMNOTEXIST: u16 = 0x2006;
pub const TEAM_ERR_SEND2MATCHFAIL: u16 = 0x2008;
pub const TEAM_ERR_THETEAMFULL: u16 = 0x2009;
pub const TEAM_ERR_NOTLEADER: u16 = 0x200a;
pub const TEAM_ERR_TEAMINMATCHING: u16 = 0x200b;
pub const TEAM_ERR_TEAMINFIGHTING: u16 = 0x200c;
pub const BOUNTYMATCH_ERR_SUCC: u16 = 0x2100;
pub const BTEAM_ERR_SUCC: u16 = 0x2030;
pub const BTEAM_ERR_ALREADYINTEAM: u16 = 0x2032;
pub const BTEAM_ERR_NOTALLREADY: u16 = 0x2033;
pub const BTEAM_ERR_LEADERNOTMATCHING: u16 = 0x2034;
pub const BTEAM_ERR_TEAMNOTEXIST: u16 = 0x2035;
pub const BTEAM_ERR_SEND2BMATCHFAIL: u16 = 0x2037;
pub const BTEAM_ERR_THETEAMFULL: u16 = 0x2038;
pub const BTEAM_ERR_NOTLEADER: u16 = 0x2039;
pub const BTEAM_ERR_TEAMINMATCHING: u16 = 0x203a;
pub const BTEAM_ERR_TEAMINFIGHTING: u16 = 0x203b;
pub const BTEAM_ERR_PAYTYPE: u16 = 0x203d;
pub const BTEAM_ERR_MEMBERCOUNT: u16 = 0x203e;
pub const CTEAM_ERR_SUCC: u16 = 0x2010;
pub const CTEAM_ERR_ALREADYINTEAM: u16 = 0x2012;
pub const CTEAM_ERR_MEMBERISREADY: u16 = 0x2013;
pub const CTEAM_ERR_NOTALLREADY: u16 = 0x2014;
pub const CTEAM_ERR_LEADERNOTMATCHING: u16 = 0x2015;
pub const CTEAM_ERR_TEAMNOTEXIST: u16 = 0x2016;
pub const CTEAM_ERR_SEND2CMATCHFAIL: u16 = 0x2018;
pub const CTEAM_ERR_THETEAMFULL: u16 = 0x2019;
pub const CTEAM_ERR_NOTLEADER: u16 = 0x201a;
pub const CTEAM_ERR_TEAMINMATCHING: u16 = 0x201b;
pub const CTEAM_ERR_TEAMINFIGHTING: u16 = 0x201c;
pub const CTEAM_ERR_MEMBERCOUNT: u16 = 0x201e;
pub const GTEAM_ERR_SUCC: u16 = 0x2040;
pub const GTEAM_ERR_ALREADYINTEAM: u16 = 0x2042;
pub const GTEAM_ERR_NOTALLREADY: u16 = 0x2043;
pub const GTEAM_ERR_LEADERNOTMATCHING: u16 = 0x2044;
pub const GTEAM_ERR_TEAMNOTEXIST: u16 = 0x2045;
pub const GTEAM_ERR_SEND2ROOMALLOCFAIL: u16 = 0x2047;
pub const GTEAM_ERR_THETEAMFULL: u16 = 0x2048;
pub const GTEAM_ERR_NOTLEADER: u16 = 0x2049;
pub const GTEAM_ERR_TEAMINMATCHING: u16 = 0x205a;
pub const GTEAM_ERR_TEAMINFIGHTING: u16 = 0x205b;
pub const GTEAM_ERR_MEMBERCOUNT: u16 = 0x205c;
pub const ONLINEMATCH_TYPE_PERSON: i32 = 0x1;
pub const ONLINEMATCH_TYPE_CLAN: i32 = 0x2;
pub const ONLINEMATCH_TYPE_BOUNTY: i32 = 0x3;
pub const STATE_INIT: u8 = 0x0;
pub const STATE_LAEADER_PLMATCH: u8 = 0x1;
pub const STATE_MEMBER_READYFIGHT: u8 = 0x2;
pub const STATE_MATCHING: u8 = 0x3;
pub const STATE_FIGHTING: u8 = 0x4;
pub const TEAMID_INIT: u32 = 0x7f000000;

pub const TEAM_VALUES: &[(&str, i32)] = &[
    ("STAT_ERR_SUCC", STAT_ERR_SUCC as i32),
    ("MATCH_ERR_SUCC", MATCH_ERR_SUCC as i32),
    ("ROOMALLOC_ERR_SUCC", ROOMALLOC_ERR_SUCC as i32),
    ("ROOMALLOC_ERR_FAIL", ROOMALLOC_ERR_FAIL as i32),
    ("TEAM_ERR_SUCC", TEAM_ERR_SUCC as i32),
    ("TEAM_ERR_ALREADYINTEAM", TEAM_ERR_ALREADYINTEAM as i32),
    ("TEAM_ERR_NOTALLREADY", TEAM_ERR_NOTALLREADY as i32),
    ("TEAM_ERR_LEADERNOTMATCHING", TEAM_ERR_LEADERNOTMATCHING as i32),
    ("TEAM_ERR_TEAMNOTEXIST", TEAM_ERR_TEAMNOTEXIST as i32),
    ("TEAM_ERR_SEND2MATCHFAIL", TEAM_ERR_SEND2MATCHFAIL as i32),
    ("TEAM_ERR_THETEAMFULL", TEAM_ERR_THETEAMFULL as i32),
    ("TEAM_ERR_NOTLEADER", TEAM_ERR_NOTLEADER as i32),
    ("TEAM_ERR_TEAMINMATCHING", TEAM_ERR_TEAMINMATCHING as i32),
    ("TEAM_ERR_TEAMINFIGHTING", TEAM_ERR_TEAMINFIGHTING as i32),
    ("BOUNTYMATCH_ERR_SUCC", BOUNTYMATCH_ERR_SUCC as i32),
    ("BTEAM_ERR_SUCC", BTEAM_ERR_SUCC as i32),
    ("BTEAM_ERR_ALREADYINTEAM", BTEAM_ERR_ALREADYINTEAM as i32),
    ("BTEAM_ERR_NOTALLREADY", BTEAM_ERR_NOTALLREADY as i32),
    ("BTEAM_ERR_LEADERNOTMATCHING", BTEAM_ERR_LEADERNOTMATCHING as i32),
    ("BTEAM_ERR_TEAMNOTEXIST", BTEAM_ERR_TEAMNOTEXIST as i32),
    ("BTEAM_ERR_SEND2BMATCHFAIL", BTEAM_ERR_SEND2BMATCHFAIL as i32),
    ("BTEAM_ERR_THETEAMFULL", BTEAM_ERR_THETEAMFULL as i32),
    ("BTEAM_ERR_NOTLEADER", BTEAM_ERR_NOTLEADER as i32),
    ("BTEAM_ERR_TEAMINMATCHING", BTEAM_ERR_TEAMINMATCHING as i32),
    ("BTEAM_ERR_TEAMINFIGHTING", BTEAM_ERR_TEAMINFIGHTING as i32),
    ("BTEAM_ERR_PAYTYPE", BTEAM_ERR_PAYTYPE as i32),
    ("BTEAM_ERR_MEMBERCOUNT", BTEAM_ERR_MEMBERCOUNT as i32),
    ("CTEAM_ERR_SUCC", CTEAM_ERR_SUCC as i32),
    ("CTEAM_ERR_ALREADYINTEAM", CTEAM_ERR_ALREADYINTEAM as i32),
    ("CTEAM_ERR_MEMBERISREADY", CTEAM_ERR_MEMBERISREADY as i32),
    ("CTEAM_ERR_NOTALLREADY", CTEAM_ERR_NOTALLREADY as i32),
    ("CTEAM_ERR_LEADERNOTMATCHING", CTEAM_ERR_LEADERNOTMATCHING as i32),
    ("CTEAM_ERR_TEAMNOTEXIST", CTEAM_ERR_TEAMNOTEXIST as i32),
    ("CTEAM_ERR_SEND2CMATCHFAIL", CTEAM_ERR_SEND2CMATCHFAIL as i32),
    ("CTEAM_ERR_THETEAMFULL", CTEAM_ERR_THETEAMFULL as i32),
    ("CTEAM_ERR_NOTLEADER", CTEAM_ERR_NOTLEADER as i32),
    ("CTEAM_ERR_TEAMINMATCHING", CTEAM_ERR_TEAMINMATCHING as i32),
    ("CTEAM_ERR_TEAMINFIGHTING", CTEAM_ERR_TEAMINFIGHTING as i32),
    ("CTEAM_ERR_MEMBERCOUNT", CTEAM_ERR_MEMBERCOUNT as i32),
    ("GTEAM_ERR_SUCC", GTEAM_ERR_SUCC as i32),
    ("GTEAM_ERR_ALREADYINTEAM", GTEAM_ERR_ALREADYINTEAM as i32),
    ("GTEAM_ERR_NOTALLREADY", GTEAM_ERR_NOTALLREADY as i32),
    ("GTEAM_ERR_LEADERNOTMATCHING", GTEAM_ERR_LEADERNOTMATCHING as i32),
    ("GTEAM_ERR_TEAMNOTEXIST", GTEAM_ERR_TEAMNOTEXIST as i32),
    ("GTEAM_ERR_SEND2ROOMALLOCFAIL", GTEAM_ERR_SEND2ROOMALLOCFAIL as i32),
    ("GTEAM_ERR_THETEAMFULL", GTEAM_ERR_THETEAMFULL as i32),
    ("GTEAM_ERR_NOTLEADER", GTEAM_ERR_NOTLEADER as i32),
    ("GTEAM_ERR_TEAMINMATCHING", GTEAM_ERR_TEAMINMATCHING as i32),
    ("GTEAM_ERR_TEAMINFIGHTING", GTEAM_ERR_TEAMINFIGHTING as i32),
    ("GTEAM_ERR_MEMBERCOUNT", GTEAM_ERR_MEMBERCOUNT as i32),
    ("ONLINEMATCH_TYPE_PERSON", ONLINEMATCH_TYPE_PERSON as i32),
    ("ONLINEMATCH_TYPE_CLAN", ONLINEMATCH_TYPE_CLAN as i32),
    ("ONLINEMATCH_TYPE_BOUNTY", ONLINEMATCH_TYPE_BOUNTY as i32),
    ("STATE_INIT", STATE_INIT as i32),
    ("STATE_LAEADER_PLMATCH", STATE_LAEADER_PLMATCH as i32),
    ("STATE_MEMBER_READYFIGHT", STATE_MEMBER_READYFIGHT as i32),
    ("STATE_MATCHING", STATE_MATCHING as i32),
    ("STATE_FIGHTING", STATE_FIGHTING as i32),
    ("TEAMID_INIT", TEAMID_INIT as i32),
];

// @generated by gen_tdr_structs.py from PH TGame/TDR/proto_c2zn.tdr. Do not edit by hand.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqStartRoomAlloc {
    pub player_uin: u64,
    pub match_settings: crate::room::MatchSettings,
    pub player_hard_level: i32,
    pub map_count: u8,
    pub map_ids: Vec<u32>,
}

impl TdrStruct for C2ZN_ReqStartRoomAlloc {
    const SPEC: Spec = Spec { name: "C2ZN_ReqStartRoomAlloc", native_size: 166, fields: &[
        FieldSpec { name: "PlayerUin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MatchSettings", type_id: STRUCT, element_size: 56, capacity: 1, string_capacity: 0, refer: None, nested: Some("MatchSettings") },
        FieldSpec { name: "PlayerHardLevel", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MapCount", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MapIds", type_id: U32, element_size: 4, capacity: 32, string_capacity: 0, refer: Some("MapCount"), nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.player_uin);
        self.match_settings.encode(w)?;
        w.i32(self.player_hard_level);
        w.u8(self.map_count);
        let n = count_of(i64::from(self.map_count), "MapIds", 32)?;
        if self.map_ids.len() > 32 { return Err(TdrError::ArrayTooLong { field: "MapIds", count: self.map_ids.len(), cap: 32 }); }
        for i in 0..n { match self.map_ids.get(i) { Some(v) => { w.u32(*v); } None => { let v = 0; w.u32(v); } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let player_uin = r.u64()?;
        let match_settings = crate::room::MatchSettings::decode(r)?;
        let player_hard_level = r.i32()?;
        let map_count = r.u8()?;
        let n = r.count("MapIds", usize::try_from(i64::from(map_count)).unwrap_or(usize::MAX), 32)?;
        let map_ids = (0..n).map(|_| Ok(r.u32()?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { player_uin, match_settings, player_hard_level, map_count, map_ids })
    }
}

impl Message for C2ZN_ReqStartRoomAlloc { const CMD: u16 = 0xa3a0; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_STARTROOMALLOC"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_NtfEnterRoomAlloc {
    pub result: i32,
}

impl TdrStruct for ZN2C_NtfEnterRoomAlloc {
    const SPEC: Spec = Spec { name: "ZN2C_NtfEnterRoomAlloc", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_NtfEnterRoomAlloc { const CMD: u16 = 0xa3a1; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_ENTERROOMALLOC"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResStartRoomAlloc {
    pub result: i32,
}

impl TdrStruct for ZN2C_ResStartRoomAlloc {
    const SPEC: Spec = Spec { name: "ZN2C_ResStartRoomAlloc", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_ResStartRoomAlloc { const CMD: u16 = 0xa3a2; const CMD_MACRO: &'static str = "ID_ZN2C_RES_STARTROOMALLOC"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqQuitRoomAlloc {
    pub player_uin: u64,
    pub is_time_out: u8,
}

impl TdrStruct for C2ZN_ReqQuitRoomAlloc {
    const SPEC: Spec = Spec { name: "C2ZN_ReqQuitRoomAlloc", native_size: 9, fields: &[
        FieldSpec { name: "PlayerUin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "IsTimeOut", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.player_uin);
        w.u8(self.is_time_out);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let player_uin = r.u64()?;
        let is_time_out = r.u8()?;
        Ok(Self { player_uin, is_time_out })
    }
}

impl Message for C2ZN_ReqQuitRoomAlloc { const CMD: u16 = 0xa3a3; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_QUITROOMALLOC"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResQuitRoomAlloc {
    pub result: i32,
}

impl TdrStruct for ZN2C_ResQuitRoomAlloc {
    const SPEC: Spec = Spec { name: "ZN2C_ResQuitRoomAlloc", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_ResQuitRoomAlloc { const CMD: u16 = 0xa3a4; const CMD_MACRO: &'static str = "ID_ZN2C_RES_QUITROOMALLOC"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PersonMatch_LodingMember {
    pub uin: u64,
    pub alias: String,
    pub nickname: String,
    pub camp: u8,
    pub lest_champion: u8,
}

impl TdrStruct for PersonMatch_LodingMember {
    const SPEC: Spec = Spec { name: "PersonMatch_LodingMember", native_size: 12, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Alias", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 12, refer: None, nested: None },
        FieldSpec { name: "Nickname", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
        FieldSpec { name: "Camp", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "LestChampion", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.string(&self.alias, 12)?;
        w.string(&self.nickname, 32)?;
        w.u8(self.camp);
        w.u8(self.lest_champion);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let alias = r.string(12)?;
        let nickname = r.string(32)?;
        let camp = r.u8()?;
        let lest_champion = r.u8()?;
        Ok(Self { uin, alias, nickname, camp, lest_champion })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_NtfStartRoomAllocMatch {
    pub result: u16,
    pub mode_id: i32,
    pub sub_mode_id: i32,
    pub map_id: i16,
    pub qt_room_id: u64,
    pub ds_info: crate::room::GameServerInfo,
    pub count: u32,
    pub room_capacity: u32,
    pub members: Vec<PersonMatch_LodingMember>,
}

impl TdrStruct for ZN2C_NtfStartRoomAllocMatch {
    const SPEC: Spec = Spec { name: "ZN2C_NtfStartRoomAllocMatch", native_size: 436, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ModeId", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "SubModeId", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MapId", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "QTRoomId", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DSInfo", type_id: STRUCT, element_size: 151, capacity: 1, string_capacity: 0, refer: None, nested: Some("GameServerInfo") },
        FieldSpec { name: "Count", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "RoomCapacity", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Members", type_id: STRUCT, element_size: 54, capacity: 32, string_capacity: 0, refer: Some("Count"), nested: Some("PersonMatch_LodingMember") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        w.i32(self.mode_id);
        w.i32(self.sub_mode_id);
        w.i16(self.map_id);
        w.u64(self.qt_room_id);
        self.ds_info.encode(w)?;
        w.u32(self.count);
        w.u32(self.room_capacity);
        let n = count_of(i64::from(self.count), "Members", 32)?;
        if self.members.len() > 32 { return Err(TdrError::ArrayTooLong { field: "Members", count: self.members.len(), cap: 32 }); }
        for i in 0..n { match self.members.get(i) { Some(v) => { v.encode(w)?; } None => { let v = PersonMatch_LodingMember::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let mode_id = r.i32()?;
        let sub_mode_id = r.i32()?;
        let map_id = r.i16()?;
        let qt_room_id = r.u64()?;
        let ds_info = crate::room::GameServerInfo::decode(r)?;
        let count = r.u32()?;
        let room_capacity = r.u32()?;
        let n = r.count("Members", usize::try_from(i64::from(count)).unwrap_or(usize::MAX), 32)?;
        let members = (0..n).map(|_| Ok(PersonMatch_LodingMember::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { result, mode_id, sub_mode_id, map_id, qt_room_id, ds_info, count, room_capacity, members })
    }
}

impl Message for ZN2C_NtfStartRoomAllocMatch { const CMD: u16 = 0xa3a5; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_STARTROOMALLOCMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DscPingInfo {
    pub dsc_group_id: u32,
    pub ds_ip1: u32,
    pub ds_ip2: u32,
    pub avg_ping_ms: i32,
}

impl TdrStruct for DscPingInfo {
    const SPEC: Spec = Spec { name: "DscPingInfo", native_size: 16, fields: &[
        FieldSpec { name: "DscGroupId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DsIp1", type_id: IP, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DsIp2", type_id: IP, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "AvgPingMs", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.dsc_group_id);
        w.u32(self.ds_ip1);
        w.u32(self.ds_ip2);
        w.i32(self.avg_ping_ms);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let dsc_group_id = r.u32()?;
        let ds_ip1 = r.u32()?;
        let ds_ip2 = r.u32()?;
        let avg_ping_ms = r.i32()?;
        Ok(Self { dsc_group_id, ds_ip1, ds_ip2, avg_ping_ms })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ReqDscPingInfo {
    pub count: i16,
    pub dsc_ping_list: Vec<DscPingInfo>,
}

impl TdrStruct for ZN2C_ReqDscPingInfo {
    const SPEC: Spec = Spec { name: "ZN2C_ReqDscPingInfo", native_size: 1026, fields: &[
        FieldSpec { name: "Count", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DscPingList", type_id: STRUCT, element_size: 16, capacity: 64, string_capacity: 0, refer: Some("Count"), nested: Some("DscPingInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.count);
        let n = count_of(i64::from(self.count), "DscPingList", 64)?;
        if self.dsc_ping_list.len() > 64 { return Err(TdrError::ArrayTooLong { field: "DscPingList", count: self.dsc_ping_list.len(), cap: 64 }); }
        for i in 0..n { match self.dsc_ping_list.get(i) { Some(v) => { v.encode(w)?; } None => { let v = DscPingInfo::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let count = r.i16()?;
        let n = r.count("DscPingList", usize::try_from(i64::from(count)).unwrap_or(usize::MAX), 64)?;
        let dsc_ping_list = (0..n).map(|_| Ok(DscPingInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { count, dsc_ping_list })
    }
}

impl Message for ZN2C_ReqDscPingInfo { const CMD: u16 = 0xa3a6; const CMD_MACRO: &'static str = "ID_ZN2C_REQ_DSC_PINGINFO"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ResDscPingInfo {
    pub count: i16,
    pub dsc_ping_list: Vec<DscPingInfo>,
}

impl TdrStruct for C2ZN_ResDscPingInfo {
    const SPEC: Spec = Spec { name: "C2ZN_ResDscPingInfo", native_size: 1026, fields: &[
        FieldSpec { name: "Count", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DscPingList", type_id: STRUCT, element_size: 16, capacity: 64, string_capacity: 0, refer: Some("Count"), nested: Some("DscPingInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.count);
        let n = count_of(i64::from(self.count), "DscPingList", 64)?;
        if self.dsc_ping_list.len() > 64 { return Err(TdrError::ArrayTooLong { field: "DscPingList", count: self.dsc_ping_list.len(), cap: 64 }); }
        for i in 0..n { match self.dsc_ping_list.get(i) { Some(v) => { v.encode(w)?; } None => { let v = DscPingInfo::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let count = r.i16()?;
        let n = r.count("DscPingList", usize::try_from(i64::from(count)).unwrap_or(usize::MAX), 64)?;
        let dsc_ping_list = (0..n).map(|_| Ok(DscPingInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { count, dsc_ping_list })
    }
}

impl Message for C2ZN_ResDscPingInfo { const CMD: u16 = 0xa3a7; const CMD_MACRO: &'static str = "ID_C2ZN_RES_DSC_PINGINFO"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_NtfQuitRAMatch {
    pub reason: i32,
}

impl TdrStruct for C2ZN_NtfQuitRAMatch {
    const SPEC: Spec = Spec { name: "C2ZN_NtfQuitRAMatch", native_size: 4, fields: &[
        FieldSpec { name: "Reason", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let reason = r.i32()?;
        Ok(Self { reason })
    }
}

impl Message for C2ZN_NtfQuitRAMatch { const CMD: u16 = 0xa3a8; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_QUITRAMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UinList {
    pub cnt: u8,
    pub uin: Vec<u64>,
}

impl TdrStruct for UinList {
    const SPEC: Spec = Spec { name: "UinList", native_size: 81, fields: &[
        FieldSpec { name: "Cnt", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 10, string_capacity: 0, refer: Some("Cnt"), nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u8(self.cnt);
        let n = count_of(i64::from(self.cnt), "Uin", 10)?;
        if self.uin.len() > 10 { return Err(TdrError::ArrayTooLong { field: "Uin", count: self.uin.len(), cap: 10 }); }
        for i in 0..n { match self.uin.get(i) { Some(v) => { w.u64(*v); } None => { let v = 0; w.u64(v); } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let cnt = r.u8()?;
        let n = r.count("Uin", usize::try_from(i64::from(cnt)).unwrap_or(usize::MAX), 10)?;
        let uin = (0..n).map(|_| Ok(r.u64()?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { cnt, uin })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_InviteJoinTeam {
    pub team_id: u32,
    pub leader: u64,
    pub inv_fri_list: UinList,
    pub inv_clan_list: UinList,
}

impl TdrStruct for C2ZN_Req_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Req_InviteJoinTeam", native_size: 174, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Leader", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "InvFriList", type_id: STRUCT, element_size: 81, capacity: 1, string_capacity: 0, refer: None, nested: Some("UinList") },
        FieldSpec { name: "InvClanList", type_id: STRUCT, element_size: 81, capacity: 1, string_capacity: 0, refer: None, nested: Some("UinList") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.leader);
        self.inv_fri_list.encode(w)?;
        self.inv_clan_list.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let leader = r.u64()?;
        let inv_fri_list = UinList::decode(r)?;
        let inv_clan_list = UinList::decode(r)?;
        Ok(Self { team_id, leader, inv_fri_list, inv_clan_list })
    }
}

impl Message for C2ZN_Req_InviteJoinTeam { const CMD: u16 = 0x1001; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TeamPlayerState {
    pub value: u8,
}

impl TdrStruct for TeamPlayerState {
    const SPEC: Spec = Spec { name: "TeamPlayerState", native_size: 1, fields: &[
        FieldSpec { name: "Value", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u8(self.value);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let value = r.u8()?;
        Ok(Self { value })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TeamPlayerInfo {
    pub uin: u64,
    pub nick_name: String,
    pub level_score: i32,
    pub fight_score: i32,
    pub level: u8,
    pub daily_match_times: u8,
    pub daily_first_win_flag: i32,
    pub role: u8,
    pub state: TeamPlayerState,
    pub record_flag: i32,
}

impl TdrStruct for TeamPlayerInfo {
    const SPEC: Spec = Spec { name: "TeamPlayerInfo", native_size: 29, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "NickName", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
        FieldSpec { name: "LevelScore", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "FightScore", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Level", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DailyMatchTimes", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DailyFirstWinFlag", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Role", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "State", type_id: STRUCT, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: Some("TeamPlayerState") },
        FieldSpec { name: "RecordFlag", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.string(&self.nick_name, 32)?;
        w.i32(self.level_score);
        w.i32(self.fight_score);
        w.u8(self.level);
        w.u8(self.daily_match_times);
        w.i32(self.daily_first_win_flag);
        w.u8(self.role);
        self.state.encode(w)?;
        w.i32(self.record_flag);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let nick_name = r.string(32)?;
        let level_score = r.i32()?;
        let fight_score = r.i32()?;
        let level = r.u8()?;
        let daily_match_times = r.u8()?;
        let daily_first_win_flag = r.i32()?;
        let role = r.u8()?;
        let state = TeamPlayerState::decode(r)?;
        let record_flag = r.i32()?;
        Ok(Self { uin, nick_name, level_score, fight_score, level, daily_match_times, daily_first_win_flag, role, state, record_flag })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Req_InviteJoinTeam {
    pub inv_uin: i64,
    pub leader_info: TeamPlayerInfo,
    pub team_id: u32,
}

impl TdrStruct for ZN2C_Req_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Req_InviteJoinTeam", native_size: 41, fields: &[
        FieldSpec { name: "InvUin", type_id: I64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "LeaderInfo", type_id: STRUCT, element_size: 60, capacity: 1, string_capacity: 0, refer: None, nested: Some("TeamPlayerInfo") },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i64(self.inv_uin);
        self.leader_info.encode(w)?;
        w.u32(self.team_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let inv_uin = r.i64()?;
        let leader_info = TeamPlayerInfo::decode(r)?;
        let team_id = r.u32()?;
        Ok(Self { inv_uin, leader_info, team_id })
    }
}

impl Message for ZN2C_Req_InviteJoinTeam { const CMD: u16 = 0x1002; const CMD_MACRO: &'static str = "ID_ZN2C_REQ_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Res_InviteJoinTeam {
    pub team_id: u32,
    pub is_agree: u8,
    pub reason: u16,
}

impl TdrStruct for C2ZN_Res_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Res_InviteJoinTeam", native_size: 7, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "IsAgree", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u8(self.is_agree);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let is_agree = r.u8()?;
        let reason = r.u16()?;
        Ok(Self { team_id, is_agree, reason })
    }
}

impl Message for C2ZN_Res_InviteJoinTeam { const CMD: u16 = 0x1003; const CMD_MACRO: &'static str = "ID_C2ZN_RES_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_RefuseJoinTeam {
    pub uin: u64,
    pub team_id: u32,
    pub nick_name: String,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Res_RefuseJoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Res_RefuseJoinTeam", native_size: 15, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "NickName", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u32(self.team_id);
        w.string(&self.nick_name, 32)?;
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let team_id = r.u32()?;
        let nick_name = r.string(32)?;
        let reason = r.u16()?;
        Ok(Self { uin, team_id, nick_name, reason })
    }
}

impl Message for ZN2C_Res_RefuseJoinTeam { const CMD: u16 = 0x1004; const CMD_MACRO: &'static str = "ID_ZN2C_RES_REFUSEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_JoinTeam {
    pub team_id: u32,
    pub cnt: u8,
    pub team: Vec<TeamPlayerInfo>,
}

impl TdrStruct for ZN2C_Ntf_JoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_JoinTeam", native_size: 295, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Cnt", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Team", type_id: STRUCT, element_size: 60, capacity: 10, string_capacity: 0, refer: Some("Cnt"), nested: Some("TeamPlayerInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u8(self.cnt);
        let n = count_of(i64::from(self.cnt), "Team", 10)?;
        if self.team.len() > 10 { return Err(TdrError::ArrayTooLong { field: "Team", count: self.team.len(), cap: 10 }); }
        for i in 0..n { match self.team.get(i) { Some(v) => { v.encode(w)?; } None => { let v = TeamPlayerInfo::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let cnt = r.u8()?;
        let n = r.count("Team", usize::try_from(i64::from(cnt)).unwrap_or(usize::MAX), 10)?;
        let team = (0..n).map(|_| Ok(TeamPlayerInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { team_id, cnt, team })
    }
}

impl Message for ZN2C_Ntf_JoinTeam { const CMD: u16 = 0x1005; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_JOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_Teamid {
    pub uin: u64,
    pub team_id: u32,
    pub result: u16,
    pub prohibit: UinList,
}

impl TdrStruct for ZN2C_Res_Teamid {
    const SPEC: Spec = Spec { name: "ZN2C_Res_Teamid", native_size: 95, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Prohibit", type_id: STRUCT, element_size: 81, capacity: 1, string_capacity: 0, refer: None, nested: Some("UinList") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u32(self.team_id);
        w.u16(self.result);
        self.prohibit.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let team_id = r.u32()?;
        let result = r.u16()?;
        let prohibit = UinList::decode(r)?;
        Ok(Self { uin, team_id, result, prohibit })
    }
}

impl Message for ZN2C_Res_Teamid { const CMD: u16 = 0x1006; const CMD_MACRO: &'static str = "ID_ZN2C_RES_TEAMID"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_JoinTeamFail {
    pub team_id: u32,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Ntf_JoinTeamFail {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_JoinTeamFail", native_size: 6, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let reason = r.u16()?;
        Ok(Self { team_id, reason })
    }
}

impl Message for ZN2C_Ntf_JoinTeamFail { const CMD: u16 = 0x1007; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_JOINTEAMFAIL"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_ExitTeam {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_ExitTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_ExitTeam", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_ExitTeam { const CMD: u16 = 0x1008; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_EXITTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_ExitTeam {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_ExitTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_ExitTeam", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_ExitTeam { const CMD: u16 = 0x1009; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_EXITTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_RemoveMember {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_RemoveMember {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_RemoveMember", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_RemoveMember { const CMD: u16 = 0x100a; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_RemoveMember {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_RemoveMember {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_RemoveMember", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_RemoveMember { const CMD: u16 = 0x100b; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_ReadyFight {
    pub team_id: u32,
    pub uin: u64,
    pub record_flag: i32,
}

impl TdrStruct for C2ZN_Ntf_ReadyFight {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_ReadyFight", native_size: 16, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "RecordFlag", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.i32(self.record_flag);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let record_flag = r.i32()?;
        Ok(Self { team_id, uin, record_flag })
    }
}

impl Message for C2ZN_Ntf_ReadyFight { const CMD: u16 = 0x1010; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_READYFIGHT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_ReadyFight {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_ReadyFight {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_ReadyFight", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_ReadyFight { const CMD: u16 = 0x1011; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_READYFIGHT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_CancelReady {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Req_CancelReady {
    const SPEC: Spec = Spec { name: "C2ZN_Req_CancelReady", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Req_CancelReady { const CMD: u16 = 0x1012; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_CancelReady {
    pub is_agree: u8,
}

impl TdrStruct for ZN2C_Res_CancelReady {
    const SPEC: Spec = Spec { name: "ZN2C_Res_CancelReady", native_size: 1, fields: &[
        FieldSpec { name: "IsAgree", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u8(self.is_agree);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let is_agree = r.u8()?;
        Ok(Self { is_agree })
    }
}

impl Message for ZN2C_Res_CancelReady { const CMD: u16 = 0x1013; const CMD_MACRO: &'static str = "ID_ZN2C_RES_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CancelReady {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_CancelReady {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CancelReady", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_CancelReady { const CMD: u16 = 0x1014; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PLMatchDsRegionInfo {
    pub match_bus_ip: i32,
    pub ds_ip1: u32,
    pub ds_ip2: u32,
    pub avg_ping_ms: i16,
}

impl TdrStruct for PLMatchDsRegionInfo {
    const SPEC: Spec = Spec { name: "PLMatchDsRegionInfo", native_size: 14, fields: &[
        FieldSpec { name: "MatchBusIp", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DsIp1", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DsIp2", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "AvgPingMs", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.match_bus_ip);
        w.u32(self.ds_ip1);
        w.u32(self.ds_ip2);
        w.i16(self.avg_ping_ms);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let match_bus_ip = r.i32()?;
        let ds_ip1 = r.u32()?;
        let ds_ip2 = r.u32()?;
        let avg_ping_ms = r.i16()?;
        Ok(Self { match_bus_ip, ds_ip1, ds_ip2, avg_ping_ms })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_StartMatch {
    pub team_id: u32,
    pub uin: u64,
    pub record_flag: i32,
    pub match_mode: i32,
    pub ds_cnt: u8,
    pub ds_list: Vec<PLMatchDsRegionInfo>,
}

impl TdrStruct for C2ZN_Req_StartMatch {
    const SPEC: Spec = Spec { name: "C2ZN_Req_StartMatch", native_size: 469, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "RecordFlag", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MatchMode", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DsCnt", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DsList", type_id: STRUCT, element_size: 14, capacity: 32, string_capacity: 0, refer: Some("DsCnt"), nested: Some("PLMatchDsRegionInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.i32(self.record_flag);
        w.i32(self.match_mode);
        w.u8(self.ds_cnt);
        let n = count_of(i64::from(self.ds_cnt), "DsList", 32)?;
        if self.ds_list.len() > 32 { return Err(TdrError::ArrayTooLong { field: "DsList", count: self.ds_list.len(), cap: 32 }); }
        for i in 0..n { match self.ds_list.get(i) { Some(v) => { v.encode(w)?; } None => { let v = PLMatchDsRegionInfo::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let record_flag = r.i32()?;
        let match_mode = r.i32()?;
        let ds_cnt = r.u8()?;
        let n = r.count("DsList", usize::try_from(i64::from(ds_cnt)).unwrap_or(usize::MAX), 32)?;
        let ds_list = (0..n).map(|_| Ok(PLMatchDsRegionInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { team_id, uin, record_flag, match_mode, ds_cnt, ds_list })
    }
}

impl Message for C2ZN_Req_StartMatch { const CMD: u16 = 0x1020; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_TEAMSTARTMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_StartMatch {
    pub result: i32,
    pub expect_time: i32,
    pub prohibit: UinList,
}

impl TdrStruct for ZN2C_Res_StartMatch {
    const SPEC: Spec = Spec { name: "ZN2C_Res_StartMatch", native_size: 89, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ExpectTime", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Prohibit", type_id: STRUCT, element_size: 81, capacity: 1, string_capacity: 0, refer: None, nested: Some("UinList") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        w.i32(self.expect_time);
        self.prohibit.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        let expect_time = r.i32()?;
        let prohibit = UinList::decode(r)?;
        Ok(Self { result, expect_time, prohibit })
    }
}

impl Message for ZN2C_Res_StartMatch { const CMD: u16 = 0x1021; const CMD_MACRO: &'static str = "ID_ZN2C_RES_TEAMSTARTMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_Matching {
    pub expect_time: i32,
}

impl TdrStruct for ZN2C_Ntf_Matching {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_Matching", native_size: 4, fields: &[
        FieldSpec { name: "ExpectTime", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.expect_time);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let expect_time = r.i32()?;
        Ok(Self { expect_time })
    }
}

impl Message for ZN2C_Ntf_Matching { const CMD: u16 = 0x1022; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_TEAMMATCHING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_StopMatch {
    pub team_id: u32,
    pub uin: u64,
    pub is_time_out: u8,
}

impl TdrStruct for C2ZN_Req_StopMatch {
    const SPEC: Spec = Spec { name: "C2ZN_Req_StopMatch", native_size: 13, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "IsTimeOut", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.u8(self.is_time_out);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let is_time_out = r.u8()?;
        Ok(Self { team_id, uin, is_time_out })
    }
}

impl Message for C2ZN_Req_StopMatch { const CMD: u16 = 0x1023; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_TEAMSTOPMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_StopMatch {
    pub result: i32,
}

impl TdrStruct for ZN2C_Res_StopMatch {
    const SPEC: Spec = Spec { name: "ZN2C_Res_StopMatch", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Res_StopMatch { const CMD: u16 = 0x1024; const CMD_MACRO: &'static str = "ID_ZN2C_RES_TEAMSTOPMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_MatchStopped {
    pub result: i32,
}

impl TdrStruct for ZN2C_Ntf_MatchStopped {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_MatchStopped", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Ntf_MatchStopped { const CMD: u16 = 0x1025; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_TEAMMATCHSTOPPED"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_Leader2PLMatch {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_Leader2PLMatch {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_Leader2PLMatch", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_Leader2PLMatch { const CMD: u16 = 0x1026; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_LEADER2PLMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_Leader2PLMatch {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_Leader2PLMatch {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_Leader2PLMatch", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for ZN2C_Ntf_Leader2PLMatch { const CMD: u16 = 0x1027; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_LEADER2PLMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_LeaderBack2Team {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_LeaderBack2Team {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_LeaderBack2Team", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_LeaderBack2Team { const CMD: u16 = 0x1028; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_LEADERBACK2TEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_LeaderBack2Team {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_LeaderBack2Team {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_LeaderBack2Team", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for ZN2C_Ntf_LeaderBack2Team { const CMD: u16 = 0x1029; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_LEADERBACK2TEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_Fighting {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_Fighting {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_Fighting", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_Fighting { const CMD: u16 = 0x1030; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_FIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_Fighting {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_Fighting {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_Fighting", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_Fighting { const CMD: u16 = 0x1031; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_FIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BreakFighting {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_BreakFighting {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BreakFighting", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_BreakFighting { const CMD: u16 = 0x1032; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BREAKFIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BreakFighting {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_BreakFighting {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BreakFighting", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_BreakFighting { const CMD: u16 = 0x1033; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BREAKFIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_FightOver {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_FightOver {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_FightOver", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_FightOver { const CMD: u16 = 0x1034; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_FIGHTOVER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_FightOver {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_FightOver {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_FightOver", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_FightOver { const CMD: u16 = 0x1035; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_FIGHTOVER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_DismissTeam {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_DismissTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_DismissTeam", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_DismissTeam { const CMD: u16 = 0x1040; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_DISMISSTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_TeamDismissed {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_TeamDismissed {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_TeamDismissed", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_TeamDismissed { const CMD: u16 = 0x1041; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_TEAMDISMISSED"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BTeamPlayerInfo {
    pub uin: u64,
    pub nick_name: String,
    pub role: u8,
    pub state: u8,
    pub bounty_match_type: i32,
    pub bounty_match_mode: i32,
    pub charge_tp: i32,
    pub fast_ds: PLMatchDsRegionInfo,
    pub level: u8,
}

impl TdrStruct for BTeamPlayerInfo {
    const SPEC: Spec = Spec { name: "BTeamPlayerInfo", native_size: 38, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "NickName", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
        FieldSpec { name: "Role", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "State", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "BountyMatchType", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "BountyMatchMode", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ChargeTp", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "FastDs", type_id: STRUCT, element_size: 14, capacity: 1, string_capacity: 0, refer: None, nested: Some("PLMatchDsRegionInfo") },
        FieldSpec { name: "Level", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.string(&self.nick_name, 32)?;
        w.u8(self.role);
        w.u8(self.state);
        w.i32(self.bounty_match_type);
        w.i32(self.bounty_match_mode);
        w.i32(self.charge_tp);
        self.fast_ds.encode(w)?;
        w.u8(self.level);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let nick_name = r.string(32)?;
        let role = r.u8()?;
        let state = r.u8()?;
        let bounty_match_type = r.i32()?;
        let bounty_match_mode = r.i32()?;
        let charge_tp = r.i32()?;
        let fast_ds = PLMatchDsRegionInfo::decode(r)?;
        let level = r.u8()?;
        Ok(Self { uin, nick_name, role, state, bounty_match_type, bounty_match_mode, charge_tp, fast_ds, level })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_BT_InviteJoinTeam {
    pub team_id: u32,
    pub leader_info: BTeamPlayerInfo,
    pub pay_type: u8,
    pub inv_fri_list: UinList,
    pub inv_clan_list: UinList,
}

impl TdrStruct for C2ZN_Req_BT_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Req_BT_InviteJoinTeam", native_size: 205, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "LeaderInfo", type_id: STRUCT, element_size: 69, capacity: 1, string_capacity: 0, refer: None, nested: Some("BTeamPlayerInfo") },
        FieldSpec { name: "PayType", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "InvFriList", type_id: STRUCT, element_size: 81, capacity: 1, string_capacity: 0, refer: None, nested: Some("UinList") },
        FieldSpec { name: "InvClanList", type_id: STRUCT, element_size: 81, capacity: 1, string_capacity: 0, refer: None, nested: Some("UinList") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        self.leader_info.encode(w)?;
        w.u8(self.pay_type);
        self.inv_fri_list.encode(w)?;
        self.inv_clan_list.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let leader_info = BTeamPlayerInfo::decode(r)?;
        let pay_type = r.u8()?;
        let inv_fri_list = UinList::decode(r)?;
        let inv_clan_list = UinList::decode(r)?;
        Ok(Self { team_id, leader_info, pay_type, inv_fri_list, inv_clan_list })
    }
}

impl Message for C2ZN_Req_BT_InviteJoinTeam { const CMD: u16 = 0x1201; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_BT_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Req_BT_InviteJoinTeam {
    pub inv_uin: i64,
    pub leader_info: BTeamPlayerInfo,
    pub team_id: u32,
    pub pay_type: u8,
}

impl TdrStruct for ZN2C_Req_BT_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Req_BT_InviteJoinTeam", native_size: 51, fields: &[
        FieldSpec { name: "InvUin", type_id: I64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "LeaderInfo", type_id: STRUCT, element_size: 69, capacity: 1, string_capacity: 0, refer: None, nested: Some("BTeamPlayerInfo") },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PayType", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i64(self.inv_uin);
        self.leader_info.encode(w)?;
        w.u32(self.team_id);
        w.u8(self.pay_type);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let inv_uin = r.i64()?;
        let leader_info = BTeamPlayerInfo::decode(r)?;
        let team_id = r.u32()?;
        let pay_type = r.u8()?;
        Ok(Self { inv_uin, leader_info, team_id, pay_type })
    }
}

impl Message for ZN2C_Req_BT_InviteJoinTeam { const CMD: u16 = 0x1202; const CMD_MACRO: &'static str = "ID_ZN2C_REQ_BT_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Res_BT_InviteJoinTeam {
    pub team_id: u32,
    pub is_agree: u8,
    pub reason: u16,
}

impl TdrStruct for C2ZN_Res_BT_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Res_BT_InviteJoinTeam", native_size: 7, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "IsAgree", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u8(self.is_agree);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let is_agree = r.u8()?;
        let reason = r.u16()?;
        Ok(Self { team_id, is_agree, reason })
    }
}

impl Message for C2ZN_Res_BT_InviteJoinTeam { const CMD: u16 = 0x1203; const CMD_MACRO: &'static str = "ID_C2ZN_RES_BT_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_BT_RefuseJoinTeam {
    pub uin: u64,
    pub team_id: u32,
    pub nick_name: String,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Res_BT_RefuseJoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Res_BT_RefuseJoinTeam", native_size: 15, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "NickName", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u32(self.team_id);
        w.string(&self.nick_name, 32)?;
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let team_id = r.u32()?;
        let nick_name = r.string(32)?;
        let reason = r.u16()?;
        Ok(Self { uin, team_id, nick_name, reason })
    }
}

impl Message for ZN2C_Res_BT_RefuseJoinTeam { const CMD: u16 = 0x1204; const CMD_MACRO: &'static str = "ID_ZN2C_RES_BT_REFUSEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_JoinTeam {
    pub team_id: u32,
    pub cnt: u8,
    pub team: Vec<BTeamPlayerInfo>,
    pub pay_type: u8,
}

impl TdrStruct for ZN2C_Ntf_BT_JoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_JoinTeam", native_size: 386, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Cnt", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Team", type_id: STRUCT, element_size: 69, capacity: 10, string_capacity: 0, refer: Some("Cnt"), nested: Some("BTeamPlayerInfo") },
        FieldSpec { name: "PayType", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u8(self.cnt);
        let n = count_of(i64::from(self.cnt), "Team", 10)?;
        if self.team.len() > 10 { return Err(TdrError::ArrayTooLong { field: "Team", count: self.team.len(), cap: 10 }); }
        for i in 0..n { match self.team.get(i) { Some(v) => { v.encode(w)?; } None => { let v = BTeamPlayerInfo::default(); v.encode(w)?; } } }
        w.u8(self.pay_type);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let cnt = r.u8()?;
        let n = r.count("Team", usize::try_from(i64::from(cnt)).unwrap_or(usize::MAX), 10)?;
        let team = (0..n).map(|_| Ok(BTeamPlayerInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        let pay_type = r.u8()?;
        Ok(Self { team_id, cnt, team, pay_type })
    }
}

impl Message for ZN2C_Ntf_BT_JoinTeam { const CMD: u16 = 0x1205; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_JOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_BT_Teamid {
    pub uin: u64,
    pub team_id: u32,
    pub result: u16,
}

impl TdrStruct for ZN2C_Res_BT_Teamid {
    const SPEC: Spec = Spec { name: "ZN2C_Res_BT_Teamid", native_size: 14, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u32(self.team_id);
        w.u16(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let team_id = r.u32()?;
        let result = r.u16()?;
        Ok(Self { uin, team_id, result })
    }
}

impl Message for ZN2C_Res_BT_Teamid { const CMD: u16 = 0x1206; const CMD_MACRO: &'static str = "ID_ZN2C_RES_BT_TEAMID"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_JoinTeamFail {
    pub team_id: u32,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Ntf_BT_JoinTeamFail {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_JoinTeamFail", native_size: 6, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let reason = r.u16()?;
        Ok(Self { team_id, reason })
    }
}

impl Message for ZN2C_Ntf_BT_JoinTeamFail { const CMD: u16 = 0x1207; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_JOINTEAMFAIL"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BT_ExitTeam {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_BT_ExitTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BT_ExitTeam", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_BT_ExitTeam { const CMD: u16 = 0x1208; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BT_EXITTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_ExitTeam {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_BT_ExitTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_ExitTeam", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_BT_ExitTeam { const CMD: u16 = 0x1209; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_EXITTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BT_RemoveMember {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_BT_RemoveMember {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BT_RemoveMember", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_BT_RemoveMember { const CMD: u16 = 0x120a; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BT_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_RemoveMember {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_BT_RemoveMember {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_RemoveMember", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_BT_RemoveMember { const CMD: u16 = 0x120b; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BT_ReadyFight {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_BT_ReadyFight {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BT_ReadyFight", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_BT_ReadyFight { const CMD: u16 = 0x1210; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BT_READYFIGHT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_ReadyFight {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_BT_ReadyFight {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_ReadyFight", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_BT_ReadyFight { const CMD: u16 = 0x1211; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_READYFIGHT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_BT_CancelReady {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Req_BT_CancelReady {
    const SPEC: Spec = Spec { name: "C2ZN_Req_BT_CancelReady", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Req_BT_CancelReady { const CMD: u16 = 0x1212; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_BT_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_BT_CancelReady {
    pub is_agree: u8,
}

impl TdrStruct for ZN2C_Res_BT_CancelReady {
    const SPEC: Spec = Spec { name: "ZN2C_Res_BT_CancelReady", native_size: 1, fields: &[
        FieldSpec { name: "IsAgree", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u8(self.is_agree);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let is_agree = r.u8()?;
        Ok(Self { is_agree })
    }
}

impl Message for ZN2C_Res_BT_CancelReady { const CMD: u16 = 0x1213; const CMD_MACRO: &'static str = "ID_ZN2C_RES_BT_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_CancelReady {
    pub uin: u64,
    pub reason: u8,
}

impl TdrStruct for ZN2C_Ntf_BT_CancelReady {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_CancelReady", native_size: 9, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u8(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let reason = r.u8()?;
        Ok(Self { uin, reason })
    }
}

impl Message for ZN2C_Ntf_BT_CancelReady { const CMD: u16 = 0x1214; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BT_ChangePayType {
    pub team_id: u32,
    pub pay_type: u8,
}

impl TdrStruct for C2ZN_Ntf_BT_ChangePayType {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BT_ChangePayType", native_size: 5, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PayType", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u8(self.pay_type);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let pay_type = r.u8()?;
        Ok(Self { team_id, pay_type })
    }
}

impl Message for C2ZN_Ntf_BT_ChangePayType { const CMD: u16 = 0x1215; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BT_CHANGEPAYTYPE"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_ChangePayType {
    pub pay_type: u8,
}

impl TdrStruct for ZN2C_Ntf_BT_ChangePayType {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_ChangePayType", native_size: 1, fields: &[
        FieldSpec { name: "PayType", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u8(self.pay_type);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let pay_type = r.u8()?;
        Ok(Self { pay_type })
    }
}

impl Message for ZN2C_Ntf_BT_ChangePayType { const CMD: u16 = 0x1216; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_CHANGEPAYTYPE"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BT_ChangeMatchMode {
    pub team_id: u32,
    pub bounty_match_mode: i32,
    pub charge_tp: i32,
}

impl TdrStruct for C2ZN_Ntf_BT_ChangeMatchMode {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BT_ChangeMatchMode", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "BountyMatchMode", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ChargeTp", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.i32(self.bounty_match_mode);
        w.i32(self.charge_tp);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let bounty_match_mode = r.i32()?;
        let charge_tp = r.i32()?;
        Ok(Self { team_id, bounty_match_mode, charge_tp })
    }
}

impl Message for C2ZN_Ntf_BT_ChangeMatchMode { const CMD: u16 = 0x1217; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BT_CHANGEMATCHMODE"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_ChangeMatchMode {
    pub bounty_match_mode: i32,
    pub charge_tp: i32,
}

impl TdrStruct for ZN2C_Ntf_BT_ChangeMatchMode {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_ChangeMatchMode", native_size: 8, fields: &[
        FieldSpec { name: "BountyMatchMode", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ChargeTp", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.bounty_match_mode);
        w.i32(self.charge_tp);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let bounty_match_mode = r.i32()?;
        let charge_tp = r.i32()?;
        Ok(Self { bounty_match_mode, charge_tp })
    }
}

impl Message for ZN2C_Ntf_BT_ChangeMatchMode { const CMD: u16 = 0x1218; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_CHANGEMATCHMODE"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_BT_StartMatch {
    pub team_id: u32,
    pub uin: u64,
    pub pay_type: u8,
    pub bounty_match_type: i32,
    pub bounty_match_mode: i32,
    pub charge_tp: i32,
    pub fast_ds: PLMatchDsRegionInfo,
}

impl TdrStruct for C2ZN_Req_BT_StartMatch {
    const SPEC: Spec = Spec { name: "C2ZN_Req_BT_StartMatch", native_size: 39, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PayType", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "BountyMatchType", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "BountyMatchMode", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ChargeTp", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "FastDs", type_id: STRUCT, element_size: 14, capacity: 1, string_capacity: 0, refer: None, nested: Some("PLMatchDsRegionInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.u8(self.pay_type);
        w.i32(self.bounty_match_type);
        w.i32(self.bounty_match_mode);
        w.i32(self.charge_tp);
        self.fast_ds.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let pay_type = r.u8()?;
        let bounty_match_type = r.i32()?;
        let bounty_match_mode = r.i32()?;
        let charge_tp = r.i32()?;
        let fast_ds = PLMatchDsRegionInfo::decode(r)?;
        Ok(Self { team_id, uin, pay_type, bounty_match_type, bounty_match_mode, charge_tp, fast_ds })
    }
}

impl Message for C2ZN_Req_BT_StartMatch { const CMD: u16 = 0x1220; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_BT_TEAMSTARTMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_BT_StartMatch {
    pub result: i32,
    pub expect_time: i32,
}

impl TdrStruct for ZN2C_Res_BT_StartMatch {
    const SPEC: Spec = Spec { name: "ZN2C_Res_BT_StartMatch", native_size: 8, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ExpectTime", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        w.i32(self.expect_time);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        let expect_time = r.i32()?;
        Ok(Self { result, expect_time })
    }
}

impl Message for ZN2C_Res_BT_StartMatch { const CMD: u16 = 0x1221; const CMD_MACRO: &'static str = "ID_ZN2C_RES_BT_TEAMSTARTMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_Matching {
    pub expect_time: i32,
}

impl TdrStruct for ZN2C_Ntf_BT_Matching {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_Matching", native_size: 4, fields: &[
        FieldSpec { name: "ExpectTime", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.expect_time);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let expect_time = r.i32()?;
        Ok(Self { expect_time })
    }
}

impl Message for ZN2C_Ntf_BT_Matching { const CMD: u16 = 0x1222; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_TEAMMATCHING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_MatchResult {
    pub result: i32,
}

impl TdrStruct for ZN2C_Ntf_BT_MatchResult {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_MatchResult", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Ntf_BT_MatchResult { const CMD: u16 = 0x1223; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_TEAMMATCHRESULT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_BT_StopMatch {
    pub team_id: u32,
    pub uin: u64,
    pub is_time_out: u8,
}

impl TdrStruct for C2ZN_Req_BT_StopMatch {
    const SPEC: Spec = Spec { name: "C2ZN_Req_BT_StopMatch", native_size: 13, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "IsTimeOut", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.u8(self.is_time_out);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let is_time_out = r.u8()?;
        Ok(Self { team_id, uin, is_time_out })
    }
}

impl Message for C2ZN_Req_BT_StopMatch { const CMD: u16 = 0x1224; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_BT_TEAMSTOPMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_BT_StopMatch {
    pub result: i32,
}

impl TdrStruct for ZN2C_Res_BT_StopMatch {
    const SPEC: Spec = Spec { name: "ZN2C_Res_BT_StopMatch", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Res_BT_StopMatch { const CMD: u16 = 0x1225; const CMD_MACRO: &'static str = "ID_ZN2C_RES_BT_TEAMSTOPMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_MatchStopped {
    pub result: i32,
}

impl TdrStruct for ZN2C_Ntf_BT_MatchStopped {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_MatchStopped", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Ntf_BT_MatchStopped { const CMD: u16 = 0x1226; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_TEAMMATCHSTOPPED"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BT_Fighting {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_BT_Fighting {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BT_Fighting", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_BT_Fighting { const CMD: u16 = 0x1230; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BT_FIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_Fighting {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_BT_Fighting {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_Fighting", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_BT_Fighting { const CMD: u16 = 0x1231; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_FIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BT_BreakFighting {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_BT_BreakFighting {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BT_BreakFighting", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_BT_BreakFighting { const CMD: u16 = 0x1232; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BT_BREAKFIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_BreakFighting {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_BT_BreakFighting {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_BreakFighting", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_BT_BreakFighting { const CMD: u16 = 0x1233; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_BREAKFIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BT_FightOver {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_BT_FightOver {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BT_FightOver", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_BT_FightOver { const CMD: u16 = 0x1234; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BT_FIGHTOVER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_FightOver {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_BT_FightOver {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_FightOver", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_BT_FightOver { const CMD: u16 = 0x1235; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_FIGHTOVER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_BT_DismissTeam {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_BT_DismissTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_BT_DismissTeam", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_BT_DismissTeam { const CMD: u16 = 0x1240; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_BT_DISMISSTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_BT_TeamDismissed {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_BT_TeamDismissed {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_BT_TeamDismissed", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_BT_TeamDismissed { const CMD: u16 = 0x1241; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_BT_TEAMDISMISSED"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CTeamPlayerInfo {
    pub uin: u64,
    pub nick_name: String,
    pub role: u8,
    pub state: u8,
    pub level: u8,
}

impl TdrStruct for CTeamPlayerInfo {
    const SPEC: Spec = Spec { name: "CTeamPlayerInfo", native_size: 12, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "NickName", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
        FieldSpec { name: "Role", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "State", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Level", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.string(&self.nick_name, 32)?;
        w.u8(self.role);
        w.u8(self.state);
        w.u8(self.level);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let nick_name = r.string(32)?;
        let role = r.u8()?;
        let state = r.u8()?;
        let level = r.u8()?;
        Ok(Self { uin, nick_name, role, state, level })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_CT_InviteJoinTeam {
    pub team_id: u32,
    pub leader_info: CTeamPlayerInfo,
    pub inv_clan_list: UinList,
}

impl TdrStruct for C2ZN_Req_CT_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Req_CT_InviteJoinTeam", native_size: 97, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "LeaderInfo", type_id: STRUCT, element_size: 43, capacity: 1, string_capacity: 0, refer: None, nested: Some("CTeamPlayerInfo") },
        FieldSpec { name: "InvClanList", type_id: STRUCT, element_size: 81, capacity: 1, string_capacity: 0, refer: None, nested: Some("UinList") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        self.leader_info.encode(w)?;
        self.inv_clan_list.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let leader_info = CTeamPlayerInfo::decode(r)?;
        let inv_clan_list = UinList::decode(r)?;
        Ok(Self { team_id, leader_info, inv_clan_list })
    }
}

impl Message for C2ZN_Req_CT_InviteJoinTeam { const CMD: u16 = 0x1280; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_CT_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Req_CT_InviteJoinTeam {
    pub inv_uin: i64,
    pub leader_info: CTeamPlayerInfo,
    pub team_id: u32,
}

impl TdrStruct for ZN2C_Req_CT_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Req_CT_InviteJoinTeam", native_size: 24, fields: &[
        FieldSpec { name: "InvUin", type_id: I64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "LeaderInfo", type_id: STRUCT, element_size: 43, capacity: 1, string_capacity: 0, refer: None, nested: Some("CTeamPlayerInfo") },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i64(self.inv_uin);
        self.leader_info.encode(w)?;
        w.u32(self.team_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let inv_uin = r.i64()?;
        let leader_info = CTeamPlayerInfo::decode(r)?;
        let team_id = r.u32()?;
        Ok(Self { inv_uin, leader_info, team_id })
    }
}

impl Message for ZN2C_Req_CT_InviteJoinTeam { const CMD: u16 = 0x1281; const CMD_MACRO: &'static str = "ID_ZN2C_REQ_CT_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Res_CT_InviteJoinTeam {
    pub team_id: u32,
    pub is_agree: u8,
    pub reason: u16,
}

impl TdrStruct for C2ZN_Res_CT_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Res_CT_InviteJoinTeam", native_size: 7, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "IsAgree", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u8(self.is_agree);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let is_agree = r.u8()?;
        let reason = r.u16()?;
        Ok(Self { team_id, is_agree, reason })
    }
}

impl Message for C2ZN_Res_CT_InviteJoinTeam { const CMD: u16 = 0x1282; const CMD_MACRO: &'static str = "ID_C2ZN_RES_CT_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_CT_RefuseJoinTeam {
    pub uin: u64,
    pub team_id: u32,
    pub nick_name: String,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Res_CT_RefuseJoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Res_CT_RefuseJoinTeam", native_size: 15, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "NickName", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u32(self.team_id);
        w.string(&self.nick_name, 32)?;
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let team_id = r.u32()?;
        let nick_name = r.string(32)?;
        let reason = r.u16()?;
        Ok(Self { uin, team_id, nick_name, reason })
    }
}

impl Message for ZN2C_Res_CT_RefuseJoinTeam { const CMD: u16 = 0x1283; const CMD_MACRO: &'static str = "ID_ZN2C_RES_CT_REFUSEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_JoinTeam {
    pub team_id: u32,
    pub cnt: u8,
    pub team: Vec<CTeamPlayerInfo>,
}

impl TdrStruct for ZN2C_Ntf_CT_JoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_JoinTeam", native_size: 125, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Cnt", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Team", type_id: STRUCT, element_size: 43, capacity: 10, string_capacity: 0, refer: Some("Cnt"), nested: Some("CTeamPlayerInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u8(self.cnt);
        let n = count_of(i64::from(self.cnt), "Team", 10)?;
        if self.team.len() > 10 { return Err(TdrError::ArrayTooLong { field: "Team", count: self.team.len(), cap: 10 }); }
        for i in 0..n { match self.team.get(i) { Some(v) => { v.encode(w)?; } None => { let v = CTeamPlayerInfo::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let cnt = r.u8()?;
        let n = r.count("Team", usize::try_from(i64::from(cnt)).unwrap_or(usize::MAX), 10)?;
        let team = (0..n).map(|_| Ok(CTeamPlayerInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { team_id, cnt, team })
    }
}

impl Message for ZN2C_Ntf_CT_JoinTeam { const CMD: u16 = 0x1284; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_JOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_CT_Teamid {
    pub uin: u64,
    pub team_id: u32,
    pub result: u16,
}

impl TdrStruct for ZN2C_Res_CT_Teamid {
    const SPEC: Spec = Spec { name: "ZN2C_Res_CT_Teamid", native_size: 14, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u32(self.team_id);
        w.u16(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let team_id = r.u32()?;
        let result = r.u16()?;
        Ok(Self { uin, team_id, result })
    }
}

impl Message for ZN2C_Res_CT_Teamid { const CMD: u16 = 0x1285; const CMD_MACRO: &'static str = "ID_ZN2C_RES_CT_TEAMID"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_JoinTeamFail {
    pub team_id: u32,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Ntf_CT_JoinTeamFail {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_JoinTeamFail", native_size: 6, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let reason = r.u16()?;
        Ok(Self { team_id, reason })
    }
}

impl Message for ZN2C_Ntf_CT_JoinTeamFail { const CMD: u16 = 0x1286; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_JOINTEAMFAIL"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_CT_ExitTeam {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_CT_ExitTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_CT_ExitTeam", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_CT_ExitTeam { const CMD: u16 = 0x1287; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_CT_EXITTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_ExitTeam {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_CT_ExitTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_ExitTeam", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_CT_ExitTeam { const CMD: u16 = 0x1288; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_EXITTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_CT_RemoveMember {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Req_CT_RemoveMember {
    const SPEC: Spec = Spec { name: "C2ZN_Req_CT_RemoveMember", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Req_CT_RemoveMember { const CMD: u16 = 0x1289; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_CT_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_CT_RemoveMember {
    pub team_id: u32,
    pub uin: u64,
    pub result: u8,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Res_CT_RemoveMember {
    const SPEC: Spec = Spec { name: "ZN2C_Res_CT_RemoveMember", native_size: 15, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Result", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.u8(self.result);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let result = r.u8()?;
        let reason = r.u16()?;
        Ok(Self { team_id, uin, result, reason })
    }
}

impl Message for ZN2C_Res_CT_RemoveMember { const CMD: u16 = 0x128a; const CMD_MACRO: &'static str = "ID_ZN2C_RES_CT_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_RemoveMember {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_CT_RemoveMember {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_RemoveMember", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_CT_RemoveMember { const CMD: u16 = 0x128b; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_CT_ReadyFight {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_CT_ReadyFight {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_CT_ReadyFight", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_CT_ReadyFight { const CMD: u16 = 0x1290; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_CT_READYFIGHT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_ReadyFight {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_CT_ReadyFight {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_ReadyFight", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_CT_ReadyFight { const CMD: u16 = 0x1291; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_READYFIGHT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_CT_CancelReady {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Req_CT_CancelReady {
    const SPEC: Spec = Spec { name: "C2ZN_Req_CT_CancelReady", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Req_CT_CancelReady { const CMD: u16 = 0x1292; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_CT_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_CT_CancelReady {
    pub is_agree: u8,
}

impl TdrStruct for ZN2C_Res_CT_CancelReady {
    const SPEC: Spec = Spec { name: "ZN2C_Res_CT_CancelReady", native_size: 1, fields: &[
        FieldSpec { name: "IsAgree", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u8(self.is_agree);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let is_agree = r.u8()?;
        Ok(Self { is_agree })
    }
}

impl Message for ZN2C_Res_CT_CancelReady { const CMD: u16 = 0x1293; const CMD_MACRO: &'static str = "ID_ZN2C_RES_CT_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_CancelReady {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_CT_CancelReady {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_CancelReady", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_CT_CancelReady { const CMD: u16 = 0x1294; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_CT_StartMatch {
    pub clan_group_id: u8,
    pub clan_group_name: String,
    pub clan_score: u16,
    pub team_id: u32,
    pub uin: u64,
    pub match_mode: i32,
    pub ds_cnt: u8,
    pub ds_list: Vec<PLMatchDsRegionInfo>,
}

impl TdrStruct for C2ZN_Req_CT_StartMatch {
    const SPEC: Spec = Spec { name: "C2ZN_Req_CT_StartMatch", native_size: 469, fields: &[
        FieldSpec { name: "ClanGroupId", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ClanGroupName", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 12, refer: None, nested: None },
        FieldSpec { name: "ClanScore", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MatchMode", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DsCnt", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DsList", type_id: STRUCT, element_size: 14, capacity: 32, string_capacity: 0, refer: Some("DsCnt"), nested: Some("PLMatchDsRegionInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u8(self.clan_group_id);
        w.string(&self.clan_group_name, 12)?;
        w.u16(self.clan_score);
        w.u32(self.team_id);
        w.u64(self.uin);
        w.i32(self.match_mode);
        w.u8(self.ds_cnt);
        let n = count_of(i64::from(self.ds_cnt), "DsList", 32)?;
        if self.ds_list.len() > 32 { return Err(TdrError::ArrayTooLong { field: "DsList", count: self.ds_list.len(), cap: 32 }); }
        for i in 0..n { match self.ds_list.get(i) { Some(v) => { v.encode(w)?; } None => { let v = PLMatchDsRegionInfo::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let clan_group_id = r.u8()?;
        let clan_group_name = r.string(12)?;
        let clan_score = r.u16()?;
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let match_mode = r.i32()?;
        let ds_cnt = r.u8()?;
        let n = r.count("DsList", usize::try_from(i64::from(ds_cnt)).unwrap_or(usize::MAX), 32)?;
        let ds_list = (0..n).map(|_| Ok(PLMatchDsRegionInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { clan_group_id, clan_group_name, clan_score, team_id, uin, match_mode, ds_cnt, ds_list })
    }
}

impl Message for C2ZN_Req_CT_StartMatch { const CMD: u16 = 0x12a0; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_CT_TEAMSTARTMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_CT_StartMatch {
    pub result: i32,
    pub expect_time: i32,
}

impl TdrStruct for ZN2C_Res_CT_StartMatch {
    const SPEC: Spec = Spec { name: "ZN2C_Res_CT_StartMatch", native_size: 8, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ExpectTime", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        w.i32(self.expect_time);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        let expect_time = r.i32()?;
        Ok(Self { result, expect_time })
    }
}

impl Message for ZN2C_Res_CT_StartMatch { const CMD: u16 = 0x12a1; const CMD_MACRO: &'static str = "ID_ZN2C_RES_CT_TEAMSTARTMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_Matching {
    pub expect_time: i32,
}

impl TdrStruct for ZN2C_Ntf_CT_Matching {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_Matching", native_size: 4, fields: &[
        FieldSpec { name: "ExpectTime", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.expect_time);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let expect_time = r.i32()?;
        Ok(Self { expect_time })
    }
}

impl Message for ZN2C_Ntf_CT_Matching { const CMD: u16 = 0x12a2; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_TEAMMATCHING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_MatchResult {
    pub result: i32,
}

impl TdrStruct for ZN2C_Ntf_CT_MatchResult {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_MatchResult", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Ntf_CT_MatchResult { const CMD: u16 = 0x12a3; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_TEAMMATCHRESULT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_CT_StopMatch {
    pub team_id: u32,
    pub uin: u64,
    pub is_time_out: u8,
}

impl TdrStruct for C2ZN_Req_CT_StopMatch {
    const SPEC: Spec = Spec { name: "C2ZN_Req_CT_StopMatch", native_size: 13, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "IsTimeOut", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.u8(self.is_time_out);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let is_time_out = r.u8()?;
        Ok(Self { team_id, uin, is_time_out })
    }
}

impl Message for C2ZN_Req_CT_StopMatch { const CMD: u16 = 0x12a4; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_CT_TEAMSTOPMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_CT_StopMatch {
    pub result: i32,
}

impl TdrStruct for ZN2C_Res_CT_StopMatch {
    const SPEC: Spec = Spec { name: "ZN2C_Res_CT_StopMatch", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Res_CT_StopMatch { const CMD: u16 = 0x12a5; const CMD_MACRO: &'static str = "ID_ZN2C_RES_CT_TEAMSTOPMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_MatchStopped {
    pub result: i32,
}

impl TdrStruct for ZN2C_Ntf_CT_MatchStopped {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_MatchStopped", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Ntf_CT_MatchStopped { const CMD: u16 = 0x12a6; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_TEAMMATCHSTOPPED"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_CT_Fighting {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_CT_Fighting {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_CT_Fighting", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_CT_Fighting { const CMD: u16 = 0x12a7; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_CT_FIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_Fighting {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_CT_Fighting {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_Fighting", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_CT_Fighting { const CMD: u16 = 0x12a8; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_FIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_CT_BreakFighting {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_CT_BreakFighting {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_CT_BreakFighting", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_CT_BreakFighting { const CMD: u16 = 0x12a9; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_CT_BREAKFIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_BreakFighting {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_CT_BreakFighting {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_BreakFighting", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_CT_BreakFighting { const CMD: u16 = 0x12aa; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_BREAKFIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_CT_FightOver {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_CT_FightOver {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_CT_FightOver", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_CT_FightOver { const CMD: u16 = 0x12ab; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_CT_FIGHTOVER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_FightOver {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_CT_FightOver {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_FightOver", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_CT_FightOver { const CMD: u16 = 0x12ac; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_FIGHTOVER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_CT_DismissTeam {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_CT_DismissTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_CT_DismissTeam", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_CT_DismissTeam { const CMD: u16 = 0x12ad; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_CT_DISMISSTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_CT_TeamDismissed {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_CT_TeamDismissed {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_CT_TeamDismissed", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_CT_TeamDismissed { const CMD: u16 = 0x12ae; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_CT_TEAMDISMISSED"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GTeamPlayerInfo {
    pub uin: u64,
    pub nick_name: String,
    pub role: u8,
    pub state: u8,
    pub exp: i32,
    pub pvp_score: i32,
    pub pve_top_score: i32,
    pub versus_game_count: i32,
}

impl TdrStruct for GTeamPlayerInfo {
    const SPEC: Spec = Spec { name: "GTeamPlayerInfo", native_size: 27, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "NickName", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
        FieldSpec { name: "Role", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "State", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Exp", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PVPScore", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PVETopScore", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "VersusGameCount", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.string(&self.nick_name, 32)?;
        w.u8(self.role);
        w.u8(self.state);
        w.i32(self.exp);
        w.i32(self.pvp_score);
        w.i32(self.pve_top_score);
        w.i32(self.versus_game_count);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let nick_name = r.string(32)?;
        let role = r.u8()?;
        let state = r.u8()?;
        let exp = r.i32()?;
        let pvp_score = r.i32()?;
        let pve_top_score = r.i32()?;
        let versus_game_count = r.i32()?;
        Ok(Self { uin, nick_name, role, state, exp, pvp_score, pve_top_score, versus_game_count })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GTeamMatchInfo {
    pub match_info: Vec<u32>,
}

impl TdrStruct for GTeamMatchInfo {
    const SPEC: Spec = Spec { name: "GTeamMatchInfo", native_size: 16, fields: &[
        FieldSpec { name: "MatchInfo", type_id: U32, element_size: 4, capacity: 4, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        let n = 4;
        if self.match_info.len() > 4 { return Err(TdrError::ArrayTooLong { field: "MatchInfo", count: self.match_info.len(), cap: 4 }); }
        for i in 0..n { match self.match_info.get(i) { Some(v) => { w.u32(*v); } None => { let v = 0; w.u32(v); } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = 4;
        let match_info = (0..n).map(|_| Ok(r.u32()?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { match_info })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_GT_InviteJoinTeam {
    pub team_id: u32,
    pub leader_info: GTeamPlayerInfo,
    pub inv_fri_list: UinList,
    pub inv_clan_list: UinList,
    pub match_pad: GTeamMatchInfo,
}

impl TdrStruct for C2ZN_Req_GT_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Req_GT_InviteJoinTeam", native_size: 209, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "LeaderInfo", type_id: STRUCT, element_size: 58, capacity: 1, string_capacity: 0, refer: None, nested: Some("GTeamPlayerInfo") },
        FieldSpec { name: "InvFriList", type_id: STRUCT, element_size: 81, capacity: 1, string_capacity: 0, refer: None, nested: Some("UinList") },
        FieldSpec { name: "InvClanList", type_id: STRUCT, element_size: 81, capacity: 1, string_capacity: 0, refer: None, nested: Some("UinList") },
        FieldSpec { name: "MatchPad", type_id: STRUCT, element_size: 16, capacity: 1, string_capacity: 0, refer: None, nested: Some("GTeamMatchInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        self.leader_info.encode(w)?;
        self.inv_fri_list.encode(w)?;
        self.inv_clan_list.encode(w)?;
        self.match_pad.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let leader_info = GTeamPlayerInfo::decode(r)?;
        let inv_fri_list = UinList::decode(r)?;
        let inv_clan_list = UinList::decode(r)?;
        let match_pad = GTeamMatchInfo::decode(r)?;
        Ok(Self { team_id, leader_info, inv_fri_list, inv_clan_list, match_pad })
    }
}

impl Message for C2ZN_Req_GT_InviteJoinTeam { const CMD: u16 = 0x1301; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_GT_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Req_GT_InviteJoinTeam {
    pub inv_uin: i64,
    pub leader_info: GTeamPlayerInfo,
    pub team_id: u32,
    pub match_pad: GTeamMatchInfo,
}

impl TdrStruct for ZN2C_Req_GT_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Req_GT_InviteJoinTeam", native_size: 55, fields: &[
        FieldSpec { name: "InvUin", type_id: I64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "LeaderInfo", type_id: STRUCT, element_size: 58, capacity: 1, string_capacity: 0, refer: None, nested: Some("GTeamPlayerInfo") },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MatchPad", type_id: STRUCT, element_size: 16, capacity: 1, string_capacity: 0, refer: None, nested: Some("GTeamMatchInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i64(self.inv_uin);
        self.leader_info.encode(w)?;
        w.u32(self.team_id);
        self.match_pad.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let inv_uin = r.i64()?;
        let leader_info = GTeamPlayerInfo::decode(r)?;
        let team_id = r.u32()?;
        let match_pad = GTeamMatchInfo::decode(r)?;
        Ok(Self { inv_uin, leader_info, team_id, match_pad })
    }
}

impl Message for ZN2C_Req_GT_InviteJoinTeam { const CMD: u16 = 0x1302; const CMD_MACRO: &'static str = "ID_ZN2C_REQ_GT_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Res_GT_InviteJoinTeam {
    pub team_id: u32,
    pub is_agree: u8,
    pub reason: u16,
}

impl TdrStruct for C2ZN_Res_GT_InviteJoinTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Res_GT_InviteJoinTeam", native_size: 7, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "IsAgree", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u8(self.is_agree);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let is_agree = r.u8()?;
        let reason = r.u16()?;
        Ok(Self { team_id, is_agree, reason })
    }
}

impl Message for C2ZN_Res_GT_InviteJoinTeam { const CMD: u16 = 0x1303; const CMD_MACRO: &'static str = "ID_C2ZN_RES_GT_INVITEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_GT_RefuseJoinTeam {
    pub uin: u64,
    pub team_id: u32,
    pub nick_name: String,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Res_GT_RefuseJoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Res_GT_RefuseJoinTeam", native_size: 15, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "NickName", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 32, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u32(self.team_id);
        w.string(&self.nick_name, 32)?;
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let team_id = r.u32()?;
        let nick_name = r.string(32)?;
        let reason = r.u16()?;
        Ok(Self { uin, team_id, nick_name, reason })
    }
}

impl Message for ZN2C_Res_GT_RefuseJoinTeam { const CMD: u16 = 0x1304; const CMD_MACRO: &'static str = "ID_ZN2C_RES_GT_REFUSEJOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_JoinTeam {
    pub team_id: u32,
    pub cnt: u8,
    pub team: Vec<GTeamPlayerInfo>,
    pub match_pad: GTeamMatchInfo,
}

impl TdrStruct for ZN2C_Ntf_GT_JoinTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_JoinTeam", native_size: 291, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Cnt", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Team", type_id: STRUCT, element_size: 58, capacity: 10, string_capacity: 0, refer: Some("Cnt"), nested: Some("GTeamPlayerInfo") },
        FieldSpec { name: "MatchPad", type_id: STRUCT, element_size: 16, capacity: 1, string_capacity: 0, refer: None, nested: Some("GTeamMatchInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u8(self.cnt);
        let n = count_of(i64::from(self.cnt), "Team", 10)?;
        if self.team.len() > 10 { return Err(TdrError::ArrayTooLong { field: "Team", count: self.team.len(), cap: 10 }); }
        for i in 0..n { match self.team.get(i) { Some(v) => { v.encode(w)?; } None => { let v = GTeamPlayerInfo::default(); v.encode(w)?; } } }
        self.match_pad.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let cnt = r.u8()?;
        let n = r.count("Team", usize::try_from(i64::from(cnt)).unwrap_or(usize::MAX), 10)?;
        let team = (0..n).map(|_| Ok(GTeamPlayerInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        let match_pad = GTeamMatchInfo::decode(r)?;
        Ok(Self { team_id, cnt, team, match_pad })
    }
}

impl Message for ZN2C_Ntf_GT_JoinTeam { const CMD: u16 = 0x1305; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_JOINTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_GT_Teamid {
    pub uin: u64,
    pub team_id: u32,
    pub result: u16,
}

impl TdrStruct for ZN2C_Res_GT_Teamid {
    const SPEC: Spec = Spec { name: "ZN2C_Res_GT_Teamid", native_size: 14, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u32(self.team_id);
        w.u16(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let team_id = r.u32()?;
        let result = r.u16()?;
        Ok(Self { uin, team_id, result })
    }
}

impl Message for ZN2C_Res_GT_Teamid { const CMD: u16 = 0x1306; const CMD_MACRO: &'static str = "ID_ZN2C_RES_GT_TEAMID"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_JoinTeamFail {
    pub team_id: u32,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Ntf_GT_JoinTeamFail {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_JoinTeamFail", native_size: 6, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let reason = r.u16()?;
        Ok(Self { team_id, reason })
    }
}

impl Message for ZN2C_Ntf_GT_JoinTeamFail { const CMD: u16 = 0x1307; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_JOINTEAMFAIL"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_GT_ExitTeam {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_GT_ExitTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_GT_ExitTeam", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_GT_ExitTeam { const CMD: u16 = 0x1308; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_GT_EXITTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_ExitTeam {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_GT_ExitTeam {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_ExitTeam", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_GT_ExitTeam { const CMD: u16 = 0x1309; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_EXITTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_GT_RemoveMember {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Req_GT_RemoveMember {
    const SPEC: Spec = Spec { name: "C2ZN_Req_GT_RemoveMember", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Req_GT_RemoveMember { const CMD: u16 = 0x130a; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_GT_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_GT_RemoveMember {
    pub team_id: u32,
    pub uin: u64,
    pub result: u8,
    pub reason: u16,
}

impl TdrStruct for ZN2C_Res_GT_RemoveMember {
    const SPEC: Spec = Spec { name: "ZN2C_Res_GT_RemoveMember", native_size: 15, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Result", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.u8(self.result);
        w.u16(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let result = r.u8()?;
        let reason = r.u16()?;
        Ok(Self { team_id, uin, result, reason })
    }
}

impl Message for ZN2C_Res_GT_RemoveMember { const CMD: u16 = 0x130b; const CMD_MACRO: &'static str = "ID_ZN2C_RES_GT_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_RemoveMember {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_GT_RemoveMember {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_RemoveMember", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_GT_RemoveMember { const CMD: u16 = 0x130c; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_REMOVEMEMBER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_GT_ReadyFight {
    pub team_id: u32,
    pub uin: u64,
    pub mode_id: i32,
    pub sub_mode_id: i32,
    pub map_id: i16,
    pub hard_level: i16,
}

impl TdrStruct for C2ZN_Ntf_GT_ReadyFight {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_GT_ReadyFight", native_size: 24, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ModeId", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "SubModeId", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MapId", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "HardLevel", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.i32(self.mode_id);
        w.i32(self.sub_mode_id);
        w.i16(self.map_id);
        w.i16(self.hard_level);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let mode_id = r.i32()?;
        let sub_mode_id = r.i32()?;
        let map_id = r.i16()?;
        let hard_level = r.i16()?;
        Ok(Self { team_id, uin, mode_id, sub_mode_id, map_id, hard_level })
    }
}

impl Message for C2ZN_Ntf_GT_ReadyFight { const CMD: u16 = 0x1310; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_GT_READYFIGHT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_ReadyFight {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_GT_ReadyFight {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_ReadyFight", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_GT_ReadyFight { const CMD: u16 = 0x1311; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_READYFIGHT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_GT_CancelReady {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Req_GT_CancelReady {
    const SPEC: Spec = Spec { name: "C2ZN_Req_GT_CancelReady", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Req_GT_CancelReady { const CMD: u16 = 0x1312; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_GT_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_GT_CancelReady {
    pub is_agree: u8,
}

impl TdrStruct for ZN2C_Res_GT_CancelReady {
    const SPEC: Spec = Spec { name: "ZN2C_Res_GT_CancelReady", native_size: 1, fields: &[
        FieldSpec { name: "IsAgree", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u8(self.is_agree);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let is_agree = r.u8()?;
        Ok(Self { is_agree })
    }
}

impl Message for ZN2C_Res_GT_CancelReady { const CMD: u16 = 0x1313; const CMD_MACRO: &'static str = "ID_ZN2C_RES_GT_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_CancelReady {
    pub uin: u64,
    pub reason: u8,
}

impl TdrStruct for ZN2C_Ntf_GT_CancelReady {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_CancelReady", native_size: 9, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Reason", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u8(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let reason = r.u8()?;
        Ok(Self { uin, reason })
    }
}

impl Message for ZN2C_Ntf_GT_CancelReady { const CMD: u16 = 0x1314; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_CANCELREADY"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_GT_ChangeMatchMode {
    pub team_id: u32,
    pub match_pad: GTeamMatchInfo,
}

impl TdrStruct for C2ZN_Ntf_GT_ChangeMatchMode {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_GT_ChangeMatchMode", native_size: 20, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MatchPad", type_id: STRUCT, element_size: 16, capacity: 1, string_capacity: 0, refer: None, nested: Some("GTeamMatchInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        self.match_pad.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let match_pad = GTeamMatchInfo::decode(r)?;
        Ok(Self { team_id, match_pad })
    }
}

impl Message for C2ZN_Ntf_GT_ChangeMatchMode { const CMD: u16 = 0x1315; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_GT_CHANGEMATCHMODE"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_ChangeMatchMode {
    pub match_pad: GTeamMatchInfo,
}

impl TdrStruct for ZN2C_Ntf_GT_ChangeMatchMode {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_ChangeMatchMode", native_size: 16, fields: &[
        FieldSpec { name: "MatchPad", type_id: STRUCT, element_size: 16, capacity: 1, string_capacity: 0, refer: None, nested: Some("GTeamMatchInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        self.match_pad.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let match_pad = GTeamMatchInfo::decode(r)?;
        Ok(Self { match_pad })
    }
}

impl Message for ZN2C_Ntf_GT_ChangeMatchMode { const CMD: u16 = 0x1316; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_CHANGEMATCHMODE"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_GT_StartMatch {
    pub team_id: u32,
    pub uin: u64,
    pub match_settings: crate::room::MatchSettings,
    pub hard_level: i32,
    pub map_count: u8,
    pub map_ids: Vec<u32>,
}

impl TdrStruct for C2ZN_Req_GT_StartMatch {
    const SPEC: Spec = Spec { name: "C2ZN_Req_GT_StartMatch", native_size: 170, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MatchSettings", type_id: STRUCT, element_size: 56, capacity: 1, string_capacity: 0, refer: None, nested: Some("MatchSettings") },
        FieldSpec { name: "HardLevel", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MapCount", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MapIds", type_id: U32, element_size: 4, capacity: 32, string_capacity: 0, refer: Some("MapCount"), nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        self.match_settings.encode(w)?;
        w.i32(self.hard_level);
        w.u8(self.map_count);
        let n = count_of(i64::from(self.map_count), "MapIds", 32)?;
        if self.map_ids.len() > 32 { return Err(TdrError::ArrayTooLong { field: "MapIds", count: self.map_ids.len(), cap: 32 }); }
        for i in 0..n { match self.map_ids.get(i) { Some(v) => { w.u32(*v); } None => { let v = 0; w.u32(v); } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let match_settings = crate::room::MatchSettings::decode(r)?;
        let hard_level = r.i32()?;
        let map_count = r.u8()?;
        let n = r.count("MapIds", usize::try_from(i64::from(map_count)).unwrap_or(usize::MAX), 32)?;
        let map_ids = (0..n).map(|_| Ok(r.u32()?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { team_id, uin, match_settings, hard_level, map_count, map_ids })
    }
}

impl Message for C2ZN_Req_GT_StartMatch { const CMD: u16 = 0x1320; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_GT_TEAMSTARTMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_GT_StartMatch {
    pub result: i32,
    pub expect_time: i32,
}

impl TdrStruct for ZN2C_Res_GT_StartMatch {
    const SPEC: Spec = Spec { name: "ZN2C_Res_GT_StartMatch", native_size: 8, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ExpectTime", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        w.i32(self.expect_time);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        let expect_time = r.i32()?;
        Ok(Self { result, expect_time })
    }
}

impl Message for ZN2C_Res_GT_StartMatch { const CMD: u16 = 0x1321; const CMD_MACRO: &'static str = "ID_ZN2C_RES_GT_TEAMSTARTMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_Matching {
    pub expect_time: i32,
}

impl TdrStruct for ZN2C_Ntf_GT_Matching {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_Matching", native_size: 4, fields: &[
        FieldSpec { name: "ExpectTime", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.expect_time);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let expect_time = r.i32()?;
        Ok(Self { expect_time })
    }
}

impl Message for ZN2C_Ntf_GT_Matching { const CMD: u16 = 0x1322; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_TEAMMATCHING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_MatchResult {
    pub result: i32,
}

impl TdrStruct for ZN2C_Ntf_GT_MatchResult {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_MatchResult", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Ntf_GT_MatchResult { const CMD: u16 = 0x1323; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_TEAMMATCHRESULT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Req_GT_StopMatch {
    pub team_id: u32,
    pub uin: u64,
    pub is_time_out: u8,
}

impl TdrStruct for C2ZN_Req_GT_StopMatch {
    const SPEC: Spec = Spec { name: "C2ZN_Req_GT_StopMatch", native_size: 13, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "IsTimeOut", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        w.u8(self.is_time_out);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        let is_time_out = r.u8()?;
        Ok(Self { team_id, uin, is_time_out })
    }
}

impl Message for C2ZN_Req_GT_StopMatch { const CMD: u16 = 0x1324; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_GT_TEAMSTOPMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Res_GT_StopMatch {
    pub result: i32,
}

impl TdrStruct for ZN2C_Res_GT_StopMatch {
    const SPEC: Spec = Spec { name: "ZN2C_Res_GT_StopMatch", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Res_GT_StopMatch { const CMD: u16 = 0x1325; const CMD_MACRO: &'static str = "ID_ZN2C_RES_GT_TEAMSTOPMATCH"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_MatchStopped {
    pub result: i32,
}

impl TdrStruct for ZN2C_Ntf_GT_MatchStopped {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_MatchStopped", native_size: 4, fields: &[
        FieldSpec { name: "Result", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.result);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.i32()?;
        Ok(Self { result })
    }
}

impl Message for ZN2C_Ntf_GT_MatchStopped { const CMD: u16 = 0x1326; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_TEAMMATCHSTOPPED"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_GT_Fighting {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_GT_Fighting {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_GT_Fighting", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_GT_Fighting { const CMD: u16 = 0x1330; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_GT_FIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_Fighting {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_GT_Fighting {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_Fighting", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_GT_Fighting { const CMD: u16 = 0x1331; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_FIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_GT_BreakFighting {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_GT_BreakFighting {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_GT_BreakFighting", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_GT_BreakFighting { const CMD: u16 = 0x1332; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_GT_BREAKFIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_BreakFighting {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_GT_BreakFighting {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_BreakFighting", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_GT_BreakFighting { const CMD: u16 = 0x1333; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_BREAKFIGHTING"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_GT_FightOver {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_GT_FightOver {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_GT_FightOver", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_GT_FightOver { const CMD: u16 = 0x1334; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_GT_FIGHTOVER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_FightOver {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_GT_FightOver {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_FightOver", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_GT_FightOver { const CMD: u16 = 0x1335; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_FIGHTOVER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_Ntf_GT_DismissTeam {
    pub team_id: u32,
    pub uin: u64,
}

impl TdrStruct for C2ZN_Ntf_GT_DismissTeam {
    const SPEC: Spec = Spec { name: "C2ZN_Ntf_GT_DismissTeam", native_size: 12, fields: &[
        FieldSpec { name: "TeamId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.team_id);
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let team_id = r.u32()?;
        let uin = r.u64()?;
        Ok(Self { team_id, uin })
    }
}

impl Message for C2ZN_Ntf_GT_DismissTeam { const CMD: u16 = 0x1340; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_GT_DISMISSTEAM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_Ntf_GT_TeamDismissed {
    pub uin: u64,
}

impl TdrStruct for ZN2C_Ntf_GT_TeamDismissed {
    const SPEC: Spec = Spec { name: "ZN2C_Ntf_GT_TeamDismissed", native_size: 8, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        Ok(Self { uin })
    }
}

impl Message for ZN2C_Ntf_GT_TeamDismissed { const CMD: u16 = 0x1341; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_GT_TEAMDISMISSED"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_NtfStartOnlineMatch {
    pub result: u16,
    pub mode_id: i32,
    pub sub_mode_id: i32,
    pub room_id: u64,
    pub map_id: i16,
    pub ds_info: crate::room::GameServerInfo,
    pub online_match_type: i32,
    pub count: u32,
    pub members: Vec<PersonMatch_LodingMember>,
}

impl TdrStruct for ZN2C_NtfStartOnlineMatch {
    const SPEC: Spec = Spec { name: "ZN2C_NtfStartOnlineMatch", native_size: 436, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ModeId", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "SubModeId", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "RoomId", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MapId", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DSInfo", type_id: STRUCT, element_size: 151, capacity: 1, string_capacity: 0, refer: None, nested: Some("GameServerInfo") },
        FieldSpec { name: "OnlineMatchType", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Count", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Members", type_id: STRUCT, element_size: 54, capacity: 32, string_capacity: 0, refer: Some("Count"), nested: Some("PersonMatch_LodingMember") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        w.i32(self.mode_id);
        w.i32(self.sub_mode_id);
        w.u64(self.room_id);
        w.i16(self.map_id);
        self.ds_info.encode(w)?;
        w.i32(self.online_match_type);
        w.u32(self.count);
        let n = count_of(i64::from(self.count), "Members", 32)?;
        if self.members.len() > 32 { return Err(TdrError::ArrayTooLong { field: "Members", count: self.members.len(), cap: 32 }); }
        for i in 0..n { match self.members.get(i) { Some(v) => { v.encode(w)?; } None => { let v = PersonMatch_LodingMember::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let mode_id = r.i32()?;
        let sub_mode_id = r.i32()?;
        let room_id = r.u64()?;
        let map_id = r.i16()?;
        let ds_info = crate::room::GameServerInfo::decode(r)?;
        let online_match_type = r.i32()?;
        let count = r.u32()?;
        let n = r.count("Members", usize::try_from(i64::from(count)).unwrap_or(usize::MAX), 32)?;
        let members = (0..n).map(|_| Ok(PersonMatch_LodingMember::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { result, mode_id, sub_mode_id, room_id, map_id, ds_info, online_match_type, count, members })
    }
}

impl Message for ZN2C_NtfStartOnlineMatch { const CMD: u16 = 0xf107; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_STARTONLINEMATCH"; }

pub const TEAMS_SPECS: &[Spec] = &[
    C2ZN_ReqStartRoomAlloc::SPEC,
    ZN2C_NtfEnterRoomAlloc::SPEC,
    ZN2C_ResStartRoomAlloc::SPEC,
    C2ZN_ReqQuitRoomAlloc::SPEC,
    ZN2C_ResQuitRoomAlloc::SPEC,
    PersonMatch_LodingMember::SPEC,
    ZN2C_NtfStartRoomAllocMatch::SPEC,
    DscPingInfo::SPEC,
    ZN2C_ReqDscPingInfo::SPEC,
    C2ZN_ResDscPingInfo::SPEC,
    C2ZN_NtfQuitRAMatch::SPEC,
    UinList::SPEC,
    C2ZN_Req_InviteJoinTeam::SPEC,
    TeamPlayerState::SPEC,
    TeamPlayerInfo::SPEC,
    ZN2C_Req_InviteJoinTeam::SPEC,
    C2ZN_Res_InviteJoinTeam::SPEC,
    ZN2C_Res_RefuseJoinTeam::SPEC,
    ZN2C_Ntf_JoinTeam::SPEC,
    ZN2C_Res_Teamid::SPEC,
    ZN2C_Ntf_JoinTeamFail::SPEC,
    C2ZN_Ntf_ExitTeam::SPEC,
    ZN2C_Ntf_ExitTeam::SPEC,
    C2ZN_Ntf_RemoveMember::SPEC,
    ZN2C_Ntf_RemoveMember::SPEC,
    C2ZN_Ntf_ReadyFight::SPEC,
    ZN2C_Ntf_ReadyFight::SPEC,
    C2ZN_Req_CancelReady::SPEC,
    ZN2C_Res_CancelReady::SPEC,
    ZN2C_Ntf_CancelReady::SPEC,
    PLMatchDsRegionInfo::SPEC,
    C2ZN_Req_StartMatch::SPEC,
    ZN2C_Res_StartMatch::SPEC,
    ZN2C_Ntf_Matching::SPEC,
    C2ZN_Req_StopMatch::SPEC,
    ZN2C_Res_StopMatch::SPEC,
    ZN2C_Ntf_MatchStopped::SPEC,
    C2ZN_Ntf_Leader2PLMatch::SPEC,
    ZN2C_Ntf_Leader2PLMatch::SPEC,
    C2ZN_Ntf_LeaderBack2Team::SPEC,
    ZN2C_Ntf_LeaderBack2Team::SPEC,
    C2ZN_Ntf_Fighting::SPEC,
    ZN2C_Ntf_Fighting::SPEC,
    C2ZN_Ntf_BreakFighting::SPEC,
    ZN2C_Ntf_BreakFighting::SPEC,
    C2ZN_Ntf_FightOver::SPEC,
    ZN2C_Ntf_FightOver::SPEC,
    C2ZN_Ntf_DismissTeam::SPEC,
    ZN2C_Ntf_TeamDismissed::SPEC,
    BTeamPlayerInfo::SPEC,
    C2ZN_Req_BT_InviteJoinTeam::SPEC,
    ZN2C_Req_BT_InviteJoinTeam::SPEC,
    C2ZN_Res_BT_InviteJoinTeam::SPEC,
    ZN2C_Res_BT_RefuseJoinTeam::SPEC,
    ZN2C_Ntf_BT_JoinTeam::SPEC,
    ZN2C_Res_BT_Teamid::SPEC,
    ZN2C_Ntf_BT_JoinTeamFail::SPEC,
    C2ZN_Ntf_BT_ExitTeam::SPEC,
    ZN2C_Ntf_BT_ExitTeam::SPEC,
    C2ZN_Ntf_BT_RemoveMember::SPEC,
    ZN2C_Ntf_BT_RemoveMember::SPEC,
    C2ZN_Ntf_BT_ReadyFight::SPEC,
    ZN2C_Ntf_BT_ReadyFight::SPEC,
    C2ZN_Req_BT_CancelReady::SPEC,
    ZN2C_Res_BT_CancelReady::SPEC,
    ZN2C_Ntf_BT_CancelReady::SPEC,
    C2ZN_Ntf_BT_ChangePayType::SPEC,
    ZN2C_Ntf_BT_ChangePayType::SPEC,
    C2ZN_Ntf_BT_ChangeMatchMode::SPEC,
    ZN2C_Ntf_BT_ChangeMatchMode::SPEC,
    C2ZN_Req_BT_StartMatch::SPEC,
    ZN2C_Res_BT_StartMatch::SPEC,
    ZN2C_Ntf_BT_Matching::SPEC,
    ZN2C_Ntf_BT_MatchResult::SPEC,
    C2ZN_Req_BT_StopMatch::SPEC,
    ZN2C_Res_BT_StopMatch::SPEC,
    ZN2C_Ntf_BT_MatchStopped::SPEC,
    C2ZN_Ntf_BT_Fighting::SPEC,
    ZN2C_Ntf_BT_Fighting::SPEC,
    C2ZN_Ntf_BT_BreakFighting::SPEC,
    ZN2C_Ntf_BT_BreakFighting::SPEC,
    C2ZN_Ntf_BT_FightOver::SPEC,
    ZN2C_Ntf_BT_FightOver::SPEC,
    C2ZN_Ntf_BT_DismissTeam::SPEC,
    ZN2C_Ntf_BT_TeamDismissed::SPEC,
    CTeamPlayerInfo::SPEC,
    C2ZN_Req_CT_InviteJoinTeam::SPEC,
    ZN2C_Req_CT_InviteJoinTeam::SPEC,
    C2ZN_Res_CT_InviteJoinTeam::SPEC,
    ZN2C_Res_CT_RefuseJoinTeam::SPEC,
    ZN2C_Ntf_CT_JoinTeam::SPEC,
    ZN2C_Res_CT_Teamid::SPEC,
    ZN2C_Ntf_CT_JoinTeamFail::SPEC,
    C2ZN_Ntf_CT_ExitTeam::SPEC,
    ZN2C_Ntf_CT_ExitTeam::SPEC,
    C2ZN_Req_CT_RemoveMember::SPEC,
    ZN2C_Res_CT_RemoveMember::SPEC,
    ZN2C_Ntf_CT_RemoveMember::SPEC,
    C2ZN_Ntf_CT_ReadyFight::SPEC,
    ZN2C_Ntf_CT_ReadyFight::SPEC,
    C2ZN_Req_CT_CancelReady::SPEC,
    ZN2C_Res_CT_CancelReady::SPEC,
    ZN2C_Ntf_CT_CancelReady::SPEC,
    C2ZN_Req_CT_StartMatch::SPEC,
    ZN2C_Res_CT_StartMatch::SPEC,
    ZN2C_Ntf_CT_Matching::SPEC,
    ZN2C_Ntf_CT_MatchResult::SPEC,
    C2ZN_Req_CT_StopMatch::SPEC,
    ZN2C_Res_CT_StopMatch::SPEC,
    ZN2C_Ntf_CT_MatchStopped::SPEC,
    C2ZN_Ntf_CT_Fighting::SPEC,
    ZN2C_Ntf_CT_Fighting::SPEC,
    C2ZN_Ntf_CT_BreakFighting::SPEC,
    ZN2C_Ntf_CT_BreakFighting::SPEC,
    C2ZN_Ntf_CT_FightOver::SPEC,
    ZN2C_Ntf_CT_FightOver::SPEC,
    C2ZN_Ntf_CT_DismissTeam::SPEC,
    ZN2C_Ntf_CT_TeamDismissed::SPEC,
    GTeamPlayerInfo::SPEC,
    GTeamMatchInfo::SPEC,
    C2ZN_Req_GT_InviteJoinTeam::SPEC,
    ZN2C_Req_GT_InviteJoinTeam::SPEC,
    C2ZN_Res_GT_InviteJoinTeam::SPEC,
    ZN2C_Res_GT_RefuseJoinTeam::SPEC,
    ZN2C_Ntf_GT_JoinTeam::SPEC,
    ZN2C_Res_GT_Teamid::SPEC,
    ZN2C_Ntf_GT_JoinTeamFail::SPEC,
    C2ZN_Ntf_GT_ExitTeam::SPEC,
    ZN2C_Ntf_GT_ExitTeam::SPEC,
    C2ZN_Req_GT_RemoveMember::SPEC,
    ZN2C_Res_GT_RemoveMember::SPEC,
    ZN2C_Ntf_GT_RemoveMember::SPEC,
    C2ZN_Ntf_GT_ReadyFight::SPEC,
    ZN2C_Ntf_GT_ReadyFight::SPEC,
    C2ZN_Req_GT_CancelReady::SPEC,
    ZN2C_Res_GT_CancelReady::SPEC,
    ZN2C_Ntf_GT_CancelReady::SPEC,
    C2ZN_Ntf_GT_ChangeMatchMode::SPEC,
    ZN2C_Ntf_GT_ChangeMatchMode::SPEC,
    C2ZN_Req_GT_StartMatch::SPEC,
    ZN2C_Res_GT_StartMatch::SPEC,
    ZN2C_Ntf_GT_Matching::SPEC,
    ZN2C_Ntf_GT_MatchResult::SPEC,
    C2ZN_Req_GT_StopMatch::SPEC,
    ZN2C_Res_GT_StopMatch::SPEC,
    ZN2C_Ntf_GT_MatchStopped::SPEC,
    C2ZN_Ntf_GT_Fighting::SPEC,
    ZN2C_Ntf_GT_Fighting::SPEC,
    C2ZN_Ntf_GT_BreakFighting::SPEC,
    ZN2C_Ntf_GT_BreakFighting::SPEC,
    C2ZN_Ntf_GT_FightOver::SPEC,
    ZN2C_Ntf_GT_FightOver::SPEC,
    C2ZN_Ntf_GT_DismissTeam::SPEC,
    ZN2C_Ntf_GT_TeamDismissed::SPEC,
    ZN2C_NtfStartOnlineMatch::SPEC,
];

pub const TEAMS_MACROS: &[(&str, i32)] = &[
    ("ID_C2ZN_REQ_STARTROOMALLOC", 0xa3a0),
    ("ID_ZN2C_NTF_ENTERROOMALLOC", 0xa3a1),
    ("ID_ZN2C_RES_STARTROOMALLOC", 0xa3a2),
    ("ID_C2ZN_REQ_QUITROOMALLOC", 0xa3a3),
    ("ID_ZN2C_RES_QUITROOMALLOC", 0xa3a4),
    ("ID_ZN2C_NTF_STARTROOMALLOCMATCH", 0xa3a5),
    ("ID_ZN2C_REQ_DSC_PINGINFO", 0xa3a6),
    ("ID_C2ZN_RES_DSC_PINGINFO", 0xa3a7),
    ("ID_C2ZN_NTF_QUITRAMATCH", 0xa3a8),
    ("ID_C2ZN_REQ_INVITEJOINTEAM", 0x1001),
    ("ID_ZN2C_REQ_INVITEJOINTEAM", 0x1002),
    ("ID_C2ZN_RES_INVITEJOINTEAM", 0x1003),
    ("ID_ZN2C_RES_REFUSEJOINTEAM", 0x1004),
    ("ID_ZN2C_NTF_JOINTEAM", 0x1005),
    ("ID_ZN2C_RES_TEAMID", 0x1006),
    ("ID_ZN2C_NTF_JOINTEAMFAIL", 0x1007),
    ("ID_C2ZN_NTF_EXITTEAM", 0x1008),
    ("ID_ZN2C_NTF_EXITTEAM", 0x1009),
    ("ID_C2ZN_NTF_REMOVEMEMBER", 0x100a),
    ("ID_ZN2C_NTF_REMOVEMEMBER", 0x100b),
    ("ID_C2ZN_NTF_READYFIGHT", 0x1010),
    ("ID_ZN2C_NTF_READYFIGHT", 0x1011),
    ("ID_C2ZN_REQ_CANCELREADY", 0x1012),
    ("ID_ZN2C_RES_CANCELREADY", 0x1013),
    ("ID_ZN2C_NTF_CANCELREADY", 0x1014),
    ("ID_C2ZN_REQ_TEAMSTARTMATCH", 0x1020),
    ("ID_ZN2C_RES_TEAMSTARTMATCH", 0x1021),
    ("ID_ZN2C_NTF_TEAMMATCHING", 0x1022),
    ("ID_C2ZN_REQ_TEAMSTOPMATCH", 0x1023),
    ("ID_ZN2C_RES_TEAMSTOPMATCH", 0x1024),
    ("ID_ZN2C_NTF_TEAMMATCHSTOPPED", 0x1025),
    ("ID_C2ZN_NTF_LEADER2PLMATCH", 0x1026),
    ("ID_ZN2C_NTF_LEADER2PLMATCH", 0x1027),
    ("ID_C2ZN_NTF_LEADERBACK2TEAM", 0x1028),
    ("ID_ZN2C_NTF_LEADERBACK2TEAM", 0x1029),
    ("ID_C2ZN_NTF_FIGHTING", 0x1030),
    ("ID_ZN2C_NTF_FIGHTING", 0x1031),
    ("ID_C2ZN_NTF_BREAKFIGHTING", 0x1032),
    ("ID_ZN2C_NTF_BREAKFIGHTING", 0x1033),
    ("ID_C2ZN_NTF_FIGHTOVER", 0x1034),
    ("ID_ZN2C_NTF_FIGHTOVER", 0x1035),
    ("ID_C2ZN_NTF_DISMISSTEAM", 0x1040),
    ("ID_ZN2C_NTF_TEAMDISMISSED", 0x1041),
    ("ID_C2ZN_REQ_BT_INVITEJOINTEAM", 0x1201),
    ("ID_ZN2C_REQ_BT_INVITEJOINTEAM", 0x1202),
    ("ID_C2ZN_RES_BT_INVITEJOINTEAM", 0x1203),
    ("ID_ZN2C_RES_BT_REFUSEJOINTEAM", 0x1204),
    ("ID_ZN2C_NTF_BT_JOINTEAM", 0x1205),
    ("ID_ZN2C_RES_BT_TEAMID", 0x1206),
    ("ID_ZN2C_NTF_BT_JOINTEAMFAIL", 0x1207),
    ("ID_C2ZN_NTF_BT_EXITTEAM", 0x1208),
    ("ID_ZN2C_NTF_BT_EXITTEAM", 0x1209),
    ("ID_C2ZN_NTF_BT_REMOVEMEMBER", 0x120a),
    ("ID_ZN2C_NTF_BT_REMOVEMEMBER", 0x120b),
    ("ID_C2ZN_NTF_BT_READYFIGHT", 0x1210),
    ("ID_ZN2C_NTF_BT_READYFIGHT", 0x1211),
    ("ID_C2ZN_REQ_BT_CANCELREADY", 0x1212),
    ("ID_ZN2C_RES_BT_CANCELREADY", 0x1213),
    ("ID_ZN2C_NTF_BT_CANCELREADY", 0x1214),
    ("ID_C2ZN_NTF_BT_CHANGEPAYTYPE", 0x1215),
    ("ID_ZN2C_NTF_BT_CHANGEPAYTYPE", 0x1216),
    ("ID_C2ZN_NTF_BT_CHANGEMATCHMODE", 0x1217),
    ("ID_ZN2C_NTF_BT_CHANGEMATCHMODE", 0x1218),
    ("ID_C2ZN_REQ_BT_TEAMSTARTMATCH", 0x1220),
    ("ID_ZN2C_RES_BT_TEAMSTARTMATCH", 0x1221),
    ("ID_ZN2C_NTF_BT_TEAMMATCHING", 0x1222),
    ("ID_ZN2C_NTF_BT_TEAMMATCHRESULT", 0x1223),
    ("ID_C2ZN_REQ_BT_TEAMSTOPMATCH", 0x1224),
    ("ID_ZN2C_RES_BT_TEAMSTOPMATCH", 0x1225),
    ("ID_ZN2C_NTF_BT_TEAMMATCHSTOPPED", 0x1226),
    ("ID_C2ZN_NTF_BT_FIGHTING", 0x1230),
    ("ID_ZN2C_NTF_BT_FIGHTING", 0x1231),
    ("ID_C2ZN_NTF_BT_BREAKFIGHTING", 0x1232),
    ("ID_ZN2C_NTF_BT_BREAKFIGHTING", 0x1233),
    ("ID_C2ZN_NTF_BT_FIGHTOVER", 0x1234),
    ("ID_ZN2C_NTF_BT_FIGHTOVER", 0x1235),
    ("ID_C2ZN_NTF_BT_DISMISSTEAM", 0x1240),
    ("ID_ZN2C_NTF_BT_TEAMDISMISSED", 0x1241),
    ("ID_C2ZN_REQ_CT_INVITEJOINTEAM", 0x1280),
    ("ID_ZN2C_REQ_CT_INVITEJOINTEAM", 0x1281),
    ("ID_C2ZN_RES_CT_INVITEJOINTEAM", 0x1282),
    ("ID_ZN2C_RES_CT_REFUSEJOINTEAM", 0x1283),
    ("ID_ZN2C_NTF_CT_JOINTEAM", 0x1284),
    ("ID_ZN2C_RES_CT_TEAMID", 0x1285),
    ("ID_ZN2C_NTF_CT_JOINTEAMFAIL", 0x1286),
    ("ID_C2ZN_NTF_CT_EXITTEAM", 0x1287),
    ("ID_ZN2C_NTF_CT_EXITTEAM", 0x1288),
    ("ID_C2ZN_REQ_CT_REMOVEMEMBER", 0x1289),
    ("ID_ZN2C_RES_CT_REMOVEMEMBER", 0x128a),
    ("ID_ZN2C_NTF_CT_REMOVEMEMBER", 0x128b),
    ("ID_C2ZN_NTF_CT_READYFIGHT", 0x1290),
    ("ID_ZN2C_NTF_CT_READYFIGHT", 0x1291),
    ("ID_C2ZN_REQ_CT_CANCELREADY", 0x1292),
    ("ID_ZN2C_RES_CT_CANCELREADY", 0x1293),
    ("ID_ZN2C_NTF_CT_CANCELREADY", 0x1294),
    ("ID_C2ZN_REQ_CT_TEAMSTARTMATCH", 0x12a0),
    ("ID_ZN2C_RES_CT_TEAMSTARTMATCH", 0x12a1),
    ("ID_ZN2C_NTF_CT_TEAMMATCHING", 0x12a2),
    ("ID_ZN2C_NTF_CT_TEAMMATCHRESULT", 0x12a3),
    ("ID_C2ZN_REQ_CT_TEAMSTOPMATCH", 0x12a4),
    ("ID_ZN2C_RES_CT_TEAMSTOPMATCH", 0x12a5),
    ("ID_ZN2C_NTF_CT_TEAMMATCHSTOPPED", 0x12a6),
    ("ID_C2ZN_NTF_CT_FIGHTING", 0x12a7),
    ("ID_ZN2C_NTF_CT_FIGHTING", 0x12a8),
    ("ID_C2ZN_NTF_CT_BREAKFIGHTING", 0x12a9),
    ("ID_ZN2C_NTF_CT_BREAKFIGHTING", 0x12aa),
    ("ID_C2ZN_NTF_CT_FIGHTOVER", 0x12ab),
    ("ID_ZN2C_NTF_CT_FIGHTOVER", 0x12ac),
    ("ID_C2ZN_NTF_CT_DISMISSTEAM", 0x12ad),
    ("ID_ZN2C_NTF_CT_TEAMDISMISSED", 0x12ae),
    ("ID_C2ZN_REQ_GT_INVITEJOINTEAM", 0x1301),
    ("ID_ZN2C_REQ_GT_INVITEJOINTEAM", 0x1302),
    ("ID_C2ZN_RES_GT_INVITEJOINTEAM", 0x1303),
    ("ID_ZN2C_RES_GT_REFUSEJOINTEAM", 0x1304),
    ("ID_ZN2C_NTF_GT_JOINTEAM", 0x1305),
    ("ID_ZN2C_RES_GT_TEAMID", 0x1306),
    ("ID_ZN2C_NTF_GT_JOINTEAMFAIL", 0x1307),
    ("ID_C2ZN_NTF_GT_EXITTEAM", 0x1308),
    ("ID_ZN2C_NTF_GT_EXITTEAM", 0x1309),
    ("ID_C2ZN_REQ_GT_REMOVEMEMBER", 0x130a),
    ("ID_ZN2C_RES_GT_REMOVEMEMBER", 0x130b),
    ("ID_ZN2C_NTF_GT_REMOVEMEMBER", 0x130c),
    ("ID_C2ZN_NTF_GT_READYFIGHT", 0x1310),
    ("ID_ZN2C_NTF_GT_READYFIGHT", 0x1311),
    ("ID_C2ZN_REQ_GT_CANCELREADY", 0x1312),
    ("ID_ZN2C_RES_GT_CANCELREADY", 0x1313),
    ("ID_ZN2C_NTF_GT_CANCELREADY", 0x1314),
    ("ID_C2ZN_NTF_GT_CHANGEMATCHMODE", 0x1315),
    ("ID_ZN2C_NTF_GT_CHANGEMATCHMODE", 0x1316),
    ("ID_C2ZN_REQ_GT_TEAMSTARTMATCH", 0x1320),
    ("ID_ZN2C_RES_GT_TEAMSTARTMATCH", 0x1321),
    ("ID_ZN2C_NTF_GT_TEAMMATCHING", 0x1322),
    ("ID_ZN2C_NTF_GT_TEAMMATCHRESULT", 0x1323),
    ("ID_C2ZN_REQ_GT_TEAMSTOPMATCH", 0x1324),
    ("ID_ZN2C_RES_GT_TEAMSTOPMATCH", 0x1325),
    ("ID_ZN2C_NTF_GT_TEAMMATCHSTOPPED", 0x1326),
    ("ID_C2ZN_NTF_GT_FIGHTING", 0x1330),
    ("ID_ZN2C_NTF_GT_FIGHTING", 0x1331),
    ("ID_C2ZN_NTF_GT_BREAKFIGHTING", 0x1332),
    ("ID_ZN2C_NTF_GT_BREAKFIGHTING", 0x1333),
    ("ID_C2ZN_NTF_GT_FIGHTOVER", 0x1334),
    ("ID_ZN2C_NTF_GT_FIGHTOVER", 0x1335),
    ("ID_C2ZN_NTF_GT_DISMISSTEAM", 0x1340),
    ("ID_ZN2C_NTF_GT_TEAMDISMISSED", 0x1341),
    ("ID_ZN2C_NTF_STARTONLINEMATCH", 0xf107),
];
