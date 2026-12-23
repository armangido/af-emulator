//! Zone login and lobby messages (`proto_c2zn.tdr`).
//!
//! Layouts are copied from the compiled metalib and checked by [`crate::verify`]. Where the
//! Python server's bytes differ from the metalib, the metalib wins and the difference is noted.

use crate::{FieldSpec, Message, Spec, TdrStruct, arr, f, fixed, nest, s};
use crate::messages::PropInfo;
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrDateTime, TdrError, Writer};

pub mod cmd {
    pub const REQ_LOGIN: u16 = 0xA000;
    pub const RES_LOGIN: u16 = 0xA001;
    pub const REQ_CREATEACCOUNT: u16 = 0xA002;
    pub const RES_CREATEACCOUNT: u16 = 0xA003;
    pub const REQ_HEARTBEAT: u16 = 0xA004;
    pub const NTF_PLAYERINFO: u16 = 0xA005;
    pub const REQ_ZONECHANNEL_LIST: u16 = 0xA132;
    pub const RES_ZONECHANNEL_LIST: u16 = 0xA133;
    pub const REQ_CHECK_NICKNAME: u16 = 0xA144;
    pub const RES_CHECK_NICKNAME: u16 = 0xA145;
    pub const REQ_CHANGE_ROLE: u16 = 0xA146;
    pub const RES_CHANGE_ROLE: u16 = 0xA147;
    pub const REQ_MAINCHNLLIST: u16 = 0xA355;
    pub const RES_MAINCHNLLIST: u16 = 0xA356;
    pub const REQ_DETAILEDMAINCHNLLIST: u16 = 0xA357;
    pub const RES_DETAILEDMAINCHNLLIST: u16 = 0xA358;
    pub const REQ_CURRONLINETIME: u16 = 0xC111;
    pub const RES_CURRONLINETIME: u16 = 0xC112;
    pub const REQ_DAILYNOTICERSC: u16 = 0xC119;
    pub const RES_DAILYNOTICERSC: u16 = 0xC11A;
    pub const REQ_PLMATCHSEASONTIME: u16 = 0xF124;
    pub const RES_PLMATCHSEASONTIME: u16 = 0xF125;
    pub const REQ_CLMATCHSEASONTIME: u16 = 0xF126;
    pub const RES_CLMATCHSEASONTIME: u16 = 0xF127;
    /// Client-version notice the client sends once it has accepted A001.
    pub const NTF_ANTIBOTCLIVER: u16 = 0xFF05;
    pub const RES_HEARTBEAT: u16 = 0xFF10;
    pub const NTF_ZONE_LOGIN_REFUSE: u16 = 0xFF12;
    pub const NTF_ZONE_HINTS: u16 = 0xFF13;
}

pub mod login_err {
    pub const BADNICKNAME: u16 = 0x0101;
    pub const SERVERBUSY: u16 = 0x0102;
    pub const NICKNAMEEXIST: u16 = 0x0103;
    pub const NOACCOUNTEXIST: u16 = 0x0104;
    pub const LOGIN_NORMAL: u16 = 0x01A0;
    pub const LOGIN_NEWACCOUNT: u16 = 0x01A7;
    /// Not a metalib macro. The Python server found (v19/v20, by tracing the client's
    /// `TGameAction_Login` error-code routing) that A001 with 0x0401 opens the stock
    /// create-character screen for an account without a nickname.
    pub const LIVE_FIRST_NICKNAME: u16 = 0x0401;
}

