//! PH DefaultEngine.ini [UTGame.TGOnlineLogic]. Indices in this section are
//! significant, including indices into invisible rows. Never skip a bad row.
//! The two PH Data bins (missions and questions) are not room configuration.
use crate::CatalogError;
use std::collections::BTreeMap;
use std::str::FromStr;

#[derive(Clone, Debug)]
pub struct MatchRules {
    modes: Vec<Mode>,
    maps: Vec<Map>,
    difficulties: Vec<i32>,
    other_pve: Vec<i32>,
    observers: Vec<u8>,
    special: Vec<u8>,
    pk: Vec<u8>,
}

#[derive(Clone, Debug)]
struct Map {
    id: i16,
    usable: bool,
    players: Vec<u8>,
    subs: Vec<usize>,
}

#[derive(Clone, Debug)]
struct Mode {
    id: i32,
    category: (u8, u8),
    visible: bool,
    contained: u8,
    maps: Vec<usize>,
    subs: Vec<i32>,
    players: Vec<u8>,
    values: BTreeMap<i16, Vec<i16>>,
    respawns: Vec<i16>,
    controls: Controls,
}

/// GfxMovie_CreateRoom.UpdateCheckBoxDisabled inputs and the equivalent
/// GfxMovie_MultiPlayerRoom controls. These describe UI availability.
#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub friendly: bool,
    pub throwing: bool,
    pub third_view: bool,
    pub flash_smoke: bool,
    pub dynamic_balance: bool,
    pub headshots: bool,
    pub halfway: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Selection {
    pub mode: i32,
    pub sub: i32,
    pub map: i16,
    pub kind: i16,
    pub value: i16,
    pub respawn: i16,
}

const SPECIAL: i32 = 0x4000;
const PK: i32 = 0x8000;

impl MatchRules {
    fn mode(&self, id: i32) -> Option<&Mode> {
        self.modes.iter().find(|m| m.id == id)
    }

    // GfxMovie_CreateRoom.GetCurrentMatchs/GetModeIndexBySub. Visible
    // containers expose their children as ModeId, not the menu heading.
    fn menu(&self, mode: &Mode) -> Option<&Mode> {
        self.modes.iter().find(|m| {
            m.visible
                && if m.contained == 0 {
                    m.id == mode.id
                } else {
                    m.subs.iter().any(|&i| self.modes[i as usize].id == mode.id)
                }
        })
    }

    pub fn is_pve(&self, id: i32) -> bool {
        id & 0x2000 != 0 || self.other_pve.contains(&id)
    }

    // TGOnlineMultiGameRoom.bIsNoCampModeByModeID, bIsContainedMatch,
    // IsPersonalGame, bIsMechMode and bIsBioMode.
    pub fn no_camp(&self, mode: i32, sub: i32) -> bool {
        let id = if mode & (SPECIAL | PK) != 0 {
            sub
        } else {
            mode
        };
        self.is_pve(id) || matches!(id, 4100 | 2052 | 1028 | 513 | 516 | 521)
    }

