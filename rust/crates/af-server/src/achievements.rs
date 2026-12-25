//! PH C001-C012. Layouts and flags are from proto_c2zn.tdr. Script references below
//! are from UTGame.u and TGameGfxUI.u. TGAchievementManager owns the local list,
//! TGOnlineAchievement declares the native request/delegate pairs. No client can
//! submit a counter, an item grant or a score.
//!
//! Inferred where native code or server policy is unavailable:
//! * ACH_ERR_SUCC for reads, ACH_ERR_WRONGDATA for invalid targets/choices,
//!   ACH_ERR_FAIL for unearned or duplicate awards (both movies only test success).
//! * C002 sends one current stage per ID, first unfinished or final. Sort ID zero
//!   marks hidden rows. Counters are absolute, dates Unix seconds, unused online
//!   timers, absent badges, ladder and unset privacy fields zero. Scores sum stages,
//!   shared type/parent counts once. Ties in recent history prefer higher ID/level.
//! * C005 goes to the earner, C010 to playing room members including the sender.
//!   Social checks at membership changes, spending/storage after operations and
//!   all three on profile publish use high-water marks. C00C checks the named
//!   friend in rs_friend (TGOnlineClient constants, no traced script caller). No
//!   voice, event eligibility, monthly reset or active-day rule is reconstructed.
//! * C012 precedes A00A like a purchase. Only the documented zero-item bundle
//!   request is supported. One outstanding award bit locks all tiers.

use af_catalog::achievement::{Achievements, Stage};
use af_game::{Cost, PlayerState, shop::build_commodity_props};
use af_proto::Message;
use af_proto::achievement::*;
use af_proto::ids::{err, live, update_op};
use af_proto::room::player;
use af_store::achievement::Progress;
use af_tdr::frame::{AppFrame, ClientFrame};

use crate::lobby::Client;
use crate::{Result, ZoneError, ZoneService, ZoneSession, decode};

pub const ACHIEVEMENT_HANDLED: &[u16] = &[
    C2ZN_ReqAchieveInfo::CMD,
    C2ZN_ReqAchieveGot::CMD,
    C2ZN_ReqModifyCard::CMD,
    C2ZN_ReqAchieveStatic::CMD,
    C2ZN_ReqAchieveAccomplished::CMD,
    C2ZN_NtfCheckNewAchieve::CMD,
    C2ZN_ReqCardInfo::CMD,
    C2ZN_ReqShowCard::CMD,
    C2ZN_ReqGetAward::CMD,
];

// TGAchievementManager.DEFAULTCARDID and GfxMovie_PlayerDetailInfo.ModifyCard.
pub(crate) const DEFAULT_CARD: u32 = 10000;

// TGAchievementManager.UpdateAchievementData and UpdateNewAchievedData.
// A non-accumulating condition is an event and has no progress bar.
fn flags(stage: &Stage, triggered: bool) -> u16 {
    let mut flags = 0;
    if stage.level != 0 {
        flags |= IS_LEVEL;
    }
    if stage.hidden {
        flags |= IS_HIDE;
    }
    if triggered {
        flags |= TRIGGERED;
    }
    flags
}

fn detail(stage: &Stage, total: u32, completed: Option<i64>) -> AchieveDetail {
    AchieveDetail {
        id: stage.id,
        level: stage.level,
        flags: flags(stage, completed.is_some()),
        date: completed.unwrap_or_default().max(0) as u64,
        cumulate: stage.goal.map_or(0, |goal| u64::from(total.min(goal))),
        start_online_time: 0,
    }
}

fn earned<'a>(data: &'a Achievements, progress: &'a Progress) -> impl Iterator<Item = (&'a Stage, i64)> {
    progress.completed.iter().filter_map(|(&(id, level), &date)| Some((data.levels.get(&id)?.iter().find(|s| s.level == level)?, date)))
}

// TGAchievementManager.GetAchiePoint, GetRecentlyAchieved (uses the first three),
// UpdateRecentlyAchievedData and UpdateNewAchievedData (type, parent, all).
fn statistics(data: &Achievements, progress: &Progress, uin: u64) -> AchieveStatic {
    let mut counts = vec![0; GROUP_COUNT];
    let mut recent = Vec::new();
    let mut score = 0;
    for (stage, date) in earned(data, progress) {
        score += stage.score;
        counts[0] += 1;
        counts[stage.group as usize] += 1;
        if stage.group != stage.parent && stage.parent != 0 {
            counts[stage.parent as usize] += 1;
        }
        recent.push(detail(stage, stage.goal.unwrap_or_default(), Some(date)));
    }
    recent.sort_by_key(|d| std::cmp::Reverse((d.date, d.id, d.level)));
    recent.truncate(MAX_LATEST);
    AchieveStatic {
        uin,
        ach_score: score,
        achieve_statics: counts,
        latest_achieve_count: recent.len() as u32,
        latest_achieve_details: recent,
    }
}

impl ZoneService {
    pub(crate) fn achievement_score(&self, uin: u32) -> Result<u32> {
        let p = self.store.achievement_progress(uin)?;
        Ok(earned(&self.catalog.achievements, &p).map(|(s, _)| s.score).sum())
    }