pub const LOGIN_MACROS: &[(&str, i32)] = &[
    ("ID_C2ZN_REQ_LOGIN", cmd::REQ_LOGIN as i32),
    ("ID_ZN2C_RES_LOGIN", cmd::RES_LOGIN as i32),
    ("ID_C2ZN_REQ_CREATEACCOUNT", cmd::REQ_CREATEACCOUNT as i32),
    ("ID_ZN2C_RES_CREATEACCOUNT", cmd::RES_CREATEACCOUNT as i32),
    ("ID_C2ZN_REQ_HEARTBEAT", cmd::REQ_HEARTBEAT as i32),
    ("ID_ZN2C_NTF_PLAYERINFO", cmd::NTF_PLAYERINFO as i32),
    ("ID_C2ZN_REQ_ZONECHANNEL_LIST", cmd::REQ_ZONECHANNEL_LIST as i32),
    ("ID_ZN2C_RES_ZONECHANNEL_LIST", cmd::RES_ZONECHANNEL_LIST as i32),
    ("ID_C2ZN_REQ_CHECK_NICKNAME", cmd::REQ_CHECK_NICKNAME as i32),
    ("ID_ZN2C_RES_CHECK_NICKNAME", cmd::RES_CHECK_NICKNAME as i32),
    ("ID_C2ZN_REQ_CHANGE_ROLE", cmd::REQ_CHANGE_ROLE as i32),
    ("ID_ZN2C_RES_CHANGE_ROLE", cmd::RES_CHANGE_ROLE as i32),
    ("ID_C2ZN_REQ_MAINCHNLLIST", cmd::REQ_MAINCHNLLIST as i32),
    ("ID_ZN2C_RES_MAINCHNLLIST", cmd::RES_MAINCHNLLIST as i32),
    ("ID_C2ZN_REQ_DETAILEDMAINCHNLLIST", cmd::REQ_DETAILEDMAINCHNLLIST as i32),
    ("ID_ZN2C_RES_DETAILEDMAINCHNLLIST", cmd::RES_DETAILEDMAINCHNLLIST as i32),
    ("ID_C2ZN_REQ_CURRONLINETIME", cmd::REQ_CURRONLINETIME as i32),
    ("ID_ZN2C_RES_CURRONLINETIME", cmd::RES_CURRONLINETIME as i32),
    ("ID_C2ZN_REQ_DAILYNOTICERSC", cmd::REQ_DAILYNOTICERSC as i32),
    ("ID_ZN2C_RES_DAILYNOTICERSC", cmd::RES_DAILYNOTICERSC as i32),
    ("ID_C2ZN_REQ_PLMATCHSEASONTIME", cmd::REQ_PLMATCHSEASONTIME as i32),
    ("ID_ZN2C_RES_PLMATCHSEASONTIME", cmd::RES_PLMATCHSEASONTIME as i32),
    ("ID_C2ZN_REQ_CLMATCHSEASONTIME", cmd::REQ_CLMATCHSEASONTIME as i32),
    ("ID_ZN2C_RES_CLMATCHSEASONTIME", cmd::RES_CLMATCHSEASONTIME as i32),
    ("ID_C2ZN_NTF_ANTIBOTCLIVER", cmd::NTF_ANTIBOTCLIVER as i32),
    ("ID_ZN2C_RES_HEARTBEAT", cmd::RES_HEARTBEAT as i32),
    ("ID_ZN2C_NTF_ZONE_LOGIN_REFUSE", cmd::NTF_ZONE_LOGIN_REFUSE as i32),
    ("ID_ZN2C_NTF_ZONE_HINTS", cmd::NTF_ZONE_HINTS as i32),
    ("ZONE_FAIL_BADNICKNAME", login_err::BADNICKNAME as i32),
    ("ZONE_FAIL_SERVERBUSY", login_err::SERVERBUSY as i32),
    ("ZONE_FAIL_NICKNAMEEXIST", login_err::NICKNAMEEXIST as i32),
    ("ZONE_FAIL_NOACCOUNTEXIST", login_err::NOACCOUNTEXIST as i32),
    ("ZONE_LOGIN_NORMAL", login_err::LOGIN_NORMAL as i32),
    ("ZONE_LOGIN_NEWACCOUNT", login_err::LOGIN_NEWACCOUNT as i32),
];

macro_rules! message {
    ($t:ty, $id:expr, $macro:literal) => {
        impl Message for $t {
            const CMD: u16 = $id;
            const CMD_MACRO: &'static str = $macro;
        }
    };
}

/// Structs whose whole body is a single scalar.
macro_rules! scalar_struct {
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

// ---------------------------------------------------------------- A000 / A001

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReqLogin {
    /// `(uint)-1` asks the server to pick a sub-channel.
    pub sub_channel_id: u32,
    pub preference_crc: u32,
    pub system_setting_crc: u32,
}

impl TdrStruct for ReqLogin {
    const SPEC: Spec = Spec {
        name: "C2ZN_ReqLogin",
        native_size: 12,
        fields: &[f("SubChannelId", U32, 4), f("PreferenceCrcValue", U32, 4), f("SystemSettingCrcValue", U32, 4)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.sub_channel_id).u32(self.preference_crc).u32(self.system_setting_crc);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { sub_channel_id: r.u32()?, preference_crc: r.u32()?, system_setting_crc: r.u32()? })
    }
}
message!(ReqLogin, cmd::REQ_LOGIN, "ID_C2ZN_REQ_LOGIN");

pub const MAX_FREE_PROPS: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResLogin {
    pub result: u16,
    pub main_channel_id: u32,
    pub sub_channel_id: u32,
    pub server_time: u64,
    /// PH AP.
    pub tgame_point: i32,
    /// GP.
    pub gold_point: i32,
    pub free_props: Vec<PropInfo>,
}

