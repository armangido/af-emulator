//! SQLite persistence using the exact tables of `server/player_db.py`, so the Rust server
//! can open an existing `assaultfire_accounts.sqlite3` and players keep their inventory,
//! wallet and Consumer List history. Every save is one `BEGIN IMMEDIATE` transaction:
//! profile + wallet + full inventory replacement + new money-flow rows commit together.

use af_game::{MoneyFlowRow, PlayerState, Prop, Wallet};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub mod achievement;
pub mod admin;
pub mod clan;
pub mod clan_extra;
pub mod clan_groups;
pub mod clan_warehouse;
pub mod friend;
pub mod mail;
pub mod mission;
pub mod player_db;
mod records;
pub mod zn2ds;
mod daily;
pub use daily::DailyChange;
mod matchmodes;
pub mod settings;
pub use clan::{Clan, ClanMember, ClanRequest};
pub use friend::Contact;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("sqlite: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("stored data invalid: {0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Same DDL as `PlayerDatabase._ensure_schema` (tables this server owns).
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS player_profiles (
    uin INTEGER PRIMARY KEY CHECK (uin >= 10001),
    nickname TEXT,
    experience INTEGER NOT NULL DEFAULT 0 CHECK (experience >= 0),
    current_role_gid INTEGER NOT NULL,
    current_bag_gid INTEGER NOT NULL,
    next_gid INTEGER NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS player_wallets (
    uin INTEGER PRIMARY KEY CHECK (uin >= 10001),
    ap INTEGER NOT NULL CHECK (ap >= 0),
    gp INTEGER NOT NULL CHECK (gp >= 0),
    mp INTEGER NOT NULL CHECK (mp >= 0),
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS player_inventory (
    uin INTEGER NOT NULL CHECK (uin >= 10001),
    gid INTEGER NOT NULL,
    item_id INTEGER NOT NULL,
    owner_gid INTEGER NOT NULL,
    location INTEGER NOT NULL,
    durability INTEGER NOT NULL,
    durability_max INTEGER NOT NULL,
    avail_hours INTEGER NOT NULL,
    validity INTEGER NOT NULL,
    gain_type INTEGER NOT NULL,
    obtained_at INTEGER NOT NULL DEFAULT 0,
    expires_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (uin, gid)
);
CREATE INDEX IF NOT EXISTS idx_player_inventory_uin_item ON player_inventory(uin, item_id);
CREATE TABLE IF NOT EXISTS player_moneyflow (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uin INTEGER NOT NULL CHECK (uin >= 10001),
    occurred_at INTEGER NOT NULL CHECK (occurred_at >= 0),
    money_type INTEGER NOT NULL CHECK (money_type BETWEEN 1 AND 3),
    number INTEGER NOT NULL,
    current_balance INTEGER NOT NULL CHECK (current_balance >= 0),
    reason INTEGER NOT NULL CHECK (reason BETWEEN 0 AND 255),
    details TEXT NOT NULL DEFAULT '',
    commodity_ids TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL,
    FOREIGN KEY (uin) REFERENCES player_profiles(uin) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_player_moneyflow_uin_id ON player_moneyflow(uin, id);
";

pub struct Store {
    conn: Connection,
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// UTC wall clock as an ISO 8601 string at second precision.
fn utc_now_iso() -> String {
    let secs = unix_now();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}+00:00", rem / 3600, (rem % 3600) / 60, rem % 60)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent()
            && !dir.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(dir);
        }
        Self::with_connection(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::with_connection(Connection::open_in_memory()?)
    }

    fn with_connection(conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(SCHEMA)?;
        conn.execute_batch(clan::CLAN_SCHEMA)?;
        clan_extra::initialize(&conn)?;
        conn.execute_batch(clan_groups::SCHEMA)?;
        conn.execute_batch(clan_warehouse::SCHEMA)?;
        conn.execute_batch(friend::FRIEND_SCHEMA)?;
        conn.execute_batch(achievement::SCHEMA)?;
        conn.execute_batch(mail::MAIL_SCHEMA)?;
        conn.execute_batch(admin::ADMIN_SCHEMA)?;
        conn.execute_batch(mission::SCHEMA)?;
        conn.execute_batch(records::SCHEMA)?;
        conn.execute_batch(zn2ds::SCHEMA)?;
        conn.execute_batch(daily::SCHEMA)?;
        conn.execute_batch(matchmodes::SCHEMA)?;
        conn.execute_batch(settings::SCHEMA)?;
        conn.execute_batch(player_db::SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn load_player(&self, uin: u32) -> Result<Option<PlayerState>> {
        let profile = self
            .conn
            .query_row(
                "SELECT nickname, experience, current_role_gid, current_bag_gid, next_gid FROM player_profiles WHERE uin = ?",
                [uin],
                |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?)),
            )
            .optional()?;
        let Some((nickname, experience, role, bag, next_gid)) = profile else { return Ok(None) };
        let wallet = self
            .conn
            .query_row("SELECT ap, gp, mp FROM player_wallets WHERE uin = ?", [uin], |r| {
                Ok(Wallet { ap: clamp_u32(r.get(0)?), gp: clamp_u32(r.get(1)?), mp: clamp_u32(r.get(2)?) })
            })
            .optional()?
            .unwrap_or_default();
        let mut stmt = self.conn.prepare(
            "SELECT gid, item_id, owner_gid, location, durability, durability_max, avail_hours, validity, gain_type, obtained_at, expires_at,
                    COALESCE(s.quantity, 1)
             FROM player_inventory p LEFT JOIN rs_prop_stacks s USING(uin,gid) WHERE p.uin = ? ORDER BY p.rowid",
        )?;
        let props = stmt
            .query_map([uin], |r| {
                Ok(Prop {
                    gid: r.get::<_, i64>(0)? as u64,
                    item_id: r.get::<_, i64>(1)? as i32,
                    owner_gid: r.get::<_, i64>(2)? as u64,
                    // Python stores the unsigned byte (255 for -1); both read back as the same i8.
                    location: r.get::<_, i64>(3)? as u8 as i8,
                    durability: r.get::<_, i64>(4)? as i32,
                    durability_max: r.get::<_, i64>(5)? as i32,
                    avail_hours: r.get::<_, i64>(6)? as i32,
                    validity: r.get::<_, i64>(7)? as i32,
                    gain_type: r.get::<_, i64>(8)? as u8,
                    obtained_at: r.get(9)?,
                    expires_at: r.get(10)?,
                    stack: r.get(11)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Some(PlayerState {
            uin,
            nickname: nickname.filter(|n| !n.trim().is_empty()),
            experience: experience.clamp(0, i64::from(i32::MAX)) as i32,
            current_role_gid: role as u64,
            current_bag_gid: bag as u64,
            next_gid: next_gid as u64,
            wallet,
            props,
        }))
    }

    /// Persist the whole player state plus new money-flow rows atomically.
    pub fn save_player(&mut self, st: &PlayerState, moneyflow: &[MoneyFlowRow], reason: &str) -> Result<()> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::write_player(&tx, st, moneyflow, reason)?;
        tx.commit()?;
        Ok(())
    }

    fn write_player(tx: &Transaction<'_>, st: &PlayerState, moneyflow: &[MoneyFlowRow], reason: &str) -> Result<()> {
        if st.uin < 10001 {
            return Err(StoreError::Invalid(format!("uin {} below 10001", st.uin)));
        }
        let now = utc_now_iso();
        tx.execute(
            "INSERT INTO player_profiles(uin, nickname, experience, current_role_gid, current_bag_gid, next_gid, created_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
             ON CONFLICT(uin) DO UPDATE SET experience=excluded.experience, current_role_gid=excluded.current_role_gid,
                current_bag_gid=excluded.current_bag_gid, next_gid=excluded.next_gid, updated_at=excluded.updated_at",
            params![st.uin, st.nickname, st.experience.max(0), st.current_role_gid as i64, st.current_bag_gid as i64, st.next_gid as i64, now],
        )?;
        tx.execute(
            "INSERT INTO player_wallets(uin, ap, gp, mp, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(uin) DO UPDATE SET ap=excluded.ap, gp=excluded.gp, mp=excluded.mp, updated_at=excluded.updated_at",
            params![st.uin, st.wallet.ap, st.wallet.gp, st.wallet.mp, now],
        )?;
        tx.execute("DELETE FROM player_inventory WHERE uin = ?", [st.uin])?;
        {
            let mut ins = tx.prepare(
                "INSERT INTO player_inventory(uin, gid, item_id, owner_gid, location, durability, durability_max, avail_hours, validity, gain_type, obtained_at, expires_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            for p in &st.props {
                ins.execute(params![
                    st.uin,
                    p.gid as i64,
                    p.item_id,
                    p.owner_gid as i64,
                    p.location as u8, // Python writes location & 0xFF
                    p.durability,
                    p.durability_max,
                    p.avail_hours,
                    p.validity,
                    p.gain_type,
                    p.obtained_at,
                    p.expires_at,
                ])?;
                if p.stack != 1 {
                    tx.execute("INSERT INTO rs_prop_stacks(uin,gid,quantity) VALUES(?,?,?)", params![st.uin, p.gid as i64, p.stack])?;
                }
            }
        }
        Self::save_flow(tx, st.uin, moneyflow, &now)?;
        let meta = format!("{{\"reason\": \"{}\", \"at\": \"{now}\"}}", reason.replace(['"', '\\'], ""));
        tx.execute("INSERT OR REPLACE INTO meta(key, value) VALUES(?, ?)", params![format!("player_state_last_save:{}", st.uin), meta])?;
        Ok(())
    }

    fn save_flow(tx: &rusqlite::Transaction<'_>, uin: u32, moneyflow: &[MoneyFlowRow], now: &str) -> Result<()> {
        {
            let mut ins = tx.prepare(
                "INSERT INTO player_moneyflow(uin, occurred_at, money_type, number, current_balance, reason, details, commodity_ids, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for m in moneyflow {
                let ids = format!("[{}]", m.commodity_ids.iter().map(i32::to_string).collect::<Vec<_>>().join(","));
                ins.execute(params![uin, m.occurred_at.max(0), m.money_type, m.number, m.current, m.reason, m.details, ids, now])?;
            }
        }
        Ok(())
    }

    /// UIN holding `nickname`, compared case-insensitively (Python uses `str.casefold`).
    pub fn nickname_owner(&self, nickname: &str) -> Result<Option<u32>> {
        let want = nickname.trim().to_lowercase();
        let mut stmt = self.conn.prepare("SELECT uin, nickname FROM player_profiles WHERE nickname IS NOT NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (uin, n) = row?;
            if n.trim().to_lowercase() == want {
                return Ok(Some(uin));
            }
        }
        Ok(None)
    }

    /// Claim a first nickname atomically (`claim_nickname(require_unclaimed=True)`): fails when
    /// the profile already has one or another player holds the same name in any case.
    pub fn claim_nickname(&mut self, uin: u32, nickname: &str) -> Result<bool> {
        self.claim_nickname_at(uin, nickname, unix_now())
    }

    pub fn claim_nickname_at(&mut self, uin: u32, nickname: &str, now: i64) -> Result<bool> {
        let nickname = nickname.trim();
        if nickname.is_empty() || nickname.chars().count() > 31 || nickname.contains('\0') {
            return Err(StoreError::Invalid("invalid nickname".into()));
        }
        let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let current: Option<Option<String>> =
            tx.query_row("SELECT nickname FROM player_profiles WHERE uin = ?", [uin], |r| r.get(0)).optional()?;
        let Some(current) = current else {
            return Err(StoreError::Invalid(format!("profile missing for uin={uin}")));
        };
        if current.is_some_and(|c| !c.trim().is_empty()) {
            return Ok(false);
        }
        let want = nickname.to_lowercase();
        let taken = {
            let mut stmt = tx.prepare("SELECT nickname FROM player_profiles WHERE nickname IS NOT NULL AND uin != ?")?;
            let names = stmt.query_map([uin], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            names.iter().any(|n| n.trim().to_lowercase() == want)
        };
        if taken {
            return Ok(false);
        }
        tx.execute("UPDATE player_profiles SET nickname = ?1, updated_at = ?2 WHERE uin = ?3", params![nickname, utc_now_iso(), uin])?;
        player_db::record_creation(&tx, uin, now)?;
        tx.commit()?;
        Ok(true)
    }

    /// Newest `limit` Consumer List rows, oldest first (Python `load_moneyflow`).
    pub fn load_moneyflow(&self, uin: u32, limit: usize) -> Result<Vec<MoneyFlowRow>> {
        let limit = limit.min(5000) as i64;
        let mut stmt = self.conn.prepare(
            "SELECT occurred_at, money_type, number, current_balance, reason, details, commodity_ids FROM (
                SELECT id, occurred_at, money_type, number, current_balance, reason, details, commodity_ids
                FROM player_moneyflow WHERE uin = ? ORDER BY id DESC LIMIT ?) ORDER BY id ASC",
        )?;
        let rows = stmt
            .query_map(params![uin, limit], |r| {
                let ids: String = r.get(6)?;
                Ok(MoneyFlowRow {
                    occurred_at: r.get(0)?,
                    money_type: r.get::<_, i64>(1)? as u8,
                    number: r.get::<_, i64>(2)? as i32,
                    current: clamp_u32(r.get(3)?),
                    reason: r.get::<_, i64>(4)? as u8,
                    details: r.get(5)?,
                    commodity_ids: ids.trim_matches(|c| c == '[' || c == ']').split(',').filter_map(|s| s.trim().parse().ok()).collect(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

fn clamp_u32(v: i64) -> u32 {
    v.clamp(0, i64::from(u32::MAX)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> PlayerState {
        af_game::starter::new_player(10002, 10001, Wallet { ap: 5, gp: 6, mp: 7 }, -1, 0, |_| 100)
    }

    #[test]
    fn save_and_load_roundtrip() {
        let mut s = Store::in_memory().unwrap();
        let st = state();
        assert!(s.load_player(10002).unwrap().is_none());
        s.save_player(&st, &[], "test").unwrap();
        assert_eq!(s.load_player(10002).unwrap().unwrap(), st);
    }

    #[test]
    fn records_survive_store_reopen_and_reject_corrupt_rows() {
        use af_proto::records::ZN2C_ResPlayerPVETimes;
        // A keeper holds this private test database across two independent Store connections.
        let db = "file:af_store_records_test?mode=memory&cache=shared";
        let _keeper = Connection::open(db).unwrap();
        let player = state();
        let uin = player.uin;
        let mut times = ZN2C_ResPlayerPVETimes { sv_times: 5, ..Default::default() };
        {
            let mut s = Store::open(Path::new(db)).unwrap();
            assert!(s.save_player_record(uin, &times).is_err());
            s.save_player(&player, &[], "test").unwrap();
            s.save_player_record(uin, &times).unwrap();
            times.sv_times += 1;
            s.save_player_record(uin, &times).unwrap();
            assert!(s.finish_local_match(uin, 2).unwrap());
        }
        let s = Store::open(Path::new(db)).unwrap();
        assert_eq!(s.player_record::<ZN2C_ResPlayerPVETimes>(uin).unwrap(), times);
        assert_eq!(s.completed_local_modes(uin).unwrap(), vec![2]);
        assert!(!s.finish_local_match(uin, 2).unwrap());
        s.conn.execute("UPDATE rs_player_records SET body = x'01'", []).unwrap();
        assert!(matches!(s.player_record::<ZN2C_ResPlayerPVETimes>(uin), Err(StoreError::Invalid(_))));
        s.conn.execute("DELETE FROM player_profiles WHERE uin = ?", [uin]).unwrap();
        assert_eq!(s.player_record::<ZN2C_ResPlayerPVETimes>(uin).unwrap(), ZN2C_ResPlayerPVETimes::default());
        assert!(s.completed_local_modes(uin).unwrap().is_empty());
    }

    #[test]
    fn location_minus_one_roundtrips_through_python_byte() {
        let mut s = Store::in_memory().unwrap();
        let st = state();
        s.save_player(&st, &[], "test").unwrap();
        let raw: i64 = s.conn.query_row("SELECT location FROM player_inventory WHERE item_id = 300121", [], |r| r.get(0)).unwrap();
        assert_eq!(raw, 255);
        let back = s.load_player(10002).unwrap().unwrap();
        assert_eq!(back.props.iter().find(|p| p.item_id == 300121).unwrap().location, -1);
    }

    #[test]
    fn moneyflow_replays_newest_in_order() {
        let mut s = Store::in_memory().unwrap();
        let st = state();
        let rows: Vec<MoneyFlowRow> = (0..5)
            .map(|i| MoneyFlowRow { occurred_at: i, money_type: 2, number: -(i as i32), current: 10, reason: 2, details: String::new(), commodity_ids: vec![200001, i as i32] })
            .collect();
        s.save_player(&st, &rows, "buy").unwrap();
        let back = s.load_moneyflow(10002, 3).unwrap();
        assert_eq!(back.iter().map(|r| r.occurred_at).collect::<Vec<_>>(), vec![2, 3, 4]);
        assert_eq!(back[0].commodity_ids, vec![200001, 2]);
    }

    #[test]
    fn iso_timestamp_shape() {
        let t = utc_now_iso();
        assert_eq!(t.len(), 25);
        assert!(t.ends_with("+00:00"));
    }
}
