//! Message structs. Field order, widths and capacities are copied from the compiled metalib;
//! [`crate::verify`] checks them against the real file.

use crate::ids::cmd;
use crate::{FieldSpec, Message, Spec, TdrStruct, arr, f, nest, s};
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrDateTime, TdrError, Writer};

fn check_len(field: &'static str, len: usize, cap: usize) -> Result<()> {
    if len > cap {
        return Err(TdrError::ArrayTooLong { field, count: len, cap });
    }
    Ok(())
}

macro_rules! message {
    ($t:ty, $id:expr, $macro:literal) => {
        impl Message for $t {
            const CMD: u16 = $id;
            const CMD_MACRO: &'static str = $macro;
        }
    };
}

// ---------------------------------------------------------------- PropInfo (70 bytes)

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PropInfo {
    pub uin: u64,
    pub gid: u64,
    pub item_id: i32,
    pub res_flag: u64,
    pub stack_num: i32,
    pub obtain_time: i64,
    /// 0 = invalid, 1 = valid ("purchased props become valid after the player confirms").
    pub validity: i32,
    pub durability: i32,
    pub durability_max: i32,
    pub owner_gid: u64,
    pub location: i8,
    /// Remaining display hours; -1 means unlimited in the metalib comment.
    pub availability_hour: i32,
    pub use_hour: i32,
    pub gain_type: u8,
}

const PROP_INFO_FIELDS: &[FieldSpec] = &[
    f("Uin", U64, 8),
    f("GID", U64, 8),
    f("ItemId", I32, 4),
    f("ResFlag", U64, 8),
    f("StackNum", I32, 4),
    f("ObtainTime", I64, 8),
    f("Validity", I32, 4),
    f("Durability", I32, 4),
    f("DurabilityMax", I32, 4),
    f("OwnerGID", U64, 8),
    f("Location", I8, 1),
    f("AvailbilityHour", I32, 4),
    f("UseHour", I32, 4),
    f("GainType", U8, 1),
];

impl TdrStruct for PropInfo {
    const SPEC: Spec = Spec { name: "PropInfo", native_size: 70, fields: PROP_INFO_FIELDS };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin)
            .u64(self.gid)
            .i32(self.item_id)
            .u64(self.res_flag)
            .i32(self.stack_num)
            .i64(self.obtain_time)
            .i32(self.validity)
            .i32(self.durability)
            .i32(self.durability_max)
            .u64(self.owner_gid)
            .i8(self.location)
            .i32(self.availability_hour)
            .i32(self.use_hour)
            .u8(self.gain_type);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            uin: r.u64()?,
            gid: r.u64()?,
            item_id: r.i32()?,
            res_flag: r.u64()?,
            stack_num: r.i32()?,
            obtain_time: r.i64()?,
            validity: r.i32()?,
            durability: r.i32()?,
            durability_max: r.i32()?,
            owner_gid: r.u64()?,
            location: r.i8()?,
            availability_hour: r.i32()?,
            use_hour: r.i32()?,
            gain_type: r.u8()?,
        })
    }
}

// ---------------------------------------------------------------- Prop operation (A008/A009/A00B)

/// Shared body of `C2ZN_ReqPropOperation` and `ZN2C_NtfPropOperation`.
/// TGame 0x14f5c06 reads location +18, subject +2, target +10 and operation +0.
/// GfxMovie_AvatarRoom.OnEquipItem passes the owner first to the script native.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PropOperation {
    pub operation: i16,
    pub subject_gid: u64,
    pub target_gid: u64,
    pub location: i8,
}

const PROP_OP_FIELDS: &[FieldSpec] =
    &[f("Operation", I16, 2), f("SubjectGID", U64, 8), f("TargetGID", U64, 8), f("Location", I8, 1)];

