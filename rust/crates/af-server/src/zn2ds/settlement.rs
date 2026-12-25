//! Projection of the PH PvP report into A11B and persistent profile queries.
use super::*;
use af_proto::{mission::*, records::ZN2C_ResPlayerPVPRecord};
use af_tdr::frame::AppFrame;

type Awards = HashMap<u32, (u32, u32)>;
pub(super) type Report = (PVPStatisReport, Awards);
type Delivery = BTreeMap<u32, Vec<AppFrame>>;

fn nonnegative<T: TryFrom<i32>>(n: i32) -> Result<T> {
    n.try_into().map_err(|_| invalid("negative or out-of-range statistic"))
}

/// proto_zn2ds.GameReport/PlayerScore -> corresponding proto_c2zn PvP fields.
/// NOT DERIVED: v8 Score is not a kill count. No per-player duration, rounds,
/// received damage, team scores or item wear. Leave missing data empty.
pub(super) fn from_v8(r: GameReport) -> Result<Report> {
    let mut awards = Awards::new();
    let mut players = Vec::new();
    for p in r.player_score_list {
        // INFERRED direct units only: PlayerScore.BaseEXP / GP to
        // PlayerGameScore.ExperienceGetBase / GamePointGetBase. No Bonus
        // formula or currency is defined, so never credit Bonus.
        awards.insert(p.uin, (nonnegative(p.base_exp)?, nonnegative(p.gp)?));
        players.push(PVPPlayerStatis {
            uin: p.uin.into(),
            player_camp: nonnegative(p.team_index)?,
            score: nonnegative(p.score)?,
            times_be_killed: nonnegative(p.deaths)?,
            damage_value: nonnegative(p.damage)?,
            times_c4_plant: nonnegative(p.c4_plant_count)?,
            times_c4_defuse: nonnegative(p.c4_defuse_count)?,
            spec_statis: PVPPlayerSpecStatis {
                times_headshot: nonnegative(p.head_shot_kill)?,
                times_revenge: nonnegative(p.revenge_kill)?,
                times_grenades_kill: nonnegative(p.grenade_kill)?,
                times_grenades_headshot: nonnegative(p.head_grenade_kill)?,
                times_dagger_kill: nonnegative(p.knife_kill)?,
                times_dagger_headshot: nonnegative(p.head_knife_kill)?,
                times_ax_kill: nonnegative(p.axe_kill)?,
                times_ax_headshot: nonnegative(p.head_axe_kill)?,
                times_x_wall_kill: nonnegative(p.wall_kill)?,
                times_x_wall_headshot: nonnegative(p.head_wall_kill)?,
                ..Default::default()
            },
            ..Default::default()
        });
    }
    Ok((
        PVPStatisReport {
            game_statis: PVPGameStatis {
                game_time: nonnegative(r.match_time)?,
                player_count: nonnegative(r.player_count)?,
                winning_camp: nonnegative(r.winner_team_index)?,
                ace_uin: r.ace_uin.into(),
                mvp_uin: r.mvp_uin.into(),
                c4_plant_expert: r.top_c4_plant_uin.into(),
                c4_defuse_expert: r.top_c4_defuse_uin.into(),
                ..Default::default()
            },
            player_count: nonnegative(r.player_count)?,
            player_statis: players,
            ..Default::default()
        },
        awards,
    ))
}

