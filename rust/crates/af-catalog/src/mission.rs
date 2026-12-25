//! PH Data/S_ResourceMission.bin, loaded by TGOnlineTask.Init / TGTaskManager.LoadTaskFile.
//! MSES v6 stores little-endian MissionResource rows with inline, fixed-capacity strings
//! and arrays (resource_mission_desc.tdr). These are file offsets, not TDR wire offsets.
//! See TGTaskTable.BasicInfo, TaskNodeInfo and TGPlayerScoreData.RankDatas.

use crate::{CatalogError, ue3};
use std::collections::BTreeMap;

#[derive(Debug, Default, Clone)]
pub struct Missions {
    pub tasks: BTreeMap<u16, Task>,
    levels: Vec<i32>,
}

#[derive(Debug, Clone)]
pub struct Task {
    pub id: u16,
    pub group: u32,
    pub random: bool,
    pub pre_random: bool,
    pub min_level: u32,
    pub max_level: u32,
    pub clan: bool,
    /// BasicInfo.ClanPrestige is separate from the player wallet.
    pub clan_prestige: u32,
    pub bar: u8,
    pub cycle_hours: u32,
    pub goal: Goal,
    pub awards: Vec<Award>,
}

/// All open PH rows have exactly one target. Keep all nine conditions for settlement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goal {
    pub kind: u16,
    pub params: [i32; 9],
    pub count: i32,
}

#[derive(Debug, Clone)]
pub struct Award {
    pub first: i32,
    pub last: i32,
    pub gp: u32,
    pub mp: u32,
}

impl Task {
    // TGTaskManager.GetPlayerTaskAwardIndexByRank, TGOnlineTask.CheckTaskMessage.
    pub fn award(&self, rank: u32) -> Option<&Award> {
        self.awards
            .iter()
            .find(|a| a.first <= rank as i32 && (a.last == -1 || rank as i32 <= a.last))
    }
}

const HEADER: usize = 136;
const ROW: usize = 3950;
const FILE: &str = "S_ResourceMission.bin";

// Callers check the header and exact stride before any fixed-offset reads.
fn word(b: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(b[offset..offset + 4].try_into().unwrap())
}

impl Missions {
    /// TGTaskManager.GetPlayerRank calls native RankLevel(experience). Inferred inclusive
    /// lower bounds from TGPlayerScoreData.RankInfo.ExpValue, ignoring the level-0 sentinel.
    pub fn rank(&self, experience: i32) -> u32 {
        self.levels.partition_point(|&exp| exp <= experience).max(1) as u32
    }

    pub fn parse(data: &[u8], ranks: &[u8]) -> Result<Self, CatalogError> {
        let invalid = |row, detail: &str| CatalogError::Row {
            file: FILE.into(),
            row,
            detail: detail.into(),
        };
        if data.len() < HEADER
            || &data[..4] != b"MSES"
            || word(data, 4) != 6
            || word(data, 8) as usize != ROW
            || word(data, 132) as usize != HEADER
            || data.len() as u64 != HEADER as u64 + u64::from(word(data, 12)) * ROW as u64
            || word(data, 12) > 240
        {
            return Err(invalid(0, "bad MSES v6 header or size"));
        }
        let mut levels = Vec::new();
        for (i, row) in ue3::rows(ranks, b"RankDatas").enumerate() {
            let m = ue3::fields(row);
            let exp = ue3::int(&m, "ExpValue").unwrap_or(-1);
            if ue3::int(&m, "Level") != Some(i as i32) || exp < 0 || levels.last().is_some_and(|&v| exp <= v) {
                return Err(CatalogError::Format("DefaultRankData.ini RankDatas".into()));
            }
            if i > 0 {
                levels.push(exp);
            }
        }
        if levels.first() != Some(&0) {
            return Err(CatalogError::Format("DefaultRankData.ini RankDatas".into()));
        }
        let mut tasks = BTreeMap::new();
        for (i, b) in data[HEADER..].as_chunks::<ROW>().0.iter().enumerate() {
            // TGTaskManager.GetTaskListAllForUI skips Close before grouping or selection.
            if b[42] != 0 {
                continue;
            }
            let id = u16::from_le_bytes([b[0], b[1]]);
            // Fail closed on unsupported pre/post, time, cost, VIP, UIN, team-level,
            // multi-node, CheckStatus or CheckFail rules. No such open row in PH.
            if id == 0
                || word(b, 2) == 0
                || word(b, 3133) != 0
                || word(b, 3137) != 0
                || word(b, 3149) != u32::MAX
                || word(b, 3153) != u32::MAX
                || word(b, 3157) != 0
                || b[3162] != 0
                || b[3163] != 0
                || !matches!(b[3164] as i8, -1 | 0)
                || !matches!(word(b, 3169), 1 | 2)
                || word(b, 3173) != 1
                || word(b, 3209) != 0
                || b[3948..] != [0, 0]
                || !(1..=3).contains(&b[3785])
            {
                return Err(invalid(i + 1, "unsupported open task restrictions or node layout"));
            }
            // TargetDesc[8] starts at 3177, stride 76. Count is the goal, not Param1.
            let goal = Goal {
                kind: u16::from_le_bytes([b[3177], b[3178]]),
                params: std::array::from_fn(|j| word(b, 3213 + 4 * j) as i32),
                count: word(b, 3249) as i32,
            };
            if goal.count <= 0 || goal.kind == 0 {
                return Err(invalid(i + 1, "invalid goal"));
            }
            let mut awards = Vec::new();
            for a in b[3786..3948].as_chunks::<54>().0.iter().take(b[3785] as usize) {
                // MisAwardGroupDesc. No open PH task grants XP, TP or AwardProp.
                if word(a, 12) != 0 || word(a, 20) != 0 || word(a, 24) != 0 {
                    return Err(invalid(i + 1, "unsupported award type"));
                }
                awards.push(Award {
                    first: word(a, 0) as i32,
                    last: word(a, 4) as i32,
                    gp: word(a, 8),
                    mp: word(a, 16),
                });
            }
            let task = Task {
                id,
                group: word(b, 2),
                clan_prestige: word(b, 2103),
                random: b[3131] != 0,
                pre_random: b[3132] != 0,
                min_level: word(b, 3141),
                max_level: word(b, 3145),
                clan: b[3164] == 0,
                bar: b[3161],
                cycle_hours: word(b, 3165),
                goal,
                awards,
            };
            if tasks.insert(id, task).is_some() {
                return Err(invalid(i + 1, "duplicate task"));
            }
        }
        Ok(Self { tasks, levels })
    }
}