impl PropOperation {
    fn put(&self, w: &mut Writer) {
        w.i16(self.operation).u64(self.subject_gid).u64(self.target_gid).i8(self.location);
    }
    fn get(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { operation: r.i16()?, subject_gid: r.u64()?, target_gid: r.u64()?, location: r.i8()? })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReqPropOperation(pub PropOperation);

impl TdrStruct for ReqPropOperation {
    const SPEC: Spec = Spec { name: "C2ZN_ReqPropOperation", native_size: 19, fields: PROP_OP_FIELDS };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        self.0.put(w);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self(PropOperation::get(r)?))
    }
}
message!(ReqPropOperation, cmd::REQ_PROPOPERATION, "ID_C2ZN_REQ_PROPOPERATION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NtfPropOperation(pub PropOperation);

impl TdrStruct for NtfPropOperation {
    const SPEC: Spec = Spec { name: "ZN2C_NtfPropOperation", native_size: 19, fields: PROP_OP_FIELDS };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        self.0.put(w);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self(PropOperation::get(r)?))
    }
}
message!(NtfPropOperation, cmd::NTF_PROPOPERATION, "ID_ZN2C_NTF_PROPOPERATION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResPropOperation {
    pub result: u16,
    pub op: PropOperation,
}

impl TdrStruct for ResPropOperation {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResPropOperation",
        native_size: 21,
        fields: &[f("Result", U16, 2), f("Operation", I16, 2), f("SubjectGID", U64, 8), f("TargetGID", U64, 8), f("Location", I8, 1)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        self.op.put(w);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, op: PropOperation::get(r)? })
    }
}
message!(ResPropOperation, cmd::RES_PROPOPERATION, "ID_ZN2C_RES_PROPOPERATION");

// ---------------------------------------------------------------- NtfPlayerProps (A006)

pub const PLAYER_PROPS_PER_PACKET: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NtfPlayerProps {
    pub result: u16,
    pub is_last_pkg: bool,
    pub props: Vec<PropInfo>,
}

impl TdrStruct for NtfPlayerProps {
    const SPEC: Spec = Spec {
        name: "ZN2C_NtfPlayerProps",
        native_size: 355,
        fields: &[
            f("Result", U16, 2),
            f("IsLastPkg", U8, 1),
            f("PropCount", I16, 2),
            arr("Props", STRUCT, 70, 5, "PropCount", Some("PropInfo")),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        check_len("Props", self.props.len(), PLAYER_PROPS_PER_PACKET)?;
        w.u16(self.result).u8(self.is_last_pkg as u8).i16(self.props.len() as i16);
        for p in &self.props {
            p.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let is_last_pkg = r.u8()? != 0;
        let n = r.i16()?;
        let n = r.count("Props", usize::try_from(n).unwrap_or(usize::MAX), PLAYER_PROPS_PER_PACKET)?;
        let props = (0..n).map(|_| PropInfo::decode(r)).collect::<Result<_>>()?;
        Ok(Self { result, is_last_pkg, props })
    }
}
message!(NtfPlayerProps, cmd::NTF_PLAYERPROPS, "ID_ZN2C_NTF_PLAYERPROPS");

// ---------------------------------------------------------------- NtfUpdatePlayerProperty (A00A)

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateProp {
    pub op_type: u16,
    pub prop: PropInfo,
}

impl TdrStruct for UpdateProp {
    const SPEC: Spec = Spec {
        name: "UpdateProp_ToClient",
        native_size: 72,
        fields: &[f("OpType", U16, 2), nest("Prop", 70, "PropInfo")],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.op_type);
        self.prop.encode(w)
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { op_type: r.u16()?, prop: PropInfo::decode(r)? })
    }
}

pub const UPDATE_PROPS_CAPACITY: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NtfUpdatePlayerProperty {
    pub update_flag: i32,
    pub reason: u16,
    /// TP: shown as AP in the PH client.
    pub tgame_point: i32,
    pub happy_point: i32,
    pub gold_point: i32,
    pub month_point: i32,
    pub experience: i32,
    pub evolution_point: i32,
    pub card_point: i32,
    pub props: Vec<UpdateProp>,
}

