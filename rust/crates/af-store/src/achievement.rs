//! Store authoritative counters separately from the first completion of each stage.
use crate::{Result, Store};
use af_game::PlayerState;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use std::collections::BTreeMap;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_achievement_progress (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    id INTEGER NOT NULL, total INTEGER NOT NULL,
    PRIMARY KEY(uin,id)
);
CREATE TABLE IF NOT EXISTS rs_achievement_history (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    id INTEGER NOT NULL, level INTEGER NOT NULL, completed_at INTEGER NOT NULL,
    PRIMARY KEY(uin,id,level)
);
CREATE TABLE IF NOT EXISTS rs_achievement_claim (
    uin INTEGER PRIMARY KEY REFERENCES player_profiles(uin) ON DELETE CASCADE,
    level INTEGER NOT NULL CHECK(level BETWEEN 1 AND 32), claimed_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS rs_player_card (
    uin INTEGER PRIMARY KEY REFERENCES player_profiles(uin) ON DELETE CASCADE,
    card_id INTEGER NOT NULL
);
";

#[derive(Default)]
pub struct Progress {
    pub totals: BTreeMap<u32, u32>,
    pub completed: BTreeMap<(u32, u8), i64>,
}

impl Store {
    pub fn achievement_progress(&self, uin: u32) -> Result<Progress> {
        let mut progress = Progress::default();
        let mut stmt = self.conn.prepare("SELECT id,total FROM rs_achievement_progress WHERE uin=?")?;
        for row in stmt.query_map([uin], |r| Ok((r.get(0)?, r.get(1)?)))? {
            let (id, total) = row?;
            progress.totals.insert(id, total);
        }
        let mut stmt = self.conn.prepare("SELECT id,level,completed_at FROM rs_achievement_history WHERE uin=?")?;
        for row in stmt.query_map([uin], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))? {
            let (key, date) = row?;
            progress.completed.insert(key, date);
        }
        Ok(progress)
    }

    /// A replayed settlement may neither reduce a total nor change a completion date.
    /// Return only newly inserted levels, so a replay emits no duplicate notices.
    pub fn advance_achievement(&self, uin: u32, id: u32, total: u32, levels: &[u8], now: i64) -> Result<Vec<u8>> {
        // Join the existing match transaction when settling all players together.
        let tx = self.conn.is_autocommit()
            .then(|| rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)).transpose()?;
        self.conn.execute(
            "INSERT INTO rs_achievement_progress(uin,id,total) VALUES(?,?,?)
                    ON CONFLICT(uin,id) DO UPDATE SET total=MAX(total,excluded.total)",
            params![uin, id, total],
        )?;
        let mut new = Vec::new();
        for &level in levels {
            if self.conn.execute(
                "INSERT INTO rs_achievement_history(uin,id,level,completed_at) VALUES(?,?,?,?)
                           ON CONFLICT(uin,id,level) DO NOTHING",
                params![uin, id, level, now],
            )? == 1
            {
                new.push(level);
            }
        }
        if let Some(tx) = tx { tx.commit()?; }
        Ok(new)
    }

    pub fn achievement_award_flags(&self, uin: u32) -> Result<u32> {
        let level: Option<u8> =
            self.conn.query_row("SELECT level FROM rs_achievement_claim WHERE uin=?", [uin], |r| r.get(0)).optional()?;
        Ok(level.map_or(0, |n| 1 << (n - 1)))
    }

    /// The achievement movie disables all claims when any AchAwardFlags bit is set.
    /// Reserve the claim and save all awarded inventory in the same transaction.
    pub fn claim_achievement_award(&mut self, state: &PlayerState, level: u16, now: i64) -> Result<bool> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "INSERT INTO rs_achievement_claim(uin,level,claimed_at) VALUES(?,?,?)
                       ON CONFLICT(uin) DO NOTHING",
            params![state.uin, level, now],
        )? == 0
        {
            return Ok(false);
        }
        Self::write_player(&tx, state, &[], "C011-achievement")?;
        tx.commit()?;
        Ok(true)
    }

    pub fn player_card(&self, uin: u32) -> Result<Option<u32>> {
        Ok(self.conn.query_row("SELECT card_id FROM rs_player_card WHERE uin=?", [uin], |r| r.get(0)).optional()?)
    }

    pub fn set_player_card(&self, uin: u32, card_id: u32) -> Result<()> {
        self.conn.execute(
            "INSERT INTO rs_player_card(uin,card_id) VALUES(?,?)
                           ON CONFLICT(uin) DO UPDATE SET card_id=excluded.card_id",
            params![uin, card_id],
        )?;
        Ok(())
    }

    pub fn has_profile(&self, uin: u32) -> Result<bool> {
        Ok(self.conn.query_row("SELECT EXISTS(SELECT 1 FROM player_profiles WHERE uin=?)", [uin], |r| r.get(0))?)
    }

    /// af_game::debit_rows records spending as negative entries.
    pub fn amount_spent(&self, uin: u32, currency: u8) -> Result<u32> {
        let total: i64 = self.conn.query_row(
            "SELECT COALESCE(-SUM(number),0) FROM player_moneyflow WHERE uin=? AND money_type=? AND number<0",
            params![uin, currency],
            |r| r.get(0),
        )?;
        Ok(total.min(i64::from(u32::MAX)) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_inventory_write_does_not_consume_award() {
        let mut db = Store::in_memory().unwrap();
        let mut state = af_game::starter::new_player(10001, 10001, Default::default(), 72, 1, |_| 0);
        db.save_player(&state, &[], "test").unwrap();
        state.props.push(state.props[0].clone());
        assert!(db.claim_achievement_award(&state, 2, 2).is_err());
        assert_eq!(db.achievement_award_flags(10001).unwrap(), 0);
        state.props.pop();
        assert_eq!(db.load_player(10001).unwrap().unwrap(), state);
        assert!(db.claim_achievement_award(&state, 2, 3).unwrap());
        assert_eq!(db.achievement_award_flags(10001).unwrap(), 2);
        assert!(!db.claim_achievement_award(&state, 1, 4).unwrap());
    }
}
