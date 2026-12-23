//! `cargo run -p af-proto --example verify_metalib -- TGame/TDR/proto_c2zn.tdr [TGame/TDR/proto_c2geo.tdr]`
use af_tdr::metalib::{Metalib, PH_PROTO_C2ZN_SHA256};

fn report(label: &str, lib: &Metalib, rep: &af_proto::verify::Report) -> bool {
    println!("{label}: sha256 {}; {} structs, {} macros in file", lib.sha256, lib.structs.len(), lib.macros.len());
    println!("{label}: checked {} structs, {} fields, {} macros", rep.structs_checked, rep.fields_checked, rep.macros_checked);
    for p in &rep.problems {
        println!("MISMATCH {label}: {p}");
    }
    rep.ok()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let zn = args.next().expect("usage: verify_metalib <proto_c2zn.tdr> [proto_c2geo.tdr]");
    let lib = Metalib::open(zn.as_ref()).expect("read proto_c2zn");
    println!("proto_c2zn is {}", if lib.sha256 == PH_PROTO_C2ZN_SHA256 { "the pinned PH build" } else { "a DIFFERENT build" });
    let mut ok = report("proto_c2zn", &lib, &af_proto::verify::verify_against(&lib));
    if let Some(geo) = args.next() {
        let g = Metalib::open(geo.as_ref()).expect("read proto_c2geo");
        ok &= report("proto_c2geo", &g, &af_proto::verify::verify_geo_against(&g));
    }
    std::process::exit(if ok { 0 } else { 1 });
}
