//! PH team state. Match groups (TGOnlineTeamGame) and roster folders
//! (TGOnlineTeamRoom) are independent. Only confirmed groups have positive IDs.
use crate::{Result, Store, clan_extra::verifier};
use af_proto::clan::{ClanSubTeam, clan_role};
use af_proto::clan_groups::*;
use rusqlite::{OptionalExtension, TransactionBehavior, params};

// INFERRED: remove seats and folders with membership. A departing leader
// disbands their group. Disconnect ends temporary participation only.
// Offers are local to this Store and invalidated on code/ownership changes.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_clan_subteam(
 clan INTEGER REFERENCES rs_clan ON DELETE CASCADE, id INTEGER, name TEXT NOT NULL,
 PRIMARY KEY(clan,id));
CREATE TABLE IF NOT EXISTS rs_clan_assignment(
 uin INTEGER PRIMARY KEY REFERENCES rs_clan_member ON DELETE CASCADE, clan INTEGER, team INTEGER,
 FOREIGN KEY(clan,team) REFERENCES rs_clan_subteam ON DELETE CASCADE);
CREATE TABLE IF NOT EXISTS rs_clan_qt(
 clan INTEGER PRIMARY KEY REFERENCES rs_clan ON DELETE CASCADE, room INTEGER, sub INTEGER, last INTEGER);
CREATE TABLE IF NOT EXISTS rs_clan_group(
 clan INTEGER REFERENCES rs_clan ON DELETE CASCADE, id INTEGER, name TEXT NOT NULL COLLATE NOCASE,
 leader INTEGER UNIQUE REFERENCES rs_clan_member ON DELETE CASCADE,
 PRIMARY KEY(clan,id), UNIQUE(clan,name));
CREATE TABLE IF NOT EXISTS rs_clan_seat(
 uin INTEGER PRIMARY KEY REFERENCES rs_clan_member ON DELETE CASCADE,
 clan INTEGER, grp INTEGER, post INTEGER,
 FOREIGN KEY(clan,grp) REFERENCES rs_clan_group ON DELETE CASCADE);
CREATE TEMP TABLE rs_clan_temp(uin INTEGER PRIMARY KEY, leader INTEGER, clan INTEGER);
CREATE TEMP TABLE rs_clan_offer(leader INTEGER, guest INTEGER, temporary INTEGER, PRIMARY KEY(leader,guest));
CREATE TEMP TABLE rs_clan_transfer(clan INTEGER PRIMARY KEY, old INTEGER, receiver INTEGER);
CREATE TEMP TRIGGER rs_clan_depart AFTER DELETE ON main.rs_clan_member BEGIN
 DELETE FROM rs_clan_temp WHERE uin=OLD.uin OR leader=OLD.uin;
 DELETE FROM rs_clan_offer WHERE leader=OLD.uin OR guest=OLD.uin;
 DELETE FROM rs_clan_transfer WHERE old=OLD.uin OR receiver=OLD.uin;
END;
CREATE TEMP TRIGGER rs_clan_rotate AFTER UPDATE OF safe_code,captain_uin ON main.rs_clan BEGIN
 DELETE FROM rs_clan_transfer WHERE clan=OLD.id;
END;
CREATE TEMP TRIGGER rs_clan_disband AFTER DELETE ON main.rs_clan_group BEGIN
 DELETE FROM rs_clan_offer WHERE leader=OLD.leader;
END;
";

#[derive(Debug, Clone)]
pub struct MatchGroup {
    pub clan: u64,
    pub id: u8,
    pub name: String,
    pub leader: u32,
    /// (UIN, ECLANGROUPROLE), captain first.
    pub members: Vec<(u32, u8)>,
}

