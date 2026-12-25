//! Assault Fire PH zone protocol: inventory and shop messages.
//!
//! Every struct here mirrors one compiled struct in the client's `TGame/TDR/proto_c2zn.tdr`
//! (SHA-256 [`af_tdr::metalib::PH_PROTO_C2ZN_SHA256`]). Each type carries a static field
//! [`Spec`] so [`verify::verify_against`] can prove, at server start, that the field names,
//! TDR types, capacities, offsets, refer-count links and command IDs still match the binary.

pub mod achievement;
pub mod channel;
pub mod chat;
pub mod clan;
pub mod daily;
pub mod ds2dsm;
pub mod clan_extra;
pub mod clan_groups;
pub mod expiry;
pub mod friend;
pub mod teams;
pub mod geo;
pub mod ids;
pub mod login;
pub mod mail;
pub mod match_results;
pub mod matchmodes;
pub mod messages;
pub mod mission;
pub mod records;
pub mod room;
pub mod room_extras;
pub mod player_filters;
pub mod settings;
pub mod verify;
pub mod zn2ds;

pub use login::*;
pub use messages::*;

use af_tdr::{Reader, Result, TdrError, Writer};

/// Reject negative refer counts and counts above the metalib capacity.
fn count_of(n: i64, field: &'static str, cap: usize) -> Result<usize> {
    let n = usize::try_from(n).map_err(|_| TdrError::ArrayTooLong { field, count: 0, cap })?;
    if n > cap {
        return Err(TdrError::ArrayTooLong { field, count: n, cap });
    }
    Ok(n)
}

/// One field as compiled in the metalib.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldSpec {
    pub name: &'static str,
    pub type_id: u32,
    pub element_size: u32,
    pub capacity: u32,
    pub string_capacity: u32,
    pub refer: Option<&'static str>,
    pub nested: Option<&'static str>,
}

/// Compiled layout of one TDR struct.
#[derive(Debug, Clone, Copy)]
pub struct Spec {
    pub name: &'static str,
    pub native_size: u32,
    pub fields: &'static [FieldSpec],
}

pub trait TdrStruct: Sized {
    const SPEC: Spec;
    fn encode(&self, w: &mut Writer) -> Result<()>;
    fn decode(r: &mut Reader<'_>) -> Result<Self>;

    fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut w = Writer::new();
        self.encode(&mut w)?;
        Ok(w.into_bytes())
    }

    /// Decode a complete message body, rejecting trailing bytes.
    fn from_bytes(body: &[u8]) -> Result<Self> {
        let mut r = Reader::new(body);
        let v = Self::decode(&mut r)?;
        r.finish()?;
        Ok(v)
    }
}

/// A top-level zone message with its command ID macro.
pub trait Message: TdrStruct {
    const CMD: u16;
    const CMD_MACRO: &'static str;

    fn frame(&self) -> Result<af_tdr::frame::AppFrame> {
        Ok(af_tdr::frame::AppFrame::zone(Self::CMD, self.to_bytes()?))
    }
}

pub(crate) const fn f(name: &'static str, type_id: u32, element_size: u32) -> FieldSpec {
    FieldSpec { name, type_id, element_size, capacity: 1, string_capacity: 0, refer: None, nested: None }
}

pub(crate) const fn s(name: &'static str, string_capacity: u32) -> FieldSpec {
    FieldSpec { name, type_id: af_tdr::metalib::ty::STRING, element_size: 1, capacity: 1, string_capacity, refer: None, nested: None }
}

pub(crate) const fn arr(
    name: &'static str,
    type_id: u32,
    element_size: u32,
    capacity: u32,
    refer: &'static str,
    nested: Option<&'static str>,
) -> FieldSpec {
    FieldSpec { name, type_id, element_size, capacity, string_capacity: 0, refer: Some(refer), nested }
}

pub(crate) const fn nest(name: &'static str, element_size: u32, nested: &'static str) -> FieldSpec {
    FieldSpec { name, type_id: af_tdr::metalib::ty::STRUCT, element_size, capacity: 1, string_capacity: 0, refer: None, nested: Some(nested) }
}

/// Fixed-size array without a refer count (e.g. `QuitClanDate[3]`, `DsaIPs[3]`).
pub(crate) const fn fixed(name: &'static str, type_id: u32, element_size: u32, capacity: u32) -> FieldSpec {
    FieldSpec { name, type_id, element_size, capacity, string_capacity: 0, refer: None, nested: None }
}
