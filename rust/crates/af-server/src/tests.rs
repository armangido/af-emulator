//! End-to-end handler tests: encoded client frames in, decoded server frames out.

use super::*;
use af_config::ServerToml;
use af_proto::ids::{location, prop_op};
use af_tdr::frame::ClientFrame;

pub(crate) const ITEMS: &[u8] = b"\
RawItemDatas=(nItemID = 100600,Location = 10,MainShowType = 1,bCanUnequip = false)\n\
RawItemDatas=(nItemID = 100026,Location = 12,MainShowType = 2,bCanUnequip = false)\n\
RawItemDatas=(nItemID = 100063,Location = 12,MainShowType = 2,bCanUnequip = false)\n\
RawItemDatas=(nItemID = 100497,Location = 0,MainShowType = 0,RepairType = 1,nRepairPrice = 200482,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 100001,Location = 0,MainShowType = 0,RepairType = 2,nRepairPrice = 11250,DurableMax = 2160,bCanUnequip = true,bDroppable = true)\n\
RawItemDatas=(nItemID = 100002,Location = 0,MainShowType = 0,RepairType = 4,nRepairPrice = 200002,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 100009,Location = 1,MainShowType = 0,RepairType = 2,nRepairPrice = 6300,DurableMax = 2160,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 100058,Location = 2,MainShowType = 0,bCanUnequip = true)\n\
RawItemDatas=(nItemID = 100010,Location = 3,MainShowType = 0,bCanUnequip = true,bDroppable = true)\n\
RawItemDatas=(nItemID = 300121,Location = -1)\n\
RawItemDatas=(nItemID = 300122,Location = -1)\n\
RawItemDatas=(nItemID = 100602,Location = 0,MainShowType = 1)\n\
RawItemDatas=(nItemID = 100049,ResID1=1677721600,ResID2=131073,Location = -1,MainShowType = 3)\n";

pub(crate) const COMMS: &[u8] = b"\
RawCommodityDatas=(nCommodityID=200001, sItemName=\"M4A1 [AF]\", sCommodityType=\"GP\", nPriceArray=(18750), nAvailPreiodArray=(-1), nItemIDArray=(100001))\n\
RawCommodityDatas=(nCommodityID=200002, sItemName=\"AK47-R\", sCommodityType=\"MP\", nPriceArray=(750,1500,4500), nAvailPreiodArray=(72,168,720), nItemIDArray=(100002))\n";

const NOW: i64 = 1_797_987_082;

pub(crate) fn service() -> ZoneService {
    let cfg = ServerToml::parse("[game]\nverify_protocol = \"off\"\n").unwrap();
    let catalog = af_catalog::Catalog::from_plaintext(ITEMS, COMMS).unwrap();
    let mut svc = ZoneService::new(cfg, catalog, Store::in_memory().unwrap());
    svc.clock = || NOW;
    svc
}

fn call<M: Message>(svc: &mut ZoneService, s: &mut ZoneSession, m: &M) -> Vec<AppFrame> {
    let raw = ClientFrame { seq: 9, frame: m.frame().unwrap() }.encode().unwrap();
    svc.handle(s, &ClientFrame::decode(&raw).unwrap()).unwrap()
}

#[test]
fn new_account_login_publishes_starter_inventory() {
    let mut svc = service();
    let s = svc.open_session(10002).unwrap();
    let frames = svc.login_frames(&s).unwrap();
    let props: Vec<NtfPlayerProps> = frames.iter().filter(|f| f.cmd == cmd::NTF_PLAYERPROPS).map(|f| NtfPlayerProps::from_bytes(&f.body).unwrap()).collect();
    assert_eq!(props.len(), 3); // 11 starter props in chunks of 5
    assert!(props.last().unwrap().is_last_pkg);
    let first = &props[0].props[0];
    // GIDs are projected onto the session UIN on the wire.
    assert_eq!(first.gid, (10002u64 << 32) | 1);
    assert_eq!(first.uin, 10002);
    // The account was persisted.
    assert!(svc.store.load_player(10002).unwrap().is_some());
}

