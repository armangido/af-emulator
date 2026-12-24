//! Sparse PH record snapshots. Use the generated reply codec to retain all nested mode,
//! weapon and map fields, including unsigned 64-bit counters. No row means a zero record.
//! The zone replaces the result and identity fields when serving a snapshot.

use crate::{Result, Store, StoreError};
use af_proto::Message;
use rusqlite::{OptionalExtension, params};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_player_records (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    reply_cmd INTEGER NOT NULL,
    body BLOB NOT NULL,
    PRIMARY KEY (uin, reply_cmd)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS rs_local_match (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    mode INTEGER NOT NULL,
    PRIMARY KEY (uin, mode)
) WITHOUT ROWID;
";

impl Store {
    /// One row per completed tutorial. Only the first finish should append to the client's list.
    pub fn finish_local_match(&self, uin: u32, mode: u8) -> Result<bool> {
        let inserted =
            self.conn.execute("INSERT INTO rs_local_match (uin, mode) VALUES (?, ?) ON CONFLICT(uin, mode) DO NOTHING", params![uin, mode])?;
        Ok(inserted != 0)
    }

    pub fn completed_local_modes(&self, uin: u32) -> Result<Vec<u8>> {
        let mut stmt = self.conn.prepare("SELECT mode FROM rs_local_match WHERE uin = ? ORDER BY mode")?;
        let rows = stmt.query_map([uin], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn player_record<M: Message + Default>(&self, uin: u32) -> Result<M> {
        let bytes: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT body FROM rs_player_records WHERE uin = ? AND reply_cmd = ?", params![uin, M::CMD], |r| r.get(0))
            .optional()?;
        match bytes {
            None => Ok(M::default()),
            Some(body) => M::from_bytes(&body).map_err(|e| StoreError::Invalid(format!("{}: {e}", M::SPEC.name))),
        }
    }

    pub fn save_player_record<M: Message>(&self, uin: u32, record: &M) -> Result<()> {
        let body = record.to_bytes().map_err(|e| StoreError::Invalid(format!("{}: {e}", M::SPEC.name)))?;
        self.conn.execute(
            "INSERT INTO rs_player_records (uin, reply_cmd, body) VALUES (?, ?, ?)
             ON CONFLICT(uin, reply_cmd) DO UPDATE SET body = excluded.body",
            params![uin, M::CMD, body],
        )?;
        Ok(())
    }
}
