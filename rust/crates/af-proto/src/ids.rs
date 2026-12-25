//! Command IDs, result codes and enums from the `proto_c2zn.tdr` macro table.
//!
//! Every constant listed in [`MACROS`] is re-read from the shipped metalib at start-up by
//! [`crate::verify::verify_against`]; a mismatch stops the server (or warns, if configured).

/// `ID_*` command identifiers.
pub mod cmd {
    pub const NTF_PLAYERPROPS: u16 = 0xA006;
    pub const REQ_PROPOPERATION: u16 = 0xA008;
    pub const RES_PROPOPERATION: u16 = 0xA009;
    pub const NTF_UPDATEPLAYERPROPERTY: u16 = 0xA00A;
    pub const NTF_PROPOPERATION: u16 = 0xA00B;
    pub const REQ_SHOPCONFHASH: u16 = 0xA361;
    pub const RES_SHOPCONFHASH: u16 = 0xA362;
    pub const REQ_DROPPROP: u16 = 0xA363;
    pub const RES_DROPPROP: u16 = 0xA364;
    pub const NTF_MONEYFLOW: u16 = 0xA367;
    pub const REQ_BUYCOMMODITY: u16 = 0xA505;
    pub const RES_BUYCOMMODITY: u16 = 0xA506;
    pub const REQ_PROPADDAVAILDPERIOD: u16 = 0xA509;
    pub const RES_PROPADDAVAILDPERIOD: u16 = 0xA50A;
    pub const REQ_PROPRENEW: u16 = 0xA50B;
    pub const RES_PROPRENEW: u16 = 0xA50C;
    pub const REQ_TPBALANCE: u16 = 0xA50E;
}

/// Result codes. Note the shop failure codes are `0x02xx`, not `0x82xx`.
pub mod err {
    pub const ZONE_SUCC: u16 = 0x8100;
    pub const ZONE_FAIL: u16 = 0x0100;
    pub const ZONE_FAIL_BADPROPGID: u16 = 0x0108;
    pub const ZONE_FAIL_PROPTYPEMISMATCH: u16 = 0x0109;
    pub const ZONE_FAIL_PROPCANNOTDROP: u16 = 0x0010;
    pub const ZONE_FAIL_PARAM_ERROR: u16 = 0x0160;
    pub const ZONE_FAIL_SKILLGRIDLIMIT: u16 = 0x0161;
    pub const ZONE_FAIL_INVALID_ROLE: u16 = 0x01a5;
    pub const ZONE_FAIL_CANNOTTAKEOFF: u16 = 0x01a6;
    pub const SHOP_SUCC: u16 = 0x8200;
    pub const SHOP_FAIL: u16 = 0x0200;
    pub const SHOP_COMMODITY_NOTEXIST: u16 = 0x0201;
    pub const SHOP_COMMODITY_OFFSALE: u16 = 0x0202;
    pub const SHOP_COMMODITY_PERIODINVALID: u16 = 0x0207;
    pub const SHOP_SHOPCART_EMPTY: u16 = 0x020B;
    pub const SHOP_NOTENOUGHMONEY: u16 = 0x020C;
    pub const SHOP_PAYTYPE_INVALID: u16 = 0x020D;
    pub const SHOP_CANNOT_RENEW: u16 = 0x020E;
    pub const SHOP_LEVEL_LESS: u16 = 0x020F;
    pub const SHOP_LIMIT: u16 = 0x0213;
    pub const SHOP_FULL: u16 = 0x0214;
}

/// `EPropOperation_*`.
pub mod prop_op {
    pub const EQUIP: i16 = 0;
    pub const TAKEOFF: i16 = 1;
    pub const DROP: i16 = 2;
}

/// `EPropsOperationType_*` (UpdateProp_ToClient.OpType).
pub mod update_op {
    pub const ADD: u16 = 1;
    pub const DEL: u16 = 2;
    pub const MOD: u16 = 3;
    pub const MOD_STACKNUM: u16 = 4;
    pub const MOD_EQUIP: u16 = 5;
}

/// `EUpdatePropertyType_*` (NtfUpdatePlayerProperty.Reason).
pub mod update_reason {
    pub const EXPIRE_ONLINE: u16 = 1;
    pub const BUY: u16 = 2;
    pub const RENEW: u16 = 6;
    pub const ADDAVAILD: u16 = 8;
    pub const EXPIRE_LOGIN: u16 = 13;
    pub const DROPPROP: u16 = 28;
    pub const TPBALANCE: u16 = 42;
}

/// `EMONEYFLOW_*` (PlayerMoneyFlow.Reason).
pub mod moneyflow {
    pub const BUY: u8 = 2;
    pub const RENEW: u8 = 4;
    pub const DROPPROP: u8 = 7;
}

