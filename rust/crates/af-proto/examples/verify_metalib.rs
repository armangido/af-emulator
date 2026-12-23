//! `cargo run -p af-proto --example verify_metalib -- /path/to/TGame/TDR/proto_c2zn.tdr`
use af_tdr::metalib::{Metalib, PH_PROTO_C2ZN_SHA256};

fn main() {
    let path = std::env::args().nth(1).expect("usage: verify_metalib <proto_c2zn.tdr>");
    let lib = Metalib::open(path.as_ref()).expect("read metalib");
    println!("sha256 {} ({})", lib.sha256, if lib.sha256 == PH_PROTO_C2ZN_SHA256 { "pinned PH build" } else { "DIFFERENT build" });
    println!("structs in file {}, macros {}", lib.structs.len(), lib.macros.len());
    let rep = af_proto::verify::verify_against(&lib);
    println!("checked {} structs, {} fields, {} macros", rep.structs_checked, rep.fields_checked, rep.macros_checked);
    for p in &rep.problems {
        println!("MISMATCH {p}");
    }
    std::process::exit(if rep.ok() { 0 } else { 1 });
}
