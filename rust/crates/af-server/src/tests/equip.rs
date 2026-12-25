//! PH equipment regression cases. AF_EQUIP_CONFIG_DIR optionally runs
//! these against the installed catalog, always with an in-memory store.
use super::*;
use crate::lobby::Client;
use af_game::shop::build_commodity_props;
use af_proto::expiry::C2ZN_NtfPropExpire;
use af_proto::login::{NtfAntibotCliVer, NtfPlayerInfo};

fn setup() -> (ZoneService, ZoneSession) {
    let mut svc = service();
    if let Some(dir) = std::env::var_os("AF_EQUIP_CONFIG_DIR") {
        svc.catalog = Catalog::load_dir(std::path::Path::new(&dir)).unwrap();
    } else {
        // PH TGFPSItemLibrary rows, including a melee with SubShowType 1
        // and a function badge with MainShowType 1.
        let rows = b"\
RawItemDatas=(nItemID=100600,ResID1=1905262592,ResID2=65536,Location=10,bCanUnequip=false)\n\
RawItemDatas=(nItemID=100458,ResID1=1901068288,ResID2=65536,Location=10,bCanUnequip=false)\n\
RawItemDatas=(nItemID=100016,ResID1=1881145344,ResID2=0,Location=11,bCanUnequip=false)\n\
RawItemDatas=(nItemID=100602,ResID1=268435456,ResID2=1639441,Location=0,bDefaultItem=true)\n\
RawItemDatas=(nItemID=100609,ResID1=268435456,ResID2=1638721,Location=0)\n\
RawItemDatas=(nItemID=100460,ResID1=268435456,ResID2=1377073,Location=0,bDefaultItem=true)\n\
RawItemDatas=(nItemID=100530,ResID1=289406976,ResID2=1376961,Location=2,bDefaultItem=true)\n\
RawItemDatas=(nItemID=100042,ResID1=1346371584,ResID2=1,Location=7,MainShowType=1)\n\
RawItemDatas=(nItemID=100049,ResID1=1677721600,ResID2=131073,Location=-1,EquipLevel=1)\n\
RawItemDatas=(nItemID=100185,ResID1=1679032320,ResID2=65537,Location=-1,EquipLevel=5)\n\
RawItemDatas=(nItemID=100186,ResID1=1679294464,ResID2=65537,Location=-1,EquipLevel=5)\n\
RawItemDatas=(nItemID=100205,ResID1=1347420160,ResID2=1,Location=8)\n\
RawItemDatas=(nItemID=100143,ResID1=1349517312,ResID2=1,Location=18)\n\
RawItemDatas=(nItemID=100145,ResID1=1350565888,ResID2=65538,Location=-1,bCanUnequip=true)\n\
RawItemDatas=(nItemID=100146,ResID1=1350565888,ResID2=131075,Location=-1,bCanUnequip=true)\n\
RawItemDatas=(nItemID=100181,ResID1=1351614464,ResID2=1,Location=-1,bCanUnequip=false)\n\
RawItemDatas=(nItemID=100011,ResID1=637599744,ResID2=49,Location=4)\n\
RawItemDatas=(nItemID=100012,ResID1=637665280,ResID2=33,Location=5)\n\
RawItemDatas=(nItemID=110005,ResID1=605487105,ResID2=385,Location=2,SubShowType=1)\n\
RawItemDatas=(nItemID=100238,ResID1=541786112,ResID2=1217,Location=0)\n\
RawItemDatas=(nItemID=100001,ResID1=537133056,ResID2=81,Location=0,ConsumeType=2,RepairType=2,nRepairPrice=11250,DurableMax=2160,bDroppable=true)\n";
        svc.catalog.items.extend(Catalog::from_plaintext(rows, b"").unwrap().items);
    }
    let s = svc.open_session(10003).unwrap();
    (svc, s)
}

fn add(svc: &ZoneService, s: &mut ZoneSession, items: &[i32]) -> u64 {
    let added = build_commodity_props(&mut s.state, &svc.catalog, s.ids.template_uin, items, -1, NOW);
    let gid = added[0].gid;
    s.state.props.extend(added);
    gid
}

fn gid(n: u32) -> u64 {
    af_game::starter::starter_gid(10001, n)
}

