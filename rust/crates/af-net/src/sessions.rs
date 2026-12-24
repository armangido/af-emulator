//! Accounts and TGame sessions in the shared SQLite database.
//!
//! Both tables are byte-compatible with the Python server (`account_db.py`,
//! `tgame_ticket_state.py`), so the two servers can share one database during migration:
//!
//! * `accounts`: PBKDF2-HMAC-SHA256 verifier of the client's AP token (lower-case hex MD5 of
//!   the password) in `ap_token_hash/salt/iterations`.
//! * `af_tgame_sessions`: tickets bound to UIN and client IP; the AUTH key and, after CHGSKEY,
//!   the transport key are sealed with AES-256-GCM under `HKDF-SHA256(PRIVATE.PEM bytes)`.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use hmac::Hmac;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::Sha256;
use std::net::IpAddr;
use std::path::Path;

use crate::crypto::{Mode, random_bytes};

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("{0}")]
    Bad(String),
}

pub type Result<T> = std::result::Result<T, SessionError>;

pub const TICKET_TTL_SECONDS: f64 = 300.0;
pub const DEFAULT_SESSION_TTL_SECONDS: f64 = 900.0;
pub const PBKDF2_ITERATIONS: u32 = 600_000;
pub const FIRST_UIN: u32 = 10001;
const HKDF_SALT: &[u8] = b"AssaultFire/TGame/session-store/v1";
const HKDF_INFO: &[u8] = b"SQLite AEAD key derived from server RSA private key";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uin INTEGER NOT NULL UNIQUE CHECK (uin >= 10001),
    username TEXT NOT NULL,
    username_norm TEXT NOT NULL UNIQUE,
    password_hash BLOB NOT NULL,
    password_salt BLOB NOT NULL,
    password_iterations INTEGER NOT NULL,
    ap_token_hash BLOB,
    ap_token_salt BLOB,
    ap_token_iterations INTEGER,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_at TEXT NOT NULL,
    last_login_at TEXT,
    registration_ip TEXT
);
CREATE TABLE IF NOT EXISTS profiles (
    uin INTEGER PRIMARY KEY,
    nickname TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (uin) REFERENCES accounts(uin) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_accounts_status ON accounts(status);
CREATE TABLE IF NOT EXISTS af_tgame_sessions (
    ticket TEXT PRIMARY KEY,
    uin INTEGER NOT NULL CHECK (uin > 0),
    client_ip TEXT NOT NULL,
    auth_key_enc BLOB NOT NULL,
    transport_key_enc BLOB,
    key_mode INTEGER NOT NULL CHECK (key_mode IN (3, 4)),
    state TEXT NOT NULL DEFAULT 'ticket_issued' CHECK (state IN ('ticket_issued', 'transport_ready')),
    created_at REAL NOT NULL,
    last_seen_at REAL NOT NULL,
    ticket_expires_at REAL NOT NULL,
    expires_at REAL NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_af_tgame_sessions_ip_expiry ON af_tgame_sessions(client_ip, expires_at DESC);
CREATE INDEX IF NOT EXISTS idx_af_tgame_sessions_expiry ON af_tgame_sessions(expires_at);
INSERT OR IGNORE INTO meta(key, value) VALUES('schema_version', '1');
";

/// Canonical IP text as Python's `ipaddress` prints it (IPv4-mapped IPv6 folded to IPv4).
pub fn canonical_ip(ip: IpAddr) -> String {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or_else(|| v6.to_string(), |v4| v4.to_string()),
        IpAddr::V4(v4) => v4.to_string(),
    }
}

fn now_f64() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn utc_now_iso() -> String {
    let secs = now_f64() as i64;
    let dt = af_tdr::TdrDateTime::from_unix_utc(secs);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00", dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second)
}

fn valid_ticket(t: &str) -> bool {
    t.len() == 16 && t.bytes().all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c))
}

