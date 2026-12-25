use super::{Currency, Row, table, values};

#[derive(Debug, Clone)]
pub struct RankAwards {
    /// TGRankListManager.GetCurrentListData uses zero-based display order.
    pub mp: Vec<u32>,
    /// (Type, bHasAward) for PType 106, Date 1. GetPlayerListAwardInfo
    /// checks the flag independently of the displayed MP column.
    pub daily: Vec<(u8, bool)>,
}

pub(super) fn ranks(bytes: &[u8]) -> Option<RankAwards> {
    let section = "[UTGame.TGRankListManager]";
    let boards = table(bytes, section, "RankListTypeArray", 30, |_, r| {
        let kind = r.number::<u8>("Type")?;
        let parent = r.number::<u8>("PType")?;
        let date = r.number::<i8>("Date")?;
        r.take("UpdateType")?;
        r.number::<bool>("bShowPlayerInfo")?;
        let enabled = r.number::<bool>("bHasAward")?;
        for name in ["MyDataDesc", "ItemName", "Titles", "TipString"] {
            r.text(name)?;
        }
        if parent != 0 {
            r.number::<u8>("NumOfTitles")?;
        }
        Some((kind, parent, date, enabled))
    })?;
    let daily = boards
        .into_iter()
        .filter_map(|(kind, parent, date, enabled)| {
            (parent == 106 && date == 1).then_some((kind, enabled))
        })
        .collect::<Vec<_>>();
    if !matches!(daily.as_slice(), [(20, _), (22, _)]) {
        return None;
    }
    let mp = table(bytes, section, "RankListAwardArray", 100, |_, r| {
        let amount = r.quoted("Value")?.parse().ok()?;
        (amount > 0 && r.take("Type")? == "RLAT_MP").then_some(amount)
    })?;
    Some(RankAwards { mp, daily })
}

#[derive(Debug, Clone)]
pub struct Chest {
    pub kind: u8,
    pub score: u32,
    pub cost: u32,
    pub currency: Currency,
}

// TGOnlineLocalPlayerData.OnGetChestType and the CostMoney lookup.
// NOT DERIVED: match score, draw ID or contents of each chest.
pub(super) fn chests(bytes: &[u8]) -> Option<Vec<Chest>> {
    let rows = table(
        bytes,
        "[UTGame.TGOnlineLocalPlayerData]",
        "TGPVEChestMappings",
        5,
        |i, r| {
            let kind = r.number("ChestType")?;
            let score = r.number("ScoreValue")?;
            let cost = r.number("CostMoney")?;
            r.text("ChestTypeName")?;
            let currency = Currency::parse(r.quoted("MoneyType")?)?;
            (usize::from(kind) == i + 1 && score > 0 && cost > 0).then_some(Chest {
                kind,
                score,
                cost,
                currency,
            })
        },
    )?;
    rows.windows(2)
        .all(|w| w[0].score < w[1].score)
        .then_some(rows)
}

#[derive(Debug, Clone)]
pub struct LotteryPrize {
    pub id: u8,
    pub position: String,
    pub item: i32,
    pub hours: i32,
    pub count: u16,
    pub chance_per_mille: u16,
    pub broadcast: bool,
}

#[derive(Debug, Clone)]
pub struct CryptPrize {
    pub item: i32,
    pub hours: i32,
    pub gain_per_mille: u16,
    pub first_gain_per_mille: u16,
}

// The PH rates have at most three decimal places. Keep those exact,
// including the distinction between 0.005 and 0.05.
fn rate(value: &str) -> Option<u16> {
    if value == "1" {
        return Some(1000);
    }
    let digits = value.strip_prefix("0.")?;
    if !(1..=3).contains(&digits.len()) || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n = digits.parse::<u16>().ok()? * [1000, 100, 10, 1][digits.len()];
    (n > 0).then_some(n)
}

fn duration(r: &mut Row, key: &str) -> Option<i32> {
    let n = r.number(key)?;
    (n == -1 || n > 0).then_some(n)
}

