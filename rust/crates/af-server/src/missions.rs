//! PH tasks. Wire definitions and result values are from proto_c2zn.tdr. TGOnlineTask
//! declares the native calls. TGTaskManager, TGOnlinePlayerTaskData and GfxMovie_Task
//! supply the client-side transitions. Only the 26 open PH tasks are eligible.
//!
//! Inferred server policy (native handlers are not ScriptText): opaque monotonic GIDs,
//! initial New view, ordinary DescType zero, sender-only snapshot order, error precedence
//! and zeroed unused/error fields, visible IDs as eligible offers, one stable draw per
//! player/group/cycle, weekly epoch anchor, connected seconds and reward frame order.
//! Inferred restrictions: failed-only drop, New -> Viewed only, MIS_ERR_NOT_PRIVILEGE
//! for unsupported reports and MIS_ERR_PAPER_ID_INVALID for unassigned surveys.
//! No bar entitlement is issued. No active tutorial, survey, QT, timeout or D020 task
//! exists here. Unsupported reports cannot advance a node. Clan prestige settlement
//! and match qualification belong to the future match service.

use crate::{Result, ZoneError, ZoneService, ZoneSession, decode, lobby::Client};
use af_catalog::mission::{Goal, Missions, Task};
use af_game::{Cost, credit_rows};
use af_proto::mission::*;
use af_proto::{Message, ids::update_op};
use af_store::mission::{Entry, Finish};
use af_tdr::{
    TdrDateTime,
    frame::{AppFrame, ClientFrame},
};
use sha2::{Digest, Sha256};

pub const MISSION_HANDLED: &[u16] = &[
    C2ZN_ReqMisProgress::CMD,
    C2ZN_ReqAcceptMis::CMD,
    C2ZN_ReqAcceptRandomMis::CMD,
    C2ZN_ReqUpdateMisProgress::CMD,
    C2ZN_ReqDropMis::CMD,
    C2ZN_ReqCommitMis::CMD,
    C2ZN_NtfUpdateViewState::CMD,
    C2ZN_ReqTimeoutTimer::CMD,
    C2ZN_ReqOnlineTimer::CMD,
    C2ZN_ReqQuesResult::CMD,
    C2ZN_NtfQtEnterRoom::CMD,
    C2ZN_NtfQtLeaveRoom::CMD,
    C2ZN_ReqQtTimer::CMD,
    C2ZN_NtfClientFinMis::CMD,
];

// TGTaskManager.GetTodayStartTimeSeconds: Default__TGTaskManager.TodayStartHour=8
// cancels the script's -8h. BasicInfo.CycleTime=0 means one-shot. PH has 24 and 168h.
fn cycle(t: &Task, now: i64) -> i64 {
    if t.cycle_hours == 0 {
        0
    } else {
        now.div_euclid(i64::from(t.cycle_hours) * 3600)
    }
}

// TGTaskTable.ETaskNodeType plus PH EMisTargetType_PMTimes (21).
fn match_goal(kind: u16) -> bool {
    matches!(
        kind,
        GOAL_KILL_ENEMY | GOAL_PLAY_TIME | GOAL_MODE_ROUND | GOAL_MODE_TIMES | GOAL_SPEC_KILL | GOAL_PMTIMES
    )
}

// TGOnlinePlayerTaskData.PlayerTaskInfoWIP/Done. PH has one node at index 0,
// UTC timestamps, no required props. The generated encoder pads both fixed lists.
fn info(m: &Entry) -> PlayerMisInfo {
    PlayerMisInfo {
        uin: m.uin.into(),
        gid: m.gid,
        mis_id: m.id,
        state: m.state,
        view_state: m.view,
        accept_time: TdrDateTime::from_unix_utc(m.accepted),
        target_value: vec![m.progress],
        prop_gid_lst: vec![],
    }
}
fn progress(m: &Entry) -> MisProgressInfo {
    MisProgressInfo {
        gid: m.gid,
        target_value: vec![m.progress],
    }
}
fn finished(uin: u32, f: &Finish) -> MisFinishInfo {
    MisFinishInfo {
        uin: uin.into(),
        mis_id: f.id,
        times: f.times,
        finish_time: TdrDateTime::from_unix_utc(f.finished),
    }
}
// TGOnlineTask.OnNotifyPlayerTaskInfo: add/update starts timers, delete removes them.
fn notification(op: i16, now: i64, entries: &[Entry]) -> Result<AppFrame> {
    Ok(ZN2C_NtfMisInfo {
        operation: op,
        server_time: TdrDateTime::from_unix_utc(now),
        desc_type: if op == OP_DEL { DESC_EXPIRE } else { 0 },
        count: entries.len() as i16,
        missions: entries.iter().map(info).collect(),
    }
    .frame()?)
}

struct Board {
    uin: u32,
    now: i64,
    rank: u32,
    clan: bool,
    entries: Vec<Entry>,
    done: Vec<Finish>,
}

