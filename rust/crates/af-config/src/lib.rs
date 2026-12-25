//! `server.toml` for the Rust emulator, laid out like the Ni-Zhan-Server-Emulator file:
//! one table per concern, every key optional with a documented default, unknown keys rejected
//! so typos fail loudly. See `rust/server.example.toml` for the annotated template.

use serde::Deserialize;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: std::io::Error },
    #[error("invalid TOML in {path}: {source}")]
    Parse { path: PathBuf, source: Box<toml::de::Error> },
    #[error("invalid setting {key}: {reason}")]
    Invalid { key: &'static str, reason: String },
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ServerToml {
    pub game: GameConfig,
    pub server: ServerConfig,
    pub network: NetworkConfig,
    pub features: FeaturesConfig,
    pub daily: DailyConfig,
    pub dsm: DsmConfig,
    pub dedicated_server: DedicatedServerConfig,
    pub player: PlayerConfig,
    pub inventory: InventoryConfig,
    pub shop: ShopConfig,
    pub logging: LoggingConfig,
    pub web: WebConfig,
    /// Main channels and their sub-channels, in the order the channel list shows them.
    /// Empty = one main channel with two sub-channels (see [`ServerToml::main_channels`]).
    pub channels: Vec<MainChannelConfig>,
}

/// Only deterministic, catalog-backed transactions can be enabled.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct DailyConfig {
    pub lottery_purchases: bool,
    pub part_exchanges: bool,
    pub reward_card_exchanges: bool,
    pub account_cards: bool,
    // NOT DERIVED: these payouts have no complete PH server rules.
    pub rank_awards: bool,
    pub activity_rewards: bool,
    pub lucky_draw: bool,
    pub lottery_fire: bool,
    pub prop_exchange: bool,
    pub fortune_exchange: bool,
    pub use_card: bool,
}

/// `MainChnlType` values from `proto_c2zn.tdr` (`MainChnl_*`), the same numbers as the
/// client's `MainChannelTypeEnum`. The client itself keeps players out of `rookie`, `master`
/// and `expert` by rank, out of `clan` without a clan, and shows `bio` only in the Bio world.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MainChannelType {
    Rookie,
    #[default]
    Normal,
    Master,
    Clan,
    Expert,
    Bio,
}

impl MainChannelType {
    pub fn wire(self) -> u16 {
        match self {
            Self::Rookie => 1,
            Self::Normal => 2,
            Self::Master => 3,
            Self::Clan => 4,
            Self::Expert => 5,
            Self::Bio => 0x10,
        }
    }
}

/// One `[[channels]]` entry: a main channel and its sub-channels.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MainChannelConfig {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: MainChannelType,
    /// Players allowed in each sub-channel.
    pub sub_capacity: u32,
    /// Sub-channel names, in order. At most 16.
    pub sub_channels: Vec<String>,
}

impl Default for MainChannelConfig {
    fn default() -> Self {
        Self { name: "Local Channel".into(), kind: MainChannelType::Normal, sub_capacity: 100, sub_channels: vec!["Channel 1".into(), "Channel 2".into()] }
    }
}

/// A main channel with its IDs filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainChannel {
    /// 1, 2, ... in config order.
    pub id: u16,
    pub name: String,
    pub kind: MainChannelType,
    pub sub_capacity: u32,
    /// (sub-channel ID, name). Sub-channel IDs are unique across all main channels, because the
    /// client looks a sub-channel up by its ID alone (`QuerySubChannelInfo(SubChannelId)`).
    pub subs: Vec<(u32, String)>,
}

/// Who may open a part of the web site, judged by the visitor's address.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum WebAccess {
    /// Only this computer (127.0.0.1 / ::1). Default.
    #[default]
    Local,
    /// This computer and private network addresses (10.x, 172.16-31.x, 192.168.x, link-local).
    Lan,
    /// Anyone who can reach the port, including the internet.
    Any,
}

/// The built-in web site: player registration and the admin panel (`af-server serve`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WebConfig {
    pub enabled: bool,
    pub port: u16,
    /// The registration page (create a game account).
    pub registration: bool,
    pub registration_access: WebAccess,
    /// Accounts one address may register per hour.
    pub registrations_per_ip_per_hour: u32,
    /// The admin panel is off while no admin password is set.
    pub admin_access: WebAccess,
    pub admin_password: String,
    /// File with the admin password in its first line; wins over `admin_password`.
    pub admin_password_file: Option<PathBuf>,
}

