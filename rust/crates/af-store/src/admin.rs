//! Admin panel storage: the activity log (with what is needed to undo each change) and gifts
//! sent by the server operator rather than bought by a player.

use af_game::Prop;
use rusqlite::{OptionalExtension, Row, TransactionBehavior, params};

use crate::mail::{Gift, GiftLine};
use crate::{Result, Store, StoreError};

pub(crate) const ADMIN_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_admin_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target_uin INTEGER NOT NULL DEFAULT 0,
    summary TEXT NOT NULL,
    undo TEXT NOT NULL DEFAULT '',
    reverted_at INTEGER,
    reverted_by INTEGER
);
CREATE INDEX IF NOT EXISTS rs_admin_log_target ON rs_admin_log(target_uin, id);
";

/// What it takes to put a logged change back. `None` = the change cannot be undone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undo {
    None,
    /// Wallet before and after (AP, GP, MP).
    Wallet { before: [u32; 3], after: [u32; 3] },
    /// Items that were added (their GIDs).
    Added(Vec<u64>),
    /// Items that were removed, whole.
    Removed(Vec<Prop>),
    /// Gifts that were sent (gift row IDs).
    Gifts(Vec<u64>),
    /// Login status before the change (true = active).
    Status { was_active: bool },
    /// An account that was created; undoing turns its logins off.
    Created,
}

fn nums<T: std::str::FromStr>(s: &str) -> Option<Vec<T>> {
    if s.is_empty() {
        return Some(Vec::new());
    }
    s.split(',').map(|v| v.parse().ok()).collect()
}

fn prop_to(p: &Prop) -> String {
    format!(
        "{} {} {} {} {} {} {} {} {} {} {} {}",
        p.gid, p.item_id, p.owner_gid, p.location, p.durability, p.durability_max, p.avail_hours, p.validity, p.gain_type, p.obtained_at, p.expires_at, p.stack
    )
}

fn prop_from(s: &str) -> Option<Prop> {
    let f: Vec<&str> = s.split(' ').collect();
    if !matches!(f.len(), 11 | 12) {
        return None;
    }
    Some(Prop {
        gid: f[0].parse().ok()?,
        item_id: f[1].parse().ok()?,
        owner_gid: f[2].parse().ok()?,
        location: f[3].parse().ok()?,
        durability: f[4].parse().ok()?,
        durability_max: f[5].parse().ok()?,
        avail_hours: f[6].parse().ok()?,
        validity: f[7].parse().ok()?,
        gain_type: f[8].parse().ok()?,
        obtained_at: f[9].parse().ok()?,
        expires_at: f[10].parse().ok()?,
        stack: f.get(11).unwrap_or(&"1").parse().ok()?,
    })
}

impl Undo {
    pub fn encode(&self) -> String {
        let join = |v: &[u64]| v.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        match self {
            Self::None => String::new(),
            Self::Wallet { before, after } => format!(
                "wallet:{}>{}",
                before.map(|v| v.to_string()).join(","),
                after.map(|v| v.to_string()).join(",")
            ),
            Self::Added(g) => format!("added:{}", join(g)),
            Self::Removed(p) => format!("removed:{}", p.iter().map(prop_to).collect::<Vec<_>>().join(";")),
            Self::Gifts(g) => format!("gifts:{}", join(g)),
            Self::Status { was_active } => format!("status:{}", u8::from(*was_active)),
            Self::Created => "created:".into(),
        }
    }

    pub fn decode(s: &str) -> Option<Self> {
        if s.is_empty() {
            return Some(Self::None);
        }
        let (kind, rest) = s.split_once(':')?;
        Some(match kind {
            "wallet" => {
                let (a, b) = rest.split_once('>')?;
                let (a, b): (Vec<u32>, Vec<u32>) = (nums(a)?, nums(b)?);
                Self::Wallet { before: a.try_into().ok()?, after: b.try_into().ok()? }
            }
            "added" => Self::Added(nums(rest)?),
            "removed" => Self::Removed(if rest.is_empty() { Vec::new() } else { rest.split(';').map(prop_from).collect::<Option<_>>()? }),
            "gifts" => Self::Gifts(nums(rest)?),
            "status" => Self::Status { was_active: rest == "1" },
            "created" => Self::Created,
            _ => return None,
        })
    }

