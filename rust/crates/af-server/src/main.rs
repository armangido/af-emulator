//! `af-server` command line.
//!
//! * `af-server check [--config server.toml]` - verify the protocol against the game's
//!   proto_c2zn.tdr and load the catalogs without opening the player database.
//! * `af-server dry-run [--config server.toml]` - run a scripted equip / buy / repair /
//!   extend / drop session for a fresh in-memory player against the real game catalogs.
//! * `af-server serve [--config server.toml]` - run the VERSION, AUTH, DIR, ROLE and ZONE
//!   listeners for the game client, and the web site (registration and admin panel, `[web]`).
//! * `af-server account-create <username> <password> [--config server.toml]` - add a login
//!   account (the same verifiers the Python website registration stores).

use af_proto::ids::{cmd, err, live, location, prop_op};
use af_proto::*;
use af_server::boot::{BootError, BootReport, boot, inspect_game};
use af_server::{ZoneService, ZoneSession};
use af_store::Store;
use af_tdr::frame::{AppFrame, ClientFrame};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut config = PathBuf::from("server.toml");
    let mut sub = "check".to_string();
    let mut positional = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--config" | "-c" => match it.next() {
                Some(p) => config = PathBuf::from(p),
                None => return usage(),
            },
            "check" | "dry-run" | "serve" | "account-create" => sub = a.clone(),
            "-h" | "--help" => return usage(),
            _ if sub == "account-create" => positional.push(a.clone()),
            _ => return usage(),
        }
    }
    if sub == "account-create" {
        return account_create(&config, &positional);
    }
    if sub == "check" {
        let result = if std::env::var_os("AF_CHECK_IN_MEMORY").as_deref() == Some("1".as_ref()) {
            af_server::boot::check_in_memory(&config).map(|(_, rep)| rep)
        } else {
            af_config::ServerToml::load(&config).map_err(BootError::from).and_then(|cfg| inspect_game(&cfg)).map(|(_, rep)| rep)
        };
        return match result {
            Ok(rep) => {
                print_report(&rep);
                if rep.mismatches.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
            }
            Err(e) => {
                eprintln!("af-server: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let (svc, rep) = match boot(&config) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("af-server: {e}");
            return ExitCode::FAILURE;
        }
    };
    print_report(&rep);
    if !rep.mismatches.is_empty() {
        for m in &rep.mismatches {
            eprintln!("protocol mismatch: {m}");
        }
    }
    match sub.as_str() {
        "dry-run" => dry_run(svc),
        "serve" => serve(svc),
        _ => ExitCode::SUCCESS,
    }
}

fn usage() -> ExitCode {
    eprintln!("usage: af-server [check|dry-run|serve] [--config server.toml]");
    eprintln!("       af-server account-create <username> <password> [--config server.toml]");
    ExitCode::from(2)
}

fn serve(svc: ZoneService) -> ExitCode {
    let shared = match af_server::net::Shared::open(svc) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("af-server: {e}");
            return ExitCode::FAILURE;
        }
    };
    let web_cfg = shared.zone.lock().unwrap_or_else(|e| e.into_inner()).cfg.web.clone();
    if web_cfg.enabled {
        let admin = match web_cfg.admin_password() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("af-server: {e}");
                return ExitCode::FAILURE;
            }
        };
        let listener = match af_server::web::bind(&web_cfg) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("af-server: cannot listen on {}:{} for WEB: {e}", web_cfg.bind(), web_cfg.port);
                return ExitCode::FAILURE;
            }
        };
        let web = af_server::web::Web::new(shared.clone(), web_cfg.clone(), admin);
        eprintln!("[af-server] WEB listening on {}:{} ({})", web_cfg.bind(), web_cfg.port, web.summary());
        af_server::web::spawn(web, listener);
    }
    match af_server::net::serve(shared) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("af-server: {e}");
            ExitCode::FAILURE
        }
    }
}

fn account_create(config: &std::path::Path, args: &[String]) -> ExitCode {
    let [user, pass] = args else { return usage() };
    let cfg = match af_config::ServerToml::load(config) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("af-server: {e}");
            return ExitCode::FAILURE;
        }
    };
    let pem = match std::fs::read(&cfg.server.private_key) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("af-server: cannot read private key {}: {e}", cfg.server.private_key.display());
            return ExitCode::FAILURE;
        }
    };
    let made = af_net::sessions::SessionStore::open(&cfg.server.database, &pem).and_then(|s| s.create_account(user, pass));
    match made {
        Ok(a) => {
            println!("account {:?} created with uin {}", a.username, a.uin);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("af-server: {e}");
            ExitCode::FAILURE
        }
    }
}

