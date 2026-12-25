//! Localized help text is evidence of what PH advertises. Keep it separate
//! from settlement. No partial interpretation of edited or translated prose.
use super::values;

fn utf16(bytes: &[u8]) -> Option<String> {
    let (words, rest) = bytes.strip_prefix(&[0xff, 0xfe])?.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    String::from_utf16(
        &words
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect::<Vec<_>>(),
    )
    .ok()
}

fn field<'a>(ini: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let entries = values(ini.as_bytes(), section, key)?;
    let [v] = entries.as_slice() else { return None };
    std::str::from_utf8(v).ok()
}

#[derive(Debug, Clone)]
pub struct Prayer {
    pub days: u8,
    pub gp: u32,
    pub xp: u32,
    pub mp: u32,
}

// TGUI_TeamLeftInfo.UpdatePrayInfo excludes ReputationLevel_None.
// Rows follow TGOnlineTeamData.TeamReputationLevelType, starting at 1.
// NOT DERIVED: actual member reputation, server reset time and next timestamp.
pub(super) fn prayers(bytes: &[u8]) -> Option<Vec<Prayer>> {
    let ini = utf16(bytes)?;
    let tip = field(&ini, "[TGTeamTips]", "PrayHelpTip")?;
    let mut lines = tip
        .strip_prefix("<br><br> Personal prestige clan blessing <br> No reserve <br>")?
        .split("<br>");
    let mut rows = Vec::new();
    for rank in [
        "Recruit",
        "Regulars",
        "Strengthen Bing",
        "Team Elite",
        "Clan patriarch",
        "Spiritual leader",
    ] {
        let line = lines.next()?.trim().strip_prefix(rank)?.trim();
        let (days, rest) = line.split_once(" Day,GP(")?;
        let (gp, rest) = rest.split_once(")+ Experience (")?;
        let (xp, rest) = rest.split_once(')')?;
        let mp = if rows.is_empty() && rest.is_empty() {
            0
        } else {
            rest.strip_prefix("+ MP (")
                .or_else(|| rest.strip_prefix("+ Coupons month ("))?
                .strip_suffix(')')?
                .parse()
                .ok()?
        };
        let p = Prayer {
            days: days.parse().ok()?,
            gp: gp.parse().ok()?,
            xp: xp.parse().ok()?,
            mp,
        };
        if p.days == 0 || p.gp == 0 || p.xp == 0 || (!rows.is_empty() && mp == 0) {
            return None;
        }
        rows.push(p)
    }
    lines.next().is_none().then_some(rows)
}

#[derive(Debug, Clone)]
pub struct GiftPack {
    pub item: i32,
    pub advertised_level: u8,
    pub contents: String,
}