fn request(
    svc: &mut ZoneService,
    s: &mut ZoneSession,
    operation: i16,
    subject: u64,
    target: u64,
    location: i8,
    result: u16,
) -> PropOperation {
    let before = s.state.clone();
    let op = PropOperation { operation, subject_gid: s.ids.to_wire(subject), target_gid: s.ids.to_wire(target), location };
    let frames = call(svc, s, &ReqPropOperation(op));
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].cmd, cmd::RES_PROPOPERATION);
    let res = ResPropOperation::from_bytes(&frames[0].body).unwrap();
    assert_eq!(res.result, result, "{op:?}");
    if result != err::ZONE_SUCC {
        assert_eq!(res.op, op);
        assert_eq!(s.state, before);
    }
    res.op
}

fn equip(svc: &mut ZoneService, s: &mut ZoneSession, subject: u64, target: u64, loc: i8) -> i8 {
    request(svc, s, prop_op::EQUIP, subject, target, loc, err::ZONE_SUCC).location
}

#[test]
fn logged_role_bag_weapon_switches_survive_ff05() {
    let (mut svc, mut s) = setup();
    let phantom = add(&svc, &mut s, &[100458, 100460, 100530]);
    assert_eq!(phantom, gid(0x100));
    let knife = add(&svc, &mut s, &[110005]);
    let gun = add(&svc, &mut s, &[100238]);
    svc.store.save_player(&s.state, &[], "replay-fixture").unwrap();
    assert_eq!(s.state.prop(phantom).unwrap().location, 10);
    assert_eq!(s.state.prop(gun).unwrap().location, 0);
    // All 31 A008 shapes in log order, mapped to one synthetic account.
    // Reopen SQLite between operations to check each persisted mount.
    let sofia = gid(1);
    let first = gid(2);
    let second = gid(3);
    let cases = [
        // run 1
        (sofia, 1, 10, 10),
        (sofia, 1, 10, 10),
        // run 2
        (sofia, 1, 10, 10),
        (knife, second, 2, 2),
        (second, 1, 12, 12),
        // run 3
        (sofia, 1, 10, 10),
        // run 9
        (sofia, 1, 10, 10),
        (phantom, 1, 12, 10),
        (second, 1, 12, 12),
        (first, 1, 12, 12),
        (phantom, 1, 10, 10),
        (sofia, 1, 12, 10),
        (second, 1, 12, 12),
        (first, 1, 12, 12),
        (second, 1, 12, 12),
        (first, 1, 12, 12),
        (second, 1, 12, 12),
        (phantom, 1, 10, 10),
        (sofia, 1, 12, 10),
        (phantom, 1, 10, 10),
        (sofia, 1, 12, 10),
        (phantom, 1, 10, 10),
        (sofia, 1, 12, 10),
        (phantom, 1, 10, 10),
        (sofia, 1, 10, 10),
        (gun, second, 0, 0),
        // run 10
        (sofia, 1, 10, 10),
        (phantom, 1, 10, 10),
        (first, 1, 12, 12),
        (second, 1, 12, 12),
        (first, 1, 12, 12),
    ];
    for (subject, owner, loc, expected) in cases {
        assert_eq!(equip(&mut svc, &mut s, subject, owner, loc), expected);
        let loaded = svc.open_session(s.state.uin).unwrap();
        assert_eq!(loaded.state, s.state);
        let p = loaded.state.prop(subject).unwrap();
        assert_eq!((p.owner_gid, p.location), (owner, expected));
        assert_eq!(loaded.state.prop(loaded.state.current_bag_gid).unwrap().owner_gid, 1);
        assert_eq!(loaded.state.prop(loaded.state.current_role_gid).unwrap().owner_gid, 1);
        s = loaded;
    }
    // Moving an already mounted item across bags displaces the old
    // occupant without swapping it to the source.
    equip(&mut svc, &mut s, second, 1, 12);
    equip(&mut svc, &mut s, gun, gid(2), 0);
    assert!(s.state.prop(gid(4)).unwrap().in_storage());
    equip(&mut svc, &mut s, gun, gid(3), 0);
    let other = add(&svc, &mut s, &[100016]);
    equip(&mut svc, &mut s, other, 1, 11);
    assert_eq!(s.state.prop(phantom).unwrap().owner_gid, 1);
    equip(&mut svc, &mut s, phantom, 1, 10);
    let mut client = Client::new(s.state.uin);
    client.session = Some(svc.open_session(client.uin).unwrap());
    assert_eq!(client.session.as_ref().unwrap().state, s.state);
    client.awaiting_ff05 = true;
    let frames = svc.handle_client(&mut client, &ClientFrame { seq: 1, frame: NtfAntibotCliVer(9060).frame().unwrap() }).unwrap();
    let profiles: Vec<_> = frames
        .iter()
        .filter(|f| f.cmd == NtfPlayerInfo::CMD)
        .map(|f| NtfPlayerInfo::from_bytes(&f.body).unwrap().info.cur_role_gid)
        .collect();
    assert_eq!(profiles, [s.ids.to_wire(phantom); 2]);
    let props: Vec<_> = frames
        .iter()
        .filter(|f| f.cmd == NtfPlayerProps::CMD)
        .flat_map(|f| NtfPlayerProps::from_bytes(&f.body).unwrap().props)
        .collect();
    for (id, owner, loc) in [
        (gid(1), 0, 10),
        (phantom, 1, 10),
        (other, 1, 11),
        (phantom + 1, phantom, 0),
        (phantom + 2, phantom, 2),
        (gid(2), 0, 12),
        (gid(3), 1, 12),
        (knife, gid(3), 2),
        (gun, gid(3), 0),
        (gid(4), 0, 0),
    ] {
        let p = props.iter().find(|p| p.gid == s.ids.to_wire(id)).unwrap();
        assert_eq!((p.owner_gid, p.location), (s.ids.to_wire(owner), loc));
    }
}

