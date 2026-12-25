//! Item and commodity catalogs read straight from the game install.
//!
//! `TGame/Config/DefaultItemLibrary.ini` and `DefaultCommodityLibrary.ini` ship encrypted:
//! a 4-byte `F3 F3 F3 F3` magic, then AES-128-ECB over `u32 LE length | zlib stream`.
//! The key and format come from `tools/patches/repair_item_icon_catalog.py`, and were
//! re-checked on the owner's Linux server copy of the PH client (decrypts to 563 items and
//! 424 commodities).
//!
//! The plaintext is UE3 config: `RawItemDatas=(Key = Value, ...)` per line. Values are GBK;
//! only ASCII structure is parsed, which is safe because GBK trail bytes never collide with
//! `"`, `,`, `(` or `)`.

pub mod achievement;
pub mod daily;
pub mod gamedata;
pub mod match_rules;
pub mod mission;
pub mod ue3;

use aes::Aes128;
use aes::cipher::{BlockCipherDecrypt, KeyInit};
use flate2::read::ZlibDecoder;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use thiserror::Error;

pub const CATALOG_MAGIC: [u8; 4] = [0xF3; 4];
pub const CATALOG_AES_KEY: [u8; 16] = [0x54, 0x47, 0x41, 0x4d, 0x45, 0x1f, 0xe9, 0x2c, 0x9a, 0x97, 0x1a, 0x0c, 0xd1, 0xf6, 0x10, 0xfb];

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("cannot read {path}: {source}")]
    Io { path: String, source: std::io::Error },
    #[error("{0}: not an encrypted PH catalog")]
    Format(String),
    #[error("invalid PH game data table in {0}")]
    GameData(String),
    #[error("{0}: decompression failed")]
    Inflate(String),
    #[error("{file}: row {row}: {detail}")]
    Row { file: String, row: usize, detail: String },
}

/// Decrypt one encrypted catalog file into its UE3 plaintext.
pub fn decrypt(blob: &[u8], label: &str) -> Result<Vec<u8>, CatalogError> {
    if blob.len() < 20 || blob[..4] != CATALOG_MAGIC || !(blob.len() - 4).is_multiple_of(16) {
        return Err(CatalogError::Format(label.into()));
    }
    let cipher = Aes128::new(&CATALOG_AES_KEY.into());
    let mut payload = blob[4..].to_vec();
    for chunk in payload.as_chunks_mut::<16>().0 {
        let mut b = aes::Block::from(*chunk);
        cipher.decrypt_block(&mut b);
        chunk.copy_from_slice(&b);
    }
    let expected = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
    let mut out = Vec::with_capacity(expected);
    ZlibDecoder::new(&payload[4..]).read_to_end(&mut out).map_err(|_| CatalogError::Inflate(label.into()))?;
    if out.len() != expected {
        return Err(CatalogError::Format(format!("{label}: length {} != header {expected}", out.len())));
    }
    Ok(out)
}

/// Fields used from a `TGFPSItemLibrary.RawItemDatas` row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Item {
    pub id: i32,
    pub name: String,
    /// Default slot (`EPropLocationType`): 0..5 weapons, 10/11 roles, 12 bag, -1 nonexclusive.
    pub location: i32,
    /// 0 weapon, 1 character/appearance, 2 bag/function item ...
    pub main_show_type: i32,
    /// TGFPSItemLibrary.RawItemDatas.ResID1 (high), ResID2 (low).
    pub resource_id: Option<u64>,
    /// `ERENEWCOSTTYPE`: 1 TP time, 2 GP durability, 3 TP durability, 4 MP time.
    pub repair_type: i32,
    /// GP/TP repair price for durability items; the renewal commodity ID for time items.
    pub repair_price: i32,
    pub repair_price1: i32,
    pub durable_max: i32,
    pub can_unequip: bool,
    pub droppable: bool,
    pub default_item: bool,
    pub stack_num: i32,
    pub equip_level: i32,
    pub consume_type: i32,
}

/// TGResManager.eBindType, TGAvatarChar_Data.GetBindType (TGame 0x1462160).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bind {
    Skin, Socket, Weapon, Package, Function, Skill, Role,
}