    /// Match settlement supplies a verified absolute lifetime total for a PH AchiID
    /// (1 for a satisfied non-counter condition). Deliver returned C005s to this UIN.
    /// TGAchievementManager.UpdateNewAchievedData / GfxMovie_NewAchievedArrived.ShowNewAchieved.
    pub fn record_achievement_progress(&self, uin: u32, id: u32, total: u32) -> Result<Vec<AppFrame>> {
        let Some(stages) = self.catalog.achievements.levels.get(&id) else { return Ok(vec![]) };
        if total == 0 {
            return Ok(vec![]);
        }
        let now = self.now();
        let levels: Vec<_> = stages.iter().filter(|s| total >= s.goal.unwrap_or(1)).map(|s| s.level).collect();
        let new = self.store.advance_achievement(uin, id, total, &levels, now)?;
        stages
            .iter()
            .filter(|s| new.contains(&s.level))
            .map(|stage| Ok(ZN2C_NtfNewAchieve { achieve: detail(stage, total, Some(now)) }.frame()?))
            .collect()
    }

    // TGAchievement.int AchiDescription / RestrictDesc 10027_0, 10038_0 (All).
    // Called only after a successful membership change or at profile publication.
    pub(crate) fn social_achievements(&mut self, uin: u32) -> Result<()> {
        if self.catalog.achievements.levels.is_empty() {
            return Ok(());
        }
        let clan = u32::from(self.store.clan_of(uin)?.is_some());
        let friends = self.store.friends(uin)?.len() as u32;
        for (id, total) in [(10027, clan), (10038, friends)] {
            for notice in self.record_achievement_progress(uin, id, total)? {
                if self.online.contains(&uin) {
                    self.rooms.push(uin, notice);
                }
            }
        }
        Ok(())
    }

    // TGAchievement.int AchiDescription_10032_0 and 10044_0. PH calls TP "AP".
    pub(crate) fn spending_achievements(&mut self, uin: u32) -> Result<Vec<AppFrame>> {
        let mut frames = Vec::new();
        for (id, currency) in [(10032, live::MONEY_GP), (10044, live::MONEY_TP)] {
            if self.catalog.achievements.levels.contains_key(&id) {
                let spent = self.store.amount_spent(uin, currency)?;
                frames.extend(self.record_achievement_progress(uin, id, spent)?);
            }
        }
        Ok(frames)
    }

    // TGAchievement.int AchiDescription_10036_0 (store more than 50 items).
    pub(crate) fn storage_achievement(&mut self, state: &PlayerState) -> Result<Vec<AppFrame>> {
        if state.props.iter().filter(|p| p.in_storage()).count() > 50 {
            return self.record_achievement_progress(state.uin, 10036, 1);
        }
        Ok(vec![])
    }

    // TGOnlineAchievement.PlayerCardInfo and GfxMovie_PlayerDetailInfo.OnGetCardInfoComplete.
    fn card_info(&self, uin: u32) -> Result<CardInfo> {
        let clan = match self.store.clan_of(uin)? {
            Some((id, _)) => self.store.clan(id)?.map(|c| c.name).unwrap_or_default(),
            None => String::new(),
        };
        Ok(CardInfo {
            card_id: self.store.player_card(uin)?.unwrap_or(DEFAULT_CARD),
            experience: self.store.experience_of(uin)?,
            nick_name: self.store.nickname_of(uin)?.unwrap_or_default(),
            clan_name: clan,
            privacy_flags: self.friend_privacy(uin)?,
            ..Default::default()
        })
    }

    // GfxMovie_PlayerDetailInfo.OnGetCardListComplete expands all lower levels.
    // For an unlevelled row it looks up level 0 but sends level 1 in ModifyCard.
    fn owns_card(&self, uin: u32, r: &C2ZN_ReqModifyCard) -> Result<bool> {
        if r.card_id == DEFAULT_CARD {
            return Ok(r.id == DEFAULT_CARD && r.level == 0);
        }
        let Some(stages) = self.catalog.achievements.levels.get(&r.id) else { return Ok(false) };
        let p = self.store.achievement_progress(uin)?;
        Ok(stages
            .iter()
            .any(|s| s.card != 0 && s.card == r.card_id && s.level.max(1) == r.level && p.completed.contains_key(&(r.id, s.level))))
    }

    // TGPlayerController.NtfGetPlayerCardInfo sends Priority (FirstBlood through
    // TankBaseDestroyer). TGOnlineAchievement.OnNtfPlayerCardInfo calls ShowPlayerCard.
    fn show_card(&mut self, uin: u32, notice_id: i32) -> Result<Vec<AppFrame>> {
        let Some(room) = self.rooms.room_of(uin) else { return Ok(vec![]) };
        if !room.playing || !(0..=12).contains(&notice_id) {
            return Ok(vec![]);
        }
        let recipients: Vec<_> = room.members.iter().filter(|m| m.state == player::STATE_IN_MATCH).map(|m| m.uin).collect();
        if !recipients.contains(&uin) {
            return Ok(vec![]);
        }
        let frame = ZN2C_NtfShowCard { notice_id, uin: uin.into(), card_info: self.card_info(uin)? }.frame()?;
        for other in recipients {
            if other != uin && self.online.contains(&other) {
                self.rooms.push(other, frame.clone());
            }
        }
        Ok(vec![frame])
    }