    pub fn can_undo(&self) -> bool {
        !matches!(self, Self::None)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub id: u64,
    pub at: i64,
    pub actor: String,
    pub action: String,
    pub target_uin: u32,
    pub summary: String,
    pub undo: Undo,
    pub reverted_at: Option<i64>,
    pub reverted_by: Option<u64>,
}

fn entry(r: &Row<'_>) -> rusqlite::Result<LogEntry> {
    let undo: String = r.get(6)?;
    Ok(LogEntry {
        id: r.get::<_, i64>(0)? as u64,
        at: r.get(1)?,
        actor: r.get(2)?,
        action: r.get(3)?,
        target_uin: r.get(4)?,
        summary: r.get(5)?,
        undo: Undo::decode(&undo).unwrap_or(Undo::None),
        reverted_at: r.get(7)?,
        reverted_by: r.get::<_, Option<i64>>(8)?.map(|v| v as u64),
    })
}

const ENTRY: &str = "SELECT id, at, actor, action, target_uin, summary, undo, reverted_at, reverted_by FROM rs_admin_log";

impl Store {
    /// Append one line to the activity log; returns its ID.
    pub fn log_admin(&mut self, at: i64, actor: &str, action: &str, target_uin: u32, summary: &str, undo: &Undo) -> Result<u64> {
        self.conn.execute(
            "INSERT INTO rs_admin_log(at, actor, action, target_uin, summary, undo) VALUES(?, ?, ?, ?, ?, ?)",
            params![at, actor, action, target_uin, summary, undo.encode()],
        )?;
        Ok(self.conn.last_insert_rowid() as u64)
    }

    /// Newest first; `target_uin` 0 = every account.
    pub fn admin_log(&self, target_uin: u32, limit: u32) -> Result<Vec<LogEntry>> {
        let mut st = self.conn.prepare(&format!("{ENTRY} WHERE ?1 = 0 OR target_uin = ?1 ORDER BY id DESC LIMIT ?2"))?;
        Ok(st.query_map(params![target_uin, limit], entry)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn admin_log_entry(&self, id: u64) -> Result<Option<LogEntry>> {
        Ok(self.conn.query_row(&format!("{ENTRY} WHERE id = ?"), [id as i64], entry).optional()?)
    }

    /// Mark an entry undone by the entry `by`; false if it was already undone.
    pub fn mark_reverted(&mut self, id: u64, at: i64, by: u64) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE rs_admin_log SET reverted_at = ?, reverted_by = ? WHERE id = ? AND reverted_at IS NULL",
            params![at, by as i64, id as i64],
        )? == 1)
    }

    /// A gift from the server operator: nothing is charged. The receiver claims it in the game's
    /// gift list like any other gift. The purchase row names the receiver as payer (the table needs
    /// a real profile there) with `sender_name` as the payer's name, so the gift list shows it as
    /// received from that name. `messaged = 1` keeps it out of the A31D gift-note matching.
    pub fn save_admin_gift(&mut self, receiver: u32, receiver_nickname: &str, sender_name: &str, created_at: i64, lines: &[GiftLine<'_>]) -> Result<Vec<Gift>> {
        if lines.is_empty() {
            return Err(StoreError::Invalid("a gift needs at least one item".into()));
        }
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO rs_mail_purchase(payer, receiver, payer_nickname, receiver_nickname, created_at, cart, messaged) VALUES(?1, ?1, ?2, ?3, ?4, X'', 1)",
            params![receiver, sender_name, receiver_nickname, created_at],
        )?;
        let purchase = tx.last_insert_rowid();
        for line in lines {
            let ids: Vec<u8> = line.item_ids.iter().flat_map(|id| id.to_le_bytes()).collect();
            tx.execute(
                "INSERT INTO rs_mail_gift(purchase_id, commodity, price_index, hours, item_ids) VALUES(?, ?, ?, ?, ?)",
                params![purchase, line.commodity, line.price_index, line.hours, ids],
            )?;
        }
        let gifts = {
            let mut st = tx.prepare(&format!("{} WHERE p.id = ? ORDER BY g.id", crate::mail::GIFTS))?;
            st.query_map([purchase], crate::mail::gift)?.collect::<rusqlite::Result<_>>()?
        };
        tx.commit()?;
        Ok(gifts)
    }