impl Board {
    fn find(&self, gid: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.gid == gid)
    }

    // TGTaskManager.GetTaskListAllForUI / AddPreRandomTask: the designated task
    // is displayed by ID, not as another random group. Keep the draw across restarts.
    fn pick<'a>(&self, catalog: &'a Missions, group: u32) -> Option<&'a Task> {
        let pool: Vec<_> = catalog.tasks.values().filter(|t| t.group == group && t.random).collect();
        let first = pool.first()?;
        let digest = Sha256::new()
            .chain_update(self.uin.to_le_bytes())
            .chain_update(group.to_le_bytes())
            .chain_update(cycle(first, self.now).to_le_bytes())
            .finalize();
        let draw = u32::from_le_bytes(digest[..4].try_into().unwrap());
        Some(pool[draw as usize % pool.len()])
    }

    // TGTaskManager.IsTaskAcceptableByInfo, CheckRankLimit, CheckGroupLimit,
    // CheckTeamLevelLimit and CheckNetbarLimit. Errors: TGOnlineTask.OnAcceptTaskResponse.
    fn eligible(&self, catalog: &Missions, t: &Task) -> std::result::Result<(), u16> {
        if let Some(m) = self.entries.iter().find(|m| m.group == t.group) {
            return Err(if m.state == STATE_OVER {
                SAME_CYC_ACCEPT
            } else {
                ALREADY_ACCEPT
            });
        }
        // D008 and D020 have no independently provable client goal in this catalog.
        // Do not offer unsupported nodes if a different table is installed.
        if !match_goal(t.goal.kind) && !matches!(t.goal.kind, GOAL_ONLINE_TIME | GOAL_TIMEOUT) {
            return Err(CANNOT_ACCEPT);
        }
        if t.cycle_hours == 0 && self.done.iter().any(|f| f.id == t.id) {
            return Err(CANNOT_ACCEPT);
        }
        if !(t.min_level..=t.max_level).contains(&self.rank) {
            return Err(LEVEL_LIMIT);
        }
        if t.clan && !self.clan {
            return Err(CLAN_LIMIT);
        }
        if t.bar != 0 {
            return Err(BAR_LIMIT);
        }
        if t.random && self.pick(catalog, t.group).map(|x| x.id) != Some(t.id) {
            return Err(CANNOT_ACCEPT);
        }
        if self.entries.len() >= usize::from(MAX_MISSION_ACCEPT_COUNT) {
            return Err(TOO_MANY_ACCEPT);
        }
        Ok(())
    }

    fn offers<'a>(&'a self, catalog: &'a Missions) -> impl Iterator<Item = &'a Task> {
        catalog.tasks.values().filter(|t| self.eligible(catalog, t).is_ok())
    }

    fn pre_random(&self, catalog: &Missions) -> Result<Option<AppFrame>> {
        let picks: Vec<_> = self
            .offers(catalog)
            .filter(|t| t.pre_random)
            .map(|t| MisPreRandom {
                group_id: t.group,
                mis_id: t.id,
            })
            .collect();
        if picks.is_empty() {
            return Ok(None);
        }
        Ok(Some(
            ZN2C_NtfPreRandomMis {
                count: picks.len() as i16,
                pre_random_mis: picks,
            }
            .frame()?,
        ))
    }

    // TGTRSeqAct_EndGame.Activated sends exactly (tutorial, 0, 1). The claim
    // itself is never evidence. Acknowledge only an already-proven client goal.
    fn report_result(&self, catalog: &Missions, gid: u64, index: u32, value: i32) -> u16 {
        let Some(m) = self.find(gid) else { return NO_MIS };
        let goal = catalog.tasks[&m.id].goal;
        if index != 0 || goal.kind != GOAL_CLIENT_FIN || value != 1 || goal.count != value {
            return NOT_PRIVILEGE;
        }
        if m.state == STATE_SUCC && m.progress == goal.count {
            SUCC
        } else {
            NOT_FINISH
        }
    }

    // TGTaskTimerObject.OnTrigger* -> TGOnlineTask.OnTrigger*Response. Remain is
    // seconds until the requested node, never a duration supplied by the client.
    fn timer(&self, catalog: &Missions, gid: u64, index: u32, kind: u16) -> (u16, u32) {
        let Some(m) = self.find(gid) else { return (NO_MIS, 0) };
        let t = &catalog.tasks[&m.id];
        if index != 0 || t.goal.kind != kind || m.state == STATE_OVER || kind == GOAL_QT_TIME {
            return (NOT_PRIVILEGE, 0);
        }
        let remain = (i64::from(t.goal.count) * 60 - m.seconds).max(0) as u32;
        (if remain == 0 { SUCC } else { TIMER_TOO_EARLY }, remain)
    }
}

impl ZoneService {
    // TGTaskManager.CheckTaskTiming uses elapsed minutes. Reconcile on the server
    // even without a timer request. Each connection begins at its own login time.
    fn refresh_missions(&mut self, uin: u32, now: i64, out: &mut Vec<AppFrame>) -> Result<Vec<Entry>> {
        let mut active = Vec::new();
        let mut expired = Vec::new();
        let mut changed = Vec::new();
        for mut m in self.store.missions(uin)? {
            let Some(t) = self.catalog.missions.tasks.get(&m.id) else {
                continue;
            };
            if cycle(t, m.accepted) != cycle(t, now) {
                self.store.remove_mission(&m)?;
                expired.push(m);
                continue;
            }
            if m.state == STATE_UNDERWAY && matches!(t.goal.kind, GOAL_ONLINE_TIME | GOAL_TIMEOUT) {
                let from = if t.goal.kind == GOAL_TIMEOUT {
                    m.checkpoint
                } else {
                    m.checkpoint.max(self.mission_since.get(&uin).copied().unwrap_or(now))
                };
                if now > from {
                    let limit = i64::from(t.goal.count) * 60;
                    m.seconds = (m.seconds + (now - from)).min(limit);
                    m.progress = (m.seconds / 60) as i32;
                    m.checkpoint = now;
                    if m.seconds == limit {
                        m.state = if t.goal.kind == GOAL_TIMEOUT { STATE_FAIL } else { STATE_SUCC };
                        changed.push(m.clone());
                    }
                    self.store.update_mission(&m)?;
                }
            }
            active.push(m);
        }
        if !expired.is_empty() {
            out.push(notification(OP_DEL, now, &expired)?);
        }
        if !changed.is_empty() {
            out.push(notification(OP_MOD, now, &changed)?);
        }
        Ok(active)
    }

    // Inferred delivery point for players who stay in the lobby across a UTC reset.
    pub(crate) fn mission_rollover(&mut self, s: &mut ZoneSession, out: &mut Vec<AppFrame>) -> Result<()> {
        let day = self.now().div_euclid(86_400);
        if day != s.mission_day && !self.catalog.missions.tasks.is_empty() {
            let board = self.board(s, out)?;
            out.extend(board.pre_random(&self.catalog.missions)?);
            s.mission_day = day;
        }
        Ok(())
    }

    pub(crate) fn mission_disconnect(&mut self, uin: u32) -> Result<()> {
        self.refresh_missions(uin, self.now(), &mut Vec::new())?;
        Ok(())
    }

    fn board(&mut self, s: &ZoneSession, out: &mut Vec<AppFrame>) -> Result<Board> {
        let now = self.now();
        let uin = s.state.uin;
        let entries = self.refresh_missions(uin, now, out)?;
        Ok(Board {
            uin,
            now,
            entries,
            rank: self.catalog.missions.rank(s.state.experience),
            clan: self.store.clan_of(uin)?.is_some(),
            done: self.store.mission_finishes(uin)?,
        })
    }