    // GfxMovie_AchievementSystem.RequestAward, UpdateCurrentLiBagData and
    // OnGetAwardReturn. GfxMovie_AchiScoreAwards.OnGetAwardReturn compares 33024.
    fn get_award(&mut self, s: &mut ZoneSession, r: C2ZN_ReqGetAward) -> Result<Vec<AppFrame>> {
        let reply = |result| -> Result<AppFrame> { Ok(ZN2C_ResGetAward { result, level: r.level }.frame()?) };
        let Some(award) = self.catalog.achievements.awards.get(&r.level) else { return Ok(vec![reply(WRONG_DATA)?]) };
        if r.item_id != 0 {
            return Ok(vec![reply(WRONG_DATA)?]);
        }
        let uin = s.state.uin;
        if self.achievement_score(uin)? < award.score || self.store.achievement_award_flags(uin)? != 0 {
            return Ok(vec![reply(ACH_FAIL)?]);
        }
        // TGAchievementAwardManager.GetAwardsTipsByLevel enumerates every nonzero
        // slot. TGOnlineClient.OnTGOnlineDelegate_NtfUpdatePlayerProperty and
        // GfxMovie_LoginLobby.OnNtfUpdatePlayerProperty consume the A00A change.
        // Use the shop allocator with the PH Ach gain/reason.
        let now = self.now();
        let mut pending = ZoneSession { state: s.state.clone(), ..*s };
        let start = pending.state.props.len();
        for &(item, hours) in &award.items {
            let mut props = build_commodity_props(&mut pending.state, &self.catalog, self.cfg.player.template_uin, &[item], hours, now);
            for p in &mut props {
                p.gain_type = ACH_GAIN;
            }
            pending.state.props.extend(props);
        }
        let mut out = vec![reply(i32::from(err::ZONE_SUCC))?];
        out.extend(self.update_frames(&pending, ACH_UPDATE, update_op::ADD, &pending.state.props[start..], Cost::default())?);
        match self.store.claim_achievement_award(&pending.state, r.level, now) {
            Ok(true) => *s = pending,
            Ok(false) => return Ok(vec![reply(ACH_FAIL)?]),
            Err(e) => {
                eprintln!("[af-server] C011 claim failed for {uin}, rolled back: {e}");
                return Ok(vec![reply(ACH_FAIL)?]);
            }
        }
        // The claim is committed. A secondary storage check can retry at login
        // and must never suppress the already earned C012 / A00A.
        match self.storage_achievement(&s.state) {
            Ok(notices) => out.extend(notices),
            Err(e) => eprintln!("[af-server] C011 storage check deferred for {uin}: {e}"),
        }
        Ok(out)
    }

    // Requests use 64-bit UINs. Never truncate a different player's UIN onto a local profile.
    fn achievement_target(&self, uin: u64) -> Result<Option<u32>> {
        let Ok(id) = u32::try_from(uin) else { return Ok(None) };
        Ok(self.store.has_profile(id)?.then_some(id))
    }

