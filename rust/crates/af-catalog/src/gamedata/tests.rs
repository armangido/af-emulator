use super::*;
use crate::Catalog;

fn ph_dir() -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os("AF_PH_CONFIG_DIR") {
        return Some(dir.into());
    }
    let dir = Path::new("/mnt/media/AssaultFirePH/TGame/Config");
    dir.is_dir().then(|| dir.to_owned())
}

#[test]
fn ph_game_tables() {
    let Some(dir) = ph_dir() else { return };
    let catalog = Catalog::load_dir(&dir).unwrap();
    let data = &catalog.gamedata;
    let team = data.team.as_ref().unwrap();
    assert_eq!(
        (team.rename_tp, team.merge_gp_per_qb, team.max_members),
        (10, 1000, 1000)
    );
    assert_eq!(team.reputation, [0, 1800, 5400, 10800, 18900, 32400, 67500]);
    assert_eq!(
        team.badges
            .iter()
            .map(|b| (b.backgrounds, b.frames, b.icons))
            .collect::<Vec<_>>(),
        [
            (5, 5, 5),
            (7, 7, 7),
            (10, 10, 10),
            (12, 15, 10),
            (15, 20, 12)
        ]
    );
    assert_eq!(
        team.warehouses.iter().map(|w| w.level).collect::<Vec<_>>(),
        [1, 1, 2, 3, 4, 4]
    );
    assert!(team.warehouses.iter().all(|w| w.capacity == 50));
    assert!(team.warehouses[0].shop);
    assert_eq!(data.expansion_cost(50, 51), Some(10));
    assert_eq!(data.expansion_cost(51, 1000), Some(9490));
    for bad in [49, 50, 1001, u16::MAX] {
        assert_eq!(data.expansion_cost(50, bad), None)
    }
    assert_eq!(
        data.prayers
            .iter()
            .map(|p| (p.days, p.gp, p.xp, p.mp))
            .collect::<Vec<_>>(),
        [
            (7, 500, 500, 0),
            (7, 700, 700, 700),
            (7, 900, 900, 900),
            (7, 900, 1200, 1200),
            (5, 900, 1200, 1500),
            (3, 900, 1200, 1800)
        ]
    );
    let points = data.contribution.as_ref().unwrap();
    assert_eq!(
        (
            points.room_daily_cap,
            points.ladder,
            points.weekly_top_100,
            points.tournament
        ),
        (200, (5, 15), 100, (10, 40))
    );
    let cards = data.friend_cards.as_ref().unwrap();
    assert_eq!((cards.second_tier_level, cards.third_tier_level), (20, 40));
    assert_eq!(
        (
            cards.offline_hours,
            cards.protection_hours,
            cards.pages_per_book,
            cards.double_xp_hours
        ),
        (20, 24, 10, 1)
    );
    assert_eq!(
        data.gifts
            .iter()
            .map(|p| (p.item, p.advertised_level))
            .collect::<Vec<_>>(),
        [(100359, 5), (100360, 10), (100361, 15)]
    );
    assert!(data.gifts[2].contents.ends_with("Mountain Pick"));
    let activity = data.activity.as_ref().unwrap();
    assert_eq!(activity.yesterday_seconds, 7200);
    assert_eq!(
        activity.comeback[0],
        [(100032, 168), (100033, 168), (100174, 168)]
    );
    assert_eq!(
        activity.comeback[1],
        [
            (100032, 720),
            (100033, 720),
            (100283, 168),
            (100174, 168),
            (100057, 168)
        ]
    );
    let ranks = data.ranks.as_ref().unwrap();
    assert_eq!(ranks.daily, [(20, false), (22, false)]);
    assert_eq!(ranks.mp[..10], [2000; 10]);
    assert_eq!(ranks.mp[10..], [1000; 90]);
    use Currency::*;
    assert_eq!(
        data.chests
            .iter()
            .map(|c| (c.score, c.cost, c.currency))
            .collect::<Vec<_>>(),
        [
            (100000, 2500, Gp),
            (150000, 5000, Gp),
            (250000, 10000, Gp),
            (300000, 500, Mp),
            (400000, 300, Tp)
        ]
    );
    assert!(data.chest_for_score(99999).is_none());
    for chest in &data.chests {
        assert_eq!(data.chest_for_score(chest.score).unwrap().kind, chest.kind);
    }
    assert_eq!(data.chest_for_score(u32::MAX).unwrap().kind, 5);
    assert_eq!(data.lottery.len(), 65);
    let d9 = &data.lottery[48];
    assert_eq!(
        (
            d9.position.as_str(),
            d9.id,
            d9.item,
            d9.hours,
            d9.count,
            d9.chance_per_mille,
            d9.broadcast
        ),
        ("D9", 49, 100922, -1, 1, 5, true)
    );
    assert!(catalog.item(d9.item).is_none());
    assert_eq!(data.crypt_box.len(), 14);
    let first = &data.crypt_box[0];
    assert_eq!(
        (first.item, first.hours, first.gain_per_mille),
        (100543, 168, 5)
    );
    assert!(
        data.crypt_box
            .iter()
            .all(|p| p.gain_per_mille == p.first_gain_per_mille && catalog.item(p.item).is_some())
    );
}

