//! Zone login and lobby: A000 login through the FF05 profile publish, first-nickname creation,
//! heartbeat, channel lists, and the GEO zone list on the ROLE connection.
//!
//! The order of the login publish follows the Python server, which established it live:
//! the client sends FF05 only after it accepts A001, and the profile (A005), props (A006),
//! wallet (A00A) and hints (FF13) must wait for it.

use std::net::Ipv4Addr;

use af_proto::geo::{self, PingInfo, ReqZoneList, ResPingList, ResZoneList, ZoneInfo};
use af_proto::ids::err;
use af_proto::login::{self, cmd as lcmd, login_err};
use af_proto::{Message, TdrStruct};
use af_tdr::frame::{AppFrame, ClientFrame, GEO_MAGIC, ZONE_MAGIC};
use af_tdr::{Reader, TdrDateTime};

use crate::{Result, ZoneError, ZoneService, ZoneSession};

/// Where a client is in the first-nickname flow (A001 0x0401 -> A144 -> A002 -> A146).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FirstNickname {
    #[default]
    No,
    /// A001 told the client to open the create-character screen.
    AwaitingCreate,
    /// A002 succeeded; the client follows with A146 and only then may A006 be sent.
    AwaitingChangeRole,
}

/// Per-connection lobby state for one authenticated UIN.
pub struct Client {
    pub uin: u32,
    pub session: Option<ZoneSession>,
    /// A001 was sent and the profile publish waits for FF05.
    pub awaiting_ff05: bool,
    pub first_nickname: FirstNickname,
}

impl Client {
    pub fn new(uin: u32) -> Self {
        Self { uin, session: None, awaiting_ff05: false, first_nickname: FirstNickname::No }
    }
}

/// Lobby commands handled here (everything else goes to the inventory/shop service).
pub const LOBBY_HANDLED: &[u16] = &[
    lcmd::REQ_LOGIN,
    lcmd::NTF_ANTIBOTCLIVER,
    lcmd::REQ_HEARTBEAT,
    lcmd::REQ_CHECK_NICKNAME,
    lcmd::REQ_CREATEACCOUNT,
    lcmd::REQ_CHANGE_ROLE,
    lcmd::REQ_MAINCHNLLIST,
    lcmd::REQ_DETAILEDMAINCHNLLIST,
    lcmd::REQ_ZONECHANNEL_LIST,
    lcmd::REQ_PLMATCHSEASONTIME,
    lcmd::REQ_CLMATCHSEASONTIME,
    lcmd::REQ_DAILYNOTICERSC,
    lcmd::REQ_CURRONLINETIME,
];

/// PH nickname rule (`_v5_validate_first_nickname`): 1..=31 latin-1 bytes, no surrounding
/// whitespace, no control characters.
pub fn valid_nickname(name: &str) -> bool {
    let latin1 = name.chars().all(|c| (c as u32) < 0x100);
    let n = name.chars().count();
    latin1 && (1..=31).contains(&n) && name.trim() == name && !name.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7f)
}

/// A002/A144 bodies: a TDR string, or (older captures) a bare NUL-terminated string.
fn parse_nickname(body: &[u8]) -> Option<String> {
    if let Ok(s) = Reader::new(body).string(login::NICKNAME_CAP) {
        return Some(s);
    }
    let raw = body.split(|&b| b == 0).next()?;
    (!raw.is_empty() && raw.len() < login::NICKNAME_CAP).then(|| raw.iter().map(|&b| char::from(b)).collect())
}

fn local_ip(host: Ipv4Addr) -> u32 {
    login::wire_ip(host)
}

impl ZoneService {
    pub(crate) fn ensure_session(&mut self, c: &mut Client) -> Result<()> {
        if c.session.is_none() {
            c.session = Some(self.open_session(c.uin)?);
        }
        Ok(())
    }

    fn res_login(&self, c: &Client) -> Result<AppFrame> {
        let s = c.session.as_ref().expect("session opened before A001");
        let first = s.state.nickname.is_none();
        let w = s.state.wallet;
        Ok(login::ResLogin {
            result: if first { login_err::LIVE_FIRST_NICKNAME } else { err::ZONE_SUCC },
            main_channel_id: 1,
            sub_channel_id: 1,
            server_time: u64::try_from(self.now()).unwrap_or(0),
            tgame_point: if first { 0 } else { w.ap.min(i32::MAX as u32) as i32 },
            gold_point: if first { 0 } else { w.gp.min(i32::MAX as u32) as i32 },
            free_props: Vec::new(),
        }
        .frame()?)
    }

