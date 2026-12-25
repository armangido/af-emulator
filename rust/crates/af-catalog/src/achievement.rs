//! TGAchievementManager.AchievementBaseDatas and
//! TGAchievementAwardManager.AchievementAwardEntrys (PH Config).
use crate::{Catalog, CatalogError, ue3};
use std::collections::BTreeMap;

pub(crate) const SYSTEM: &str = "DefaultTGAchievementSystem.ini";
pub(crate) const AWARDS: &str = "DefaultTGAchievementAward.ini";

#[derive(Debug, Clone, Default)]
pub struct Achievements {
    /// Sorted by CurLevel. Single-stage entries use level zero.
    pub levels: BTreeMap<u32, Vec<Stage>>,
    pub awards: BTreeMap<u16, Award>,
}

#[derive(Debug, Clone)]
pub struct Stage {
    pub id: u32,
    pub level: u8,
    pub group: u8,
    pub parent: u8,
    pub goal: Option<u32>,
    pub score: u32,
    pub card: u32,
    pub hidden: bool,
}

#[derive(Debug, Clone)]
pub struct Award {
    pub score: u32,
    /// (ItemID, TimeLimit in hours) in GetAwardsTipsByLevel order.
    pub items: Vec<(i32, i32)>,
}

impl Achievements {
    pub fn parse(system: &[u8], awards: &[u8], catalog: &Catalog) -> Result<Self, CatalogError> {
        let mut data = Self::default();
        for (row, raw) in ue3::rows(system, b"AchievementBaseDatas").enumerate() {
            let m = ue3::fields(raw);
            let bad = |key: &str| CatalogError::Row { file: SYSTEM.into(), row, detail: format!("invalid {key}") };
            let num = |key: &str| ue3::int(&m, key).and_then(|v| u32::try_from(v).ok()).ok_or_else(|| bad(key));
            let byte = |key: &str| u8::try_from(num(key)?).map_err(|_| bad(key));
            let flag = |key: &str| ue3::boolean(&m, key).ok_or_else(|| bad(key));
            let id = num("AchiID")?;
            let level = byte("CurLevel")?;
            let group = byte("AchiType")?;
            let parent = byte("AchiPType")?;
            let goal = num("AccumulateGoal")?;
            if id == 0
                || level > 15
                || flag("bHasLevels")? != (level != 0)
                || flag("bNeedAccumulate")? != (goal != 0)
                || group == 0
                || group >= 27
                || parent >= 27
            {
                return Err(bad("achievement stage"));
            }
            let stages = data.levels.entry(id).or_default();
            // InitilizeAchievementList keeps the lowest level per ID. All
            // multi-stage PH entries are consecutive with increasing goals.
            let expected = stages.len() + usize::from(level != 0);
            if level as usize != expected
                || stages.last().is_some_and(|s| s.level == 0 || s.group != group || s.parent != parent || s.goal.unwrap_or(0) >= goal)
            {
                return Err(bad("level order or goal"));
            }
            stages.push(Stage {
                id,
                level,
                group,
                parent,
                goal: (goal != 0).then_some(goal),
                card: num("CardID")?,
                score: num("AchiScore")?,
                // Inferred from AchiClassifyArray.HidenData and FilterAchievementList.
                hidden: num("AchiSortID")? == 0,
            });
        }
        for (row, raw) in ue3::rows(awards, b"AchievementAwardEntrys").enumerate() {
            let m = ue3::fields(raw);
            let bad = |key: &str| CatalogError::Row { file: AWARDS.into(), row, detail: format!("invalid {key}") };
            let num = |key: &str| ue3::int(&m, key).ok_or_else(|| bad(key));
            let level = u16::try_from(num("AwardLevel")?).map_err(|_| bad("AwardLevel"))?;
            let score = u32::try_from(num("NeedAchiScore")?).map_err(|_| bad("NeedAchiScore"))?;
            // GetCurrentLiBagData / GetAwardEntryByLevel use a 1-based array index.
            // No money or selectable rewards in PH. Never silently grant a partial bundle.
            if level as usize != row + 1
                || level > 32
                || score == 0
                || num("ItemAwardType")? != 0
                || (m.contains_key("MoneyAwardType") && num("MoneyAwardType")? != 0)
            {
                return Err(bad("award level, score or type"));
            }
            let mut items = Vec::new();
            for slot in 1..=5 {
                let item = num(&format!("AwardItemID_{slot}"))?;
                let hours = num(&format!("AwardItemTimeLimit_{slot}"))?;
                if item == 0 && hours == 0 {
                    continue;
                }
                if item <= 0 || hours <= 0 || catalog.item(item).is_none() {
                    return Err(bad("award item or duration"));
                }
                items.push((item, hours));
            }
            if items.is_empty() {
                return Err(bad("empty award"));
            }
            data.awards.insert(level, Award { score, items });
        }
        for (file, empty) in [(SYSTEM, data.levels.is_empty()), (AWARDS, data.awards.is_empty())] {
            if empty {
                return Err(CatalogError::Format(file.into()));
            }
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYSTEM_ROW: &[u8] = b"AchievementBaseDatas=(AchiID=10002,AchiType=5,AchiPType=1,bHasLevels=TRUE,\
        CurLevel=1,bNeedAccumulate=TRUE,AccumulateGoal=100,AchiSortID=2,CardID=0,AchiScore=15)\n";
    const AWARD_ROW: &[u8] = b"AchievementAwardEntrys=(AwardLevel=1,NeedAchiScore=5000,ItemAwardType=0,\
        AwardItemID_1=100336,AwardItemTimeLimit_1=72,AwardItemID_2=100309,AwardItemTimeLimit_2=72,\
        AwardItemID_3=100294,AwardItemTimeLimit_3=72,AwardItemID_4=0,AwardItemTimeLimit_4=0,\
        AwardItemID_5=0,AwardItemTimeLimit_5=0)\n";

    #[test]
    fn validates_the_whole_bundle_and_level_sequence() {
        let catalog =
            Catalog::from_plaintext(b"RawItemDatas=(nItemID=100336)\nRawItemDatas=(nItemID=100309)\nRawItemDatas=(nItemID=100294)", b"")
                .unwrap();
        let parsed = Achievements::parse(SYSTEM_ROW, AWARD_ROW, &catalog).unwrap();
        let stage = &parsed.levels[&10002][0];
        assert_eq!((stage.group, stage.parent, stage.level, stage.goal, stage.score), (5, 1, 1, Some(100), 15));
        let award = &parsed.awards[&1];
        assert_eq!(award.score, 5000);
        assert_eq!(award.items, [(100336, 72), (100309, 72), (100294, 72)]);
        assert!(Achievements::parse(SYSTEM_ROW, AWARD_ROW, &Catalog::default()).is_err());
        assert!(Achievements::parse(&SYSTEM_ROW.repeat(2), AWARD_ROW, &catalog).is_err());
        assert!(Achievements::parse(SYSTEM_ROW, &AWARD_ROW.repeat(2), &catalog).is_err());
    }
}
