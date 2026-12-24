//! PH task messages. TGOnlineTask declares the requests and response delegates.
//! The constants below come from proto_c2zn.tdr and are verified alongside the generated layouts.
#![allow(non_camel_case_types, clippy::all)]

use crate::{FieldSpec, Message, Spec, TdrStruct};
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrDateTime, TdrError, Writer};

fn count_of(n: i64, field: &'static str, cap: usize) -> Result<usize> {
    let n = usize::try_from(n).map_err(|_| TdrError::ArrayTooLong { field, count: 0, cap })?;
    if n > cap {
        return Err(TdrError::ArrayTooLong { field, count: n, cap });
    }
    Ok(n)
}

pub const GOAL_KILL_ENEMY: u16 = 0x1;
pub const GOAL_PLAY_TIME: u16 = 0x3;
pub const GOAL_ONLINE_TIME: u16 = 0x4;
pub const GOAL_MODE_ROUND: u16 = 0x7;
pub const GOAL_MODE_TIMES: u16 = 0x8;
pub const GOAL_CLIENT_FIN: u16 = 0xb;
pub const GOAL_SPEC_KILL: u16 = 0x11;
pub const GOAL_PMTIMES: u16 = 0x15;
pub const GOAL_QT_TIME: u16 = 0x1b;
pub const GOAL_TIMEOUT: u16 = 0x1e;
pub const SUCC: u16 = 0x8600;
pub const FAIL: u16 = 0x600;
pub const NO_MIS: u16 = 0x601;
pub const CANNOT_ACCEPT: u16 = 0x602;
pub const NOT_PRIVILEGE: u16 = 0x603;
pub const NOT_ABANDONABLE: u16 = 0x604;
pub const NOT_FINISH: u16 = 0x605;
pub const TOO_MANY_ACCEPT: u16 = 0x606;
pub const ALREADY_ACCEPT: u16 = 0x607;
pub const SAME_CYC_ACCEPT: u16 = 0x608;
pub const NOT_IN_ACCEPT_TIME: u16 = 0x609;
pub const PRE_NOT_FINISH: u16 = 0x60a;
pub const LEVEL_LIMIT: u16 = 0x60b;
pub const BAR_LIMIT: u16 = 0x60c;
pub const VIP_LIMIT: u16 = 0x60d;
pub const CLAN_LIMIT: u16 = 0x60e;
pub const PROP_LIMIT: u16 = 0x60f;
pub const WAIT_LAST_REQUEST: u16 = 0x611;
pub const TIMER_TOO_EARLY: u16 = 0x612;
pub const LEVEL_EXCEED: u16 = 0x613;
pub const UIN_LIMIT: u16 = 0x614;
pub const PAPER_ID_INVALID: u16 = 0x615;
pub const QUES_COUNT_INVALID: u16 = 0x616;
pub const QUES_INVALID: u16 = 0x617;
pub const QUES_LEN_INVALID: u16 = 0x618;
pub const QUES_MUST_ANS: u16 = 0x619;
pub const QUES_SEL_TOO_MANY: u16 = 0x61a;
pub const QUES_WRONG_ANS: u16 = 0x61b;
pub const MAX_MISSION_ACCEPT_COUNT: u16 = 0x28;
pub const UPDATE_MIS_COMMIT: u16 = 0xb;
pub const FLOW_MISCOMMIT: u8 = 0x9;
pub const STATE_UNDERWAY: u8 = 0x1;
pub const STATE_SUCC: u8 = 0x2;
pub const STATE_FAIL: u8 = 0x3;
pub const STATE_OVER: u8 = 0x4;
pub const STATE_WAIT: u8 = 0x5;
pub const VIEW_NEW: u8 = 0x1;
pub const VIEW_VIEWED: u8 = 0x2;
pub const OP_ADD: i16 = 0x1;
pub const OP_DEL: i16 = 0x2;
pub const OP_MOD: i16 = 0x3;
pub const OP_OSS_DEL: i16 = 0x4;
pub const DESC_EXPIRE: u16 = 0x1;
pub const REWARD_FULL: u16 = 0x0;

