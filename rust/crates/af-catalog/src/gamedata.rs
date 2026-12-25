//! Additional PH reference data. Missing files leave their tables empty.
//! A malformed table never contributes partial rows. Only the verified
//! ExpansionTeamPanel quote below is sufficient to authorize a purchase.
//! NOT DERIVED: server selection, eligibility, accrual and grant rules.
mod localized;
mod rewards;
#[cfg(test)]
mod tests;

use crate::{CatalogError, Currency};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub use localized::{Contribution, FriendCards, GiftPack, Prayer};
pub use rewards::{Activity, Chest, CryptPrize, LotteryPrize, RankAwards};

#[derive(Debug, Default, Clone)]
pub struct GameData {
    pub activity: Option<Activity>,
    pub ranks: Option<RankAwards>,
    pub chests: Vec<Chest>,
    pub lottery: Vec<LotteryPrize>,
    pub crypt_box: Vec<CryptPrize>,
    pub gifts: Vec<GiftPack>,
    pub friend_cards: Option<FriendCards>,
    pub prayers: Vec<Prayer>,
    pub contribution: Option<Contribution>,
    pub team: Option<Team>,
    expansion_tp: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Team {
    pub max_members: u16,
    pub merge_gp_per_qb: u32,
    pub rename_tp: u32,
    pub reputation: Vec<u32>,
    pub badges: Vec<Badges>,
    pub warehouses: Vec<Warehouse>,
}

#[derive(Debug, Clone)]
pub struct Badges {
    pub backgrounds: u8,
    pub frames: u8,
    pub icons: u8,
}

#[derive(Debug, Clone)]
pub struct Warehouse {
    pub level: u8,
    pub capacity: u16,
    pub shop: bool,
}

impl GameData {
    pub(crate) fn load(
        dir: &Path,
        lottery: Option<&[u8]>,
        common: Option<&[u8]>,
        read: impl Fn(&str) -> Result<Option<Vec<u8>>, CatalogError>,
    ) -> Result<Self, CatalogError> {
        let mut data = Self {
            lottery: parse("DefaultLotteryLibrary.ini", lottery, rewards::lottery)?
                .unwrap_or_default(),
            chests: parse("DefaultCommonDataLibrary.ini", common, rewards::chests)?
                .unwrap_or_default(),
            ..Self::default()
        };
        let name = "DefaultRankList.ini";
        data.ranks = parse(name, read(name)?.as_deref(), rewards::ranks)?;
        let name = "DefaultTGUserSettings.ini";
        data.activity = parse(name, read(name)?.as_deref(), rewards::activity)?;
        let name = "DefaultPVECryptWeaponBox.ini";
        data.crypt_box =
            parse(name, read(name)?.as_deref(), rewards::crypt_box)?.unwrap_or_default();
        let name = "DefaultTeamPostRight.ini";
        data.team = parse(name, read(name)?.as_deref(), team)?;

        // Help is optional and may vary by translation. Reject an unrecognized
        // string as a whole without making unrelated server functions depend on it.
        if let Some(bytes) = read("../Localization/INT/TGTeamSystem.int")? {
            data.prayers = localized::prayers(&bytes).unwrap_or_default();
            data.contribution = localized::contribution(&bytes);
        }
        if let Some(bytes) = read("../Localization/INT/TGItemLibrary.int")? {
            data.gifts = localized::gifts(&bytes).unwrap_or_default();
        }
        if let Some(bytes) = read("../Localization/INT/TGASAndFlash.int")?
            && let Some((cards, ap)) = localized::flash(&bytes)
        {
            data.friend_cards = cards;
            if ap {
                data.expansion_tp = expansion_price(dir);
            }
        }
        Ok(data)
    }

    /// TGOnlineLocalPlayerData.OnGetChestType uses the last threshold
    /// reached, including equality. This lookup cannot authorize a draw.
    pub fn chest_for_score(&self, score: u32) -> Option<&Chest> {
        self.chests.iter().rev().find(|chest| score >= chest.score)
    }