#[test]
fn flat_tables_reject_duplicate_keys_trailing_junk_and_missing_rows() {
    let read = |data: &[u8]| {
        table(data, "[PH]", "Prize", 1, |_, r| {
            r.text("Name")?;
            r.number::<u16>("Count")
        })
    };
    assert_eq!(
        read(b"[PH]\n;Prize=()\nPrize=(Name=\"D and E, 2 draw\",Count=2)"),
        Some(vec![2])
    );
    for bad in [
        "[Other]\nPrize=(Name=\"x\",Count=1)",
        "[PH]\nPrize=(Name=\"x\",Count=1,Count=2)",
        "[PH]\nPrize=(Name=\"x\",Count=1) garbage",
        "[PH]\nPrize=(Name=\"x,Count=1)",
        "[PH]\nPrize=(Name=\"x\",Count=-1)",
        "[PH]\nPrize=(Name=\"x\",Count=1)\nPrize=(Name=\"x\",Count=2)",
        "[PH]\nPrize=(Name=\"x\",Count=1)\n[PH]",
    ] {
        assert!(read(bad.as_bytes()).is_none(), "{bad}");
    }
    assert!(localized::flash(&[0xff, 0xfe, 0]).is_none());
    assert!(localized::prayers(b"[TGTeamTips]").is_none());
    assert!(GameData::default().expansion_cost(50, 51).is_none());
    assert!(parse_movie(b"GFX").is_none());
}

#[test]
fn ph_damaged_tables_cannot_change_price_or_shift_prizes() {
    let Some(dir) = ph_dir() else { return };
    let read = |name: &str| crate::decrypt(&std::fs::read(dir.join(name)).unwrap(), name).unwrap();
    let change = |data: &[u8], target: &[u8], byte: u8| {
        let mut changed = data.to_vec();
        let at = data
            .windows(target.len())
            .position(|s| s == target)
            .unwrap();
        changed[at + target.len() - 1] = byte;
        changed
    };
    let lottery = read("DefaultLotteryLibrary.ini");
    for (target, byte) in [
        (b"Position=\"A1".as_slice(), b'0'),
        (b"ChanceRate=0.15", b'6'),
        (b"IsBroadcast=0", b'2'),
    ] {
        assert!(rewards::lottery(&change(&lottery, target, byte)).is_none());
    }
    let crypt = read("DefaultPVECryptWeaponBox.ini");
    assert!(rewards::crypt_box(&change(&crypt, b"FirstGainRate = 0.005", b'6')).is_none());
    let ranks = read("DefaultRankList.ini");
    assert!(rewards::ranks(&change(&ranks, b"RLAT_MP", b'X')).is_none());
    let common = read("DefaultCommonDataLibrary.ini");
    assert!(rewards::chests(&change(&common, b"ScoreValue = 15", b'0')).is_none());
    let config = read("DefaultTeamPostRight.ini");
    assert!(team(&change(&config, b"MaxTeamMemberScaleNum = 1000", b'1')).is_none());
    let mut file = std::fs::File::open(dir.join("../CookedPC/UI/TGUI_Movies.upk")).unwrap();
    file.seek(SeekFrom::Start(37_580_027)).unwrap();
    let mut movie = vec![0; 474_265];
    file.read_exact(&mut movie).unwrap();
    assert_eq!(parse_movie(&movie), Some(10));
    movie[374155 + 8] = 1;
    assert_eq!(parse_movie(&movie), None);
}
