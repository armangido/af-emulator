//! Player state and the inventory / renew / shop rules.
//!
//! Pure logic: no sockets, no SQLite. Each operation mutates a [`PlayerState`] in place and
//! returns what the client must be told; the caller persists the state in one transaction and
//! rolls back by restoring a clone on failure.
//!
//! GIDs are stored "canonical" exactly like the Python server: props created from the starter
//! template carry the template UIN (10001) in their high word, and are projected onto the
//! session UIN on the wire (`_r13_wire_gid` / `_r13_canonical_gid`).

pub mod inventory;
pub mod renew;
pub mod shop;
pub mod starter;

use af_proto::PropInfo;
use af_proto::ids::{live, location};

/// One owned prop, mirroring a `player_inventory` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prop {
    pub gid: u64,
    pub item_id: i32,
    pub owner_gid: u64,
    pub location: i8,
    pub durability: i32,
    pub durability_max: i32,
    /// Total validity in hours counted from `obtained_at`; <= 0 means permanent.
    pub avail_hours: i32,
    pub validity: i32,
    pub gain_type: u8,
    pub obtained_at: i64,
    /// Unix time when the prop disappears; 0 = never.
    pub expires_at: i64,
}

impl Prop {
    pub fn is_permanent(&self) -> bool {
        self.avail_hours <= 0
    }
    pub fn is_expired(&self, now: i64) -> bool {
        self.expires_at > 0 && self.expires_at <= now
    }
    pub fn in_storage(&self) -> bool {
        self.owner_gid == 0 && self.location == location::BAG
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wallet {
    /// TP on the wire.
    pub ap: u32,
    pub gp: u32,
    pub mp: u32,
}

/// Amounts charged by one transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cost {
    pub tp: u32,
    pub gp: u32,
    pub mp: u32,
}

impl Cost {
    pub fn add(&mut self, currency: af_catalog::Currency, amount: u32) -> Option<()> {
        let slot = match currency {
            af_catalog::Currency::Tp => &mut self.tp,
            af_catalog::Currency::Gp => &mut self.gp,
            af_catalog::Currency::Mp => &mut self.mp,
        };
        *slot = slot.checked_add(amount)?;
        Some(())
    }
    pub fn is_zero(&self) -> bool {
        self.tp == 0 && self.gp == 0 && self.mp == 0
    }
}

impl Wallet {
    pub fn can_pay(&self, c: Cost) -> bool {
        self.ap >= c.tp && self.gp >= c.gp && self.mp >= c.mp
    }
    pub fn pay(&mut self, c: Cost) -> bool {
        if !self.can_pay(c) {
            return false;
        }
        self.ap -= c.tp;
        self.gp -= c.gp;
        self.mp -= c.mp;
        true
    }
}

/// One Consumer List row (`player_moneyflow`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoneyFlowRow {
    pub occurred_at: i64,
    pub money_type: u8,
    pub number: i32,
    pub current: u32,
    pub reason: u8,
    pub details: String,
    pub commodity_ids: Vec<i32>,
}

