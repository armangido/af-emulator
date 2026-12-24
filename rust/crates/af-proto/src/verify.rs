//! Check every message layout and macro against the shipped `proto_c2zn.tdr`.

use crate::ids::MACROS;
use crate::messages::ALL_SPECS;
use crate::{FieldSpec, Spec};
use af_tdr::metalib::{FieldMeta, Metalib};

#[derive(Debug, Default)]
pub struct Report {
    pub structs_checked: usize,
    pub fields_checked: usize,
    pub macros_checked: usize,
    pub problems: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.problems.is_empty()
    }
}

/// Zone protocol (`proto_c2zn.tdr`): inventory, shop and login messages.
pub fn verify_against(lib: &Metalib) -> Report {
    verify_sets(lib, &[ALL_SPECS, crate::login::LOGIN_SPECS, crate::room::ROOM_SPECS, crate::clan::CLAN_SPECS, crate::clan::CLAN2_SPECS, crate::friend::FRIEND_SPECS, crate::achievement::ACHIEVEMENT_SPECS], &[MACROS, crate::login::LOGIN_MACROS, crate::room::ROOM_MACROS, crate::clan::CLAN_MACROS, crate::clan::CLAN2_MACROS, crate::clan::CLAN_CONFIRM_MACROS, crate::clan::CLAN_ENUM_MACROS, crate::friend::FRIEND_MACROS, crate::friend::FRIEND_ENUM_MACROS, crate::achievement::ACHIEVEMENT_MACROS, crate::achievement::ACHIEVEMENT_ENUM_MACROS])
}

/// Zone-list protocol (`proto_c2geo.tdr`).
pub fn verify_geo_against(lib: &Metalib) -> Report {
    verify_sets(lib, &[crate::geo::GEO_SPECS], &[crate::geo::GEO_MACROS])
}

fn verify_sets(lib: &Metalib, specs: &[&[Spec]], macros: &[&[(&str, i32)]]) -> Report {
    let mut rep = Report::default();
    for spec in specs.iter().flat_map(|s| s.iter()) {
        check_struct(lib, spec, &mut rep);
    }
    for (name, expected) in macros.iter().flat_map(|m| m.iter()) {
        rep.macros_checked += 1;
        match lib.macro_value(name) {
            Some(v) if v == *expected => {}
            Some(v) => rep.problems.push(format!("macro {name}: metalib {v:#x}, server {expected:#x}")),
            None => rep.problems.push(format!("macro {name}: missing from metalib")),
        }
    }
    rep
}

fn check_struct(lib: &Metalib, spec: &Spec, rep: &mut Report) {
    rep.structs_checked += 1;
    let Some(meta) = lib.struct_meta(spec.name) else {
        rep.problems.push(format!("{}: struct missing from metalib", spec.name));
        return;
    };
    if meta.native_size != spec.native_size {
        rep.problems.push(format!("{}: native size {} in metalib, {} in server", spec.name, meta.native_size, spec.native_size));
    }
    if meta.fields.len() != spec.fields.len() {
        rep.problems.push(format!("{}: {} fields in metalib, {} in server", spec.name, meta.fields.len(), spec.fields.len()));
    }
    let mut offset = 0u32;
    for (want, have) in spec.fields.iter().zip(&meta.fields) {
        rep.fields_checked += 1;
        compare_field(spec.name, want, have, offset, rep);
        // Offsets advance by a nested struct's native size, not its (host) element size.
        let unit = want.nested.and_then(|n| lib.struct_meta(n)).map_or(want.element_size, |m| m.native_size);
        offset += unit * want.capacity;
    }
}

