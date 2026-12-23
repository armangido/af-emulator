//! Equip / take off / drop (`C2ZN_ReqPropOperation` 0xA008) and expiry.
//!
//! Rules are ported from the live-tested Python handlers (`_v111_apply_prop_operation`,
//! `_v141_set_current_bag`, `_v173_apply_accessory_equip`, `_v143b_resolve_null_subject_unequip`,
//! `_v140_expire_due_items`) with slot and permission data read from the game's item library
//! instead of hard-coded item IDs:
//!
//! * the default slot comes from `RawItemDatas.Location`;
//! * `bCanUnequip = false` blocks take-off, `bDroppable = false` blocks drop;
//! * backpacks are Location 12 / MainShowType 2, characters Location 10/11,
//!   accessories MainShowType 1 at character sockets 0/1/2/7.

use crate::{GidSpace, PlayerState, Prop};
use af_catalog::Catalog;
use af_proto::PropOperation;
use af_proto::ids::{err, live::ROOT_OWNER, location, prop_op};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpOutcome {
    /// Result for ZN2C_ResPropOperation.
    pub result: u16,
    /// Authoritative operation (canonical GIDs) to echo back.
    pub effective: PropOperation,
    /// Human-readable log line.
    pub action: String,
    /// True when the state changed and must be saved.
    pub changed: bool,
}

impl OpOutcome {
    fn ok(effective: PropOperation, action: impl Into<String>) -> Self {
        Self { result: err::ZONE_SUCC, effective, action: action.into(), changed: true }
    }
    fn ack(effective: PropOperation, action: impl Into<String>) -> Self {
        Self { result: err::ZONE_SUCC, effective, action: action.into(), changed: false }
    }
    fn fail(effective: PropOperation, action: impl Into<String>) -> Self {
        Self { result: err::ZONE_FAIL, effective, action: action.into(), changed: false }
    }
}

pub struct Inventory<'a> {
    pub state: &'a mut PlayerState,
    pub catalog: &'a Catalog,
}

impl<'a> Inventory<'a> {
    pub fn new(state: &'a mut PlayerState, catalog: &'a Catalog) -> Self {
        Self { state, catalog }
    }

    fn catalog_slot(&self, item_id: i32) -> i32 {
        self.catalog.item(item_id).map_or(-1, |i| i.location)
    }

    pub fn bag_gids(&self) -> Vec<u64> {
        self.state.props.iter().filter(|p| self.catalog.is_bag(p.item_id)).map(|p| p.gid).collect()
    }

    fn role_gids(&self) -> Vec<u64> {
        self.state.props.iter().filter(|p| self.catalog.is_role(p.item_id)).map(|p| p.gid).collect()
    }

    /// Current backpack: persisted choice, else the single mounted bag, else the lowest GID.
    pub fn current_bag(&self) -> u64 {
        let bags = self.bag_gids();
        if bags.contains(&self.state.current_bag_gid) {
            return self.state.current_bag_gid;
        }
        let mounted: Vec<u64> =
            bags.iter().copied().filter(|g| self.state.prop(*g).is_some_and(|p| p.owner_gid == ROOT_OWNER)).collect();
        if mounted.len() == 1 {
            return mounted[0];
        }
        bags.into_iter().min().unwrap_or(0)
    }

    /// Mount exactly one backpack at the root (the client derives one DefaultBagIndex from it).
    /// Returns how many props changed.
    pub fn set_current_bag(&mut self, preferred: Option<u64>) -> usize {
        let bags = self.bag_gids();
        let chosen = match preferred {
            Some(g) if bags.contains(&g) => g,
            _ => self.current_bag(),
        };
        let mut changes = 0;
        for g in bags {
            let want = if g == chosen { (ROOT_OWNER, location::BAG) } else { (0, location::BAG) };
            if let Some(p) = self.state.prop_mut(g)
                && (p.owner_gid, p.location) != want
            {
                (p.owner_gid, p.location) = want;
                changes += 1;
            }
        }
        if chosen != 0 {
            self.state.current_bag_gid = chosen;
        }
        changes
    }

    fn to_storage(p: &mut Prop) {
        p.owner_gid = 0;
        p.location = location::BAG;
    }

