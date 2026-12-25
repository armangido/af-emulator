//! Clan storage. The Python server's own clan tables are left alone; these tables carry an
//! `rs_` prefix so both servers can open one database.

use rusqlite::{OptionalExtension, params};

use crate::{Result, Store, StoreError};

pub(crate) const CLAN_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_clan (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    captain_uin INTEGER NOT NULL,
    max_members INTEGER NOT NULL,
    recruit_type INTEGER NOT NULL,
    level_limit INTEGER NOT NULL DEFAULT 0,
    recruit_msg TEXT NOT NULL DEFAULT '',
    recruit_time INTEGER NOT NULL DEFAULT 0,
    introduction TEXT NOT NULL DEFAULT '',
    post TEXT NOT NULL DEFAULT '',
    safe_code TEXT NOT NULL DEFAULT '',
    certified_mail TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    dismiss_at INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS rs_clan_member (
    uin INTEGER PRIMARY KEY,
    clan_id INTEGER NOT NULL REFERENCES rs_clan(id) ON DELETE CASCADE,
    role INTEGER NOT NULL,
    joined_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_rs_clan_member_clan ON rs_clan_member(clan_id);
CREATE TABLE IF NOT EXISTS rs_clan_request (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    clan_id INTEGER NOT NULL REFERENCES rs_clan(id) ON DELETE CASCADE,
    uin INTEGER NOT NULL,
    nickname TEXT NOT NULL,
    msg TEXT NOT NULL,
    at INTEGER NOT NULL,
    UNIQUE (clan_id, uin)
);
CREATE TABLE IF NOT EXISTS rs_clan_invite (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    clan_id INTEGER NOT NULL REFERENCES rs_clan(id) ON DELETE CASCADE,
    uin INTEGER NOT NULL,
    at INTEGER NOT NULL
);
";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Clan {
    pub id: u64,
    pub name: String,
    pub captain_uin: u32,
    pub max_members: u16,
    pub recruit_type: u8,
    pub level_limit: u8,
    pub recruit_msg: String,
    pub recruit_time: i64,
    pub introduction: String,
    pub post: String,
    pub certified_mail: String,
    pub created_at: i64,
    /// Unix time a dismissal was requested, 0 when none is pending.
    pub dismiss_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanMember {
    pub uin: u32,
    pub nickname: String,
    pub role: u8,
    pub joined_at: i64,
    pub muzzled: bool,
    pub team_id: u8,
    pub group_id: u8,
    pub group_role: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanRequest {
    pub id: u64,
    pub clan_id: u64,
    pub uin: u32,
    pub nickname: String,
    pub msg: String,
    pub at: i64,
}

const CLAN_COLS: &str = "id, name, captain_uin, max_members, recruit_type, level_limit, recruit_msg, recruit_time, introduction, post, certified_mail, created_at, dismiss_at";

fn clan_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Clan> {
    Ok(Clan {
        id: r.get::<_, i64>(0)? as u64,
        name: r.get(1)?,
        captain_uin: r.get(2)?,
        max_members: r.get(3)?,
        recruit_type: r.get(4)?,
        level_limit: r.get(5)?,
        recruit_msg: r.get(6)?,
        recruit_time: r.get(7)?,
        introduction: r.get(8)?,
        post: r.get(9)?,
        certified_mail: r.get(10)?,
        created_at: r.get(11)?,
        dismiss_at: r.get(12)?,
    })
}

impl Store {
    /// Create a clan with `captain` as its only member. `None` when the name is taken or the
    /// captain is already in a clan.
    pub fn create_clan(&mut self, clan: &Clan, captain_role: u8) -> Result<Option<u64>> {
        self.create_clan_with_code(clan, captain_role, "")
    }

    pub fn create_clan_with_code(&mut self, clan: &Clan, captain_role: u8, code: &str) -> Result<Option<u64>> {
        let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let in_clan: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM rs_clan_member WHERE uin = ?)", [clan.captain_uin], |r| r.get(0))?;
        let taken: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM rs_clan WHERE name = ?)", [&clan.name], |r| r.get(0))?;
        if in_clan || taken {
            return Ok(None);
        }
        tx.execute(
            "INSERT INTO rs_clan (name, captain_uin, max_members, recruit_type, level_limit, recruit_msg, recruit_time, introduction, post, safe_code, certified_mail, created_at, dismiss_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 0)",
            params![
                clan.name,
                clan.captain_uin,
                clan.max_members,
                clan.recruit_type,
                clan.level_limit,
                clan.recruit_msg,
                clan.recruit_time,
                clan.introduction,
                clan.post,
                crate::clan_extra::verifier(code)?,
                clan.certified_mail,
                clan.created_at
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute("INSERT INTO rs_clan_member (uin, clan_id, role, joined_at) VALUES (?1, ?2, ?3, ?4)", params![clan.captain_uin, id, captain_role, clan.created_at])?;
        tx.execute("DELETE FROM rs_clan_request WHERE uin = ?", [clan.captain_uin])?;
        tx.commit()?;
        Ok(Some(id as u64))
    }

    pub fn clan(&self, id: u64) -> Result<Option<Clan>> {
        Ok(self.conn.query_row(&format!("SELECT {CLAN_COLS} FROM rs_clan WHERE id = ?"), [id as i64], clan_row).optional()?)
    }

    pub fn clan_by_name(&self, name: &str) -> Result<Option<Clan>> {
        Ok(self.conn.query_row(&format!("SELECT {CLAN_COLS} FROM rs_clan WHERE name = ?"), [name], clan_row).optional()?)
    }

    /// All clans, oldest first.
    pub fn clans(&self) -> Result<Vec<Clan>> {
        let mut stmt = self.conn.prepare(&format!("SELECT {CLAN_COLS} FROM rs_clan ORDER BY id"))?;
        let rows = stmt.query_map([], clan_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// The clan `uin` belongs to and their role in it.
    pub fn clan_of(&self, uin: u32) -> Result<Option<(u64, u8)>> {
        Ok(self
            .conn
            .query_row("SELECT clan_id, role FROM rs_clan_member WHERE uin = ?", [uin], |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, u8>(1)?)))
            .optional()?)
    }

    pub fn clan_members(&self, clan_id: u64) -> Result<Vec<ClanMember>> {
        let mut stmt = self.conn.prepare(
            "SELECT m.uin, COALESCE(p.nickname, ''), m.role, m.joined_at, EXISTS(SELECT 1 FROM rs_clan_mute WHERE uin=m.uin),
             COALESCE(a.team,0), COALESCE(g.grp,0), COALESCE(g.post,0) FROM rs_clan_member m
             LEFT JOIN rs_clan_assignment a ON a.uin=m.uin
             LEFT JOIN rs_clan_seat g ON g.uin=m.uin
             LEFT JOIN player_profiles p ON p.uin = m.uin WHERE m.clan_id = ? ORDER BY m.role, m.joined_at",
        )?;
        let rows = stmt
            .query_map([clan_id as i64], |r| Ok(ClanMember { uin: r.get(0)?, nickname: r.get(1)?, role: r.get(2)?, joined_at: r.get(3)?, muzzled: r.get(4)?, team_id: r.get(5)?, group_id: r.get(6)?, group_role: r.get(7)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn clan_member_count(&self, clan_id: u64) -> Result<u16> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM rs_clan_member WHERE clan_id = ?", [clan_id as i64], |r| r.get(0))?)
    }

    /// Add `uin` to a clan. `false` when they already belong to one or the clan is full.
    pub fn add_clan_member(&mut self, clan_id: u64, uin: u32, role: u8, now: i64) -> Result<bool> {
        let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let in_clan: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM rs_clan_member WHERE uin = ?)", [uin], |r| r.get(0))?;
        let cap: Option<u16> = tx.query_row("SELECT max_members FROM rs_clan WHERE id = ?", [clan_id as i64], |r| r.get(0)).optional()?;
        let count: u16 = tx.query_row("SELECT COUNT(*) FROM rs_clan_member WHERE clan_id = ?", [clan_id as i64], |r| r.get(0))?;
        match cap {
            Some(cap) if !in_clan && count < cap => {}
            _ => return Ok(false),
        }
        tx.execute("INSERT INTO rs_clan_member (uin, clan_id, role, joined_at) VALUES (?1, ?2, ?3, ?4)", params![uin, clan_id as i64, role, now])?;
        tx.execute("DELETE FROM rs_clan_request WHERE uin = ?", [uin])?;
        tx.execute("DELETE FROM rs_clan_invite WHERE uin = ?", [uin])?;
        tx.commit()?;
        Ok(true)
    }

    pub fn remove_clan_member(&mut self, uin: u32) -> Result<bool> {
        Ok(self.conn.execute("DELETE FROM rs_clan_member WHERE uin = ?", [uin])? > 0)
    }

    pub fn set_clan_role(&mut self, uin: u32, role: u8) -> Result<bool> {
        Ok(self.conn.execute("UPDATE rs_clan_member SET role = ?1 WHERE uin = ?2", params![role, uin])? > 0)
    }

    pub fn set_clan_captain(&mut self, clan_id: u64, uin: u32) -> Result<()> {
        self.conn.execute("UPDATE rs_clan SET captain_uin = ?1 WHERE id = ?2", params![uin, clan_id as i64])?;
        Ok(())
    }

    pub fn delete_clan(&mut self, clan_id: u64) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM rs_clan_member WHERE clan_id = ?", [clan_id as i64])?;
        tx.execute("DELETE FROM rs_clan_request WHERE clan_id = ?", [clan_id as i64])?;
        tx.execute("DELETE FROM rs_clan_invite WHERE clan_id = ?", [clan_id as i64])?;
        tx.execute("DELETE FROM rs_clan WHERE id = ?", [clan_id as i64])?;
        tx.commit()?;
        Ok(())
    }

    /// Update the editable text and recruiting fields of a clan.
    pub fn update_clan(&mut self, c: &Clan) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE rs_clan SET max_members = ?1, recruit_type = ?2, level_limit = ?3, recruit_msg = ?4, recruit_time = ?5,
             introduction = ?6, post = ?7, certified_mail = ?8, dismiss_at = ?9 WHERE id = ?10",
            params![
                c.max_members,
                c.recruit_type,
                c.level_limit,
                c.recruit_msg,
                c.recruit_time,
                c.introduction,
                c.post,
                c.certified_mail,
                c.dismiss_at,
                c.id as i64
            ],
        )?;
        if n == 0 {
            return Err(StoreError::Invalid(format!("clan {} missing", c.id)));
        }
        Ok(())
    }

    /// File a join request; a repeated request replaces the earlier one. Returns its id.
    pub fn add_clan_request(&mut self, clan_id: u64, uin: u32, nickname: &str, msg: &str, now: i64) -> Result<u64> {
        self.conn.execute(
            "INSERT INTO rs_clan_request (clan_id, uin, nickname, msg, at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(clan_id, uin) DO UPDATE SET nickname = excluded.nickname, msg = excluded.msg, at = excluded.at",
            params![clan_id as i64, uin, nickname, msg, now],
        )?;
        Ok(self.conn.query_row("SELECT id FROM rs_clan_request WHERE clan_id = ?1 AND uin = ?2", params![clan_id as i64, uin], |r| r.get::<_, i64>(0))? as u64)
    }

    pub fn clan_requests(&self, clan_id: u64) -> Result<Vec<ClanRequest>> {
        let mut stmt = self.conn.prepare("SELECT id, clan_id, uin, nickname, msg, at FROM rs_clan_request WHERE clan_id = ? ORDER BY id")?;
        let rows = stmt
            .query_map([clan_id as i64], |r| {
                Ok(ClanRequest {
                    id: r.get::<_, i64>(0)? as u64,
                    clan_id: r.get::<_, i64>(1)? as u64,
                    uin: r.get(2)?,
                    nickname: r.get(3)?,
                    msg: r.get(4)?,
                    at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn remove_clan_request(&mut self, clan_id: u64, uin: u32) -> Result<bool> {
        Ok(self.conn.execute("DELETE FROM rs_clan_request WHERE clan_id = ?1 AND uin = ?2", params![clan_id as i64, uin])? > 0)
    }

    pub fn add_clan_invite(&mut self, clan_id: u64, uin: u32, now: i64) -> Result<u64> {
        self.conn.execute("INSERT INTO rs_clan_invite (clan_id, uin, at) VALUES (?1, ?2, ?3)", params![clan_id as i64, uin, now])?;
        Ok(self.conn.last_insert_rowid() as u64)
    }

    /// The clan of invite `id` if it was made out to `uin`; the invite is used up.
    pub fn take_clan_invite(&mut self, id: u64, uin: u32) -> Result<Option<u64>> {
        let clan: Option<i64> =
            self.conn.query_row("SELECT clan_id FROM rs_clan_invite WHERE id = ?1 AND uin = ?2", params![id as i64, uin], |r| r.get(0)).optional()?;
        self.conn.execute("DELETE FROM rs_clan_invite WHERE id = ?", [id as i64])?;
        Ok(clan.map(|c| c as u64))
    }

    /// Nickname of a player, if they have a profile.
    pub fn nickname_of(&self, uin: u32) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT nickname FROM player_profiles WHERE uin = ?", [uin], |r| r.get::<_, Option<String>>(0)).optional()?.flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clan(name: &str, captain: u32) -> Clan {
        Clan { name: name.into(), captain_uin: captain, max_members: 2, recruit_type: 2, created_at: 1, ..Default::default() }
    }

    #[test]
    fn create_join_leave_dismiss() {
        let mut s = Store::in_memory().unwrap();
        let id = s.create_clan(&clan("Wolves", 10001), 1).unwrap().unwrap();
        assert_eq!(s.create_clan(&clan("wolves", 10002), 1).unwrap(), None, "names are case-insensitive");
        assert_eq!(s.create_clan(&clan("Other", 10001), 1).unwrap(), None, "one clan per player");
        assert_eq!(s.clan_of(10001).unwrap(), Some((id, 1)));

        let req = s.add_clan_request(id, 10002, "Ben", "hi", 2).unwrap();
        assert_eq!(s.add_clan_request(id, 10002, "Ben", "again", 3).unwrap(), req);
        assert_eq!(s.clan_requests(id).unwrap()[0].msg, "again");
        assert!(s.add_clan_member(id, 10002, 4, 4).unwrap());
        assert!(s.clan_requests(id).unwrap().is_empty());
        assert!(!s.add_clan_member(id, 10003, 4, 4).unwrap(), "max_members 2");
        assert_eq!(s.clan_member_count(id).unwrap(), 2);

        assert!(s.remove_clan_member(10002).unwrap());
        let inv = s.add_clan_invite(id, 10003, 5).unwrap();
        assert_eq!(s.take_clan_invite(inv, 10004).unwrap(), None);
        s.delete_clan(id).unwrap();
        assert_eq!(s.clan_of(10001).unwrap(), None);
        assert!(s.clans().unwrap().is_empty());
    }
}
