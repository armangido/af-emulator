//! Check every message layout and macro against the shipped `proto_c2zn.tdr`.

use crate::chat::{CHAT_MACROS, CHAT_SELECTORS, CHAT_SPECS, CHAT_UNIONS, CHAT_VALUE_MACROS};
use crate::daily::{DAILY_MACROS, DAILY_SELECTORS, DAILY_SPECS, DAILY_UNIONS, code::DAILY_ENUM_MACROS};
use crate::ids::MACROS;
use crate::mail::{MAIL_ENUM_MACROS, MAIL_MACROS, MAIL_SPECS};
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

const ZONE_SPECS: &[&[Spec]] = &[
    ALL_SPECS,
    crate::login::LOGIN_SPECS,
    crate::channel::CHANNEL_SPECS,
    crate::room::ROOM_SPECS,
    crate::room::launch::LAUNCH_SPECS,
    crate::room_extras::ROOM_EXTRAS_SPECS,
    crate::player_filters::PLAYER_FILTERS_SPECS,
    crate::clan::CLAN_SPECS,
    crate::clan::CLAN2_SPECS,
    crate::clan_extra::EXTRA_SPECS,
    crate::clan_groups::GROUPS_SPECS,
    crate::expiry::EXPIRY_SPECS,
    crate::friend::FRIEND_SPECS,
    crate::friend::ONLINE_CLAN_SPECS,
    crate::teams::TEAMS_SPECS,
    crate::settings::SETTINGS_SPECS,
    crate::mission::MISSION_SPECS,
    crate::match_results::MATCH_RESULTS_SPECS,
    crate::zn2ds::SCOREBOARD_SPECS,
    crate::matchmodes::MATCHMODES_SPECS,
    crate::records::RECORDS_SPECS,
    MAIL_SPECS,
    crate::mail::FRIEND_BLOB_SPECS,
    crate::achievement::ACHIEVEMENT_SPECS,
];

const ZONE_MACROS: &[&[(&str, i32)]] = &[
    MACROS,
    crate::login::LOGIN_MACROS,
    crate::channel::CHANNEL_MACROS,
    crate::room::ROOM_MACROS,
    crate::room::launch::LAUNCH_MACROS,
    crate::room_extras::ROOM_EXTRAS_MACROS,
    crate::player_filters::PLAYER_FILTERS_MACROS,
    crate::player_filters::SEARCH_MACROS,
    crate::room_extras::ROOM_EXTRAS_ENUM_MACROS,
    crate::clan::CLAN_MACROS,
    crate::clan::CLAN2_MACROS,
    crate::clan::CLAN_CONFIRM_MACROS,
    crate::clan::CLAN_ENUM_MACROS,
    crate::clan_extra::EXTRA_MACROS,
    crate::clan_groups::GROUPS_MACROS,
    crate::clan_groups::ENUM_MACROS,
    crate::clan_groups::STORE_MACROS,
    crate::clan_extra::EXTRA_ENUM_MACROS,
    crate::clan_extra::UPDATE_MACROS,
    crate::expiry::EXPIRY_MACROS,
    crate::friend::FRIEND_MACROS,
    crate::friend::ONLINE_CLAN_MACROS,
    crate::teams::TEAMS_MACROS,
    crate::teams::TEAM_VALUES,
    crate::friend::FRIEND_ENUM_MACROS,
    crate::settings::SETTINGS_MACROS,
    crate::settings::SETTINGS_VALUES,
    crate::settings::enums::SETTINGS_VALUES,
    crate::mission::MISSION_MACROS,
    crate::mission::MISSION_ENUM_MACROS,
    crate::match_results::MATCH_RESULTS_MACROS,
    crate::zn2ds::SCOREBOARD_MACROS,
    crate::zn2ds::PVP_MACROS,
    crate::matchmodes::MATCHMODES_MACROS,
    crate::matchmodes::codes::MATCHMODES_VALUES,
    crate::records::RECORDS_MACROS,
    crate::records::TRAINING_MACROS,
    MAIL_MACROS,
    MAIL_ENUM_MACROS,
    crate::achievement::ACHIEVEMENT_MACROS,
    crate::achievement::ACHIEVEMENT_ENUM_MACROS,
];

/// Zone protocol (`proto_c2zn.tdr`).
pub fn verify_against(lib: &Metalib) -> Report {
    let mut rep = verify_sets(lib, ZONE_SPECS, ZONE_MACROS);
    let unions = verify_sets(lib, &[CHAT_SPECS, DAILY_SPECS], &[CHAT_MACROS, CHAT_VALUE_MACROS, DAILY_MACROS, DAILY_ENUM_MACROS]);
    rep.structs_checked += unions.structs_checked;
    rep.fields_checked += unions.fields_checked;
    rep.macros_checked += unions.macros_checked;
    rep.problems.extend(unions.problems);
    for &(owner, field, selector) in CHAT_SELECTORS.iter().chain(DAILY_SELECTORS) {
        let actual = lib.struct_meta(owner)
            .and_then(|s| s.fields.iter().find(|f| f.name == field))
            .and_then(|f| f.selector.as_deref());
        if actual != Some(selector) {
            rep.problems.push(format!("{owner}.{field}: union selector metalib={actual:?} server={selector}"));
        }
    }
    let pvp = crate::zn2ds::PVP;
    for (union, arm) in [("StatisReport", "PVPStatisReport"), ("ZN2CEndMatchStatis", "ZN2CPVPStatis")] {
        if !lib.struct_meta(union).is_some_and(|s| s.fields.iter().any(|f| {
            f.nested.as_deref() == Some(arm) && f.union_range == Some((*pvp.start() as u32, *pvp.end() as u32))
        })) {
            rep.problems.push(format!("{union}: missing regular PvP range for {arm}"));
        }
    }
    let selector = lib.struct_meta("ZN2C_NtfEndMatch")
        .and_then(|s| s.fields.iter().find(|f| f.name == "Statis"))
        .and_then(|f| f.selector.as_deref());
    if selector != Some("MatchType") {
        rep.problems.push("ZN2C_NtfEndMatch.Statis must select on MatchType".into());
    }
    rep
}