impl Default for WebConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            port: 8080,
            registration: true,
            registration_access: WebAccess::Local,
            registrations_per_ip_per_hour: 3,
            admin_access: WebAccess::Local,
            admin_password: String::new(),
            admin_password_file: None,
        }
    }
}

impl WebConfig {
    /// Listen on every network card only when some part of the site is open beyond this PC.
    pub fn bind(&self) -> std::net::IpAddr {
        let local = self.registration_access == WebAccess::Local && self.admin_access == WebAccess::Local;
        if local { Ipv4Addr::LOCALHOST.into() } else { Ipv4Addr::UNSPECIFIED.into() }
    }

    /// The admin password from `admin_password_file` or `admin_password`; `None` = panel off.
    pub fn admin_password(&self) -> Result<Option<String>, ConfigError> {
        let pw = match &self.admin_password_file {
            Some(path) => std::fs::read_to_string(path)
                .map_err(|source| ConfigError::Read { path: path.clone(), source })?
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string(),
            None => self.admin_password.clone(),
        };
        if pw.is_empty() {
            return Ok(None);
        }
        if pw.chars().count() < 10 {
            return Err(ConfigError::Invalid { key: "web.admin_password", reason: "must be at least 10 characters".into() });
        }
        Ok(Some(pw))
    }
}

/// How strictly the protocol layouts are checked against the game's own `proto_c2zn.tdr`.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum VerifyMode {
    /// Refuse to start on any mismatch (default).
    #[default]
    Strict,
    /// Log mismatches and keep going.
    Warn,
    /// Skip the check (no game files available, e.g. CI).
    Off,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GameConfig {
    /// Assault Fire PH install folder (contains `TGame/` and `Binaries/`).
    pub root: PathBuf,
    /// Override for `<root>/TGame/TDR`.
    pub tdr_dir: Option<PathBuf>,
    /// Override for `<root>/TGame/Config` (DefaultItemLibrary.ini, DefaultCommodityLibrary.ini).
    pub config_dir: Option<PathBuf>,
    pub verify_protocol: VerifyMode,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self { root: PathBuf::from(r"D:\AssaultFirePH"), tdr_dir: None, config_dir: None, verify_protocol: VerifyMode::Strict }
    }
}