/// Build the debit rows for a cost against the post-transaction wallet.
pub fn debit_rows(cost: Cost, wallet: Wallet, reason: u8, now: i64, details: &str, commodity_ids: &[i32]) -> Vec<MoneyFlowRow> {
    [(live::MONEY_TP, cost.tp, wallet.ap), (live::MONEY_GP, cost.gp, wallet.gp), (live::MONEY_MP, cost.mp, wallet.mp)]
        .into_iter()
        .filter(|(_, amount, _)| *amount > 0)
        .map(|(money_type, amount, current)| MoneyFlowRow {
            occurred_at: now,
            money_type,
            number: -(amount.min(i32::MAX as u32) as i32),
            current,
            reason,
            details: details.to_string(),
            commodity_ids: commodity_ids.to_vec(),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerState {
    pub uin: u32,
    pub nickname: Option<String>,
    pub experience: i32,
    pub current_role_gid: u64,
    pub current_bag_gid: u64,
    pub next_gid: u64,
    pub wallet: Wallet,
    pub props: Vec<Prop>,
}

impl PlayerState {
    pub fn prop(&self, gid: u64) -> Option<&Prop> {
        self.props.iter().find(|p| p.gid == gid)
    }
    pub fn prop_mut(&mut self, gid: u64) -> Option<&mut Prop> {
        self.props.iter_mut().find(|p| p.gid == gid)
    }

    /// Allocate a free canonical GID (Python `_v140_next_gid`).
    pub fn alloc_gid(&mut self, template_uin: u32) -> u64 {
        let mut candidate = if self.next_gid == 0 { (u64::from(template_uin) << 32) | 0x100 } else { self.next_gid };
        loop {
            if candidate != 0 && self.prop(candidate).is_none() {
                self.next_gid = candidate.wrapping_add(1);
                return candidate;
            }
            candidate = candidate.wrapping_add(1);
        }
    }
}

/// Canonical <-> wire GID projection for one session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GidSpace {
    pub template_uin: u32,
    pub session_uin: u32,
}

impl GidSpace {
    pub fn to_wire(&self, gid: u64) -> u64 {
        if (gid >> 32) as u32 == self.template_uin { (u64::from(self.session_uin) << 32) | (gid & 0xFFFF_FFFF) } else { gid }
    }
    pub fn to_canonical(&self, gid: u64) -> u64 {
        if (gid >> 32) as u32 == self.session_uin { (u64::from(self.template_uin) << 32) | (gid & 0xFFFF_FFFF) } else { gid }
    }
}

/// Ni Zhan's permanent threshold is 876000 remaining hours; the Python packer advertises
/// `2 * 876000 + age` for permanent props so the client's signed clamp never shows "1 hour".
pub const PERMANENT_DISPLAY_HOURS: i64 = 2 * 876_000;

/// Pack a prop as the client sees it (Python `_v109_pack_prop_info`, live-verified display).
pub fn to_prop_info(p: &Prop, ids: GidSpace, now: i64) -> PropInfo {
    let active = p.avail_hours <= 0 || p.obtained_at == 0 || p.obtained_at + i64::from(p.avail_hours) * 3600 > now;
    let hours = if p.avail_hours <= 0 {
        let age = if p.obtained_at > 0 { (now - p.obtained_at).max(0) } else { 0 };
        (PERMANENT_DISPLAY_HOURS + (age + 3599) / 3600).min(i64::from(i32::MAX)) as i32
    } else {
        p.avail_hours
    };
    PropInfo {
        uin: u64::from(ids.session_uin),
        gid: ids.to_wire(p.gid),
        item_id: p.item_id,
        res_flag: 0,
        stack_num: 1,
        obtain_time: p.obtained_at,
        validity: i32::from(active),
        durability: p.durability,
        durability_max: p.durability_max,
        owner_gid: ids.to_wire(p.owner_gid),
        location: p.location,
        availability_hour: hours,
        use_hour: 0,
        gain_type: p.gain_type,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gid_projection_matches_python_selftest() {
        let ids = GidSpace { template_uin: 10001, session_uin: 10002 };
        let canonical_role = (10001u64 << 32) | 1;
        assert_eq!(ids.to_wire(canonical_role), (10002u64 << 32) | 1);
        assert_eq!(ids.to_canonical((10002u64 << 32) | 1), canonical_role);
        assert_eq!(ids.to_wire(1), 1);
        assert_eq!(ids.to_canonical(1), 1);
    }

    #[test]
    fn permanent_display_hours() {
        let p = Prop {
            gid: 1,
            item_id: 1,
            owner_gid: 0,
            location: 12,
            durability: 0,
            durability_max: 0,
            avail_hours: -1,
            validity: 1,
            gain_type: 1,
            obtained_at: 1000,
            expires_at: 0,
        };
        let info = to_prop_info(&p, GidSpace { template_uin: 10001, session_uin: 10001 }, 1000 + 3601);
        assert_eq!(info.availability_hour, 1_752_002);
        assert_eq!(info.validity, 1);
    }
}
