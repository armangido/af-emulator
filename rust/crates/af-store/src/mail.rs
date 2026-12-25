//! Recipient-scoped mailbox and paid gifts. Granting a gift and recording its
//! claim share the existing inventory transaction.

use af_game::{MoneyFlowRow, PlayerState};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};

use crate::{Result, Store, StoreError};

pub(crate) const MAIL_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_mail_message (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    receiver INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    sender INTEGER NOT NULL,
    sender_nickname TEXT NOT NULL,
    operator_id INTEGER NOT NULL,
    content BLOB NOT NULL,
    sent_at INTEGER NOT NULL,
    is_read INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS rs_mail_receiver ON rs_mail_message(receiver, id);
CREATE TABLE IF NOT EXISTS rs_mail_purchase (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    payer INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    receiver INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    payer_nickname TEXT NOT NULL,
    receiver_nickname TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    cart BLOB NOT NULL,
    messaged INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS rs_mail_purchase_sender ON rs_mail_purchase(payer, receiver, messaged, id);
CREATE INDEX IF NOT EXISTS rs_mail_purchase_receiver ON rs_mail_purchase(receiver, id);
CREATE TABLE IF NOT EXISTS rs_mail_gift (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    purchase_id INTEGER NOT NULL REFERENCES rs_mail_purchase(id) ON DELETE CASCADE,
    commodity INTEGER NOT NULL,
    price_index INTEGER NOT NULL,
    hours INTEGER NOT NULL,
    item_ids BLOB NOT NULL,
    claimed INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS rs_mail_gift_purchase ON rs_mail_gift(purchase_id, id);
";

pub struct NewMail<'a> {
    pub receiver: u32,
    pub sender: u32,
    pub sender_nickname: &'a str,
    pub operator_id: i32,
    pub content: &'a [u8],
    pub sent_at: i64,
}

pub struct Mail {
    pub id: u64,
    pub sender: u32,
    pub sender_nickname: String,
    pub operator_id: i32,
    pub content: Vec<u8>,
    pub sent_at: i64,
    pub is_read: bool,
}

pub struct GiftLine<'a> {
    pub commodity: i32,
    pub price_index: u16,
    pub hours: i32,
    pub item_ids: &'a [i32],
}

pub struct GiftPurchase<'a> {
    pub receiver: u32,
    pub receiver_nickname: &'a str,
    pub created_at: i64,
    pub lines: &'a [GiftLine<'a>],
}

pub struct Gift {
    pub id: u64,
    pub payer: u32,
    pub receiver: u32,
    pub payer_nickname: String,
    pub receiver_nickname: String,
    pub created_at: i64,
    pub commodity: i32,
    pub price_index: u16,
    pub hours: i32,
    pub item_ids: Vec<i32>,
    pub claimed: bool,
}

pub(crate) const GIFTS: &str = "
    SELECT g.id, p.payer, p.receiver, p.payer_nickname, p.receiver_nickname,
           p.created_at, g.commodity, g.price_index, g.hours, g.item_ids, g.claimed
    FROM rs_mail_gift g JOIN rs_mail_purchase p ON p.id = g.purchase_id";

pub(crate) fn gift(row: &Row<'_>) -> rusqlite::Result<Gift> {
    let raw: Vec<u8> = row.get(9)?;
    let (ids, remainder) = raw.as_chunks::<4>();
    if !remainder.is_empty() {
        return Err(rusqlite::Error::FromSqlConversionFailure(
            9, rusqlite::types::Type::Blob, std::io::Error::new(std::io::ErrorKind::InvalidData, "partial gift item ID").into(),
        ));
    }
    Ok(Gift {
        id: row.get::<_, i64>(0)? as u64,
        payer: row.get(1)?,
        receiver: row.get(2)?,
        payer_nickname: row.get(3)?,
        receiver_nickname: row.get(4)?,
        created_at: row.get(5)?,
        commodity: row.get(6)?,
        price_index: row.get(7)?,
        hours: row.get(8)?,
        item_ids: ids.iter().copied().map(i32::from_le_bytes).collect(),
        claimed: row.get(10)?,
    })
}

fn cart_key(lines: impl IntoIterator<Item = (i32, u16)>) -> Vec<u8> {
    let mut lines: Vec<_> = lines.into_iter().collect();
    lines.sort_unstable();
    lines.into_iter().flat_map(|(id, index)| id.to_le_bytes().into_iter().chain(index.to_le_bytes())).collect()
}

pub(super) fn insert_mail(conn: &Connection, msg: &NewMail<'_>) -> Result<u64> {
    conn.execute(
        "INSERT INTO rs_mail_message(receiver, sender, sender_nickname, operator_id, content, sent_at) VALUES(?, ?, ?, ?, ?, ?)",
        params![msg.receiver, msg.sender, msg.sender_nickname, msg.operator_id, msg.content, msg.sent_at],
    )?;
    Ok(conn.last_insert_rowid() as u64)
}

impl Store {
    pub fn save_mail(&mut self, msg: &NewMail<'_>) -> Result<u64> {
        insert_mail(&self.conn, msg)
    }

