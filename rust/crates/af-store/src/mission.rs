//! Ownership and lifetime of TGOnlinePlayerTaskData WIP and done records.
//! A new acceptance always gets a new GUID, including after drop or rollover.
use crate::{Result, Store, StoreError, utc_now_iso};
use af_game::{MoneyFlowRow, Wallet};
use rusqlite::{TransactionBehavior, params};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_missions (
    gid INTEGER PRIMARY KEY AUTOINCREMENT,
    uin INTEGER NOT NULL REFERENCES player_profiles(uin),
    mis_id INTEGER NOT NULL, group_id INTEGER NOT NULL,
    accepted INTEGER NOT NULL, state INTEGER NOT NULL, view INTEGER NOT NULL,
    progress INTEGER NOT NULL DEFAULT 0, seconds INTEGER NOT NULL DEFAULT 0,
    checkpoint INTEGER NOT NULL, claimed INTEGER NOT NULL DEFAULT 0,
    UNIQUE(uin,group_id), UNIQUE(uin,mis_id)
);
CREATE TABLE IF NOT EXISTS rs_mission_finishes (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin),
    mis_id INTEGER NOT NULL, times INTEGER NOT NULL CHECK(times BETWEEN 1 AND 65535),
    finished INTEGER NOT NULL, PRIMARY KEY(uin,mis_id)
);";

#[derive(Clone, Debug)]
pub struct Entry {
    pub gid: u64,
    pub uin: u32,
    pub id: u16,
    pub group: u32,
    pub accepted: i64,
    pub state: u8,
    pub view: u8,
    pub progress: i32,
    pub seconds: i64,
    pub checkpoint: i64,
}

#[derive(Clone, Debug)]
pub struct Finish {
    pub id: u16,
    pub times: u16,
    pub finished: i64,
}

impl Store {
    pub fn missions(&self, uin: u32) -> Result<Vec<Entry>> {
        let mut stmt = self.conn.prepare(
            "SELECT gid,mis_id,group_id,accepted,state,view,progress,seconds,checkpoint
            FROM rs_missions WHERE uin=? ORDER BY gid",
        )?;
        let rows = stmt.query_map([uin], |r| {
            Ok(Entry {
                gid: r.get::<_, i64>(0)? as u64,
                uin,
                id: r.get(1)?,
                group: r.get(2)?,
                accepted: r.get(3)?,
                state: r.get(4)?,
                view: r.get(5)?,
                progress: r.get(6)?,
                seconds: r.get(7)?,
                checkpoint: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn mission_finishes(&self, uin: u32) -> Result<Vec<Finish>> {
        let mut stmt = self
            .conn
            .prepare("SELECT mis_id,times,finished FROM rs_mission_finishes WHERE uin=? ORDER BY mis_id")?;
        let rows = stmt.query_map([uin], |r| {
            Ok(Finish {
                id: r.get(0)?,
                times: r.get(1)?,
                finished: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn accept_mission(&mut self, uin: u32, id: u16, group: u32, now: i64, state: u8, view: u8) -> Result<Entry> {
        let gid = self.conn.query_row(
            "INSERT INTO rs_missions(uin,mis_id,group_id,accepted,state,view,checkpoint)
            VALUES(?1,?2,?3,?4,?5,?6,?4) RETURNING gid",
            params![uin, id, group, now, state, view],
            |r| r.get::<_, i64>(0),
        )?;
        Ok(Entry {
            gid: gid as u64,
            uin,
            id,
            group,
            accepted: now,
            state,
            view,
            progress: 0,
            seconds: 0,
            checkpoint: now,
        })
    }

    pub fn update_mission(&mut self, m: &Entry) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE rs_missions SET state=?,view=?,progress=?,seconds=?,checkpoint=?
            WHERE uin=? AND gid=? AND claimed=0",
            params![m.state, m.view, m.progress, m.seconds, m.checkpoint, m.uin, m.gid as i64],
        )?;
        if changed != 1 {
            return Err(StoreError::Invalid("stale mission".into()));
        }
        Ok(())
    }

    pub fn remove_mission(&mut self, m: &Entry) -> Result<()> {
        self.conn.execute(
            "DELETE FROM rs_missions WHERE uin=? AND gid=? AND state=?",
            params![m.uin, m.gid as i64, m.state],
        )?;
        Ok(())
    }

    /// Mark the specific accepted attempt, credit the wallet and record the consumer
    /// list and completion in one transaction. Reject replay and a stale session wallet.
    pub fn finish_mission(
        &mut self,
        m: &Entry,
        done_state: Option<u8>,
        now: i64,
        old: Wallet,
        new: Wallet,
        rows: &[MoneyFlowRow],
    ) -> Result<Option<Finish>> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "UPDATE rs_missions SET claimed=1,state=? WHERE uin=? AND gid=? AND mis_id=?
            AND state=? AND progress=? AND claimed=0",
            params![done_state.unwrap_or(m.state), m.uin, m.gid as i64, m.id, m.state, m.progress],
        )? != 1
        {
            return Ok(None);
        }
        if done_state.is_none() {
            tx.execute("DELETE FROM rs_missions WHERE gid=? AND uin=?", params![m.gid as i64, m.uin])?;
        }
        let stamp = utc_now_iso();
        if tx.execute(
            "UPDATE player_wallets SET ap=?,gp=?,mp=?,updated_at=? WHERE uin=? AND ap=? AND gp=? AND mp=?",
            params![new.ap, new.gp, new.mp, stamp, m.uin, old.ap, old.gp, old.mp],
        )? != 1
        {
            return Ok(None);
        }
        Self::save_flow(&tx, m.uin, rows, &stamp)?;
        let times = tx.query_row(
            "INSERT INTO rs_mission_finishes(uin,mis_id,times,finished) VALUES(?,?,1,?)
            ON CONFLICT(uin,mis_id) DO UPDATE SET times=times+1,finished=excluded.finished RETURNING times",
            params![m.uin, m.id, now],
            |r| r.get(0),
        )?;
        tx.commit()?;
        Ok(Some(Finish {
            id: m.id,
            times,
            finished: now,
        }))
    }
}
