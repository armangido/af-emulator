//! Store GIDs are distinct from player-local template GIDs. Preserve the
//! original lifetime, durability and item metadata across custody changes.
use crate::{Result, Store};
use af_game::{PlayerState, Prop};
use af_proto::clan_groups::MAX_CLANSTORE_ROOM_PROP_COUNT;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_clan_room(
 clan INTEGER REFERENCES rs_clan ON DELETE CASCADE, room INTEGER, post INTEGER,
 PRIMARY KEY(clan,room));
CREATE TABLE IF NOT EXISTS rs_clan_stock(
 id INTEGER PRIMARY KEY AUTOINCREMENT, clan INTEGER REFERENCES rs_clan ON DELETE CASCADE,
 room INTEGER, item INTEGER, location INTEGER, durability INTEGER, maximum INTEGER,
 hours INTEGER, validity INTEGER, gain INTEGER, obtained INTEGER, expires INTEGER);
CREATE INDEX IF NOT EXISTS rs_stock_room ON rs_clan_stock(clan,room);
";

pub enum Transfer<'a> {
    Donate { room: u8, prop: &'a Prop },
    Draw { room: u8, stock: &'a Prop },
}
impl Store {
    pub fn room_post(&self, clan: u64, room: u8) -> Result<u8> {
        // INFERRED: no default post in TGWareHouseMappings. Start leader-only.
        Ok(self
            .conn
            .query_row(
                "SELECT post FROM rs_clan_room WHERE clan=? AND room=?",
                params![clan as i64, room],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(1))
    }
    pub fn set_room_post(&mut self, clan: u64, room: u8, post: u8) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO rs_clan_room VALUES(?,?,?)",
            params![clan as i64, room, post],
        )?;
        Ok(())
    }
    pub fn clan_stock(&self, clan: u64, now: i64) -> Result<Vec<(u8, Prop)>> {
        let mut stmt = self.conn.prepare(
            "SELECT room,id,item,location,durability,maximum,hours,validity,gain,obtained,expires
             FROM rs_clan_stock WHERE clan=? AND (expires=0 OR expires>?) ORDER BY id",
        )?;
        Ok(stmt
            .query_map(params![clan as i64, now], |r| {
                Ok((
                    r.get(0)?,
                    Prop {
                        gid: r.get::<_, i64>(1)? as u64,
                        item_id: r.get(2)?,
                        owner_gid: 0,
                        location: r.get(3)?,
                        durability: r.get(4)?,
                        durability_max: r.get(5)?,
                        avail_hours: r.get(6)?,
                        validity: r.get(7)?,
                        gain_type: r.get(8)?,
                        obtained_at: r.get(9)?,
                        expires_at: r.get(10)?,
                        stack: 1,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn move_stock(
        &mut self,
        clan: u64,
        gid: u64,
        old: u16,
        new: u16,
        now: i64,
    ) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE rs_clan_stock SET room=?1
             WHERE clan=?2 AND id=?3 AND room=?4 AND room<>?1 AND (expires=0 OR expires>?5)
             AND (SELECT count(*) FROM rs_clan_stock
                  WHERE clan=?2 AND room=?1 AND (expires=0 OR expires>?5))<?6",
            params![
                new,
                clan as i64,
                gid as i64,
                old,
                now,
                MAX_CLANSTORE_ROOM_PROP_COUNT as i32
            ],
        )? == 1)
    }
    /// Compare the persisted snapshot under the same write lock as both writes.
    /// A stale session must not reintroduce an already donated prop.
    pub fn transfer_stock(
        &mut self,
        clan: u64,
        before: &PlayerState,
        after: &PlayerState,
        action: Transfer<'_>,
        now: i64,
    ) -> Result<bool> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        if before.uin != after.uin
            || self.clan_of(before.uin)?.map(|c| c.0) != Some(clan)
            || self.load_player(before.uin)?.as_ref() != Some(before)
        {
            return Ok(false);
        }
        let stock = self.clan_stock(clan, now)?;
        match action {
            Transfer::Donate { room, prop: p } => {
                if stock.iter().filter(|(id, _)| *id == room).count()
                    >= MAX_CLANSTORE_ROOM_PROP_COUNT
                    || before.prop(p.gid) != Some(p)
                    || after.prop(p.gid).is_some()
                    || !p.in_storage()
                    || p.is_expired(now)
                {
                    return Ok(false);
                }
                tx.execute(
                    "INSERT INTO rs_clan_stock(clan,room,item,location,durability,maximum,
                     hours,validity,gain,obtained,expires) VALUES(?,?,?,?,?,?,?,?,?,?,?)",
                    params![
                        clan as i64,
                        room,
                        p.item_id,
                        p.location,
                        p.durability,
                        p.durability_max,
                        p.avail_hours,
                        p.validity,
                        p.gain_type,
                        p.obtained_at,
                        p.expires_at
                    ],
                )?;
            }
            Transfer::Draw { room, stock: p } => {
                if !stock.iter().any(|(id, s)| *id == room && s == p)
                    || tx.execute(
                        "DELETE FROM rs_clan_stock WHERE id=? AND clan=? AND room=?",
                        params![p.gid as i64, clan as i64, room],
                    )? != 1
                {
                    return Ok(false);
                }
            }
        }
        Self::write_player(&tx, after, &[], "clan-warehouse")?;
        tx.commit()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Clan;
    use af_game::Wallet;
    #[test]
    fn write_failure_rolls_back_warehouse_and_inventory_together() {
        let mut db = Store::in_memory().unwrap();
        let mut state =
            af_game::starter::new_player(10002, 10001, Wallet::default(), -1, 0, |_| 100);
        let clan = db
            .create_clan(
                &Clan {
                    captain_uin: state.uin,
                    name: "Test".into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap()
            .unwrap();
        let bare = state.clone();
        let item = Prop {
            gid: 7,
            item_id: 100001,
            location: 0,
            owner_gid: 0,
            durability: 1,
            durability_max: 2,
            avail_hours: -1,
            validity: 1,
            gain_type: 0,
            obtained_at: 1,
            expires_at: 0,
            stack: 1,
        };
        state.props.push(item.clone());
        db.save_player(&state, &[], "test").unwrap();
        let fail = "CREATE TEMP TRIGGER reject_save BEFORE UPDATE ON player_profiles BEGIN SELECT RAISE(ABORT,'test'); END";
        db.conn.execute_batch(fail).unwrap();
        let donate = || Transfer::Donate {
            room: 1,
            prop: &item,
        };
        assert!(db.transfer_stock(clan, &state, &bare, donate(), 1).is_err());
        assert!(db.clan_stock(clan, 1).unwrap().is_empty());
        assert_eq!(db.load_player(state.uin).unwrap().unwrap(), state);
        db.conn.execute_batch("DROP TRIGGER reject_save").unwrap();
        assert!(db.transfer_stock(clan, &state, &bare, donate(), 1).unwrap());
        db.conn.execute_batch(fail).unwrap();
        let stock = db.clan_stock(clan, 1).unwrap();
        assert!(
            db.transfer_stock(
                clan,
                &bare,
                &state,
                Transfer::Draw {
                    room: 1,
                    stock: &stock[0].1
                },
                1
            )
            .is_err()
        );
        assert_eq!(db.clan_stock(clan, 1).unwrap(), stock);
        assert_eq!(db.load_player(state.uin).unwrap().unwrap(), bare);
    }
}