    /// TGGame.CheckMatchSettings checks the parent map before substituting
    /// the rule source. Return controls for the room mode, not the rule source.
    pub fn validate(
        &self,
        s: Selection,
        fighters: u8,
        observers: u8,
        previous: Option<i32>,
    ) -> Option<Controls> {
        let mode = self.mode(s.mode)?;
        let menu = self.menu(mode)?;
        let pos = mode.maps.iter().position(|&i| self.maps[i].id == s.map)?;
        let map = &self.maps[mode.maps[pos]];
        if !map.usable {
            return None;
        }

        // GetPlayerCountsInfo, UpdateObserverPlayerCount and GetCurrentMatchs.
        let counts = match menu.contained {
            1 => &self.special,
            2 => &self.pk,
            _ if !map.players.is_empty() => &map.players,
            _ => &mode.players,
        };
        let total = fighters.checked_add(observers)?;
        if !counts.contains(&fighters)
            || total > (*counts.last()?).max(16)
            || (observers != 0 && !self.observers.contains(&observers))
        {
            return None;
        }
        if let Some(old) = previous {
            let index_count = if total > 16 { total } else { fighters };
            if self.mode(old)?.category != menu.category || !counts.contains(&index_count) {
                return None;
            }
        }

        // TGGame.CheckMatchSettingsSubMode. On contained maps the room
        // sends the child corresponding to this map, not just any child
        // (CreateRoom and OnMapChanged/GetSubModeIdOfContainMatch).
        let pve = self.is_pve(s.mode);
        let rules = if mode.contained != 0 || s.mode & PK != 0 {
            let child = &self.modes[*mode.subs.get(pos)? as usize];
            if child.id != s.sub {
                return None;
            }
            if s.mode & PK == 0 { child } else { mode }
        } else {
            if s.sub < 0 {
                return None;
            }
            if s.sub > 0 {
                let valid = if !pve {
                    mode.subs.contains(&s.sub)
                } else if !map.subs.is_empty() {
                    map.subs.iter().any(|&i| self.difficulties[i] == s.sub)
                } else {
                    mode.subs
                        .iter()
                        .any(|&i| self.difficulties[i as usize] == s.sub)
                };
                if !valid {
                    return None;
                }
            }
            mode
        };
        // TGGame skips both checks on TGPVEGame. INFERRED: identify
        // these rooms by TGGame.IsPVEGame, since no DS exists here.
        if !pve
            && (s.respawn < 0
                || s.value < 0
                || (s.respawn > 0 && !rules.respawns.contains(&s.respawn))
                || (!rules.values.is_empty() && !rules.values.get(&s.kind)?.contains(&s.value)))
        {
            return None;
        }
        Some(mode.controls)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, CatalogError> {
        Self::read(bytes).ok_or_else(|| {
            CatalogError::GameData("DefaultEngine.ini [UTGame.TGOnlineLogic]".into())
        })
    }

    fn read(bytes: &[u8]) -> Option<Self> {
        let data = String::from_utf8_lossy(bytes);
        let mut inside = false;
        let mut single = BTreeMap::new();
        let mut modes = Vec::new();
        let mut maps = Vec::new();
        for line in data.lines().map(str::trim) {
            if line.starts_with('[') {
                inside = line == "[UTGame.TGOnlineLogic]";
                continue;
            }
            if !inside || line.is_empty() || line.starts_with(';') {
                continue;
            }
            let line = line.split_once(";").map_or(line, |(row, _)| row.trim_end());
            let key = line.split('=').next()?.trim();
            match key {
                "+TGMatchTypeMappings" => modes.push(Row::parse(line)?),
                "+TGMapMappings" => maps.push(Row::parse(line)?),
                "TGRuleMappings"
                | "TGPlayerCountMappings"
                | "TGObserverCountMappings"
                | "TGRuleValueSpecial"
                | "TGRuleValuePK"
                | "TGPVESubModeTypeMappings"
                | "TGOtherPVEModeIdArrayMappings" => {
                    let prior = single.insert(key, Row::parse(line)?);
                    if prior.is_some() {
                        return None;
                    }
                }
                _ => {}
            }
        }
        let players = single.get("TGPlayerCountMappings")?.counts()?;
        let rules = single.get("TGRuleMappings")?.list::<i16>("RuleIds")?;
        let mut table = Self {
            difficulties: single
                .get("TGPVESubModeTypeMappings")?
                .list("SubModeTypeValues")?,
            other_pve: single
                .get("TGOtherPVEModeIdArrayMappings")?
                .list("ModeIdArray")?,
            observers: single.get("TGObserverCountMappings")?.counts()?,
            special: single.get("TGRuleValueSpecial")?.players(&players)?,
            pk: single.get("TGRuleValuePK")?.players(&players)?,
            maps: vec![],
            modes: vec![],
        };
        if maps.is_empty() || modes.is_empty() || table.difficulties.is_empty() {
            return None;
        }
        for row in maps {
            let id = row.number::<i16>("MapId")?;
            if row.number::<usize>("MapIndex")? != table.maps.len()
                || id <= 0
                || table.maps.iter().any(|m| m.id == id)
            {
                return None;
            }
            let subs = if row.0.contains_key("SubModes") {
                row.list("SubModes")?
            } else {
                vec![]
            };
            if subs.iter().any(|&i| i >= table.difficulties.len()) {
                return None;
            }
            table.maps.push(Map {
                id,
                usable: row.boolean("bUsable")?,
                subs,
                players: if row.0.contains_key("PlayerCounts") {
                    row.players(&players)?
                } else {
                    vec![]
                },
            });
        }
        let n = modes.len();
        for row in modes {
            let id = row.number::<i32>("MatchTypeId")?;
            if row.number::<usize>("MatchTypeIndex")? != table.modes.len()
                || id <= 0
                || table.mode(id).is_some()
            {
                return None;
            }
            let contained = row.number::<u8>("ContainedType")?;
            let maps = row.list::<usize>("Maps")?;
            let subs = row.list::<i32>("SubModes")?;
            let visible = row.boolean("bVisible")?;
            if maps.iter().any(|&i| i >= table.maps.len()) || contained > 4 {
                return None;
            }
            if contained != 0 || id & PK != 0 {
                if subs.iter().any(|&i| i as usize >= n) || (!visible && subs.len() != maps.len()) {
                    return None;
                }
            } else if table.is_pve(id)
                && subs.iter().any(|&i| i as usize >= table.difficulties.len())
            {
                return None;
            }
            let respawns = row.list::<i16>("RespawnTimes")?;
            if respawns.iter().any(|&i| i < 0) {
                return None;
            }
            table.modes.push(Mode {
                id,
                category: (row.number("WorldType")?, row.number("ModeType")?),
                visible,
                contained,
                maps,
                subs,
                players: row.players(&players)?,
                values: row.rules(&rules)?,
                respawns,
                controls: Controls {
                    friendly: !row.boolean("bDisableFriendlyDamage")?,
                    throwing: !row.boolean("bDisableThrowWeapon")?,
                    third_view: !row.boolean("bDisableThirdView")?,
                    flash_smoke: !row.boolean("bDisableFlashAndSmoke")?,
                    dynamic_balance: !row.boolean("bDisableDynamicBalance")?,
                    headshots: !row.boolean("bDisableShotHead")?,
                    halfway: !row.boolean("bDisableJoinHalf")?,
                },
            });
        }
        // TGOnlineLogic.FilterUnusuableMaps removes matching sub-mode
        // entries only for type 1. PK's remaining indices are unchanged.
        for mode in &mut table.modes {
            for pos in (0..mode.maps.len()).rev() {
                if !table.maps[mode.maps[pos]].usable {
                    if mode.contained == 1 && mode.maps.len() == mode.subs.len() {
                        mode.subs.remove(pos);
                    }
                    mode.maps.remove(pos);
                }
            }
        }
        Some(table)
    }
}

// Unlike the best-effort item reader, reject duplicate fields, malformed
// tuples and bad list elements (dropping one would shift later references).
struct Row<'a>(BTreeMap<&'a str, &'a str>);
impl<'a> Row<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let inner = line
            .split_once('=')?
            .1
            .trim()
            .strip_prefix('(')?
            .strip_suffix(')')?;
        let mut fields = BTreeMap::new();
        let (mut quoted, mut depth, mut from) = (false, 0usize, 0);
        for (i, b) in inner.bytes().chain(std::iter::once(b',')).enumerate() {
            match b {
                b'"' => quoted = !quoted,
                b'(' if !quoted => depth += 1,
                b')' if !quoted => depth = depth.checked_sub(1)?,
                b',' if !quoted && depth == 0 => {
                    let (key, v) = inner[from..i].split_once('=')?;
                    if key.trim().is_empty()
                        || v.trim().is_empty()
                        || fields.insert(key.trim(), v.trim()).is_some()
                    {
                        return None;
                    }
                    from = i + 1;
                }
                _ => {}
            }
        }
        (from == inner.len() + 1).then_some(Self(fields))
    }
    fn number<T: FromStr>(&self, key: &str) -> Option<T> {
        self.0.get(key)?.parse().ok()
    }
    fn boolean(&self, key: &str) -> Option<bool> {
        self.0.get(key)?.to_ascii_lowercase().parse().ok()
    }
    fn list<T: FromStr>(&self, key: &str) -> Option<Vec<T>> {
        let s = self
            .0
            .get(key)?
            .strip_prefix('(')?
            .strip_suffix(')')?
            .trim();
        if s.is_empty() {
            return Some(vec![]);
        }
        s.split(',').map(|v| v.trim().parse().ok()).collect()
    }
    fn counts(&self) -> Option<Vec<u8>> {
        let counts = self.list::<u8>("CountValues")?;
        (*counts.first()? > 0 && *counts.last()? <= 32 && counts.windows(2).all(|w| w[0] < w[1]))
            .then_some(counts)
    }
    fn players(&self, counts: &[u8]) -> Option<Vec<u8>> {
        let ids = self.list::<usize>("PlayerCounts")?;
        if self.number::<usize>("DefaultPlayerCountIndex")? >= ids.len()
            || !ids.windows(2).all(|w| w[0] < w[1])
        {
            return None;
        }
        ids.into_iter().map(|i| counts.get(i).copied()).collect()
    }
    fn rules(&self, ids: &[i16]) -> Option<BTreeMap<i16, Vec<i16>>> {
        // TGOnlineMultiGameRoom.EMATCHRULETYPE and GenerateRuleValues.
        let mut values = BTreeMap::new();
        let lists = [
            self.list::<i16>("TimeRuleValues")?,
            self.list("RoundRuleValues")?,
            self.list("KillRuleValues")?,
        ];
        let keys = self.list::<usize>("Rules")?;
        let defaults = self.list::<usize>("DefaultRuleIndexs")?;
        if keys.len() != defaults.len() {
            return None;
        }
        for (index, default) in keys.into_iter().zip(defaults) {
            let id = *ids.get(index)?;
            let options = lists.get((id as usize).checked_sub(1)?)?;
            if default >= options.len()
                || options.iter().any(|&v| v < 0)
                || values.insert(id, options.clone()).is_some()
            {
                return None;
            }
        }
        Some(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn installed() -> Option<Vec<u8>> {
        let dir = std::env::var_os("AF_PH_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/mnt/media/AssaultFirePH/TGame/Config"));
        if !dir.is_dir() {
            return None;
        }
        Some(
            crate::decrypt(
                &std::fs::read(dir.join("DefaultEngine.ini")).unwrap(),
                "DefaultEngine.ini",
            )
            .unwrap(),
        )
    }

    #[test]
    fn strict_fields_and_indices() {
        for bad in [
            "M=(a=(1,2)",
            "M=(a=1,a=2)",
            "M=(a=2,,b=3)",
            "M=(a=2)tail",
            "M=(a=\")",
        ] {
            assert!(Row::parse(bad).is_none());
        }
        for bad in [
            "M=(a=(1,wrong,2))",
            "M=(a=(1,,3))",
            "M=(a=(256))",
            "M=(a=2)",
        ] {
            assert!(Row::parse(bad).unwrap().list::<u8>("a").is_none());
        }
        let Some(bytes) = installed() else { return };
        let data = String::from_utf8_lossy(&bytes);
        for (field, bad) in [
            ("MapIndex = 1,", "MapIndex = 2,"),
            ("bUsable=true", "bUsable=yes"),
            ("Maps=(78,", "Maps=(900,"),
            ("Rules=(2,1)", "Rules=(2,6)"),
            ("PlayerCounts=(0,1,", "PlayerCounts=(0,99,"),
            ("SubModes=(2,2,1,", "SubModes=(2,999,1,"),
            ("RoundRuleValues =(5,7", "RoundRuleValues =(5,x"),
            ("TGObserverCountMappings", "Ignored"),
            ("RuleIds=(2,1,3,4)", "RuleIds=(2,1,0,4)"),
        ] {
            assert!(
                MatchRules::parse(data.replacen(field, bad, 1).as_bytes()).is_err(),
                "{field}"
            );
        }
    }

    fn pick(mode: i32, map: i16, sub: i32, kind: i16, value: i16, respawn: i16) -> Selection {
        Selection {
            mode,
            map,
            sub,
            kind,
            value,
            respawn,
        }
    }

    #[test]
    fn ph_maps_rules_and_substitutions() {
        let Some(bytes) = installed() else { return };
        let rules = MatchRules::parse(&bytes).unwrap();
        assert_eq!(
            (
                rules.modes.len(),
                rules.maps.len(),
                rules.maps.iter().filter(|m| m.usable).count()
            ),
            (31, 83, 39)
        );
        let valid = |s| rules.validate(s, 8, 0, None).is_some();
        for n in [5, 7, 9, 11, 13] {
            assert!(valid(pick(4097, 2, 0, 2, n, 0)));
        }
        for n in [5, 8, 10, 12] {
            assert!(valid(pick(4098, 3, 0, 1, n, 3)));
        }
        for n in [40, 60, 80, 100, 150, 200] {
            assert!(valid(pick(4098, 14, 0, 3, n, 10)));
        }
        for n in [0, 3, 5, 10] {
            assert!(valid(pick(4100, 17, 8192, 3, 10, n)));
        }
        assert!(valid(pick(4102, 18, 0, 0, 0, 5)));
        for bad in [
            pick(0, 2, 0, 2, 5, 0),
            pick(4097, 84, 0, 2, 5, 0),
            pick(4097, 3, 0, 2, 5, 0),
            pick(4097, 2, 0, 2, 5, 3),
            pick(4097, 2, 0, 1, 5, 0),
            pick(4097, 2, 0, 2, 6, 0),
            pick(4098, 3, 0, 3, 10, 0),
            pick(4098, 3, 0, 1, 5, -1),
            pick(4100, 17, 8201, 3, 10, 0),
            pick(4100, 17, 8192, 3, 40, 0),
            pick(4102, 18, 0, 0, -1, 0),
            pick(4102, 18, 0, 0, 0, 7),
            pick(20480, 5, 4099, 2, 7, 0),
            pick(20481, 5, 4098, 3, 40, 0),
            pick(20481, 5, 4099, 3, 40, 0),
        ] {
            assert!(!valid(bad), "{bad:?}");
        }
        // Original entries 0 and 1 are filtered. Map 5 uses 4099,
        // map 40 uses personal rules and 24 uses team rules.
        assert!(valid(pick(20481, 5, 4099, 2, 7, 0)));
        assert!(valid(pick(20481, 40, 4100, 3, 30, 5)));
        assert!(valid(pick(20481, 24, 4098, 3, 200, 3)));
        assert!(valid(pick(514, 54, 0, 3, 40, 5)));
        assert!(!valid(pick(522, 54, 514, 3, 40, 5)));
        assert!(valid(pick(515, 34, 0, 1, 30, 0)));
        assert!(!valid(pick(518, 34, 0, 0, 0, 0)));
    }

    #[test]
    fn ph_capacity_categories_pk_and_pve() {
        let Some(bytes) = installed() else { return };
        let rules = MatchRules::parse(&bytes).unwrap();
        let team = pick(4098, 3, 0, 3, 40, 0);
        for (f, o, ok) in [
            (0, 0, false),
            (1, 2, false),
            (2, 14, true),
            (8, 1, false),
            (8, 16, false),
            (16, 8, true),
            (18, 8, false),
            (24, 0, true),
            (26, 0, false),
        ] {
            assert_eq!(rules.validate(team, f, o, None).is_some(), ok);
        }
        assert!(rules.validate(team, 8, 2, Some(4100)).is_some());
        assert!(rules.validate(team, 8, 2, Some(513)).is_none());
        assert!(rules.validate(team, 8, 2, Some(257)).is_none());
        assert!(
            rules
                .validate(pick(4097, 2, 0, 2, 9, 0), 16, 2, Some(4098))
                .is_none()
        );
        for (s, f, ok) in [
            (pick(36865, 93, 4098, 3, 10, 0), 2, true),
            (pick(36865, 93, 4098, 3, 100, 0), 2, false),
            (pick(36865, 28, 4098, 1, 3, 0), 4, false),
            (pick(36865, 28, 4098, 1, 3, 3), 2, false),
            (pick(8194, 16, 4097, 0, 0, 0), 6, true),
            (pick(8193, 47, 4098, 0, 0, 0), 6, false),
            (pick(8193, 7, 4099, 0, 0, 0), 4, true),
            (pick(8193, 7, 4100, 0, 0, 0), 4, false),
            (pick(8193, 7, 4097, 1, 100, 8), 4, true),
            (pick(8193, 7, 1, 0, 0, 0), 4, false),
        ] {
            assert_eq!(rules.validate(s, f, 0, None).is_some(), ok, "{s:?}");
        }
        for id in [4100, 513, 516, 521, 8193, 259] {
            assert!(rules.no_camp(id, 0));
        }
        assert!(rules.no_camp(20481, 4100));
        assert!(!rules.no_camp(20481, 4098));
        assert!(!rules.no_camp(4097, 0));
    }
}