    // GfxMovie_LoginLobby.DelayCheckTaskFinished / DelayCheckTaskAcceptable need
    // done, pre-random and WIP data before auto-accept. Exact login order inferred.
    pub(crate) fn mission_profile(&mut self, s: &ZoneSession) -> Result<Vec<AppFrame>> {
        if self.catalog.missions.tasks.is_empty() {
            return Ok(vec![]);
        }
        let board = self.board(s, &mut Vec::new())?;
        let mut out = Vec::new();
        for batch in board.done.chunks(100) {
            out.push(
                ZN2C_NtfMisFinishList {
                    count: batch.len() as i16,
                    missions: batch.iter().map(|f| finished(board.uin, f)).collect(),
                }
                .frame()?,
            );
        }
        out.extend(board.pre_random(&self.catalog.missions)?);
        if !board.entries.is_empty() {
            out.push(notification(OP_ADD, board.now, &board.entries)?);
        }
        Ok(out)
    }

    // GfxMovie_Task.OnAcceptTaskResponse and TGOnlineTask.OnAcceptTaskResponse
    // consume the actual selected ID and start its timers from the D007 WIP row.
    fn accept_task(&mut self, b: &Board, id: u16) -> Result<AppFrame> {
        let catalog = &self.catalog.missions;
        let mut answer = ZN2C_ResAcceptMis {
            result: NO_MIS,
            mission: PlayerMisInfo {
                mis_id: id,
                ..Default::default()
            },
        };
        if let Some(t) = catalog.tasks.get(&id) {
            match b.eligible(catalog, t) {
                Err(code) => answer.result = code,
                Ok(()) => {
                    let entry = self
                        .store
                        .accept_mission(b.uin, id, t.group, b.now, STATE_UNDERWAY, VIEW_NEW)?;
                    answer.result = SUCC;
                    answer.mission = info(&entry);
                }
            }
        }
        Ok(answer.frame()?)
    }

    // TGTaskManager.CheckTaskFinished submits choice 0. GfxMovie_Task.OnSubmitTaskResponse
    // consumes result, task ID and TaskAward_Full. No choice props in the open PH rows.
    fn commit_task(&mut self, s: &mut ZoneSession, b: &Board, r: C2ZN_ReqCommitMis) -> Result<Vec<AppFrame>> {
        let mut answer = ZN2C_ResCommitMis {
            mis_gid: r.mis_gid,
            result: NO_MIS,
            ..Default::default()
        };
        let Some(m) = b.find(r.mis_gid) else {
            return Ok(vec![answer.frame()?]);
        };
        let t = &self.catalog.missions.tasks[&m.id];
        answer.mission.mis_id = m.id;
        answer.result = NOT_FINISH;
        if m.state != STATE_SUCC || m.progress != t.goal.count {
            return Ok(vec![answer.frame()?]);
        }
        answer.result = FAIL;
        let Some(a) = t.award(b.rank) else {
            return Ok(vec![answer.frame()?]);
        };
        if r.award_choosed_id != 0 {
            return Ok(vec![answer.frame()?]);
        }
        let award = Cost {
            gp: a.gp,
            mp: a.mp,
            tp: 0,
        };
        let old = s.state.wallet;
        let Some(new) = old.credited(award) else {
            return Ok(vec![answer.frame()?]);
        };
        let rows = credit_rows(award, new, FLOW_MISCOMMIT, b.now);
        let done_state = (t.cycle_hours != 0).then_some(STATE_OVER);
        let Some(f) = self.store.finish_mission(m, done_state, b.now, old, new, &rows)? else {
            return Ok(vec![answer.frame()?]);
        };
        s.state.wallet = new;
        answer.result = SUCC;
        answer.reward_type = REWARD_FULL;
        answer.mission = finished(b.uin, &f);
        // GfxMovie_TGBase.EUPDATEPROPERTYTYPE_MIS_COMMIT, GfxMovie_LoginLobby.OnNtfUpdatePlayerProperty
        // and GfxMovie_ConsumList.UpdateConsumList (currency, positive delta, balance, reason, time).
        // Publish order inferred from on_buy. No item props in this catalog.
        let mut out = vec![answer.frame()?];
        out.extend(self.update_frames(s, UPDATE_MIS_COMMIT, update_op::ADD, &[], award)?);
        out.extend(self.moneyflow_frames(s, &rows)?);
        if done_state.is_some() {
            let mut done = m.clone();
            done.state = STATE_OVER;
            out.push(notification(OP_MOD, b.now, &[done])?);
        }
        Ok(out)
    }

