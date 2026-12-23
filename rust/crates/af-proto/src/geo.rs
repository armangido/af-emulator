//! Zone-list (GEO) protocol, `proto_c2geo.tdr`: the client pings and picks a zone server.

use crate::{Message, Spec, TdrStruct, arr, f, s};
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrError, Writer};

pub mod cmd {
    pub const REQ_ZONELIST: u16 = 0x1000;
    pub const RES_ZONELIST: u16 = 0x2000;
    pub const REQ_PINGLIST: u16 = 0x1001;
    pub const RES_PINGLIST: u16 = 0x2001;
}

pub const GEO_ERR_SUCC: u16 = 0x8B00;
pub const DECISION_SEQUENTIAL: i16 = 1;

pub const GEO_MACROS: &[(&str, i32)] = &[
    ("PROTO_MAGIC_C2GEO", af_tdr::frame::GEO_MAGIC as i32),
    ("ID_C2GEO_REQ_ZONELIST", cmd::REQ_ZONELIST as i32),
    ("ID_GEO2C_RES_ZONELIST", cmd::RES_ZONELIST as i32),
    ("ID_C2GEO_REQ_PINGLIST", cmd::REQ_PINGLIST as i32),
    ("ID_GEO2C_RES_PINGLIST", cmd::RES_PINGLIST as i32),
    ("GEO_ERR_SUCC", GEO_ERR_SUCC as i32),
    ("EGEODecisionMethod_Sequential", DECISION_SEQUENTIAL as i32),
];

macro_rules! geo_message {
    ($t:ty, $id:expr, $macro:literal) => {
        impl Message for $t {
            const CMD: u16 = $id;
            const CMD_MACRO: &'static str = $macro;
            fn frame(&self) -> Result<af_tdr::frame::AppFrame> {
                Ok(af_tdr::frame::AppFrame::geo(Self::CMD, self.to_bytes()?))
            }
        }
    };
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PingInfo {
    pub group: u32,
    pub ipv4: u32,
    pub domain: String,
    pub ping_ms: u32,
}

impl TdrStruct for PingInfo {
    const SPEC: Spec =
        Spec { name: "PingInfo", native_size: 13, fields: &[f("Group", U32, 4), f("Ipv4", IP, 4), s("Domain", 128), f("PingInMs", U32, 4)] };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.group).u32(self.ipv4).string(&self.domain, 128)?.u32(self.ping_ms);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { group: r.u32()?, ipv4: r.u32()?, domain: r.string(128)?, ping_ms: r.u32()? })
    }
}

fn ping_array(r: &mut Reader<'_>) -> Result<Vec<PingInfo>> {
    let n = r.i16()?;
    let n = r.count("ServerArray", usize::try_from(n).unwrap_or(usize::MAX), 64)?;
    (0..n).map(|_| PingInfo::decode(r)).collect()
}

fn write_pings(w: &mut Writer, v: &[PingInfo]) -> Result<()> {
    if v.len() > 64 {
        return Err(TdrError::ArrayTooLong { field: "ServerArray", count: v.len(), cap: 64 });
    }
    w.i16(v.len() as i16);
    v.iter().try_for_each(|p| p.encode(w))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReqZoneList {
    pub servers: Vec<PingInfo>,
    pub max_delay_ms: u32,
}

impl TdrStruct for ReqZoneList {
    const SPEC: Spec = Spec {
        name: "C2GEO_ReqZoneList",
        native_size: 838,
        fields: &[f("ServerCount", I16, 2), arr("ServerArray", STRUCT, 140, 64, "ServerCount", Some("PingInfo")), f("MaxDelayInMs", U32, 4)],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        write_pings(w, &self.servers)?;
        w.u32(self.max_delay_ms);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { servers: ping_array(r)?, max_delay_ms: r.u32()? })
    }
}
geo_message!(ReqZoneList, cmd::REQ_ZONELIST, "ID_C2GEO_REQ_ZONELIST");

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResPingList {
    pub result: u16,
    pub servers: Vec<PingInfo>,
    pub max_delay_ms: u32,
}