fn print_report(r: &BootReport) {
    match &r.metalib_sha256 {
        Some(sha) => println!(
            "protocol: proto_c2zn.tdr {sha} ({}) - {} structs, {} fields, {} macros checked, {} mismatch(es)",
            if r.metalib_pinned { "pinned PH build" } else { "different build" },
            r.structs_checked,
            r.fields_checked,
            r.macros_checked,
            r.mismatches.len()
        ),
        None => println!("protocol: check skipped (game.verify_protocol = \"off\")"),
    }
    for m in &r.mismatches {
        println!("  MISMATCH {m}");
    }
    println!("catalog: {} items, {} commodities, {} open missions", r.items, r.commodities, r.missions);
}

fn show(label: &str, frames: &[AppFrame]) {
    println!("== {label}");
    for f in frames {
        let summary = match f.cmd {
            cmd::RES_PROPOPERATION => ResPropOperation::from_bytes(&f.body).map(|m| format!("result={:#06x} {:?}", m.result, m.op)),
            cmd::NTF_PROPOPERATION => NtfPropOperation::from_bytes(&f.body).map(|m| format!("{:?}", m.0)),
            cmd::NTF_PLAYERPROPS => NtfPlayerProps::from_bytes(&f.body).map(|m| format!("props={} last={}", m.props.len(), m.is_last_pkg)),
            cmd::NTF_UPDATEPLAYERPROPERTY => NtfUpdatePlayerProperty::from_bytes(&f.body)
                .map(|m| format!("flag={:#x} reason={} AP={} GP={} MP={} props={:?}", m.update_flag, m.reason, m.tgame_point, m.gold_point, m.month_point, m.props.iter().map(|p| (p.op_type, p.prop.item_id, p.prop.durability, p.prop.availability_hour)).collect::<Vec<_>>())),
            cmd::RES_PROPRENEW => ResPropRenew::from_bytes(&f.body).map(|m| format!("result={:#06x} gids={} TP={} GP={}", m.result, m.prop_gids.len(), m.consume_tp, m.consume_gp)),
            cmd::RES_PROPADDAVAILDPERIOD => ResPropAddAvaildPeriod::from_bytes(&f.body).map(|m| format!("result={:#06x} hours={} TP={} GP={} MP={}", m.result, m.available_hour, m.consume_tp, m.consume_gp, m.consume_mp)),
            cmd::RES_BUYCOMMODITY => ResBuyCommodity::from_bytes(&f.body).map(|m| format!("result={:#06x} TP={} GP={} MP={} items={:?}", m.result, m.consume_tp, m.consume_gp, m.consume_mp, m.commodities.iter().map(|c| (c.commodity_id, c.props.iter().map(|p| (p.item_id, p.avail_hour)).collect::<Vec<_>>())).collect::<Vec<_>>())),
            cmd::RES_DROPPROP => ResDropProp::from_bytes(&f.body).map(|m| format!("result={:#06x} item={}", m.result, m.item_id)),
            cmd::NTF_MONEYFLOW => NtfMoneyFlow::from_bytes(&f.body).map(|m| format!("{:?}", m.records.iter().map(|r| (r.money_type, r.number, r.current, r.reason)).collect::<Vec<_>>())),
            _ => Ok(String::new()),
        };
        println!("   {:#06x} {:>4}B {}", f.cmd, f.body.len(), summary.unwrap_or_else(|e| format!("DECODE ERROR {e}")));
    }
}

fn send<M: Message>(svc: &mut ZoneService, s: &mut ZoneSession, label: &str, m: &M) -> Vec<AppFrame> {
    let frame = ClientFrame { seq: 1, frame: m.frame().expect("encode request") };
    let raw = frame.encode().expect("encode frame");
    let parsed = ClientFrame::decode(&raw).expect("decode frame");
    let out = svc.handle(s, &parsed).unwrap_or_else(|e| panic!("{label}: {e}"));
    show(label, &out);
    out
}

fn result_of(frames: &[AppFrame]) -> u16 {
    frames.first().map_or(0, |f| u16::from_be_bytes([f.body[0], f.body[1]]))
}