    /// Delete gifts that were not claimed yet. Returns how many went.
    pub fn delete_unclaimed_gifts(&mut self, ids: &[u64]) -> Result<usize> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut n = 0;
        for &id in ids {
            n += tx.execute("DELETE FROM rs_mail_gift WHERE id = ? AND claimed = 0", [id as i64])?;
        }
        tx.execute("DELETE FROM rs_mail_purchase WHERE id NOT IN (SELECT purchase_id FROM rs_mail_gift)", [])?;
        tx.commit()?;
        Ok(n)
    }

    /// True if any of these gifts was claimed already.
    pub fn any_gift_claimed(&self, ids: &[u64]) -> Result<bool> {
        for &id in ids {
            let claimed: Option<bool> = self.conn.query_row("SELECT claimed FROM rs_mail_gift WHERE id = ?", [id as i64], |r| r.get(0)).optional()?;
            if claimed == Some(true) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_round_trips() {
        let p = Prop { stack: 3, gid: 42, item_id: 1001, owner_gid: 7, location: -1, durability: 5, durability_max: 9, avail_hours: -1, validity: -1, gain_type: 1, obtained_at: 100, expires_at: 0 };
        for u in [
            Undo::None,
            Undo::Wallet { before: [1, 2, 3], after: [4, 5, 6] },
            Undo::Added(vec![1, 2]),
            Undo::Added(vec![]),
            Undo::Removed(vec![p.clone(), Prop { gid: 43, ..p.clone() }]),
            Undo::Gifts(vec![9]),
            Undo::Status { was_active: false },
            Undo::Created,
        ] {
            assert_eq!(Undo::decode(&u.encode()), Some(u.clone()), "{}", u.encode());
        }
        assert_eq!(Undo::decode("bogus:1"), None);
    }

    #[test]
    fn log_and_admin_gifts() {
        let mut s = Store::in_memory().unwrap();
        let ana = af_game::PlayerState { uin: 10001, nickname: Some("Ana".into()), experience: 0, current_role_gid: 0, current_bag_gid: 0, next_gid: 0, wallet: af_game::Wallet::default(), props: vec![] };
        s.save_player(&ana, &[], "test").unwrap();
        let id = s.log_admin(10, "127.0.0.1", "wallet", 10001, "AP 1 -> 2", &Undo::Wallet { before: [1, 0, 0], after: [2, 0, 0] }).unwrap();
        s.log_admin(11, "127.0.0.1", "password", 10002, "new password", &Undo::None).unwrap();
        assert_eq!(s.admin_log(0, 10).unwrap().len(), 2);
        assert_eq!(s.admin_log(10001, 10).unwrap()[0].id, id);
        assert!(s.mark_reverted(id, 12, 99).unwrap());
        assert!(!s.mark_reverted(id, 13, 100).unwrap(), "only once");
        assert_eq!(s.admin_log_entry(id).unwrap().unwrap().reverted_by, Some(99));

        let items = [1001, 1002];
        let gifts = s.save_admin_gift(10001, "Ana", "Server", 50, &[GiftLine { commodity: 5, price_index: 0, hours: 24, item_ids: &items }]).unwrap();
        assert_eq!(gifts.len(), 1);
        assert_eq!((gifts[0].receiver, gifts[0].payer_nickname.as_str(), gifts[0].item_ids.clone()), (10001, "Server", items.to_vec()));
        assert!(!s.any_gift_claimed(&[gifts[0].id]).unwrap());
        assert_eq!(s.delete_unclaimed_gifts(&[gifts[0].id]).unwrap(), 1);
        assert!(s.player_gifts(10001).unwrap().is_empty());
    }
}
