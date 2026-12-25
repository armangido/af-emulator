//! PH settings and friend annotations. The generated codec retains the full
//! preference and binding arrays, including unknown mode bits and client CRCs.
use crate::{Result, Store, StoreError};
use af_proto::settings::{C2ZN_ReqFriendDemand, EOMI_FRIENDDEMAND, EOMI_FRIENDDEMAND_FAIL};
use af_proto::{Message, TdrStruct};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use std::collections::HashMap;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rs_settings (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    cmd INTEGER NOT NULL,
    body BLOB NOT NULL,
    PRIMARY KEY (uin, cmd)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS rs_match_private (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    kind INTEGER NOT NULL,
    private INTEGER NOT NULL,
    PRIMARY KEY (uin, kind)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS rs_friend_remark (
    uin INTEGER NOT NULL, friend INTEGER NOT NULL, remark TEXT NOT NULL,
    PRIMARY KEY (uin, friend),
    FOREIGN KEY (uin, friend) REFERENCES rs_friend(uin, friend_uin) ON DELETE CASCADE
) WITHOUT ROWID;
-- The old byte-only table cannot contain any PH ImpId. Leave it untouched.
CREATE TABLE IF NOT EXISTS rs_friend_impression_ph (
    seq INTEGER PRIMARY KEY, author INTEGER NOT NULL, friend INTEGER NOT NULL,
    impression INTEGER NOT NULL CHECK (impression BETWEEN 1001 AND 1048),
    UNIQUE (author, friend, impression),
    FOREIGN KEY (author, friend) REFERENCES rs_friend(uin, friend_uin) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS rs_impression_ph_target ON rs_friend_impression_ph(friend,seq);
CREATE TABLE IF NOT EXISTS rs_sns_presence (
    uin INTEGER PRIMARY KEY REFERENCES player_profiles(uin) ON DELETE CASCADE,
    login INTEGER NOT NULL DEFAULT 0, logout INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS rs_hidden_gifts (
    uin INTEGER NOT NULL REFERENCES player_profiles(uin) ON DELETE CASCADE,
    gift INTEGER NOT NULL REFERENCES rs_mail_gift(id) ON DELETE CASCADE,
    PRIMARY KEY (uin, gift)
) WITHOUT ROWID;
";

#[derive(Debug, PartialEq)]
pub enum Impression {
    Added,
    Duplicate,
    Full,
    NotFriend,
}

#[derive(Default)]
pub struct FriendAnnotation {
    pub remark: String,
    pub impressions: Vec<i32>,
    pub last_login: u32,
}

impl Store {
    pub fn save_setting<M: Message>(&self, uin: u32, value: &M) -> Result<()> {
        let bytes = value.to_bytes().map_err(|e| StoreError::Invalid(e.to_string()))?;
        self.conn.execute(
            "INSERT INTO rs_settings VALUES (?,?,?) ON CONFLICT(uin,cmd) DO UPDATE SET body=excluded.body",
            params![uin, M::CMD, bytes],
        )?;
        Ok(())
    }

    pub fn setting<M: Message>(&self, uin: u32) -> Result<Option<M>> {
        let bytes: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT body FROM rs_settings WHERE uin=? AND cmd=?", params![uin, M::CMD], |r| {
                r.get(0)
            })
            .optional()?;
        bytes
            .map(|b| M::from_bytes(&b).map_err(|e| StoreError::Invalid(format!("{}: {e}", M::SPEC.name))))
            .transpose()
    }

    pub fn set_match_private(&self, uin: u32, kind: u8, private: bool) -> Result<()> {
        self.conn.execute(
            "INSERT INTO rs_match_private VALUES(?,?,?) ON CONFLICT(uin,kind) DO UPDATE SET private=excluded.private",
            params![uin, kind, private],
        )?;
        Ok(())
    }

    pub fn match_private(&self, uin: u32, kind: u8) -> Result<Option<bool>> {
        Ok(self
            .conn
            .query_row(
                "SELECT private FROM rs_match_private WHERE uin=? AND kind=?",
                params![uin, kind],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_friend_remark(&self, uin: u32, friend: u32, remark: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO rs_friend_remark
            SELECT uin,friend_uin,? FROM rs_friend WHERE uin=? AND friend_uin=?
            ON CONFLICT(uin,friend) DO UPDATE SET remark=excluded.remark",
            params![remark, uin, friend],
        )?;
        Ok(())
    }

    // Read an entire contact list in one query for A323 and the QQ batches.
    pub fn friend_annotations(&self, uin: u32) -> Result<HashMap<u32, FriendAnnotation>> {
        let mut stmt = self.conn.prepare(
            "SELECT f.friend_uin, coalesce(r.remark,''), coalesce(p.login,0), i.impression
             FROM rs_friend f
             LEFT JOIN rs_friend_remark r ON r.uin=f.uin AND r.friend=f.friend_uin
             LEFT JOIN rs_sns_presence p ON p.uin=f.friend_uin
             LEFT JOIN rs_friend_impression_ph i ON i.author=f.uin AND i.friend=f.friend_uin
             WHERE f.uin=? ORDER BY i.seq",
        )?;
        let mut annotations = HashMap::new();
        let mut rows = stmt.query([uin])?;
        while let Some(row) = rows.next()? {
            let annotation = annotations.entry(row.get(0)?).or_insert(FriendAnnotation {
                remark: row.get(1)?,
                last_login: row.get(2)?,
                impressions: Vec::new(),
            });
            if let Some(id) = row.get::<_, Option<i32>>(3)? {
                annotation.impressions.push(id);
            }
        }
        Ok(annotations)
    }

    // GfxMovie_PlayerDetailInfo.OnChooseImpression caps each author's EvaluateData at three.
    pub fn impress(&mut self, author: u32, friend: u32, id: i32) -> Result<Impression> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (count, seen): (u8, bool) = tx.query_row(
            "SELECT count(*),count(*) FILTER(WHERE impression=?) FROM rs_friend_impression_ph WHERE author=? AND friend=?",
            params![id, author, friend],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if seen {
            return Ok(Impression::Duplicate);
        }
        if count >= 3 {
            return Ok(Impression::Full);
        }
        let added = tx.execute(
            "INSERT INTO rs_friend_impression_ph(author,friend,impression)
            SELECT uin,friend_uin,? FROM rs_friend WHERE uin=? AND friend_uin=?",
            params![id, author, friend],
        )?;
        tx.commit()?;
        Ok(if added == 1 { Impression::Added } else { Impression::NotFriend })
    }

    pub fn impressions(&self, friend: u32) -> Result<Vec<(u32, i32)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT author,impression FROM rs_friend_impression_ph WHERE friend=? ORDER BY seq DESC")?;
        Ok(stmt
            .query_map([friend], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn sns_presence(&self, uin: u32, online: bool, now: u32) -> Result<()> {
        let sql = if online {
            "INSERT INTO rs_sns_presence(uin,login) VALUES(?,?) ON CONFLICT(uin) DO UPDATE SET login=excluded.login"
        } else {
            "UPDATE rs_sns_presence SET logout=?2 WHERE uin=?1"
        };
        self.conn.execute(sql, [uin, now])?;
        Ok(())
    }

    pub fn card_profile(&self, uin: u32) -> Result<Option<(i32, u32, u32)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT experience,coalesce(login,0),coalesce(logout,0)
            FROM player_profiles LEFT JOIN rs_sns_presence USING(uin) WHERE uin=?",
                [uin],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    // TGame 0x14dcb90 starts pruning at index 20. Only hide history for
    // its viewer. A paid gift stays claimable and the other party keeps their copy.
    pub fn hide_gift_history(&mut self, uin: u32, ids: &[u64]) -> Result<()> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for id in ids.iter().filter_map(|&v| i64::try_from(v).ok()) {
            tx.execute(
                "INSERT OR IGNORE INTO rs_hidden_gifts
                SELECT ?1,g.id FROM rs_mail_gift g JOIN rs_mail_purchase p ON p.id=g.purchase_id
                WHERE g.id=?2 AND ((p.payer=?1 AND p.receiver<>?1) OR (p.receiver=?1 AND g.claimed=1))",
                params![uin, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // A31A has a 32-bit RequestId even though MsgId is 64-bit.
    // Never persist a request that would fail encoding on every login.
    pub fn save_demand(&mut self, msg: &crate::mail::NewMail<'_>) -> Result<u64> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = crate::mail::insert_mail(&tx, msg)?;
        if id > u64::from(u32::MAX) {
            return Err(StoreError::Invalid("demand request ID overflow".into()));
        }
        tx.commit()?;
        Ok(id)
    }

    // A31B is a refusal. Match the authenticated payer, original requester,
    // request ID and cart before consuming the message and creating its reply.
    pub fn refuse_demand(
        &mut self,
        payer: u32,
        nickname: &str,
        id: u32,
        requester: u32,
        demand: &C2ZN_ReqFriendDemand,
        now: i64,
    ) -> Result<Option<u64>> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let body: Option<Vec<u8>> = tx
            .query_row(
                "SELECT content FROM rs_mail_message WHERE id=? AND receiver=? AND sender=? AND operator_id=?",
                params![id, payer, requester, EOMI_FRIENDDEMAND],
                |r| r.get(0),
            )
            .optional()?;
        let Some(body) = body else { return Ok(None) };
        let original = C2ZN_ReqFriendDemand::from_bytes(&body).map_err(|e| StoreError::Invalid(e.to_string()))?;
        if original.payer_uin != u64::from(payer)
            || original.commodity_id != demand.commodity_id
            || original.price_index != demand.price_index
        {
            return Ok(None);
        }
        tx.execute("DELETE FROM rs_mail_message WHERE id=?", [id])?;
        let body = demand.to_bytes().map_err(|e| StoreError::Invalid(e.to_string()))?;
        tx.execute(
            "INSERT INTO rs_mail_message(receiver,sender,sender_nickname,operator_id,content,sent_at) VALUES(?,?,?,?,?,?)",
            params![requester, payer, nickname, EOMI_FRIENDDEMAND_FAIL, body, now],
        )?;
        let reply = tx.last_insert_rowid() as u64;
        tx.commit()?;
        Ok(Some(reply))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::NewMail;

    #[test]
    fn oversized_request_id_leaves_no_unreadable_mail() {
        let mut store = Store::in_memory().unwrap();
        store
            .conn
            .execute_batch(
                "INSERT INTO player_profiles(uin,current_role_gid,current_bag_gid,next_gid,created_at,updated_at)
             VALUES (10001,0,0,1,'','');
             INSERT INTO sqlite_sequence(name,seq) VALUES('rs_mail_message',4294967294);",
            )
            .unwrap();
        let msg = NewMail {
            receiver: 10001,
            sender: 10002,
            sender_nickname: "Ben",
            operator_id: EOMI_FRIENDDEMAND,
            content: &C2ZN_ReqFriendDemand::default().to_bytes().unwrap(),
            sent_at: 1,
        };
        assert_eq!(store.save_demand(&msg).unwrap(), u64::from(u32::MAX));
        assert!(store.save_demand(&msg).is_err());
        assert_eq!(store.mailbox(10001).unwrap().len(), 1);
    }
}
