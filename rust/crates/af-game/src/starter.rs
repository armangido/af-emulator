//! Starter profile for a new account (Python `V111_INVENTORY`, live-verified on PH 1.0.0.24).

use crate::{PlayerState, Prop, Wallet};
use af_proto::ids::{live::ROOT_OWNER, location};

pub const ROLE_ITEM: i32 = 100_600; // Sofia (Role1)
pub const BAG1_ITEM: i32 = 100_026;
pub const BAG2_ITEM: i32 = 100_063;
pub const PRIMARY_ITEM: i32 = 100_497; // QBS09
pub const PISTOL_ITEM: i32 = 100_009; // USP
pub const MELEE_ITEM: i32 = 100_058; // MK4 / Jungle Bolo
pub const GRENADE_ITEM: i32 = 100_010; // M26
pub const SOFIA_HAND_ITEM: i32 = 300_121;
pub const SOFIA_UPPER_ITEM: i32 = 300_122;
pub const SOFIA_HAIR_ITEM: i32 = 100_602;
pub const STRENGTH_SKILL_ITEM: i32 = 100_049; // rank-1 PvE skill ownership

pub fn starter_gid(template_uin: u32, n: u32) -> u64 {
    (u64::from(template_uin) << 32) | u64::from(n)
}

/// Build the starter profile. `durability_of` returns the catalog `DurableMax` for an item.
pub fn new_player(uin: u32, template_uin: u32, wallet: Wallet, avail_hours: i32, now: i64, durability_of: impl Fn(i32) -> i32) -> PlayerState {
    let g = |n| starter_gid(template_uin, n);
    let role = g(1);
    let bag1 = g(2);
    // (n, item, owner, location, uses durability)
    let rows: [(u32, i32, u64, i8, bool); 11] = [
        (1, ROLE_ITEM, ROOT_OWNER, location::ROLE1, false),
        (2, BAG1_ITEM, ROOT_OWNER, location::BAG, false),
        (3, BAG2_ITEM, 0, location::BAG, false),
        (4, PRIMARY_ITEM, bag1, location::MAIN, true),
        (5, PISTOL_ITEM, bag1, location::ASSIST, true),
        (6, MELEE_ITEM, bag1, location::NEAR, true),
        (7, GRENADE_ITEM, bag1, location::ARMET, true),
        (8, SOFIA_HAND_ITEM, role, location::NULL, false),
        (9, SOFIA_UPPER_ITEM, role, location::NULL, false),
        (10, SOFIA_HAIR_ITEM, role, 0, false),
        (11, STRENGTH_SKILL_ITEM, 0, location::NULL, false),
    ];
    let props = rows
        .into_iter()
        .map(|(n, item_id, owner_gid, loc, durable)| {
            let d = if durable { durability_of(item_id).max(0) } else { 0 };
            let expires_at = if avail_hours > 0 { now + i64::from(avail_hours) * 3600 } else { 0 };
            Prop {
                gid: g(n),
                item_id,
                owner_gid,
                location: loc,
                durability: d,
                durability_max: d,
                avail_hours,
                validity: avail_hours,
                stack: 1,
                gain_type: 0,
                obtained_at: if avail_hours > 0 { now } else { 0 },
                expires_at,
            }
        })
        .collect();
    PlayerState {
        uin,
        nickname: None,
        experience: 0,
        current_role_gid: role,
        current_bag_gid: bag1,
        next_gid: starter_gid(template_uin, 0x100),
        wallet,
        props,
    }
}
