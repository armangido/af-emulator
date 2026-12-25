//! PH TGLotteryLibrary. Missing, ambiguous or invalid rows cannot authorize a purchase.
use crate::ue3::{fields, int, rows};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Lottery {
    pub bullet_packs: Vec<Option<Pack>>,
    pub exchanges: BTreeMap<i32, Option<Exchange>>,
    pub prop_limit: usize,
}

#[derive(Clone, Debug)]
pub struct Pack {
    pub subtype: u8,
    pub tp: u32,
    pub mp: u32,
    pub count: i32,
}

#[derive(Clone, Debug)]
pub struct Exchange {
    pub parts: i32,
    pub item: i32,
    pub hours: i32,
}

impl Lottery {
    pub fn parse(data: &[u8], common: &[u8]) -> Self {
        // TGOnlineLocalPlayerData.bPropFull uses PropCount_Max in CommonDataLibrary.
        let prop_limit = common
            .split(|&b| b == b'\n')
            .find_map(|line| {
                let (key, value) = std::str::from_utf8(line).ok()?.split_once('=')?;
                (key.trim() == "PropCount_Max").then(|| value.trim().parse().ok()).flatten()
            })
            .unwrap_or_default();
        let mut out = Self {
            prop_limit,
            ..Default::default()
        };
        // OnBuyBulletConfirm sends 1/5/9/13/17 + selection. GetTP_MP_BulletFromType
        // uses type - 1. Preserve invalid slots so later prices never shift.
        let lines = data.split(|&b| b == b'\n').map(<[u8]>::trim_ascii);
        for line in lines {
            if line.starts_with(b"BulletTypeCountValueDataArray") {
                let slot = out.bullet_packs.len();
                let pack = rows(line, b"BulletTypeCountValueDataArray").next().and_then(|row| {
                    let f = fields(row);
                    let area = usize::try_from(int(&f, "Area")?).ok()?;
                    // TGameGfxUI.u Default__GfxMovie_LotteryUI.LuckyBulletIDArray.
                    let subtype = *[0, 1, 2, 3, 5].get(area)?;
                    let tp = u32::try_from(int(&f, "TP")?).ok()?;
                    let mp = u32::try_from(int(&f, "MP")?).ok()?;
                    let count = int(&f, "Count")?;
                    (slot / 4 == area && count > 0 && (tp > 0 || mp > 0)).then_some(Pack { subtype, tp, mp, count })
                });
                out.bullet_packs.push(pack);
            }
            // TGLotteryLibrary.GetExchangeDataByIndex matches Id, not array position.
            if let Some(row) = rows(line, b"ExchangeToolsArray").next() {
                let f = fields(row);
                let Some(id) = int(&f, "Id") else { continue };
                let offer = (|| {
                    let parts = int(&f, "DepartCount")?;
                    let item = int(&f, "PropId")?;
                    let hours = int(&f, "PropPeriod")?;
                    // Only the PH single-item timed offers are supported.
                    (int(&f, "PropCount")? == 1 && hours > 0 && parts > 0).then_some(Exchange { parts, item, hours })
                })();
                out.exchanges.entry(id).and_modify(|v| *v = None).or_insert(offer);
            }
        }
        out
    }
}

// GfxMovie_PVEEncouragement.OnConvertThings maps SV/SF/LD/ATD to
// GfxMovie_TGBase.REWARDCARD_* 1..4. No level or slot travels on A373.
#[derive(Clone, Debug, Default)]
pub struct CardOffers(BTreeMap<(u8, i32, i32), Option<u16>>);

impl CardOffers {
    pub fn parse(data: &[u8]) -> Self {
        let mut offers = Self::default();
        let mut active = false;
        for line in data.split(|&b| b == b'\n').map(<[u8]>::trim_ascii) {
            if line.starts_with(b"[") {
                active = line == b"[TGameGfxUI.GfxMovie_PVEEncouragement]";
                continue;
            }
            if !active {
                continue;
            }
            for (key, card) in [
                (".SVFinishGameThingsArray", 1),
                (".SFFinishGameThingsArray", 2),
                (".LDFinishGameThingsArray", 3),
                (".ATDFinishGameThingsArray", 4),
            ] {
                let Some(row) = rows(line, key.as_bytes()).next() else {
                    continue;
                };
                for slot in row.split(|&b| b == b')') {
                    let Some(pos) = slot.iter().position(|&b| b == b'(') else {
                        continue;
                    };
                    let f = fields(&slot[pos + 1..]);
                    let (Some(id), Some(hours), Some(price)) = (int(&f, "thingsId"), int(&f, "useTime"), int(&f, "costTicket"))
                    else {
                        continue;
                    };
                    let cost = u16::try_from(price).ok().filter(|&p| p > 0 && hours > 0);
                    // NOT DERIVED: conflicting prices for identical rewards.
                    // Never resolve an ambiguous offer using the client's cost.
                    offers
                        .0
                        .entry((card, id, hours))
                        .and_modify(|old| {
                            if *old != cost {
                                *old = None
                            }
                        })
                        .or_insert(cost);
                }
            }
        }
        offers
    }

    pub fn cost(&self, kind: u8, item: i32, hours: i32) -> Option<u16> {
        self.0.get(&(kind, item, hours)).copied().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_slots_dont_shift_prices_or_authorize_ambiguous_exchanges() {
        let table=Lottery::parse(b"BulletTypeCountValueDataArray=(Area=0,TP=0,MP=0,Count=1)\nBulletTypeCountValueDataArray=(Area=0,TP=115,MP=0,Count=5)\nExchangeToolsArray=(Id=1,PropId=7,DepartCount=2,PropCount=1,PropPeriod=72)\nExchangeToolsArray=(Id=1,PropId=8,DepartCount=3,PropCount=1,PropPeriod=72)",b"");
        assert!(table.bullet_packs[0].is_none());
        assert_eq!(table.bullet_packs[1].as_ref().unwrap().tp, 115);
        assert!(table.exchanges[&1].is_none());
        assert_eq!(table.prop_limit, 0);
        let cards=CardOffers::parse(b"[TGameGfxUI.GfxMovie_PVEEncouragement]\n.SVFinishGameThingsArray = (FG_Item[0]=(thingsId=7,costTicket=3,useTime=168),FG_Item[1]=(thingsId=7,costTicket=2,useTime=168))");
        assert_eq!(cards.cost(1, 7, 168), None);
    }
}