impl Item {
    pub fn bind(&self) -> Option<Bind> {
        use Bind::*;
        match self.resource_id.map(|id| id >> 60) {
            Some(0) => Some(Skin),
            Some(1) => Some(Socket),
            Some(2) => Some(Weapon),
            Some(4) => Some(Package),
            Some(5) => Some(Function),
            Some(6) => Some(Skill),
            Some(7) => Some(Role),
            Some(_) => None,
            // Reduced catalogs without resource words (inferred from the PH item rows).
            None => match (self.main_show_type, self.location) {
                (0, 0..=5) => Some(Weapon),
                (1, 10 | 11) => Some(Role),
                (1, 0..=2) => Some(Socket),
                (2, 12) => Some(Package),
                (1, 7) | (2, _) => Some(Function),
                (3, _) => Some(Skill),
                (_, -1) => Some(Skin),
                _ => None,
            },
        }
    }

    /// GetCharacterID / GetFunctionalItemType (0x1462170), GetFamilyID
    /// (0x1462180) and GetSkillGridNum / GetCampID (0x14621a0).
    pub fn subtype(&self) -> Option<u8> {
        self.resource_id.map(|r| (r >> 52) as u8)
    }

    pub fn family(&self) -> Option<u8> {
        self.resource_id.map(|r| (r >> 16) as u8)
    }

    pub fn grid_cost(&self) -> u8 {
        self.family().unwrap_or_default() & 15
    }

    pub fn slot(&self) -> i8 {
        i8::try_from(self.location).unwrap_or(-1)
    }
}

/// Currency a commodity is sold in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Currency {
    /// TP on the wire, AP in the PH client.
    Tp,
    Gp,
    Mp,
}

impl Currency {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "TP" => Some(Self::Tp),
            "GP" => Some(Self::Gp),
            "MP" => Some(Self::Mp),
            _ => None,
        }
    }
}

/// `RawCommodityDatas` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commodity {
    pub id: i32,
    pub name: String,
    pub currency: Currency,
    /// One price per price index.
    pub prices: Vec<i32>,
    /// Validity hours per price index; -1 = permanent.
    pub periods: Vec<i32>,
    pub item_ids: Vec<i32>,
    pub item_location: i32,
    pub buy_grade: i32,
    pub buy_limited_num: i32,
    pub sale_tag: i32,
    /// TGOnlineShopData.SaleType and SaleSubType, as checked by bSuitInCommodity.
    pub is_role_commodity: bool,
    pub on_sale_date: i32,
    pub recall_date: i32,
    pub stack_prop: bool,
    /// First entry of bGiveAndAskable (TGUI_ShopItemList.UpdateListData).
    pub can_gift: bool,
    /// TGUI_ShopItemList.UpdateListData uses bGiveAndAskable[1] for AskFor.
    pub can_ask: bool,
}

impl Commodity {
    pub fn price(&self, index: usize) -> Option<i32> {
        self.prices.get(index).copied()
    }
    pub fn period(&self, index: usize) -> Option<i32> {
        self.periods.get(index).copied()
    }
}

#[derive(Debug, Default, Clone)]
pub struct Catalog {
    /// Absent only for item-only plaintext catalogs.
    pub match_rules: Option<match_rules::MatchRules>,
    pub gamedata: gamedata::GameData,
    pub card_offers: daily::CardOffers,
    pub lottery: daily::Lottery,
    pub achievements: achievement::Achievements,
    pub missions: mission::Missions,
    pub items: BTreeMap<i32, Item>,
    pub commodities: BTreeMap<i32, Commodity>,
    rank_thresholds: Vec<i32>,
}

impl Catalog {
    /// Load catalogs from `<game>/TGame/Config` and the adjacent Data, Localization and CookedPC directories.
    pub fn load_dir(dir: &Path) -> Result<Self, CatalogError> {
        let read = |name: &str| {
            let p = dir.join(name);
            std::fs::read(&p).map_err(|source| CatalogError::Io { path: p.display().to_string(), source })
        };
        let items = decrypt(&read("DefaultItemLibrary.ini")?, "DefaultItemLibrary.ini")?;
        let comms = decrypt(&read("DefaultCommodityLibrary.ini")?, "DefaultCommodityLibrary.ini")?;
        let mut catalog = Self::from_plaintext(&items, &comms)?;
        let engine = "DefaultEngine.ini";
        catalog.match_rules = Some(match_rules::MatchRules::parse(&decrypt(&read(engine)?, engine)?)?);
        let system = achievement::SYSTEM;
        let awards = achievement::AWARDS;
        catalog.achievements = achievement::Achievements::parse(
            &decrypt(&read(system)?, system)?, &decrypt(&read(awards)?, awards)?, &catalog,
        )?;
        let ranks = decrypt(&read("DefaultRankData.ini")?, "DefaultRankData.ini")?;
        catalog.load_ranks(&ranks)?;
        catalog.missions = mission::Missions::parse(&read("../Data/S_ResourceMission.bin")?, &ranks)?;
        let ui = "DefaultUI.ini";
        if dir.join(ui).is_file() {
            catalog.card_offers = daily::CardOffers::parse(&decrypt(&read(ui)?, ui)?);
        }
        let optional = |name: &str| -> Result<_, CatalogError> {
            if dir.join(name).is_file() {
                decrypt(&read(name)?, name).map(Some)
            } else {
                Ok(None)
            }
        };
        let lottery = optional("DefaultLotteryLibrary.ini")?;
        let common = optional("DefaultCommonDataLibrary.ini")?;
        if let (Some(data), Some(common)) = (&lottery, &common) {
            catalog.lottery = daily::Lottery::parse(data, common);
        }
        catalog.gamedata = gamedata::GameData::load(dir, lottery.as_deref(), common.as_deref(), optional)?;
        Ok(catalog)
    }

