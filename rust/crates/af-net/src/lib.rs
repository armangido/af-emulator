//! Assault Fire PH login and transport, reverse engineered from the PH client and ported from
//! the Python server's live-verified implementation.
//!
//! The login sequence the client walks through:
//!
//! 1. VERSION (9060): version check echo ([`auth::version_response`]).
//! 2. AUTH (8000): RSA + Diffie-Hellman handshake, then the AP login over AES
//!    ([`auth::handshake`], [`auth::parse_verify`]); success issues a 16-hex ticket
//!    ([`sessions::SessionStore::issue_ticket`]).
//! 3. DIR (9010): server list ([`dir::response`]).
//! 4. ROLE (65005) from the launcher: TACC role query ([`role`]).
//! 5. ROLE (65005) and ZONE (65006) from TGame: TPDU AUTH with the ticket, SYN/SYNACK,
//!    CHGSKEY, then encrypted application frames ([`tpdu`], [`conn`]).

pub mod auth;
pub mod client;
pub mod conn;
pub mod crypto;
pub mod dir;
pub mod role;
pub mod sessions;
pub mod tpdu;