    /// GfxMovie_TeamRoom.ReqExtendTeam takes the absolute total. Both
    /// ExpansionTeamPanel input paths price just the added slots.
    pub fn expansion_cost(&self, old: u16, new: u16) -> Option<u32> {
        if new <= old || new > self.team.as_ref()?.max_members {
            return None;
        }
        self.expansion_tp?.checked_mul(u32::from(new - old))
    }
}

fn parse<T>(
    name: &str,
    bytes: Option<&[u8]>,
    parser: fn(&[u8]) -> Option<T>,
) -> Result<Option<T>, CatalogError> {
    bytes
        .map(|data| parser(data).ok_or_else(|| CatalogError::GameData(name.into())))
        .transpose()
}

// PH CookedPC/UI/TGUI_Movies.upk, SwfMovie TeamRoom. The GFX stream is
// byte-identical in the installed and decoded packages. Pin the whole movie
// before using offsets, including the formula and the button permission test.
fn expansion_price(dir: &Path) -> Option<u32> {
    let mut file = std::fs::File::open(dir.join("../CookedPC/UI/TGUI_Movies.upk")).ok()?;
    file.seek(SeekFrom::Start(37_580_027)).ok()?;
    let mut movie = vec![0; 474_265];
    file.read_exact(&mut movie).ok()?;
    parse_movie(&movie)
}

fn parse_movie(movie: &[u8]) -> Option<u32> {
    const TEAM_ROOM: [u8; 32] = [
        0xdc, 0x0, 0x68, 0x6e, 0xd4, 0x60, 0x2b, 0xb1, 0x56, 0xdc, 0x2e, 0x49, 0xf7, 0xa9, 0xbd,
        0x2d, 0xee, 0xaa, 0x44, 0x9b, 0x44, 0x3b, 0xc8, 0xad, 0xd1, 0xc0, 0x9, 0x3, 0x21, 0x70,
        0xd4, 0x32,
    ];
    if Sha256::digest(movie).as_slice() != TEAM_ROOM {
        return None;
    }
    // AVM1 constant pool at 371520. Three Push(register 2, constant8,
    // integer) / SetMember pairs. Price at 373382 and 373932 is
    // ExpansionNum * UnitPrice / PerExtensionNum. Confirm at 373535
    // calls TeamRoom:ReqExtendTeam(ExpansionNum + MaxMembers).
    let mut ops = movie.get(374155..374194)?.as_chunks::<13>().0.iter();
    let mut member = |index| {
        let op = ops.next()?;
        if op[..8] != [0x96, 9, 0, 4, 2, 8, index, 7] || op[12] != 0x4f {
            return None;
        }
        Some(u32::from_le_bytes(op[8..12].try_into().ok()?))
    };
    let price = member(52)?; // UnitPrice
    (member(43)? == 1 && member(46)? == 1 && price > 0).then_some(price)
}

// These are flat PH structs with a known field order. The general UE3
// reader tolerates partial rows and repeated keys, unsuitable for prices.
// GBK text stays opaque. Quoted names can contain parentheses and commas.
struct Row<'a>(&'a [u8]);
impl<'a> Row<'a> {
    fn field(&mut self, name: &str, quoted: bool) -> Option<&'a [u8]> {
        let v = self
            .0
            .strip_prefix(name.as_bytes())?
            .trim_ascii_start()
            .strip_prefix(b"=")?
            .trim_ascii_start();
        let (value, tail) = if quoted {
            let s = v.strip_prefix(b"\"")?;
            let end = s.iter().position(|&b| b == b'"')?;
            (&s[..end], s[end + 1..].trim_ascii_start())
        } else {
            let end = v.iter().position(|&b| b == b',').unwrap_or(v.len());
            (v[..end].trim_ascii_end(), &v[end..])
        };
        self.0 = if tail.is_empty() {
            tail
        } else {
            let rest = tail.strip_prefix(b",")?.trim_ascii_start();
            if rest.is_empty() {
                return None;
            }
            rest
        };
        Some(value)
    }
    fn take(&mut self, name: &str) -> Option<&'a str> {
        std::str::from_utf8(self.field(name, false)?).ok()
    }
    fn text(&mut self, name: &str) -> Option<&'a [u8]> {
        self.field(name, true)
    }
    fn quoted(&mut self, name: &str) -> Option<&'a str> {
        std::str::from_utf8(self.text(name)?).ok()
    }
    fn number<T: std::str::FromStr>(&mut self, name: &str) -> Option<T> {
        self.take(name)?.parse().ok()
    }
}