    /// A005 for this player. `with_role = false` sends CurRoleGID 0 (the client resolves the
    /// role only after it has the A006 props, so the profile goes out twice around them).
    pub fn player_info_frame(&self, s: &ZoneSession, with_role: bool) -> Result<AppFrame> {
        let w = s.state.wallet;
        let info = login::PlayerInfo {
            uin: u64::from(s.state.uin),
            nickname: s.state.nickname.clone().unwrap_or_default(),
            tgame_point: w.ap.min(i32::MAX as u32) as i32,
            gold_point: w.gp.min(i32::MAX as u32) as i32,
            month_point: w.mp.min(i32::MAX as u32) as i32,
            experience: s.state.experience,
            cur_role_gid: if with_role && s.state.current_role_gid != 0 { s.ids.to_wire(s.state.current_role_gid) } else { 0 },
            level: 1,
            last_login_time: TdrDateTime::default(),
            // TGOnlinePlayerData.EquipedAchiCardID, TGAchievementManager.GetAchiePoint
            // and GfxMovie_AchievementSystem.UpdateCurrentLiBagData (A005 mapping inferred).
            card_id: self.store.player_card(s.state.uin)?.unwrap_or(crate::achievements::DEFAULT_CARD),
            ach_score: self.achievement_score(s.state.uin)?,
            ach_award_flags: self.store.achievement_award_flags(s.state.uin)?,
            clan_id: self.store.clan_of(s.state.uin)?.map_or(0, |(id, _)| id),
            ..Default::default()
        };
        Ok(login::NtfPlayerInfo { result: err::ZONE_SUCC, info }.frame()?)
    }

    /// The profile publish after FF05 (or after A147 for a new character).
    fn profile_frames(&mut self, c: &Client) -> Result<Vec<AppFrame>> {
        let s = c.session.as_ref().expect("session opened before the profile publish");
        self.social_achievements(c.uin)?;
        let mut notices = self.spending_achievements(c.uin)?;
        notices.extend(self.storage_achievement(&s.state)?);
        let mut out = vec![self.player_info_frame(s, false)?];
        let login_frames = self.login_frames(s)?;
        let n_props = login_frames.iter().take_while(|f| f.cmd == af_proto::ids::cmd::NTF_PLAYERPROPS).count();
        let mut rest = login_frames.into_iter();
        out.extend(rest.by_ref().take(n_props));
        out.push(self.player_info_frame(s, true)?);
        out.extend(rest);
        out.extend(self.sns_frames(s.state.uin)?);
        out.extend(self.mail_frames(s.state.uin)?);
        out.push(login::NtfZoneHints(0).frame()?);
        out.extend(notices);
        self.mail_ready.insert(s.state.uin);
        Ok(out)
    }

    /// Called when the transport comes up. A RELAY after a client restart gets A001 right away
    /// (the client does not send A000 again) and then waits for FF05 like a fresh login.
    pub fn on_transport_ready(&mut self, c: &mut Client, resumed: bool) -> Result<Vec<AppFrame>> {
        if !resumed {
            return Ok(Vec::new());
        }
        self.ensure_session(c)?;
        self.after_res_login(c)
    }

    fn after_res_login(&mut self, c: &mut Client) -> Result<Vec<AppFrame>> {
        let first = c.session.as_ref().is_some_and(|s| s.state.nickname.is_none());
        c.first_nickname = if first { FirstNickname::AwaitingCreate } else { FirstNickname::No };
        c.awaiting_ff05 = !first;
        Ok(vec![self.res_login(c)?])
    }