#[test]
fn family_default_replacement_badge_and_legacy_repair() {
    let (mut svc, mut s) = setup();
    let role = add(&svc, &mut s, &[100458, 100460]);
    let hair = add(&svc, &mut s, &[100609]);
    let badge = add(&svc, &mut s, &[100042]);
    request(&mut svc, &mut s, 0, hair, role, 0, err::ZONE_FAIL_PROPTYPEMISMATCH);
    equip(&mut svc, &mut s, role, 1, 10);
    equip(&mut svc, &mut s, hair, gid(1), 0);
    assert!(s.state.prop(gid(10)).unwrap().in_storage());
    assert_eq!(s.state.prop(role + 1).unwrap().owner_gid, role);
    equip(&mut svc, &mut s, badge, 1, 7);
    assert_eq!(s.state.prop(badge).unwrap().owner_gid, 1);
    s.state.prop_mut(badge).unwrap().owner_gid = role;
    s.state.prop_mut(gid(10)).unwrap().owner_gid = gid(1);
    for n in [1, 11] {
        s.state.prop_mut(gid(n)).unwrap().location = 12;
    }
    svc.store.save_player(&s.state, &[], "legacy").unwrap();
    let mut s = svc.open_session(10003).unwrap();
    assert_eq!(s.state.prop(gid(1)).unwrap().location, 10);
    assert_eq!(s.state.prop(gid(11)).unwrap().location, -1);
    assert_eq!(s.state.prop(badge).unwrap().owner_gid, 1);
    assert!(s.state.prop(gid(10)).unwrap().in_storage());
    assert_eq!(s.state, svc.store.load_player(10003).unwrap().unwrap());
    request(&mut svc, &mut s, 1, hair, 0, -1, err::ZONE_SUCC);
    assert_eq!(s.state.prop(hair).unwrap().location, 0);
    equip(&mut svc, &mut s, gid(10), gid(1), 0);
    assert_eq!(s.state.prop(gid(10)).unwrap().owner_gid, gid(1));
}

#[test]
fn skill_grids_and_extended_throw_slots() {
    let (mut svc, mut s) = setup();
    let bag = gid(2);
    let a = add(&svc, &mut s, &[100185]);
    let b = add(&svc, &mut s, &[100186]);
    equip(&mut svc, &mut s, gid(11), bag, -1);
    equip(&mut svc, &mut s, a, bag, -1);
    request(&mut svc, &mut s, 0, b, bag, -1, err::ZONE_FAIL_SKILLGRIDLIMIT);
    add(&svc, &mut s, &[100205]);
    equip(&mut svc, &mut s, b, bag, -1);
    let flash = add(&svc, &mut s, &[100011]);
    request(&mut svc, &mut s, 0, flash, bag, 4, err::ZONE_FAIL_PROPTYPEMISMATCH);
    equip(&mut svc, &mut s, flash, bag, 3);
    assert!(s.state.prop(gid(7)).unwrap().in_storage());
    add(&svc, &mut s, &[100143]);
    let smoke = add(&svc, &mut s, &[100012]);
    equip(&mut svc, &mut s, smoke, bag, 4);
    equip(&mut svc, &mut s, gid(7), bag, 5);
    let second = add(&svc, &mut s, &[100011]);
    equip(&mut svc, &mut s, second, bag, 3);
    assert!(s.state.prop(flash).unwrap().in_storage());
    let s = svc.open_session(10003).unwrap();
    for id in [a, b, gid(11), second, smoke, gid(7)] {
        assert_eq!(s.state.prop(id).unwrap().owner_gid, bag);
    }
}