fn values<'a>(bytes: &'a [u8], section: &str, key: &str) -> Option<Vec<&'a [u8]>> {
    let mut out = Vec::new();
    let (mut active, mut seen) = (false, false);
    for line in bytes.split(|&b| b == b'\n').map(<[u8]>::trim_ascii) {
        if line.starts_with(b"[") {
            active = line == section.as_bytes();
            if active && seen {
                return None;
            }
            seen |= active;
        } else if active && let Some(rest) = line.strip_prefix(key.as_bytes()) {
            out.push(rest.trim_ascii_start().strip_prefix(b"=")?.trim_ascii());
        }
    }
    Some(out)
}

fn table<T>(
    bytes: &[u8],
    section: &str,
    key: &str,
    count: usize,
    mut parse: impl FnMut(usize, &mut Row) -> Option<T>,
) -> Option<Vec<T>> {
    let rows = values(bytes, section, key)?;
    if rows.len() != count {
        return None;
    }
    rows.into_iter()
        .enumerate()
        .map(|(i, raw)| {
            let raw = raw.strip_suffix(b";").unwrap_or(raw);
            let mut row = Row(raw.strip_prefix(b"(")?.strip_suffix(b")")?.trim_ascii());
            let item = parse(i, &mut row)?;
            row.0.is_empty().then_some(item)
        })
        .collect()
}

// DefaultTeamPostRight.ini, TGOnlineTeamData. OnGetTeamLevelName and
// OnGetTeamReputationName index separate zero-based arrays. Only personal
// reputation has ScoreValue. No clan progression or CostQB formula here.
fn team(bytes: &[u8]) -> Option<Team> {
    let section = "[UTGame.TGOnlineTeamData]";
    let max = values(bytes, section, "MaxTeamMemberScaleNum")?;
    let [max] = max.as_slice() else { return None };
    let max_members = std::str::from_utf8(max).ok()?.parse().ok()?;
    if max_members != 1000 {
        return None;
    } // GfxMovie_TeamRoom.MAX_CLAN_SCALE_NUM
    let (rename_tp, merge_gp_per_qb) = table(bytes, section, "TeamCostRateMapping", 1, |_, r| {
        Some((
            r.number("TeamNameCostRate")?,
            r.number("MergeTeamCostRate")?,
        ))
    })?
    .pop()?;
    let reputation = table(bytes, section, "TGReputationMappings", 7, |_, r| {
        r.text("ReputationName")?;
        r.number("ScoreValue")
    })?;
    let badges = table(bytes, section, "TGTeamLevelMappings", 5, |i, r| {
        r.text("TeamLevelName")?;
        if r.number::<usize>("TeamLevel")? != i {
            return None;
        }
        Some(Badges {
            backgrounds: r.number("BackNum")?,
            frames: r.number("FrameNum")?,
            icons: r.number("IconNum")?,
        })
    })?;
    let warehouses = table(bytes, section, "TGWareHouseMappings", 6, |i, r| {
        r.text("WareHouseName")?;
        let w = Warehouse {
            level: r.number("UnLockLevel")?,
            capacity: r.number("CapacityNum")?,
            shop: r.number("bTeamShop")?,
        };
        (w.shop == (i == 0) && w.capacity > 0 && usize::from(w.level) < badges.len()).then_some(w)
    })?;
    if rename_tp == 0
        || merge_gp_per_qb == 0
        || reputation[0] != 0
        || reputation.windows(2).any(|w| w[1] <= w[0])
        || warehouses.windows(2).any(|w| w[1].level < w[0].level)
    {
        return None;
    }
    Some(Team {
        max_members,
        merge_gp_per_qb,
        rename_tp,
        reputation,
        badges,
        warehouses,
    })
}