pub const MISSION_ENUM_MACROS: &[(&str, i32)] = &[
    ("EMisTargetType_KillEnemy", GOAL_KILL_ENEMY as i32),
    ("EMisTargetType_PlayTime", GOAL_PLAY_TIME as i32),
    ("EMisTargetType_OnlineTime", GOAL_ONLINE_TIME as i32),
    ("EMisTargetType_ModeRound", GOAL_MODE_ROUND as i32),
    ("EMisTargetType_ModeTimes", GOAL_MODE_TIMES as i32),
    ("EMisTargetType_ClientFin", GOAL_CLIENT_FIN as i32),
    ("EMisTargetType_SpecKill", GOAL_SPEC_KILL as i32),
    ("EMisTargetType_PMTimes", GOAL_PMTIMES as i32),
    ("EMisTargetType_QtTime", GOAL_QT_TIME as i32),
    ("EMisTargetType_Timeout", GOAL_TIMEOUT as i32),
    ("MIS_ERR_SUCC", SUCC as i32),
    ("MIS_ERR_FAIL", FAIL as i32),
    ("MIS_ERR_NO_MIS", NO_MIS as i32),
    ("MIS_ERR_CANNOT_ACCEPT", CANNOT_ACCEPT as i32),
    ("MIS_ERR_NOT_PRIVILEGE", NOT_PRIVILEGE as i32),
    ("MIS_ERR_NOT_ABANDONABLE", NOT_ABANDONABLE as i32),
    ("MIS_ERR_NOT_FINISH", NOT_FINISH as i32),
    ("MIS_ERR_TOO_MANY_ACCEPT", TOO_MANY_ACCEPT as i32),
    ("MIS_ERR_ALREADY_ACCEPT", ALREADY_ACCEPT as i32),
    ("MIS_ERR_SAME_CYC_ACCEPT", SAME_CYC_ACCEPT as i32),
    ("MIS_ERR_NOT_IN_ACCEPT_TIME", NOT_IN_ACCEPT_TIME as i32),
    ("MIS_ERR_PRE_NOT_FINISH", PRE_NOT_FINISH as i32),
    ("MIS_ERR_LEVEL_LIMIT", LEVEL_LIMIT as i32),
    ("MIS_ERR_BAR_LIMIT", BAR_LIMIT as i32),
    ("MIS_ERR_VIP_LIMIT", VIP_LIMIT as i32),
    ("MIS_ERR_CLAN_LIMIT", CLAN_LIMIT as i32),
    ("MIS_ERR_PROP_LIMIT", PROP_LIMIT as i32),
    ("MIS_ERR_WAIT_LAST_REQUEST", WAIT_LAST_REQUEST as i32),
    ("MIS_ERR_TIMER_TOO_EARLY", TIMER_TOO_EARLY as i32),
    ("MIS_ERR_LEVEL_EXCEED", LEVEL_EXCEED as i32),
    ("MIS_ERR_UIN_LIMIT", UIN_LIMIT as i32),
    ("MIS_ERR_PAPER_ID_INVALID", PAPER_ID_INVALID as i32),
    ("MIS_ERR_QUES_COUNT_INVALID", QUES_COUNT_INVALID as i32),
    ("MIS_ERR_QUES_INVALID", QUES_INVALID as i32),
    ("MIS_ERR_QUES_LEN_INVALID", QUES_LEN_INVALID as i32),
    ("MIS_ERR_QUES_MUST_ANS", QUES_MUST_ANS as i32),
    ("MIS_ERR_QUES_SEL_TOO_MANY", QUES_SEL_TOO_MANY as i32),
    ("MIS_ERR_QUES_WRONG_ANS", QUES_WRONG_ANS as i32),
    ("MAX_MISSION_ACCEPT_COUNT", MAX_MISSION_ACCEPT_COUNT as i32),
    ("EUpdatePropertyType_MIS_COMMIT", UPDATE_MIS_COMMIT as i32),
    ("EMONEYFLOW_MISCOMMIT", FLOW_MISCOMMIT as i32),
    ("EMissionStat_Underway", STATE_UNDERWAY as i32),
    ("EMissionStat_SUCC", STATE_SUCC as i32),
    ("EMissionStat_FAIL", STATE_FAIL as i32),
    ("EMissionStat_Over", STATE_OVER as i32),
    ("EMissionStat_Wait", STATE_WAIT as i32),
    ("EMissionViewStat_New", VIEW_NEW as i32),
    ("EMissionViewStat_Viewed", VIEW_VIEWED as i32),
    ("EMisOperation_Add", OP_ADD as i32),
    ("EMisOperation_Del", OP_DEL as i32),
    ("EMisOperation_Mod", OP_MOD as i32),
    ("EMisOperation_OssDel", OP_OSS_DEL as i32),
    ("EMisOperDesc_Expire", DESC_EXPIRE as i32),
    ("EMisRewardType_Full", REWARD_FULL as i32),
];

// @generated by gen_tdr_structs.py from PH TGame/TDR/proto_c2zn.tdr. Do not edit by hand.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlayerMisInfo {
    pub uin: u64,
    pub gid: u64,
    pub mis_id: u16,
    pub state: u8,
    pub view_state: u8,
    pub accept_time: TdrDateTime,
    pub target_value: Vec<i32>,
    pub prop_gid_lst: Vec<u64>,
}