impl TdrStruct for NtfUpdatePlayerProperty {
    const SPEC: Spec = Spec {
        name: "ZN2C_NtfUpdatePlayerProperty",
        native_size: 7236,
        fields: &[
            f("UpdateFlag", I32, 4),
            f("Reason", U16, 2),
            f("TGamePoint", I32, 4),
            f("HappyPoint", I32, 4),
            f("GoldPoint", I32, 4),
            f("MonthPoint", I32, 4),
            f("Experience", I32, 4),
            f("EvolutionPoint", I32, 4),
            f("CardPoint", I32, 4),
            f("Count", I16, 2),
            arr("Props", STRUCT, 72, 100, "Count", Some("UpdateProp_ToClient")),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        check_len("Props", self.props.len(), UPDATE_PROPS_CAPACITY)?;
        w.i32(self.update_flag)
            .u16(self.reason)
            .i32(self.tgame_point)
            .i32(self.happy_point)
            .i32(self.gold_point)
            .i32(self.month_point)
            .i32(self.experience)
            .i32(self.evolution_point)
            .i32(self.card_point)
            .i16(self.props.len() as i16);
        for p in &self.props {
            p.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mut v = Self {
            update_flag: r.i32()?,
            reason: r.u16()?,
            tgame_point: r.i32()?,
            happy_point: r.i32()?,
            gold_point: r.i32()?,
            month_point: r.i32()?,
            experience: r.i32()?,
            evolution_point: r.i32()?,
            card_point: r.i32()?,
            props: Vec::new(),
        };
        let n = r.i16()?;
        let n = r.count("Props", usize::try_from(n).unwrap_or(usize::MAX), UPDATE_PROPS_CAPACITY)?;
        v.props = (0..n).map(|_| UpdateProp::decode(r)).collect::<Result<_>>()?;
        Ok(v)
    }
}
message!(NtfUpdatePlayerProperty, cmd::NTF_UPDATEPLAYERPROPERTY, "ID_ZN2C_NTF_UPDATEPLAYERPROPERTY");

// ---------------------------------------------------------------- Renew (A50B/A50C)

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReqPropRenew {
    pub prop_gids: Vec<u64>,
}

impl TdrStruct for ReqPropRenew {
    const SPEC: Spec = Spec {
        name: "C2ZN_ReqPropRenew",
        native_size: 802,
        fields: &[f("Count", U16, 2), arr("PropRenewLst", U64, 8, 100, "Count", None)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        check_len("PropRenewLst", self.prop_gids.len(), crate::ids::MAX_RENEW_PROP_COUNT)?;
        w.u16(self.prop_gids.len() as u16);
        for g in &self.prop_gids {
            w.u64(*g);
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = r.u16()?;
        let n = r.count("PropRenewLst", n.into(), crate::ids::MAX_RENEW_PROP_COUNT)?;
        Ok(Self { prop_gids: (0..n).map(|_| r.u64()).collect::<Result<_>>()? })
    }
}
message!(ReqPropRenew, cmd::REQ_PROPRENEW, "ID_C2ZN_REQ_PROPRENEW");

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResPropRenew {
    pub result: u16,
    pub prop_gids: Vec<u64>,
    pub consume_tp: u32,
    pub consume_gp: u32,
}

impl TdrStruct for ResPropRenew {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResPropRenew",
        native_size: 812,
        fields: &[
            f("Result", U16, 2),
            f("Count", U16, 2),
            arr("PropGidLst", U64, 8, 100, "Count", None),
            f("ConsumeTP", U32, 4),
            f("ConsumeGP", U32, 4),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        check_len("PropGidLst", self.prop_gids.len(), crate::ids::MAX_RENEW_PROP_COUNT)?;
        w.u16(self.result).u16(self.prop_gids.len() as u16);
        for g in &self.prop_gids {
            w.u64(*g);
        }
        w.u32(self.consume_tp).u32(self.consume_gp);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let n = r.u16()?;
        let n = r.count("PropGidLst", n.into(), crate::ids::MAX_RENEW_PROP_COUNT)?;
        let prop_gids = (0..n).map(|_| r.u64()).collect::<Result<_>>()?;
        Ok(Self { result, prop_gids, consume_tp: r.u32()?, consume_gp: r.u32()? })
    }
}
message!(ResPropRenew, cmd::RES_PROPRENEW, "ID_ZN2C_RES_PROPRENEW");

// ---------------------------------------------------------------- Add validity period (A509/A50A)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReqPropAddAvaildPeriod {
    pub prop_gid: u64,
    pub price_index: u16,
    pub pay_type: u16,
    pub commodity_id: i32,
    pub convert_mp: u32,
    pub voucher_id: i32,
}

impl TdrStruct for ReqPropAddAvaildPeriod {
    const SPEC: Spec = Spec {
        name: "C2ZN_ReqPropAddAvaildPeriod",
        native_size: 24,
        fields: &[
            f("PropGid", U64, 8),
            f("PriceIndex", U16, 2),
            f("PayType", U16, 2),
            f("CommodityId", I32, 4),
            f("ConvertMP", U32, 4),
            f("VoucherId", I32, 4),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.prop_gid).u16(self.price_index).u16(self.pay_type).i32(self.commodity_id).u32(self.convert_mp).i32(self.voucher_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            prop_gid: r.u64()?,
            price_index: r.u16()?,
            pay_type: r.u16()?,
            commodity_id: r.i32()?,
            convert_mp: r.u32()?,
            voucher_id: r.i32()?,
        })
    }
}
message!(ReqPropAddAvaildPeriod, cmd::REQ_PROPADDAVAILDPERIOD, "ID_C2ZN_REQ_PROPADDAVAILDPERIOD");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResPropAddAvaildPeriod {
    pub result: u16,
    pub prop_gid: u64,
    pub available_hour: i32,
    pub pay_type: u16,
    pub consume_tp: u32,
    pub tp_balance: u32,
    pub consume_gp: u32,
    pub consume_mp: u32,
}

impl TdrStruct for ResPropAddAvaildPeriod {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResPropAddAvaildPeriod",
        native_size: 32,
        fields: &[
            f("Result", U16, 2),
            f("PropGid", U64, 8),
            f("AvailableHour", I32, 4),
            f("PayType", U16, 2),
            f("ConsumeTP", U32, 4),
            f("TPBalance", U32, 4),
            f("ConsumeGP", U32, 4),
            f("ConsumeMP", U32, 4),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result)
            .u64(self.prop_gid)
            .i32(self.available_hour)
            .u16(self.pay_type)
            .u32(self.consume_tp)
            .u32(self.tp_balance)
            .u32(self.consume_gp)
            .u32(self.consume_mp);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            result: r.u16()?,
            prop_gid: r.u64()?,
            available_hour: r.i32()?,
            pay_type: r.u16()?,
            consume_tp: r.u32()?,
            tp_balance: r.u32()?,
            consume_gp: r.u32()?,
            consume_mp: r.u32()?,
        })
    }
}
message!(ResPropAddAvaildPeriod, cmd::RES_PROPADDAVAILDPERIOD, "ID_ZN2C_RES_PROPADDAVAILDPERIOD");