impl TdrStruct for ResPingList {
    const SPEC: Spec = Spec {
        name: "GEO2C_ResPingList",
        native_size: 840,
        fields: &[
            f("Result", U16, 2),
            f("ServerCount", I16, 2),
            arr("ServerArray", STRUCT, 140, 64, "ServerCount", Some("PingInfo")),
            f("MaxDelayInMs", U32, 4),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u16(self.result);
        write_pings(w, &self.servers)?;
        w.u32(self.max_delay_ms);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { result: r.u16()?, servers: ping_array(r)?, max_delay_ms: r.u32()? })
    }
}
geo_message!(ResPingList, cmd::RES_PINGLIST, "ID_GEO2C_RES_PINGLIST");

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZoneInfo {
    pub ipv4: u32,
    pub domain: String,
    pub port: u16,
    pub online_num: i32,
    pub ping_ms: u32,
    pub main_channel_id: u32,
    pub load_exts: [i32; 6],
}

impl TdrStruct for ZoneInfo {
    const SPEC: Spec = Spec {
        name: "ZoneInfo",
        native_size: 43,
        fields: &[
            f("Ipv4", IP, 4),
            s("Domain", 128),
            f("Port", U16, 2),
            f("OnlineNum", I32, 4),
            f("PingInMs", U32, 4),
            f("MainChannelId", U32, 4),
            crate::fixed("LoadExts", I32, 4, 6),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        w.u32(self.ipv4).string(&self.domain, 128)?.u16(self.port).i32(self.online_num).u32(self.ping_ms).u32(self.main_channel_id);
        for v in self.load_exts {
            w.i32(v);
        }
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let (ipv4, domain, port, online_num, ping_ms, main_channel_id) = (r.u32()?, r.string(128)?, r.u16()?, r.i32()?, r.u32()?, r.u32()?);
        let mut load_exts = [0; 6];
        for v in &mut load_exts {
            *v = r.i32()?;
        }
        Ok(Self { ipv4, domain, port, online_num, ping_ms, main_channel_id, load_exts })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResZoneList {
    pub result: u16,
    pub zones: Vec<ZoneInfo>,
    pub decision_method: i16,
}

impl TdrStruct for ResZoneList {
    const SPEC: Spec = Spec {
        name: "GEO2C_ResZoneList",
        native_size: 694,
        fields: &[
            f("Result", U16, 2),
            f("ZoneCount", I16, 2),
            arr("ZoneArray", STRUCT, 170, 16, "ZoneCount", Some("ZoneInfo")),
            f("DecisionMethod", I16, 2),
        ],
    };
    fn encode(&self, w: &mut Writer) -> Result<()> {
        if self.zones.len() > 16 {
            return Err(TdrError::ArrayTooLong { field: "ZoneArray", count: self.zones.len(), cap: 16 });
        }
        w.u16(self.result).i16(self.zones.len() as i16);
        for z in &self.zones {
            z.encode(w)?;
        }
        w.i16(self.decision_method);
        Ok(())
    }
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let result = r.u16()?;
        let n = r.i16()?;
        let n = r.count("ZoneArray", usize::try_from(n).unwrap_or(usize::MAX), 16)?;
        let zones = (0..n).map(|_| ZoneInfo::decode(r)).collect::<Result<_>>()?;
        Ok(Self { result, zones, decision_method: r.i16()? })
    }
}
geo_message!(ResZoneList, cmd::RES_ZONELIST, "ID_GEO2C_RES_ZONELIST");

pub const GEO_SPECS: &[Spec] = &[PingInfo::SPEC, ReqZoneList::SPEC, ResPingList::SPEC, ZoneInfo::SPEC, ResZoneList::SPEC];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geo_bodies_match_python_lengths() {
        let lo = crate::login::wire_ip(std::net::Ipv4Addr::LOCALHOST);
        let ping = ResPingList {
            result: GEO_ERR_SUCC,
            servers: vec![PingInfo { group: 0, ipv4: 0x7F00_0001, domain: "127.0.0.1".into(), ping_ms: 0 }],
            max_delay_ms: 1000,
        };
        assert_eq!(ping.to_bytes().unwrap().len(), 34);
        let zl = ResZoneList {
            result: GEO_ERR_SUCC,
            zones: vec![ZoneInfo { ipv4: lo, domain: "127.0.0.1".into(), port: 65006, online_num: 1, ping_ms: 0xffff_fffe, main_channel_id: 1, load_exts: [0; 6] }],
            decision_method: DECISION_SEQUENTIAL,
        };
        let b = zl.to_bytes().unwrap();
        assert_eq!(b.len(), 62);
        assert_eq!(ResZoneList::from_bytes(&b).unwrap(), zl);
        assert_eq!(zl.frame().unwrap().magic, 0x8202);
    }
}