#[test]
fn equip_roundtrip_with_metalib_notify() {
    let mut svc = service();
    svc.cfg.inventory.prop_operation_notify = PropNotifyCmd::Metalib;
    let mut s = svc.open_session(10001).unwrap();
    let primary = (10001u64 << 32) | 4;
    let bag1 = (10001u64 << 32) | 2;
    let take = ReqPropOperation(PropOperation { operation: prop_op::TAKEOFF, subject_gid: primary, target_gid: 0, location: location::BAG });
    let out = call(&mut svc, &mut s, &take);
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].cmd, cmd::RES_PROPOPERATION);
    assert_eq!(out[1].cmd, cmd::NTF_PROPOPERATION);
    assert_eq!(NtfPropOperation::from_bytes(&out[1].body).unwrap().0, take.0);
    let eq = ReqPropOperation(PropOperation { operation: prop_op::EQUIP, subject_gid: primary, target_gid: bag1, location: location::BAG });
    let out = call(&mut svc, &mut s, &eq);
    let res = ResPropOperation::from_bytes(&out[0].body).unwrap();
    assert_eq!(res.result, err::ZONE_SUCC);
    assert_eq!((res.op.target_gid, res.op.location), (bag1, location::MAIN));
    // Persisted.
    let saved = svc.store.load_player(10001).unwrap().unwrap();
    let p = saved.prop(primary).unwrap();
    assert_eq!((p.owner_gid, p.location), (bag1, location::MAIN));
}

#[test]
fn refused_takeoff_echoes_request_and_sends_no_notify() {
    let mut svc = service();
    let mut s = svc.open_session(10001).unwrap();
    let role = (10001u64 << 32) | 1;
    let req = ReqPropOperation(PropOperation { operation: prop_op::TAKEOFF, subject_gid: role, target_gid: 0, location: location::BAG });
    let out = call(&mut svc, &mut s, &req);
    assert_eq!(out.len(), 1);
    let res = ResPropOperation::from_bytes(&out[0].body).unwrap();
    assert_eq!(res.result, err::ZONE_FAIL_CANNOTTAKEOFF);
    assert_eq!(res.op, req.0);
}

#[test]
fn buy_then_repair_then_extend() {
    let mut svc = service();
    let mut s = svc.open_session(10001).unwrap();
    let gp = s.state.wallet.gp;
    let buy = ReqBuyCommodity {
        buy_type: 1,
        consignee: 10001,
        commodities: vec![ShopCommodity { commodity_id: 200001, price_index: 0, price: 1, voucher_id: 0 }],
        pay_type: live::PAY_GP,
        ..Default::default()
    };
    let out = call(&mut svc, &mut s, &buy);
    let res = ResBuyCommodity::from_bytes(&out[0].body).unwrap();
    assert_eq!(res.result, err::SHOP_SUCC);
    assert_eq!(res.consume_gp, 18750);
    let upd = NtfUpdatePlayerProperty::from_bytes(&out[1].body).unwrap();
    assert_eq!(upd.reason, update_reason::BUY);
    assert_eq!(upd.props[0].op_type, update_op::ADD);
    assert_eq!(upd.gold_point as u32, gp - 18750);
    assert_eq!(out[2].cmd, cmd::NTF_MONEYFLOW);
    let gun = res.commodities[0].props[0].gid;

    s.state.prop_mut(s.ids.to_canonical(gun)).unwrap().durability = 0;
    let out = call(&mut svc, &mut s, &ReqPropRenew { prop_gids: vec![gun] });
    let res = ResPropRenew::from_bytes(&out[0].body).unwrap();
    assert_eq!((res.result, res.consume_gp, res.prop_gids.clone()), (err::SHOP_SUCC, 11250, vec![gun]));
    let upd = NtfUpdatePlayerProperty::from_bytes(&out[1].body).unwrap();
    assert_eq!((upd.reason, upd.props[0].op_type, upd.props[0].prop.durability), (update_reason::RENEW, update_op::MOD, 2160));

    let buy2 = ReqBuyCommodity {
        commodities: vec![ShopCommodity { commodity_id: 200002, price_index: 0, price: 0, voucher_id: 0 }],
        pay_type: live::PAY_MP,
        ..buy
    };
    let out = call(&mut svc, &mut s, &buy2);
    let tgun = ResBuyCommodity::from_bytes(&out[0].body).unwrap().commodities[0].props[0].gid;
    let ext = ReqPropAddAvaildPeriod { prop_gid: tgun, price_index: 2, pay_type: live::PAY_MP, commodity_id: 200002, ..Default::default() };
    let out = call(&mut svc, &mut s, &ext);
    let res = ResPropAddAvaildPeriod::from_bytes(&out[0].body).unwrap();
    assert_eq!((res.result, res.available_hour, res.consume_mp), (err::SHOP_SUCC, 72 + 720, 4500));

    // Consumer List history survives a reload.
    let rows = svc.store.load_moneyflow(10001, 10).unwrap();
    assert_eq!(rows.len(), 4);
}