    /// TGPlayerScoreData.RankDatas is indexed by Level, including a dummy row at 0.
    pub fn load_ranks(&mut self, data: &[u8]) -> Result<(), CatalogError> {
        const MAX_LEVEL: usize = 100; // TGPlayerScoreData.RANKLEVEL_MAX
        let mut thresholds = Vec::with_capacity(MAX_LEVEL + 1);
        let invalid = |row| CatalogError::Row {
            file: "DefaultRankData.ini".into(),
            row,
            detail: "expected consecutive levels 0..=100 with nondecreasing ExpValue".into(),
        };
        for (index, row) in ue3::rows(data, b"RankDatas").enumerate() {
            let fields = ue3::fields(row);
            let xp = ue3::int(&fields, "ExpValue").ok_or_else(|| invalid(index))?;
            if index > MAX_LEVEL || ue3::int(&fields, "Level") != Some(index as i32)
                || xp < thresholds.last().copied().unwrap_or(0)
            {
                return Err(invalid(index));
            }
            thresholds.push(xp);
        }
        if thresholds.len() != MAX_LEVEL + 1 {
            return Err(invalid(thresholds.len()));
        }
        self.rank_thresholds = thresholds;
        Ok(())
    }

    /// TGame.exe TGPlayerScoreData.RankLevel (0x1592590, compare at 0x1592755)
    /// searches [1,101) for the highest ExpValue <= XP. EachExpValue (0x15928b9)
    /// reads the same field. GfxMovie_Scoreboard.ShowOwnerPlayer passes BaseEXP + GetEXP.
    pub fn rank_level(&self, xp: i32) -> u32 {
        self.rank_thresholds.partition_point(|&threshold| threshold <= xp).saturating_sub(1).max(1) as u32
    }