    /// Lobby dispatch; inventory and shop commands fall through to [`ZoneService::handle`].
    pub fn handle_client(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let body = &req.frame.body;
        if req.frame.magic != ZONE_MAGIC {
            return Err(ZoneError::Unhandled(req.frame.cmd));
        }
        match req.frame.cmd {
            lcmd::REQ_LOGIN => {
                let r: login::ReqLogin = decode(body)?;
                eprintln!("[af-server] A000 uin={} sub_channel={:#x}", c.uin, r.sub_channel_id);
                self.ensure_session(c)?;
                self.after_res_login(c)
            }
            lcmd::NTF_ANTIBOTCLIVER => {
                if !c.awaiting_ff05 {
                    return Ok(Vec::new());
                }
                c.awaiting_ff05 = false;
                self.profile_frames(c)
            }
            lcmd::REQ_HEARTBEAT => Ok(vec![login::ResHeartbeat(0).frame()?]),
            lcmd::REQ_CHECK_NICKNAME => {
                let result = match parse_nickname(body) {
                    Some(n) if valid_nickname(&n) => {
                        if self.store.nickname_owner(&n)?.is_some_and(|u| u != c.uin) { login_err::NICKNAMEEXIST } else { err::ZONE_SUCC }
                    }
                    _ => login_err::BADNICKNAME,
                };
                Ok(vec![login::ResCheckNickname(result).frame()?])
            }
            lcmd::REQ_CREATEACCOUNT => self.on_create_account(c, body),
            lcmd::REQ_CHANGE_ROLE => {
                let r: login::ReqChangeRole = decode(body)?;
                if c.first_nickname != FirstNickname::AwaitingChangeRole {
                    // Outside character creation the role change is a separate feature.
                    eprintln!("[af-server] A146 uin={} outside character creation ignored ({r:?})", c.uin);
                    return Ok(Vec::new());
                }
                c.first_nickname = FirstNickname::No;
                let mut out = vec![login::ResChangeRole(err::ZONE_SUCC).frame()?];
                out.extend(self.profile_frames(c)?);
                Ok(out)
            }
            lcmd::REQ_MAINCHNLLIST => {
                let ip = local_ip(self.cfg.server.host);
                Ok(vec![
                    login::ResMainChnlList {
                        result: err::ZONE_SUCC,
                        // Type 0: advertising MainChnl_Rookie (1) triggers the client's level gate.
                        channels: vec![login::MainChnlInfo {
                            id: 1,
                            kind: 0,
                            name: "Local Channel".into(),
                            capacity: 100,
                            players: 1,
                            dsa_ips: [ip; 3],
                        }],
                    }
                    .frame()?,
                ])
            }
            lcmd::REQ_DETAILEDMAINCHNLLIST => Ok(vec![login::ResDetailedMainChnlList { result: err::ZONE_SUCC }.frame()?]),
            lcmd::REQ_ZONECHANNEL_LIST => {
                let main = Reader::new(body).i32().unwrap_or(1);
                let host = self.cfg.server.host;
                Ok(vec![
                    login::ResZoneChannelList {
                        is_last_pkg: true,
                        zones: vec![login::ZoneChannelInfo {
                            main_channel_id: if main > 0 { main as u32 } else { 1 },
                            ipv4: local_ip(host),
                            domain: host.to_string(),
                            port: self.cfg.network.zone_port,
                            channels: vec![login::ChannelInfo {
                                id: 1,
                                name: "Local Subchannel".into(),
                                capacity: 100,
                                players: 1,
                                nm_players: 1,
                                ..Default::default()
                            }],
                            false_channels: Vec::new(),
                        }],
                    }
                    .frame()?,
                ])
            }
            lcmd::REQ_PLMATCHSEASONTIME => Ok(vec![login::ResPlMatchSeasonTime::default().frame()?]),
            lcmd::REQ_CLMATCHSEASONTIME => Ok(vec![login::ResClMatchSeasonTime::default().frame()?]),
            lcmd::REQ_DAILYNOTICERSC => Ok(vec![login::ResDailyNoticeRsc.frame()?]),
            lcmd::REQ_CURRONLINETIME => Ok(vec![login::ResCurrOnlineTime(0).frame()?]),
            other if crate::match_results::MATCH_RESULTS_HANDLED.contains(&other) => self.handle_match_results(c, req),
            other if crate::rooms::ROOM_HANDLED.contains(&other) => self.handle_room(c, req),
            other if crate::clans::CLAN_HANDLED.contains(&other) => self.handle_clan(c, req),
            other if crate::achievements::ACHIEVEMENT_HANDLED.contains(&other) => self.handle_achievement(c, req),
            other if crate::friends::FRIEND_HANDLED.contains(&other) => self.handle_friend(c, req),
            other if crate::chat::CHAT_HANDLED.contains(&other) => self.handle_chat(c, req),
            other if crate::mail::MAIL_HANDLED.contains(&other) => self.handle_mail(c, req),
            _ => {
                self.ensure_session(c)?;
                let s = c.session.as_mut().expect("session");
                self.handle(s, req)
            }
        }
    }