/// `ERENEWCOSTTYPE_*`, the item library's `RepairType`.
pub mod renew_cost {
    pub const FREE: i32 = 0;
    pub const TP_TIME: i32 = 1;
    pub const GP_DURABILITY: i32 = 2;
    pub const TP_DURABILITY: i32 = 3;
    pub const MP_TIME: i32 = 4;
    pub const GP_TIME: i32 = 5;
    pub const QP_TIME: i32 = 6;
}

/// `EPropLocationType_*`.
pub mod location {
    pub const NULL: i8 = -1;
    pub const MAIN: i8 = 0;
    pub const ASSIST: i8 = 1;
    pub const NEAR: i8 = 2;
    pub const ARMET: i8 = 3;
    pub const BADGE: i8 = 7;
    pub const ROLE1: i8 = 10;
    pub const ROLE2: i8 = 11;
    pub const BAG: i8 = 12;
}

pub const EBUY_MYSELF_SINGLE: i16 = 1;
pub const MAX_RENEW_PROP_COUNT: usize = 100;

/// Values not in the macro table, carried over from live PH verification in the Python server.
pub mod live {
    /// `UpdateFlag` bits for NtfUpdatePlayerProperty.
    pub const UPDATE_FLAG_TP: i32 = 0x01;
    pub const UPDATE_FLAG_GP: i32 = 0x02;
    pub const UPDATE_FLAG_EXP: i32 = 0x04;
    pub const UPDATE_FLAG_PROP: i32 = 0x08;
    pub const UPDATE_FLAG_MP: i32 = 0x10;
    /// PayType in BuyCommodity / AddAvaildPeriod.
    pub const PAY_GP: u16 = 1;
    pub const PAY_TP: u16 = 2;
    pub const PAY_MP: u16 = 3;
    /// PlayerMoneyFlow.MoneyType.
    pub const MONEY_TP: u8 = 1;
    pub const MONEY_GP: u8 = 2;
    pub const MONEY_MP: u8 = 3;
    /// Literal owner GID used for the root mount of the selected bag and character.
    pub const ROOT_OWNER: u64 = 1;
}

