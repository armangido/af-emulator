//! One terminal report per trusted DSM assignment. A new match needs a new lease.
//! This is a local persistence invariant, not a PH anti-cheat protocol.
use crate::{Result, Store, StoreError, utc_now_iso};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_ds_reports (
    ds INTEGER NOT NULL, instance INTEGER NOT NULL, lease INTEGER NOT NULL,
    room INTEGER NOT NULL, digest BLOB NOT NULL,
    PRIMARY KEY(ds,instance,lease,room)
) WITHOUT ROWID;";

/// proto_zn2ds.DSMForwadingPacket identity supplied by the trusted transport.
#[derive(Debug, Copy, Clone, Hash, PartialEq, Eq)]
pub struct DsId {
    pub ds_id: i32,
    pub unique_id: i32,
    pub lease_id: i32,
    pub game_room_key: u64,
}

impl Store {
    pub fn report_digest(&self, ds: DsId) -> Result<Option<[u8; 32]>> {
        Ok(self
            .conn
            .query_row(
                "SELECT digest FROM rs_ds_reports WHERE ds=? AND instance=? AND lease=? AND room=?",
                params![ds.ds_id, ds.unique_id, ds.lease_id, ds.game_room_key as i64],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The closure runs on this same SQLite connection inside BEGIN IMMEDIATE.
    /// Drop rolls back the reservation and every player on any error.
    pub fn settle_report<T, E: From<StoreError>>(
        &self,
        ds: DsId,
        digest: [u8; 32],
        apply: impl FnOnce() -> std::result::Result<T, E>,
    ) -> std::result::Result<Option<T>, E> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate).map_err(StoreError::from)?;
        if let Some(old) = self.report_digest(ds)? {
            if digest == old {
                return Ok(None);
            }
            return Err(StoreError::Invalid("conflicting DS report".into()).into());
        }
        tx.execute(
            "INSERT INTO rs_ds_reports(ds,instance,lease,room,digest) VALUES (?,?,?,?,?)",
            params![ds.ds_id, ds.unique_id, ds.lease_id, ds.game_room_key as i64, digest],
        )
        .map_err(StoreError::from)?;
        let value = apply()?;
        tx.commit().map_err(StoreError::from)?;
        Ok(Some(value))
    }

    // No report arm identifies worn item GIDs. Avoid replacing unrelated inventory.
    pub fn set_match_balances(&self, uin: u32, xp: i32, gp: u32) -> Result<()> {
        if self.conn.is_autocommit() {
            return Err(StoreError::Invalid("missing report transaction".into()));
        }
        let now = utc_now_iso();
        if self.conn.execute(
            "UPDATE player_profiles SET experience=?,updated_at=? WHERE uin=?",
            params![xp, now, uin],
        )? != 1
            || self
                .conn
                .execute("UPDATE player_wallets SET gp=?,updated_at=? WHERE uin=?", params![gp, now, uin])?
                != 1
        {
            return Err(StoreError::Invalid("missing match profile or wallet".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receipt_survives_reopen_and_a_new_lease_is_independent() {
        let db = std::path::Path::new("file:af_ds_report_reopen?mode=memory&cache=shared");
        let _keeper = rusqlite::Connection::open(db).unwrap();
        let id = DsId {
            ds_id: 1,
            unique_id: 2,
            lease_id: 3,
            game_room_key: u64::MAX,
        };
        {
            let store = Store::open(db).unwrap();
            assert_eq!(store.settle_report(id, [1; 32], || Ok::<_, StoreError>(42)).unwrap(), Some(42));
        }
        let store = Store::open(db).unwrap();
        let unexpected = || -> Result<i32> { panic!("duplicate settlement") };
        assert_eq!(store.settle_report(id, [1; 32], unexpected).unwrap(), None);
        assert!(store.settle_report(id, [2; 32], unexpected).is_err());
        let next = DsId { lease_id: 4, ..id };
        assert_eq!(store.settle_report(next, [1; 32], || Ok::<_, StoreError>(7)).unwrap(), Some(7));
    }
}