    /// Apply one prop operation. `op` must already be in canonical GIDs.
    pub fn apply(&mut self, op: PropOperation) -> OpOutcome {
        match op.operation {
            prop_op::EQUIP => self.equip(op),
            prop_op::TAKEOFF => self.takeoff(op),
            prop_op::DROP => self.drop_prop(op),
            other => OpOutcome::fail(op, format!("unknown operation {other}")),
        }
    }

    fn equip(&mut self, op: PropOperation) -> OpOutcome {
        let Some(subject) = self.state.prop(op.subject_gid).cloned() else {
            if op.subject_gid == 0
                && let Some(out) = self.null_subject_unequip(op)
            {
                return out;
            }
            // Python acknowledges unknown GIDs without changing anything.
            return OpOutcome::ack(op, "subject GID not owned (ACK only)");
        };
        let item_id = subject.item_id;

        // Character accessories mount on a character root, not in a backpack.
        if let Some(slot) = self.catalog.accessory_slot(item_id)
            && !self.catalog.is_bag(item_id)
        {
            return self.equip_accessory(op, &subject, slot);
        }

        // Characters: one per role slot, mounted at the literal root owner.
        if let Some(slot) = self.catalog.role_slot(item_id) {
            for p in self.state.props.iter_mut() {
                if p.gid != subject.gid && self.catalog.role_slot(p.item_id) == Some(slot) && p.owner_gid != 0 && p.location == slot {
                    Self::to_storage(p);
                }
            }
            let p = self.state.prop_mut(subject.gid).expect("subject exists");
            p.owner_gid = ROOT_OWNER;
            p.location = slot;
            self.state.current_role_gid = subject.gid;
            let eff = PropOperation { target_gid: ROOT_OWNER, location: slot, ..op };
            return OpOutcome::ok(eff, format!("role equip gid={:#018x} item={item_id} slot={slot:#04x}", subject.gid));
        }

        // Backpack selection is exclusive.
        if self.catalog.is_bag(item_id) {
            let changes = self.set_current_bag(Some(subject.gid));
            let eff = PropOperation { target_gid: ROOT_OWNER, location: location::BAG, ..op };
            return OpOutcome::ok(eff, format!("bag select current={:#018x} changes={changes}", subject.gid));
        }

        // Ordinary equipment into a backpack.
        let bags = self.bag_gids();
        let owner = if bags.contains(&op.target_gid) {
            op.target_gid
        } else if op.target_gid == 0 || op.target_gid == self.state.current_role_gid {
            self.current_bag()
        } else {
            op.target_gid
        };
        let mut loc = op.location;
        let catalog_slot = self.catalog_slot(item_id);
        if loc == location::BAG
            && (0..=i32::from(i8::MAX)).contains(&catalog_slot)
            && !matches!(catalog_slot as i8, location::ROLE1 | location::ROLE2 | location::BAG)
        {
            // A generic "put in bag" request goes to the item's own socket.
            loc = catalog_slot as i8;
        }
        if loc != location::BAG {
            for p in self.state.props.iter_mut() {
                if p.gid != subject.gid && p.owner_gid == owner && p.location == loc {
                    Self::to_storage(p);
                }
            }
        }
        let p = self.state.prop_mut(subject.gid).expect("subject exists");
        p.owner_gid = owner;
        p.location = loc;
        let eff = PropOperation { target_gid: owner, location: loc, ..op };
        OpOutcome::ok(eff, format!("equip item={item_id} owner={owner:#018x} req_loc={:#04x} stored_loc={loc:#04x}", op.location))
    }

    fn equip_accessory(&mut self, op: PropOperation, subject: &Prop, slot: i8) -> OpOutcome {
        let roles = self.role_gids();
        let owner = if roles.contains(&op.target_gid) { op.target_gid } else { self.state.current_role_gid };
        if !roles.contains(&owner) {
            let eff = PropOperation { target_gid: subject.owner_gid, location: subject.location, ..op };
            return OpOutcome::ack(eff, "accessory equip ignored: no owned character");
        }
        let subject_is_part = self.is_bundle_part(subject);
        let parts: Vec<bool> = self.state.props.iter().map(|p| self.is_bundle_part(p)).collect();
        for (p, is_part) in self.state.props.iter_mut().zip(parts) {
            if p.gid == subject.gid || p.owner_gid != owner || p.location != slot {
                continue;
            }
            // Bundled appearance parts stay; only standalone accessories replace each other.
            if subject_is_part || is_part {
                continue;
            }
            Self::to_storage(p);
        }
        let p = self.state.prop_mut(subject.gid).expect("subject exists");
        p.owner_gid = owner;
        p.location = slot;
        let eff = PropOperation { target_gid: owner, location: slot, ..op };
        OpOutcome::ok(eff, format!("accessory equip item={} character={owner:#018x} slot={slot:#04x}", subject.item_id))
    }