// TGLotteryLibrary.LotteryData, GfxMovie_LotteryUI.OnLotteryFireReturn.
// NOT DERIVED: PresentPosition vs ScoreHitPosition selection, hit count
// and voucher values. D9 even references an absent item (100922).
pub(super) fn lottery(bytes: &[u8]) -> Option<Vec<LotteryPrize>> {
    let rows = table(
        bytes,
        "[UTGame.TGLotteryLibrary]",
        "LotteryInfoDatas",
        65,
        |i, r| {
            let id = r.number::<u8>("Id")?;
            let position = r.quoted("Position")?;
            let item = r.number("PropId")?;
            r.text("PropName")?;
            let hours = duration(r, "PropPeriod")?;
            let count = r.number("PropCount")?;
            let chance_per_mille = rate(r.take("ChanceRate")?)?;
            let broadcast = match r.take("IsBroadcast")? {
                "0" => false,
                "1" => true,
                _ => return None,
            };
            if usize::from(id) != i + 1
                || position != format!("{}{}", char::from(b'A' + (i / 13) as u8), i % 13)
                || item <= 0
                || count == 0
            {
                return None;
            }
            Some(LotteryPrize {
                id,
                position: position.into(),
                item,
                hours,
                count,
                chance_per_mille,
                broadcast,
            })
        },
    )?;
    for area in rows.as_chunks::<13>().0 {
        if area[0].chance_per_mille != 1000
            || area[1..].iter().map(|p| p.chance_per_mille).sum::<u16>() != 1000
        {
            return None;
        }
    }
    Some(rows)
}

// TGUI_ItemList.CRYPT_WEAPON_BOX 100501 -> GfxMovie_AvatarRoom.DisplayItem
// -> GfxMovie_PVECryptWeaponBoxDisplay.UpdateCryptWeaponList. The preview
// uses ItemID and TimeLimit. TGame 0x14bbdf4 sends one key on A375.
// NOT DERIVED: role luck modifiers or duplicate skill conversion to XP.
pub(super) fn crypt_box(bytes: &[u8]) -> Option<Vec<CryptPrize>> {
    let mut ids = std::collections::BTreeSet::new();
    let rows = table(
        bytes,
        "[TGameGfxUI.GfxMovie_PVECryptWeaponBoxDisplay]",
        "PVECryptWeaponBoxItemArray",
        14,
        |_, r| {
            let item = r.number("ItemID")?;
            r.text("ItemName")?;
            let gain_per_mille = rate(r.take("GainRate")?)?;
            let first_gain_per_mille = rate(r.take("FirstGainRate")?)?;
            let hours = duration(r, "TimeLimit")?;
            (item > 0 && ids.insert(item)).then_some(CryptPrize {
                item,
                hours,
                gain_per_mille,
                first_gain_per_mille,
            })
        },
    )?;
    (rows.iter().map(|p| p.gain_per_mille).sum::<u16>() == 1000
        && rows.iter().map(|p| p.first_gain_per_mille).sum::<u16>() == 1000)
        .then_some(rows)
}

#[derive(Debug, Clone)]
pub struct Activity {
    pub yesterday_seconds: u32,
    /// Ordered (item ID, hours) by comeback type, independent of gift packs.
    pub comeback: Vec<Vec<(i32, u32)>>,
}

// TGActivityManager.bCanCheckYestoday and GetPlayerComeBackGiftContentString.
// NOT DERIVED: deployed StageDeployArray and which users receive each type.
pub(super) fn activity(bytes: &[u8]) -> Option<Activity> {
    let section = "[UTGame.TGActivityManager]";
    let times = values(bytes, section, "DailyCheckYestodayOnlineTimeLimit")?;
    let [limit] = times.as_slice() else {
        return None;
    };
    let yesterday_seconds = std::str::from_utf8(limit).ok()?.parse().ok()?;
    let comeback = table(bytes, section, "PlayerComeBackGiftArray", 2, |_, r| {
        r.text("Reason")?;
        r.text("BagName")?;
        let mut items = Vec::new();
        for slot in 1..=5 {
            let id = r.number(&format!("AwardItemID_{slot}"))?;
            let hours = r.number(&format!("AwardItemTime_{slot}"))?;
            if id == 0 && hours == 0 {
                continue;
            }
            if id <= 0 || hours == 0 || items.len() + 1 != slot {
                return None;
            }
            items.push((id, hours));
        }
        (!items.is_empty()).then_some(items)
    })?;
    (yesterday_seconds > 0).then_some(Activity {
        yesterday_seconds,
        comeback,
    })
}