    pub fn handle_mission(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let s = c.session.as_mut().unwrap();
        let body = &req.frame.body;
        let mut out = Vec::new();
        let b = self.board(s, &mut out)?;
        let cat = &self.catalog.missions;
        match req.frame.cmd {
            C2ZN_ReqMisProgress::CMD => {
                // TGOnlineTask.OnlineRequest_GetPlayerTaskProgress(0) asks for all WIP.
                // GfxMovie_Task.OnGetPlayerTaskProgressResponse refreshes the task list.
                let r: C2ZN_ReqMisProgress = decode(body)?;
                let mis_progress: Vec<_> = b
                    .entries
                    .iter()
                    .filter(|m| m.state != STATE_OVER && (r.mis_gid == 0 || m.gid == r.mis_gid))
                    .map(progress)
                    .collect();
                let visible_mis_ids: Vec<_> = b.offers(cat).map(|t| t.id).collect();
                if r.mis_gid == 0 {
                    out.extend(b.pre_random(cat)?);
                }
                out.push(
                    ZN2C_ResMisProgress {
                        count: mis_progress.len() as i16,
                        mis_progress,
                        visible_count: visible_mis_ids.len() as i16,
                        visible_mis_ids,
                    }
                    .frame()?,
                );
            }
            // TGTaskManager.CheckAndAcceptTask sends ID for pre-random, group for random.
            C2ZN_ReqAcceptMis::CMD => {
                let r: C2ZN_ReqAcceptMis = decode(body)?;
                out.push(self.accept_task(&b, r.mis_id)?);
            }
            C2ZN_ReqAcceptRandomMis::CMD => {
                let r: C2ZN_ReqAcceptRandomMis = decode(body)?;
                let id = b.pick(cat, r.group_id).map_or(0, |t| t.id);
                out.push(self.accept_task(&b, id)?);
            }
            C2ZN_ReqUpdateMisProgress::CMD => {
                // TGTRSeqAct_EndGame.Activated is the only live sender (tutorial,0,1).
                // No such open task in PH. GfxMovie_Task.OnResponseUpdateTaskProgress
                // checks SUCC. Return only authoritative progress even for forged values.
                let r: C2ZN_ReqUpdateMisProgress = decode(body)?;
                let m = b.find(r.mis_gid);
                out.push(
                    ZN2C_ResUpdateMisProgress {
                        result: b.report_result(cat, r.mis_gid, r.target_idx, r.target_value),
                        target_idx: r.target_idx,
                        mis_progress: m.map(progress).unwrap_or(MisProgressInfo {
                            gid: r.mis_gid,
                            ..Default::default()
                        }),
                    }
                    .frame()?,
                );
            }
            C2ZN_NtfClientFinMis::CMD => {
                // TGTaskManager.OnEquipPropComplete, OnOpenGameModeVideo and
                // OnInvitePlayerToMatch send index 0 for 53/62/57, 56/59, 54.
                // None is in PH's table. A notification cannot supply proof or earn credit.
                let r: C2ZN_NtfClientFinMis = decode(body)?;
                if b.report_result(cat, r.mis_gid, r.target_idx, 1) != SUCC {
                    return Ok(out);
                }
            }
            C2ZN_ReqDropMis::CMD => {
                // GfxMovie_Task.OnAbandonTaskConfirmOK / GfxMovie_LoginLobby.OnAbandonTaskResponse.
                // IsTaskAbdicable returns false with DefaultGame.bDisableFilterAbdicable=false.
                // Only TaskStatus_Failed explicitly calls for manual abandonment (inferred).
                let r: C2ZN_ReqDropMis = decode(body)?;
                let mut a = ZN2C_ResDropMis {
                    result: NO_MIS,
                    mis_gid: r.mis_gid,
                    mis_id: 0,
                };
                if let Some(m) = b.find(r.mis_gid) {
                    a.mis_id = m.id;
                    a.result = NOT_ABANDONABLE;
                    if m.state == STATE_FAIL {
                        self.store.remove_mission(m)?;
                        a.result = SUCC;
                    }
                }
                out.push(a.frame()?);
            }
            C2ZN_ReqCommitMis::CMD => out.extend(self.commit_task(s, &b, decode(body)?)?),
            C2ZN_NtfUpdateViewState::CMD => {
                // TGOnlineTask.OnlineNotify_UpdateTaskViewState and TGOnlinePlayerTaskData
                // ETaskViewStatus. Only acknowledge viewing the caller's own new task.
                let r: C2ZN_NtfUpdateViewState = decode(body)?;
                if let Some(m) = b.find(r.mis_gid)
                    && m.id == r.mis_id
                    && m.view == VIEW_NEW
                    && m.state != STATE_OVER
                    && r.view_state == VIEW_VIEWED
                {
                    let mut viewed = m.clone();
                    viewed.view = VIEW_VIEWED;
                    self.store.update_mission(&viewed)?;
                }
            }
            C2ZN_ReqTimeoutTimer::CMD => {
                let C2ZN_ReqTimeoutTimer { mis_gid, target_idx } = decode(body)?;
                let (result, remain) = b.timer(cat, mis_gid, target_idx, GOAL_TIMEOUT);
                out.push(
                    ZN2C_ResTimeoutTimer {
                        result,
                        remain,
                        mis_gid,
                        target_idx,
                    }
                    .frame()?,
                );
            }
            C2ZN_ReqOnlineTimer::CMD => {
                let C2ZN_ReqOnlineTimer { mis_gid, target_idx } = decode(body)?;
                let (result, remain) = b.timer(cat, mis_gid, target_idx, GOAL_ONLINE_TIME);
                out.push(
                    ZN2C_ResOnlineTimer {
                        result,
                        remain,
                        mis_gid,
                        target_idx,
                    }
                    .frame()?,
                );
            }
            // GfxMovie_Survey.SubmitSurvey / OnSubmitSurveyResponse. No PH task
            // references a paper. Reject the paper before interpreting any answers.
            C2ZN_ReqQuesResult::CMD => {
                let r: C2ZN_ReqQuesResult = decode(body)?;
                out.push(
                    ZN2C_ResQuesResult {
                        result: PAPER_ID_INVALID,
                        paper_id: r.paper_id,
                        ..Default::default()
                    }
                    .frame()?,
                );
            }
            // TGTaskManager.EnterQTRoomStartMission / OnExitQTRoomEndMission.
            // QT is voice-room time, not quiz time. Its only row (45) is closed.
            C2ZN_NtfQtEnterRoom::CMD => {
                let _: C2ZN_NtfQtEnterRoom = decode(body)?;
            }
            C2ZN_NtfQtLeaveRoom::CMD => {
                let _: C2ZN_NtfQtLeaveRoom = decode(body)?;
            }
            C2ZN_ReqQtTimer::CMD => {
                let C2ZN_ReqQtTimer { mis_gid, target_idx } = decode(body)?;
                let (result, remain) = b.timer(cat, mis_gid, target_idx, GOAL_QT_TIME);
                out.push(
                    ZN2C_ResQtTimer {
                        result,
                        remain,
                        mis_gid,
                        target_idx,
                    }
                    .frame()?,
                );
            }
            other => return Err(ZoneError::Unhandled(other)),
        }
        Ok(out)
    }

    /// Trusted match settlement only. Supply the exact catalog goal (including all
    /// filters) and cumulative qualifying total for this acceptance GID. Settlement
    /// must verify mode, map, win, player, duration, clan and special conditions.
    /// Replaying an old total cannot add credit. No client route calls this.
    pub fn record_match_progress(&mut self, uin: u32, gid: u64, goal: Goal, total: i32) -> Result<bool> {
        let Some(frame) = self.apply_match_progress(uin, gid, goal, total)? else { return Ok(false) };
        if self.online.contains(&uin) {
            self.rooms.push(uin, frame);
        }
        Ok(true)
    }