impl GameConfig {
    pub fn tdr_dir(&self) -> PathBuf {
        self.tdr_dir.clone().unwrap_or_else(|| self.root.join("TGame").join("TDR"))
    }
    pub fn config_dir(&self) -> PathBuf {
        self.config_dir.clone().unwrap_or_else(|| self.root.join("TGame").join("Config"))
    }
    pub fn proto_c2zn(&self) -> PathBuf {
        self.tdr_dir().join("proto_c2zn.tdr")
    }
    pub fn proto_c2geo(&self) -> PathBuf {
        self.tdr_dir().join("proto_c2geo.tdr")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    /// Address advertised to the client (DIR, zone lists, channel lists).
    pub host: Ipv4Addr,
    /// Address the listeners bind to.
    pub bind: Ipv4Addr,
    /// Server name shown in the launcher's server list.
    pub name: String,
    pub game_version: String,
    /// Shared SQLite database; same schema as the Python server, so existing players carry over.
    pub database: PathBuf,
    pub private_key: PathBuf,
    pub idle_close: f64,
    pub max_connections: u32,
    pub max_connections_per_ip: u32,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: Ipv4Addr::LOCALHOST,
            bind: Ipv4Addr::UNSPECIFIED,
            name: "Assault Fire Local".into(),
            game_version: "1.0.0.24".into(),
            database: PathBuf::from("server/assaultfire_accounts.sqlite3"),
            private_key: PathBuf::from("server/PRIVATE.PEM"),
            idle_close: 45.0,
            max_connections: 4096,
            max_connections_per_ip: 256,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkConfig {
    pub version_port: u16,
    pub auth_port: u16,
    pub dir_port: u16,
    pub role_port: u16,
    pub zone_port: u16,
    pub ds_port_base: u16,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self { version_port: 9060, auth_port: 8000, dir_port: 9010, role_port: 65005, zone_port: 65006, ds_port_base: 65008 }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FeaturesConfig {
    pub enable_accounts: bool,
    /// Create an account on the first launcher login with an unknown name, using the password
    /// typed there. For a private test server only; off by default.
    pub auto_register: bool,
    pub enable_mall: bool,
    /// Durability repair (C2ZN_ReqPropRenew, 0xA50B).
    pub enable_renew: bool,
    /// Time extension (C2ZN_ReqPropAddAvaildPeriod, 0xA509).
    pub enable_add_period: bool,
    /// Gifts to other players (Consignne != self). Off by default; parts are not yet confirmed in the client.
    pub enable_gifts: bool,
}

impl Default for FeaturesConfig {
    fn default() -> Self {
        Self { enable_accounts: true, auto_register: false, enable_mall: true, enable_renew: true, enable_add_period: true, enable_gifts: false }
    }
}

/// NOT DERIVED: the PH executable has a stub heartbeat. Only an explicit
/// loopback test transport is supported. Port from DefaultTGNet.ini.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DsmConfig {
    pub enabled: bool,
    pub synthetic_tcp: bool,
    pub port: u16,
    pub response_timeout_ms: u32,
}

impl Default for DsmConfig {
    fn default() -> Self {
        Self { enabled: false, synthetic_tcp: false, port: 9002, response_timeout_ms: 0 }
    }
}

/// The dedicated game server a room is handed to when its owner starts the match
/// (`ZN2C_NtfStartMatch.DSInfo`). Rooms work without it; only Start needs it.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DedicatedServerConfig {
    /// Off: Start answers "cannot find a game server" (ZONE_GAME_CANNOT_FIND_DSAGENT).
    pub enabled: bool,
    /// Address the client connects to; empty means `[server] host`.
    pub host: String,
    /// UDP port the dedicated server listens on.
    pub port: u16,
    /// Send `host` as a domain name instead of an IPv4 address (GameServerInfo.IsUseDomain).
    pub use_domain: bool,
    /// AES-128 key for the client's UDP socket to the server, 32 hex digits. The client uses
    /// whatever the lobby sends, so it must match the server's key. All zeros by default.
    pub key: String,
    /// File with the 16 raw key bytes, read at start; wins over `key`. Keeps the key out of
    /// this file.
    pub key_file: Option<PathBuf>,
    /// Join tickets: the secret shared with the Linux server (NZQQ_AFPH_LOBBY_SECRET_FILE), at least 16
    /// characters. Every player then gets an own key and `key`/`key_file` are not used. Empty: no tickets.
    pub secret: String,
    /// File with the secret in its first line; wins over `secret`.
    pub secret_file: Option<PathBuf>,
    /// TCP port on which the Linux server takes the tickets (NZQQ_AFPH_LOBBY_PORT).
    pub lobby_port: u16,
}

impl Default for DedicatedServerConfig {
    fn default() -> Self {
        Self { enabled: false, host: String::new(), port: 7777, use_domain: false, key: "0".repeat(32), key_file: None, secret: String::new(), secret_file: None, lobby_port: 7791 }
    }
}

impl DedicatedServerConfig {
    /// The 16-byte key from `key_file` or `key`.
    pub fn key_bytes(&self) -> Result<[u8; 16], ConfigError> {
        if let Some(path) = &self.key_file {
            let raw = std::fs::read(path).map_err(|source| ConfigError::Read { path: path.clone(), source })?;
            return raw.try_into().map_err(|v: Vec<u8>| ConfigError::Invalid {
                key: "dedicated_server.key_file",
                reason: format!("must hold exactly 16 bytes, has {}", v.len()),
            });
        }
        parse_key_hex(&self.key)
    }

    /// The secret for join tickets; `None` when they are off.
    pub fn ticket_secret(&self) -> Result<Option<String>, ConfigError> {
        let (key, text) = match &self.secret_file {
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read { path: path.clone(), source })?;
                ("dedicated_server.secret_file", text.lines().next().unwrap_or_default().trim().to_owned())
            }
            None if self.secret.is_empty() => return Ok(None),
            None => ("dedicated_server.secret", self.secret.clone()),
        };
        if text.len() < 16 || text.contains(char::is_whitespace) {
            return Err(ConfigError::Invalid { key, reason: "needs at least 16 characters and no spaces".into() });
        }
        Ok(Some(text))
    }
}