    /// A character's own bundled appearance part (catalog commodity bundle, no durability).
    fn is_bundle_part(&self, p: &Prop) -> bool {
        p.durability_max == 0
            && self.state.prop(p.owner_gid).is_some_and(|owner| self.catalog.is_role(owner.item_id))
            && self.catalog.commodities.values().any(|c| {
                c.item_ids.contains(&p.item_id) && c.item_ids.iter().any(|i| self.catalog.is_role(*i))
            })
    }

    /// Stock PH sends the melee/side-arm "Remove" click as EQUIP(subject=0, target=bag, loc=slot).
    fn null_subject_unequip(&mut self, op: PropOperation) -> Option<OpOutcome> {
        let bag = op.target_gid;
        if !self.bag_gids().contains(&bag) {
            return None;
        }
        let slot = match op.location {
            location::MAIN => location::NEAR, // live capture: melee remove arrives as loc 0
            l @ (location::ASSIST | location::NEAR | location::ARMET) => l,
            _ => return None,
        };
        let pick = |legacy: bool| {
            self.state
                .props
                .iter()
                .filter(|p| p.owner_gid == bag && self.catalog_slot(p.item_id) == i32::from(slot))
                .filter(|p| if legacy { p.location == location::BAG } else { p.location == slot })
                .map(|p| p.gid)
                .min()
        };
        let gid = pick(false).or_else(|| pick(true))?;
        let p = self.state.prop_mut(gid)?;
        Self::to_storage(p);
        let eff = PropOperation { operation: prop_op::TAKEOFF, subject_gid: gid, target_gid: 0, location: location::BAG };
        Some(OpOutcome::ok(eff, format!("null-subject remove -> takeoff gid={gid:#018x} slot={slot:#04x}")))
    }

    fn takeoff(&mut self, op: PropOperation) -> OpOutcome {
        let Some(item_id) = self.state.prop(op.subject_gid).map(|p| p.item_id) else {
            return OpOutcome::ack(op, "subject GID not owned (ACK only)");
        };
        if self.catalog.item(item_id).is_some_and(|i| !i.can_unequip) {
            let p = self.state.prop(op.subject_gid).expect("exists");
            let eff = PropOperation { target_gid: p.owner_gid, location: p.location, ..op };
            return OpOutcome::fail(eff, format!("takeoff refused: item {item_id} has bCanUnequip=false"));
        }
        let p = self.state.prop_mut(op.subject_gid).expect("exists");
        Self::to_storage(p);
        let eff = PropOperation { target_gid: 0, location: location::BAG, ..op };
        OpOutcome::ok(eff, "takeoff -> storage")
    }

    fn drop_prop(&mut self, op: PropOperation) -> OpOutcome {
        let Some(item_id) = self.state.prop(op.subject_gid).map(|p| p.item_id) else {
            return OpOutcome::ack(op, "subject GID not owned (ACK only)");
        };
        if self.catalog.is_role(item_id) || self.catalog.is_bag(item_id) {
            return OpOutcome::fail(op, "drop refused for character/backpack root");
        }
        if self.catalog.item(item_id).is_some_and(|i| !i.droppable) {
            return OpOutcome::fail(op, format!("drop refused: item {item_id} has bDroppable=false"));
        }
        let removed = self.remove_tree(&[op.subject_gid]);
        OpOutcome::ok(op, format!("drop removed {} prop(s)", removed.len()))
    }

