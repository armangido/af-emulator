//! PH proto_c2zn.tdr. settings_wire.rs uses gen_tdr_structs.py, prefix SETTINGS,
//! --extern ChatPkg=crate::chat::ChatPkg and explicit --message mappings for
//! IDLEPLYAER, UpdateCommodifyFile and DeleteGift (see CMD_MACRO in the output).
use crate::{FieldSpec, Message, Spec, TdrStruct, count_of};
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrDateTime, TdrError, Writer};

#[allow(non_camel_case_types, clippy::all)]
mod wire {
    use super::*;
    include!("settings_wire.rs");
}
pub use wire::*;

macro_rules! values {
    ($($name:ident: $ty:ty = $v:expr),* $(,)?) => {
        $(pub const $name: $ty = $v;)*
        pub const SETTINGS_VALUES: &[(&str, i32)] = &[$((stringify!($name), $name as i32)),*];
    }
}
values! {
    ZONE_KICKOUTOFROOM_BY_ROOMOWNER: u16 = 0x170,
    ZONE_ROOM_FORBID_KICKOUT_INMATCH: u16 = 0x194,
    ZONE_ROOM_PLAYER_NOT_INROOM: u16 = 0x195,
    LIVE_ERR: i32 = 0x2401,
    NAME_SUCCESS: u8 = 1,
    NAME_FAIL_NOT_EXIST: u8 = 0x11,
    NAME_FAIL_INVALID_ID: u8 = 0x15,
    SNS_FAIL_WRONG_FMID: u16 = 0x318,
    SNS_FAIL_WRONG_FM_DONE: u16 = 0x319,
    SNS_FAIL_WRONG_FM_FULL: u16 = 0x31a,
    SNS_SCERR_FAIL: u16 = 0x31b,
    SNS_FRIENDDEMAND_REFUSE: u16 = 0x30a,
    SNS_FRIENDDEMAND_NOTFRIEND: u16 = 0x30b,
    EOMI_FRIENDDEMAND: i32 = 5,
    EOMI_FRIENDDEMAND_FAIL: i32 = 6,
    QI_ERR_FAIL: i32 = 0xa21,
    QI_ERR_ACCOUNT_EXIST: i32 = 0xa22,
    QI_ERR_NOT_QQFRIEND: i32 = 0xa24,
    MAX_QQFRIEND_PER_PKG: usize = 100,
}
#[allow(non_upper_case_globals)]
pub mod enums {
    values! {
        EUpdatePropertyType_CONSUMESTACK: u16 = 0x1d,
    }
}