    pub fn from_plaintext(items: &[u8], commodities: &[u8]) -> Result<Self, CatalogError> {
        let mut cat = Catalog::default();
        for (row_no, row) in ue3::rows(items, b"RawItemDatas").enumerate() {
            let m = ue3::fields(row);
            let Some(id) = ue3::int(&m, "nItemID") else { continue };
            let item = Item {
                id,
                name: ue3::text(&m, "ItemName"),
                location: ue3::int(&m, "Location").unwrap_or(-1),
                resource_id: ue3::int(&m, "ResID1").zip(ue3::int(&m, "ResID2"))
                    .map(|(hi, lo)| (u64::from(hi as u32) << 32) | u64::from(lo as u32)),
                main_show_type: ue3::int(&m, "MainShowType").unwrap_or(-1),
                repair_type: ue3::int(&m, "RepairType").unwrap_or(0),
                repair_price: ue3::int(&m, "nRepairPrice").unwrap_or(0),
                repair_price1: ue3::int(&m, "nRepairPrice1").unwrap_or(0),
                durable_max: ue3::int(&m, "DurableMax").unwrap_or(0),
                can_unequip: ue3::boolean(&m, "bCanUnequip").unwrap_or(true),
                droppable: ue3::boolean(&m, "bDroppable").unwrap_or(false),
                default_item: ue3::boolean(&m, "bDefaultItem").unwrap_or(false),
                stack_num: ue3::int(&m, "StackNum").unwrap_or(0),
                equip_level: ue3::int(&m, "EquipLevel").unwrap_or(0),
                consume_type: ue3::int(&m, "ConsumeType").unwrap_or(0),
            };
            if cat.items.insert(id, item).is_some() {
                return Err(CatalogError::Row { file: "DefaultItemLibrary.ini".into(), row: row_no, detail: format!("duplicate item {id}") });
            }
        }
        for (row_no, row) in ue3::rows(commodities, b"RawCommodityDatas").enumerate() {
            let m = ue3::fields(row);
            let Some(id) = ue3::int(&m, "nCommodityID") else { continue };
            let bad = |detail: String| CatalogError::Row { file: "DefaultCommodityLibrary.ini".into(), row: row_no, detail };
            let currency = Currency::parse(&ue3::text(&m, "sCommodityType")).ok_or_else(|| bad(format!("commodity {id}: unknown currency")))?;
            let c = Commodity {
                id,
                name: ue3::text(&m, "sItemName").trim().to_string(),
                currency,
                prices: ue3::int_list(&m, "nPriceArray"),
                periods: ue3::int_list(&m, "nAvailPreiodArray"),
                item_ids: ue3::int_list(&m, "nItemIDArray"),
                item_location: ue3::int(&m, "nItemLocation").unwrap_or(-1),
                buy_grade: ue3::int(&m, "nBuyGrade").unwrap_or(0),
                buy_limited_num: ue3::int(&m, "nBuyLimitedNum").unwrap_or(0),
                sale_tag: ue3::int(&m, "nSaleTag").unwrap_or(0),
                // TGOnlineShopData.uc:874 Commodity_Role and :919 Commodity_Sub_Role.
                is_role_commodity: ue3::int(&m, "nSaleType") == Some(3) && ue3::int(&m, "nSaleSubType") == Some(5),
                on_sale_date: ue3::int(&m, "ItemOnSaleDate").unwrap_or(0),
                recall_date: ue3::int(&m, "ItemRecallDate").unwrap_or(0),
                stack_prop: ue3::boolean(&m, "bStackProp").unwrap_or(false),
                can_ask: ue3::text(&m, "bGiveAndAskable").split(',').nth(1).is_some_and(|v| v.trim().eq_ignore_ascii_case("true")),
                can_gift: ue3::text(&m, "bGiveAndAskable").split(',').next().is_some_and(|v| v.trim().eq_ignore_ascii_case("true")),
            };
            if cat.commodities.insert(id, c).is_some() {
                return Err(bad(format!("duplicate commodity {id}")));
            }
        }
        Ok(cat)
    }

    pub fn item(&self, id: i32) -> Option<&Item> {
        self.items.get(&id)
    }

    pub fn commodity(&self, id: i32) -> Option<&Commodity> {
        self.commodities.get(&id)
    }

    pub fn is_role(&self, item_id: i32) -> bool {
        self.role_slot(item_id).is_some()
    }

    /// Role1 (10) or Role2 (11) for character roots.
    pub fn role_slot(&self, item_id: i32) -> Option<i8> {
        let item = self.item(item_id)?;
        if item.bind() != Some(Bind::Role) {
            return None;
        }
        match item.location {
            10 => Some(10),
            11 => Some(11),
            _ => None,
        }
    }

    /// Backpacks: catalog location Bag (12) with MainShowType 2.
    pub fn is_bag(&self, item_id: i32) -> bool {
        self.item(item_id).is_some_and(|i| i.location == 12 && i.bind() == Some(Bind::Package))
    }

    /// TGResManager.Bind_Socket. Badge 7 is a root function item.
    pub fn accessory_slot(&self, item_id: i32) -> Option<i8> {
        let i = self.item(item_id)?;
        (i.bind() == Some(Bind::Socket)).then_some(i.slot())
    }

    /// Bundle items that are character components (catalog location -1 under a role root).
    pub fn is_component(&self, item_id: i32) -> bool {
        self.item(item_id).is_some_and(|i| i.bind() == Some(Bind::Skin))
    }