    pub fn handle_achievement(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let body = &req.frame.body;
        let me = c.uin;
        let data = &self.catalog.achievements;
        let response = match req.frame.cmd {
            // TGUI_AchievementList.GetAchievementList requests child types separately.
            // InitilizeAchievementList / UpdateAchievementData / UpdateAchievementList
            // display CurLevel - 1 earned stages until the final stage is triggered.
            C2ZN_ReqAchieveInfo::CMD => {
                let r: C2ZN_ReqAchieveInfo = decode(body)?;
                let mut info = AchieveInfo { uin: r.player_uin, group_type: r.group_type, ..Default::default() };
                let mut result = WRONG_DATA;
                if let Some(uin) = self.achievement_target(r.player_uin)?
                    && usize::from(r.group_type) < GROUP_COUNT
                    && r.group_type != 0
                {
                    let p = self.store.achievement_progress(uin)?;
                    for stages in data.levels.values() {
                        let Some(first) = stages.first() else { continue };
                        if first.group != r.group_type && first.parent != r.group_type {
                            continue;
                        }
                        let current =
                            stages.iter().find(|s| !p.completed.contains_key(&(s.id, s.level))).unwrap_or_else(|| stages.last().unwrap());
                        let date = p.completed.get(&(current.id, current.level)).copied();
                        info.achieve_details.push(detail(current, p.totals.get(&current.id).copied().unwrap_or_default(), date));
                    }
                    if info.achieve_details.len() <= MAX_DETAILS {
                        info.achieve_count = info.achieve_details.len() as u32;
                        result = ACH_SUCC;
                    } else {
                        info.achieve_details.clear();
                    }
                }
                ZN2C_ResAchieveInfo { result, player_achieve_info: info }.frame()?
            }
            // GfxMovie_PlayerDetailInfo.GetCardList sends no target, just TDR padding.
            // GfxMovie_PlayerDetailInfo.OnGetCardListComplete adds the default itself.
            C2ZN_ReqAchieveGot::CMD => {
                let _: C2ZN_ReqAchieveGot = decode(body)?;
                let p = self.store.achievement_progress(me)?;
                let mut got = Vec::new();
                for stages in data.levels.values() {
                    if let Some(stage) = stages.iter().rev().find(|s| p.completed.contains_key(&(s.id, s.level))) {
                        got.push(AchieveGot { id: stage.id, level: stage.level, flags: flags(stage, true) });
                    }
                }
                ZN2C_ResAchieveGot { result: ACH_SUCC, count: got.len() as i32, achieve_gots: got }.frame()?
            }
            // GfxMovie_PlayerDetailInfo.ModifyCard / OnModifyCardComplete.
            C2ZN_ReqModifyCard::CMD => {
                let r: C2ZN_ReqModifyCard = decode(body)?;
                let result = if self.owns_card(me, &r)? {
                    self.store.set_player_card(me, r.card_id)?;
                    ACH_SUCC
                } else {
                    WRONG_DATA
                };
                ZN2C_ResModifyCard { result, card_id: r.card_id }.frame()?
            }
            // GfxMovie_AchievementSystem.OnStart / OnGetRecentlyAchievedComplete
            // request self. GfxMovie_PlayerDetailInfo.OnLoad / ReqGetAchieveData
            // also inspect another player.
            C2ZN_ReqAchieveStatic::CMD => {
                let r: C2ZN_ReqAchieveStatic = decode(body)?;
                let (result, player_achieve_static) = match self.achievement_target(r.player_uin)? {
                    Some(uin) => (ACH_SUCC, statistics(data, &self.store.achievement_progress(uin)?, r.player_uin)),
                    None => (WRONG_DATA, AchieveStatic { uin: r.player_uin, ..Default::default() }),
                };
                ZN2C_ResAchieveStatic { result, player_achieve_static }.frame()?
            }
            // TGUI_AchievementList.GetFrontAchievedData / OnGetFrontAchievedDataComplete
            // merges the current row with TGAchievementManager.UpdateFrontAchievedData.
            C2ZN_ReqAchieveAccomplished::CMD => {
                let r: C2ZN_ReqAchieveAccomplished = decode(body)?;
                let mut res = ZN2C_ResAchieveAccomplished { result: WRONG_DATA, uin: r.player_uin, id: r.id, ..Default::default() };
                if let Some(uin) = self.achievement_target(r.player_uin)?
                    && data.levels.contains_key(&r.id)
                {
                    let p = self.store.achievement_progress(uin)?;
                    for ((id, level), date) in p.completed {
                        if id == r.id {
                            res.player_achieve_accoms.push(AchieveAccomplished { level, date: date.max(0) as u64 })
                        }
                    }
                    res.count = res.player_achieve_accoms.len() as u32;
                    res.result = ACH_SUCC;
                }
                res.frame()?
            }
            // TGOnlineAchievement.OnlineNotification_CheckNewAchieve is one-way.
            // TGOnlineClient.CHUMMY_ACHIEVEMENT_ID / SingleFriendChummyAchievementGoal.
            // CheckQTAchi / ReportQTAchi require match evidence for types 2..4.
            C2ZN_NtfCheckNewAchieve::CMD => {
                let r: C2ZN_NtfCheckNewAchieve = decode(body)?;
                if r.type_ == SINGLE_CHUMMY
                    && let Some(friend) = self.store.friends(me)?.iter().find(|f| u64::from(f.uin) == r.friend_uin)
                {
                    return self.record_achievement_progress(me, 10042, friend.chummy.max(0) as u32);
                }
                return Ok(vec![]);
            }
            // GfxMovie_PlayerDetailInfo.OnLoad / OnGetCardInfoComplete and
            // GfxMovie_GeneralPlayerList.GetPlayerCardInfo pass the inspected UIN.
            C2ZN_ReqCardInfo::CMD => {
                let r: C2ZN_ReqCardInfo = decode(body)?;
                let (result, card_info) = match self.achievement_target(r.uin)? {
                    Some(uin) => (ACH_SUCC, self.card_info(uin)?),
                    None => (WRONG_DATA, CardInfo::default()),
                };
                ZN2C_ResCardInfo { result, uin: r.uin, card_info }.frame()?
            }
            C2ZN_ReqShowCard::CMD => return self.show_card(me, decode::<C2ZN_ReqShowCard>(body)?.notice_id),
            C2ZN_ReqGetAward::CMD => return self.get_award(c.session.as_mut().expect("session"), decode(body)?),
            other => return Err(ZoneError::Unhandled(other)),
        };
        Ok(vec![response])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_catalog::Catalog;
    use af_proto::{NtfPlayerInfo, NtfUpdatePlayerProperty, TdrStruct, ids::cmd, room};

    const A: u32 = 10001;
    const B: u32 = 10002;
    const NOW: i64 = 1_797_987_082;

    // A small PH-shaped fixture with real ladder/headshot thresholds, including
    // a hidden, unlevelled card and the first three-item score bundle.
    fn service() -> ZoneService {
        let mut cat = Catalog::from_plaintext(crate::tests::ITEMS, crate::tests::COMMS).unwrap();
        let mut data = Achievements::default();
        for (i, (goal, score, card)) in
            [(100, 15, 0), (1000, 150, 0), (5000, 750, 0), (10000, 1500, 10003), (20000, 3000, 10004)].into_iter().enumerate()
        {
            data.levels.entry(10002).or_default().push(Stage {
                id: 10002,
                level: (i + 1) as u8,
                group: 5,
                parent: 1,
                goal: Some(goal),
                score,
                card,
                hidden: false,
            });
        }
        for (id, group, goal, score, card) in [
            (10015, 6, None, 10, 10017),
            (10027, 21, None, 10, 0),
            (10032, 21, Some(1000000), 200, 10042),
            (10036, 21, None, 20, 0),
            (10038, 21, Some(50), 50, 10045),
            (10042, 21, Some(600), 50, 0),
            (10044, 21, Some(50000), 1000, 10047),
        ] {
            data.levels.insert(
                id,
                vec![Stage { id, level: 0, group, parent: if group == 6 { 1 } else { group }, goal, score, card, hidden: group == 6 }],
            );
        }
        let items = vec![(100336, 72), (100309, 72), (100294, 72)];
        for &(id, _) in &items {
            cat.items.insert(id, af_catalog::Item { id, consume_type: 1, ..Default::default() });
        }
        data.awards.insert(1, af_catalog::achievement::Award { score: 5000, items });
        cat.achievements = data;
        let cfg = af_config::ServerToml::parse(
            "[dedicated_server]\nenabled=true\nhost='127.0.0.1'\nport=7790\nkey='000102030405060708090a0b0c0d0e0f'",
        )
        .unwrap();
        let mut z = ZoneService::new(cfg, cat, af_store::Store::in_memory().unwrap());
        z.clock = || NOW;
        z
    }

    fn client(z: &mut ZoneService, uin: u32, name: &str) -> Client {
        let mut c = Client::new(uin);
        z.ensure_session(&mut c).unwrap();
        assert!(z.store.claim_nickname(uin, name).unwrap());
        c.session.as_mut().unwrap().state.nickname = Some(name.into());
        z.on_connect(uin);
        c
    }

    fn send(z: &mut ZoneService, c: &mut Client, m: impl Message) -> Vec<AppFrame> {
        z.handle_client(c, &ClientFrame { seq: 1, frame: m.frame().unwrap() }).unwrap()
    }
    fn read<M: Message>(frame: &AppFrame) -> M {
        assert_eq!(frame.cmd, M::CMD);
        M::from_bytes(&frame.body).unwrap()
    }
    fn profile(z: &ZoneService, c: &Client) -> af_proto::PlayerInfo {
        NtfPlayerInfo::from_bytes(&z.player_info_frame(c.session.as_ref().unwrap(), true).unwrap().body).unwrap().info
    }

    #[test]
    fn fresh_player_has_catalog_rows_no_unlocks_and_default_card() {
        let mut z = service();
        let mut a = client(&mut z, A, "Ana");
        let list: ZN2C_ResAchieveInfo = read(&send(&mut z, &mut a, C2ZN_ReqAchieveInfo { player_uin: A.into(), group_type: 5 })[0]);
        let info = list.player_achieve_info;
        assert_eq!((list.result, info.uin, info.group_type, info.achieve_count), (ACH_SUCC, A.into(), 5, 1));
        assert_eq!(info.achieve_details, [AchieveDetail { id: 10002, level: 1, flags: IS_LEVEL, ..Default::default() }]);
        let got: ZN2C_ResAchieveGot = read(&send(&mut z, &mut a, C2ZN_ReqAchieveGot::default())[0]);
        assert_eq!((got.result, got.count, got.achieve_gots.len()), (ACH_SUCC, 0, 0));
        let stats: ZN2C_ResAchieveStatic = read(&send(&mut z, &mut a, C2ZN_ReqAchieveStatic { player_uin: A.into() })[0]);
        assert_eq!(stats.player_achieve_static.achieve_statics, [0; 27]);
        assert_eq!(stats.player_achieve_static.latest_achieve_count, 0);
        let card: ZN2C_ResCardInfo = read(&send(&mut z, &mut a, C2ZN_ReqCardInfo { uin: A.into() })[0]);
        assert_eq!(
            card.card_info,
            CardInfo { card_id: 10000, nick_name: "Ana".into(), privacy_flags: af_proto::friend::PPT_ADD_BY_VERIFY, ..Default::default() }
        );
        let p = profile(&z, &a);
        assert_eq!((p.card_id, p.ach_score, p.ach_award_flags), (10000, 0, 0));
    }

    #[test]
    fn absolute_progress_history_current_stage_and_peer_summary() {
        let mut z = service();
        let mut a = client(&mut z, A, "Ana");
        let mut b = client(&mut z, B, "Ben");
        assert!(z.record_achievement_progress(A, 10002, 99).unwrap().is_empty());
        let new = z.record_achievement_progress(A, 10002, 1250).unwrap();
        assert_eq!(new.len(), 2);
        let d = read::<ZN2C_NtfNewAchieve>(&new[1]).achieve;
        assert_eq!((d.id, d.level, d.flags, d.cumulate, d.date), (10002, 2, IS_LEVEL | TRIGGERED, 1000, NOW as u64));
        z.clock = || NOW + 1;
        assert!(z.record_achievement_progress(A, 10002, 100).unwrap().is_empty());
        let list: ZN2C_ResAchieveInfo = read(&send(&mut z, &mut a, C2ZN_ReqAchieveInfo { player_uin: A.into(), group_type: 1 })[0]);
        let rows = list.player_achieve_info.achieve_details;
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].level, rows[0].cumulate, rows[0].flags, rows[1].flags), (3, 1250, IS_LEVEL, IS_HIDE));
        let r: ZN2C_ResAchieveAccomplished =
            read(&send(&mut z, &mut a, C2ZN_ReqAchieveAccomplished { player_uin: A.into(), id: 10002 })[0]);
        assert_eq!((r.result, r.uin, r.id, r.count), (ACH_SUCC, A.into(), 10002, 2));
        assert_eq!(r.player_achieve_accoms[0], AchieveAccomplished { level: 1, date: NOW as u64 });
        assert_eq!(r.player_achieve_accoms[1].level, 2);
        z.record_achievement_progress(A, 10002, 20000).unwrap();
        let s: ZN2C_ResAchieveStatic = read(&send(&mut z, &mut b, C2ZN_ReqAchieveStatic { player_uin: A.into() })[0]);
        let p = s.player_achieve_static;
        assert_eq!((s.result, p.uin, p.ach_score, p.latest_achieve_count), (ACH_SUCC, A.into(), 5415, 5));
        assert_eq!((p.achieve_statics[0], p.achieve_statics[1], p.achieve_statics[5]), (5, 5, 5));
        assert_eq!(p.latest_achieve_details[0].level, 5);
        assert_eq!(z.achievement_score(B).unwrap(), 0);
        let got: ZN2C_ResAchieveGot = read(&send(&mut z, &mut a, C2ZN_ReqAchieveGot::default())[0]);
        assert_eq!(got.achieve_gots, [AchieveGot { id: 10002, level: 5, flags: TRIGGERED | IS_LEVEL }]);
    }

    #[test]
    fn refuses_unearned_then_grants_bundle_once_even_after_relogin() {
        let mut z = service();
        let mut a = client(&mut z, A, "Ana");
        let req = C2ZN_ReqGetAward { level: 1, item_id: 0 };
        let before = a.session.as_ref().unwrap().state.clone();
        let refusal = send(&mut z, &mut a, req.clone());
        assert_eq!(refusal.len(), 1);
        assert_eq!(read::<ZN2C_ResGetAward>(&refusal[0]), ZN2C_ResGetAward { result: ACH_FAIL, level: 1 });
        assert_eq!(before, a.session.as_ref().unwrap().state);
        z.record_achievement_progress(A, 10002, 20000).unwrap();
        for bad in [C2ZN_ReqGetAward { level: 0, item_id: 0 }, C2ZN_ReqGetAward { level: 1, item_id: 100001 }] {
            assert_eq!(read::<ZN2C_ResGetAward>(&send(&mut z, &mut a, bad)[0]).result, WRONG_DATA);
        }
        let frames = send(&mut z, &mut a, req.clone());
        assert_eq!(frames.iter().map(|f| f.cmd).collect::<Vec<_>>(), [0xc012, cmd::NTF_UPDATEPLAYERPROPERTY]);
        assert_eq!(read::<ZN2C_ResGetAward>(&frames[0]), ZN2C_ResGetAward { result: 33024, level: 1 });
        let update = NtfUpdatePlayerProperty::from_bytes(&frames[1].body).unwrap();
        assert_eq!((update.reason, update.update_flag), (ACH_UPDATE, live::UPDATE_FLAG_PROP));
        assert_eq!(update.props.iter().map(|p| p.prop.item_id).collect::<Vec<_>>(), [100336, 100309, 100294]);
        for p in update.props {
            assert_eq!((p.op_type, p.prop.gain_type, p.prop.availability_hour, p.prop.obtain_time), (update_op::ADD, ACH_GAIN, 72, NOW));
        }
        let after = z.store.load_player(A).unwrap().unwrap();
        assert_eq!(after.wallet, before.wallet);
        assert_eq!(after.props.len(), before.props.len() + 3);
        assert_eq!(after, a.session.as_ref().unwrap().state);
        assert_eq!(profile(&z, &a).ach_award_flags, 1);
        a.session = Some(z.open_session(A).unwrap());
        let replay = send(&mut z, &mut a, req);
        assert_eq!(replay.len(), 1);
        assert_eq!(read::<ZN2C_ResGetAward>(&replay[0]).result, ACH_FAIL);
        assert_eq!(z.store.load_player(A).unwrap().unwrap(), after);
    }

    #[test]
    fn inventory_failure_returns_only_failure_and_allows_retry() {
        let mut z = service();
        let mut a = client(&mut z, A, "Ana");
        z.record_achievement_progress(A, 10002, 20000).unwrap();
        let req = C2ZN_ReqGetAward { level: 1, item_id: 0 };
        // Force a duplicate inventory GID at write time.
        let state = &mut a.session.as_mut().unwrap().state;
        let before = state.clone();
        state.props.push(state.props[0].clone());
        let failed = send(&mut z, &mut a, req.clone());
        assert_eq!(failed.len(), 1);
        assert_eq!(read::<ZN2C_ResGetAward>(&failed[0]).result, ACH_FAIL);
        assert_eq!(z.store.load_player(A).unwrap().unwrap(), before);
        assert_eq!(profile(&z, &a).ach_award_flags, 0);
        a.session = Some(z.open_session(A).unwrap());
        assert_eq!(read::<ZN2C_ResGetAward>(&send(&mut z, &mut a, req)[0]).result, 33024);
    }

    #[test]
    fn card_requires_matching_unlock_and_survives_relogin_and_peer_lookup() {
        let mut z = service();
        let mut a = client(&mut z, A, "Ana");
        let mut b = client(&mut z, B, "Ben");
        let edit = C2ZN_ReqModifyCard { card_id: 10003, id: 10002, level: 4 };
        assert_eq!(read::<ZN2C_ResModifyCard>(&send(&mut z, &mut a, edit.clone())[0]).result, WRONG_DATA);
        z.record_achievement_progress(A, 10002, 20000).unwrap();
        let forged = C2ZN_ReqModifyCard { level: 5, ..edit.clone() };
        assert_eq!(read::<ZN2C_ResModifyCard>(&send(&mut z, &mut a, forged)[0]).result, WRONG_DATA);
        assert_eq!(read::<ZN2C_ResModifyCard>(&send(&mut z, &mut a, edit)[0]), ZN2C_ResModifyCard { result: ACH_SUCC, card_id: 10003 });
        a.session = Some(z.open_session(A).unwrap());
        assert_eq!(profile(&z, &a).card_id, 10003);
        z.store.set_sns_privacy(A, 8).unwrap();
        let card: ZN2C_ResCardInfo = read(&send(&mut z, &mut b, C2ZN_ReqCardInfo { uin: A.into() })[0]);
        assert_eq!((card.result, card.uin, card.card_info.card_id, card.card_info.privacy_flags), (ACH_SUCC, A.into(), 10003, 8));
        assert_eq!(card.card_info.nick_name, "Ana");
        let bad: ZN2C_ResCardInfo = read(&send(&mut z, &mut b, C2ZN_ReqCardInfo { uin: (1 << 32) + u64::from(A) })[0]);
        assert_eq!(bad.result, WRONG_DATA);
        z.record_achievement_progress(A, 10015, 1).unwrap();
        let got: ZN2C_ResAchieveGot = read(&send(&mut z, &mut a, C2ZN_ReqAchieveGot::default())[0]);
        assert!(got.achieve_gots.contains(&AchieveGot { id: 10015, level: 0, flags: TRIGGERED | IS_HIDE }));
        for edit in [C2ZN_ReqModifyCard { card_id: 10017, id: 10015, level: 1 }, C2ZN_ReqModifyCard { card_id: 10000, id: 10000, level: 0 }]
        {
            let res: ZN2C_ResModifyCard = read(&send(&mut z, &mut a, edit.clone())[0]);
            assert_eq!((res.result, profile(&z, &a).card_id), (ACH_SUCC, edit.card_id));
        }
    }

    #[test]
    fn show_card_only_inside_playing_room() {
        let mut z = service();
        let mut a = client(&mut z, A, "Ana");
        let mut b = client(&mut z, B, "Ben");
        let outsider = client(&mut z, 10003, "Max");
        let show = C2ZN_ReqShowCard { notice_id: 3 };
        assert!(send(&mut z, &mut a, show.clone()).is_empty());
        let create = room::ReqCreateMatchRoom { name: "Arena".into(), fighter_capacity: 8, ..Default::default() };
        z.handle_client(&mut a, &ClientFrame { seq: 1, frame: AppFrame::zone(room::cmd::REQ_CREATEMATCHROOM, create.to_bytes().unwrap()) })
            .unwrap();
        let id = z.rooms.room_of(A).unwrap().id;
        z.join_room(B, "Ben".into(), id, None).unwrap();
        z.handle_client(&mut b, &ClientFrame { seq: 1, frame: AppFrame::zone(room::cmd::REQ_SETREADYTOMATCH, vec![0]) }).unwrap();
        assert!(send(&mut z, &mut a, show.clone()).is_empty());
        z.handle_client(
            &mut a,
            &ClientFrame { seq: 1, frame: AppFrame::zone(room::cmd::REQ_STARTMATCH, room::ReqSetInMatch(0).to_bytes().unwrap()) },
        )
        .unwrap();
        z.rooms.take_outbox(B);
        assert!(send(&mut z, &mut a, C2ZN_ReqShowCard { notice_id: 13 }).is_empty());
        let own = send(&mut z, &mut a, show);
        assert_eq!(own, z.rooms.take_outbox(B));
        let n: ZN2C_NtfShowCard = read(&own[0]);
        assert_eq!((n.notice_id, n.uin, n.card_info.nick_name.as_str()), (3, A.into(), "Ana"));
        assert!(z.rooms.take_outbox(outsider.uin).is_empty());
        assert!(send(&mut z, &mut b, C2ZN_NtfCheckNewAchieve { type_: 3, friend_uin: A.into() }).is_empty());
    }

    #[test]
    fn social_conditions_come_from_the_server() {
        let mut z = service();
        let mut a = client(&mut z, A, "Ana");
        let check = C2ZN_NtfCheckNewAchieve { type_: SINGLE_CHUMMY, friend_uin: B.into() };
        assert!(send(&mut z, &mut a, check.clone()).is_empty());
        for friend in B..B + 50 {
            z.store.add_friends(A, friend, NOW).unwrap()
        }
        assert!(send(&mut z, &mut a, check).is_empty());
        send(&mut z, &mut a, af_proto::clan::C2ZN_ReqCreateClan { uin: A.into(), clan_name: "Wolves".into(), ..Default::default() });
        let notices = z.rooms.take_outbox(A);
        assert_eq!(notices.iter().map(|n| read::<ZN2C_NtfNewAchieve>(n).achieve.id).collect::<Vec<_>>(), [10027, 10038]);
        assert_eq!(z.card_info(A).unwrap().clan_name, "Wolves");
        let p = statistics(&z.catalog.achievements, &z.store.achievement_progress(A).unwrap(), A.into());
        assert_eq!((p.ach_score, p.achieve_statics[0], p.achieve_statics[21]), (60, 2, 2));
        z.social_achievements(A).unwrap();
        assert!(z.rooms.take_outbox(A).is_empty());
    }

    #[test]
    fn persisted_spending_and_storage_conditions() {
        let mut z = service();
        let a = client(&mut z, A, "Ana");
        let mut state = a.session.unwrap().state;
        let rows = af_game::debit_rows(
            Cost { gp: 1000000, tp: 50000, ..Default::default() },
            state.wallet,
            af_proto::ids::moneyflow::BUY,
            NOW,
            "test",
            &[],
        );
        z.store.save_player(&state, &rows, "test").unwrap();
        let frames = z.spending_achievements(A).unwrap();
        assert_eq!(read::<ZN2C_NtfNewAchieve>(&frames[0]).achieve.id, 10032);
        assert_eq!(read::<ZN2C_NtfNewAchieve>(&frames[1]).achieve.id, 10044);
        let props = build_commodity_props(&mut state, &z.catalog, z.cfg.player.template_uin, &[100001; 51], 72, NOW);
        state.props.extend(props);
        let frames = z.storage_achievement(&state).unwrap();
        assert_eq!(read::<ZN2C_NtfNewAchieve>(&frames[0]).achieve.id, 10036);
    }

    #[test]
    fn rejects_malformed_requests_without_claiming() {
        let mut z = service();
        let mut a = client(&mut z, A, "Ana");
        z.record_achievement_progress(A, 10002, 20000).unwrap();
        for &cmd in ACHIEVEMENT_HANDLED {
            let req = ClientFrame { seq: 1, frame: AppFrame::zone(cmd, vec![]) };
            assert!(matches!(z.handle_client(&mut a, &req), Err(ZoneError::Decode { .. })));
        }
        assert_eq!(z.store.achievement_award_flags(A).unwrap(), 0);
        assert_eq!(z.store.player_card(A).unwrap(), None);
    }

    // Optional end-to-end check with the installed catalogs. No game files in Git.
    #[test]
    fn installed_ph_catalog() {
        let Some(dir) = std::env::var_os("AF_PH_CONFIG_DIR") else { return };
        let mut z = service();
        z.catalog = Catalog::load_dir(std::path::Path::new(&dir)).unwrap();
        let data = &z.catalog.achievements;
        assert_eq!(data.levels.len(), 355);
        assert_eq!(data.levels.values().map(Vec::len).sum::<usize>(), 440);
        assert_eq!(data.levels.values().flatten().filter(|s| s.card != 0).count(), 216);
        assert_eq!(data.awards.len(), 6);
        let mut a = client(&mut z, A, "Ana");
        let mut seen = std::collections::BTreeSet::new();
        for group_type in 1..GROUP_COUNT as u8 {
            let res: ZN2C_ResAchieveInfo = read(&send(&mut z, &mut a, C2ZN_ReqAchieveInfo { player_uin: A.into(), group_type })[0]);
            assert_eq!(res.result, ACH_SUCC);
            for row in res.player_achieve_info.achieve_details {
                assert_eq!(row.flags & TRIGGERED, 0);
                seen.insert(row.id);
            }
        }
        assert_eq!(seen.len(), 355);
        assert_eq!(z.record_achievement_progress(A, 10026, 100).unwrap().len(), 15);
        let h: ZN2C_ResAchieveAccomplished =
            read(&send(&mut z, &mut a, C2ZN_ReqAchieveAccomplished { player_uin: A.into(), id: 10026 })[0]);
        assert_eq!(h.count, 15);
        let s: ZN2C_ResAchieveStatic = read(&send(&mut z, &mut a, C2ZN_ReqAchieveStatic { player_uin: A.into() })[0]);
        assert_eq!(s.player_achieve_static.latest_achieve_count, 10);
        for level in 1..=6 {
            let uin = A + u32::from(level);
            let mut c = client(&mut z, uin, &format!("User{level}"));
            for &id in &seen {
                z.record_achievement_progress(uin, id, u32::MAX).unwrap();
            }
            assert_eq!(z.achievement_score(uin).unwrap(), 152095);
            let got: ZN2C_ResAchieveGot = read(&send(&mut z, &mut c, C2ZN_ReqAchieveGot::default())[0]);
            assert_eq!(got.count, 355);
            let req = C2ZN_ReqGetAward { level, item_id: 0 };
            let frames = send(&mut z, &mut c, req.clone());
            assert_eq!(read::<ZN2C_ResGetAward>(&frames[0]).result, 33024);
            let props: Vec<_> = frames[1..]
                .iter()
                .filter(|f| f.cmd == cmd::NTF_UPDATEPLAYERPROPERTY)
                .flat_map(|f| NtfUpdatePlayerProperty::from_bytes(&f.body).unwrap().props)
                .map(|p| (p.prop.item_id, p.prop.availability_hour))
                .collect();
            assert_eq!(props, z.catalog.achievements.awards[&level].items);
            assert_eq!(profile(&z, &c).ach_award_flags, 1 << (level - 1));
            assert_eq!(read::<ZN2C_ResGetAward>(&send(&mut z, &mut c, req)[0]).result, ACH_FAIL);
        }
    }
}