#[test]
fn invalid_operations_never_change_the_saved_loadout() {
    let (mut svc, mut s) = setup();
    let before = s.state.clone();
    for (op, subject, target, slot, code) in [
        (0, gid(999), gid(2), 0, err::ZONE_FAIL_BADPROPGID),
        (0, gid(4), gid(1), 0, err::ZONE_FAIL_PROPTYPEMISMATCH),
        (0, gid(4), gid(3), 1, err::ZONE_FAIL_PROPTYPEMISMATCH),
        (0, gid(5), gid(999), 1, err::ZONE_FAIL_PROPTYPEMISMATCH),
        (0, gid(3), gid(2), 12, err::ZONE_FAIL_PROPTYPEMISMATCH),
        (0, gid(3), 1, 10, err::ZONE_FAIL_PROPTYPEMISMATCH),
        (0, gid(1), gid(2), 10, err::ZONE_FAIL_INVALID_ROLE),
        (0, gid(1), 1, 11, err::ZONE_FAIL_PROPTYPEMISMATCH),
        (0, gid(10), gid(2), 0, err::ZONE_FAIL_PROPTYPEMISMATCH),
        (0, gid(11), 1, -1, err::ZONE_FAIL_PROPTYPEMISMATCH),
        (1, gid(1), 0, -1, err::ZONE_FAIL_CANNOTTAKEOFF),
        (1, gid(2), 0, -1, err::ZONE_FAIL_CANNOTTAKEOFF),
        (1, gid(999), 0, -1, err::ZONE_FAIL_BADPROPGID),
        (2, gid(2), 0, -1, err::ZONE_FAIL_PROPCANNOTDROP),
        (3, gid(3), 1, 12, err::ZONE_FAIL_PARAM_ERROR),
    ] {
        request(&mut svc, &mut s, op, subject, target, slot, code);
    }
    let forged = ReqPropOperation(PropOperation { operation: 0, subject_gid: gid(3), target_gid: 1, location: 12 });
    let frames = call(&mut svc, &mut s, &forged);
    assert_eq!(ResPropOperation::from_bytes(&frames[0].body).unwrap().result, err::ZONE_FAIL_BADPROPGID);
    assert_eq!(s.state, before);
    assert_eq!(svc.store.load_player(10003).unwrap().unwrap(), before);
}

#[test]
fn expiry_between_ticks_refuses_stale_items_and_republishes_fallbacks() {
    let (mut svc, mut s) = setup();
    let role = add(&svc, &mut s, &[100458, 100460]);
    equip(&mut svc, &mut s, role, 1, 10);
    let hint = C2ZN_NtfPropExpire { count: 1, prop_gid_lst: vec![s.ids.to_wire(gid(1))] };
    assert!(call(&mut svc, &mut s, &hint).is_empty());
    for id in [role, gid(2)] {
        s.state.prop_mut(id).unwrap().expires_at = NOW;
    }
    request(&mut svc, &mut s, 0, role, 1, 10, err::ZONE_FAIL_BADPROPGID);
    request(&mut svc, &mut s, 0, gid(5), gid(2), 1, err::ZONE_FAIL_PROPTYPEMISMATCH);
    let frames = call(&mut svc, &mut s, &hint);
    assert_eq!(frames.last().unwrap().cmd, NtfPlayerInfo::CMD);
    assert_eq!(NtfPlayerInfo::from_bytes(&frames.last().unwrap().body).unwrap().info.cur_role_gid, s.ids.to_wire(gid(1)));
    let updates: Vec<_> = frames
        .iter()
        .filter(|f| f.cmd == cmd::NTF_UPDATEPLAYERPROPERTY)
        .flat_map(|f| NtfUpdatePlayerProperty::from_bytes(&f.body).unwrap().props)
        .collect();
    for id in [role, role + 1, gid(2)] {
        assert!(s.state.prop(id).is_none());
        assert!(updates.iter().any(|u| u.op_type == update_op::DEL && u.prop.gid == s.ids.to_wire(id)));
    }
    assert_eq!(s.state.current_bag_gid, gid(3));
    for id in [gid(1), gid(3)] {
        assert!(
            updates.iter().any(|u| u.op_type == update_op::MOD_EQUIP && u.prop.gid == s.ids.to_wire(id) && u.prop.owner_gid == 1)
        );
    }
    assert!(s.state.prop(gid(5)).unwrap().in_storage());
    assert_eq!(s.state.prop(gid(5)).unwrap().location, 1);
    assert_eq!(svc.open_session(10003).unwrap().state, s.state);
}

