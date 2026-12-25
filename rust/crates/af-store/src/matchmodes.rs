//! PH HappyPoint is separate from AP/GP/MP (TGOnlinePlayerData.HappyPoint).

use crate::{Result, Store, utc_now_iso};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_happy_points (
    uin INTEGER PRIMARY KEY REFERENCES player_profiles(uin) ON DELETE CASCADE,
    balance INTEGER NOT NULL CHECK (balance BETWEEN 0 AND 2147483647)
);";

impl Store {
    // NOT DERIVED: no initial grant or recharge schedule. An absent row has no spendable balance.
    pub fn happy_points(&self, uin: u32) -> Result<i32> {
        Ok(self
            .conn
            .query_row("SELECT balance FROM rs_happy_points WHERE uin=?", [uin], |r| r.get(0))
            .optional()?
            .unwrap_or(0))
    }

    /// Trusted balance import. No client command can set this value.
    pub fn set_happy_points(&self, uin: u32, points: i32) -> Result<()> {
        self.conn.execute(
            "INSERT INTO rs_happy_points(uin,balance) VALUES (?,?) ON CONFLICT(uin) DO UPDATE SET balance=excluded.balance",
            params![uin, points],
        )?;
        Ok(())
    }

    /// GfxMovie_HappyMatch.InitHappyPointExchange and OnHappyPointExchangeExperience.
    /// One transaction prevents a failed XP write from destroying points.
    pub fn exchange_happy_points(&mut self, uin: u32, amount: u32) -> Result<Option<(i32, i32)>> {
        use af_proto::matchmodes::codes::*;
        let xp = match amount {
            n if n == EM_HappyPoint_10000 as u32 => EM_ToExp_10000,
            n if n == EM_HappyPoint_30000 as u32 => EM_ToExp_30000,
            n if n == EM_HappyPoint_100000 as u32 => EM_ToExp_100000,
            _ => return Err(crate::StoreError::Invalid("unknown Happy Point tier".into())),
        };
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "UPDATE rs_happy_points SET balance=balance-? WHERE uin=? AND balance>=?",
            params![amount, uin, amount],
        )? == 0
        {
            return Ok(None);
        }
        let balance = tx.query_row("SELECT balance FROM rs_happy_points WHERE uin=?", [uin], |r| r.get(0))?;
        let experience = tx.query_row(
            "UPDATE player_profiles SET experience=experience+?, updated_at=? WHERE uin=? RETURNING experience",
            params![xp, utc_now_iso(), uin],
            |r| r.get::<_, i32>(0),
        )?;
        tx.commit()?;
        Ok(Some((balance, experience)))
    }
}