impl TdrStruct for PlayerMisInfo {
    const SPEC: Spec = Spec { name: "PlayerMisInfo", native_size: 76, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Gid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "State", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ViewState", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "AcceptTime", type_id: DATETIME, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetValue", type_id: I32, element_size: 4, capacity: 8, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PropGidLst", type_id: U64, element_size: 8, capacity: 2, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u64(self.gid);
        w.u16(self.mis_id);
        w.u8(self.state);
        w.u8(self.view_state);
        w.bytes(&self.accept_time.to_wire());
        let n = 8;
        if self.target_value.len() > 8 { return Err(TdrError::ArrayTooLong { field: "TargetValue", count: self.target_value.len(), cap: 8 }); }
        for i in 0..n { match self.target_value.get(i) { Some(v) => { w.i32(*v); } None => { let v = 0; w.i32(v); } } }
        let n = 2;
        if self.prop_gid_lst.len() > 2 { return Err(TdrError::ArrayTooLong { field: "PropGidLst", count: self.prop_gid_lst.len(), cap: 2 }); }
        for i in 0..n { match self.prop_gid_lst.get(i) { Some(v) => { w.u64(*v); } None => { let v = 0; w.u64(v); } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let gid = r.u64()?;
        let mis_id = r.u16()?;
        let state = r.u8()?;
        let view_state = r.u8()?;
        let accept_time = TdrDateTime::from_wire(r.bytes(8)?.try_into().expect("8 bytes"));
        let n = 8;
        let target_value = (0..n).map(|_| Ok(r.i32()?)).collect::<Result<Vec<_>>>()?;
        let n = 2;
        let prop_gid_lst = (0..n).map(|_| Ok(r.u64()?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { uin, gid, mis_id, state, view_state, accept_time, target_value, prop_gid_lst })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_NtfMisInfo {
    pub operation: i16,
    pub server_time: TdrDateTime,
    pub desc_type: u16,
    pub count: i16,
    pub missions: Vec<PlayerMisInfo>,
}

impl TdrStruct for ZN2C_NtfMisInfo {
    const SPEC: Spec = Spec { name: "ZN2C_NtfMisInfo", native_size: 7614, fields: &[
        FieldSpec { name: "Operation", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ServerTime", type_id: DATETIME, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "DescType", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Count", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Missions", type_id: STRUCT, element_size: 76, capacity: 100, string_capacity: 0, refer: Some("Count"), nested: Some("PlayerMisInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.operation);
        w.bytes(&self.server_time.to_wire());
        w.u16(self.desc_type);
        w.i16(self.count);
        let n = count_of(i64::from(self.count), "Missions", 100)?;
        if self.missions.len() > 100 { return Err(TdrError::ArrayTooLong { field: "Missions", count: self.missions.len(), cap: 100 }); }
        for i in 0..n { match self.missions.get(i) { Some(v) => { v.encode(w)?; } None => { let v = PlayerMisInfo::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let operation = r.i16()?;
        let server_time = TdrDateTime::from_wire(r.bytes(8)?.try_into().expect("8 bytes"));
        let desc_type = r.u16()?;
        let count = r.i16()?;
        let n = r.count("Missions", usize::try_from(i64::from(count)).unwrap_or(usize::MAX), 100)?;
        let missions = (0..n).map(|_| Ok(PlayerMisInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { operation, server_time, desc_type, count, missions })
    }
}

impl Message for ZN2C_NtfMisInfo { const CMD: u16 = 0xd001; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_MISINFO"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqMisProgress {
    pub mis_gid: u64,
}

impl TdrStruct for C2ZN_ReqMisProgress {
    const SPEC: Spec = Spec { name: "C2ZN_ReqMisProgress", native_size: 8, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        Ok(Self { mis_gid })
    }
}

impl Message for C2ZN_ReqMisProgress { const CMD: u16 = 0xd002; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_MISPROGRESS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MisProgressInfo {
    pub gid: u64,
    pub target_value: Vec<i32>,
}

impl TdrStruct for MisProgressInfo {
    const SPEC: Spec = Spec { name: "MisProgressInfo", native_size: 40, fields: &[
        FieldSpec { name: "Gid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetValue", type_id: I32, element_size: 4, capacity: 8, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.gid);
        let n = 8;
        if self.target_value.len() > 8 { return Err(TdrError::ArrayTooLong { field: "TargetValue", count: self.target_value.len(), cap: 8 }); }
        for i in 0..n { match self.target_value.get(i) { Some(v) => { w.i32(*v); } None => { let v = 0; w.i32(v); } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let gid = r.u64()?;
        let n = 8;
        let target_value = (0..n).map(|_| Ok(r.i32()?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { gid, target_value })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResMisProgress {
    pub count: i16,
    pub mis_progress: Vec<MisProgressInfo>,
    pub visible_count: i16,
    pub visible_mis_ids: Vec<u16>,
}

impl TdrStruct for ZN2C_ResMisProgress {
    const SPEC: Spec = Spec { name: "ZN2C_ResMisProgress", native_size: 4484, fields: &[
        FieldSpec { name: "Count", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisProgress", type_id: STRUCT, element_size: 40, capacity: 100, string_capacity: 0, refer: Some("Count"), nested: Some("MisProgressInfo") },
        FieldSpec { name: "VisibleCount", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "VisibleMisIds", type_id: U16, element_size: 2, capacity: 240, string_capacity: 0, refer: Some("VisibleCount"), nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.count);
        let n = count_of(i64::from(self.count), "MisProgress", 100)?;
        if self.mis_progress.len() > 100 { return Err(TdrError::ArrayTooLong { field: "MisProgress", count: self.mis_progress.len(), cap: 100 }); }
        for i in 0..n { match self.mis_progress.get(i) { Some(v) => { v.encode(w)?; } None => { let v = MisProgressInfo::default(); v.encode(w)?; } } }
        w.i16(self.visible_count);
        let n = count_of(i64::from(self.visible_count), "VisibleMisIds", 240)?;
        if self.visible_mis_ids.len() > 240 { return Err(TdrError::ArrayTooLong { field: "VisibleMisIds", count: self.visible_mis_ids.len(), cap: 240 }); }
        for i in 0..n { match self.visible_mis_ids.get(i) { Some(v) => { w.u16(*v); } None => { let v = 0; w.u16(v); } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let count = r.i16()?;
        let n = r.count("MisProgress", usize::try_from(i64::from(count)).unwrap_or(usize::MAX), 100)?;
        let mis_progress = (0..n).map(|_| Ok(MisProgressInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        let visible_count = r.i16()?;
        let n = r.count("VisibleMisIds", usize::try_from(i64::from(visible_count)).unwrap_or(usize::MAX), 240)?;
        let visible_mis_ids = (0..n).map(|_| Ok(r.u16()?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { count, mis_progress, visible_count, visible_mis_ids })
    }
}

impl Message for ZN2C_ResMisProgress { const CMD: u16 = 0xd003; const CMD_MACRO: &'static str = "ID_ZN2C_RES_MISPROGRESS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MisFinishInfo {
    pub uin: u64,
    pub mis_id: u16,
    pub times: u16,
    pub finish_time: TdrDateTime,
}

impl TdrStruct for MisFinishInfo {
    const SPEC: Spec = Spec { name: "MisFinishInfo", native_size: 20, fields: &[
        FieldSpec { name: "Uin", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Times", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "FinishTime", type_id: DATETIME, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        w.u16(self.mis_id);
        w.u16(self.times);
        w.bytes(&self.finish_time.to_wire());
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let mis_id = r.u16()?;
        let times = r.u16()?;
        let finish_time = TdrDateTime::from_wire(r.bytes(8)?.try_into().expect("8 bytes"));
        Ok(Self { uin, mis_id, times, finish_time })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_NtfMisFinishList {
    pub count: i16,
    pub missions: Vec<MisFinishInfo>,
}

impl TdrStruct for ZN2C_NtfMisFinishList {
    const SPEC: Spec = Spec { name: "ZN2C_NtfMisFinishList", native_size: 2002, fields: &[
        FieldSpec { name: "Count", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Missions", type_id: STRUCT, element_size: 20, capacity: 100, string_capacity: 0, refer: Some("Count"), nested: Some("MisFinishInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.count);
        let n = count_of(i64::from(self.count), "Missions", 100)?;
        if self.missions.len() > 100 { return Err(TdrError::ArrayTooLong { field: "Missions", count: self.missions.len(), cap: 100 }); }
        for i in 0..n { match self.missions.get(i) { Some(v) => { v.encode(w)?; } None => { let v = MisFinishInfo::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let count = r.i16()?;
        let n = r.count("Missions", usize::try_from(i64::from(count)).unwrap_or(usize::MAX), 100)?;
        let missions = (0..n).map(|_| Ok(MisFinishInfo::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { count, missions })
    }
}

impl Message for ZN2C_NtfMisFinishList { const CMD: u16 = 0xd004; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_MISFINISHLIST"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqAcceptMis {
    pub mis_id: u16,
}

impl TdrStruct for C2ZN_ReqAcceptMis {
    const SPEC: Spec = Spec { name: "C2ZN_ReqAcceptMis", native_size: 2, fields: &[
        FieldSpec { name: "MisId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.mis_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_id = r.u16()?;
        Ok(Self { mis_id })
    }
}

impl Message for C2ZN_ReqAcceptMis { const CMD: u16 = 0xd005; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_ACCEPTMIS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqAcceptRandomMis {
    pub group_id: u32,
}

impl TdrStruct for C2ZN_ReqAcceptRandomMis {
    const SPEC: Spec = Spec { name: "C2ZN_ReqAcceptRandomMis", native_size: 4, fields: &[
        FieldSpec { name: "GroupId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.group_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let group_id = r.u32()?;
        Ok(Self { group_id })
    }
}

impl Message for C2ZN_ReqAcceptRandomMis { const CMD: u16 = 0xd006; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_ACCEPTRANDOMMIS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResAcceptMis {
    pub result: u16,
    pub mission: PlayerMisInfo,
}

impl TdrStruct for ZN2C_ResAcceptMis {
    const SPEC: Spec = Spec { name: "ZN2C_ResAcceptMis", native_size: 78, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Mission", type_id: STRUCT, element_size: 76, capacity: 1, string_capacity: 0, refer: None, nested: Some("PlayerMisInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        self.mission.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let mission = PlayerMisInfo::decode(r)?;
        Ok(Self { result, mission })
    }
}

impl Message for ZN2C_ResAcceptMis { const CMD: u16 = 0xd007; const CMD_MACRO: &'static str = "ID_ZN2C_RES_ACCEPTMIS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqUpdateMisProgress {
    pub mis_gid: u64,
    pub target_idx: u32,
    pub target_value: i32,
}

impl TdrStruct for C2ZN_ReqUpdateMisProgress {
    const SPEC: Spec = Spec { name: "C2ZN_ReqUpdateMisProgress", native_size: 16, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetIdx", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetValue", type_id: I32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        w.u32(self.target_idx);
        w.i32(self.target_value);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        let target_idx = r.u32()?;
        let target_value = r.i32()?;
        Ok(Self { mis_gid, target_idx, target_value })
    }
}

impl Message for C2ZN_ReqUpdateMisProgress { const CMD: u16 = 0xd008; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_UPDATEMISPROGRESS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResUpdateMisProgress {
    pub result: u16,
    pub target_idx: u32,
    pub mis_progress: MisProgressInfo,
}

impl TdrStruct for ZN2C_ResUpdateMisProgress {
    const SPEC: Spec = Spec { name: "ZN2C_ResUpdateMisProgress", native_size: 46, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetIdx", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisProgress", type_id: STRUCT, element_size: 40, capacity: 1, string_capacity: 0, refer: None, nested: Some("MisProgressInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        w.u32(self.target_idx);
        self.mis_progress.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let target_idx = r.u32()?;
        let mis_progress = MisProgressInfo::decode(r)?;
        Ok(Self { result, target_idx, mis_progress })
    }
}

impl Message for ZN2C_ResUpdateMisProgress { const CMD: u16 = 0xd009; const CMD_MACRO: &'static str = "ID_ZN2C_RES_UPDATEMISPROGRESS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqDropMis {
    pub mis_gid: u64,
}

impl TdrStruct for C2ZN_ReqDropMis {
    const SPEC: Spec = Spec { name: "C2ZN_ReqDropMis", native_size: 8, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        Ok(Self { mis_gid })
    }
}

impl Message for C2ZN_ReqDropMis { const CMD: u16 = 0xd00a; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_DROPMIS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResDropMis {
    pub result: u16,
    pub mis_id: u16,
    pub mis_gid: u64,
}

impl TdrStruct for ZN2C_ResDropMis {
    const SPEC: Spec = Spec { name: "ZN2C_ResDropMis", native_size: 12, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        w.u16(self.mis_id);
        w.u64(self.mis_gid);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let mis_id = r.u16()?;
        let mis_gid = r.u64()?;
        Ok(Self { result, mis_id, mis_gid })
    }
}

impl Message for ZN2C_ResDropMis { const CMD: u16 = 0xd00b; const CMD_MACRO: &'static str = "ID_ZN2C_RES_DROPMIS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqCommitMis {
    pub mis_gid: u64,
    pub award_choosed_id: u32,
}

impl TdrStruct for C2ZN_ReqCommitMis {
    const SPEC: Spec = Spec { name: "C2ZN_ReqCommitMis", native_size: 12, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "AwardChoosedId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        w.u32(self.award_choosed_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        let award_choosed_id = r.u32()?;
        Ok(Self { mis_gid, award_choosed_id })
    }
}

impl Message for C2ZN_ReqCommitMis { const CMD: u16 = 0xd00c; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_COMMITMIS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResCommitMis {
    pub result: u16,
    pub mis_gid: u64,
    pub reward_type: u16,
    pub mission: MisFinishInfo,
}

impl TdrStruct for ZN2C_ResCommitMis {
    const SPEC: Spec = Spec { name: "ZN2C_ResCommitMis", native_size: 32, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "RewardType", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Mission", type_id: STRUCT, element_size: 20, capacity: 1, string_capacity: 0, refer: None, nested: Some("MisFinishInfo") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        w.u64(self.mis_gid);
        w.u16(self.reward_type);
        self.mission.encode(w)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let mis_gid = r.u64()?;
        let reward_type = r.u16()?;
        let mission = MisFinishInfo::decode(r)?;
        Ok(Self { result, mis_gid, reward_type, mission })
    }
}

impl Message for ZN2C_ResCommitMis { const CMD: u16 = 0xd00d; const CMD_MACRO: &'static str = "ID_ZN2C_RES_COMMITMIS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_NtfUpdateViewState {
    pub mis_gid: u64,
    pub mis_id: u16,
    pub view_state: u8,
}

impl TdrStruct for C2ZN_NtfUpdateViewState {
    const SPEC: Spec = Spec { name: "C2ZN_NtfUpdateViewState", native_size: 11, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ViewState", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        w.u16(self.mis_id);
        w.u8(self.view_state);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        let mis_id = r.u16()?;
        let view_state = r.u8()?;
        Ok(Self { mis_gid, mis_id, view_state })
    }
}

impl Message for C2ZN_NtfUpdateViewState { const CMD: u16 = 0xd00e; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_UPDATEVIEWSTATE"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqTimeoutTimer {
    pub mis_gid: u64,
    pub target_idx: u32,
}

impl TdrStruct for C2ZN_ReqTimeoutTimer {
    const SPEC: Spec = Spec { name: "C2ZN_ReqTimeoutTimer", native_size: 12, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetIdx", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        w.u32(self.target_idx);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        let target_idx = r.u32()?;
        Ok(Self { mis_gid, target_idx })
    }
}

impl Message for C2ZN_ReqTimeoutTimer { const CMD: u16 = 0xd00f; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_TIMEOUT_TIMER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResTimeoutTimer {
    pub result: u16,
    pub remain: u32,
    pub mis_gid: u64,
    pub target_idx: u32,
}

impl TdrStruct for ZN2C_ResTimeoutTimer {
    const SPEC: Spec = Spec { name: "ZN2C_ResTimeoutTimer", native_size: 18, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Remain", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetIdx", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        w.u32(self.remain);
        w.u64(self.mis_gid);
        w.u32(self.target_idx);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let remain = r.u32()?;
        let mis_gid = r.u64()?;
        let target_idx = r.u32()?;
        Ok(Self { result, remain, mis_gid, target_idx })
    }
}

impl Message for ZN2C_ResTimeoutTimer { const CMD: u16 = 0xd010; const CMD_MACRO: &'static str = "ID_ZN2C_RES_TIMEOUT_TIMER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqOnlineTimer {
    pub mis_gid: u64,
    pub target_idx: u32,
}

impl TdrStruct for C2ZN_ReqOnlineTimer {
    const SPEC: Spec = Spec { name: "C2ZN_ReqOnlineTimer", native_size: 12, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetIdx", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        w.u32(self.target_idx);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        let target_idx = r.u32()?;
        Ok(Self { mis_gid, target_idx })
    }
}

impl Message for C2ZN_ReqOnlineTimer { const CMD: u16 = 0xd011; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_ONLINE_TIMER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResOnlineTimer {
    pub result: u16,
    pub remain: u32,
    pub mis_gid: u64,
    pub target_idx: u32,
}

impl TdrStruct for ZN2C_ResOnlineTimer {
    const SPEC: Spec = Spec { name: "ZN2C_ResOnlineTimer", native_size: 18, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Remain", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetIdx", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        w.u32(self.remain);
        w.u64(self.mis_gid);
        w.u32(self.target_idx);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let remain = r.u32()?;
        let mis_gid = r.u64()?;
        let target_idx = r.u32()?;
        Ok(Self { result, remain, mis_gid, target_idx })
    }
}

impl Message for ZN2C_ResOnlineTimer { const CMD: u16 = 0xd012; const CMD_MACRO: &'static str = "ID_ZN2C_RES_ONLINE_TIMER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MisPreRandom {
    pub group_id: u32,
    pub mis_id: u16,
}

impl TdrStruct for MisPreRandom {
    const SPEC: Spec = Spec { name: "MisPreRandom", native_size: 6, fields: &[
        FieldSpec { name: "GroupId", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.group_id);
        w.u16(self.mis_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let group_id = r.u32()?;
        let mis_id = r.u16()?;
        Ok(Self { group_id, mis_id })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_NtfPreRandomMis {
    pub count: i16,
    pub pre_random_mis: Vec<MisPreRandom>,
}

impl TdrStruct for ZN2C_NtfPreRandomMis {
    const SPEC: Spec = Spec { name: "ZN2C_NtfPreRandomMis", native_size: 1442, fields: &[
        FieldSpec { name: "Count", type_id: I16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PreRandomMis", type_id: STRUCT, element_size: 6, capacity: 240, string_capacity: 0, refer: Some("Count"), nested: Some("MisPreRandom") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i16(self.count);
        let n = count_of(i64::from(self.count), "PreRandomMis", 240)?;
        if self.pre_random_mis.len() > 240 { return Err(TdrError::ArrayTooLong { field: "PreRandomMis", count: self.pre_random_mis.len(), cap: 240 }); }
        for i in 0..n { match self.pre_random_mis.get(i) { Some(v) => { v.encode(w)?; } None => { let v = MisPreRandom::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let count = r.i16()?;
        let n = r.count("PreRandomMis", usize::try_from(i64::from(count)).unwrap_or(usize::MAX), 240)?;
        let pre_random_mis = (0..n).map(|_| Ok(MisPreRandom::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { count, pre_random_mis })
    }
}

impl Message for ZN2C_NtfPreRandomMis { const CMD: u16 = 0xd013; const CMD_MACRO: &'static str = "ID_ZN2C_NTF_PRERANDOMMIS"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuesResult {
    pub ques_id: u16,
    pub group_id: u16,
    pub choose_count: u8,
    pub choose_ids: Vec<u8>,
    pub answer: String,
}

impl TdrStruct for QuesResult {
    const SPEC: Spec = Spec { name: "QuesResult", native_size: 16, fields: &[
        FieldSpec { name: "QuesId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "GroupId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ChooseCount", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "ChooseIds", type_id: U8, element_size: 1, capacity: 10, string_capacity: 0, refer: Some("ChooseCount"), nested: None },
        FieldSpec { name: "Answer", type_id: STRING, element_size: 1, capacity: 1, string_capacity: 256, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.ques_id);
        w.u16(self.group_id);
        w.u8(self.choose_count);
        let n = count_of(i64::from(self.choose_count), "ChooseIds", 10)?;
        if self.choose_ids.len() > 10 { return Err(TdrError::ArrayTooLong { field: "ChooseIds", count: self.choose_ids.len(), cap: 10 }); }
        for i in 0..n { match self.choose_ids.get(i) { Some(v) => { w.u8(*v); } None => { let v = 0; w.u8(v); } } }
        w.string(&self.answer, 256)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let ques_id = r.u16()?;
        let group_id = r.u16()?;
        let choose_count = r.u8()?;
        let n = r.count("ChooseIds", usize::try_from(i64::from(choose_count)).unwrap_or(usize::MAX), 10)?;
        let choose_ids = (0..n).map(|_| Ok(r.u8()?)).collect::<Result<Vec<_>>>()?;
        let answer = r.string(256)?;
        Ok(Self { ques_id, group_id, choose_count, choose_ids, answer })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqQuesResult {
    pub mis_gid: u64,
    pub paper_id: u16,
    pub ques_count: u8,
    pub ques: Vec<QuesResult>,
}

impl TdrStruct for C2ZN_ReqQuesResult {
    const SPEC: Spec = Spec { name: "C2ZN_ReqQuesResult", native_size: 1035, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PaperId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "QuesCount", type_id: U8, element_size: 1, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Ques", type_id: STRUCT, element_size: 271, capacity: 64, string_capacity: 0, refer: Some("QuesCount"), nested: Some("QuesResult") },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        w.u16(self.paper_id);
        w.u8(self.ques_count);
        let n = count_of(i64::from(self.ques_count), "Ques", 64)?;
        if self.ques.len() > 64 { return Err(TdrError::ArrayTooLong { field: "Ques", count: self.ques.len(), cap: 64 }); }
        for i in 0..n { match self.ques.get(i) { Some(v) => { v.encode(w)?; } None => { let v = QuesResult::default(); v.encode(w)?; } } }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        let paper_id = r.u16()?;
        let ques_count = r.u8()?;
        let n = r.count("Ques", usize::try_from(i64::from(ques_count)).unwrap_or(usize::MAX), 64)?;
        let ques = (0..n).map(|_| Ok(QuesResult::decode(r)?)).collect::<Result<Vec<_>>>()?;
        Ok(Self { mis_gid, paper_id, ques_count, ques })
    }
}

impl Message for C2ZN_ReqQuesResult { const CMD: u16 = 0xd014; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_QUES_RESULT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResQuesResult {
    pub result: u16,
    pub paper_id: u16,
    pub ques_id: u16,
    pub group_id: u16,
}

impl TdrStruct for ZN2C_ResQuesResult {
    const SPEC: Spec = Spec { name: "ZN2C_ResQuesResult", native_size: 8, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "PaperId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "QuesId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "GroupId", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        w.u16(self.paper_id);
        w.u16(self.ques_id);
        w.u16(self.group_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let paper_id = r.u16()?;
        let ques_id = r.u16()?;
        let group_id = r.u16()?;
        Ok(Self { result, paper_id, ques_id, group_id })
    }
}

impl Message for ZN2C_ResQuesResult { const CMD: u16 = 0xd015; const CMD_MACRO: &'static str = "ID_ZN2C_RES_QUES_RESULT"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_NtfQtEnterRoom {
    pub room_id: u64,
}

impl TdrStruct for C2ZN_NtfQtEnterRoom {
    const SPEC: Spec = Spec { name: "C2ZN_NtfQtEnterRoom", native_size: 8, fields: &[
        FieldSpec { name: "RoomId", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.room_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let room_id = r.u64()?;
        Ok(Self { room_id })
    }
}

impl Message for C2ZN_NtfQtEnterRoom { const CMD: u16 = 0xd016; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_QT_ENTERROOM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_NtfQtLeaveRoom {
    pub room_id: u64,
}

impl TdrStruct for C2ZN_NtfQtLeaveRoom {
    const SPEC: Spec = Spec { name: "C2ZN_NtfQtLeaveRoom", native_size: 8, fields: &[
        FieldSpec { name: "RoomId", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.room_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let room_id = r.u64()?;
        Ok(Self { room_id })
    }
}

impl Message for C2ZN_NtfQtLeaveRoom { const CMD: u16 = 0xd017; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_QT_LEAVEROOM"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_ReqQtTimer {
    pub mis_gid: u64,
    pub target_idx: u32,
}

impl TdrStruct for C2ZN_ReqQtTimer {
    const SPEC: Spec = Spec { name: "C2ZN_ReqQtTimer", native_size: 12, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetIdx", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        w.u32(self.target_idx);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        let target_idx = r.u32()?;
        Ok(Self { mis_gid, target_idx })
    }
}

impl Message for C2ZN_ReqQtTimer { const CMD: u16 = 0xd018; const CMD_MACRO: &'static str = "ID_C2ZN_REQ_QT_TIMER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZN2C_ResQtTimer {
    pub result: u16,
    pub remain: u32,
    pub mis_gid: u64,
    pub target_idx: u32,
}

impl TdrStruct for ZN2C_ResQtTimer {
    const SPEC: Spec = Spec { name: "ZN2C_ResQtTimer", native_size: 18, fields: &[
        FieldSpec { name: "Result", type_id: U16, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "Remain", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetIdx", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        w.u32(self.remain);
        w.u64(self.mis_gid);
        w.u32(self.target_idx);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let remain = r.u32()?;
        let mis_gid = r.u64()?;
        let target_idx = r.u32()?;
        Ok(Self { result, remain, mis_gid, target_idx })
    }
}

impl Message for ZN2C_ResQtTimer { const CMD: u16 = 0xd019; const CMD_MACRO: &'static str = "ID_ZN2C_RES_QT_TIMER"; }

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct C2ZN_NtfClientFinMis {
    pub mis_gid: u64,
    pub target_idx: u32,
}

impl TdrStruct for C2ZN_NtfClientFinMis {
    const SPEC: Spec = Spec { name: "C2ZN_NtfClientFinMis", native_size: 12, fields: &[
        FieldSpec { name: "MisGid", type_id: U64, element_size: 8, capacity: 1, string_capacity: 0, refer: None, nested: None },
        FieldSpec { name: "TargetIdx", type_id: U32, element_size: 4, capacity: 1, string_capacity: 0, refer: None, nested: None },
    ] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.mis_gid);
        w.u32(self.target_idx);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mis_gid = r.u64()?;
        let target_idx = r.u32()?;
        Ok(Self { mis_gid, target_idx })
    }
}

impl Message for C2ZN_NtfClientFinMis { const CMD: u16 = 0xd020; const CMD_MACRO: &'static str = "ID_C2ZN_NTF_CLIENTFINMIS"; }

pub const MISSION_SPECS: &[Spec] = &[
    PlayerMisInfo::SPEC,
    ZN2C_NtfMisInfo::SPEC,
    C2ZN_ReqMisProgress::SPEC,
    MisProgressInfo::SPEC,
    ZN2C_ResMisProgress::SPEC,
    MisFinishInfo::SPEC,
    ZN2C_NtfMisFinishList::SPEC,
    C2ZN_ReqAcceptMis::SPEC,
    C2ZN_ReqAcceptRandomMis::SPEC,
    ZN2C_ResAcceptMis::SPEC,
    C2ZN_ReqUpdateMisProgress::SPEC,
    ZN2C_ResUpdateMisProgress::SPEC,
    C2ZN_ReqDropMis::SPEC,
    ZN2C_ResDropMis::SPEC,
    C2ZN_ReqCommitMis::SPEC,
    ZN2C_ResCommitMis::SPEC,
    C2ZN_NtfUpdateViewState::SPEC,
    C2ZN_ReqTimeoutTimer::SPEC,
    ZN2C_ResTimeoutTimer::SPEC,
    C2ZN_ReqOnlineTimer::SPEC,
    ZN2C_ResOnlineTimer::SPEC,
    MisPreRandom::SPEC,
    ZN2C_NtfPreRandomMis::SPEC,
    QuesResult::SPEC,
    C2ZN_ReqQuesResult::SPEC,
    ZN2C_ResQuesResult::SPEC,
    C2ZN_NtfQtEnterRoom::SPEC,
    C2ZN_NtfQtLeaveRoom::SPEC,
    C2ZN_ReqQtTimer::SPEC,
    ZN2C_ResQtTimer::SPEC,
    C2ZN_NtfClientFinMis::SPEC,
];

pub const MISSION_MACROS: &[(&str, i32)] = &[
    ("ID_ZN2C_NTF_MISINFO", 0xd001),
    ("ID_C2ZN_REQ_MISPROGRESS", 0xd002),
    ("ID_ZN2C_RES_MISPROGRESS", 0xd003),
    ("ID_ZN2C_NTF_MISFINISHLIST", 0xd004),
    ("ID_C2ZN_REQ_ACCEPTMIS", 0xd005),
    ("ID_C2ZN_REQ_ACCEPTRANDOMMIS", 0xd006),
    ("ID_ZN2C_RES_ACCEPTMIS", 0xd007),
    ("ID_C2ZN_REQ_UPDATEMISPROGRESS", 0xd008),
    ("ID_ZN2C_RES_UPDATEMISPROGRESS", 0xd009),
    ("ID_C2ZN_REQ_DROPMIS", 0xd00a),
    ("ID_ZN2C_RES_DROPMIS", 0xd00b),
    ("ID_C2ZN_REQ_COMMITMIS", 0xd00c),
    ("ID_ZN2C_RES_COMMITMIS", 0xd00d),
    ("ID_C2ZN_NTF_UPDATEVIEWSTATE", 0xd00e),
    ("ID_C2ZN_REQ_TIMEOUT_TIMER", 0xd00f),
    ("ID_ZN2C_RES_TIMEOUT_TIMER", 0xd010),
    ("ID_C2ZN_REQ_ONLINE_TIMER", 0xd011),
    ("ID_ZN2C_RES_ONLINE_TIMER", 0xd012),
    ("ID_ZN2C_NTF_PRERANDOMMIS", 0xd013),
    ("ID_C2ZN_REQ_QUES_RESULT", 0xd014),
    ("ID_ZN2C_RES_QUES_RESULT", 0xd015),
    ("ID_C2ZN_NTF_QT_ENTERROOM", 0xd016),
    ("ID_C2ZN_NTF_QT_LEAVEROOM", 0xd017),
    ("ID_C2ZN_REQ_QT_TIMER", 0xd018),
    ("ID_ZN2C_RES_QT_TIMER", 0xd019),
    ("ID_C2ZN_NTF_CLIENTFINMIS", 0xd020),
];