impl ZoneService {
    pub(super) fn settle_pvp(&self, a: &Assignment, r: PVPStatisReport, awards: Awards) -> Result<Delivery> {
        let g = &r.game_statis;
        // TGGame.EndGame sets PMEndMatchInvalid. PVPGameStatis.InvalidMatch
        // at +59 is also printed by 0x1505412. Local fail-closed validation.
        if g.invalid_match != 0
            || g.winning_camp > 2
            || usize::from(g.player_count) != a.fighters.len()
            || r.player_statis.len() != a.fighters.len()
            || r.spectator_list.len() != a.observers.len()
            || a.fighters.len() + a.observers.len() > 32
        {
            return Err(invalid("invalid game or roster size"));
        }
        for uin in [
            g.star_uin,
            g.ace_uin,
            g.mvp_uin,
            g.c4_plant_expert,
            g.c4_defuse_expert,
            g.cp_pioneer,
            g.pk_win_match_uin,
        ] {
            if uin != 0 && !u32::try_from(uin).is_ok_and(|u| a.fighters.contains_key(&u)) {
                return Err(invalid("nonparticipant in game statistics"));
            }
        }
        let mut out = Delivery::new();
        // TGame.exe 0x155ae85 dispatches on MatchType. 0x1558cf2 reads
        // WinningCamp, 0x1558dfb iterates aligned score/stat rows. Result
        // is NOT DERIVED (no success branch here), left at zero.
        let mut end = ZN2C_NtfEndMatch {
            match_type: a.mode,
            player_count: g.player_count,
            spectator_count: r.spectator_count,
            statis: ZN2CPVPStatis {
                game_statis: g.clone(),
                ..Default::default()
            },
            ..Default::default()
        };
        for p in &r.player_statis {
            let uin = u32::try_from(p.uin).map_err(|_| invalid("wide player ID"))?;
            if out.contains_key(&uin) || a.fighters.get(&uin) != Some(&p.player_camp) {
                return Err(invalid("unknown player, camp change or duplicate"));
            }
            let state = self.store.load_player(uin)?.ok_or_else(|| invalid("missing player"))?;
            let (xp, gp) = awards.get(&uin).copied().unwrap_or_default();
            // 0x155907a..94 / 0x155917f..99: Current, Get, Get-GetBase.
            // TGScoreBoardController.GetHeadData and GfxMovie_Scoreboard.ShowOwnerPlayer
            // use BaseEXP + GetEXP. Current must be the pre-credit value.
            end.player_score_list.push(PlayerGameScore {
                uin: p.uin,
                player_nickname: state.nickname.ok_or_else(|| invalid("missing nickname"))?,
                camp: p.player_camp,
                experience_current: nonnegative(state.experience)?,
                experience_get: xp,
                experience_get_base: xp,
                game_point_current: state.wallet.gp,
                game_point_get: gp,
                game_point_get_base: gp,
                ..Default::default()
            });
            end.statis.player_statis.push(ZN2CPVPPlayerStatis {
                uin: p.uin,
                player_camp: p.player_camp,
                round_count: p.round_count,
                game_time: p.game_time,
                times_kill: p.times_kill,
                times_be_killed: p.times_be_killed,
                score: p.score,
                spec_statis: p.spec_statis.clone(),
            });
            let new_xp = state.experience.checked_add_unsigned(xp).ok_or_else(|| invalid("XP overflow"))?;
            let new_gp = state.wallet.gp.checked_add(gp).ok_or_else(|| invalid("GP overflow"))?;
            if xp != 0 || gp != 0 {
                self.store.set_match_balances(uin, new_xp, new_gp)?;
            }
            self.update_records(uin, a.mode, g, p, xp)?;
            let mut frames = Vec::new();
            self.match_tasks(a, g, p, &mut frames)?;
            self.match_achievements(a.mode, g, p, new_xp, &mut frames)?;
            out.insert(uin, frames);
        }
        // 0x155b01a: spectator array follows PlayerGameScore. No credits.
        for s in r.spectator_list {
            let uin = u32::try_from(s.uin).map_err(|_| invalid("wide spectator ID"))?;
            if !a.observers.contains(&uin) || out.insert(uin, Vec::new()).is_some() {
                return Err(invalid("unexpected spectator"));
            }
            let st = self.store.load_player(uin)?.ok_or_else(|| invalid("missing spectator"))?;
            end.spectator_list.push(ZN2CMatchSpectatorInfo {
                uin: s.uin,
                camp: s.camp,
                player_nickname: st.nickname.unwrap_or_default(),
                experience_current: nonnegative(st.experience)?,
            });
        }
        let frame = end.frame()?;
        for frames in out.values_mut() {
            frames.insert(0, frame.clone());
        }
        Ok(out)
    }