    /// Link one present note to an unmessaged, paid cart with the same parties
    /// and contents. A31D has no purchase ID (PH TDR FriendPresentInfo).
    pub fn save_present_mail(&mut self, msg: &NewMail<'_>, lines: impl IntoIterator<Item = (i32, u16)>) -> Result<Option<u64>> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let matched = tx.execute(
            "UPDATE rs_mail_purchase SET messaged = 1 WHERE id = (
                SELECT id FROM rs_mail_purchase WHERE payer = ? AND receiver = ? AND messaged = 0 AND cart = ? ORDER BY id LIMIT 1)",
            params![msg.sender, msg.receiver, cart_key(lines)],
        )?;
        if matched == 0 {
            return Ok(None);
        }
        let id = insert_mail(&tx, msg)?;
        tx.commit()?;
        Ok(Some(id))
    }

    pub fn mailbox(&self, receiver: u32) -> Result<Vec<Mail>> {
        let mut rows = self.conn.prepare(
            "SELECT id, sender, sender_nickname, operator_id, content, sent_at, is_read
             FROM rs_mail_message WHERE receiver = ? ORDER BY id",
        )?;
        Ok(rows.query_map([receiver], |r| {
            Ok(Mail {
                id: r.get::<_, i64>(0)? as u64,
                sender: r.get(1)?,
                sender_nickname: r.get(2)?,
                operator_id: r.get(3)?,
                content: r.get(4)?,
                sent_at: r.get(5)?,
                is_read: r.get(6)?,
            })
        })?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn read_mail(&mut self, receiver: u32, ids: &[u64]) -> Result<()> {
        self.change_mail("UPDATE rs_mail_message SET is_read = 1 WHERE receiver = ? AND id = ?", receiver, ids)
    }

    pub fn delete_mail(&mut self, receiver: u32, ids: &[u64]) -> Result<()> {
        self.change_mail("DELETE FROM rs_mail_message WHERE receiver = ? AND id = ?", receiver, ids)
    }

    fn change_mail(&mut self, sql: &str, receiver: u32, ids: &[u64]) -> Result<()> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        {
            let mut stmt = tx.prepare(sql)?;
            for id in ids.iter().filter_map(|id| i64::try_from(*id).ok()) {
                stmt.execute(params![receiver, id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn save_gift_purchase(&mut self, payer: &PlayerState, moneyflow: &[MoneyFlowRow], purchase: &GiftPurchase<'_>) -> Result<Vec<Gift>> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::write_player(&tx, payer, moneyflow, "A505-gift")?;
        let key = cart_key(purchase.lines.iter().map(|line| (line.commodity, line.price_index)));
        tx.execute(
            "INSERT INTO rs_mail_purchase(payer, receiver, payer_nickname, receiver_nickname, created_at, cart) VALUES(?, ?, ?, ?, ?, ?)",
            params![payer.uin, purchase.receiver, payer.nickname.as_deref().unwrap_or_default(), purchase.receiver_nickname, purchase.created_at, key],
        )?;
        let purchase_id = tx.last_insert_rowid();
        for line in purchase.lines {
            let item_ids: Vec<_> = line.item_ids.iter().flat_map(|id| id.to_le_bytes()).collect();
            tx.execute(
                "INSERT INTO rs_mail_gift(purchase_id, commodity, price_index, hours, item_ids) VALUES(?, ?, ?, ?, ?)",
                params![purchase_id, line.commodity, line.price_index, line.hours, item_ids],
            )?;
        }
        let gifts = {
            let mut stmt = tx.prepare(&format!("{GIFTS} WHERE p.id = ? ORDER BY g.id"))?;
            stmt.query_map([purchase_id], gift)?.collect::<rusqlite::Result<_>>()?
        };
        tx.commit()?;
        Ok(gifts)
    }

    pub fn player_gifts(&self, uin: u32) -> Result<Vec<Gift>> {
        let mut stmt = self.conn.prepare(&format!(
            "{GIFTS} WHERE (p.payer = ?1 OR p.receiver = ?1)
             AND NOT EXISTS (SELECT 1 FROM rs_hidden_gifts h WHERE h.uin=?1 AND h.gift=g.id) ORDER BY g.id"
        ))?;
        Ok(stmt.query_map([uin], gift)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn received_gift(&self, receiver: u32, id: u64) -> Result<Option<Gift>> {
        let Ok(id) = i64::try_from(id) else { return Ok(None) };
        Ok(self.conn.query_row(&format!("{GIFTS} WHERE p.receiver = ? AND g.id = ?"), params![receiver, id], gift).optional()?)
    }

    pub fn claim_gift(&mut self, receiver: &PlayerState, id: u64) -> Result<bool> {
        let id = i64::try_from(id).map_err(|_| StoreError::Invalid("gift ID exceeds SQLite integer range".into()))?;
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            "UPDATE rs_mail_gift SET claimed = 1 WHERE id = ? AND claimed = 0
             AND purchase_id IN (SELECT id FROM rs_mail_purchase WHERE receiver = ?)",
            params![id, receiver.uin],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        Self::write_player(&tx, receiver, &[], "A507-claim-gift")?;
        tx.commit()?;
        Ok(true)
    }
}