/// Separate PH v8 library. The command macro and the selected body must agree.
pub fn verify_zn2ds_against(lib: &Metalib) -> Report {
    use crate::zn2ds::*;
    let mut report = verify_sets(lib, &[ZN2DS_SPECS], &[ZN2DS_MACROS, FORWARD_MACROS]);
    use crate::{Message, TdrStruct};
    for (cmd, body) in [
        (GameReportNotify::CMD, GameReportNotify::SPEC.name),
        (SyncPlayerInfoReq::CMD, SyncPlayerInfoReq::SPEC.name),
        (SyncPlayerInfoRes::CMD, SyncPlayerInfoRes::SPEC.name),
    ] {
        if !lib.struct_meta("ZN2DSPkgBody").is_some_and(|s| {
            s.fields.iter().any(|f| f.union_case == Some(u32::from(cmd)) && f.nested.as_deref() == Some(body))
        }) {
            report.problems.push(format!("ZN2DSPkgBody: missing {body} for {cmd}"));
        }
    }
    report
}

/// Zone-list protocol (`proto_c2geo.tdr`).
pub fn verify_geo_against(lib: &Metalib) -> Report {
    verify_sets(lib, &[crate::geo::GEO_SPECS], &[crate::geo::GEO_MACROS])
}

/// The v8 DSDSMPkg union is selected by the nested Head.Cmd.
pub fn verify_ds2dsm_against(lib: &Metalib) -> Report {
    use crate::ds2dsm::*;
    use crate::{Message, TdrStruct};
    let mut rep = verify_sets(lib, &[DS2DSM_SPECS], &[DS2DSM_MACROS]);
    let root = lib.struct_meta("DSDSMPkg").map(|s| s.fields.as_slice()).unwrap_or_default();
    if root.len() != 2 || root[0].nested.as_deref() != Some("DSDSMPkgHead")
        || root[1].nested.as_deref() != Some("DSDSMPkgBody") || root[1].selector.as_deref() != Some("Cmd")
        || root[1].offset != DSDSMPkgHead::SPEC.native_size
    {
        rep.problems.push("invalid DSDSMPkg head/body selector".into());
    }
    let arms = lib.struct_meta("DSDSMPkgBody").map(|s| s.fields.as_slice()).unwrap_or_default();
    for (cmd, name) in [
        (DSMForwadingPacket::CMD, DSMForwadingPacket::SPEC.name),
        (DSDSMHeartBeat::CMD, DSDSMHeartBeat::SPEC.name),
        (DSM2DSControlInfo::CMD, DSM2DSControlInfo::SPEC.name),
        (ReqUpdateGameSettings::CMD, ReqUpdateGameSettings::SPEC.name),
        (ResUpdateGameSettings::CMD, ResUpdateGameSettings::SPEC.name),
    ] {
        if !arms.iter().any(|f| f.union_case == Some(cmd.into()) && f.nested.as_deref() == Some(name)) {
            rep.problems.push(format!("DSDSMPkgBody missing {cmd} -> {name}"));
        }
    }
    rep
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
    let union = CHAT_UNIONS.iter().chain(DAILY_UNIONS).find_map(|(name, tags)| (*name == spec.name).then_some(*tags));
    let mut offset = 0u32;
    for (i, (want, have)) in spec.fields.iter().zip(&meta.fields).enumerate() {
        rep.fields_checked += 1;
        if let Some(tags) = union {
            if have.union_case != tags.get(i).copied() {
                rep.problems.push(format!("{}.{}: union case metalib={:?} server={:?}", spec.name, want.name, have.union_case, tags.get(i)));
            }
            compare_field(spec.name, want, have, 0, rep);
            continue;
        }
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
                    "ZN2CEndMatchStatis" => 50333,
                    // Chat unions have their own verifier outside ZONE_SPECS.
                    "ChatPkg" => <crate::chat::ChatPkg as crate::TdrStruct>::SPEC.native_size,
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
        let lib = synth(ZONE_SPECS, ZONE_MACROS);
        let rep = verify_sets(&lib, ZONE_SPECS, ZONE_MACROS);
        assert!(rep.ok(), "{:#?}", rep.problems);
        assert_eq!(rep.structs_checked, ZONE_SPECS.iter().map(|s| s.len()).sum::<usize>());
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