    // GfxMovie_PlayerDetailInfo.OnResGetPVPData, PVPCommonRecord/ModeRecord.
    // INFERRED: populate first unused mode slot after looking up by GameMode.
    // Do not evict a prior mode, wrap counters or credit unreported valid time.
    fn update_records(&self, uin: u32, mode: i32, g: &PVPGameStatis, p: &PVPPlayerStatis, xp: u32) -> Result<()> {
        let mut record: ZN2C_ResPlayerPVPRecord = self.store.player_record(uin)?;
        let common = &mut record.pvp_record;
        common.mode_record.resize_with(8, Default::default);
        record.pvp_ext1_record.mode_record.resize_with(16, Default::default);
        let slots = common.mode_record.iter_mut().chain(&mut record.pvp_ext1_record.mode_record);
        let mut empty = None;
        let mut current = None;
        for slot in slots {
            if slot.game_mode == mode {
                current = Some(slot);
                break;
            }
            if slot.game_mode == 0 && empty.is_none() {
                empty = Some(slot);
            }
        }
        let m = current.or(empty).ok_or_else(|| invalid("full PvP record"))?;
        m.game_mode = mode;
        macro_rules! add {
            ($field:expr,$delta:expr) => {
                $field = $field.checked_add($delta).ok_or_else(|| invalid("record overflow"))?
            };
        }
        add!(common.times, 1);
        add!(common.times_headshot, p.spec_statis.times_headshot.into());
        add!(common.times_kill_mistake, p.times_kill_mistake.into());
        add!(
            common.times_kill_by_melee,
            u32::from(p.spec_statis.times_dagger_kill) + u32::from(p.spec_statis.times_ax_kill)
        );
        add!(m.exp, xp);
        add!(m.times_ace, u16::from(g.ace_uin == p.uin));
        add!(m.times_mvp, u16::from(g.mvp_uin == p.uin));
        m.max_kill_per_game = m.max_kill_per_game.max(p.times_kill);
        m.max_exp_per_game = m
            .max_exp_per_game
            .max(xp.try_into().map_err(|_| invalid("XP outside mode record"))?);
        // TGGame.ECAMP_REBEL/REGULAR 0/1, GfxMovie_Scoreboard winner 2 draw.
        macro_rules! both {
            ($field:ident,$delta:expr) => {{
                add!(common.$field, $delta);
                add!(m.$field, $delta);
            }};
        }
        both!(times_win, u32::from(g.winning_camp == p.player_camp));
        both!(times_draw, u32::from(g.winning_camp == 2));
        both!(times_lose, u32::from(g.winning_camp != 2 && g.winning_camp != p.player_camp));
        both!(times_kill, p.times_kill.into());
        both!(times_be_killed, p.times_be_killed.into());
        both!(times_assist, p.times_assist.into());
        both!(damage_value, p.damage_value.into());
        both!(be_damaged_value, p.be_damage_value.into());
        both!(game_time, p.game_time.into());
        self.store.save_player_record(uin, &record)?;
        Ok(())
    }