/// Every macro checked against the metalib: (macro name, expected value).
pub const MACROS: &[(&str, i32)] = &[
    ("ID_ZN2C_NTF_PLAYERPROPS", cmd::NTF_PLAYERPROPS as i32),
    ("ID_C2ZN_REQ_PROPOPERATION", cmd::REQ_PROPOPERATION as i32),
    ("ID_ZN2C_RES_PROPOPERATION", cmd::RES_PROPOPERATION as i32),
    ("ID_ZN2C_NTF_UPDATEPLAYERPROPERTY", cmd::NTF_UPDATEPLAYERPROPERTY as i32),
    ("ID_ZN2C_NTF_PROPOPERATION", cmd::NTF_PROPOPERATION as i32),
    ("ID_C2ZN_REQ_SHOPCONFHASH", cmd::REQ_SHOPCONFHASH as i32),
    ("ID_ZN2C_RES_SHOPCONFHASH", cmd::RES_SHOPCONFHASH as i32),
    ("ID_C2ZN_REQ_DROPPROP", cmd::REQ_DROPPROP as i32),
    ("ID_ZN2C_RES_DROPPROP", cmd::RES_DROPPROP as i32),
    ("ID_ZN2C_NTF_MONEYFLOW", cmd::NTF_MONEYFLOW as i32),
    ("ID_C2ZN_REQ_BUYCOMMODITY", cmd::REQ_BUYCOMMODITY as i32),
    ("ID_ZN2C_RES_BUYCOMMODITY", cmd::RES_BUYCOMMODITY as i32),
    ("ID_C2ZN_REQ_PROPADDAVAILDPERIOD", cmd::REQ_PROPADDAVAILDPERIOD as i32),
    ("ID_ZN2C_RES_PROPADDAVAILDPERIOD", cmd::RES_PROPADDAVAILDPERIOD as i32),
    ("ID_C2ZN_REQ_PROPRENEW", cmd::REQ_PROPRENEW as i32),
    ("ID_ZN2C_RES_PROPRENEW", cmd::RES_PROPRENEW as i32),
    ("ID_C2ZN_REQ_TPBALANCE", cmd::REQ_TPBALANCE as i32),
    ("ZONE_ERR_SUCC", err::ZONE_SUCC as i32),
    ("ZONE_ERR_FAIL", err::ZONE_FAIL as i32),
    ("ZONE_FAIL_BADPROPGID", err::ZONE_FAIL_BADPROPGID as i32),
    ("ZONE_FAIL_PROPTYPEMISMATCH", err::ZONE_FAIL_PROPTYPEMISMATCH as i32),
    ("ZONE_FAIL_PROPCANNOTDROP", err::ZONE_FAIL_PROPCANNOTDROP as i32),
    ("ZONE_FAIL_PARAM_ERROR", err::ZONE_FAIL_PARAM_ERROR as i32),
    ("ZONE_FAIL_SKILLGRIDLIMIT", err::ZONE_FAIL_SKILLGRIDLIMIT as i32),
    ("ZONE_FAIL_INVALID_ROLE", err::ZONE_FAIL_INVALID_ROLE as i32),
    ("ZONE_FAIL_CANNOTTAKEOFF", err::ZONE_FAIL_CANNOTTAKEOFF as i32),
    ("SHOP_ERR_SUCC", err::SHOP_SUCC as i32),
    ("SHOP_ERR_FAIL", err::SHOP_FAIL as i32),
    ("SHOP_ERR_COMMODITY_NOTEXIST", err::SHOP_COMMODITY_NOTEXIST as i32),
    ("SHOP_ERR_COMMODITY_OFFSALE", err::SHOP_COMMODITY_OFFSALE as i32),
    ("SHOP_ERR_COMMODITY_PERIODINVALID", err::SHOP_COMMODITY_PERIODINVALID as i32),
    ("SHOP_ERR_SHOPCART_EMPTY", err::SHOP_SHOPCART_EMPTY as i32),
    ("SHOP_ERR_NOTENOUGHMONEY", err::SHOP_NOTENOUGHMONEY as i32),
    ("SHOP_ERR_PAYTYPE_INVALID", err::SHOP_PAYTYPE_INVALID as i32),
    ("SHOP_ERR_CANNOT_RENEW", err::SHOP_CANNOT_RENEW as i32),
    ("SHOP_ERR_LEVEL_LESS", err::SHOP_LEVEL_LESS as i32),
    ("SHOP_ERR_LIMIT", err::SHOP_LIMIT as i32),
    ("SHOP_ERR_FULL", err::SHOP_FULL as i32),
    ("EPropOperation_Equip", prop_op::EQUIP as i32),
    ("EPropOperation_TakeOff", prop_op::TAKEOFF as i32),
    ("EPropOperation_Drop", prop_op::DROP as i32),
    ("EPropsOperationType_ADD", update_op::ADD as i32),
    ("EPropsOperationType_DEL", update_op::DEL as i32),
    ("EPropsOperationType_MOD", update_op::MOD as i32),
    ("EPropsOperationType_MOD_STACKNUM", update_op::MOD_STACKNUM as i32),
    ("EPropsOperationType_MOD_EQUIP", update_op::MOD_EQUIP as i32),
    ("EUpdatePropertyType_EXPIRE_ONLINE", update_reason::EXPIRE_ONLINE as i32),
    ("EBUY_MYSELF_SINGLE", EBUY_MYSELF_SINGLE as i32),
    ("EUpdatePropertyType_BUY", update_reason::BUY as i32),
    ("EUpdatePropertyType_RENEW", update_reason::RENEW as i32),
    ("EUpdatePropertyType_ADDAVAILD", update_reason::ADDAVAILD as i32),
    ("EUpdatePropertyType_EXPIRE_LOGIN", update_reason::EXPIRE_LOGIN as i32),
    ("EUpdatePropertyType_DROPPROP", update_reason::DROPPROP as i32),
    ("EUpdatePropertyType_TPBALANCE", update_reason::TPBALANCE as i32),
    ("EMONEYFLOW_BUY", moneyflow::BUY as i32),
    ("EMONEYFLOW_RENEW", moneyflow::RENEW as i32),
    ("EMONEYFLOW_DROPPROP", moneyflow::DROPPROP as i32),
    ("ERENEWCOSTTYPE_FREE", renew_cost::FREE),
    ("ERENEWCOSTTYPE_TPTIME", renew_cost::TP_TIME),
    ("ERENEWCOSTTYPE_GPDURABILITY", renew_cost::GP_DURABILITY),
    ("ERENEWCOSTTYPE_TPDURABILITY", renew_cost::TP_DURABILITY),
    ("ERENEWCOSTTYPE_MPTIME", renew_cost::MP_TIME),
    ("ERENEWCOSTTYPE_GPTIME", renew_cost::GP_TIME),
    ("ERENEWCOSTTYPE_QPTIME", renew_cost::QP_TIME),
    ("EPropLocationType_NULL", location::NULL as i32),
    ("EPropLocationType_Main", location::MAIN as i32),
    ("EPropLocationType_Assist", location::ASSIST as i32),
    ("EPropLocationType_Near", location::NEAR as i32),
    ("EPropLocationType_Armet", location::ARMET as i32),
    ("EPropLocationType_Badge", location::BADGE as i32),
    ("EPropLocationType_Role1", location::ROLE1 as i32),
    ("EPropLocationType_Role2", location::ROLE2 as i32),
    ("EPropLocationType_Bag", location::BAG as i32),
    ("MAX_RENEW_PROP_COUNT", MAX_RENEW_PROP_COUNT as i32),
];
