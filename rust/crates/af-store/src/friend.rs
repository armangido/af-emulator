//! Friend, blacklist and friend-group storage (`rs_` tables, beside the Python server's own).

use rusqlite::{OptionalExtension, params};

use crate::{Result, Store};

pub(crate) const FRIEND_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_friend (
    uin INTEGER NOT NULL,
    friend_uin INTEGER NOT NULL,
    group_id INTEGER NOT NULL DEFAULT 0,
    chummy INTEGER NOT NULL DEFAULT 0,
    since INTEGER NOT NULL,
    PRIMARY KEY (uin, friend_uin)
);
CREATE TABLE IF NOT EXISTS rs_enemy (
    uin INTEGER NOT NULL,
    enemy_uin INTEGER NOT NULL,
    since INTEGER NOT NULL,
    PRIMARY KEY (uin, enemy_uin)
);
CREATE TABLE IF NOT EXISTS rs_friend_group (
    uin INTEGER NOT NULL,
    group_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    PRIMARY KEY (uin, group_id)
);
CREATE TABLE IF NOT EXISTS rs_sns_privacy (
    uin INTEGER PRIMARY KEY,
    flags INTEGER NOT NULL
);
";

/// One entry of a player's friend or blacklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    pub uin: u32,
    pub nickname: String,
    pub group_id: i32,
    pub chummy: i32,
    pub since: i64,
}

