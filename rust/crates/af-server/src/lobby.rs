//! Zone login and lobby: A000 login through the FF05 profile publish, first-nickname creation,
//! heartbeat, channel lists, and the GEO zone list on the ROLE connection.
//!
//! The order of the login publish follows the Python server, which established it live:
//! the client sends FF05 only after it accepts A001, and the profile (A005), props (A006),
//! wallet (A00A) and hints (FF13) must wait for it.
//!
//! PH's A357 requests the detailed directory. A358 uses numbered ranges. Grouping
//! consecutive names and numbering unnumbered labels by position are inferred.
//! Single-zone policy (inferred): reject remote handoffs, accept cancellation,
//! discard one-way telemetry and panel state without broadcasting it.

mod player_db;

use std::net::Ipv4Addr;

use af_proto::channel::*;
use af_proto::geo::{self, PingInfo, ReqZoneList, ResPingList, ResZoneList, ZoneInfo};
use af_proto::ids::err;
use af_proto::login::{self, cmd as lcmd, login_err};
use af_proto::{Message, TdrStruct};
use af_tdr::frame::{AppFrame, ClientFrame, GEO_MAGIC, ZONE_MAGIC};
use af_tdr::Reader;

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
    pub(crate) setting_crcs: Option<(u32, u32)>,
    pub(crate) last_clan_notice: Option<(u64, u32, String)>,
}

