//! Clan board, role-scoped chat state, credentials and paid changes.
//! The verifier is private to storage. No board, recruit or clan lookup reads it.
use crate::{Result, Store, StoreError, utc_now_iso};
use af_game::{MoneyFlowRow, Wallet};
use rusqlite::{Connection, OptionalExtension, params};

pub(crate) fn initialize(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
CREATE TABLE IF NOT EXISTS rs_clan_mute (
    uin INTEGER PRIMARY KEY REFERENCES rs_clan_member(uin) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS rs_clan_board (
    clan INTEGER PRIMARY KEY REFERENCES rs_clan(id) ON DELETE CASCADE,
    serial INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS rs_clan_message (
    clan INTEGER REFERENCES rs_clan(id) ON DELETE CASCADE,
    serial INTEGER NOT NULL, author INTEGER NOT NULL, nickname TEXT NOT NULL,
    content TEXT NOT NULL, posted INTEGER NOT NULL, PRIMARY KEY (clan,serial)
);
CREATE TABLE IF NOT EXISTS rs_clan_notice_count (
    clan INTEGER PRIMARY KEY REFERENCES rs_clan(id) ON DELETE CASCADE,
    day INTEGER NOT NULL, sent INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS rs_clan_badge (
    gid INTEGER PRIMARY KEY AUTOINCREMENT,
    clan INTEGER NOT NULL REFERENCES rs_clan(id) ON DELETE CASCADE,
    item INTEGER NOT NULL, kind INTEGER NOT NULL, obtained INTEGER NOT NULL,
    packed INTEGER NOT NULL DEFAULT 0, UNIQUE(clan,item)
);",
    )?;
    // Pre-existing databases held text. Replace it once. New writes bind a blob.
    let mut stmt = conn.prepare(
        "SELECT id,safe_code FROM rs_clan WHERE typeof(safe_code)='text' AND safe_code<>''",
    )?;
    let old = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, code) in old {
        conn.execute(
            "UPDATE rs_clan SET safe_code=? WHERE id=? AND safe_code=?",
            params![verifier(&code)?, id, code],
        )?;
    }
    Ok(())
}

// Same PBKDF2 policy as af-net's account store. Empty means no code configured.
fn digest(code: &str, salt: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    pbkdf2::pbkdf2::<hmac::Hmac<sha2::Sha256>>(code.as_bytes(), salt, 600_000, &mut out)
        .expect("valid HMAC key");
    out
}

pub(crate) fn verifier(code: &str) -> Result<Vec<u8>> {
    if code.is_empty() {
        return Ok(vec![]);
    }
    let mut salt = [0; 16];
    getrandom::fill(&mut salt)
        .map_err(|_| StoreError::Invalid("cannot generate clan salt".into()))?;
    Ok([salt.as_slice(), &digest(code, &salt)].concat())
}

#[derive(Default)]
pub struct Board {
    pub serial: i64,
    pub messages: Vec<BoardMessage>,
}
pub struct BoardMessage {
    pub id: u16,
    pub uin: u32,
    pub nickname: String,
    pub content: String,
    pub posted: i64,
}

#[derive(Clone, Copy)]
pub struct Badge {
    pub gid: u64,
    pub item: i32,
    pub kind: u8,
    pub obtained: i64,
    pub packed: bool,
}

pub enum Purchase<'a> {
    Rename(&'a str),
    Expand {
        previous: u16,
        total: u16,
        role: u8,
    },
    Notice {
        day: i32,
        limit: u32,
    },
    Badge {
        item: i32,
        kind: u8,
        now: i64,
        commodity: i32,
    },
}

impl Store {
    pub fn clan_code_matches(&self, id: u64, code: &str) -> Result<bool> {
        let data: Vec<u8> = self.conn.query_row(
            "SELECT CAST(safe_code AS BLOB) FROM rs_clan WHERE id=?",
            [id as i64],
            |r| r.get(0),
        )?;
        if data.is_empty() {
            return Ok(code.is_empty());
        }
        if data.len() != 48 {
            return Ok(false);
        }
        let calculated = digest(code, &data[..16]);
        Ok(calculated
            .iter()
            .zip(&data[16..])
            .fold(0u8, |d, (a, b)| d | (a ^ b))
            == 0)
    }

    pub fn set_clan_code(&mut self, id: u64, code: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE rs_clan SET safe_code=? WHERE id=?",
            params![verifier(code)?, id as i64],
        )?;
        Ok(())
    }

    pub fn mute_clan_member(&mut self, uin: u32, mute: bool) -> Result<()> {
        let sql = if mute {
            "INSERT OR IGNORE INTO rs_clan_mute VALUES (?)"
        } else {
            "DELETE FROM rs_clan_mute WHERE uin=?"
        };
        self.conn.execute(sql, [uin])?;
        Ok(())
    }

    // TDR ClanMsgInfo.MsgID is 16 bit. Keep a monotonic sequence across deletions.
    pub fn post_clan_message(
        &mut self,
        clan: u64,
        uin: u32,
        nickname: &str,
        content: &str,
        now: i64,
        capacity: usize,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        let serial: i64 = tx.query_row(
            "INSERT INTO rs_clan_board VALUES (?,1)
             ON CONFLICT(clan) DO UPDATE SET serial=serial+1 RETURNING serial",
            [clan as i64],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO rs_clan_message VALUES (?,?,?,?,?,?)",
            params![clan as i64, serial, uin, nickname, content, now],
        )?;
        tx.execute(
            "DELETE FROM rs_clan_message WHERE clan=? AND serial<=?",
            params![clan as i64, serial - capacity as i64],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn clan_board(&self, clan: u64) -> Result<Board> {
        let serial = self
            .conn
            .query_row(
                "SELECT serial FROM rs_clan_board WHERE clan=?",
                [clan as i64],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let mut stmt = self.conn.prepare(
            "SELECT serial,author,nickname,content,posted
             FROM rs_clan_message WHERE clan=? ORDER BY serial",
        )?;
        let messages = stmt
            .query_map([clan as i64], |r| {
                Ok(BoardMessage {
                    id: r.get::<_, i64>(0)? as u16,
                    uin: r.get(1)?,
                    nickname: r.get(2)?,
                    content: r.get(3)?,
                    posted: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Board { serial, messages })
    }

    pub fn delete_clan_message(&mut self, clan: u64, id: u16) -> Result<bool> {
        Ok(self.conn.execute(
            "DELETE FROM rs_clan_message WHERE clan=? AND (serial & 65535)=?",
            params![clan as i64, id],
        )? == 1)
    }

    pub fn clan_badges(&self, clan: u64) -> Result<Vec<Badge>> {
        let mut stmt = self.conn.prepare(
            "SELECT gid,item,kind,obtained,packed FROM rs_clan_badge WHERE clan=? ORDER BY gid",
        )?;
        Ok(stmt
            .query_map([clan as i64], |r| {
                Ok(Badge {
                    gid: r.get::<_, i64>(0)? as u64,
                    item: r.get(1)?,
                    kind: r.get(2)?,
                    obtained: r.get(3)?,
                    packed: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn pack_clan_badges(&mut self, clan: u64, items: [i32; 3]) -> Result<()> {
        self.conn.execute(
            "UPDATE rs_clan_badge SET packed=item IN (?,?,?) WHERE clan=?",
            params![items[0], items[1], items[2], clan as i64],
        )?;
        Ok(())
    }

    pub fn notice_count(&self, clan: u64, day: i32) -> Result<u32> {
        Ok(self
            .conn
            .query_row(
                "SELECT sent FROM rs_clan_notice_count WHERE clan=? AND day=?",
                params![clan as i64, day],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }

    /// Commit the clan change, wallet and Consumer List together. A stale
    /// balance or duplicate ownership leaves all three unchanged.
    pub fn buy_for_clan(
        &mut self,
        clan: u64,
        uin: u32,
        purchase: Purchase<'_>,
        before: Wallet,
        after: Wallet,
        flow: &[MoneyFlowRow],
    ) -> Result<bool> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let changed = match purchase {
            Purchase::Rename(name) => tx.execute(
                "UPDATE OR IGNORE rs_clan SET name=? WHERE id=? AND name<>?",
                params![name, clan as i64, name],
            )?,
            // B025 carries the new total. Never spend a quote calculated
            // before another expansion, a role change or a clan departure.
            Purchase::Expand { previous, total, role } => tx.execute(
                "UPDATE rs_clan SET max_members=?1
                 WHERE id=?2 AND max_members=?3 AND max_members<?1 AND dismiss_at=0
                 AND EXISTS(SELECT 1 FROM rs_clan_member
                     WHERE clan_id=?2 AND uin=?4 AND role=?5)",
                params![total, clan as i64, previous, uin, role],
            )?,
            Purchase::Notice { day, limit } => tx.execute(
                "INSERT INTO rs_clan_notice_count VALUES (?1,?2,1)
                ON CONFLICT(clan) DO UPDATE SET day=?2,sent=CASE WHEN day=?2 THEN sent+1 ELSE 1 END
                WHERE day<>?2 OR sent<?3",
                params![clan as i64, day, limit],
            )?,
            Purchase::Badge {
                item, kind, now, ..
            } => tx.execute(
                "INSERT OR IGNORE INTO rs_clan_badge(clan,item,kind,obtained) VALUES (?,?,?,?)",
                params![clan as i64, item, kind, now],
            )?,
        };
        if changed != 1 {
            return Ok(false);
        }
        let now = utc_now_iso();
        let saved = tx.execute(
            "UPDATE player_wallets SET ap=?,gp=?,mp=?,updated_at=?
             WHERE uin=? AND ap=? AND gp=? AND mp=?",
            params![
                after.ap, after.gp, after.mp, now, uin, before.ap, before.gp, before.mp
            ],
        )?;
        if saved != 1 {
            return Ok(false);
        }
        Self::save_flow(&tx, uin, flow, &now)?;
        tx.commit()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Clan;

    #[test]
    fn migrates_legacy_code_once_and_preserves_it_on_unrelated_edits() {
        let mut store = Store::in_memory().unwrap();
        let clan = Clan {
            captain_uin: 10001,
            name: "Team".into(),
            ..Default::default()
        };
        let id = store.create_clan(&clan, 1).unwrap().unwrap();
        store
            .conn
            .execute(
                "UPDATE rs_clan SET safe_code=? WHERE id=?",
                params!["legacy", id as i64],
            )
            .unwrap();
        initialize(&store.conn).unwrap();
        let read = |store: &Store| -> Vec<u8> {
            store
                .conn
                .query_row(
                    "SELECT safe_code FROM rs_clan WHERE id=?",
                    [id as i64],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let stored = read(&store);
        assert_eq!(stored.len(), 48);
        assert!(store.clan_code_matches(id, "legacy").unwrap());
        let mut saved = store.clan(id).unwrap().unwrap();
        saved.post = "Welcome".into();
        store.update_clan(&saved).unwrap();
        initialize(&store.conn).unwrap();
        assert!(read(&store) == stored);
    }
}