impl TdrStruct for ResLogin {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResLogin",
        native_size: 17948,
        fields: &[
            f("Result", U16, 2),
            f("MainChannelId", U32, 4),
            f("SubChannelId", U32, 4),
            f("ServerTime", U64, 8),
            f("TGamePoint", I32, 4),
            f("GoldPoint", I32, 4),
            f("FreePropCount", I16, 2),
            arr("FreeProps", STRUCT, 70, 256, "FreePropCount", Some("PropInfo")),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        if self.free_props.len() > MAX_FREE_PROPS {
            return Err(TdrError::ArrayTooLong { field: "FreeProps", count: self.free_props.len(), cap: MAX_FREE_PROPS });
        }
        w.u16(self.result).u32(self.main_channel_id).u32(self.sub_channel_id).u64(self.server_time);
        w.i32(self.tgame_point).i32(self.gold_point).i16(self.free_props.len() as i16);
        for p in &self.free_props {
            p.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let (result, main_channel_id, sub_channel_id, server_time) = (r.u16()?, r.u32()?, r.u32()?, r.u64()?);
        let (tgame_point, gold_point) = (r.i32()?, r.i32()?);
        let n = r.i16()?;
        let n = r.count("FreeProps", usize::try_from(n).unwrap_or(usize::MAX), MAX_FREE_PROPS)?;
        let free_props = (0..n).map(|_| PropInfo::decode(r)).collect::<Result<_>>()?;
        Ok(Self { result, main_channel_id, sub_channel_id, server_time, tgame_point, gold_point, free_props })
    }
}
message!(ResLogin, cmd::RES_LOGIN, "ID_ZN2C_RES_LOGIN");

// ---------------------------------------------------------------- A002 / A003, A144 / A145

pub const NICKNAME_CAP: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReqCreateAccount {
    pub nickname: String,
}

impl TdrStruct for ReqCreateAccount {
    const SPEC: Spec = Spec { name: "C2ZN_ReqCreateAccount", native_size: 1, fields: &[s("Nickname", 32)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.string(&self.nickname, NICKNAME_CAP)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { nickname: r.string(NICKNAME_CAP)? })
    }
}
message!(ReqCreateAccount, cmd::REQ_CREATEACCOUNT, "ID_C2ZN_REQ_CREATEACCOUNT");

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReqCheckNickname {
    pub nickname: String,
}

impl TdrStruct for ReqCheckNickname {
    const SPEC: Spec = Spec { name: "C2ZN_ReqCheckNickname", native_size: 1, fields: &[s("Nickname", 32)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.string(&self.nickname, NICKNAME_CAP)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { nickname: r.string(NICKNAME_CAP)? })
    }
}
message!(ReqCheckNickname, cmd::REQ_CHECK_NICKNAME, "ID_C2ZN_REQ_CHECK_NICKNAME");

scalar_struct!(ResCreateAccount, "ZN2C_ResCreateAccount", "Result", u16, U16, 2, u16, u16);
message!(ResCreateAccount, cmd::RES_CREATEACCOUNT, "ID_ZN2C_RES_CREATEACCOUNT");
scalar_struct!(ResCheckNickname, "ZN2C_ResCheckNickname", "Result", u16, U16, 2, u16, u16);
message!(ResCheckNickname, cmd::RES_CHECK_NICKNAME, "ID_ZN2C_RES_CHECK_NICKNAME");

// ---------------------------------------------------------------- A146 / A147

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReqChangeRole {
    pub regular_role_index: u16,
    pub rebel_role_index: u16,
}

impl TdrStruct for ReqChangeRole {
    const SPEC: Spec =
        Spec { name: "C2ZN_ReqChangeRole", native_size: 4, fields: &[f("RegularRoleIndex", U16, 2), f("RebelRoleIndex", U16, 2)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.regular_role_index).u16(self.rebel_role_index);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { regular_role_index: r.u16()?, rebel_role_index: r.u16()? })
    }
}
message!(ReqChangeRole, cmd::REQ_CHANGE_ROLE, "ID_C2ZN_REQ_CHANGE_ROLE");

scalar_struct!(ResChangeRole, "ZN2C_ResChangeRole", "Result", u16, U16, 2, u16, u16);
message!(ResChangeRole, cmd::RES_CHANGE_ROLE, "ID_ZN2C_RES_CHANGE_ROLE");

// ---------------------------------------------------------------- heartbeat, hints, notices

scalar_struct!(ReqHeartbeat, "C2ZN_ReqHeartbeat", "Padding", u8, U8, 1, u8, u8);
message!(ReqHeartbeat, cmd::REQ_HEARTBEAT, "ID_C2ZN_REQ_HEARTBEAT");
scalar_struct!(ResHeartbeat, "ZN2C_ResHeartbeat", "Padding", u8, U8, 1, u8, u8);
message!(ResHeartbeat, cmd::RES_HEARTBEAT, "ID_ZN2C_RES_HEARTBEAT");
scalar_struct!(NtfZoneHints, "ZN2C_NtfZoneHints", "hint", u16, U16, 2, u16, u16);
message!(NtfZoneHints, cmd::NTF_ZONE_HINTS, "ID_ZN2C_NTF_ZONE_HINTS");
scalar_struct!(NtfAntibotCliVer, "C2ZN_NtfAntibotCliVer", "CliVer", u32, U32, 4, u32, u32);
message!(NtfAntibotCliVer, cmd::NTF_ANTIBOTCLIVER, "ID_C2ZN_NTF_ANTIBOTCLIVER");
scalar_struct!(NtfZoneLoginRefuse, "ZN2C_NtfZoneLoginRefuse", "Reason", i32, I32, 4, i32, i32);
message!(NtfZoneLoginRefuse, cmd::NTF_ZONE_LOGIN_REFUSE, "ID_ZN2C_NTF_ZONE_LOGIN_REFUSE");
scalar_struct!(ResCurrOnlineTime, "ZN2C_ResCurrOnlineTime", "CurrOnlineTime", u32, U32, 4, u32, u32);
message!(ResCurrOnlineTime, cmd::RES_CURRONLINETIME, "ID_ZN2C_RES_CURRONLINETIME");