    /// Remove props and everything they own, after detaching backpack contents to storage.
    pub fn remove_tree(&mut self, roots: &[u64]) -> Vec<Prop> {
        let bags: Vec<u64> = roots.iter().copied().filter(|g| self.state.prop(*g).is_some_and(|p| self.catalog.is_bag(p.item_id))).collect();
        for p in self.state.props.iter_mut() {
            if bags.contains(&p.owner_gid) && !roots.contains(&p.gid) {
                Self::to_storage(p);
            }
        }
        let mut gone: Vec<u64> = roots.to_vec();
        loop {
            let more: Vec<u64> =
                self.state.props.iter().filter(|p| gone.contains(&p.owner_gid) && !gone.contains(&p.gid) && p.gid != 0).map(|p| p.gid).collect();
            if more.is_empty() {
                break;
            }
            gone.extend(more);
        }
        let (removed, kept): (Vec<Prop>, Vec<Prop>) = std::mem::take(&mut self.state.props).into_iter().partition(|p| gone.contains(&p.gid));
        self.state.props = kept;
        if gone.contains(&self.state.current_role_gid) {
            self.state.current_role_gid = self.role_gids().into_iter().min().unwrap_or(0);
        }
        self.set_current_bag(Some(self.state.current_bag_gid));
        removed
    }

    /// Remove expired props (backpack contents survive in storage). Returns what was removed.
    pub fn expire(&mut self, now: i64) -> Vec<Prop> {
        let due: Vec<u64> = self.state.props.iter().filter(|p| p.gid != 0 && p.is_expired(now)).map(|p| p.gid).collect();
        if due.is_empty() {
            return Vec::new();
        }
        self.remove_tree(&due)
    }
}

/// Convert a wire operation into canonical GIDs.
pub fn canonical_op(op: PropOperation, ids: GidSpace) -> PropOperation {
    PropOperation { subject_gid: ids.to_canonical(op.subject_gid), target_gid: ids.to_canonical(op.target_gid), ..op }
}