fn compare_field(owner: &str, want: &FieldSpec, have: &FieldMeta, offset: u32, rep: &mut Report) {
    let mut bad = |what: &str, a: String, b: String| {
        rep.problems.push(format!("{owner}.{}: {what} metalib={a} server={b}", want.name));
    };
    if have.name != want.name {
        bad("name", have.name.clone(), want.name.to_string());
        return;
    }
    if have.type_id != want.type_id {
        bad("type", have.type_id.to_string(), want.type_id.to_string());
    }
    if have.element_size != want.element_size {
        bad("element size", have.element_size.to_string(), want.element_size.to_string());
    }
    if have.capacity != want.capacity {
        bad("capacity", have.capacity.to_string(), want.capacity.to_string());
    }
    if have.string_capacity != want.string_capacity {
        bad("string capacity", have.string_capacity.to_string(), want.string_capacity.to_string());
    }
    if have.offset != offset {
        bad("offset", have.offset.to_string(), offset.to_string());
    }
    if have.refer.as_deref() != want.refer {
        bad("refer", format!("{:?}", have.refer), format!("{:?}", want.refer));
    }
    if have.nested.as_deref() != want.nested {
        bad("nested", format!("{:?}", have.nested), format!("{:?}", want.nested));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_tdr::metalib::synth::{FieldSpec as SynthField, StructSpec, build};

    /// Build a synthetic metalib straight from the server's own specs; it must verify cleanly,
    /// which proves the verifier and the synthetic writer agree on the record geometry.
    fn synth(specs: &[&[Spec]], macros: &[&[(&str, i32)]]) -> Metalib {
        let structs: Vec<StructSpec<'_>> = specs
            .iter()
            .flat_map(|s| s.iter())
            .map(|s| StructSpec {
                name: s.name,
                fields: s
                    .fields
                    .iter()
                    .map(|f| SynthField {
                        name: f.name,
                        type_id: f.type_id,
                        element_size: f.element_size,
                        capacity: f.capacity,
                        string_capacity: f.string_capacity,
                        refer: f.refer,
                        nested: f.nested,
                    })
                    .collect(),
            })
            .collect();
        // Nested types we do not model (e.g. daily-notice `Activity`) still need a header.
        let mut structs = structs;
        let missing: Vec<&str> = structs
            .iter()
            .flat_map(|s| s.fields.iter().filter_map(|f| f.nested))
            .filter(|n| !structs.iter().any(|s| s.name == *n))
            .collect();
        for n in missing {
            if !structs.iter().any(|s| s.name == n) {
                // Native sizes of the unmodelled structs, from proto_c2zn.tdr.
                let capacity = match n {
                    "Activity" => 258,
                    "DetailedMainChnlInfo" => 315,
                    _ => 1,
                };
                let pad = SynthField { name: "Pad", type_id: af_tdr::metalib::ty::U8, element_size: 1, capacity, string_capacity: 0, refer: None, nested: None };
                structs.push(StructSpec { name: n, fields: vec![pad] });
            }
        }
        let all_macros: Vec<(&str, i32)> = macros.iter().flat_map(|m| m.iter().copied()).collect();
        Metalib::parse(&build(&all_macros, &structs)).unwrap()
    }

    /// Build a synthetic metalib straight from the server's own specs; it must verify cleanly,
    /// which proves the verifier and the synthetic writer agree on the record geometry.
    #[test]
    fn specs_verify_against_their_own_synthetic_metalib() {
        let lib = synth(&[ALL_SPECS, crate::login::LOGIN_SPECS, crate::room::ROOM_SPECS, crate::clan::CLAN_SPECS, crate::clan::CLAN2_SPECS, crate::friend::FRIEND_SPECS, crate::achievement::ACHIEVEMENT_SPECS], &[MACROS, crate::login::LOGIN_MACROS, crate::room::ROOM_MACROS, crate::clan::CLAN_MACROS, crate::clan::CLAN2_MACROS, crate::clan::CLAN_CONFIRM_MACROS, crate::clan::CLAN_ENUM_MACROS, crate::friend::FRIEND_MACROS, crate::friend::FRIEND_ENUM_MACROS, crate::achievement::ACHIEVEMENT_MACROS, crate::achievement::ACHIEVEMENT_ENUM_MACROS]);
        let rep = verify_against(&lib);
        assert!(rep.ok(), "{:#?}", rep.problems);
        assert_eq!(rep.structs_checked, ALL_SPECS.len() + crate::login::LOGIN_SPECS.len() + crate::room::ROOM_SPECS.len() + crate::clan::CLAN_SPECS.len() + crate::clan::CLAN2_SPECS.len() + crate::friend::FRIEND_SPECS.len() + crate::achievement::ACHIEVEMENT_SPECS.len());
        let geo = synth(&[crate::geo::GEO_SPECS], &[crate::geo::GEO_MACROS]);
        let rep = verify_geo_against(&geo);
        assert!(rep.ok(), "{:#?}", rep.problems);
    }

    #[test]
    fn detects_a_changed_capacity() {
        let lib = Metalib::parse(&build(
            &[],
            &[StructSpec {
                name: "C2ZN_ReqPropRenew",
                fields: vec![
                    SynthField { name: "Count", type_id: 6, element_size: 2, capacity: 1, string_capacity: 0, refer: None, nested: None },
                    SynthField { name: "PropRenewLst", type_id: 12, element_size: 8, capacity: 50, string_capacity: 0, refer: Some("Count"), nested: None },
                ],
            }],
        ))
        .unwrap();
        let rep = verify_against(&lib);
        assert!(rep.problems.iter().any(|p| p.contains("C2ZN_ReqPropRenew.PropRenewLst: capacity")));
    }
}
