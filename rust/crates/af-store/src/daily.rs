//! Persistence for the behaviors in GfxMovie_NewModeNotice.OnVote,
//! GfxMovie_LotteryUI.GetAreaBulletFromTools and the account card dialogs.
use crate::{Result, Store};
use af_game::{MoneyFlowRow, PlayerState};
use af_proto::daily::VoteStat;
use af_proto::records::ZN2C_ResPlayerPVPRecord;
use rusqlite::{Transaction, TransactionBehavior, params};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_prop_stacks (
    uin INTEGER NOT NULL, gid INTEGER NOT NULL, quantity INTEGER NOT NULL CHECK(quantity > 1),
    PRIMARY KEY(uin,gid),
    FOREIGN KEY(uin,gid) REFERENCES player_inventory(uin,gid) ON DELETE CASCADE
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS rs_mode_votes (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    mode INTEGER NOT NULL CHECK(mode BETWEEN 0 AND 31),
    expected INTEGER NOT NULL CHECK(expected IN (0,1)),
    PRIMARY KEY(uin,mode)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS rs_reward_cards (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    kind INTEGER NOT NULL CHECK(kind BETWEEN 1 AND 4),
    quantity INTEGER NOT NULL CHECK(quantity BETWEEN 0 AND 65535),
    PRIMARY KEY(uin,kind)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS rs_feedback (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    cmd INTEGER NOT NULL, body BLOB NOT NULL
);
";

#[derive(Clone, Copy)]
pub enum DailyChange {
    Inventory,
    WinLoss,
    Cards { kind: u8, before: u16, cost: u16 },
}

impl Store {
    // A005 SV/IF/LD/ATDRewardCard. NOT DERIVED: card earnings or expiration.
    pub fn reward_cards(&self, uin: u32) -> Result<[u16; 4]> {
        let mut cards = [0; 4];
        let mut stmt = self.conn.prepare("SELECT kind,quantity FROM rs_reward_cards WHERE uin=?")?;
        for row in stmt.query_map([uin], |r| Ok((r.get::<_, u16>(0)?, r.get::<_, u16>(1)?)))? {
            let (kind, count) = row?;
            cards[usize::from(kind - 1)] = count;
        }
        Ok(cards)
    }

    /// Import a trusted balance. No client message can set it.
    pub fn set_reward_cards(&self, uin: u32, kind: u8, count: u16) -> Result<()> {
        self.conn.execute(
            "INSERT INTO rs_reward_cards VALUES(?,?,?) ON CONFLICT(uin,kind) DO UPDATE SET quantity=excluded.quantity",
            params![uin, kind, count],
        )?;
        Ok(())
    }

    // GfxMovie_NewModeNotice.OnVote checks Flags.Low, sets the bit even for
    // "not interested", and increments VoteCount.Low only for "expected".
    pub fn mode_vote(&self, uin: u32, mode: u32, expected: bool) -> Result<()> {
        self.conn.execute(
            "INSERT INTO rs_mode_votes VALUES(?,?,?) ON CONFLICT(uin,mode) DO NOTHING",
            params![uin, mode, expected],
        )?;
        Ok(())
    }

    pub fn mode_vote_mask(&self, uin: u32) -> Result<u64> {
        let mut stmt = self.conn.prepare("SELECT mode FROM rs_mode_votes WHERE uin=?")?;
        let mut mask = 0;
        for mode in stmt.query_map([uin], |r| r.get::<_, u32>(0))? {
            mask |= 1_u64 << mode?;
        }
        Ok(mask)
    }

    pub fn mode_counts(&self) -> Result<Vec<VoteStat>> {
        let mut stmt = self
            .conn
            .prepare("SELECT mode,SUM(expected) FROM rs_mode_votes GROUP BY mode ORDER BY mode")?;
        let rows = stmt.query_map([], |r| {
            Ok(VoteStat {
                mode_id: r.get(0)?,
                vote: u64::from(r.get::<_, u32>(1)?),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // INFERRED: retain the validated native payload locally. No routing, sanction or reply.
    pub fn save_feedback(&self, uin: u32, cmd: u16, body: &[u8]) -> Result<()> {
        self.conn
            .execute("INSERT INTO rs_feedback VALUES(?,?,?)", params![uin, cmd, body])?;
        Ok(())
    }

    pub fn ranked_profiles(&self) -> Result<Vec<(u32, String, u32)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT uin,nickname,experience FROM player_profiles WHERE length(trim(nickname))>0")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // Use the same write_player transaction as the shop. A stale session cannot
    // spend an already consumed card or overwrite a concurrent wallet change.
    pub fn commit_daily(
        &mut self,
        before: &PlayerState,
        after: &PlayerState,
        flow: &[MoneyFlowRow],
        change: DailyChange,
    ) -> Result<bool> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let uin = before.uin;
        if after.uin != uin || self.load_player(uin)?.as_ref() != Some(before) {
            return Ok(false);
        }
        if after.nickname != before.nickname {
            let Some(name) = after.nickname.as_deref() else {
                return Ok(false);
            };
            if self.nickname_owner(name)?.is_some() {
                return Ok(false);
            }
            tx.execute("UPDATE player_profiles SET nickname=? WHERE uin=?", params![name, uin])?;
        }
        if let DailyChange::Cards { kind, before, cost } = change
            && (cost == 0
                || cost > before
                || tx.execute(
                    "UPDATE rs_reward_cards SET quantity=quantity-? WHERE uin=? AND kind=? AND quantity=?",
                    params![cost, uin, kind, before],
                )? != 1)
        {
            return Ok(false);
        }
        if matches!(change, DailyChange::WinLoss) {
            // INFERRED: TGOnlineShopData.EquipTheClearWinLose and F305 say PvP
            // wins/losses. Leave draws, totals, kills and all other modes alone.
            let mut r = self.player_record::<ZN2C_ResPlayerPVPRecord>(uin)?;
            r.pvp_record.times_win = 0;
            r.pvp_record.times_lose = 0;
            for mode in r.pvp_record.mode_record.iter_mut().chain(&mut r.pvp_ext1_record.mode_record) {
                mode.times_win = 0;
                mode.times_lose = 0;
            }
            self.save_player_record(uin, &r)?;
        }
        Self::write_player(&tx, after, flow, "daily")?;
        tx.commit()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_game::{Wallet, starter};

    #[test]
    fn failed_save_rolls_back_card_balance_record_name_and_inventory() {
        let mut db = Store::in_memory().unwrap();
        let mut before = starter::new_player(10001, 10001, Wallet::default(), -1, 10, |_| 0);
        before.nickname = Some("Alpha".into());
        db.save_player(&before, &[], "fixture").unwrap();
        db.set_reward_cards(10001, 1, 4).unwrap();
        let mut rec = ZN2C_ResPlayerPVPRecord::default();
        rec.pvp_record.times_win = 3;
        db.save_player_record(10001, &rec).unwrap();
        let mut next = before.clone();
        next.nickname = Some("Other".into());
        next.props.pop();
        db.conn
            .execute_batch("CREATE TRIGGER stop_daily BEFORE INSERT ON player_inventory BEGIN SELECT RAISE(ABORT,'test'); END;")
            .unwrap();
        for kind in [
            DailyChange::WinLoss,
            DailyChange::Cards {
                kind: 1,
                before: 4,
                cost: 3,
            },
        ] {
            assert!(db.commit_daily(&before, &next, &[], kind).is_err());
            assert_eq!(db.load_player(10001).unwrap().unwrap(), before);
            assert_eq!(db.reward_cards(10001).unwrap(), [4, 0, 0, 0]);
            assert_eq!(
                db.player_record::<ZN2C_ResPlayerPVPRecord>(10001)
                    .unwrap()
                    .pvp_record
                    .times_win,
                3
            );
        }
    }

    #[test]
    fn feedback_preserves_the_sender_and_validated_body() {
        let mut db = Store::in_memory().unwrap();
        let player = starter::new_player(10001, 10001, Wallet::default(), -1, 10, |_| 0);
        db.save_player(&player, &[], "fixture").unwrap();
        db.save_feedback(10001, 0xa352, &[2, 1, 0, 1]).unwrap();
        let row: (u32, u16, Vec<u8>) = db
            .conn
            .query_row("SELECT uin,cmd,body FROM rs_feedback", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(row, (10001, 0xa352, vec![2, 1, 0, 1]));
    }
}