impl Client {
    pub fn new(uin: u32) -> Self {
        Self { uin, session: None, awaiting_ff05: false, first_nickname: FirstNickname::No, setting_crcs: None, last_clan_notice: None }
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
    C2ZN_ReqDetailedMainChnlList::CMD,
    C2ZN_ReqSwitchZone::CMD,
    C2ZN_ReqCancelSwitchZone::CMD,
    C2ZN_NtfAntibotMsg::CMD,
    C2ZN_NtfClientStat::CMD,
    C2ZN_NtfUIPanel::CMD,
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

// PH always inserts a decimal index. 0x151bf86 splits on '%' and
// 0x151c126 formats prefix + index + suffix. Keep leading zeroes in
// the prefix. For plain labels use the position within this main.
fn channel_label(name: &str, position: u16) -> (String, u16) {
    let name = name.replace('%', " ");
    let end = name.trim_end_matches(|c: char| !c.is_ascii_digit()).len();
    let start = name[..end].trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if let Ok(n) = name[start..end].parse::<u16>() {
        let prefix = &name[..end - n.to_string().len()];
        let suffix = &name[end..];
        if suffix.is_empty() {
            return (prefix.to_owned(), n);
        }
        if !prefix.is_empty() {
            return (format!("{prefix}%{suffix}"), n);
        }
    }
    // ChannelPrefixName is a TDR string[32], including the terminator.
    if name.len() < 31 && !name.ends_with(' ') {
        (format!("{name} "), position)
    } else {
        (name, position)
    }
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

    /// A005 for this player. Only the preliminary nickname creation reply omits the role.
    pub fn player_info_frame(&self, s: &ZoneSession, with_role: bool) -> Result<AppFrame> {
        let w = s.state.wallet;
        // GfxMovie_PVEEncouragement.OnConvertThings checks these four balances.
        let [sv_reward_card, if_reward_card, ld_reward_card, atd_reward_card] = self.store.reward_cards(s.state.uin)?;
        let info = login::PlayerInfo {
            sv_reward_card, if_reward_card, ld_reward_card, atd_reward_card,
            uin: u64::from(s.state.uin),
            nickname: s.state.nickname.clone().unwrap_or_default(),
            tgame_point: w.ap.min(i32::MAX as u32) as i32,
            gold_point: w.gp.min(i32::MAX as u32) as i32,
            month_point: w.mp.min(i32::MAX as u32) as i32,
            experience: s.state.experience,
            happy_point: self.store.happy_points(s.state.uin)?,
            cur_role_gid: if with_role && s.state.current_role_gid != 0 { s.ids.to_wire(s.state.current_role_gid) } else { 0 },
            // Inferred A005 Level mapping from TGPlayerScoreData.RankLevel.
            level: self.catalog.rank_level(s.state.experience),
            // PH A005 PlayerInfo. Keep dates stable across both copies and later role refreshes.
            last_login_time: player_db::calendar(s.player_times.last_login),
            last_logout_time: player_db::calendar(s.player_times.last_logout),
            create_time: player_db::calendar(s.player_times.created),
            // TGUI_FriendList.SavePrivateSettings -> A325. TGame 0x13d570a reads
            // the entire word at +0x80, including GfxMovie_PlayerDetailInfo.SetMyCardInfo bits.
            privacy_flags: self.store.sns_privacy(s.state.uin)?.unwrap_or_default(),
            // TGOnlinePlayerData.EquipedAchiCardID, TGAchievementManager.GetAchiePoint
            // and GfxMovie_AchievementSystem.UpdateCurrentLiBagData (A005 mapping inferred).
            card_id: self.store.player_card(s.state.uin)?.unwrap_or(crate::achievements::DEFAULT_CARD),
            ach_score: self.achievement_score(s.state.uin)?,
            // INFERRED: A005 VoteStaus restores GfxMovie_NewModeNotice.OnVote's bit mask.
            vote_status: self.store.mode_vote_mask(s.state.uin)?,
            ach_award_flags: self.store.achievement_award_flags(s.state.uin)?,
            clan_id: self.store.clan_of(s.state.uin)?.map_or(0, |(id, _)| id),
            // NOT DERIVED: VerifyKey, RoleType and remaining server policy fields.
            ..Default::default()
        };
        Ok(login::NtfPlayerInfo { result: err::ZONE_SUCC, info }.frame()?)
    }

    /// The profile publish after FF05 (or after A147 for a new character).
    fn profile_frames(&mut self, c: &mut Client) -> Result<Vec<AppFrame>> {
        // A resumed client can reuse a session. Snapshot before recording this login.
        let settings = self.settings_login(c)?;
        let s = c.session.as_mut().expect("session opened before the profile publish");
        s.player_times = self.store.player_times(c.uin)?;
        self.social_achievements(c.uin)?;
        let mut notices = self.spending_achievements(c.uin)?;
        notices.extend(self.storage_achievement(&s.state)?);
        // TGame 0x1d970a4 (Src.ullCurRoleGID), 0x1d96938..0x1d96bb8
        // (PropInfo validates/resets the current role). Supply the saved GID
        // before the final A006 can trigger a default selection. Timing inferred.
        let mut out = vec![self.player_info_frame(s, true)?];
        let login_frames = self.login_frames(s)?;
        let n_props = login_frames.iter().take_while(|f| f.cmd == af_proto::ids::cmd::NTF_PLAYERPROPS).count();
        let mut rest = login_frames.into_iter();
        out.extend(rest.by_ref().take(n_props));
        out.push(self.player_info_frame(s, true)?);
        out.extend(rest);
        out.extend(settings);
        out.extend(self.sns_frames(s.state.uin)?);
        out.extend(self.mail_frames(s.state.uin)?);
        // GfxMovie_LoginLobby.DelayCheckTaskAcceptable needs the board before auto-accept.
        // Its position after the mailbox and before zone hints is inferred.
        out.extend(self.mission_profile(s)?);
        // Inferred timing for the completion list used by GfxMovie_NewGuide.CheckFinishData.
        if let Some(frame) = self.local_match_info(c.uin)? {
            out.push(frame);
        }
        out.push(login::NtfZoneHints(0).frame()?);
        out.extend(notices);
        self.store.sns_presence(c.uin, true, self.now().try_into().unwrap_or_default())?;
        self.mail_ready.insert(s.state.uin);
        Ok(out)
    }

    /// Called when the transport comes up. A RELAY after a client restart gets A001 right away
    /// (the client does not send A000 again) and then waits for FF05 like a fresh login.
    pub fn on_transport_ready(&mut self, c: &mut Client, resumed: bool) -> Result<Vec<AppFrame>> {
        if !resumed {
            return Ok(Vec::new());
        }
        c.setting_crcs = None;
        self.ensure_session(c)?;
        self.after_res_login(c)
    }

    fn after_res_login(&mut self, c: &mut Client) -> Result<Vec<AppFrame>> {
        let first = c.session.as_ref().is_some_and(|s| s.state.nickname.is_none());
        c.first_nickname = if first { FirstNickname::AwaitingCreate } else { FirstNickname::No };
        c.awaiting_ff05 = !first;
        Ok(vec![self.res_login(c)?])
    }

    // A355/A356 (0x1508605, 0x152a4d0) and A357/A358 (0x152a269..0x152a30c)
    // share the ID, type, name, capacity and population fields.
    fn main_summary(&self, m: &af_config::MainChannel) -> login::MainChnlInfo {
        login::MainChnlInfo {
            id: m.id,
            kind: m.kind.wire(),
            name: m.name.clone(),
            capacity: m.sub_capacity.saturating_mul(m.subs.len() as u32),
            players: m.subs.iter().map(|(id, _)| self.channel_players(*id)).sum(),
            dsa_ips: [local_ip(self.cfg.server.host); 3],
        }
    }

    fn main_details(&self, m: &af_config::MainChannel) -> DetailedMainChnlInfo {
        let main = self.main_summary(m);
        let mut ranges: Vec<MainChnlZoneInfo> = Vec::new();
        for (pos, (id, name)) in m.subs.iter().enumerate() {
            // 0x151be50 expands StartChannelID+i separately from IndexStartFrom+i.
            // 0x151c3ac appends the latter to the prefix. A133 carries literal names.
            let (prefix, index) = channel_label(name, pos as u16 + 1);
            if let Some(last) = ranges.last_mut()
                && last.channel_prefix_name == prefix
                && last.index_start_from.checked_add(last.channel_count) == Some(index)
            {
                last.channel_count += 1;
                continue;
            }
            ranges.push(MainChnlZoneInfo {
                ipv4: local_ip(self.cfg.server.host),
                port: self.cfg.network.zone_port,
                channel_count: 1,
                index_start_from: index,
                channel_prefix_name: prefix,
                start_channel_id: *id,
            });
        }
        DetailedMainChnlInfo {
            main_chnl_id: main.id,
            main_chnl_type: main.kind,
            main_chnl_name: main.name,
            player_capacity: main.capacity,
            player_num: main.players,
            zone_count: ranges.len() as u16,
            m_chnl_zone_info: ranges,
        }
    }

    /// Lobby dispatch; inventory and shop commands fall through to [`ZoneService::handle`].
    pub fn handle_client(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        if let Some(session) = c.session.as_mut() {
            self.refresh_match_balances(session)?;
        }
        let body = &req.frame.body;
        if req.frame.magic != ZONE_MAGIC {
            return Err(ZoneError::Unhandled(req.frame.cmd));
        }
        match req.frame.cmd {
            lcmd::REQ_LOGIN => {
                let r: login::ReqLogin = decode(body)?;
                c.setting_crcs = Some((r.preference_crc, r.system_setting_crc));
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
            lcmd::REQ_HEARTBEAT => {
                let mut out = vec![login::ResHeartbeat(0).frame()?];
                if let Some(s) = c.session.as_mut() {
                    self.mission_rollover(s, &mut out)?;
                }
                Ok(out)
            }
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
                let channels = self.cfg.main_channels().iter().map(|m| self.main_summary(m)).collect();
                Ok(vec![login::ResMainChnlList { result: err::ZONE_SUCC, channels }.frame()?])
            }
            C2ZN_ReqDetailedMainChnlList::CMD => {
                // OnlineRequest_AllSubChannelList (0x15086f4) sends only padding.
                // OnResAllSubChannelList retries SetChannelInfo after 0x152a1b0
                // replaces the main-ID directory on ZONE_ERR_SUCC.
                let _: C2ZN_ReqDetailedMainChnlList = decode(body)?;
                let mains = self.cfg.main_channels();
                let detailed_main_chnl_array = mains.iter().map(|m| self.main_details(m)).collect();
                Ok(vec![login::ResDetailedMainChnlList {
                    result: err::ZONE_SUCC,
                    main_chnl_count: mains.len() as i16,
                    detailed_main_chnl_array,
                }.frame()?])
            }
            C2ZN_ReqSwitchZone::CMD => {
                // GfxMovie_ChanelList.EnterChannelByIndex uses A12E locally. 0x14c69de
                // keeps the remote target client-side, 0x1491df0 sends zero IDs.
                // Success starts another transport (0x1499e90) and A139 (0x149f3f1).
                // No second zone here. FF12 is a login refusal (0x15151e0).
                let _: C2ZN_ReqSwitchZone = decode(body)?;
                Ok(vec![ZN2C_ResSwitchZone { result: err::ZONE_FAIL }.frame()?])
            }
            C2ZN_ReqCancelSwitchZone::CMD => {
                // SwitchZoneTimeOut -> CancelSwitchZone (0x14933a7). No pending transfer.
                let _: C2ZN_ReqCancelSwitchZone = decode(body)?;
                Ok(vec![ZN2C_ResCancelSwitchZone { result: err::ZONE_SUCC }.frame()?])
            }
            // PH notification senders 0x1493468/0x1493538, 0x14f0505 and
            // 0x152be97 have no request completion. FF21 updates a room seat
            // (GfxMovie_MultiPlayerRoom.OnNotifyPlayerUIPanel), not an ACK.
            C2ZN_NtfAntibotMsg::CMD | C2ZN_NtfClientStat::CMD | C2ZN_NtfUIPanel::CMD => Ok(Vec::new()),
            lcmd::REQ_ZONECHANNEL_LIST => {
                // C2ZN_ReqZoneChannelList.MainChannelId; one ZoneChannelInfo per main channel. Every
                // main channel points at this zone, so GfxMovie_ChanelList.EnterChannelByIndex sees the
                // same host and port and sends A12E (switch local channel), not A130 (switch zone).
                let main = Reader::new(body).i32().unwrap_or(0);
                let host = self.cfg.server.host;
                let all = self.cfg.main_channels();
                let pick: Vec<_> = all.iter().filter(|m| i32::from(m.id) == main).collect();
                let pick = if pick.is_empty() { all.iter().collect() } else { pick };
                let zones = pick
                    .into_iter()
                    .map(|m| login::ZoneChannelInfo {
                        main_channel_id: u32::from(m.id),
                        ipv4: local_ip(host),
                        domain: host.to_string(),
                        port: self.cfg.network.zone_port,
                        channels: m
                            .subs
                            .iter()
                            .map(|(id, name)| {
                                let players = self.channel_players(*id);
                                login::ChannelInfo { id: *id, name: name.clone(), capacity: m.sub_capacity, players, nm_players: players, ..Default::default() }
                            })
                            .collect(),
                        false_channels: Vec::new(),
                    })
                    .collect();
                Ok(vec![login::ResZoneChannelList { is_last_pkg: true, zones }.frame()?])
            }
            lcmd::REQ_PLMATCHSEASONTIME => Ok(vec![login::ResPlMatchSeasonTime::default().frame()?]),
            lcmd::REQ_CLMATCHSEASONTIME => Ok(vec![login::ResClMatchSeasonTime::default().frame()?]),
            lcmd::REQ_DAILYNOTICERSC => Ok(vec![login::ResDailyNoticeRsc.frame()?]),
            lcmd::REQ_CURRONLINETIME => Ok(vec![login::ResCurrOnlineTime(0).frame()?]),
            other if crate::daily::DAILY_HANDLED.contains(&other) => self.handle_daily(c, req),
            other if crate::records::RECORDS_HANDLED.contains(&other) => self.handle_record(c, req),
            other if crate::matchmodes::MATCHMODES_HANDLED.contains(&other) => self.handle_matchmodes(c, req),
            other if crate::match_results::MATCH_RESULTS_HANDLED.contains(&other) => self.handle_match_results(c, req),
            other if crate::rooms::room_extras::ROOM_EXTRAS_HANDLED.contains(&other) => self.handle_room_extras(c, req),
            other if crate::rooms::ROOM_HANDLED.contains(&other) => self.handle_room(c, req),
            other if crate::clans::extra::EXTRA_HANDLED.contains(&other) => self.handle_clan_extra(c, req),
            other if crate::clans::groups::GROUP_HANDLED.contains(&other) => self.handle_clan_group(c, req),
            other if crate::clans::CLAN_HANDLED.contains(&other) => self.handle_clan(c, req),
            other if crate::achievements::ACHIEVEMENT_HANDLED.contains(&other) => self.handle_achievement(c, req),
            other if crate::missions::MISSION_HANDLED.contains(&other) => self.handle_mission(c, req),
            other if crate::teams::TEAMS_HANDLED.contains(&other) => self.handle_team(c, req),
            other if crate::settings::SETTINGS_HANDLED.contains(&other) => self.handle_settings(c, req),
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
            (Some(n), None) => match self.store.claim_nickname_at(c.uin, n, self.now())? {
                true => err::ZONE_SUCC,
                false => login_err::NICKNAMEEXIST,
            },
        };
        eprintln!("[af-server] A002 uin={} nickname={:?} => {result:#06x}", c.uin, nick);
        let mut out = vec![login::ResCreateAccount(result).frame()?];
        if result == err::ZONE_SUCC {
            let s = c.session.as_mut().expect("session");
            s.state.nickname = nick;
            s.player_times = self.store.player_times(c.uin)?;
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
    fn numbered_directory_labels_preserve_suffixes_and_fit_the_wire() {
        assert_eq!(channel_label("Line 003 East", 1), ("Line 00% East".into(), 3));
        assert_eq!(channel_label("Channel 2", 1), ("Channel ".into(), 2));
        assert_eq!(channel_label("Public", 4), ("Public ".into(), 4));
        assert_eq!(channel_label(&"A".repeat(31), 3), ("A".repeat(31), 3));
    }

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

    /// Each zone command is owned by one module: the dispatch above takes the first list that matches, so a command in two
    /// lists would silently skip the second handler.
    #[test]
    fn no_command_is_handled_twice() {
        let lists: &[(&str, &[u16])] = &[
            ("lobby", super::LOBBY_HANDLED),
            ("daily", crate::daily::DAILY_HANDLED),
            ("records", crate::records::RECORDS_HANDLED),
            ("matchmodes", crate::matchmodes::MATCHMODES_HANDLED),
            ("match_results", crate::match_results::MATCH_RESULTS_HANDLED),
            ("room_extras", crate::rooms::room_extras::ROOM_EXTRAS_HANDLED),
            ("rooms", crate::rooms::ROOM_HANDLED),
            ("clans", crate::clans::CLAN_HANDLED),
            ("achievements", crate::achievements::ACHIEVEMENT_HANDLED),
            ("missions", crate::missions::MISSION_HANDLED),
            ("teams", crate::teams::TEAMS_HANDLED),
            ("settings", crate::settings::SETTINGS_HANDLED),
            ("friends", crate::friends::FRIEND_HANDLED),
            ("chat", crate::chat::CHAT_HANDLED),
            ("mail", crate::mail::MAIL_HANDLED),
        ];
        let mut owner = std::collections::HashMap::new();
        for (name, cmds) in lists {
            for c in *cmds {
                if let Some(prev) = owner.insert(*c, *name) {
                    panic!("command {c:#06x} is in both {prev} and {name}");
                }
            }
        }
    }
}