fn pbkdf2(secret: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2::<Hmac<Sha256>>(secret, salt, iterations, &mut out).expect("HMAC accepts any key length");
    out
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn normalize_username(name: &str) -> Option<String> {
    let n = name.trim();
    let ok = (3..=24).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
    ok.then(|| n.to_lowercase())
}

/// One account as the admin panel lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRow {
    pub uin: u32,
    pub username: String,
    pub nickname: Option<String>,
    pub status: String,
    pub created_at: String,
    pub last_login_at: Option<String>,
    pub registration_ip: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub uin: u32,
    pub username: String,
}

/// One live ticket's key material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketCrypto {
    pub ticket: String,
    pub uin: u32,
    pub mode: Mode,
    pub key: [u8; 16],
}

/// A resumable transport session.
#[derive(Debug, Clone, PartialEq)]
pub struct Resumable {
    pub ticket: String,
    pub uin: u32,
    pub mode: Mode,
    pub transport_key: [u8; 16],
    pub last_seen_at: f64,
}

pub struct SessionStore {
    conn: Connection,
    sealer: Aes256Gcm,
    pub session_ttl: f64,
    pub pbkdf2_iterations: u32,
}

impl SessionStore {
    /// `private_key_pem` must be the exact bytes of PRIVATE.PEM (the sealing key derives from
    /// them, as in Python, so a rotated key makes old rows unreadable and they are dropped).
    pub fn open(path: &Path, private_key_pem: &[u8]) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| SessionError::Bad(format!("cannot create {}: {e}", dir.display())))?;
        }
        Self::with_conn(Connection::open(path)?, private_key_pem)
    }

    pub fn in_memory(private_key_pem: &[u8]) -> Result<Self> {
        Self::with_conn(Connection::open_in_memory()?, private_key_pem)
    }

    fn with_conn(conn: Connection, pem: &[u8]) -> Result<Self> {
        if pem.len() < 64 {
            return Err(SessionError::Bad("server private key is too short to derive the session key".into()));
        }
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        conn.execute_batch(SCHEMA)?;
        // Older account databases lack these nullable columns (same migration as Python).
        let cols: Vec<String> = conn.prepare("PRAGMA table_info(accounts)")?.query_map([], |r| r.get(1))?.collect::<rusqlite::Result<_>>()?;
        for (c, t) in [("ap_token_hash", "BLOB"), ("ap_token_salt", "BLOB"), ("ap_token_iterations", "INTEGER"), ("registration_ip", "TEXT")] {
            if !cols.iter().any(|x| x == c) {
                conn.execute_batch(&format!("ALTER TABLE accounts ADD COLUMN {c} {t}"))?;
            }
        }
        let mut okm = [0u8; 32];
        Hkdf::<Sha256>::new(Some(HKDF_SALT), pem).expand(HKDF_INFO, &mut okm).expect("32 bytes is a valid HKDF length");
        let sealer = Aes256Gcm::new_from_slice(&okm).expect("32-byte key");
        Ok(Self { conn, sealer, session_ttl: DEFAULT_SESSION_TTL_SECONDS, pbkdf2_iterations: PBKDF2_ITERATIONS })
    }

    fn aad(ticket: &str, uin: u32, ip: &str, purpose: &str, mode: Mode) -> String {
        format!("af-tgame-session-v1|{ticket}|{uin}|{ip}|{purpose}|{}", mode as u32)
    }

    fn seal(&self, key: &[u8; 16], aad: &str) -> Vec<u8> {
        let nonce = random_bytes::<12>();
        let ct = self
            .sealer
            .encrypt(&Nonce::from(nonce), Payload { msg: key, aad: aad.as_bytes() })
            .expect("AES-GCM encryption of 16 bytes cannot fail");
        let mut out = nonce.to_vec();
        out.extend(ct);
        out
    }

    fn open_sealed(&self, blob: &[u8], aad: &str) -> Option<[u8; 16]> {
        if blob.len() != 44 {
            return None;
        }
        let nonce: [u8; 12] = blob[..12].try_into().ok()?;
        let pt = self.sealer.decrypt(&Nonce::from(nonce), Payload { msg: &blob[12..], aad: aad.as_bytes() }).ok()?;
        pt.try_into().ok()
    }

    fn prune(&self, now: f64) -> Result<()> {
        self.conn.execute("DELETE FROM af_tgame_sessions WHERE expires_at <= ?1", [now])?;
        Ok(())
    }

    // ------------------------------------------------------------------- accounts

    /// Verify the AP login (`verify_ap_credential`).
    pub fn verify_ap_credential(&self, username: &str, token: &str) -> Result<Option<Account>> {
        let Some(norm) = normalize_username(username) else { return Ok(None) };
        let token = token.trim().to_ascii_lowercase();
        if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let has_bans: bool =
            self.conn.query_row("SELECT 1 FROM sqlite_master WHERE type='table' AND name='account_bans'", [], |_| Ok(true)).optional()?.unwrap_or(false);
        let sql = if has_bans {
            "SELECT a.id, a.uin, a.username, a.status, a.ap_token_hash, a.ap_token_salt, a.ap_token_iterations
             FROM accounts a LEFT JOIN account_bans b ON b.uin = a.uin WHERE a.username_norm = ?1 AND b.uin IS NULL"
        } else {
            "SELECT id, uin, username, status, ap_token_hash, ap_token_salt, ap_token_iterations FROM accounts WHERE username_norm = ?1"
        };
        type Row = (i64, u32, String, String, Option<Vec<u8>>, Option<Vec<u8>>, Option<u32>);
        let row: Option<Row> = self
            .conn
            .query_row(sql, [&norm], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
            .optional()?;
        let Some((id, uin, name, status, Some(hash), Some(salt), Some(iters))) = row else { return Ok(None) };
        if status != "active" || !ct_eq(&pbkdf2(token.as_bytes(), &salt, iters), &hash) {
            return Ok(None);
        }
        self.conn.execute("UPDATE accounts SET last_login_at = ?1 WHERE id = ?2", params![utc_now_iso(), id])?;
        Ok(Some(Account { uin, username: name }))
    }

    /// True when a login name is already registered (case-insensitive, like the login check).
    pub fn account_exists(&self, username: &str) -> Result<bool> {
        let Some(norm) = normalize_username(username) else { return Ok(false) };
        Ok(self.conn.query_row("SELECT 1 FROM accounts WHERE username_norm = ?1", [&norm], |_| Ok(())).optional()?.is_some())
    }

    /// Create an account the way the Python registration does (website password verifier plus
    /// the AP token verifier), for operators and tests.
    pub fn create_account(&self, username: &str, password: &str) -> Result<Account> {
        let norm = normalize_username(username)
            .ok_or_else(|| SessionError::Bad("username must be 3-24 letters, digits, '.', '_' or '-'".into()))?;
        if !(8..=72).contains(&password.chars().count()) {
            return Err(SessionError::Bad("password must be 8-72 characters".into()));
        }
        let iters = self.pbkdf2_iterations;
        let salt = random_bytes::<16>();
        let hash = pbkdf2(password.as_bytes(), &salt, iters);
        self.insert_account(username, &norm, (&hash[..], &salt[..]), &ap_token(password), None)
    }

    /// Create an account from the launcher's first AP login (`[features] auto_register`).
    /// Only the AP token verifier is stored; the website password verifier is random, so the
    /// account cannot sign in anywhere that asks for the plain password.
    pub fn register_from_ap(&self, username: &str, token: &str, ip: IpAddr) -> Result<Account> {
        let norm = normalize_username(username)
            .ok_or_else(|| SessionError::Bad("username must be 3-24 letters, digits, '.', '_' or '-'".into()))?;
        let token = token.trim().to_ascii_lowercase();
        if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(SessionError::Bad("AP token must be 32 hex characters".into()));
        }
        let (hash, salt) = (random_bytes::<32>(), random_bytes::<16>());
        self.insert_account(username, &norm, (&hash[..], &salt[..]), &token, Some(canonical_ip(ip)))
    }

    fn insert_account(&self, username: &str, norm: &str, website: (&[u8], &[u8]), token: &str, ip: Option<String>) -> Result<Account> {
        let iters = self.pbkdf2_iterations;
        let (hash, salt) = website;
        let ap_salt = random_bytes::<16>();
        let ap_hash = pbkdf2(token.as_bytes(), &ap_salt, iters);
        let tx = self.conn.unchecked_transaction()?;
        let max: Option<u32> = tx.query_row("SELECT MAX(uin) FROM accounts", [], |r| r.get(0))?;
        let uin = max.map_or(FIRST_UIN, |m| (m + 1).max(FIRST_UIN));
        let now = utc_now_iso();
        tx.execute(
            "INSERT INTO accounts (uin, username, username_norm, password_hash, password_salt, password_iterations,
                                   ap_token_hash, ap_token_salt, ap_token_iterations, status, created_at, registration_ip)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'active', ?10, ?11)",
            params![uin, username.trim(), norm, hash, salt, iters, &ap_hash[..], &ap_salt[..], iters, now, ip],
        )
        .map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                SessionError::Bad(format!("username {username:?} is taken"))
            }
            e => e.into(),
        })?;
        tx.execute("INSERT OR IGNORE INTO profiles (uin, nickname, created_at) VALUES (?1, NULL, ?2)", params![uin, now])?;
        tx.commit()?;
        Ok(Account { uin, username: username.trim().to_string() })
    }

    /// Create an account from the registration page, remembering the visitor's address.
    pub fn create_account_from_web(&self, username: &str, password: &str, ip: IpAddr) -> Result<Account> {
        let norm = normalize_username(username)
            .ok_or_else(|| SessionError::Bad("username must be 3-24 letters, digits, '.', '_' or '-'".into()))?;
        if !(8..=72).contains(&password.chars().count()) {
            return Err(SessionError::Bad("password must be 8-72 characters".into()));
        }
        let salt = random_bytes::<16>();
        let hash = pbkdf2(password.as_bytes(), &salt, self.pbkdf2_iterations);
        self.insert_account(username, &norm, (&hash[..], &salt[..]), &ap_token(password), Some(canonical_ip(ip)))
    }

    pub fn account_count(&self) -> Result<u64> {
        let n: i64 = self.conn.query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get(0))?;
        Ok(u64::try_from(n).unwrap_or(0))
    }

    /// Accounts for the admin panel, newest first; `search` matches the login name or nickname.
    pub fn list_accounts(&self, search: &str, limit: u32) -> Result<Vec<AccountRow>> {
        let like = format!("%{}%", search.trim().to_lowercase().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut st = self.conn.prepare(
            "SELECT a.uin, a.username, p.nickname, a.status, a.created_at, a.last_login_at, a.registration_ip
             FROM accounts a LEFT JOIN profiles p ON p.uin = a.uin
             WHERE a.username_norm LIKE ?1 ESCAPE '\\' OR lower(coalesce(p.nickname, '')) LIKE ?1 ESCAPE '\\'
             ORDER BY a.uin DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![like, limit], |r| {
            Ok(AccountRow {
                uin: r.get(0)?,
                username: r.get(1)?,
                nickname: r.get(2)?,
                status: r.get(3)?,
                created_at: r.get(4)?,
                last_login_at: r.get(5)?,
                registration_ip: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Login names by UIN, for the online list.
    pub fn usernames(&self, uins: &[u32]) -> Result<Vec<(u32, String)>> {
        let mut st = self.conn.prepare("SELECT username FROM accounts WHERE uin = ?1")?;
        let mut out = Vec::with_capacity(uins.len());
        for &u in uins {
            if let Some(name) = st.query_row([u], |r| r.get::<_, String>(0)).optional()? {
                out.push((u, name));
            }
        }
        Ok(out)
    }

    /// `Some(true)` for an active account, `Some(false)` for a disabled one, `None` if there is none.
    pub fn account_active(&self, uin: u32) -> Result<Option<bool>> {
        Ok(self.conn.query_row("SELECT status FROM accounts WHERE uin = ?1", [uin], |r| r.get::<_, String>(0)).optional()?.map(|s| s == "active"))
    }

    /// Enable or disable logins for an account (`active` or `disabled`).
    pub fn set_account_status(&self, uin: u32, active: bool) -> Result<bool> {
        let status = if active { "active" } else { "disabled" };
        Ok(self.conn.execute("UPDATE accounts SET status = ?1 WHERE uin = ?2", params![status, uin])? == 1)
    }

    /// Set a new password: both the website verifier and the launcher's AP token verifier.
    pub fn set_password(&self, uin: u32, password: &str) -> Result<bool> {
        if !(8..=72).contains(&password.chars().count()) {
            return Err(SessionError::Bad("password must be 8-72 characters".into()));
        }
        let iters = self.pbkdf2_iterations;
        let (salt, ap_salt) = (random_bytes::<16>(), random_bytes::<16>());
        let hash = pbkdf2(password.as_bytes(), &salt, iters);
        let ap_hash = pbkdf2(ap_token(password).as_bytes(), &ap_salt, iters);
        let n = self.conn.execute(
            "UPDATE accounts SET password_hash = ?1, password_salt = ?2, password_iterations = ?3,
                                 ap_token_hash = ?4, ap_token_salt = ?5, ap_token_iterations = ?3 WHERE uin = ?6",
            params![&hash[..], &salt[..], iters, &ap_hash[..], &ap_salt[..], uin],
        )?;
        Ok(n == 1)
    }

    // ------------------------------------------------------------------- tickets

    /// Issue a 16-hex ticket for a successful AP login (`issue_ticket`).
    pub fn issue_ticket(&self, uin: u32, ip: IpAddr, auth_key: &[u8; 16], mode: Mode) -> Result<String> {
        if uin == 0 {
            return Err(SessionError::Bad("cannot issue a ticket for UIN 0".into()));
        }
        let ip = canonical_ip(ip);
        let now = now_f64();
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM af_tgame_sessions WHERE expires_at <= ?1", [now])?;
        let ticket = loop {
            let t: String = random_bytes::<8>().iter().map(|b| format!("{b:02X}")).collect();
            let taken = tx.query_row("SELECT 1 FROM af_tgame_sessions WHERE ticket = ?1", [&t], |_| Ok(())).optional()?.is_some();
            if !taken {
                break t;
            }
        };
        let enc = self.seal(auth_key, &Self::aad(&ticket, uin, &ip, "auth", mode));
        tx.execute(
            "INSERT INTO af_tgame_sessions (ticket, uin, client_ip, auth_key_enc, transport_key_enc, key_mode, state,
                                            created_at, last_seen_at, ticket_expires_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, NULL, ?5, 'ticket_issued', ?6, ?6, ?7, ?8)",
            params![ticket, uin, ip, enc, mode as u32, now, now + TICKET_TTL_SECONDS, now + self.session_ttl],
        )?;
        tx.commit()?;
        Ok(ticket)
    }

    /// Key for the TGame AUTH frame: the ticket must be unexpired and bound to this UIN and IP.
    pub fn ticket_crypto(&self, ticket: &str, uin: u32, ip: IpAddr) -> Result<Option<TicketCrypto>> {
        if !valid_ticket(ticket) || uin == 0 {
            return Ok(None);
        }
        let ip = canonical_ip(ip);
        let now = now_f64();
        self.prune(now)?;
        let row: Option<(Vec<u8>, u32)> = self
            .conn
            .query_row(
                "SELECT auth_key_enc, key_mode FROM af_tgame_sessions
                 WHERE ticket = ?1 AND uin = ?2 AND client_ip = ?3 AND ticket_expires_at > ?4 AND expires_at > ?4",
                params![ticket, uin, ip, now],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((blob, mode)) = row else { return Ok(None) };
        let Some(mode) = Mode::from_wire(mode) else { return Ok(None) };
        match self.open_sealed(&blob, &Self::aad(ticket, uin, &ip, "auth", mode)) {
            Some(key) => Ok(Some(TicketCrypto { ticket: ticket.to_string(), uin, mode, key })),
            None => {
                self.conn.execute("DELETE FROM af_tgame_sessions WHERE ticket = ?1", [ticket])?;
                Ok(None)
            }
        }
    }

    /// Remember the post-CHGSKEY key so a restarted client can RELAY back in.
    pub fn save_transport_key(&self, ticket: &str, uin: u32, ip: IpAddr, key: &[u8; 16], mode: Mode) -> Result<bool> {
        if !valid_ticket(ticket) || uin == 0 {
            return Ok(false);
        }
        let ip = canonical_ip(ip);
        let now = now_f64();
        let enc = self.seal(key, &Self::aad(ticket, uin, &ip, "transport", mode));
        self.prune(now)?;
        let n = self.conn.execute(
            "UPDATE af_tgame_sessions SET transport_key_enc = ?1, key_mode = ?2, state = 'transport_ready',
                    last_seen_at = ?3, expires_at = ?4
             WHERE ticket = ?5 AND uin = ?6 AND client_ip = ?7 AND expires_at > ?3",
            params![enc, mode as u32, now, now + self.session_ttl, ticket, uin, ip],
        )?;
        Ok(n == 1)
    }

    /// Transport sessions that a RELAY from this IP may belong to, newest first.
    pub fn resumable_for_ip(&self, ip: IpAddr) -> Result<Vec<Resumable>> {
        let ip = canonical_ip(ip);
        let now = now_f64();
        self.prune(now)?;
        let rows: Vec<(String, u32, Vec<u8>, u32, f64)> = self
            .conn
            .prepare(
                "SELECT ticket, uin, transport_key_enc, key_mode, last_seen_at FROM af_tgame_sessions
                 WHERE client_ip = ?1 AND state = 'transport_ready' AND transport_key_enc IS NOT NULL AND expires_at > ?2
                 ORDER BY last_seen_at DESC",
            )?
            .query_map(params![ip, now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::new();
        for (ticket, uin, blob, mode, last_seen_at) in rows {
            let key = Mode::from_wire(mode).and_then(|m| self.open_sealed(&blob, &Self::aad(&ticket, uin, &ip, "transport", m)).map(|k| (m, k)));
            match key {
                Some((mode, transport_key)) => out.push(Resumable { ticket, uin, mode, transport_key, last_seen_at }),
                None => {
                    self.conn.execute("DELETE FROM af_tgame_sessions WHERE ticket = ?1", [&ticket])?;
                }
            }
        }
        Ok(out)
    }

    /// Extend a live session while the client is connected.
    pub fn touch(&self, ticket: &str, uin: u32, ip: IpAddr) -> Result<bool> {
        let ip = canonical_ip(ip);
        let now = now_f64();
        self.prune(now)?;
        let n = self.conn.execute(
            "UPDATE af_tgame_sessions SET last_seen_at = ?1, expires_at = ?2
             WHERE ticket = ?3 AND uin = ?4 AND client_ip = ?5 AND expires_at > ?1",
            params![now, now + self.session_ttl, ticket, uin, ip],
        )?;
        Ok(n == 1)
    }
}

/// The client's AP credential for a password: lower-case hex MD5 of its UTF-8 bytes.
pub fn ap_token(password: &str) -> String {
    use md5::{Digest, Md5};
    Md5::digest(password.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEM: &[u8] = b"-----BEGIN PRIVATE KEY-----\nthis is only used as HKDF input in tests, it is long enough\n-----END PRIVATE KEY-----\n";

    fn store() -> SessionStore {
        let mut s = SessionStore::in_memory(PEM).unwrap();
        s.pbkdf2_iterations = 1000;
        s
    }

    #[test]
    fn account_create_and_ap_verify() {
        let s = store();
        let a = s.create_account("Player_1", "correct horse").unwrap();
        assert_eq!(a.uin, 10001);
        assert_eq!(s.create_account("other", "password1").unwrap().uin, 10002);
        assert!(s.create_account("player_1", "password1").is_err());
        let ok = s.verify_ap_credential("PLAYER_1", &ap_token("correct horse")).unwrap();
        assert_eq!(ok.map(|a| a.uin), Some(10001));
        assert_eq!(s.verify_ap_credential("Player_1", &ap_token("wrong pass")).unwrap(), None);
        assert_eq!(s.verify_ap_credential("nobody", &ap_token("correct horse")).unwrap(), None);
    }

    #[test]
    fn register_from_ap_token() {
        let s = store();
        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        let token = ap_token("first login");
        assert!(!s.account_exists("NewPlayer").unwrap());
        let a = s.register_from_ap("NewPlayer", &token.to_uppercase(), ip).unwrap();
        assert!(s.account_exists("newplayer").unwrap());
        assert_eq!(s.verify_ap_credential("newplayer", &token).unwrap().unwrap().uin, a.uin);
        assert!(s.verify_ap_credential("NewPlayer", &ap_token("wrong")).unwrap().is_none());
        assert!(s.register_from_ap("NewPlayer", &token, ip).is_err());
        assert!(s.register_from_ap("Other", "not-a-token", ip).is_err());
    }

    #[test]
    fn ap_token_is_md5_hex() {
        assert_eq!(ap_token("password"), "5f4dcc3b5aa765d61d8327deb882cf99");
    }

    #[test]
    fn ticket_lifecycle_is_bound_to_uin_and_ip() {
        let s = store();
        let ip: IpAddr = "10.0.0.5".parse().unwrap();
        let other: IpAddr = "10.0.0.6".parse().unwrap();
        let key = *b"AUTHKEY_16_BYTES";
        let t = s.issue_ticket(10001, ip, &key, Mode::Mode3).unwrap();
        assert!(valid_ticket(&t));
        assert_eq!(s.ticket_crypto(&t, 10001, ip).unwrap().map(|c| c.key), Some(key));
        assert_eq!(s.ticket_crypto(&t, 10002, ip).unwrap(), None);
        assert_eq!(s.ticket_crypto(&t, 10001, other).unwrap(), None);
        let mapped: IpAddr = "::ffff:10.0.0.5".parse().unwrap();
        assert!(s.ticket_crypto(&t, 10001, mapped).unwrap().is_some());
        assert!(s.resumable_for_ip(ip).unwrap().is_empty());
        assert!(s.save_transport_key(&t, 10001, ip, b"LOCAL_GAME_KEY01", Mode::Mode3).unwrap());
        let r = s.resumable_for_ip(ip).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].transport_key, *b"LOCAL_GAME_KEY01");
        assert!(s.touch(&t, 10001, ip).unwrap());
    }

    #[test]
    fn rotated_private_key_drops_unreadable_rows() {
        let dir = std::env::temp_dir().join(format!("af-net-sess-{}", std::process::id()));
        let path = dir.join("s.sqlite3");
        let ip: IpAddr = "127.0.0.1".parse().unwrap();
        let t = {
            let s = SessionStore::open(&path, PEM).unwrap();
            s.issue_ticket(10001, ip, b"AUTHKEY_16_BYTES", Mode::Mode3).unwrap()
        };
        let mut other = PEM.to_vec();
        other.push(b'x');
        let s2 = SessionStore::open(&path, &other).unwrap();
        assert_eq!(s2.ticket_crypto(&t, 10001, ip).unwrap(), None);
        let s3 = SessionStore::open(&path, PEM).unwrap();
        assert_eq!(s3.ticket_crypto(&t, 10001, ip).unwrap(), None, "row was deleted");
        std::fs::remove_dir_all(dir).ok();
    }
}