impl Store {
    /// Friends of `uin`, oldest first.
    pub fn friends(&self, uin: u32) -> Result<Vec<Contact>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.friend_uin, COALESCE(p.nickname, ''), f.group_id, f.chummy, f.since FROM rs_friend f
             LEFT JOIN player_profiles p ON p.uin = f.friend_uin WHERE f.uin = ? ORDER BY f.since, f.friend_uin",
        )?;
        let rows = stmt.query_map([uin], |r| Ok(Contact { uin: r.get(0)?, nickname: r.get(1)?, group_id: r.get(2)?, chummy: r.get(3)?, since: r.get(4)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn is_friend(&self, uin: u32, other: u32) -> Result<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM rs_friend WHERE uin = ? AND friend_uin = ?", [uin, other], |_| Ok(())).optional()?.is_some())
    }

    /// Make `a` and `b` friends of each other (both in group 0). Also takes each off the
    /// other's blacklist.
    pub fn add_friends(&self, a: u32, b: u32, now: i64) -> Result<()> {
        for (x, y) in [(a, b), (b, a)] {
            self.conn.execute("INSERT OR IGNORE INTO rs_friend(uin, friend_uin, group_id, chummy, since) VALUES (?, ?, 0, 0, ?)", params![x, y, now])?;
            self.conn.execute("DELETE FROM rs_enemy WHERE uin = ? AND enemy_uin = ?", [x, y])?;
        }
        Ok(())
    }

    /// End the friendship both ways. Returns whether `a` had `b` as a friend.
    pub fn remove_friends(&self, a: u32, b: u32) -> Result<bool> {
        let had = self.conn.execute("DELETE FROM rs_friend WHERE uin = ? AND friend_uin = ?", [a, b])? > 0;
        self.conn.execute("DELETE FROM rs_friend WHERE uin = ? AND friend_uin = ?", [b, a])?;
        Ok(had)
    }

    pub fn set_friend_group(&self, uin: u32, friend: u32, group_id: i32) -> Result<bool> {
        Ok(self.conn.execute("UPDATE rs_friend SET group_id = ? WHERE uin = ? AND friend_uin = ?", params![group_id, uin, friend])? > 0)
    }

    /// Blacklist of `uin`.
    pub fn enemies(&self, uin: u32) -> Result<Vec<Contact>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.enemy_uin, COALESCE(p.nickname, ''), e.since FROM rs_enemy e
             LEFT JOIN player_profiles p ON p.uin = e.enemy_uin WHERE e.uin = ? ORDER BY e.since, e.enemy_uin",
        )?;
        let rows = stmt.query_map([uin], |r| Ok(Contact { uin: r.get(0)?, nickname: r.get(1)?, group_id: 0, chummy: 0, since: r.get(2)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn is_enemy(&self, uin: u32, other: u32) -> Result<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM rs_enemy WHERE uin = ? AND enemy_uin = ?", [uin, other], |_| Ok(())).optional()?.is_some())
    }

    /// Put `enemy` on `uin`'s blacklist; a friendship between them ends. Returns false if
    /// already listed.
    pub fn add_enemy(&self, uin: u32, enemy: u32, now: i64) -> Result<bool> {
        self.remove_friends(uin, enemy)?;
        Ok(self.conn.execute("INSERT OR IGNORE INTO rs_enemy(uin, enemy_uin, since) VALUES (?, ?, ?)", params![uin, enemy, now])? > 0)
    }

    pub fn remove_enemy(&self, uin: u32, enemy: u32) -> Result<bool> {
        Ok(self.conn.execute("DELETE FROM rs_enemy WHERE uin = ? AND enemy_uin = ?", [uin, enemy])? > 0)
    }

    /// Friend groups of `uin` as (id, name), by id.
    pub fn friend_groups(&self, uin: u32) -> Result<Vec<(i32, String)>> {
        let mut stmt = self.conn.prepare("SELECT group_id, name FROM rs_friend_group WHERE uin = ? ORDER BY group_id")?;
        let rows = stmt.query_map([uin], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// New group with the lowest free id from 1. `None` when `max` groups exist.
    pub fn add_friend_group(&self, uin: u32, name: &str, max: usize) -> Result<Option<i32>> {
        let groups = self.friend_groups(uin)?;
        if groups.len() >= max {
            return Ok(None);
        }
        let id = (1..).find(|i| !groups.iter().any(|(g, _)| g == i)).expect("free id");
        self.conn.execute("INSERT INTO rs_friend_group(uin, group_id, name) VALUES (?, ?, ?)", params![uin, id, name])?;
        Ok(Some(id))
    }

    pub fn rename_friend_group(&self, uin: u32, group_id: i32, name: &str) -> Result<bool> {
        Ok(self.conn.execute("UPDATE rs_friend_group SET name = ? WHERE uin = ? AND group_id = ?", params![name, uin, group_id])? > 0)
    }

    /// Delete a group; its friends move to group 0.
    pub fn delete_friend_group(&self, uin: u32, group_id: i32) -> Result<()> {
        self.conn.execute("DELETE FROM rs_friend_group WHERE uin = ? AND group_id = ?", params![uin, group_id])?;
        self.conn.execute("UPDATE rs_friend SET group_id = 0 WHERE uin = ? AND group_id = ?", params![uin, group_id])?;
        Ok(())
    }

    /// Privacy flags from A325; `None` if never set.
    pub fn sns_privacy(&self, uin: u32) -> Result<Option<u16>> {
        Ok(self.conn.query_row("SELECT flags FROM rs_sns_privacy WHERE uin = ?", [uin], |r| r.get(0)).optional()?)
    }

    pub fn set_sns_privacy(&self, uin: u32, flags: u16) -> Result<()> {
        self.conn.execute("INSERT INTO rs_sns_privacy(uin, flags) VALUES (?, ?) ON CONFLICT(uin) DO UPDATE SET flags = excluded.flags", params![uin, flags])?;
        Ok(())
    }

    /// Experience of `uin` (0 when unknown).
    pub fn experience_of(&self, uin: u32) -> Result<i32> {
        let e: Option<i64> = self.conn.query_row("SELECT experience FROM player_profiles WHERE uin = ?", [uin], |r| r.get(0)).optional()?;
        Ok(e.unwrap_or(0).clamp(0, i64::from(i32::MAX)) as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friends_enemies_groups() {
        let s = Store::in_memory().unwrap();
        s.add_friends(10001, 10002, 5).unwrap();
        assert!(s.is_friend(10001, 10002).unwrap() && s.is_friend(10002, 10001).unwrap());
        assert_eq!(s.friends(10001).unwrap()[0].uin, 10002);

        let g = s.add_friend_group(10001, "Squad", 2).unwrap().unwrap();
        assert_eq!(g, 1);
        assert!(s.set_friend_group(10001, 10002, g).unwrap());
        assert_eq!(s.add_friend_group(10001, "Two", 2).unwrap(), Some(2));
        assert_eq!(s.add_friend_group(10001, "Three", 2).unwrap(), None);
        s.delete_friend_group(10001, g).unwrap();
        assert_eq!(s.friends(10001).unwrap()[0].group_id, 0);

        assert!(s.add_enemy(10001, 10002, 6).unwrap());
        assert!(!s.is_friend(10002, 10001).unwrap(), "blacklisting ends the friendship");
        assert!(!s.add_enemy(10001, 10002, 7).unwrap());
        s.add_friends(10001, 10002, 8).unwrap();
        assert!(!s.is_enemy(10001, 10002).unwrap(), "becoming friends takes them off the blacklist");
        assert!(s.remove_friends(10002, 10001).unwrap());
        assert!(s.friends(10001).unwrap().is_empty());

        assert_eq!(s.sns_privacy(10001).unwrap(), None);
        s.set_sns_privacy(10001, 8).unwrap();
        assert_eq!(s.sns_privacy(10001).unwrap(), Some(8));
    }
}