    /// Order-independent hash of the parsed catalog, used for ZN2C_ResShopConfHash.
    pub fn content_hash(&self) -> u32 {
        // FNV-1a over commodity ids, prices and periods.
        let mut h: u32 = 0x811C_9DC5;
        let mut eat = |v: i32| {
            for b in v.to_le_bytes() {
                h ^= u32::from(b);
                h = h.wrapping_mul(0x0100_0193);
            }
        };
        for c in self.commodities.values() {
            eat(c.id);
            c.prices.iter().for_each(|p| eat(*p));
            c.periods.iter().for_each(|p| eat(*p));
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: &[u8] = b"[UTGame.TGFPSItemLibrary]\r\n\
RawItemDatas=(ItemName = \"M4A1\",nItemID = 100001,nRepairPrice = 11250,nRepairPrice1 = 0,bDefaultItem = false,bDroppable = true,Location = 0,ConsumeType = 2,RepairType = 2,DurableMax = 2160,MainShowType = 0,StackNum = 0,bCanUnequip = true,EquipLevel = 0)\r\n\
RawItemDatas=(ItemName = \"AK47Rail\",nItemID = 100002,nRepairPrice = 200002,Location = 0,RepairType = 4,DurableMax = 0,MainShowType = 0,bCanUnequip = true)\r\n\
RawItemDatas=(ItemName = \"Bag1\",nItemID = 100026,Location = 12,MainShowType = 2,bCanUnequip = false)\r\n\
RawItemDatas=(ItemName = \"Sofia\",nItemID = 100600,Location = 10,MainShowType = 1)\r\n\
RawItemDatas=(ItemName = \"Hair\",nItemID = 100602,Location = 0,MainShowType = 1)\r\n\
RawItemDatas=(ItemName = \"Hand\",nItemID = 300121,Location = -1,bHidden = true)\r\n";

    const COMMS: &[u8] = b"[UTGame.TGFPSCommodityLibrary]\r\nMPToNZExchangeRate = 0\r\n\
RawCommodityDatas=(nCommodityID=200001, IconID=3000001, sItemName=\"M4A1 [AF]\", sCommodityType=\"GP\", nPriceArray=(18750), nAvailPreiodArray=(-1), nItemIDArray=(100001), nItemLocation=0, bGiveAndAskable=(true,false), sItemDescription=\"a, (b)\")\r\n\
RawCommodityDatas=(nCommodityID=200002, sItemName=\"AK47-R \", sCommodityType=\"MP\", nPriceArray=(750,1500,4500), nAvailPreiodArray=(72,168,720), nItemIDArray=(100002))\r\n";

    #[test]
    fn parses_items_and_commodities() {
        let c = Catalog::from_plaintext(ITEMS, COMMS).unwrap();
        assert_eq!(c.items.len(), 6);
        let m4 = c.item(100001).unwrap();
        assert_eq!((m4.repair_type, m4.repair_price, m4.durable_max), (2, 11250, 2160));
        assert!(c.is_bag(100026));
        assert_eq!(c.role_slot(100600), Some(10));
        assert_eq!(c.accessory_slot(100602), Some(0));
        assert_eq!(c.accessory_slot(100001), None);
        assert!(c.is_component(300121));
        let ak = c.commodity(200002).unwrap();
        assert!(!ak.can_ask);
        let gift = c.commodity(200001).unwrap();
        assert!(gift.can_gift && !gift.can_ask);
        let asks = String::from_utf8_lossy(COMMS).replace("(true,false)", "(false,true)");
        let catalog = Catalog::from_plaintext(ITEMS, asks.as_bytes()).unwrap();
        let ask = catalog.commodity(200001).unwrap();
        assert!(ask.can_ask && !ask.can_gift);
        assert_eq!(ak.currency, Currency::Mp);
        assert_eq!(ak.prices, vec![750, 1500, 4500]);
        assert_eq!(ak.periods, vec![72, 168, 720]);
        assert_eq!(ak.name, "AK47-R");
        assert_eq!(c.commodity(200001).unwrap().periods, vec![-1]);
    }

    #[test]
    fn decrypt_roundtrip() {
        use aes::cipher::BlockCipherEncrypt;
        use flate2::{Compression, write::ZlibEncoder};
        use std::io::Write;
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(ITEMS).unwrap();
        let mut payload = (ITEMS.len() as u32).to_le_bytes().to_vec();
        payload.extend(z.finish().unwrap());
        payload.resize(payload.len().next_multiple_of(16), 0);
        let cipher = Aes128::new(&CATALOG_AES_KEY.into());
        for chunk in payload.as_chunks_mut::<16>().0 {
            let mut b = aes::Block::from(*chunk);
            cipher.encrypt_block(&mut b);
            chunk.copy_from_slice(&b);
        }
        let mut blob = CATALOG_MAGIC.to_vec();
        blob.extend(payload);
        assert_eq!(decrypt(&blob, "t").unwrap(), ITEMS);
        assert!(decrypt(&blob[1..], "t").is_err());
    }
}