/// `ZN2C_ResDailyNoticeRSC { i32 Count; Activity Stages[Count] }` — we send no stages. The
/// Python server answered 0xC119 as "current online time" with one u32 0, which happens to be
/// the same four bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResDailyNoticeRsc;

impl TdrStruct for ResDailyNoticeRsc {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResDailyNoticeRSC",
        native_size: 1294,
        fields: &[f("Count", I32, 4), arr("Stages", STRUCT, 3260, 5, "Count", Some("Activity"))],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(0);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = r.i32()?;
        if n != 0 {
            return Err(TdrError::Invalid { field: "Count", detail: "daily-notice stages are not modelled".into() });
        }
        Ok(Self)
    }
}
message!(ResDailyNoticeRsc, cmd::RES_DAILYNOTICERSC, "ID_ZN2C_RES_DAILYNOTICERSC");

/// `ZN2C_ResPLMatchSeasonTime` / `ZN2C_ResCLMatchSeasonTime`: six i32 dates/times, no Result.
/// (The Python server sent a u16 Result first, shifting every field by two bytes.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeasonTime {
    pub start_date: i32,
    pub end_date: i32,
    pub start_time: i32,
    pub end_time: i32,
    pub next_start_date: i32,
    pub next_end_date: i32,
}

const SEASON_FIELDS: &[FieldSpec] = &[
    f("StartDate", I32, 4),
    f("EndDate", I32, 4),
    f("StartTime", I32, 4),
    f("EndTime", I32, 4),
    f("NextSeasonStartDate", I32, 4),
    f("NextSeasonEndDate", I32, 4),
];

macro_rules! season {
    ($t:ident, $name:literal, $id:expr, $macro:literal) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub struct $t(pub SeasonTime);
        impl TdrStruct for $t {
            const SPEC: Spec = Spec { name: $name, native_size: 24, fields: SEASON_FIELDS };
            fn encode(&self, w: &mut Writer) -> Result<()> {
                let s = self.0;
                w.i32(s.start_date).i32(s.end_date).i32(s.start_time).i32(s.end_time).i32(s.next_start_date).i32(s.next_end_date);
                Ok(())
            }
            fn decode(r: &mut Reader<'_>) -> Result<Self> {
                Ok(Self(SeasonTime {
                    start_date: r.i32()?,
                    end_date: r.i32()?,
                    start_time: r.i32()?,
                    end_time: r.i32()?,
                    next_start_date: r.i32()?,
                    next_end_date: r.i32()?,
                }))
            }
        }
        message!($t, $id, $macro);
    };
}

season!(ResPlMatchSeasonTime, "ZN2C_ResPLMatchSeasonTime", cmd::RES_PLMATCHSEASONTIME, "ID_ZN2C_RES_PLMATCHSEASONTIME");
season!(ResClMatchSeasonTime, "ZN2C_ResCLMatchSeasonTime", cmd::RES_CLMATCHSEASONTIME, "ID_ZN2C_RES_CLMATCHSEASONTIME");

// ---------------------------------------------------------------- channels

