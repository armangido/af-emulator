//! PH A008. Storage means null owner. A location is a socket within an
//! owner, reused on the next equip (TGOnlinePlayerData.PlayerPropInfo).
//! GfxMovie_AvatarRoom.OnEquipPropComplete handles PROPTYPEMISMATCH specially.
//! Remaining failure selections, legacy recovery and expiry fallback are
//! inferred from the corresponding metalib names and client preconditions.

use crate::{GidSpace, PlayerState, Prop};
use af_catalog::{Bind, Catalog, Item};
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
    fn ok(effective: PropOperation, changed: bool, action: impl Into<String>) -> Self {
        Self { result: err::ZONE_SUCC, effective, action: action.into(), changed }
    }
    fn fail(effective: PropOperation, result: u16, action: impl Into<String>) -> Self {
        Self { result, effective, action: action.into(), changed: false }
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

    pub fn bag_gids(&self) -> Vec<u64> {
        self.state.props.iter().filter(|p| self.catalog.is_bag(p.item_id)).map(|p| p.gid).collect()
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
        self.state.current_bag_gid = chosen;
        changes
    }

    // TGame TakeOffProp 0x153fd13 clears only OwnerPropId. The next equip
    // reads LocationInOwner again, including on previously displaced roles.
    fn to_storage(p: &mut Prop) {
        p.owner_gid = 0;
    }

    /// Repair rows written by older releases before publishing A006. Keep both
    /// camps mounted, with exactly one current GID for A005. Fallback preference
    /// after expiry is inferred (mounted role first, then lowest owned GID).
    pub fn normalize(&mut self) {
        self.set_current_bag(None);
        let current = self
            .state
            .props
            .iter()
            .filter(|p| self.catalog.is_role(p.item_id))
            .min_by_key(|p| (p.gid != self.state.current_role_gid, p.owner_gid != ROOT_OWNER, p.gid))
            .map_or(0, |p| p.gid);
        self.state.current_role_gid = current;
        let mut mounts = std::collections::HashMap::new();
        for p in &mut self.state.props {
            let Some(item) = self.catalog.item(p.item_id) else { continue };
            if p.location == location::BAG || item.bind() == Some(Bind::Role) {
                p.location = item.slot();
            }
            // The previous MainShowType test misclassified FIT_Badge as a
            // socket. GetCharInfo checks IsEquipedToRoot for this item.
            if p.gid == current || (item.bind() == Some(Bind::Function) && item.slot() == location::BADGE && !p.in_storage()) {
                p.owner_gid = ROOT_OWNER;
            }
            if p.owner_gid != 0 && p.location != location::NULL && item.bind() != Some(Bind::Skill) {
                // Older servers left default hair and the selected socket mounted
                // together. Prefer the selected non-default on a collision.
                let rank = (p.gid == current, !item.default_item, p.gid);
                let best = mounts.entry((p.owner_gid, p.location)).or_insert(rank);
                *best = (*best).max(rank);
            }
        }
        for p in &mut self.state.props {
            if let Some(&(_, _, gid)) = mounts.get(&(p.owner_gid, p.location))
                && gid != p.gid
                && self.catalog.item(p.item_id).is_some_and(|i| i.bind() != Some(Bind::Skill))
            {
                Self::to_storage(p);
            }
        }
    }

    /// Canonical GIDs. Check expiry here too, between periodic server sweeps.
    pub fn apply(&mut self, op: PropOperation, now: i64) -> OpOutcome {
        let mut op = op;
        // TGUI_BagContent.OnTakeOffWeapon requests a default melee replacement.
        // Inferred fallback for a missing default (empty QueryPropInfo yields zero).
        if op.operation == prop_op::EQUIP
            && op.subject_gid == 0
            && op.location == location::MAIN
            && self.valid_target(op.target_gid, Bind::Package, now)
            && let Some(melee) = self.state.props.iter().find(|p| {
                p.owner_gid == op.target_gid
                    && p.location == location::NEAR
                    && self.catalog.item(p.item_id).is_some_and(|i| i.bind() == Some(Bind::Weapon))
            })
        {
            op = PropOperation { operation: prop_op::TAKEOFF, subject_gid: melee.gid, target_gid: 0, location: location::NEAR };
        }

        let Some(subject) = self.state.prop(op.subject_gid).filter(|p| !p.is_expired(now)) else {
            return OpOutcome::fail(op, err::ZONE_FAIL_BADPROPGID, "unknown or expired prop");
        };
        let Some(item) = self.catalog.item(subject.item_id) else {
            return OpOutcome::fail(op, err::ZONE_FAIL_PROPTYPEMISMATCH, "missing item");
        };
        match op.operation {
            prop_op::EQUIP => self.equip(op, item, now),
            prop_op::TAKEOFF => {
                if !item.can_unequip || matches!(item.bind(), Some(Bind::Package | Bind::Role)) {
                    return OpOutcome::fail(op, err::ZONE_FAIL_CANNOTTAKEOFF, "takeoff forbidden");
                }
                let was_mounted = !subject.in_storage();
                Self::to_storage(self.state.prop_mut(op.subject_gid).unwrap());
                OpOutcome::ok(op, was_mounted, "takeoff")
            }
            prop_op::DROP => {
                // TGUI_ItemList.UpdateItemDataInfo hides Remove on mounted items.
                if !subject.in_storage() || !item.droppable || matches!(item.bind(), Some(Bind::Package | Bind::Role)) {
                    return OpOutcome::fail(op, err::ZONE_FAIL_PROPCANNOTDROP, "drop forbidden");
                }
                self.remove_tree(&[op.subject_gid]);
                OpOutcome::ok(op, true, "drop")
            }
            _ => OpOutcome::fail(op, err::ZONE_FAIL_PARAM_ERROR, "unknown operation"),
        }
    }

    fn valid_target(&self, gid: u64, kind: Bind, now: i64) -> bool {
        self.state
            .prop(gid)
            .is_some_and(|p| !p.is_expired(now) && self.catalog.item(p.item_id).and_then(Item::bind) == Some(kind))
    }

    // TGAvatarChar_Data.GetCharInfo tests ownership of FIT_SkillGrid (5) and
    // FIT_BagExtended (7), including unmounted items (TGResManager.EFunctionItemType).
    fn has_extension(&self, subtype: u8, now: i64) -> bool {
        self.state.props.iter().any(|p| {
            !p.is_expired(now)
                && self.catalog.item(p.item_id).is_some_and(|i| i.bind() == Some(Bind::Function) && i.subtype() == Some(subtype))
        })
    }

    fn equip(&mut self, mut op: PropOperation, item: &Item, now: i64) -> OpOutcome {
        let mismatch = || OpOutcome::fail(op, err::ZONE_FAIL_PROPTYPEMISMATCH, "owner or location mismatch");
        let owner = op.target_gid;
        let slot = item.slot();
        let kind = item.bind();
        // Compatibility with old storage rows (12 for the roles in run 9).
        // A role must never occupy the bag mount, even on such a request.
        let legacy = op.location == location::BAG;
        let mut destination = slot;
        match kind {
            // GfxMovie_Avatar.OnAvatarChangeRole, TGame 0x154d1e0:
            // same camp displaces current, opposite camp keeps the other role.
            Some(Bind::Role) => {
                if owner != ROOT_OWNER || !self.catalog.is_role(item.id) {
                    return OpOutcome::fail(op, err::ZONE_FAIL_INVALID_ROLE, "invalid role mount");
                }
                if !legacy && op.location != slot {
                    return mismatch();
                }
            }
            // GfxMovie_BagList.OnChangeBag sends literal owner 1.
            Some(Bind::Package) => {
                if owner != ROOT_OWNER || !self.catalog.is_bag(item.id) || op.location != slot {
                    return mismatch();
                }
            }
            // GfxMovie_AvatarRoom.OnEquipItem / TGOnlineShopData.IsEquipCommodity.
            Some(Bind::Skin | Bind::Socket) => {
                if !self.valid_target(owner, Bind::Role, now) || op.location != slot {
                    return mismatch();
                }
                let role = self.state.prop(owner).unwrap();
                if item.family().is_none() || item.family() != self.catalog.item(role.item_id).and_then(Item::subtype) {
                    return mismatch();
                }
            }
            Some(Bind::Function) => {
                // TGResManager.EFunctionItemType. Clip extensions have
                // bCanUnequip and NULL location, so several can coexist.
                // OnEquipItem routes use-only items through separate requests.
                if owner != ROOT_OWNER || (slot < 0 && !item.can_unequip) || op.location != slot {
                    return mismatch();
                }
            }
            Some(Bind::Weapon) => {
                if !self.valid_target(owner, Bind::Package, now) {
                    return mismatch();
                }
                if (3..=5).contains(&slot) {
                    // OnGetThrowWeaponLocation and EquipCommodityToBag use 3
                    // without extension, else reuse the same kind or first free.
                    destination = self.throw_slot(owner, item, now);
                    if op.location != destination {
                        return mismatch();
                    }
                } else if !(0..=2).contains(&slot) || (!legacy && op.location != slot) {
                    return mismatch();
                }
            }
            Some(Bind::Skill) => {
                if !self.valid_target(owner, Bind::Package, now) || op.location != slot {
                    return mismatch();
                }
                // OnEquipSkill checks grid budget. UpdateSkillListByBag shows
                // EquipLevel for unowned skills only (including chest unlocks).
                let used: u32 = self
                    .state
                    .props
                    .iter()
                    .filter(|p| p.owner_gid == owner && p.gid != op.subject_gid && !p.is_expired(now))
                    .filter_map(|p| self.catalog.item(p.item_id))
                    .filter(|i| i.bind() == Some(Bind::Skill))
                    .map(|i| u32::from(i.grid_cost()))
                    .sum();
                if used + u32::from(item.grid_cost()) > 3 + u32::from(self.has_extension(5, now)) {
                    return OpOutcome::fail(op, err::ZONE_FAIL_SKILLGRIDLIMIT, "skill grid full");
                }
            }
            _ => return mismatch(),
        }
        op.location = destination;
        // EquipWithProp 0x154d039..0x154d178 clears every matching
        // (owner,location) except 0xff. Skill path 0x153fbc0 skips eviction.
        let mut changed = false;
        if destination != location::NULL && kind != Some(Bind::Skill) {
            for p in &mut self.state.props {
                if p.owner_gid == owner && p.location == destination && p.gid != op.subject_gid {
                    Self::to_storage(p);
                    changed = true;
                }
            }
        }
        let p = self.state.prop_mut(op.subject_gid).unwrap();
        changed |= (p.owner_gid, p.location) != (owner, destination);
        (p.owner_gid, p.location) = (owner, destination);
        if kind == Some(Bind::Role) {
            changed |= self.state.current_role_gid != op.subject_gid;
            self.state.current_role_gid = op.subject_gid;
        } else if kind == Some(Bind::Package) {
            changed |= self.state.current_bag_gid != op.subject_gid;
            self.state.current_bag_gid = op.subject_gid;
        }
        OpOutcome::ok(op, changed, format!("equip item={} slot={destination}", item.id))
    }

    fn throw_slot(&self, bag: u64, item: &Item, now: i64) -> i8 {
        if !self.has_extension(7, now) {
            return 3;
        }
        let mut free = [true; 3];
        for p in &self.state.props {
            if p.owner_gid != bag || !(3..=5).contains(&p.location) || p.is_expired(now) {
                continue;
            }
            if self.catalog.item(p.item_id).is_some_and(|i| i.location == item.location) {
                return p.location;
            }
            free[(p.location - 3) as usize] = false;
        }
        free.iter().position(|&f| f).map_or(3, |i| 3 + i as i8)
    }

    /// Backpack contents and independent sockets outlive their owner (inferred).
    /// Skin and default socket children belong to the character bundle.
    pub fn remove_tree(&mut self, roots: &[u64]) -> Vec<Prop> {
        for p in &mut self.state.props {
            if roots.contains(&p.owner_gid)
                && !roots.contains(&p.gid)
                && !self
                    .catalog
                    .item(p.item_id)
                    .is_some_and(|i| i.bind() == Some(Bind::Skin) || (i.bind() == Some(Bind::Socket) && i.default_item))
            {
                Self::to_storage(p);
            }
        }
        let mut gone: Vec<u64> = roots.to_vec();
        loop {
            let more: Vec<u64> = self
                .state
                .props
                .iter()
                .filter(|p| gone.contains(&p.owner_gid) && !gone.contains(&p.gid) && p.gid != 0)
                .map(|p| p.gid)
                .collect();
            if more.is_empty() {
                break;
            }
            gone.extend(more);
        }
        let (removed, kept): (Vec<Prop>, Vec<Prop>) =
            std::mem::take(&mut self.state.props).into_iter().partition(|p| gone.contains(&p.gid));
        self.state.props = kept;
        self.normalize();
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

/// GfxMovie_AvatarRoom.DropItem rounds the GP preview up.
/// TGUI_ItemList.UpdateItemDataInfo skips timed items.
/// TGOnlineLocalPlayerData.GetCurrentRepairPriceValue returns zero for free repair.
pub fn drop_gp(p: &Prop, item: &Item) -> u32 {
    if item.repair_type == 0 || item.repair_price <= 0 {
        return 0;
    }
    let price = item.repair_price as f32;
    match item.consume_type {
        0 => (0.25 * price).ceil() as u32,
        2 if p.durability_max > 0 => {
            (p.durability.clamp(0, p.durability_max) as f32 * 0.25 / p.durability_max as f32 * price).ceil() as u32
        }
        _ => 0,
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
RawItemDatas=(nItemID = 100600,ResID1=1905262592,ResID2=65536,Location = 10,MainShowType = 1,bCanUnequip = false)\n\
RawItemDatas=(nItemID = 100458,ResID1=1901068288,ResID2=65536,Location = 10,MainShowType = 1,bCanUnequip = false)\n\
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
RawItemDatas=(nItemID = 100602,ResID1=268435456,ResID2=1639441,bDefaultItem=true,Location = 0,MainShowType = 1,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 100609,ResID1=268435456,ResID2=1638721,Location = 0,MainShowType = 1,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 100049,ResID1=1677721600,ResID2=131073,Location = -1,MainShowType = 3)\n";
        let comms = b"\
RawCommodityDatas=(nCommodityID=200001, sItemName=\"M4A1\", sCommodityType=\"GP\", nPriceArray=(18750), nAvailPreiodArray=(-1), nItemIDArray=(100001))\n\
RawCommodityDatas=(nCommodityID=200002, sItemName=\"AK47-R\", sCommodityType=\"MP\", nPriceArray=(750,1500,4500), nAvailPreiodArray=(72,168,720), nItemIDArray=(100002))\n\
RawCommodityDatas=(nCommodityID=200482, sItemName=\"QBS09\", sCommodityType=\"TP\", nPriceArray=(5,9), nAvailPreiodArray=(24,168), nItemIDArray=(100497))\n\
RawCommodityDatas=(nCommodityID=200593, sItemName=\"Sofia\", sCommodityType=\"TP\", nPriceArray=(100), nAvailPreiodArray=(-1), nItemIDArray=(100600,300121,300122,100602))\n\
RawCommodityDatas=(nCommodityID=200594, sItemName=\"Phantom\", sCommodityType=\"TP\", nPriceArray=(100), nAvailPreiodArray=(168), nItemIDArray=(100458))\n\
RawCommodityDatas=(nCommodityID=200063, sItemName=\"Backpack 2\", sCommodityType=\"GP\", nPriceArray=(500), nAvailPreiodArray=(-1), nItemIDArray=(100063))\n\
RawCommodityDatas=(nCommodityID=200075, sItemName=\"Goggles\", sCommodityType=\"TP\", nPriceArray=(10), nAvailPreiodArray=(168), nItemIDArray=(100609))\n";
        Catalog::from_plaintext(items, comms).unwrap()
    }

    pub fn player(cat: &Catalog) -> PlayerState {
        starter::new_player(T, T, Wallet { ap: 1000, gp: 100_000, mp: 10_000 }, -1, 1_000, |i| {
            cat.item(i).map_or(0, |x| x.durable_max)
        })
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
        let out = inv.apply(op(prop_op::TAKEOFF, primary, 0, 0), 1000);
        assert_eq!(out.result, err::ZONE_SUCC);
        assert!(inv.state.prop(primary).unwrap().in_storage());
        let out = inv.apply(op(prop_op::EQUIP, primary, bag1, location::BAG), 1000);
        assert_eq!((out.effective.target_gid, out.effective.location), (bag1, location::MAIN));
        let p = inv.state.prop(primary).unwrap();
        assert_eq!((p.owner_gid, p.location), (bag1, location::MAIN));
    }

    #[test]
    fn equipping_into_occupied_slot_moves_old_item_to_storage() {
        let cat = catalog();
        let mut st = player(&cat);
        let bag1 = starter_gid(T, 2);
        st.props.push(Prop {
            gid: starter_gid(T, 0x100),
            item_id: 100001,
            owner_gid: 0,
            location: location::BAG,
            durability: 2160,
            durability_max: 2160,
            avail_hours: -1,
            validity: -1,
            stack: 1,
            gain_type: 1,
            obtained_at: 0,
            expires_at: 0,
        });
        let mut inv = Inventory::new(&mut st, &cat);
        inv.apply(op(prop_op::EQUIP, starter_gid(T, 0x100), bag1, location::BAG), 1000);
        assert!(inv.state.prop(starter_gid(T, 4)).unwrap().in_storage());
        assert_eq!(inv.state.prop(starter_gid(T, 0x100)).unwrap().location, location::MAIN);
    }

    #[test]
    fn bag_selection_is_exclusive() {
        let cat = catalog();
        let mut st = player(&cat);
        let (bag1, bag2) = (starter_gid(T, 2), starter_gid(T, 3));
        let mut inv = Inventory::new(&mut st, &cat);
        let out = inv.apply(op(prop_op::EQUIP, bag2, ROOT_OWNER, location::BAG), 1000);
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
        let phantom = starter_gid(T, 0x100);
        st.props.push(Prop {
            gid: phantom,
            item_id: 100458,
            owner_gid: 0,
            location: location::BAG,
            durability: 0,
            durability_max: 0,
            avail_hours: -1,
            validity: -1,
            stack: 1,
            gain_type: 1,
            obtained_at: 0,
            expires_at: 0,
        });
        let mut inv = Inventory::new(&mut st, &cat);
        let out = inv.apply(op(prop_op::EQUIP, phantom, ROOT_OWNER, location::BAG), 1000);
        assert_eq!((out.effective.target_gid, out.effective.location), (ROOT_OWNER, location::ROLE1));
        assert!(inv.state.prop(starter_gid(T, 1)).unwrap().in_storage());
        assert_eq!(inv.state.current_role_gid, phantom);
    }

    #[test]
    fn role_and_bag_cannot_be_taken_off_or_dropped() {
        let cat = catalog();
        let mut st = player(&cat);
        let mut inv = Inventory::new(&mut st, &cat);
        assert_eq!(inv.apply(op(prop_op::TAKEOFF, starter_gid(T, 1), 0, 0), 1000).result, err::ZONE_FAIL_CANNOTTAKEOFF);
        assert_eq!(inv.apply(op(prop_op::DROP, starter_gid(T, 2), 0, 0), 1000).result, err::ZONE_FAIL_PROPCANNOTDROP);
        // QBS09 is bDroppable=false in the item library.
        assert_eq!(inv.apply(op(prop_op::DROP, starter_gid(T, 4), 0, 0), 1000).result, err::ZONE_FAIL_PROPCANNOTDROP);
    }

    #[test]
    fn null_subject_melee_remove() {
        let cat = catalog();
        let mut st = player(&cat);
        let bag1 = starter_gid(T, 2);
        let mut inv = Inventory::new(&mut st, &cat);
        let out = inv.apply(op(prop_op::EQUIP, 0, bag1, location::MAIN), 1000);
        assert_eq!(out.effective.operation, prop_op::TAKEOFF);
        assert_eq!(out.effective.subject_gid, starter_gid(T, 6));
        assert!(inv.state.prop(starter_gid(T, 6)).unwrap().in_storage());
    }

    #[test]
    fn socket_displaces_default_hair() {
        let cat = catalog();
        let mut st = player(&cat);
        let goggles = starter_gid(T, 0x100);
        st.props.push(Prop {
            gid: goggles,
            item_id: 100609,
            owner_gid: 0,
            location: location::BAG,
            durability: 0,
            durability_max: 0,
            avail_hours: -1,
            validity: -1,
            stack: 1,
            gain_type: 1,
            obtained_at: 0,
            expires_at: 0,
        });
        let mut inv = Inventory::new(&mut st, &cat);
        let out = inv.apply(op(prop_op::EQUIP, goggles, starter_gid(T, 1), 0), 1000);
        assert_eq!((out.effective.target_gid, out.effective.location), (starter_gid(T, 1), 0));
        assert!(inv.state.prop(starter_gid(T, 10)).unwrap().in_storage());
    }

    #[test]
    fn expiry_removes_bundle_and_keeps_bag_contents() {
        let cat = catalog();
        let mut st = player(&cat);
        let bag2 = starter_gid(T, 3);
        let gun = starter_gid(T, 0x100);
        st.props.push(Prop {
            gid: gun,
            item_id: 100001,
            owner_gid: bag2,
            location: 0,
            durability: 1,
            durability_max: 2160,
            avail_hours: -1,
            validity: -1,
            stack: 1,
            gain_type: 1,
            obtained_at: 0,
            expires_at: 0,
        });
        st.prop_mut(bag2).unwrap().expires_at = 500;
        let mut inv = Inventory::new(&mut st, &cat);
        let removed = inv.expire(1_000);
        assert_eq!(removed.iter().map(|p| p.gid).collect::<Vec<_>>(), vec![bag2]);
        assert!(inv.state.prop(gun).unwrap().in_storage());
        assert_eq!(inv.state.current_bag_gid, starter_gid(T, 2));
    }
}