#[test]
fn failed_purchase_returns_metalib_error_code() {
    let mut svc = service();
    let mut s = svc.open_session(10001).unwrap();
    let buy = ReqBuyCommodity {
        commodities: vec![ShopCommodity { commodity_id: 200002, price_index: 0, price: 0, voucher_id: 0 }],
        pay_type: live::PAY_GP,
        ..Default::default()
    };
    let out = call(&mut svc, &mut s, &buy);
    assert_eq!(out.len(), 1);
    assert_eq!(ResBuyCommodity::from_bytes(&out[0].body).unwrap().result, 0x020D);
}

#[test]
fn malformed_body_is_an_error_not_a_panic() {
    let mut svc = service();
    let mut s = svc.open_session(10001).unwrap();
    let raw = ClientFrame { seq: 1, frame: AppFrame::zone(cmd::REQ_PROPOPERATION, vec![1, 2, 3]) };
    assert!(matches!(svc.handle(&mut s, &raw), Err(ZoneError::Decode { .. })));
    let raw = ClientFrame { seq: 1, frame: AppFrame::zone(0xA001, vec![]) };
    assert!(matches!(svc.handle(&mut s, &raw), Err(ZoneError::Unhandled(0xA001))));
}

#[test]
fn ph_ids_without_packet_layouts_remain_unhandled() {
    // PH proto_c2zn.tdr defines only macros for these, with no C2ZNPkgBody arms.
    let mut svc = service();
    let mut c = lobby::Client::new(10001);
    for cmd in [0xe008, 0xe00d, 0xe00f, 0xa200, 0xb011] {
        for body in [vec![], vec![0; 8]] {
            let req = ClientFrame { seq: 1, frame: AppFrame::zone(cmd, body) };
            assert!(matches!(svc.handle_client(&mut c, &req), Err(ZoneError::Unhandled(id)) if id == cmd));
        }
    }
}

#[test]
fn online_expiry_sends_delete() {
    let mut svc = service();
    let mut s = svc.open_session(10001).unwrap();
    let buy = ReqBuyCommodity {
        commodities: vec![ShopCommodity { commodity_id: 200002, price_index: 0, price: 0, voucher_id: 0 }],
        pay_type: live::PAY_MP,
        ..Default::default()
    };
    call(&mut svc, &mut s, &buy);
    svc.clock = || NOW + 73 * 3600;
    let out = svc.tick_expiry(&mut s).unwrap();
    let upd = NtfUpdatePlayerProperty::from_bytes(&out[0].body).unwrap();
    assert_eq!((upd.reason, upd.props[0].op_type, upd.props[0].prop.item_id), (update_reason::EXPIRE_ONLINE, update_op::DEL, 100002));
}

mod equip;