    // A DS settlement stages the notification until all players have committed.
    pub(crate) fn apply_match_progress(&self, uin: u32, gid: u64, goal: Goal, total: i32) -> Result<Option<AppFrame>> {
        let now = self.now();
        let Some(mut m) = self.store.missions(uin)?.into_iter().find(|m| m.gid == gid) else {
            return Ok(None);
        };
        let Some(t) = self.catalog.missions.tasks.get(&m.id) else {
            return Ok(None);
        };
        // TGTaskTable.ETaskNodeType and PH EMisTargetType_PMTimes (21).
        if m.state != STATE_UNDERWAY
            || t.goal != goal
            || cycle(t, m.accepted) != cycle(t, now)
            || total <= m.progress
            || !match_goal(goal.kind)
        {
            return Ok(None);
        }
        m.progress = total.min(goal.count);
        if m.progress == goal.count {
            m.state = STATE_SUCC;
        }
        self.store.update_mission(&m)?;
        Ok(Some(notification(OP_MOD, now, &[m])?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_catalog::Catalog;
    use af_proto::{
        NtfMoneyFlow, NtfUpdatePlayerProperty,
        ids::{cmd, live},
        login::ReqHeartbeat,
    };
    use af_store::Store;
    const USER: u32 = 10002;

    // A minimal MSES fixture built from selected PH numeric fields, no client assets.
    // AF_PH_ROOT runs the very same handlers on the complete installed catalog.
    fn catalog() -> Catalog {
        if let Some(root) = std::env::var_os("AF_PH_ROOT") {
            return Catalog::load_dir(&std::path::PathBuf::from(root).join("TGame/Config")).unwrap();
        }
        let mut cat = Catalog::from_plaintext(crate::tests::ITEMS, crate::tests::COMMS).unwrap();
        let mut data = vec![0; 136];
        data[..4].copy_from_slice(b"MSES");
        let set = |b: &mut [u8], off: usize, v: u32| b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        set(&mut data, 4, 6);
        set(&mut data, 8, 3950);
        set(&mut data, 132, 136);
        let defs = [
            (4, 4, 2, 0, GOAL_MODE_TIMES, 1, 1500, 100),
            (5, 5, 2, 0, GOAL_MODE_TIMES, 1, 1500, 100),
            (10, 10, 10, 24, GOAL_MODE_ROUND, 10, 0, 100),
            (11, 11, 5, 24, GOAL_PLAY_TIME, 60, 0, 100),
            (27, 17, 10, 168, GOAL_PMTIMES, 10, 0, 200),
            (28, 18, 10, 24, GOAL_MODE_TIMES, 2, 0, 100),
            (37, 23, 5, 24, GOAL_ONLINE_TIME, 40, 100, 0),
            (40, 26, 1, 24, GOAL_PLAY_TIME, 30, 400, 200),
            (45, 31, 1, 24, GOAL_QT_TIME, 30, 0, 100),
            (46, 10, 10, 24, GOAL_KILL_ENEMY, 10, 0, 100),
            (48, 10, 10, 24, GOAL_SPEC_KILL, 5, 0, 100),
        ];
        set(&mut data, 12, defs.len() as u32);
        for (id, group, min, hours, kind, count, gp, mp) in defs {
            let mut b = [0; 3950];
            b[0] = id;
            set(&mut b, 2, group);
            b[42] = u8::from(matches!(id, 45 | 48));
            b[3131] = u8::from(group == 10);
            b[3132] = b[3131];
            set(&mut b, 3141, min);
            set(&mut b, 3145, if hours == 0 { 10 } else { 100 });
            b[3149..3157].fill(255);
            b[3161] = u8::from(id == 40);
            b[3164] = if id == 28 { 0 } else { 255 };
            set(&mut b, 3165, hours);
            set(&mut b, 3169, 1);
            set(&mut b, 3173, 1);
            b[3177..3179].copy_from_slice(&kind.to_le_bytes());
            set(&mut b, 3249, count);
            b[3785] = 1;
            if id == 37 {
                b[3785] = 3;
                for (off, first, last, amount) in [(3840, 21, 50, 500), (3894, 51, 100, 1000)] {
                    set(&mut b, off, first);
                    set(&mut b, off + 4, last);
                    set(&mut b, off + 8, amount);
                }
            }
            set(&mut b, 3786, min);
            set(&mut b, 3790, if id == 37 { 20 } else { 100 });
            set(&mut b, 3794, gp);
            set(&mut b, 3802, mp);
            data.extend(b);
        }
        let mut ranks = String::new();
        for (level, xp) in [0, 0, 360, 720, 1290, 2080, 3100, 4360, 5870, 7640, 9710].iter().enumerate() {
            ranks.push_str(&format!("RankDatas=(Level={level},ExpValue={xp})\n"));
        }
        assert!(Missions::parse(&data[1..], ranks.as_bytes()).is_err());
        cat.missions = Missions::parse(&data, ranks.as_bytes()).unwrap();
        cat
    }

    fn setup(xp: i32) -> (ZoneService, Client) {
        let cfg = af_config::ServerToml::parse("[game]\nverify_protocol = \"off\"\n").unwrap();
        let mut z = ZoneService::new(cfg, catalog(), Store::in_memory().unwrap());
        z.clock = || 100;
        let mut c = Client::new(USER);
        z.ensure_session(&mut c).unwrap();
        c.session.as_mut().unwrap().state.experience = xp;
        z.store.save_player(&c.session.as_ref().unwrap().state, &[], "test").unwrap();
        z.on_connect(USER);
        (z, c)
    }
    fn send(z: &mut ZoneService, c: &mut Client, m: impl Message) -> Vec<AppFrame> {
        z.handle_client(
            c,
            &ClientFrame {
                seq: 1,
                frame: m.frame().unwrap(),
            },
        )
        .unwrap()
    }
    fn one<T: Message>(out: &[AppFrame]) -> T {
        T::from_bytes(&out.iter().find(|f| f.cmd == T::CMD).unwrap().body).unwrap()
    }
    fn accept(z: &mut ZoneService, c: &mut Client, mis_id: u16) -> ZN2C_ResAcceptMis {
        one(&send(z, c, C2ZN_ReqAcceptMis { mis_id }))
    }
    fn claim(gid: u64) -> C2ZN_ReqCommitMis {
        C2ZN_ReqCommitMis {
            mis_gid: gid,
            award_choosed_id: 0,
        }
    }

    #[test]
    fn profile_publishes_mail_and_active_missions_before_hints() {
        use af_proto::{login, mail::ZN2C_NtfOfflineMsgList};

        let (mut z, mut c) = setup(2080);
        let accepted = accept(&mut z, &mut c, 37);
        assert_eq!(accepted.result, SUCC);
        z.on_disconnect(USER);
        z.on_connect(USER);
        let mut returning = Client::new(USER);
        z.ensure_session(&mut returning).unwrap();
        returning.awaiting_ff05 = true;
        let frames = send(&mut z, &mut returning, login::NtfAntibotCliVer(9060));
        let position = |cmd| frames.iter().position(|f| f.cmd == cmd).unwrap();
        assert!(position(ZN2C_NtfOfflineMsgList::CMD) < position(ZN2C_NtfMisInfo::CMD));
        assert!(position(ZN2C_NtfMisInfo::CMD) < position(login::NtfZoneHints::CMD));
        assert_eq!(one::<ZN2C_NtfMisInfo>(&frames).missions[0].gid, accepted.mission.gid);
        assert!(z.mail_ready.contains(&USER));
        z.on_disconnect(USER);
        assert!(!z.mail_ready.contains(&USER));
        assert!(!z.mission_since.contains_key(&USER));
    }

    #[test]
    fn rank_award_boundaries_and_active_target_types() {
        let cat = catalog();
        let t = &cat.missions.tasks[&37];
        for (rank, gp) in [(5, 100), (20, 100), (21, 500), (50, 500), (51, 1000), (100, 1000)] {
            assert_eq!(t.award(rank).unwrap().gp, gp);
        }
        for t in cat.missions.tasks.values() {
            assert!(matches!(
                t.goal.kind,
                GOAL_ONLINE_TIME
                    | GOAL_KILL_ENEMY
                    | GOAL_PLAY_TIME
                    | GOAL_MODE_ROUND
                    | GOAL_MODE_TIMES
                    | GOAL_SPEC_KILL
                    | GOAL_PMTIMES
            ));
            assert!(matches!(t.cycle_hours, 0 | 24 | 168));
            assert!(t.award(t.min_level).is_some());
        }
        if std::env::var_os("AF_PH_ROOT").is_some() {
            assert_eq!(cat.missions.tasks.len(), 26);
            assert_eq!(cat.missions.tasks[&47].goal.params, [4097, 0, 8, 14, 39, 5, 0, 0, 0]);
            assert_eq!(cat.missions.rank(58030), 21);
            assert_eq!(cat.missions.rank(851930), 51);
        }
    }

    #[test]
    fn fresh_player_rank_and_closed_restrictions() {
        let (mut z, mut c) = setup(0);
        let p: ZN2C_ResMisProgress = one(&send(&mut z, &mut c, C2ZN_ReqMisProgress::default()));
        assert_eq!((p.count, p.visible_count), (0, 0));
        assert_eq!(accept(&mut z, &mut c, 4).result, LEVEL_LIMIT);
        assert_eq!(accept(&mut z, &mut c, 40).result, BAR_LIMIT);
        assert_eq!(accept(&mut z, &mut c, 45).result, NO_MIS);
        c.session.as_mut().unwrap().state.experience = 360;
        let p: ZN2C_ResMisProgress = one(&send(&mut z, &mut c, C2ZN_ReqMisProgress::default()));
        assert_eq!(p.visible_mis_ids, [4, 5]);
    }

    #[test]
    fn draw_cannot_be_rerolled_or_bypassed() {
        let (mut z, mut c) = setup(9710);
        assert_eq!(accept(&mut z, &mut c, 28).result, CLAN_LIMIT);
        z.store
            .create_clan(
                &af_store::Clan {
                    captain_uin: USER,
                    name: "Tasks".into(),
                    ..Default::default()
                },
                af_proto::clan::clan_role::CAPTAIN,
            )
            .unwrap()
            .unwrap();
        assert_eq!(accept(&mut z, &mut c, 28).result, SUCC);
        let frames = send(&mut z, &mut c, C2ZN_ReqMisProgress::default());
        let p: ZN2C_NtfPreRandomMis = one(&frames);
        assert_eq!(p.count, 1);
        let id = p.pre_random_mis[0].mis_id;
        assert_eq!(p.pre_random_mis[0].group_id, 10);
        assert!(matches!(id, 10 | 46 | 47 | 49 | 50 | 51));
        assert!(one::<ZN2C_ResMisProgress>(&frames).visible_mis_ids.contains(&id));
        assert_eq!(accept(&mut z, &mut c, if id == 10 { 46 } else { 10 }).result, CANNOT_ACCEPT);
        let a: ZN2C_ResAcceptMis = one(&send(&mut z, &mut c, C2ZN_ReqAcceptRandomMis { group_id: 10 }));
        assert_eq!((a.result, a.mission.mis_id), (SUCC, id));
        assert_eq!(accept(&mut z, &mut c, id).result, ALREADY_ACCEPT);
        assert_eq!(
            one::<ZN2C_ResAcceptMis>(&send(&mut z, &mut c, C2ZN_ReqAcceptRandomMis { group_id: 12 })).result,
            NO_MIS
        );
    }

    #[test]
    fn reports_and_cross_player_gids_cannot_pay() {
        let (mut z, mut c) = setup(2080);
        let a = accept(&mut z, &mut c, 11);
        let gid = a.mission.gid;
        assert_eq!(
            (a.result, a.mission.state, a.mission.view_state),
            (SUCC, STATE_UNDERWAY, VIEW_NEW)
        );
        let forged = C2ZN_ReqUpdateMisProgress {
            mis_gid: gid,
            target_idx: 0,
            target_value: 60,
        };
        let res: ZN2C_ResUpdateMisProgress = one(&send(&mut z, &mut c, forged.clone()));
        assert_eq!((res.result, res.mis_progress.target_value[0]), (NOT_PRIVILEGE, 0));
        assert!(
            send(
                &mut z,
                &mut c,
                C2ZN_NtfClientFinMis {
                    mis_gid: gid,
                    target_idx: 0
                }
            )
            .is_empty()
        );
        let mut other = Client::new(USER + 1);
        assert_eq!(
            one::<ZN2C_ResUpdateMisProgress>(&send(&mut z, &mut other, forged)).result,
            NO_MIS
        );
        assert_eq!(one::<ZN2C_ResCommitMis>(&send(&mut z, &mut other, claim(gid))).result, NO_MIS);
        assert_eq!(one::<ZN2C_ResCommitMis>(&send(&mut z, &mut c, claim(gid))).result, NOT_FINISH);
        assert_eq!(
            one::<ZN2C_ResDropMis>(&send(&mut z, &mut c, C2ZN_ReqDropMis { mis_gid: gid })).result,
            NOT_ABANDONABLE
        );
        let view = C2ZN_NtfUpdateViewState {
            mis_gid: gid,
            mis_id: 11,
            view_state: VIEW_VIEWED,
        };
        assert!(send(&mut z, &mut other, view.clone()).is_empty());
        assert_eq!(z.store.missions(USER).unwrap()[0].view, VIEW_NEW);
        assert!(send(&mut z, &mut c, view).is_empty());
        assert_eq!(z.store.missions(USER).unwrap()[0].view, VIEW_VIEWED);
        assert_eq!(z.store.missions(USER).unwrap()[0].progress, 0);
        assert!(z.store.load_moneyflow(USER, 5).unwrap().is_empty());
    }

    #[test]
    fn trusted_match_credit_is_cumulative_and_reward_is_atomic() {
        let (mut z, mut c) = setup(2080);
        let gid = accept(&mut z, &mut c, 11).mission.gid;
        let goal = z.catalog.missions.tasks[&11].goal;
        let mut wrong = goal;
        wrong.params[0] += 1;
        assert!(!z.record_match_progress(USER, gid, wrong, 60).unwrap());
        assert!(!z.record_match_progress(USER + 1, gid, goal, 60).unwrap());
        assert!(z.record_match_progress(USER, gid, goal, 30).unwrap());
        assert!(!z.record_match_progress(USER, gid, goal, 30).unwrap());
        let p: ZN2C_ResMisProgress = one(&send(&mut z, &mut c, C2ZN_ReqMisProgress { mis_gid: gid }));
        assert_eq!((p.count, p.mis_progress[0].target_value[0]), (1, 30));
        assert!(z.record_match_progress(USER, gid, goal, 61).unwrap());
        let frames = z.rooms.take_outbox(USER);
        let ntf: ZN2C_NtfMisInfo = one(&frames[1..]);
        assert_eq!(
            (ntf.operation, ntf.missions[0].state, ntf.missions[0].target_value[0]),
            (OP_MOD, STATE_SUCC, 60)
        );
        let before = c.session.as_ref().unwrap().state.wallet;
        c.session.as_mut().unwrap().state.wallet.gp += 1;
        assert_eq!(one::<ZN2C_ResCommitMis>(&send(&mut z, &mut c, claim(gid))).result, FAIL);
        assert!(z.store.mission_finishes(USER).unwrap().is_empty());
        c.session.as_mut().unwrap().state.wallet = before;
        let mut bad = claim(gid);
        bad.award_choosed_id = 1;
        assert_eq!(one::<ZN2C_ResCommitMis>(&send(&mut z, &mut c, bad)).result, FAIL);
        let pay = send(&mut z, &mut c, claim(gid));
        assert_eq!(
            pay.iter().map(|f| f.cmd).collect::<Vec<_>>(),
            [0xd00d, cmd::NTF_UPDATEPLAYERPROPERTY, cmd::NTF_MONEYFLOW, 0xd001]
        );
        let answer: ZN2C_ResCommitMis = one(&pay);
        assert_eq!((answer.result, answer.mission.times, answer.mission.mis_id), (SUCC, 1, 11));
        let w: NtfUpdatePlayerProperty = one(&pay);
        assert_eq!(
            (w.reason, w.update_flag, w.month_point),
            (UPDATE_MIS_COMMIT, live::UPDATE_FLAG_MP, before.mp as i32 + 100)
        );
        let flow: NtfMoneyFlow = one(&pay);
        assert_eq!((flow.records[0].number, flow.records[0].reason), (100, FLOW_MISCOMMIT));
        assert_eq!(
            (flow.records[0].uin, flow.records[0].money_type, flow.records[0].current),
            (u64::from(USER), live::MONEY_MP, before.mp + 100)
        );
        assert_eq!(flow.records[0].time, TdrDateTime::from_unix_utc(100));
        assert_ne!(one::<ZN2C_ResCommitMis>(&send(&mut z, &mut c, claim(gid))).result, SUCC);
        assert_eq!(accept(&mut z, &mut c, 11).result, SAME_CYC_ACCEPT);
        assert_eq!(z.store.load_moneyflow(USER, 5).unwrap().len(), 1);
        assert_eq!(z.store.load_player(USER).unwrap().unwrap().wallet.mp, before.mp + 100);
        let profile = z.mission_profile(c.session.as_ref().unwrap()).unwrap();
        assert_eq!(one::<ZN2C_NtfMisFinishList>(&profile).missions[0], answer.mission);
        assert_eq!(one::<ZN2C_NtfMisInfo>(&profile).missions[0].state, STATE_OVER);
        z.clock = || 86400;
        let reset = send(&mut z, &mut c, ReqHeartbeat(0));
        let del: ZN2C_NtfMisInfo = one(&reset);
        assert_eq!(
            (del.operation, del.desc_type, del.missions[0].gid),
            (OP_DEL, DESC_EXPIRE, gid)
        );
        let new = accept(&mut z, &mut c, 11);
        assert_eq!(new.result, SUCC);
        assert_ne!(new.mission.gid, gid);
        assert!(!z.record_match_progress(USER, gid, goal, 60).unwrap());
        assert!(z.record_match_progress(USER, new.mission.gid, goal, 60).unwrap());
        assert_eq!(
            one::<ZN2C_ResCommitMis>(&send(&mut z, &mut c, claim(new.mission.gid)))
                .mission
                .times,
            2
        );
    }

    #[test]
    fn online_timer_counts_connected_seconds_only() {
        let (mut z, mut c) = setup(2080);
        let gid = accept(&mut z, &mut c, 37).mission.gid;
        let goal = z.catalog.missions.tasks[&37].goal;
        assert!(!z.record_match_progress(USER, gid, goal, 40).unwrap());
        let timer = C2ZN_ReqOnlineTimer {
            mis_gid: gid,
            target_idx: 0,
        };
        z.clock = || 161;
        let early: ZN2C_ResOnlineTimer = one(&send(&mut z, &mut c, timer.clone()));
        assert_eq!((early.result, early.remain), (TIMER_TOO_EARLY, 2339));
        z.clock = || 220;
        z.on_disconnect(USER);
        z.clock = || 10000;
        z.on_connect(USER);
        c.session = Some(z.open_session(USER).unwrap());
        let profile = z.mission_profile(c.session.as_ref().unwrap()).unwrap();
        let ntf: ZN2C_NtfMisInfo = one(&profile);
        assert_eq!((ntf.operation, ntf.missions[0].target_value[0]), (OP_ADD, 2));
        assert_eq!(one::<ZN2C_ResOnlineTimer>(&send(&mut z, &mut c, timer.clone())).remain, 2280);
        let wrong = C2ZN_ReqOnlineTimer {
            target_idx: 1,
            ..timer.clone()
        };
        assert_eq!(one::<ZN2C_ResOnlineTimer>(&send(&mut z, &mut c, wrong)).result, NOT_PRIVILEGE);
        z.clock = || 12280;
        let out = send(&mut z, &mut c, timer);
        assert_eq!(out[0].cmd, ZN2C_NtfMisInfo::CMD);
        assert_eq!(one::<ZN2C_ResOnlineTimer>(&out).result, SUCC);
        let gp = c.session.as_ref().unwrap().state.wallet.gp;
        let w: NtfUpdatePlayerProperty = one(&send(&mut z, &mut c, claim(gid)));
        assert_eq!((w.update_flag, w.gold_point), (live::UPDATE_FLAG_GP, gp as i32 + 100));
    }

    #[test]
    fn one_off_and_weekly_do_not_reset_daily() {
        let (mut z, mut c) = setup(9710);
        let gid = accept(&mut z, &mut c, 4).mission.gid;
        let goal = z.catalog.missions.tasks[&4].goal;
        assert!(z.record_match_progress(USER, gid, goal, 1).unwrap());
        let before = c.session.as_ref().unwrap().state.wallet;
        let paid = send(&mut z, &mut c, claim(gid));
        let update: NtfUpdatePlayerProperty = one(&paid);
        assert_eq!(
            (update.gold_point, update.month_point),
            (before.gp as i32 + 1500, before.mp as i32 + 100)
        );
        assert_eq!(one::<NtfMoneyFlow>(&paid).records.len(), 2);
        assert_eq!(one::<ZN2C_ResCommitMis>(&send(&mut z, &mut c, claim(gid))).result, NO_MIS);
        assert_eq!(accept(&mut z, &mut c, 27).result, SUCC);
        z.clock = || 86400;
        assert_eq!(accept(&mut z, &mut c, 4).result, CANNOT_ACCEPT);
        assert_eq!(accept(&mut z, &mut c, 27).result, ALREADY_ACCEPT);
        z.clock = || 604800;
        assert_eq!(accept(&mut z, &mut c, 27).result, SUCC);
    }

    #[test]
    fn inactive_survey_qt_and_timeout_never_credit_a_match() {
        let (mut z, mut c) = setup(2080);
        let gid = accept(&mut z, &mut c, 11).mission.gid;
        let survey = C2ZN_ReqQuesResult {
            mis_gid: gid,
            paper_id: 1,
            ..Default::default()
        };
        let r: ZN2C_ResQuesResult = one(&send(&mut z, &mut c, survey));
        assert_eq!((r.result, r.paper_id), (PAPER_ID_INVALID, 1));
        assert!(send(&mut z, &mut c, C2ZN_NtfQtEnterRoom::default()).is_empty());
        assert!(send(&mut z, &mut c, C2ZN_NtfQtLeaveRoom::default()).is_empty());
        let qt = C2ZN_ReqQtTimer {
            mis_gid: gid,
            target_idx: 0,
        };
        assert_eq!(one::<ZN2C_ResQtTimer>(&send(&mut z, &mut c, qt)).result, NOT_PRIVILEGE);
        let timer = C2ZN_ReqTimeoutTimer {
            mis_gid: gid,
            target_idx: 0,
        };
        assert_eq!(
            one::<ZN2C_ResTimeoutTimer>(&send(&mut z, &mut c, timer)).result,
            NOT_PRIVILEGE
        );
        assert_eq!(z.store.missions(USER).unwrap()[0].progress, 0);
    }

    #[test]
    fn synthetic_timeout_failure_allows_manual_drop() {
        let (mut z, mut c) = setup(2080);
        // No open timeout in PH. Exercise the script-defined failure state in isolation.
        z.catalog.missions.tasks.get_mut(&37).unwrap().goal.kind = GOAL_TIMEOUT;
        let gid = accept(&mut z, &mut c, 37).mission.gid;
        let timer = C2ZN_ReqTimeoutTimer {
            mis_gid: gid,
            target_idx: 0,
        };
        z.clock = || 2499;
        let r: ZN2C_ResTimeoutTimer = one(&send(&mut z, &mut c, timer.clone()));
        assert_eq!((r.result, r.remain), (TIMER_TOO_EARLY, 1));
        z.clock = || 2500;
        let out = send(&mut z, &mut c, timer);
        assert_eq!(one::<ZN2C_ResTimeoutTimer>(&out).result, SUCC);
        assert_eq!(one::<ZN2C_NtfMisInfo>(&out).missions[0].state, STATE_FAIL);
        assert_eq!(one::<ZN2C_ResCommitMis>(&send(&mut z, &mut c, claim(gid))).result, NOT_FINISH);
        let dropped: ZN2C_ResDropMis = one(&send(&mut z, &mut c, C2ZN_ReqDropMis { mis_gid: gid }));
        assert_eq!((dropped.result, dropped.mis_id, dropped.mis_gid), (SUCC, 37, gid));
        assert!(z.store.missions(USER).unwrap().is_empty());
    }
}