impl Store {
    pub fn clan_subteams(&self, clan: u64) -> Result<Vec<ClanSubTeam>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,name,count(a.uin) FROM rs_clan_subteam s
             LEFT JOIN rs_clan_assignment a ON s.clan=a.clan AND s.id=a.team
             WHERE s.clan=? GROUP BY id ORDER BY id",
        )?;
        Ok(stmt
            .query_map([clan as i64], |r| {
                Ok(ClanSubTeam {
                    subteam_id: r.get(0)?,
                    subteam_name: r.get(1)?,
                    member_count: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn add_subteam(&mut self, clan: u64, id: u8) -> Result<bool> {
        // NOT DERIVED: create carries no name. Leave empty until ModSubteam.
        Ok(self.conn.execute(
            "INSERT OR IGNORE INTO rs_clan_subteam VALUES(?,?,'')",
            params![clan as i64, id],
        )? == 1)
    }
    pub fn edit_subteam(&mut self, clan: u64, id: u8, name: Option<&str>) -> Result<bool> {
        Ok(match name {
            Some(n) => self.conn.execute(
                "UPDATE rs_clan_subteam SET name=? WHERE clan=? AND id=?",
                params![n, clan as i64, id],
            )?,
            None => self.conn.execute(
                "DELETE FROM rs_clan_subteam WHERE clan=? AND id=?",
                params![clan as i64, id],
            )?,
        } == 1)
    }
    pub fn assign_subteam(&mut self, clan: u64, uin: u32, id: u8) -> Result<bool> {
        if id == 0 {
            self.conn.execute(
                "DELETE FROM rs_clan_assignment WHERE clan=? AND uin=?",
                params![clan as i64, uin],
            )?;
            return Ok(true);
        }
        Ok(self.conn.execute(
            "INSERT OR REPLACE INTO rs_clan_assignment
             SELECT m.uin,s.clan,s.id FROM rs_clan_member m
             JOIN rs_clan_subteam s ON m.clan_id=s.clan
             WHERE m.uin=? AND s.clan=? AND s.id=?",
            params![uin, clan as i64, id],
        )? == 1)
    }
    pub fn clan_qt(&self, clan: u64) -> Result<[i32; 3]> {
        Ok(self
            .conn
            .query_row(
                "SELECT room,sub,last FROM rs_clan_qt WHERE clan=?",
                [clan as i64],
                |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]),
            )
            .optional()?
            .unwrap_or_default())
    }
    pub fn set_clan_qt(&mut self, clan: u64, ids: [i32; 3]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO rs_clan_qt VALUES(?,?,?,?)",
            params![clan as i64, ids[0], ids[1], ids[2]],
        )?;
        Ok(())
    }
    pub fn offer_transfer(&mut self, clan: u64, old: u32, receiver: u32) -> Result<bool> {
        Ok(self.conn.execute(
            "INSERT OR IGNORE INTO rs_clan_transfer VALUES(?,?,?)",
            params![clan as i64, old, receiver],
        )? == 1)
    }
    // TGOnlineTeamData.OnResHandOverTeam changes the old leader to Post_OfficialMember.
    pub fn finish_transfer(
        &mut self,
        clan: u64,
        old: u32,
        receiver: u32,
        code: Option<&str>,
    ) -> Result<bool> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "DELETE FROM rs_clan_transfer WHERE clan=? AND old=? AND receiver=?",
            params![clan as i64, old, receiver],
        )? != 1
        {
            return Ok(false);
        }
        if let Some(code) = code {
            if tx.execute(
                "UPDATE rs_clan SET captain_uin=?,safe_code=?,certified_mail=''
                 WHERE id=? AND captain_uin=?",
                params![receiver, verifier(code)?, clan as i64, old],
            )? != 1
            {
                return Ok(false);
            }
            for (who, post) in [(receiver, clan_role::CAPTAIN), (old, clan_role::PLAYER)] {
                if tx.execute(
                    "UPDATE rs_clan_member SET role=? WHERE uin=? AND clan_id=?",
                    params![post, who, clan as i64],
                )? != 1
                {
                    return Ok(false);
                }
            }
        }
        tx.commit()?;
        Ok(true)
    }
    pub fn clan_disconnect(&mut self, uin: u32) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM rs_clan_temp WHERE uin=?1 OR leader=?1", [uin])?;
        tx.execute(
            "DELETE FROM rs_clan_offer WHERE leader=?1 OR guest=?1",
            [uin],
        )?;
        tx.execute(
            "DELETE FROM rs_clan_transfer WHERE old=?1 OR receiver=?1",
            [uin],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn clan_group_list(&self, clan: u64) -> Result<Vec<(u8, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,name FROM rs_clan_group WHERE clan=? ORDER BY id")?;
        Ok(stmt
            .query_map([clan as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn clan_group(&self, clan: u64, id: u8) -> Result<Option<MatchGroup>> {
        let Some((name, leader)) = self
            .conn
            .query_row(
                "SELECT name,leader FROM rs_clan_group WHERE clan=? AND id=?",
                params![clan as i64, id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
        else {
            return Ok(None);
        };
        let mut stmt = self.conn.prepare(
            "SELECT uin,post FROM rs_clan_seat WHERE clan=? AND grp=? ORDER BY post,uin",
        )?;
        let members = stmt
            .query_map(params![clan as i64, id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(MatchGroup {
            clan,
            id,
            name,
            leader,
            members,
        }))
    }
    pub fn clan_group_of(&self, uin: u32) -> Result<Option<MatchGroup>> {
        if let Some((clan, id)) = self
            .conn
            .query_row(
                "SELECT clan,grp FROM rs_clan_seat WHERE uin=?",
                [uin],
                |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?)),
            )
            .optional()?
        {
            return self.clan_group(clan, id);
        }
        let Some((clan, leader)) = self
            .conn
            .query_row(
                "SELECT clan,leader FROM rs_clan_temp WHERE uin=?",
                [uin],
                |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, u32>(1)?)),
            )
            .optional()?
        else {
            return Ok(None);
        };
        let mut stmt = self
            .conn
            .prepare("SELECT uin FROM rs_clan_temp WHERE leader=? ORDER BY uin=leader DESC,uin")?;
        let members = stmt
            .query_map([leader], |r| {
                let u = r.get(0)?;
                Ok((
                    u,
                    if u == leader {
                        ECLANGROUPROLE_CAPTAIN
                    } else {
                        ECLANGROUPROLE_PLAYER
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(MatchGroup {
            clan,
            id: 0,
            name: String::new(),
            leader,
            members,
        }))
    }
    pub fn invite_group(&mut self, leader: u32, guest: u32, temp: bool) -> Result<bool> {
        let count: u32 = self.conn.query_row(
            "SELECT count(*) FROM rs_clan_offer WHERE leader=?",
            [leader],
            |r| r.get(0),
        )?;
        Ok(count < MAX_CLAN_GROUP_INVITE_COUNT as u32
            && self.conn.execute(
                "INSERT OR IGNORE INTO rs_clan_offer VALUES(?,?,?)",
                params![leader, guest, temp],
            )? == 1)
    }
    pub fn take_group_invite(&mut self, leader: u32, guest: u32, temp: bool) -> Result<bool> {
        Ok(self.conn.execute(
            "DELETE FROM rs_clan_offer WHERE leader=? AND guest=? AND temporary=?",
            params![leader, guest, temp],
        )? == 1)
    }
    pub fn join_group(&mut self, clan: u64, leader: u32, guest: u32, temp: bool) -> Result<bool> {
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let valid: bool = tx.query_row(
            "SELECT count(*)=2 FROM rs_clan_member WHERE clan_id=? AND uin IN (?,?)",
            params![clan as i64, leader, guest],
            |r| r.get(0),
        )?;
        if !valid || self.clan_group_of(guest)?.is_some() {
            return Ok(false);
        }
        let g = self.clan_group_of(leader)?;
        if g.as_ref().is_some_and(|g| {
            g.leader != leader || (g.id == 0) != temp || g.members.len() >= MAX_CLAN_GROUP_MEMBERS
        }) {
            return Ok(false);
        }
        if temp {
            tx.execute(
                "INSERT OR IGNORE INTO rs_clan_temp VALUES(?1,?1,?2)",
                params![leader, clan as i64],
            )?;
            tx.execute(
                "INSERT INTO rs_clan_temp VALUES(?,?,?)",
                params![guest, leader, clan as i64],
            )?;
        } else if let Some(g) = g {
            tx.execute(
                "INSERT INTO rs_clan_seat VALUES(?,?,?,?)",
                params![guest, clan as i64, g.id, ECLANGROUPROLE_PLAYER],
            )?;
        } else {
            return Ok(false);
        }
        tx.execute(
            "DELETE FROM rs_clan_offer WHERE guest=?1 OR leader=?1",
            [guest],
        )?;
        tx.commit()?;
        Ok(true)
    }
    pub fn promote_temp_group(&mut self, g: &MatchGroup, id: u8, name: &str) -> Result<bool> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "INSERT OR IGNORE INTO rs_clan_group VALUES(?,?,?,?)",
            params![g.clan as i64, id, name, g.leader],
        )? != 1
        {
            return Ok(false);
        }
        if tx.execute(
            "INSERT INTO rs_clan_seat
             SELECT uin,clan,?,CASE WHEN uin=leader THEN ? ELSE ? END
             FROM rs_clan_temp WHERE clan=? AND leader=?",
            params![
                id,
                ECLANGROUPROLE_CAPTAIN,
                ECLANGROUPROLE_PLAYER,
                g.clan as i64,
                g.leader
            ],
        )? != g.members.len()
        {
            return Ok(false);
        }
        tx.execute("DELETE FROM rs_clan_temp WHERE leader=?", [g.leader])?;
        tx.execute("DELETE FROM rs_clan_offer WHERE leader=?", [g.leader])?;
        tx.commit()?;
        Ok(true)
    }
    pub fn dismiss_group(&mut self, g: &MatchGroup) -> Result<()> {
        let tx = self.conn.transaction()?;
        if g.id == 0 {
            tx.execute("DELETE FROM rs_clan_temp WHERE leader=?", [g.leader])?;
        } else {
            tx.execute(
                "DELETE FROM rs_clan_group WHERE clan=? AND id=? AND leader=?",
                params![g.clan as i64, g.id, g.leader],
            )?;
        }
        tx.execute("DELETE FROM rs_clan_offer WHERE leader=?", [g.leader])?;
        tx.commit()?;
        Ok(())
    }
    pub fn leave_group(&mut self, g: &MatchGroup, players: &[u32]) -> Result<bool> {
        let tx = self.conn.transaction()?;
        for &u in players {
            if u == g.leader {
                return Ok(false);
            }
            let n = if g.id == 0 {
                tx.execute(
                    "DELETE FROM rs_clan_temp WHERE leader=? AND uin=?",
                    params![g.leader, u],
                )?
            } else {
                tx.execute(
                    "DELETE FROM rs_clan_seat WHERE clan=? AND grp=? AND uin=?",
                    params![g.clan as i64, g.id, u],
                )?
            };
            if n != 1 {
                return Ok(false);
            }
        }
        tx.commit()?;
        Ok(true)
    }
    pub fn set_group_post(&mut self, g: &MatchGroup, who: u32, role: u8) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE rs_clan_seat SET post=? WHERE clan=? AND grp=? AND uin=? AND uin<>?",
            params![role, g.clan as i64, g.id, who, g.leader],
        )? == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Clan;
    use std::path::Path;
    #[test]
    fn group_state_on_reopen_and_membership_changes() {
        let path = Path::new("file:af_clan_group_test?mode=memory&cache=shared");
        let _keeper = rusqlite::Connection::open(path).unwrap();
        let mut db = Store::open(path).unwrap();
        let clan = db
            .create_clan(
                &Clan {
                    captain_uin: 10001,
                    name: "Test".into(),
                    max_members: 10,
                    ..Default::default()
                },
                clan_role::CAPTAIN,
            )
            .unwrap()
            .unwrap();
        for u in 10002..=10008 {
            assert!(db.add_clan_member(clan, u, clan_role::PLAYER, 0).unwrap());
            if u <= 10005 {
                assert!(db.join_group(clan, 10001, u, true).unwrap());
            }
        }
        let g = db.clan_group_of(10001).unwrap().unwrap();
        assert!(db.promote_temp_group(&g, 1, "East").unwrap());
        assert!(db.join_group(clan, 10006, 10007, true).unwrap());
        assert!(db.invite_group(10006, 10008, true).unwrap());
        assert!(db.offer_transfer(clan, 10001, 10008).unwrap());
        assert!(db.add_subteam(clan, 1).unwrap());
        assert!(db.assign_subteam(clan, 10002, 1).unwrap());
        db.set_clan_qt(clan, [34, 56, 78]).unwrap();
        db.set_room_post(clan, 1, 4).unwrap();
        drop(db);
        let mut db = Store::open(path).unwrap();
        assert!(db.clan_group_of(10006).unwrap().is_none());
        assert!(!db.take_group_invite(10006, 10008, true).unwrap());
        assert!(!db.finish_transfer(clan, 10001, 10008, None).unwrap());
        assert_eq!(db.clan_group_of(10002).unwrap().unwrap().members.len(), 5);
        assert_eq!(db.clan_subteams(clan).unwrap()[0].member_count, 1);
        assert_eq!(db.clan_qt(clan).unwrap(), [34, 56, 78]);
        assert_eq!(db.room_post(clan, 1).unwrap(), 4);
        db.remove_clan_member(10002).unwrap();
        assert_eq!(db.clan_group(clan, 1).unwrap().unwrap().members.len(), 4);
        assert_eq!(db.clan_subteams(clan).unwrap()[0].member_count, 0);
        db.delete_clan(clan).unwrap();
        assert!(db.clan_group_of(10003).unwrap().is_none());
        assert_eq!(db.clan_qt(clan).unwrap(), [0; 3]);
    }
}
