//! Start-up: config, protocol check against the game's metalib, catalog, database.

use crate::ZoneService;
use af_catalog::Catalog;
use af_config::{ServerToml, VerifyMode};
use af_store::Store;
use af_tdr::metalib::{Metalib, PH_PROTO_C2ZN_SHA256};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum BootError {
    #[error(transparent)]
    Config(#[from] af_config::ConfigError),
    #[error("protocol check: {0}")]
    Metalib(String),
    #[error("{0} layout mismatch(es) against game protocol files; set game.verify_protocol = \"warn\" to start anyway")]
    Mismatch(usize),
    #[error(transparent)]
    Catalog(#[from] af_catalog::CatalogError),
    #[error(transparent)]
    Store(#[from] af_store::StoreError),
}

/// What `boot` found, for the start-up banner and `af-server check`.
#[derive(Debug, Default)]
pub struct BootReport {
    pub metalib_sha256: Option<String>,
    pub metalib_pinned: bool,
    pub structs_checked: usize,
    pub fields_checked: usize,
    pub macros_checked: usize,
    pub mismatches: Vec<String>,
    pub items: usize,
    pub commodities: usize,
    pub missions: usize,
}

pub fn verify_protocol(cfg: &ServerToml, rep: &mut BootReport) -> Result<(), BootError> {
    if cfg.game.verify_protocol == VerifyMode::Off {
        return Ok(());
    }
    let path = cfg.game.proto_c2zn();
    let lib = Metalib::open(&path).map_err(|e| BootError::Metalib(format!("{}: {e}", path.display())))?;
    let v = af_proto::verify::verify_against(&lib);
    rep.metalib_pinned = lib.sha256 == PH_PROTO_C2ZN_SHA256;
    rep.metalib_sha256 = Some(lib.sha256);
    rep.structs_checked = v.structs_checked;
    rep.fields_checked = v.fields_checked;
    rep.macros_checked = v.macros_checked;
    rep.mismatches = v.problems;
    let geo_path = cfg.game.proto_c2geo();
    let geo = Metalib::open(&geo_path).map_err(|e| BootError::Metalib(format!("{}: {e}", geo_path.display())))?;
    let g = af_proto::verify::verify_geo_against(&geo);
    rep.structs_checked += g.structs_checked;
    rep.fields_checked += g.fields_checked;
    rep.macros_checked += g.macros_checked;
    rep.mismatches.extend(g.problems.into_iter().map(|p| format!("proto_c2geo: {p}")));
    let dsm_path = cfg.game.tdr_dir().join("proto_ds2dsm.tdr");
    if cfg.dsm.enabled || dsm_path.exists() {
        let data = std::fs::read(&dsm_path).map_err(|e| BootError::Metalib(format!("{}: {e}", dsm_path.display())))?;
        let lib = Metalib::parse_ds2dsm(&data).map_err(|e| BootError::Metalib(format!("{}: {e}", dsm_path.display())))?;
        let d = af_proto::verify::verify_ds2dsm_against(&lib);
        rep.structs_checked += d.structs_checked;
        rep.fields_checked += d.fields_checked;
        rep.macros_checked += d.macros_checked;
        rep.mismatches.extend(d.problems.into_iter().map(|p| format!("proto_ds2dsm: {p}")));
    }
    let ds_path = path.with_file_name("proto_zn2ds.tdr");
    if ds_path.exists() {
        let data = std::fs::read(&ds_path).map_err(|e| BootError::Metalib(e.to_string()))?;
        let ds = Metalib::parse_v8(&data).map_err(|e| BootError::Metalib(format!("proto_zn2ds: {e}")))?;
        let report = af_proto::verify::verify_zn2ds_against(&ds);
        rep.structs_checked += report.structs_checked;
        rep.fields_checked += report.fields_checked;
        rep.macros_checked += report.macros_checked;
        rep.mismatches.extend(report.problems.into_iter().map(|p| format!("proto_zn2ds: {p}")));
    }
    if !rep.mismatches.is_empty() && cfg.game.verify_protocol == VerifyMode::Strict {
        return Err(BootError::Mismatch(rep.mismatches.len()));
    }
    Ok(())
}

/// Inspect the configured game files without opening the configured player database.
pub fn inspect_game(cfg: &ServerToml) -> Result<(Catalog, BootReport), BootError> {
    let mut rep = BootReport::default();
    verify_protocol(cfg, &mut rep)?;
    let catalog = Catalog::load_dir(&cfg.game.config_dir())?;
    rep.missions = catalog.missions.tasks.len();
    rep.items = catalog.items.len();
    rep.commodities = catalog.commodities.len();
    Ok((catalog, rep))
}

pub fn boot(config_path: &Path) -> Result<(ZoneService, BootReport), BootError> {
    boot_config(ServerToml::load(config_path)?)
}

/// Verify a deployment without creating or migrating tables in its running database.
pub fn check_in_memory(config_path: &Path) -> Result<(ZoneService, BootReport), BootError> {
    let mut cfg = ServerToml::load(config_path)?;
    cfg.server.database = ":memory:".into();
    boot_config(cfg)
}

fn boot_config(cfg: ServerToml) -> Result<(ZoneService, BootReport), BootError> {
    let (catalog, rep) = inspect_game(&cfg)?;
    let store = Store::open(&cfg.server.database)?;
    Ok((ZoneService::new(cfg, catalog, store), rep))
}