fn parse_key_hex(text: &str) -> Result<[u8; 16], ConfigError> {
    let bad = |reason: &str| ConfigError::Invalid { key: "dedicated_server.key", reason: reason.into() };
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if digits.len() != 32 {
        return Err(bad("must be 32 hex digits (16 bytes)"));
    }
    let mut out = [0u8; 16];
    for (i, pair) in digits.chunks(2).enumerate() {
        let s = std::str::from_utf8(pair).map_err(|_| bad("not hex"))?;
        out[i] = u8::from_str_radix(s, 16).map_err(|_| bad("not hex"))?;
    }
    Ok(out)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlayerConfig {
    pub nickname: String,
    /// Starting wallet for a brand-new account (AP is the protocol's TP).
    pub starting_ap: u32,
    pub starting_gp: u32,
    pub starting_mp: u32,
    /// UIN whose high word marks canonical GIDs in the shared database (Python `V109_UIN`).
    pub template_uin: u32,
}

impl Default for PlayerConfig {
    fn default() -> Self {
        Self { nickname: "LocalAF".into(), starting_ap: 100_000, starting_gp: 100_000, starting_mp: 100_000, template_uin: 10001 }
    }
}

/// Which command carries the per-operation echo after A009.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PropNotifyCmd {
    /// Opt-in A00B replay for compatibility testing.
    Metalib,
    /// The A009 handler already applies the change. A00A is a different
    /// structure, so accept the historical configuration without sending it.
    #[default]
    #[serde(alias = "legacy-a00a")]
    None,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InventoryConfig {
    /// Props per ZN2C_NtfPlayerProps packet (compiled capacity is 5).
    pub player_props_per_packet: usize,
    /// Props per ZN2C_NtfUpdatePlayerProperty packet (compiled capacity 100; PH was
    /// live-tested with 5, so 5 stays the default).
    pub update_props_per_packet: usize,
    pub prop_operation_notify: PropNotifyCmd,
    /// Validity for starter items in hours; <= 0 means permanent.
    pub starter_avail_hours: i32,
    /// How often online players are checked for expired props, in seconds.
    pub expire_check_seconds: u64,
}

impl Default for InventoryConfig {
    fn default() -> Self {
        Self {
            player_props_per_packet: 5,
            update_props_per_packet: 5,
            prop_operation_notify: PropNotifyCmd::None,
            starter_avail_hours: -1,
            expire_check_seconds: 60,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShopConfig {
    /// ZN2C_ResShopConfHash.Url (empty = no download offered).
    pub conf_url: String,
    /// Reply with the client's own hash so it keeps its local catalog (Python behaviour).
    pub echo_client_hash: bool,
    /// Money-flow rows replayed at login (Consumer List).
    pub moneyflow_replay_limit: usize,
}

impl Default for ShopConfig {
    fn default() -> Self {
        Self { conf_url: String::new(), echo_client_hash: true, moneyflow_replay_limit: 360 }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LoggingConfig {
    pub level: String,
    pub path: PathBuf,
    /// "off" or "full" (raw decrypted zone bodies, private).
    pub packet_capture: String,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self { level: "info".into(), path: PathBuf::from(".logs/af-server.log"), packet_capture: "off".into() }
    }
}

impl ServerToml {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read { path: path.into(), source })?;
        Self::parse(&text).map_err(|e| match e {
            ConfigError::Parse { source, .. } => ConfigError::Parse { path: path.into(), source },
            other => other,
        })
    }

    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let cfg: Self = toml::from_str(text).map_err(|e| ConfigError::Parse { path: PathBuf::from("<string>"), source: Box::new(e) })?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// The configured channels with IDs, or the default (one "Local Channel" with two sub-channels).
    pub fn main_channels(&self) -> Vec<MainChannel> {
        let configured;
        let list = if self.channels.is_empty() {
            configured = vec![MainChannelConfig::default()];
            &configured
        } else {
            &self.channels
        };
        let mut next_sub = 1u32;
        list.iter()
            .enumerate()
            .map(|(i, c)| MainChannel {
                id: i as u16 + 1,
                name: c.name.clone(),
                kind: c.kind,
                sub_capacity: c.sub_capacity,
                subs: c
                    .sub_channels
                    .iter()
                    .map(|n| {
                        next_sub += 1;
                        (next_sub - 1, n.clone())
                    })
                    .collect(),
            })
            .collect()
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.dsm.enabled && (!self.dsm.synthetic_tcp || self.dsm.port == 0 || self.dsm.response_timeout_ms == 0) {
            return Err(ConfigError::Invalid { key: "dsm", reason: "requires synthetic_tcp, a port and a nonzero response_timeout_ms".into() });
        }
        // Fail closed instead of accepting an unsupported reward switch.
        for (key, enabled) in [
            ("daily.rank_awards", self.daily.rank_awards),
            ("daily.activity_rewards", self.daily.activity_rewards),
            ("daily.lucky_draw", self.daily.lucky_draw),
            ("daily.lottery_fire", self.daily.lottery_fire),
            ("daily.prop_exchange", self.daily.prop_exchange),
            ("daily.fortune_exchange", self.daily.fortune_exchange),
            ("daily.use_card", self.daily.use_card),
        ] {
            if enabled {
                return Err(ConfigError::Invalid { key, reason: "NOT DERIVED: incomplete PH reward or eligibility data".into() });
            }
        }
        // ZoneChannelListInfo.Zones holds 5 entries (one per main channel), ZoneChannelInfo.Channels 16,
        // and names are string[32] (31 bytes and the terminator).
        if self.channels.len() > 5 {
            return Err(ConfigError::Invalid { key: "channels", reason: "at most 5 main channels (ZoneChannelListInfo.Zones[5])".into() });
        }
        for c in &self.channels {
            if c.name.is_empty() || c.name.len() > 31 {
                return Err(ConfigError::Invalid { key: "channels.name", reason: format!("{:?}: 1 to 31 bytes", c.name) });
            }
            if c.sub_channels.is_empty() || c.sub_channels.len() > 16 {
                return Err(ConfigError::Invalid { key: "channels.sub_channels", reason: format!("{}: 1 to 16 sub-channels", c.name) });
            }
            if let Some(n) = c.sub_channels.iter().find(|n| n.is_empty() || n.len() > 31) {
                return Err(ConfigError::Invalid { key: "channels.sub_channels", reason: format!("{n:?}: 1 to 31 bytes") });
            }
            if c.sub_capacity == 0 {
                return Err(ConfigError::Invalid { key: "channels.sub_capacity", reason: "must be at least 1".into() });
            }
        }
        let inv = &self.inventory;
        if !(1..=5).contains(&inv.player_props_per_packet) {
            return Err(ConfigError::Invalid { key: "inventory.player_props_per_packet", reason: "must be 1..=5 (PropInfo[5])".into() });
        }
        if !(1..=100).contains(&inv.update_props_per_packet) {
            return Err(ConfigError::Invalid { key: "inventory.update_props_per_packet", reason: "must be 1..=100".into() });
        }
        if self.player.template_uin < 10001 {
            return Err(ConfigError::Invalid { key: "player.template_uin", reason: "UINs start at 10001".into() });
        }
        if self.web.enabled && self.web.port == 0 {
            return Err(ConfigError::Invalid { key: "web.port", reason: "must not be 0".into() });
        }
        if self.web.admin_password_file.is_none() && !self.web.admin_password.is_empty() && self.web.admin_password.chars().count() < 10 {
            return Err(ConfigError::Invalid { key: "web.admin_password", reason: "must be at least 10 characters".into() });
        }
        if self.shop.conf_url.len() >= 256 {
            return Err(ConfigError::Invalid { key: "shop.conf_url", reason: "must be under 256 bytes".into() });
        }
        if !matches!(self.logging.packet_capture.as_str(), "off" | "full") {
            return Err(ConfigError::Invalid { key: "logging.packet_capture", reason: "use \"off\" or \"full\"".into() });
        }
        let ds = &self.dedicated_server;
        if ds.key_file.is_none() {
            parse_key_hex(&ds.key)?;
        }
        if ds.secret_file.is_none() {
            ds.ticket_secret()?;
        }
        if ds.lobby_port == 0 {
            return Err(ConfigError::Invalid { key: "dedicated_server.lobby_port", reason: "port 0".into() });
        }
        if ds.enabled && ds.port == 0 {
            return Err(ConfigError::Invalid { key: "dedicated_server.port", reason: "port 0".into() });
        }
        if ds.use_domain && ds.host.is_empty() {
            return Err(ConfigError::Invalid { key: "dedicated_server.host", reason: "use_domain needs a host name".into() });
        }
        if !ds.use_domain && !ds.host.is_empty() && ds.host.parse::<Ipv4Addr>().is_err() {
            return Err(ConfigError::Invalid { key: "dedicated_server.host", reason: "not an IPv4 address (set use_domain = true for a name)".into() });
        }
        if ds.host.len() >= 128 {
            return Err(ConfigError::Invalid { key: "dedicated_server.host", reason: "must be under 128 bytes".into() });
        }
        let ports = [
            ("network.version_port", self.network.version_port),
            ("network.auth_port", self.network.auth_port),
            ("network.dir_port", self.network.dir_port),
            ("network.role_port", self.network.role_port),
            ("network.zone_port", self.network.zone_port),
        ];
        for (i, (k, p)) in ports.iter().enumerate() {
            if *p == 0 {
                return Err(ConfigError::Invalid { key: k, reason: "port 0".into() });
            }
            if ports[..i].iter().any(|(_, q)| q == p) {
                return Err(ConfigError::Invalid { key: k, reason: format!("port {p} used twice") });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_gives_defaults() {
        let c = ServerToml::parse("").unwrap();
        assert_eq!(c.network.zone_port, 65006);
        assert_eq!(c.inventory.prop_operation_notify, PropNotifyCmd::None);
        assert_eq!(c.game.verify_protocol, VerifyMode::Strict);
    }

    #[test]
    fn daily_payouts_require_evidence() {
        let cfg = ServerToml::parse("").unwrap().daily;
        assert!(!cfg.account_cards && !cfg.part_exchanges && !cfg.lottery_purchases && !cfg.reward_card_exchanges);
        for key in ["rank_awards", "activity_rewards", "lucky_draw", "lottery_fire", "prop_exchange", "fortune_exchange", "use_card"] {
            assert!(ServerToml::parse(&format!("[daily]\n{key} = true")).unwrap_err().to_string().contains("NOT DERIVED"));
        }
    }

    #[test]
    fn example_file_parses() {
        let text = include_str!("../../../server.example.toml");
        let c = ServerToml::parse(text).unwrap();
        assert!(c.features.enable_renew);
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(ServerToml::parse("[shop]\nconf_ulr = \"x\"\n").is_err());
    }

    #[test]
    fn packet_limits_are_enforced() {
        assert!(ServerToml::parse("[inventory]\nplayer_props_per_packet = 6\n").is_err());
        assert!(ServerToml::parse("[network]\nrole_port = 65006\n").is_err());
    }

    #[test]
    fn dedicated_server_settings() {
        let c = ServerToml::parse("").unwrap();
        assert!(!c.dedicated_server.enabled);
        assert_eq!(c.dedicated_server.key_bytes().unwrap(), [0; 16]);
        let c = ServerToml::parse("[dedicated_server]\nenabled = true\nhost = '192.168.1.9'\nport = 7790\nkey = '000102030405060708090a0b0c0d0e0f'\n").unwrap();
        assert_eq!(c.dedicated_server.key_bytes().unwrap()[15], 15);
        assert_eq!(c.dedicated_server.ticket_secret().unwrap(), None);
        let c = ServerToml::parse("[dedicated_server]\nsecret = 'a-long-enough-secret'\n").unwrap();
        assert_eq!(c.dedicated_server.ticket_secret().unwrap().as_deref(), Some("a-long-enough-secret"));
        assert!(ServerToml::parse("[dedicated_server]\nsecret = 'short'\n").is_err());
        assert!(ServerToml::parse("[dedicated_server]\nkey = '00'\n").is_err());
        assert!(ServerToml::parse("[dedicated_server]\nhost = 'ds.example'\n").is_err());
        assert!(ServerToml::parse("[dedicated_server]\nhost = 'ds.example'\nuse_domain = true\n").is_ok());
    }

    #[test]
    fn game_paths_derive_from_root() {
        let c = ServerToml::parse("[game]\nroot = '/mnt/media/AssaultFirePH'\n").unwrap();
        assert_eq!(c.game.proto_c2zn(), PathBuf::from("/mnt/media/AssaultFirePH/TGame/TDR/proto_c2zn.tdr"));
    }
}