    fn match_tasks(&self, a: &Assignment, g: &PVPGameStatis, p: &PVPPlayerStatis, out: &mut Vec<AppFrame>) -> Result<()> {
        let uin = p.uin as u32;
        // PH TGTaskInfo.int Description1/2/10/11/46/47/49/50/51 and
        // S_ResourceMission.bin exact parameter tuples. Require personal time
        // too (INFERRED). GfxMovie_Scoreboard.ShowOwnerPlayer divides by 60.
        if g.player_count <= 10 {
            return Ok(());
        }
        for m in self.store.missions(uin)? {
            let Some(t) = self.catalog.missions.tasks.get(&m.id) else {
                continue;
            };
            if t.clan || t.bar != 0 || !a.mission_gids.contains(&m.gid) {
                continue;
            }
            let goal = t.goal;
            let delta = match (m.id, goal.kind, goal.params) {
                (11, GOAL_PLAY_TIME, [4096, 0, 0, 14, 0, 0, 0, 0, 0]) => p.game_time / 60,
                (10, GOAL_MODE_ROUND, [BOMB, 0, 1, 14, 39, 5, 0, 0, 0]) if a.mode == BOMB => p
                    .round_statis_list
                    .iter()
                    .filter(|r| r.round_time > 30 && r.round_player_count > 10 && r.winning_camp == p.player_camp)
                    .count() as u16,
                _ if p.game_time <= 300 || g.game_time <= 300 => 0,
                (2, GOAL_MODE_TIMES, [4096, 0, 0, 14, 39, 5, 0, 0, 0]) => 1,
                _ if a.mode != BOMB => 0,
                (1, GOAL_MODE_TIMES, [BOMB, 0, 0, 14, 39, 5, 0, 0, 0]) => 1,
                (46, GOAL_KILL_ENEMY, [BOMB, 0, 0, 14, 39, 5, 0, 0, 0]) => p.times_kill,
                (47, GOAL_SPEC_KILL, [BOMB, 0, 8, 14, 39, 5, 0, 0, 0]) => p.spec_statis.times_headshot,
                (49, GOAL_SPEC_KILL, [BOMB, 0, 62, 14, 39, 5, 0, 0, 0]) => p.times_c4_plant,
                (50, GOAL_SPEC_KILL, [BOMB, 0, 63, 14, 39, 5, 0, 0, 0]) => p.times_c4_defuse,
                (51, GOAL_PLAY_TIME, [BOMB, 0, 0, 14, 39, 5, 0, 0, 0]) => p.game_time / 60,
                _ => 0, // NOT DERIVED: other filters and partial-minute carry.
            };
            if delta > 0
                && let Some(frame) = self.apply_match_progress(uin, m.gid, goal, m.progress.saturating_add(delta.into()))?
            {
                out.push(frame)
            }
        }
        Ok(())
    }

    fn match_achievements(&self, mode: i32, g: &PVPGameStatis, p: &PVPPlayerStatis, xp: i32, out: &mut Vec<AppFrame>) -> Result<()> {
        // PH TGAchievement.int AchiDescription and RestrictDesc=All for
        // precisely these IDs, with thresholds from DefaultTGAchievementSystem.
        // 10001/10002 require ladder matches, never ordinary PvP.
        let uin = p.uin as u32;
        let progress = self.store.achievement_progress(uin)?;
        let mut advance = |id, n: u32| -> Result<()> {
            if n > 0 {
                let old = progress.totals.get(&id).copied().unwrap_or_default();
                let total = old.checked_add(n).ok_or_else(|| invalid("achievement overflow"))?;
                out.extend(self.record_achievement_progress(uin, id, total)?);
            }
            Ok(())
        };
        advance(10020, p.be_damage_value)?;
        advance(10035, p.spec_statis.times_painting.into())?;
        if mode == BOMB {
            advance(10090, (g.winning_camp == p.player_camp).into())?;
            advance(10093, (g.mvp_uin == p.uin).into())?;
            advance(
                10089,
                p.round_statis_list.iter().filter(|r| r.winning_camp == p.player_camp).count() as u32,
            )?;
        }
        if mode == TDM {
            for (id, threshold) in [(10070, 40), (10071, 80)] {
                if p.times_kill >= threshold {
                    out.extend(self.record_achievement_progress(uin, id, 1)?);
                }
            }
        }
        if p.spec_statis.first_blood_with_melee == 1 {
            out.extend(self.record_achievement_progress(uin, 10015, 1)?);
        }
        out.extend(self.record_achievement_progress(uin, 10026, self.catalog.rank_level(xp))?);
        Ok(())
    }
}
