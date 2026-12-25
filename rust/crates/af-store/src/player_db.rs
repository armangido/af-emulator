//! PH player_db.tdr v8 PlayerInfo and proto_c2zn.tdr v11 PlayerInfo.
//! The zone can allocate an inventory before the client creates an account.
//! Keep the actual A002 event separate from that earlier profile allocation.
//! Old accounts retain their recorded profile creation date. There is no
//! reconstruction of missing history from updated_at or the migration clock.

use crate::{Result, Store};
use rusqlite::{Transaction, params};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_player_creation (
    uin INTEGER PRIMARY KEY REFERENCES player_profiles(uin) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);
";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlayerTimes {
    pub created: Option<i64>,
    pub last_login: Option<i64>,
    pub last_logout: Option<i64>,
}

// GfxMovie_CreateRole.OnCreateRole -> OnlineRequest_CreateAccount.
// OnCreateRoleReturn only advances to role selection on success. Store the
// time in the nickname transaction, never on a failed claim or a rename.
pub(super) fn record_creation(tx: &Transaction<'_>, uin: u32, now: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO rs_player_creation(uin,created_at) VALUES(?,?) ON CONFLICT(uin) DO NOTHING",
        params![uin, now],
    )?;
    Ok(())
}

impl Store {
    /// Read the previous presence before the current profile is published.
    /// TGTaskManager.IsFirstTimeLoginToday distinguishes this from LoginServerTimeSeconds.
    pub fn player_times(&self, uin: u32) -> Result<PlayerTimes> {
        Ok(self.conn.query_row(
            "SELECT CASE WHEN trim(p.nickname) <> ''
                         THEN coalesce(c.created_at, unixepoch(p.created_at)) END,
                    nullif(s.login,0), nullif(s.logout,0)
             FROM player_profiles p
             LEFT JOIN rs_player_creation c USING (uin)
             LEFT JOIN rs_sns_presence s USING (uin)
             WHERE p.uin=?",
            [uin],
            |row| {
                Ok(PlayerTimes {
                    created: row.get(0)?,
                    last_login: row.get(1)?,
                    last_logout: row.get(2)?,
                })
            },
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn legacy(db: &str) -> Connection {
        let conn = Connection::open(db).unwrap();
        for schema in [
            crate::SCHEMA,
            crate::friend::FRIEND_SCHEMA,
            crate::settings::SCHEMA,
        ] {
            conn.execute_batch(schema).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO player_profiles VALUES
             (10001,'Ana',27,1,2,3,'2026-12-24T23:59:58+08:00','ignored'),
             (10002,NULL,0,1,2,3,'2026-12-21T00:00:00Z','ignored'),
             (10003,'Ben',0,1,2,3,'unknown','ignored');
             INSERT INTO player_wallets VALUES (10001,3,4,5,'original');
             INSERT INTO rs_sns_presence VALUES(10001,1798128000,1798128200);
             INSERT INTO rs_sns_privacy VALUES(10001,768);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn migration_preserves_legacy_rows_on_reopen() {
        let old = PlayerTimes {
            created: Some(1798127998),
            last_login: Some(1798128000),
            last_logout: Some(1798128200),
        };
        let db = "file:af_player_db_migration?mode=memory&cache=shared";
        let _keeper = legacy(db);
        let mut store = Store::open(db.as_ref()).unwrap();
        assert_eq!(store.player_times(10001).unwrap(), old);
        assert_eq!(store.player_times(10002).unwrap(), PlayerTimes::default());
        assert_eq!(store.player_times(10003).unwrap(), PlayerTimes::default());
        assert!(!store.claim_nickname_at(10002, "ana", 1798128270).unwrap());
        assert_eq!(store.player_times(10002).unwrap().created, None);
        assert!(store.claim_nickname_at(10002, "Cara", 1798128271).unwrap());
        assert!(!store.claim_nickname_at(10002, "New", 1798128272).unwrap());

        drop(store);
        let store = Store::open(db.as_ref()).unwrap();
        assert_eq!(store.player_times(10002).unwrap().created, Some(1798128271));
        assert_eq!(store.player_times(10001).unwrap(), old);
        assert_eq!(store.sns_privacy(10001).unwrap(), Some(768));
        let player = store.load_player(10001).unwrap().unwrap();
        assert_eq!(player.nickname.as_deref(), Some("Ana"));
        assert_eq!((player.experience, player.wallet.gp), (27, 4));
    }

    #[test]
    fn creation_write_failure_rolls_back_nickname() {
        let mut store = Store::with_connection(legacy(":memory:")).unwrap();
        store
            .conn
            .execute_batch(
                "CREATE TRIGGER fail_creation BEFORE INSERT ON rs_player_creation
             BEGIN SELECT RAISE(ABORT, 'test failure'); END;",
            )
            .unwrap();
        assert!(store.claim_nickname_at(10002, "Cara", 1798128271).is_err());
        assert_eq!(store.nickname_owner("Cara").unwrap(), None);
        assert_eq!(store.player_times(10002).unwrap(), PlayerTimes::default());
    }
}