// ---------------------------------------------------------------- Buy (A505/A506)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShopCommodity {
    pub commodity_id: i32,
    pub price_index: u16,
    /// Client-computed price; the server never trusts it.
    pub price: u32,
    pub voucher_id: i32,
}

impl TdrStruct for ShopCommodity {
    const SPEC: Spec = Spec {
        name: "ShopCommodity",
        native_size: 14,
        fields: &[f("CommodityId", I32, 4), f("PriceIndex", U16, 2), f("Price", U32, 4), f("VoucherId", I32, 4)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.i32(self.commodity_id).u16(self.price_index).u32(self.price).i32(self.voucher_id);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { commodity_id: r.i32()?, price_index: r.u16()?, price: r.u32()?, voucher_id: r.i32()? })
    }
}

pub const SHOP_CART_CAPACITY: usize = 20;
pub const SHOP_PROPS_PER_COMMODITY: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReqBuyCommodity {
    pub buy_type: i16,
    pub consignee: u64,
    pub consignee_nickname: String,
    pub commodities: Vec<ShopCommodity>,
    pub pay_type: u16,
    pub convert_mp: u32,
    pub remark: String,
}

impl TdrStruct for ReqBuyCommodity {
    const SPEC: Spec = Spec {
        name: "C2ZN_ReqBuyCommodity",
        native_size: 300,
        fields: &[
            f("BuyType", I16, 2),
            f("Consignne", U64, 8),
            s("ConsignneNickName", 32),
            f("Count", U16, 2),
            arr("CommodityList", STRUCT, 14, 20, "Count", Some("ShopCommodity")),
            f("PayType", U16, 2),
            f("ConvertMP", U32, 4),
            s("Remark", 256),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        check_len("CommodityList", self.commodities.len(), SHOP_CART_CAPACITY)?;
        w.i16(self.buy_type).u64(self.consignee);
        w.string(&self.consignee_nickname, 32)?;
        w.u16(self.commodities.len() as u16);
        for c in &self.commodities {
            c.encode(w)?;
        }
        w.u16(self.pay_type).u32(self.convert_mp);
        w.string(&self.remark, 256)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let buy_type = r.i16()?;
        let consignee = r.u64()?;
        let consignee_nickname = r.string(32)?;
        let n = r.u16()?;
        let n = r.count("CommodityList", n.into(), SHOP_CART_CAPACITY)?;
        let commodities = (0..n).map(|_| ShopCommodity::decode(r)).collect::<Result<_>>()?;
        Ok(Self { buy_type, consignee, consignee_nickname, commodities, pay_type: r.u16()?, convert_mp: r.u32()?, remark: r.string(256)? })
    }
}
message!(ReqBuyCommodity, cmd::REQ_BUYCOMMODITY, "ID_C2ZN_REQ_BUYCOMMODITY");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShopResBuyProp {
    pub gid: u64,
    pub item_id: i32,
    pub avail_hour: i32,
}

impl TdrStruct for ShopResBuyProp {
    const SPEC: Spec = Spec {
        name: "ShopResBuyProp",
        native_size: 16,
        fields: &[f("GID", U64, 8), f("ItemId", I32, 4), f("AvalidHour", I32, 4)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.gid).i32(self.item_id).i32(self.avail_hour);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { gid: r.u64()?, item_id: r.i32()?, avail_hour: r.i32()? })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShopResBuyCommodity {
    pub commodity_id: i32,
    pub price_index: u16,
    pub props: Vec<ShopResBuyProp>,
}

impl TdrStruct for ShopResBuyCommodity {
    const SPEC: Spec = Spec {
        name: "ShopResBuyCommodity",
        native_size: 170,
        fields: &[
            f("CommodityId", I32, 4),
            f("PriceIndex", U16, 2),
            f("Count", I32, 4),
            arr("PropLst", STRUCT, 16, 10, "Count", Some("ShopResBuyProp")),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        check_len("PropLst", self.props.len(), SHOP_PROPS_PER_COMMODITY)?;
        w.i32(self.commodity_id).u16(self.price_index).i32(self.props.len() as i32);
        for p in &self.props {
            p.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let commodity_id = r.i32()?;
        let price_index = r.u16()?;
        let n = r.i32()?;
        let n = r.count("PropLst", usize::try_from(n).unwrap_or(usize::MAX), SHOP_PROPS_PER_COMMODITY)?;
        Ok(Self { commodity_id, price_index, props: (0..n).map(|_| ShopResBuyProp::decode(r)).collect::<Result<_>>()? })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResBuyCommodity {
    pub result: u16,
    pub buy_type: i16,
    pub pay_type: u16,
    pub consignee_nickname: String,
    pub consume_tp: u32,
    pub tp_balance: u32,
    pub consume_gp: u32,
    pub consume_mp: u32,
    pub commodities: Vec<ShopResBuyCommodity>,
    pub consignee_uin: u64,
}

impl TdrStruct for ResBuyCommodity {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResBuyCommodity",
        native_size: 3433,
        fields: &[
            f("Result", U16, 2),
            f("BuyType", I16, 2),
            f("PayType", U16, 2),
            s("ConsignneNickName", 32),
            f("ConsumeTP", U32, 4),
            f("TPBalance", U32, 4),
            f("ConsumeGP", U32, 4),
            f("ConsumeMP", U32, 4),
            f("Count", U16, 2),
            arr("CommodityList", STRUCT, 170, 20, "Count", Some("ShopResBuyCommodity")),
            f("ConsignneUin", U64, 8),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        check_len("CommodityList", self.commodities.len(), SHOP_CART_CAPACITY)?;
        w.u16(self.result).i16(self.buy_type).u16(self.pay_type);
        w.string(&self.consignee_nickname, 32)?;
        w.u32(self.consume_tp).u32(self.tp_balance).u32(self.consume_gp).u32(self.consume_mp);
        w.u16(self.commodities.len() as u16);
        for c in &self.commodities {
            c.encode(w)?;
        }
        w.u64(self.consignee_uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let buy_type = r.i16()?;
        let pay_type = r.u16()?;
        let consignee_nickname = r.string(32)?;
        let (consume_tp, tp_balance, consume_gp, consume_mp) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        let n = r.u16()?;
        let n = r.count("CommodityList", n.into(), SHOP_CART_CAPACITY)?;
        let commodities = (0..n).map(|_| ShopResBuyCommodity::decode(r)).collect::<Result<_>>()?;
        Ok(Self {
            result,
            buy_type,
            pay_type,
            consignee_nickname,
            consume_tp,
            tp_balance,
            consume_gp,
            consume_mp,
            commodities,
            consignee_uin: r.u64()?,
        })
    }
}
message!(ResBuyCommodity, cmd::RES_BUYCOMMODITY, "ID_ZN2C_RES_BUYCOMMODITY");

// ---------------------------------------------------------------- Shop config hash (A361/A362)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReqShopConfHash {
    pub client_hash: u32,
}

impl TdrStruct for ReqShopConfHash {
    const SPEC: Spec = Spec { name: "C2ZN_ReqShopConfHash", native_size: 4, fields: &[f("ClientHash", U32, 4)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.client_hash);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { client_hash: r.u32()? })
    }
}
message!(ReqShopConfHash, cmd::REQ_SHOPCONFHASH, "ID_C2ZN_REQ_SHOPCONFHASH");

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResShopConfHash {
    pub result: u16,
    pub server_hash: u32,
    pub url: String,
}

impl TdrStruct for ResShopConfHash {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResShopConfHash",
        native_size: 7,
        fields: &[f("Result", U16, 2), f("ServerHash", U32, 4), s("Url", 256)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result).u32(self.server_hash);
        w.string(&self.url, 256)?;
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, server_hash: r.u32()?, url: r.string(256)? })
    }
}
message!(ResShopConfHash, cmd::RES_SHOPCONFHASH, "ID_ZN2C_RES_SHOPCONFHASH");

// ---------------------------------------------------------------- Money flow (A367)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerMoneyFlow {
    pub uin: u64,
    pub time: TdrDateTime,
    pub money_type: u8,
    /// Positive = gained, negative = spent.
    pub number: i32,
    pub current: u32,
    pub reason: u8,
}

impl TdrStruct for PlayerMoneyFlow {
    const SPEC: Spec = Spec {
        name: "PlayerMoneyFlow",
        native_size: 26,
        fields: &[
            f("Uin", U64, 8),
            f("Time", DATETIME, 8),
            f("MoneyType", U8, 1),
            f("Number", I32, 4),
            f("Current", U32, 4),
            f("Reason", U8, 1),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin).bytes(&self.time.to_wire()).u8(self.money_type).i32(self.number).u32(self.current).u8(self.reason);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let uin = r.u64()?;
        let mut raw = [0u8; 8];
        raw.copy_from_slice(r.bytes(8)?);
        Ok(Self { uin, time: TdrDateTime::from_wire(raw), money_type: r.u8()?, number: r.i32()?, current: r.u32()?, reason: r.u8()? })
    }
}

pub const MONEYFLOW_PER_PACKET: usize = 90;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NtfMoneyFlow {
    pub records: Vec<PlayerMoneyFlow>,
}

impl TdrStruct for NtfMoneyFlow {
    const SPEC: Spec = Spec {
        name: "ZN2C_NtfMoneyFlow",
        native_size: 2344,
        fields: &[f("Count", U32, 4), arr("Record", STRUCT, 26, 90, "Count", Some("PlayerMoneyFlow"))],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        check_len("Record", self.records.len(), MONEYFLOW_PER_PACKET)?;
        w.u32(self.records.len() as u32);
        for rec in &self.records {
            rec.encode(w)?;
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = r.u32()?;
        let n = r.count("Record", n as usize, MONEYFLOW_PER_PACKET)?;
        Ok(Self { records: (0..n).map(|_| PlayerMoneyFlow::decode(r)).collect::<Result<_>>()? })
    }
}
message!(NtfMoneyFlow, cmd::NTF_MONEYFLOW, "ID_ZN2C_NTF_MONEYFLOW");

// ---------------------------------------------------------------- Drop (A363/A364)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReqDropProp {
    pub prop_gid: u64,
}

impl TdrStruct for ReqDropProp {
    const SPEC: Spec = Spec { name: "C2ZN_ReqDropProp", native_size: 8, fields: &[f("PropGid", U64, 8)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.prop_gid);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { prop_gid: r.u64()? })
    }
}
message!(ReqDropProp, cmd::REQ_DROPPROP, "ID_C2ZN_REQ_DROPPROP");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResDropProp {
    pub result: u16,
    pub prop_gid: u64,
    pub item_id: i32,
    pub add_gp: i32,
}