/// Host address as the client wants it in TDR `ip` fields: TGame copies the decoded
/// little-endian dword straight into `sin_addr`, so 127.0.0.1 goes on the wire as 0x0100007F
/// (live-verified by the Python server for A356, A133 and GEO zone lists).
pub fn wire_ip(addr: std::net::Ipv4Addr) -> u32 {
    u32::from_le_bytes(addr.octets())
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MainChnlInfo {
    pub id: u16,
    pub kind: u16,
    pub name: String,
    pub capacity: u32,
    pub players: u32,
    pub dsa_ips: [u32; 3],
}

impl TdrStruct for MainChnlInfo {
    const SPEC: Spec = Spec {
        name: "MainChnlInfo",
        native_size: 25,
        fields: &[
            f("MainChnlId", U16, 2),
            f("MainChnlType", U16, 2),
            s("MainChnlName", 32),
            f("PlayerCapacity", U32, 4),
            f("PlayerNum", U32, 4),
            fixed("DsaIPs", IP, 4, 3),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.id).u16(self.kind).string(&self.name, 32)?.u32(self.capacity).u32(self.players);
        for ip in self.dsa_ips {
            w.u32(ip);
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            id: r.u16()?,
            kind: r.u16()?,
            name: r.string(32)?,
            capacity: r.u32()?,
            players: r.u32()?,
            dsa_ips: [r.u32()?, r.u32()?, r.u32()?],
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResMainChnlList {
    pub result: u16,
    pub channels: Vec<MainChnlInfo>,
}

impl TdrStruct for ResMainChnlList {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResMainChnlList",
        native_size: 2504,
        fields: &[f("Result", U16, 2), f("MainChnlCount", I16, 2), arr("MainChnlArray", STRUCT, 56, 100, "MainChnlCount", Some("MainChnlInfo"))],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        if self.channels.len() > 100 {
            return Err(TdrError::ArrayTooLong { field: "MainChnlArray", count: self.channels.len(), cap: 100 });
        }
        w.u16(self.result).i16(self.channels.len() as i16);
        for c in &self.channels {
            c.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let n = r.i16()?;
        let n = r.count("MainChnlArray", usize::try_from(n).unwrap_or(usize::MAX), 100)?;
        Ok(Self { result, channels: (0..n).map(|_| MainChnlInfo::decode(r)).collect::<Result<_>>()? })
    }
}
message!(ResMainChnlList, cmd::RES_MAINCHNLLIST, "ID_ZN2C_RES_MAINCHNLLIST");

/// `ZN2C_ResDetailedMainChnlList`; we answer with no rows. (The Python server sent a Result
/// and an empty TDR string here, which the client reads as Result + count 0 + 3 spare bytes.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResDetailedMainChnlList {
    pub result: u16,
}

impl TdrStruct for ResDetailedMainChnlList {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResDetailedMainChnlList",
        native_size: 31504,
        fields: &[
            f("Result", U16, 2),
            f("MainChnlCount", I16, 2),
            arr("DetailedMainChnlArray", STRUCT, 966, 100, "MainChnlCount", Some("DetailedMainChnlInfo")),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result).i16(0);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        if r.i16()? != 0 {
            return Err(TdrError::Invalid { field: "MainChnlCount", detail: "detailed rows are not modelled".into() });
        }
        Ok(Self { result })
    }
}
message!(ResDetailedMainChnlList, cmd::RES_DETAILEDMAINCHNLLIST, "ID_ZN2C_RES_DETAILEDMAINCHNLLIST");

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChannelInfo {
    pub id: u32,
    pub name: String,
    pub capacity: u32,
    pub players: u32,
    pub pm_players: u32,
    pub cm_players: u32,
    pub nm_players: u32,
    pub ra_players: u32,
}

impl TdrStruct for ChannelInfo {
    const SPEC: Spec = Spec {
        name: "ChannelInfo",
        native_size: 29,
        fields: &[
            f("Id", U32, 4),
            s("Name", 32),
            f("PlayerCapacity", U32, 4),
            f("PlayerNum", U32, 4),
            f("PMPlayerNum", U32, 4),
            f("CMPlayerNum", U32, 4),
            f("NMPlayerNum", U32, 4),
            f("RAPlayerNum", U32, 4),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.id).string(&self.name, 32)?.u32(self.capacity).u32(self.players);
        w.u32(self.pm_players).u32(self.cm_players).u32(self.nm_players).u32(self.ra_players);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            id: r.u32()?,
            name: r.string(32)?,
            capacity: r.u32()?,
            players: r.u32()?,
            pm_players: r.u32()?,
            cm_players: r.u32()?,
            nm_players: r.u32()?,
            ra_players: r.u32()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZoneChannelInfo {
    pub main_channel_id: u32,
    pub ipv4: u32,
    pub domain: String,
    pub port: u16,
    pub channels: Vec<ChannelInfo>,
    pub false_channels: Vec<ChannelInfo>,
}

impl TdrStruct for ZoneChannelInfo {
    const SPEC: Spec = Spec {
        name: "ZoneChannelInfo",
        native_size: 628,
        fields: &[
            f("MainChannelId", U32, 4),
            f("Ipv4", IP, 4),
            s("Domain", 128),
            f("Port", U16, 2),
            f("ChannelCount", I32, 4),
            arr("Channels", STRUCT, 60, 16, "ChannelCount", Some("ChannelInfo")),
            f("FalseChnlCount", I32, 4),
            arr("FalseChnls", STRUCT, 60, 5, "FalseChnlCount", Some("ChannelInfo")),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        if self.channels.len() > 16 || self.false_channels.len() > 5 {
            return Err(TdrError::ArrayTooLong { field: "Channels", count: self.channels.len(), cap: 16 });
        }
        w.u32(self.main_channel_id).u32(self.ipv4).string(&self.domain, 128)?.u16(self.port);
        w.i32(self.channels.len() as i32);
        for c in &self.channels {
            c.encode(w)?;
        }
        w.i32(self.false_channels.len() as i32);
        for c in &self.false_channels {
            c.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let (main_channel_id, ipv4, domain, port) = (r.u32()?, r.u32()?, r.string(128)?, r.u16()?);
        let n = r.i32()?;
        let n = r.count("Channels", usize::try_from(n).unwrap_or(usize::MAX), 16)?;
        let channels = (0..n).map(|_| ChannelInfo::decode(r)).collect::<Result<_>>()?;
        let n = r.i32()?;
        let n = r.count("FalseChnls", usize::try_from(n).unwrap_or(usize::MAX), 5)?;
        let false_channels = (0..n).map(|_| ChannelInfo::decode(r)).collect::<Result<_>>()?;
        Ok(Self { main_channel_id, ipv4, domain, port, channels, false_channels })
    }
}

/// `ZN2C_ResZoneChannelList { ZoneChannelListInfo ZoneList }` — no Result field.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResZoneChannelList {
    pub is_last_pkg: bool,
    pub zones: Vec<ZoneChannelInfo>,
}

pub const ZONE_CHANNEL_LIST_INFO_SPEC: Spec = Spec {
    name: "ZoneChannelListInfo",
    native_size: 3143,
    fields: &[f("IsLastPkg", U8, 1), f("ZoneCount", I16, 2), arr("Zones", STRUCT, 1406, 5, "ZoneCount", Some("ZoneChannelInfo"))],
};

impl TdrStruct for ResZoneChannelList {
    const SPEC: Spec = Spec { name: "ZN2C_ResZoneChannelList", native_size: 3143, fields: &[nest("ZoneList", 7033, "ZoneChannelListInfo")] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        if self.zones.len() > 5 {
            return Err(TdrError::ArrayTooLong { field: "Zones", count: self.zones.len(), cap: 5 });
        }
        w.u8(self.is_last_pkg as u8).i16(self.zones.len() as i16);
        for z in &self.zones {
            z.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let is_last_pkg = r.u8()? != 0;
        let n = r.i16()?;
        let n = r.count("Zones", usize::try_from(n).unwrap_or(usize::MAX), 5)?;
        Ok(Self { is_last_pkg, zones: (0..n).map(|_| ZoneChannelInfo::decode(r)).collect::<Result<_>>()? })
    }
}
message!(ResZoneChannelList, cmd::RES_ZONECHANNEL_LIST, "ID_ZN2C_RES_ZONECHANNEL_LIST");

// ---------------------------------------------------------------- A005 player info

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlayerInfo {
    pub uin: u64,
    pub verify_key: u32,
    pub nickname: String,
    pub tgame_point: i32,
    pub gold_point: i32,
    pub month_point: i32,
    pub happy_point: i32,
    pub last_add_happy_point_time: u32,
    pub today_add_count: u16,
    pub experience: i32,
    pub last_login_time: TdrDateTime,
    pub create_time: TdrDateTime,
    pub cur_role_gid: u64,
    pub role_type: u64,
    pub clan_id: u64,
    pub card_id: u32,
    pub ach_score: u32,
    pub skill_score: u32,
    pub zombie_skill_score: u32,
    pub privacy_flags: u16,
    pub freeze_end_date: TdrDateTime,
    pub banned_end_date: TdrDateTime,
    pub total_online_time: u32,
    pub level_up_time: u32,
    pub level: u32,
    pub quit_clan_date: [i32; 3],
    pub ach_award_flags: u32,
    pub last_logout_time: TdrDateTime,
    pub pm_protect_score: u64,
    pub vote_status: u64,
    pub login_day_ctn: i32,
    pub common_flag: u32,
    pub freeze_reason: u16,
    pub banned_reason: u16,
    pub login_day_ctn_in_bar: i32,
    pub active_days_per_month: i32,
    pub last_clear_mp_time: TdrDateTime,
    pub sv_reward_card: u16,
    pub if_reward_card: u16,
    pub ld_reward_card: u16,
    pub atd_reward_card: u16,
    pub last_clear_card_time: TdrDateTime,
    pub actv_stat_id: i32,
    pub actv_stat_flag: u32,
    pub new_tips_count: u16,
    pub back_tips_count: u16,
    pub tips_time: u64,
    pub offline_stolen_sns_card: u16,
    pub month_limit_commodity_clear_time: TdrDateTime,
    pub daily_notice_data: u32,
}

const PLAYER_INFO_FIELDS: &[FieldSpec] = &[
    f("Uin", U64, 8),
    f("VerifyKey", U32, 4),
    s("NickName", 32),
    f("TGamePoint", I32, 4),
    f("GoldPoint", I32, 4),
    f("MonthPoint", I32, 4),
    f("HappyPoint", I32, 4),
    f("LastAddHappyPointTime", U32, 4),
    f("TodayAddCount", U16, 2),
    f("Experience", I32, 4),
    f("LastLoginTime", DATETIME, 8),
    f("CreateTime", DATETIME, 8),
    f("CurRoleGID", U64, 8),
    f("RoleType", U64, 8),
    f("ClanID", U64, 8),
    f("CardId", U32, 4),
    f("AchScore", U32, 4),
    f("SkillScore", U32, 4),
    f("ZombieSkillScore", U32, 4),
    f("PrivacyFlags", U16, 2),
    f("FreezeEndDate", DATETIME, 8),
    f("BannedEndDate", DATETIME, 8),
    f("TotalOnlineTime", U32, 4),
    f("LevelUpTime", U32, 4),
    f("Level", U32, 4),
    fixed("QuitClanDate", I32, 4, 3),
    f("AchAwardFlags", U32, 4),
    f("LastLogoutTime", DATETIME, 8),
    f("PMProtectScore", U64, 8),
    f("VoteStaus", U64, 8),
    f("LoginDayCtn", I32, 4),
    f("CommonFlag", U32, 4),
    f("FreezeReason", U16, 2),
    f("BannedReason", U16, 2),
    f("LoginDayCtnInBar", I32, 4),
    f("ActiveDaysPerMonth", I32, 4),
    f("LastClearMPTime", DATETIME, 8),
    f("SVRewardCard", U16, 2),
    f("IFRewardCard", U16, 2),
    f("LDRewardCard", U16, 2),
    f("ATDRewardCard", U16, 2),
    f("LastClearCardTime", DATETIME, 8),
    f("ActvStatID", I32, 4),
    f("ActvStatFlag", U32, 4),
    f("NewTipsCount", U16, 2),
    f("BackTipsCount", U16, 2),
    f("TipsTime", U64, 8),
    f("OfflineStolenSnsCard", U16, 2),
    f("MonthLimitCommodityInfoClearTime", DATETIME, 8),
    f("DailyNoticeData", U32, 4),
];

impl TdrStruct for PlayerInfo {
    const SPEC: Spec = Spec { name: "PlayerInfo", native_size: 243, fields: PLAYER_INFO_FIELDS };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        let dt = |w: &mut Writer, d: TdrDateTime| {
            w.bytes(&d.to_wire());
        };
        w.u64(self.uin).u32(self.verify_key).string(&self.nickname, NICKNAME_CAP)?;
        w.i32(self.tgame_point).i32(self.gold_point).i32(self.month_point).i32(self.happy_point);
        w.u32(self.last_add_happy_point_time).u16(self.today_add_count).i32(self.experience);
        dt(w, self.last_login_time);
        dt(w, self.create_time);
        w.u64(self.cur_role_gid).u64(self.role_type).u64(self.clan_id);
        w.u32(self.card_id).u32(self.ach_score).u32(self.skill_score).u32(self.zombie_skill_score).u16(self.privacy_flags);
        dt(w, self.freeze_end_date);
        dt(w, self.banned_end_date);
        w.u32(self.total_online_time).u32(self.level_up_time).u32(self.level);
        for d in self.quit_clan_date {
            w.i32(d);
        }
        w.u32(self.ach_award_flags);
        dt(w, self.last_logout_time);
        w.u64(self.pm_protect_score).u64(self.vote_status).i32(self.login_day_ctn).u32(self.common_flag);
        w.u16(self.freeze_reason).u16(self.banned_reason).i32(self.login_day_ctn_in_bar).i32(self.active_days_per_month);
        dt(w, self.last_clear_mp_time);
        w.u16(self.sv_reward_card).u16(self.if_reward_card).u16(self.ld_reward_card).u16(self.atd_reward_card);
        dt(w, self.last_clear_card_time);
        w.i32(self.actv_stat_id).u32(self.actv_stat_flag).u16(self.new_tips_count).u16(self.back_tips_count);
        w.u64(self.tips_time).u16(self.offline_stolen_sns_card);
        dt(w, self.month_limit_commodity_clear_time);
        w.u32(self.daily_notice_data);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let dt = |r: &mut Reader<'_>| -> Result<TdrDateTime> { Ok(TdrDateTime::from_wire(r.bytes(8)?.try_into().unwrap())) };
        Ok(Self {
            uin: r.u64()?,
            verify_key: r.u32()?,
            nickname: r.string(NICKNAME_CAP)?,
            tgame_point: r.i32()?,
            gold_point: r.i32()?,
            month_point: r.i32()?,
            happy_point: r.i32()?,
            last_add_happy_point_time: r.u32()?,
            today_add_count: r.u16()?,
            experience: r.i32()?,
            last_login_time: dt(r)?,
            create_time: dt(r)?,
            cur_role_gid: r.u64()?,
            role_type: r.u64()?,
            clan_id: r.u64()?,
            card_id: r.u32()?,
            ach_score: r.u32()?,
            skill_score: r.u32()?,
            zombie_skill_score: r.u32()?,
            privacy_flags: r.u16()?,
            freeze_end_date: dt(r)?,
            banned_end_date: dt(r)?,
            total_online_time: r.u32()?,
            level_up_time: r.u32()?,
            level: r.u32()?,
            quit_clan_date: [r.i32()?, r.i32()?, r.i32()?],
            ach_award_flags: r.u32()?,
            last_logout_time: dt(r)?,
            pm_protect_score: r.u64()?,
            vote_status: r.u64()?,
            login_day_ctn: r.i32()?,
            common_flag: r.u32()?,
            freeze_reason: r.u16()?,
            banned_reason: r.u16()?,
            login_day_ctn_in_bar: r.i32()?,
            active_days_per_month: r.i32()?,
            last_clear_mp_time: dt(r)?,
            sv_reward_card: r.u16()?,
            if_reward_card: r.u16()?,
            ld_reward_card: r.u16()?,
            atd_reward_card: r.u16()?,
            last_clear_card_time: dt(r)?,
            actv_stat_id: r.i32()?,
            actv_stat_flag: r.u32()?,
            new_tips_count: r.u16()?,
            back_tips_count: r.u16()?,
            tips_time: r.u64()?,
            offline_stolen_sns_card: r.u16()?,
            month_limit_commodity_clear_time: dt(r)?,
            daily_notice_data: r.u32()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NtfPlayerInfo {
    pub result: u16,
    pub info: PlayerInfo,
}

impl TdrStruct for NtfPlayerInfo {
    const SPEC: Spec =
        Spec { name: "ZN2C_NtfPlayerInfo", native_size: 245, fields: &[f("Result", U16, 2), nest("PlayerInfo", 274, "PlayerInfo")] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        self.info.encode(w)
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, info: PlayerInfo::decode(r)? })
    }
}
message!(NtfPlayerInfo, cmd::NTF_PLAYERINFO, "ID_ZN2C_NTF_PLAYERINFO");

pub const LOGIN_SPECS: &[Spec] = &[
    ReqLogin::SPEC,
    ResLogin::SPEC,
    ReqCreateAccount::SPEC,
    ResCreateAccount::SPEC,
    ReqCheckNickname::SPEC,
    ResCheckNickname::SPEC,
    ReqChangeRole::SPEC,
    ResChangeRole::SPEC,
    ReqHeartbeat::SPEC,
    ResHeartbeat::SPEC,
    NtfZoneHints::SPEC,
    NtfAntibotCliVer::SPEC,
    NtfZoneLoginRefuse::SPEC,
    ResCurrOnlineTime::SPEC,
    ResDailyNoticeRsc::SPEC,
    ResPlMatchSeasonTime::SPEC,
    ResClMatchSeasonTime::SPEC,
    MainChnlInfo::SPEC,
    ResMainChnlList::SPEC,
    ResDetailedMainChnlList::SPEC,
    ChannelInfo::SPEC,
    ZoneChannelInfo::SPEC,
    ZONE_CHANNEL_LIST_INFO_SPEC,
    ResZoneChannelList::SPEC,
    PlayerInfo::SPEC,
    NtfPlayerInfo::SPEC,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn res_login_is_28_bytes_like_python() {
        let b = ResLogin { result: 0x8100, main_channel_id: 1, sub_channel_id: 1, server_time: 5, tgame_point: 7, gold_point: 9, free_props: vec![] }
            .to_bytes()
            .unwrap();
        assert_eq!(b.len(), 28);
        assert_eq!(ResLogin::from_bytes(&b).unwrap().gold_point, 9);
    }

    #[test]
    fn player_info_matches_python_layout_length() {
        // Native 243 bytes with the string counted as 1; on the wire "LocalPlayer" takes 4+12.
        let p = PlayerInfo { uin: 10001, nickname: "LocalPlayer".into(), level: 1, ..Default::default() };
        let b = p.to_bytes().unwrap();
        assert_eq!(b.len(), 243 - 1 + 16);
        assert_eq!(PlayerInfo::from_bytes(&b).unwrap(), p);
    }

    #[test]
    fn channel_lists_match_python_lengths() {
        let lo = wire_ip(std::net::Ipv4Addr::LOCALHOST);
        assert_eq!(lo, 0x0100_007F);
        let main = ResMainChnlList {
            result: 0x8100,
            channels: vec![MainChnlInfo { id: 1, kind: 0, name: "Local Channel".into(), capacity: 100, players: 1, dsa_ips: [lo; 3] }],
        };
        assert_eq!(main.to_bytes().unwrap().len(), 46);
        let zone = ResZoneChannelList {
            is_last_pkg: true,
            zones: vec![ZoneChannelInfo {
                main_channel_id: 1,
                ipv4: lo,
                domain: "127.0.0.1".into(),
                port: 65006,
                channels: vec![ChannelInfo { id: 1, name: "Local Subchannel".into(), capacity: 100, players: 1, nm_players: 1, ..Default::default() }],
                false_channels: vec![],
            }],
        };
        assert_eq!(zone.to_bytes().unwrap().len(), 84);
        assert_eq!(ResZoneChannelList::from_bytes(&zone.to_bytes().unwrap()).unwrap(), zone);
    }

    #[test]
    fn season_time_has_no_result_field() {
        assert_eq!(ResPlMatchSeasonTime::default().to_bytes().unwrap().len(), 24);
        assert_eq!(ResDailyNoticeRsc.to_bytes().unwrap(), vec![0, 0, 0, 0]);
    }
}