    fn on_create_account(&mut self, c: &mut Client, body: &[u8]) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let nick = parse_nickname(body).filter(|n| valid_nickname(n));
        let current = c.session.as_ref().and_then(|s| s.state.nickname.clone());
        let result = match (&nick, &current) {
            (None, _) => login_err::BADNICKNAME,
            // A retransmit of the nickname this UIN already holds succeeds without a second publish.
            (Some(n), Some(cur)) if cur.to_lowercase() == n.to_lowercase() => {
                return Ok(vec![login::ResCreateAccount(err::ZONE_SUCC).frame()?]);
            }
            (Some(_), Some(_)) => login_err::NOACCOUNTEXIST,
            (Some(n), None) => match self.store.claim_nickname(c.uin, n)? {
                true => err::ZONE_SUCC,
                false => login_err::NICKNAMEEXIST,
            },
        };
        eprintln!("[af-server] A002 uin={} nickname={:?} => {result:#06x}", c.uin, nick);
        let mut out = vec![login::ResCreateAccount(result).frame()?];
        if result == err::ZONE_SUCC {
            let s = c.session.as_mut().expect("session");
            s.state.nickname = nick;
            // A006 must wait for A146/A147 (the client's CreateRole latch), so only A005 now.
            out.push(self.player_info_frame(s, false)?);
            c.first_nickname = FirstNickname::AwaitingChangeRole;
        }
        Ok(out)
    }
}

fn decode<T: TdrStruct>(body: &[u8]) -> Result<T> {
    T::from_bytes(body).map_err(|source| ZoneError::Decode { name: T::SPEC.name, source })
}

/// GEO (zone list) requests on the ROLE connection. Responses carry no sequence prefix.
pub fn geo_reply(host: Ipv4Addr, zone_port: u16, req: &ClientFrame) -> Result<Option<AppFrame>> {
    if req.frame.magic != GEO_MAGIC {
        return Ok(None);
    }
    match req.frame.cmd {
        geo::cmd::REQ_PINGLIST => Ok(Some(
            ResPingList {
                result: geo::GEO_ERR_SUCC,
                // The PingList answer was accepted live with this semantic (not swapped) address.
                servers: vec![PingInfo { group: 0, ipv4: u32::from(host), domain: host.to_string(), ping_ms: 0 }],
                max_delay_ms: 1000,
            }
            .frame()?,
        )),
        geo::cmd::REQ_ZONELIST => {
            let r: ReqZoneList = decode(&req.frame.body)?;
            let ping_ms = r.servers.first().map_or(0xffff_fffe, |p| p.ping_ms);
            Ok(Some(
                ResZoneList {
                    result: geo::GEO_ERR_SUCC,
                    zones: vec![ZoneInfo {
                        ipv4: login::wire_ip(host),
                        domain: host.to_string(),
                        port: zone_port,
                        online_num: 1,
                        ping_ms,
                        main_channel_id: 1,
                        load_exts: [0; 6],
                    }],
                    decision_method: geo::DECISION_SEQUENTIAL,
                }
                .frame()?,
            ))
        }
        other => Err(ZoneError::Unhandled(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nickname_rules_match_python() {
        assert!(valid_nickname("Sofia"));
        assert!(valid_nickname("Café"));
        assert!(!valid_nickname(" lead"));
        assert!(!valid_nickname("trail "));
        assert!(!valid_nickname(""));
        assert!(!valid_nickname(&"x".repeat(32)));
        assert!(!valid_nickname("bad\u{7}"));
        assert!(!valid_nickname("中文"));
    }

    #[test]
    fn nickname_body_forms() {
        let mut tdr = 6u32.to_be_bytes().to_vec();
        tdr.extend_from_slice(b"Sofia\0");
        assert_eq!(parse_nickname(&tdr).as_deref(), Some("Sofia"));
        assert_eq!(parse_nickname(b"Sofia\0").as_deref(), Some("Sofia"));
    }
}