fn dry_run(mut svc: ZoneService) -> ExitCode {
    svc.store = Store::in_memory().expect("memory db");
    let uin = svc.cfg.player.template_uin;
    let mut s = svc.open_session(uin).expect("session");
    let ids = s.ids;
    let w = |g: u64| ids.to_wire(g);
    show("login", &svc.login_frames(&s).expect("login frames"));
    let (primary, bag1, bag2) = (w(af_game::starter::starter_gid(uin, 4)), w(af_game::starter::starter_gid(uin, 2)), w(af_game::starter::starter_gid(uin, 3)));
    let mut ok = true;
    let op = |o, sub, tgt, loc| ReqPropOperation(PropOperation { operation: o, subject_gid: sub, target_gid: tgt, location: loc });

    ok &= result_of(&send(&mut svc, &mut s, "take off QBS09", &op(prop_op::TAKEOFF, primary, 0, location::BAG))) == err::ZONE_SUCC;
    ok &= result_of(&send(&mut svc, &mut s, "equip QBS09 into Bag 1 (generic Bag slot)", &op(prop_op::EQUIP, primary, bag1, location::BAG))) == err::ZONE_SUCC;
    ok &= result_of(&send(&mut svc, &mut s, "select Bag 2", &op(prop_op::EQUIP, bag2, live::ROOT_OWNER, location::BAG))) == err::ZONE_SUCC;

    // A permanent GP weapon that repairs with GP durability.
    let cat = &svc.catalog;
    let durable = cat.commodities.values().find(|c| {
        c.currency == af_catalog::Currency::Gp
            && c.item_ids.len() == 1
            && c.periods.first() == Some(&-1)
            && cat.item(c.item_ids[0]).is_some_and(|i| i.repair_type == 2 && i.durable_max > 0 && i.droppable)
    });
    // A time-limited MP weapon renewed through its own commodity.
    let timed = cat.commodities.values().find(|c| {
        c.currency == af_catalog::Currency::Mp && c.item_ids.len() == 1 && cat.item(c.item_ids[0]).is_some_and(|i| i.repair_type == 4 && i.repair_price == c.id)
    });
    let (Some(durable), Some(timed)) = (durable.cloned(), timed.cloned()) else {
        println!("catalog has no suitable test commodities");
        return ExitCode::FAILURE;
    };
    println!("test commodities: durable {} '{}' {:?}, timed {} '{}' {:?}/{:?}", durable.id, durable.name, durable.prices, timed.id, timed.name, timed.prices, timed.periods);

    let buy = |c: &af_catalog::Commodity, pay| ReqBuyCommodity {
        buy_type: 1,
        consignee: u64::from(uin),
        commodities: vec![ShopCommodity { commodity_id: c.id, price_index: 0, price: 0, voucher_id: 0 }],
        pay_type: pay,
        ..Default::default()
    };
    let out = send(&mut svc, &mut s, "buy durable weapon", &buy(&durable, live::PAY_GP));
    ok &= result_of(&out) == err::SHOP_SUCC;
    let gun = ResBuyCommodity::from_bytes(&out[0].body).ok().and_then(|r| r.commodities.first().and_then(|c| c.props.first().map(|p| p.gid)));
    let Some(gun) = gun else {
        println!("purchase failed");
        return ExitCode::FAILURE;
    };
    if let Some(p) = s.state.prop_mut(s.ids.to_canonical(gun)) {
        p.durability /= 2; // simulate wear
    }
    ok &= result_of(&send(&mut svc, &mut s, "repair it (A50B)", &ReqPropRenew { prop_gids: vec![gun] })) == err::SHOP_SUCC;
    ok &= result_of(&send(&mut svc, &mut s, "repair at full durability is free (A50B)", &ReqPropRenew { prop_gids: vec![gun] })) == err::SHOP_SUCC;

    let out = send(&mut svc, &mut s, "buy time-limited weapon", &buy(&timed, live::PAY_MP));
    ok &= result_of(&out) == err::SHOP_SUCC;
    let tgun = ResBuyCommodity::from_bytes(&out[0].body).ok().and_then(|r| r.commodities.first().and_then(|c| c.props.first().map(|p| p.gid))).unwrap_or(0);
    ok &= result_of(&send(&mut svc, &mut s, "durability repair refused for time item (A50B)", &ReqPropRenew { prop_gids: vec![tgun] })) == err::SHOP_CANNOT_RENEW;
    let ext = ReqPropAddAvaildPeriod { prop_gid: tgun, price_index: 0, pay_type: live::PAY_MP, commodity_id: timed.id, ..Default::default() };
    ok &= result_of(&send(&mut svc, &mut s, "extend time-limited weapon (A509)", &ext)) == err::SHOP_SUCC;
    ok &= result_of(&send(&mut svc, &mut s, "drop durable weapon (A363)", &ReqDropProp { prop_gid: gun })) == err::ZONE_SUCC;

    println!("wallet now AP={} GP={} MP={}, props={}", s.state.wallet.ap, s.state.wallet.gp, s.state.wallet.mp, s.state.props.len());
    println!("dry-run {}", if ok { "PASSED" } else { "FAILED" });
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