impl TdrStruct for ResDropProp {
    const SPEC: Spec = Spec {
        name: "ZN2C_ResDropProp",
        native_size: 18,
        fields: &[f("Result", U16, 2), f("PropGid", U64, 8), f("ItemId", I32, 4), f("AddGP", I32, 4)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result).u64(self.prop_gid).i32(self.item_id).i32(self.add_gp);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, prop_gid: r.u64()?, item_id: r.i32()?, add_gp: r.i32()? })
    }
}
message!(ResDropProp, cmd::RES_DROPPROP, "ID_ZN2C_RES_DROPPROP");

// ---------------------------------------------------------------- TP balance request (A50E)

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReqTpBalance {
    pub uin: u64,
}

impl TdrStruct for ReqTpBalance {
    const SPEC: Spec = Spec { name: "C2ZN_ReqTPBalance", native_size: 8, fields: &[f("Uin", U64, 8)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u64(self.uin);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { uin: r.u64()? })
    }
}
message!(ReqTpBalance, cmd::REQ_TPBALANCE, "ID_C2ZN_REQ_TPBALANCE");

/// Every struct whose layout is checked against the metalib.
pub const ALL_SPECS: &[Spec] = &[
    PropInfo::SPEC,
    ReqPropOperation::SPEC,
    ResPropOperation::SPEC,
    NtfPropOperation::SPEC,
    NtfPlayerProps::SPEC,
    UpdateProp::SPEC,
    NtfUpdatePlayerProperty::SPEC,
    ReqPropRenew::SPEC,
    ResPropRenew::SPEC,
    ReqPropAddAvaildPeriod::SPEC,
    ResPropAddAvaildPeriod::SPEC,
    ShopCommodity::SPEC,
    ReqBuyCommodity::SPEC,
    ShopResBuyProp::SPEC,
    ShopResBuyCommodity::SPEC,
    ResBuyCommodity::SPEC,
    ReqShopConfHash::SPEC,
    ResShopConfHash::SPEC,
    PlayerMoneyFlow::SPEC,
    NtfMoneyFlow::SPEC,
    ReqDropProp::SPEC,
    ResDropProp::SPEC,
    ReqTpBalance::SPEC,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_info_is_70_bytes_and_matches_python_order() {
        let p = PropInfo { uin: 10001, gid: (10001u64 << 32) | 4, item_id: 100497, location: -1, ..Default::default() };
        let b = p.to_bytes().unwrap();
        assert_eq!(b.len(), 70);
        assert_eq!(&b[0..8], &10001u64.to_be_bytes());
        assert_eq!(b[60], 0xFF);
        assert_eq!(PropInfo::from_bytes(&b).unwrap(), p);
    }

    #[test]
    fn fixed_sizes_match_native_sizes() {
        assert_eq!(ReqPropOperation::default().to_bytes().unwrap().len(), 19);
        assert_eq!(ResPropOperation::default().to_bytes().unwrap().len(), 21);
        assert_eq!(ReqPropAddAvaildPeriod::default().to_bytes().unwrap().len(), 24);
        assert_eq!(ResPropAddAvaildPeriod::default().to_bytes().unwrap().len(), 32);
        assert_eq!(PlayerMoneyFlow::default().to_bytes().unwrap().len(), 26);
        assert_eq!(ResDropProp::default().to_bytes().unwrap().len(), 18);
    }

    #[test]
    fn update_property_header_is_36_bytes() {
        // Python asserts len == 36 + 72 * n for the PH layout.
        let mut m = NtfUpdatePlayerProperty::default();
        assert_eq!(m.to_bytes().unwrap().len(), 36);
        m.props.push(UpdateProp { op_type: 1, prop: PropInfo::default() });
        assert_eq!(m.to_bytes().unwrap().len(), 36 + 72);
    }

    #[test]
    fn buy_request_roundtrip_matches_python_parser_layout() {
        let req = ReqBuyCommodity {
            buy_type: 1,
            consignee: 10001,
            consignee_nickname: String::new(),
            commodities: vec![ShopCommodity { commodity_id: 200002, price_index: 1, price: 1500, voucher_id: 0 }],
            pay_type: 3,
            convert_mp: 0,
            remark: String::new(),
        };
        let b = req.to_bytes().unwrap();
        // u16 + u64 + str(5) + u16 + 14 + u16 + u32 + str(5)
        assert_eq!(b.len(), 2 + 8 + 5 + 2 + 14 + 2 + 4 + 5);
        assert_eq!(ReqBuyCommodity::from_bytes(&b).unwrap(), req);
    }

    #[test]
    fn renew_rejects_over_capacity() {
        let mut body = vec![0u8, 101];
        body.extend(vec![0u8; 101 * 8]);
        assert!(ReqPropRenew::from_bytes(&body).is_err());
    }

    #[test]
    fn player_props_caps_at_five() {
        let m = NtfPlayerProps { result: 0x8100, is_last_pkg: true, props: vec![PropInfo::default(); 6] };
        assert!(m.to_bytes().is_err());
    }
}