#[test]
fn takeoff_and_drop_credit_once() {
    let (mut svc, mut s) = setup();
    let gun = add(&svc, &mut s, &[100001]);
    s.state.prop_mut(gun).unwrap().durability = 1080;
    equip(&mut svc, &mut s, gun, gid(3), 0);
    let req = ReqDropProp { prop_gid: s.ids.to_wire(gun) };
    let out = call(&mut svc, &mut s, &req);
    assert_eq!(ResDropProp::from_bytes(&out[0].body).unwrap().result, err::ZONE_FAIL_PROPCANNOTDROP);
    request(&mut svc, &mut s, 1, gun, 0, -1, err::ZONE_SUCC);
    let gp = s.state.wallet.gp;
    let out = call(&mut svc, &mut s, &req);
    assert_eq!(
        out.iter().map(|f| f.cmd).collect::<Vec<_>>(),
        [cmd::RES_DROPPROP, cmd::NTF_UPDATEPLAYERPROPERTY, cmd::NTF_MONEYFLOW]
    );
    let reply = ResDropProp::from_bytes(&out[0].body).unwrap();
    assert_eq!((reply.result, reply.add_gp), (err::ZONE_SUCC, 1407));
    let update = NtfUpdatePlayerProperty::from_bytes(&out[1].body).unwrap();
    assert_eq!(update.gold_point, gp as i32 + 1407);
    assert_eq!(update.props[0].op_type, update_op::DEL);
    assert_eq!(update.props[0].prop.gid, req.prop_gid);
    let again = call(&mut svc, &mut s, &req);
    assert_eq!(ResDropProp::from_bytes(&again[0].body).unwrap().result, err::ZONE_FAIL_BADPROPGID);
    assert_eq!(svc.open_session(10003).unwrap().state.wallet.gp, gp + 1407);
    request(&mut svc, &mut s, 1, gid(7), 0, 0, err::ZONE_SUCC);
    let drop = ReqPropOperation(PropOperation { operation: 2, subject_gid: s.ids.to_wire(gid(7)), target_gid: 0, location: -1 });
    let out = call(&mut svc, &mut s, &drop);
    assert_eq!(out.iter().map(|f| f.cmd).collect::<Vec<_>>(), [cmd::RES_PROPOPERATION, cmd::NTF_UPDATEPLAYERPROPERTY]);
    assert_eq!(ResPropOperation::from_bytes(&out[0].body).unwrap().op, drop.0);
    assert!(s.state.prop(gid(7)).is_none());
}

#[test]
fn wire_order_and_takeoff_preserve_secondary_location() {
    let (mut svc, mut s) = setup();
    let id = s.ids.to_wire(gid(5));
    let take = ReqPropOperation(PropOperation { operation: 1, subject_gid: id, target_gid: 0, location: -1 });
    let bytes = [&[0, 1][..], &id.to_be_bytes(), &[0; 8], &[255]].concat();
    assert_eq!(take.to_bytes().unwrap(), bytes);
    let reply = call(&mut svc, &mut s, &take);
    assert_eq!(reply[0].body, [&[0x81, 0][..], &bytes].concat());
    let mut s = svc.open_session(10003).unwrap();
    let pistol = s.state.prop(gid(5)).unwrap();
    assert_eq!((pistol.owner_gid, pistol.location), (0, 1));
    equip(&mut svc, &mut s, gid(5), gid(3), 1);
    let saved = svc.open_session(10003).unwrap();
    assert_eq!(saved.state.prop(gid(5)).unwrap().owner_gid, gid(3));
}

#[test]
fn nonexclusive_root_items_and_use_only_items() {
    let (mut svc, mut s) = setup();
    let clip = add(&svc, &mut s, &[100145, 100146, 100181]);
    equip(&mut svc, &mut s, clip, 1, -1);
    equip(&mut svc, &mut s, clip + 1, 1, -1);
    request(&mut svc, &mut s, 0, clip + 2, 1, -1, err::ZONE_FAIL_PROPTYPEMISMATCH);
    let saved = svc.open_session(10003).unwrap();
    for id in [clip, clip + 1] {
        assert_eq!(saved.state.prop(id).unwrap().owner_gid, 1);
    }
}

#[test]
fn legacy_configuration_cannot_send_an_operation_as_a_wallet() {
    let mut svc = service();
    svc.cfg = ServerToml::parse("[inventory]\nprop_operation_notify = 'legacy-a00a'").unwrap();
    let mut s = svc.open_session(10003).unwrap();
    equip(&mut svc, &mut s, gid(3), 1, 12);
}