// TGUI_ItemList splits Description for GfxMovie_AvatarRoom's confirmation.
// NOT DERIVED: unique item IDs, quantities or durations. In particular the
// third pack advertises level 15 but ResID1's low byte is 20.
pub(super) fn gifts(bytes: &[u8]) -> Option<Vec<GiftPack>> {
    let ini = utf16(bytes)?;
    (100359..=100361)
        .map(|item| {
            let text = field(&ini, "[RawItemData]", &format!("Description{item}"))?;
            let (level, contents) = text
                .strip_prefix("\"Opens at Level ")?
                .strip_suffix(".\"")?
                .split_once(": Contains ")?;
            let advertised_level = level.parse().ok()?;
            (advertised_level > 0 && !contents.is_empty()).then_some(GiftPack {
                item,
                advertised_level,
                contents: contents.into(),
            })
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct FriendCards {
    pub offline_hours: u16,
    pub protection_hours: u16,
    pub second_tier_level: u16,
    pub third_tier_level: u16,
    pub pages_per_book: u16,
    pub double_xp_hours: u16,
}

// TGUI_FriendCardList.StealFriendCard tests "full" and sends StealType.
// NOT DERIVED: per-steal payout, offline accounting and protection epoch.
pub(super) fn flash(bytes: &[u8]) -> Option<(Option<FriendCards>, bool)> {
    let ini = utf16(bytes)?;
    let ap = field(
        &ini,
        "[ASHardcoded]",
        "_root.LocalizationStrVariables.ClanSystemNew_ExpansionTeamPanel_var0",
    ) == Some("\"AP point\"");
    Some((friend_cards(&ini), ap))
}

fn friend_cards(ini: &str) -> Option<FriendCards> {
    let rules = field(
        ini,
        "[Flash]",
        "_root.GeneralPlayerList.PlayedFriend.FriendSystemMC.FriendCardList.IntroducePanel.title_txt_5.text",
    )?;
    let (offline, rest) = rules
        .strip_prefix("1.Every ")?
        .split_once(" hours to generate ")?;
    let (_, rest) = rest.split_once("; 2.1-")?;
    let (end_one, rest) = rest.split_once(" generate a maximum level,")?;
    let (two, rest) = rest.split_once('-')?;
    let (end_two, rest) = rest.split_once(" up to 2, ")?;
    let (three, rest) = rest.split_once(" to start up to three; 3 have ")?;
    let second_tier_level = two.parse().ok()?;
    let third_tier_level = three.parse().ok()?;
    if end_one.parse::<u16>().ok()?.checked_add(1)? != second_tier_level
        || end_two.parse::<u16>().ok()?.checked_add(1)? != third_tier_level
        || second_tier_level >= third_tier_level
    {
        return None;
    }
    let (protection, rest) = rest.split_once("-hour protection ")?;
    let (_, rest) = rest.split_once("residues page ")?;
    let (pages, rest) = rest.split_once(" page synthesis ")?;
    if !rest.ends_with("one hour of double experience playtime.") {
        return None;
    }
    let cards = FriendCards {
        second_tier_level,
        third_tier_level,
        offline_hours: offline.parse().ok()?,
        protection_hours: protection.parse().ok()?,
        pages_per_book: pages.parse().ok()?,
        double_xp_hours: 1,
    };
    (cards.offline_hours > 0 && cards.protection_hours > 0 && cards.pages_per_book > 0)
        .then_some(cards)
}

/// TGTeamSystem.int TeamHelpTips.ContributionTip, used by
/// TGUI_TeamLeftInfo.UpdateReputationBar. NOT DERIVED: exact points per
/// match, the ambiguous "5:00"/"12:00" labels or a warehouse price.
#[derive(Debug, Clone)]
pub struct Contribution {
    pub room_daily_cap: u16,
    pub ladder: (u16, u16),
    pub weekly_top_100: u16,
    pub tournament: (u16, u16),
}

pub(super) fn contribution(bytes: &[u8]) -> Option<Contribution> {
    let ini = utf16(bytes)?;
    let tip = field(&ini, "[TeamHelpTips]", "ContributionTip")?;
    let parts: [&str; 8] = tip.split("<br>").collect::<Vec<_>>().try_into().ok()?;
    let range = |line: &str| {
        let (a, b) = line.strip_suffix(" points per game）")?.split_once('-')?;
        let pair = (a.parse().ok()?, b.parse().ok()?);
        (pair.0 > 0 && pair.0 <= pair.1).then_some(pair)
    };
    let room_daily_cap = parts[3]
        .strip_prefix("3、Team members of the same game room（Daily up to ")?
        .strip_suffix(" points）")?
        .parse()
        .ok()?;
    let weekly_top_100 = parts[5]
        .strip_prefix("5、Ladder week ago 100（Weekly ")?
        .strip_suffix(" points）")?
        .parse()
        .ok()?;
    let ladder = range(parts[4].strip_prefix("4, to participate in the ladder match（")?)?;
    let tournament = range(parts[7].strip_prefix("7、Teams participating in tournament（")?)?;
    (room_daily_cap > 0 && weekly_top_100 > 0).then_some(Contribution {
        room_daily_cap,
        ladder,
        weekly_top_100,
        tournament,
    })
}