/// Convert a canonical operation back onto the wire.
pub fn wire_op(op: PropOperation, ids: GidSpace) -> PropOperation {
    PropOperation { subject_gid: ids.to_wire(op.subject_gid), target_gid: ids.to_wire(op.target_gid), ..op }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::starter::{self, starter_gid};
    use crate::{Prop, Wallet};

    pub const T: u32 = 10001;

    pub fn catalog() -> Catalog {
        let items = b"\
RawItemDatas=(nItemID = 100600,Location = 10,MainShowType = 1,bCanUnequip = false)\n\
RawItemDatas=(nItemID = 100601,Location = 10,MainShowType = 1,bCanUnequip = false)\n\
RawItemDatas=(nItemID = 100026,Location = 12,MainShowType = 2,bCanUnequip = false)\n\
RawItemDatas=(nItemID = 100063,Location = 12,MainShowType = 2,bCanUnequip = false)\n\
RawItemDatas=(nItemID = 100497,Location = 0,MainShowType = 0,RepairType = 1,nRepairPrice = 200482,bCanUnequip = true,bDroppable = false)\n\
RawItemDatas=(nItemID = 100001,Location = 0,MainShowType = 0,RepairType = 2,nRepairPrice = 11250,DurableMax = 2160,bCanUnequip = true,bDroppable = true)\n\
RawItemDatas=(nItemID = 100002,Location = 0,MainShowType = 0,RepairType = 4,nRepairPrice = 200002,bCanUnequip = true,bDroppable = false)\n\
RawItemDatas=(nItemID = 100009,Location = 1,MainShowType = 0,RepairType = 2,nRepairPrice = 6300,DurableMax = 2160,bCanUnequip = true,bDroppable = true)\n\
RawItemDatas=(nItemID = 100058,Location = 2,MainShowType = 0,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 100010,Location = 3,MainShowType = 0,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 300121,Location = -1)\n\
RawItemDatas=(nItemID = 300122,Location = -1)\n\
RawItemDatas=(nItemID = 100602,Location = 0,MainShowType = 1,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 100017,Location = 0,MainShowType = 1,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 100049,Location = 8,MainShowType = 2)\n";
        let comms = b"\
RawCommodityDatas=(nCommodityID=200001, sItemName=\"M4A1\", sCommodityType=\"GP\", nPriceArray=(18750), nAvailPreiodArray=(-1), nItemIDArray=(100001))\n\
RawCommodityDatas=(nCommodityID=200002, sItemName=\"AK47-R\", sCommodityType=\"MP\", nPriceArray=(750,1500,4500), nAvailPreiodArray=(72,168,720), nItemIDArray=(100002))\n\
RawCommodityDatas=(nCommodityID=200482, sItemName=\"QBS09\", sCommodityType=\"TP\", nPriceArray=(5,9), nAvailPreiodArray=(24,168), nItemIDArray=(100497))\n\
RawCommodityDatas=(nCommodityID=200593, sItemName=\"Sofia\", sCommodityType=\"TP\", nPriceArray=(100), nAvailPreiodArray=(-1), nItemIDArray=(100600,300121,300122,100602))\n\
RawCommodityDatas=(nCommodityID=200594, sItemName=\"Claire\", sCommodityType=\"TP\", nPriceArray=(100), nAvailPreiodArray=(168), nItemIDArray=(100601))\n\
RawCommodityDatas=(nCommodityID=200063, sItemName=\"Backpack 2\", sCommodityType=\"GP\", nPriceArray=(500), nAvailPreiodArray=(-1), nItemIDArray=(100063))\n\
RawCommodityDatas=(nCommodityID=200075, sItemName=\"Goggles\", sCommodityType=\"TP\", nPriceArray=(10), nAvailPreiodArray=(168), nItemIDArray=(100017))\n";
        Catalog::from_plaintext(items, comms).unwrap()
    }

    pub fn player(cat: &Catalog) -> PlayerState {
        starter::new_player(T, T, Wallet { ap: 1000, gp: 100_000, mp: 10_000 }, -1, 1_000, |i| cat.item(i).map_or(0, |x| x.durable_max))
    }

    fn op(operation: i16, subject: u64, target: u64, loc: i8) -> PropOperation {
        PropOperation { operation, subject_gid: subject, target_gid: target, location: loc }
    }

    #[test]
    fn takeoff_then_generic_bag_equip_returns_to_canonical_slot() {
        let cat = catalog();
        let mut st = player(&cat);
        let primary = starter_gid(T, 4);
        let bag1 = starter_gid(T, 2);
        let mut inv = Inventory::new(&mut st, &cat);
        let out = inv.apply(op(prop_op::TAKEOFF, primary, 0, 0));
        assert_eq!(out.result, err::ZONE_SUCC);
        assert!(inv.state.prop(primary).unwrap().in_storage());
        let out = inv.apply(op(prop_op::EQUIP, primary, bag1, location::BAG));
        assert_eq!((out.effective.target_gid, out.effective.location), (bag1, location::MAIN));
        let p = inv.state.prop(primary).unwrap();
        assert_eq!((p.owner_gid, p.location), (bag1, location::MAIN));
    }

    #[test]
    fn equipping_into_occupied_slot_moves_old_item_to_storage() {
        let cat = catalog();
        let mut st = player(&cat);
        let bag1 = starter_gid(T, 2);
        st.props.push(Prop { gid: starter_gid(T, 0x100), item_id: 100001, owner_gid: 0, location: location::BAG, durability: 2160, durability_max: 2160, avail_hours: -1, validity: -1, gain_type: 1, obtained_at: 0, expires_at: 0 });
        let mut inv = Inventory::new(&mut st, &cat);
        inv.apply(op(prop_op::EQUIP, starter_gid(T, 0x100), bag1, location::BAG));
        assert!(inv.state.prop(starter_gid(T, 4)).unwrap().in_storage());
        assert_eq!(inv.state.prop(starter_gid(T, 0x100)).unwrap().location, location::MAIN);
    }

    #[test]
    fn bag_selection_is_exclusive() {
        let cat = catalog();
        let mut st = player(&cat);
        let (bag1, bag2) = (starter_gid(T, 2), starter_gid(T, 3));
        let mut inv = Inventory::new(&mut st, &cat);
        let out = inv.apply(op(prop_op::EQUIP, bag2, ROOT_OWNER, location::BAG));
        assert_eq!(out.effective.target_gid, ROOT_OWNER);
        assert_eq!(inv.state.prop(bag2).unwrap().owner_gid, ROOT_OWNER);
        assert_eq!(inv.state.prop(bag1).unwrap().owner_gid, 0);
        assert_eq!(inv.state.current_bag_gid, bag2);
        // Contents of Bag 1 stay in Bag 1.
        assert_eq!(inv.state.prop(starter_gid(T, 4)).unwrap().owner_gid, bag1);
    }

    #[test]
    fn role_equip_replaces_role_in_same_slot() {
        let cat = catalog();
        let mut st = player(&cat);
        let claire = starter_gid(T, 0x100);
        st.props.push(Prop { gid: claire, item_id: 100601, owner_gid: 0, location: location::BAG, durability: 0, durability_max: 0, avail_hours: -1, validity: -1, gain_type: 1, obtained_at: 0, expires_at: 0 });
        let mut inv = Inventory::new(&mut st, &cat);
        let out = inv.apply(op(prop_op::EQUIP, claire, 0, location::BAG));
        assert_eq!((out.effective.target_gid, out.effective.location), (ROOT_OWNER, location::ROLE1));
        assert!(inv.state.prop(starter_gid(T, 1)).unwrap().in_storage());
        assert_eq!(inv.state.current_role_gid, claire);
    }

    #[test]
    fn role_and_bag_cannot_be_taken_off_or_dropped() {
        let cat = catalog();
        let mut st = player(&cat);
        let mut inv = Inventory::new(&mut st, &cat);
        assert_eq!(inv.apply(op(prop_op::TAKEOFF, starter_gid(T, 1), 0, 0)).result, err::ZONE_FAIL);
        assert_eq!(inv.apply(op(prop_op::DROP, starter_gid(T, 2), 0, 0)).result, err::ZONE_FAIL);
        // QBS09 is bDroppable=false in the item library.
        assert_eq!(inv.apply(op(prop_op::DROP, starter_gid(T, 4), 0, 0)).result, err::ZONE_FAIL);
    }

    #[test]
    fn null_subject_melee_remove() {
        let cat = catalog();
        let mut st = player(&cat);
        let bag1 = starter_gid(T, 2);
        let mut inv = Inventory::new(&mut st, &cat);
        let out = inv.apply(op(prop_op::EQUIP, 0, bag1, location::MAIN));
        assert_eq!(out.effective.operation, prop_op::TAKEOFF);
        assert_eq!(out.effective.subject_gid, starter_gid(T, 6));
        assert!(inv.state.prop(starter_gid(T, 6)).unwrap().in_storage());
    }

    #[test]
    fn standalone_accessory_replaces_only_standalone_accessory() {
        let cat = catalog();
        let mut st = player(&cat);
        let goggles = starter_gid(T, 0x100);
        st.props.push(Prop { gid: goggles, item_id: 100017, owner_gid: 0, location: location::BAG, durability: 0, durability_max: 0, avail_hours: -1, validity: -1, gain_type: 1, obtained_at: 0, expires_at: 0 });
        let mut inv = Inventory::new(&mut st, &cat);
        let out = inv.apply(op(prop_op::EQUIP, goggles, 0, location::BAG));
        assert_eq!((out.effective.target_gid, out.effective.location), (starter_gid(T, 1), 0));
        // Sofia's bundled hair (same socket 0) stays mounted.
        assert_eq!(inv.state.prop(starter_gid(T, 10)).unwrap().owner_gid, starter_gid(T, 1));
    }

    #[test]
    fn expiry_removes_bundle_and_keeps_bag_contents() {
        let cat = catalog();
        let mut st = player(&cat);
        let bag2 = starter_gid(T, 3);
        let gun = starter_gid(T, 0x100);
        st.props.push(Prop { gid: gun, item_id: 100001, owner_gid: bag2, location: 0, durability: 1, durability_max: 2160, avail_hours: -1, validity: -1, gain_type: 1, obtained_at: 0, expires_at: 0 });
        st.prop_mut(bag2).unwrap().expires_at = 500;
        let mut inv = Inventory::new(&mut st, &cat);
        let removed = inv.expire(1_000);
        assert_eq!(removed.iter().map(|p| p.gid).collect::<Vec<_>>(), vec![bag2]);
        assert!(inv.state.prop(gun).unwrap().in_storage());
        assert_eq!(inv.state.current_bag_gid, starter_gid(T, 2));
    }
}
