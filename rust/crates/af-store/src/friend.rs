//! Friend, blacklist and friend-group storage (`rs_` tables, beside the Python server's own).

use crate::mail::{NewMail, insert_mail};
use af_proto::mail::{EOMI_ADDFRIEND, EOMI_ADDFRIEND_SUCC};
use rusqlite::{Connection, OptionalExtension, params};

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

fn link(conn: &Connection, a: u32, b: u32, now: i64) -> Result<()> {
    conn.execute("INSERT OR IGNORE INTO rs_friend(uin, friend_uin, since) VALUES (?1,?2,?3),(?2,?1,?3)", params![a, b, now])?;
    Ok(())
}

fn unlink(conn: &Connection, a: u32, b: u32) -> Result<bool> {
    Ok(conn.execute("DELETE FROM rs_friend WHERE (uin=?1 AND friend_uin=?2) OR (uin=?2 AND friend_uin=?1)", [a, b])? > 0)
}

fn cancel_requests(conn: &Connection, a: u32, b: u32) -> Result<()> {
    conn.execute(
        "DELETE FROM rs_mail_message WHERE operator_id=?3 AND
         ((sender=?1 AND receiver=?2) OR (sender=?2 AND receiver=?1))",
        params![a, b, EOMI_ADDFRIEND],
    )?;
    Ok(())
}

impl Store {
    // TGMessageManager.SingleMessage holds both MsgId and RequestId.
    // INFERRED: share the mailbox sequence across all SNS and gift messages.
    // Keep only one unanswered request per direction, even across reconnects.
    pub fn request_friend(&mut self, msg: &NewMail<'_>) -> Result<Option<u32>> {
        let tx = self.conn.transaction()?;
        let pending: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM rs_mail_message WHERE receiver=? AND sender=? AND operator_id=?)",
            params![msg.receiver, msg.sender, EOMI_ADDFRIEND],
            |r| r.get(0),
        )?;
        if pending {
            return Ok(None);
        }
        let id = u32::try_from(insert_mail(&tx, msg)?).map_err(|_| crate::StoreError::Invalid("friend request ID overflow".into()))?;
        tx.commit()?;
        Ok(Some(id))
    }

    // A307 supplies the request and proposer. Only its intended recipient
    // may consume it. AB03 can also remove it before it is answered.
    pub fn answer_friend(&mut self, request: u32, reply: &NewMail<'_>) -> Result<Option<u64>> {
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "DELETE FROM rs_mail_message WHERE id=? AND receiver=? AND sender=? AND operator_id=?",
            params![request, reply.sender, reply.receiver, EOMI_ADDFRIEND],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        if reply.operator_id == EOMI_ADDFRIEND_SUCC {
            link(&tx, reply.sender, reply.receiver, reply.sent_at)?;
            cancel_requests(&tx, reply.sender, reply.receiver)?;
        }
        let id = insert_mail(&tx, reply)?;
        tx.commit()?;
        Ok(Some(id))
    }

    // TGUI_FriendList.OnMoveFriendToBlackList_Confirm sends just A30B.
    // Remove both directions and persist A324 together, including offline.
    pub fn end_friendship(&mut self, notice: &NewMail<'_>, block: bool) -> Result<Option<u64>> {
        let tx = self.conn.transaction()?;
        let (a, b) = (notice.sender, notice.receiver);
        let had = unlink(&tx, a, b)?;
        if block {
            cancel_requests(&tx, a, b)?;
            tx.execute("INSERT OR IGNORE INTO rs_enemy(uin,enemy_uin,since) VALUES(?,?,?)", params![a, b, notice.sent_at])?;
        }
        let id = if had { Some(insert_mail(&tx, notice)?) } else { None };
        tx.commit()?;
        Ok(id)
    }

    /// Friends of `uin`, oldest first.
    pub fn friends(&self, uin: u32) -> Result<Vec<Contact>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.friend_uin, COALESCE(p.nickname, ''), f.group_id, f.chummy, f.since FROM rs_friend f
             LEFT JOIN player_profiles p ON p.uin = f.friend_uin WHERE f.uin = ? ORDER BY f.since, f.friend_uin",
        )?;
        let rows = stmt.query_map([uin], |r| {
            Ok(Contact { uin: r.get(0)?, nickname: r.get(1)?, group_id: r.get(2)?, chummy: r.get(3)?, since: r.get(4)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn is_friend(&self, uin: u32, other: u32) -> Result<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM rs_friend WHERE uin = ? AND friend_uin = ?", [uin, other], |_| Ok(())).optional()?.is_some())
    }

    /// Seed a reciprocal relationship. A request must never silently unblock a contact.
    pub fn add_friends(&self, a: u32, b: u32, now: i64) -> Result<()> {
        if self.is_enemy(a, b)? || self.is_enemy(b, a)? || a == b {
            return Err(crate::StoreError::Invalid("blocked or self friendship".into()));
        }
        link(&self.conn, a, b, now)
    }

    pub fn remove_friends(&self, a: u32, b: u32) -> Result<bool> {
        unlink(&self.conn, a, b)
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
        let rows =
            stmt.query_map([uin], |r| Ok(Contact { uin: r.get(0)?, nickname: r.get(1)?, group_id: 0, chummy: 0, since: r.get(2)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn is_enemy(&self, uin: u32, other: u32) -> Result<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM rs_enemy WHERE uin = ? AND enemy_uin = ?", [uin, other], |_| Ok(())).optional()?.is_some())
    }

    /// Put `enemy` on `uin`'s blacklist; a friendship between them ends. Returns false if
    /// already listed.
    pub fn add_enemy(&self, uin: u32, enemy: u32, now: i64) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        unlink(&tx, uin, enemy)?;
        cancel_requests(&tx, uin, enemy)?;
        let added = tx.execute("INSERT OR IGNORE INTO rs_enemy(uin, enemy_uin, since) VALUES (?, ?, ?)", params![uin, enemy, now])? > 0;
        tx.commit()?;
        Ok(added)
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
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM rs_friend_group WHERE uin = ? AND group_id = ?", params![uin, group_id])?;
        tx.execute("UPDATE rs_friend SET group_id = 0 WHERE uin = ? AND group_id = ?", params![uin, group_id])?;
        tx.commit()?;
        Ok(())
    }

    /// Privacy flags from A325; `None` if never set.
    pub fn sns_privacy(&self, uin: u32) -> Result<Option<u16>> {
        Ok(self.conn.query_row("SELECT flags FROM rs_sns_privacy WHERE uin = ?", [uin], |r| r.get(0)).optional()?)
    }

    pub fn set_sns_privacy(&self, uin: u32, flags: u16) -> Result<()> {
        self.conn.execute(
            "INSERT INTO rs_sns_privacy(uin, flags) VALUES (?, ?) ON CONFLICT(uin) DO UPDATE SET flags = excluded.flags",
            params![uin, flags],
        )?;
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
        assert!(s.add_friends(10001, 10002, 8).is_err());
        assert!(s.remove_enemy(10001, 10002).unwrap());
        s.add_friends(10001, 10002, 8).unwrap();
        assert!(!s.is_enemy(10001, 10002).unwrap());
        assert!(s.remove_friends(10002, 10001).unwrap());
        assert!(s.friends(10001).unwrap().is_empty());

        assert_eq!(s.sns_privacy(10001).unwrap(), None);
        s.set_sns_privacy(10001, 8).unwrap();
        assert_eq!(s.sns_privacy(10001).unwrap(), Some(8));
    }
}
