//! Assault Fire PH friend mail, present notes and claimable mall gifts.
//!
//! The TDR C2ZNPkgBody union and generated layouts supply the wire fields. Script and
//! Win32 evidence for their roles is cited at the branch that uses them.
//!
//! INFERRED: profile timing, mailbox retention, request IDs, native blob lengths,
//! gift-state update order and eligibility. NOT DERIVED: offline present body,
//! extra result/deletion fields, total inbox limit. Unread presents still use
//! A31E. The settings module handles gift requests, refusals and history trimming.

use af_game::shop::{BuyRequest, build_commodity_props, quote};
use af_game::Cost;
use af_proto::friend::sns_err;
use af_proto::ids::{err, update_op, update_reason};
use af_proto::mail::*;
use af_proto::{Message, ReqBuyCommodity, ResBuyCommodity, ShopResBuyCommodity, TdrStruct};
use af_store::mail::{Gift, GiftLine, GiftPurchase, Mail, NewMail};
use af_tdr::TdrDateTime;
use af_tdr::frame::{AppFrame, ClientFrame};

use crate::lobby::Client;
use crate::{Result, ZoneError, ZoneService, ZoneSession, decode};

pub const MAIL_HANDLED: &[u16] = &[
    C2ZN_ReqFriendMsg::CMD,
    C2ZN_NtfReadOfflineMsg::CMD,
    C2ZN_NtfDelOfflineMsg::CMD,
    C2ZN_ReqSendPresentMessage::CMD,
    C2ZN_ReqConfirmGift::CMD,
];

// TGUI_FriendList.FriendLeaveMessage; TDR sizes come from generated specs.
const LEAVE_MESSAGE_INTIMACY: i32 = 50;
const CONFIRM_ITEM_CAP: usize = C2ZN_ResConfirmGift::SPEC.fields[3].capacity as usize;

// BlogField holds a packed native PH record. TGame 0x23e4d67 reads a narrow string at +0x3a. Time and read
// bit are at +0xc83a/+0xc842 (0x23ee1a5/0x23ee16c), exactly 51200 bytes
// after that string. See proto_c2zn AddFriendInfo and DemandInfo.
fn offline_friend_msg(row: Mail) -> Result<ZN2C_OfflineMsg> {
    use af_proto::settings::{C2ZN_ReqFriendDemand, EOMI_FRIENDDEMAND, EOMI_FRIENDDEMAND_FAIL};

    fn remark_bytes(text: &str, field: af_proto::FieldSpec) -> Vec<u8> {
        // All strings have already passed the TDR narrow-string codec.
        let mut bytes: Vec<_> = text.chars().map(|ch| ch as u8).collect();
        bytes.resize(field.string_capacity as usize, 0);
        bytes
    }
    let mut blob = match row.operator_id {
        EOMI_ADDFRIEND => {
            // AskAddFriendTital 0x23bc777, DWORD at +0x13a (0x23a0337).
            let req = af_proto::friend::C2ZN_ReqAddFriend::from_bytes(&row.content)?;
            remark_bytes(&req.remark, AddFriendInfo::SPEC.fields[0])
        }
        EOMI_FRIENDDEMAND | EOMI_FRIENDDEMAND_FAIL => {
            // 0x2397eda and 0x23a838f read a DWORD and WORD at +0x13a,
            // +0x13e. DemandInfo.RequestId follows at +0x140 (0x23bc33a).
            let req = C2ZN_ReqFriendDemand::from_bytes(&row.content)?;
            let mut bytes = remark_bytes(&req.remark, DemandInfo::SPEC.fields[0]);
            bytes.extend(req.commodity_id.to_le_bytes());
            bytes.extend(req.price_index.to_le_bytes());
            bytes
        }
        EOMI_FRIENDMSG => row.content,
        // NOT DERIVED: additional content for results/deletion. Sender,
        // operator, time and MsgId are all in the AB02 envelope.
        _ => vec![],
    };
    if matches!(row.operator_id, EOMI_ADDFRIEND | EOMI_FRIENDDEMAND | EOMI_FRIENDDEMAND_FAIL) {
        // NOT DERIVED: refusal padding. A31C has no RequestId. Keep it zero.
        let request_id = if row.operator_id == EOMI_FRIENDDEMAND_FAIL { 0 } else {
            u32::try_from(row.id).map_err(|_| af_store::StoreError::Invalid("SNS request ID overflow".into()))?
        };
        blob.extend(request_id.to_le_bytes());
    }
    Ok(ZN2C_OfflineMsg {
        msg_id: row.id,
        operator_id: row.operator_id,
        sender_uin: u64::from(row.sender),
        sender_nickname: row.sender_nickname,
        msg_content: BlogField {
            blob_len: blob.len() as u32,
            blob_data: blob.into_iter().map(|byte| byte as i8).collect(),
        },
        time: TdrDateTime::from_unix_utc(row.sent_at),
        flags: if row.is_read { EOMI_READ } else { 0 },
    })
}

fn present_frame(id: u64, sender: u32, nickname: String, at: i64, info: FriendPresentInfo) -> Result<AppFrame> {
    // TGOnlineShopData.OnBuyComplete passes the message type, consignee, remark and
    // purchase result to OnlineRequest_SendMessage. A31E supplies the sending side
    // and mailbox metadata (TGMessageManager.SingleMessage and the TDR A31E arm).
    Ok(ZN2C_NtfPresentMessage {
        sender_uin: u64::from(sender),
        sender_nick_name: nickname,
        time: TdrDateTime::from_unix_utc(at),
        msg_id: id,
        info,
    }.frame()?)
}

fn gift_frames<'a>(uin: u32, operation: i16, rows: impl IntoIterator<Item = &'a Gift>) -> Result<Vec<AppFrame>> {
    let entries: Vec<_> = rows.into_iter().map(|g| {
        // TGUI_GiftList.UpdateGiftList reads the party name, gift ID, commodity,
        // price selector, create date and state from LocalShopData's three lists.
        // The TDR types distinguish the payer's sent history and the recipient's list.
        GiftInfo {
            payer_uin: u64::from(g.payer),
            payer_nick_name: g.payer_nickname.clone(),
            consignne_nick_name: g.receiver_nickname.clone(),
            gift_id: g.id,
            commodity_id: g.commodity as u32,
            price_index: g.price_index,
            type_: if g.receiver == uin { EGIFTTYPE_RECEIVE } else { EGIFTTYPE_PRESENT },
            state: if g.claimed { EGIFTSTATE_CONFIRM } else { EGIFTSTATE_CREATE },
            create_time: TdrDateTime::from_unix_utc(g.created_at),
        }
    }).collect();
    entries.chunks(MAX_CONFIRM_GIFT_BATCH_COUNT).map(|chunk| {
        Ok(ZN2C_NtfPlayerGifts { oper_type: operation, batch_count: chunk.len() as i16, gift_lst: chunk.to_vec() }.frame()?)
    }).collect()
}

impl ZoneService {
    pub(crate) fn mail_frames(&self, uin: u32) -> Result<Vec<AppFrame>> {
        // GfxMovie_LoginLobby.OnNtfOfflineMessagesComplete starts
        // TGMessageManager.SetCheckAllGiftMessageByTimer. Exact timing
        // is inferred; publish after the profile and before replaying present notes.
        let mut messages = Vec::new();
        let mut presents = Vec::new();
        for row in self.store.mailbox(uin)? {
            match row.operator_id {
                EOMI_ADDFRIEND | EOMI_ADDFRIEND_SUCC | EOMI_ADDFRIEND_FAIL | EOMI_DELFREIND
                | EOMI_FRIENDMSG | af_proto::settings::EOMI_FRIENDDEMAND | af_proto::settings::EOMI_FRIENDDEMAND_FAIL => {
                    messages.push(offline_friend_msg(row)?);
                }
                EOMI_PRESENT if !row.is_read => {
                    let info = FriendPresentInfo::from_bytes(&row.content)?;
                    presents.push(present_frame(row.id, row.sender, row.sender_nickname, row.sent_at, info)?);
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        let chunks = messages.chunks(MAX_OFFLINEMSG_COUNT);
        let packet_count = chunks.len();
        for (index, chunk) in chunks.enumerate() {
            out.push(ZN2C_NtfOfflineMsgList {
                count: chunk.len() as u16,
                msg_list: chunk.to_vec(),
                is_last_pkg: u8::from(index + 1 == packet_count),
            }.frame()?);
        }
        if out.is_empty() {
            out.push(ZN2C_NtfOfflineMsgList { is_last_pkg: 1, ..Default::default() }.frame()?);
        }
        out.extend(gift_frames(uin, EGIFTOPERATION_ADD, &self.store.player_gifts(uin)?)?);
        out.extend(presents);
        Ok(out)
    }

    /// Show new gifts to a receiver who is online now (the admin panel's gifts).
    pub(crate) fn push_new_gifts(&mut self, uin: u32, gifts: &[Gift]) -> Result<()> {
        let frames = gift_frames(uin, EGIFTOPERATION_ADD, gifts)?;
        self.push_mail(uin, frames);
        Ok(())
    }

    pub(crate) fn push_mail(&mut self, uin: u32, frames: impl IntoIterator<Item = AppFrame>) {
        // A connection can be online before its login profile. That profile will
        // replay persisted rows, so queue pushes only after it has been published.
        if self.online.contains(&uin) && self.mail_ready.contains(&uin) {
            for frame in frames {
                self.rooms.push(uin, frame);
            }
        }
    }

    pub fn handle_mail(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        self.ensure_session(c)?;
        let s = c.session.as_mut().expect("session");
        let body = &req.frame.body;
        match req.frame.cmd {
            C2ZN_ReqFriendMsg::CMD => self.send_friend_mail(s, decode(body)?),
            C2ZN_NtfReadOfflineMsg::CMD => {
                // TGUI_FriendList.GetMessageDetail -> TGMessageManager.CheckMessage
                // marks a message by ID; AB04 is a notify with no result in C2ZNPkgBody.
                let req: C2ZN_NtfReadOfflineMsg = decode(body)?;
                self.store.read_mail(s.state.uin, &req.msg_id_lst)?;
                Ok(Vec::new())
            }
            C2ZN_NtfDelOfflineMsg::CMD => {
                // TGUI_FriendList.DeleteSelectedMessages -> native RemoveSelectedMessages;
                // OnConfrimDeleteAllMessages -> RemoveAllMessage. AB03 has no result.
                let req: C2ZN_NtfDelOfflineMsg = decode(body)?;
                self.store.delete_mail(s.state.uin, &req.msg_id_lst)?;
                Ok(Vec::new())
            }
            C2ZN_ReqSendPresentMessage::CMD => self.send_present_mail(s, decode(body)?),
            C2ZN_ReqConfirmGift::CMD => self.confirm_gift(s, decode(body)?),
            cmd => Err(ZoneError::Unhandled(cmd)),
        }
    }

    fn send_friend_mail(&mut self, s: &ZoneSession, req: C2ZN_ReqFriendMsg) -> Result<Vec<AppFrame>> {
        // GfxMovie_LeaveMessage.OnOK sends TargetUin and nonempty text;
        // OnResFriendLeaveMessage expects the target UIN and SNS success/failure.
        // TGUI_FriendList.FriendLeaveMessage requires the selected friend's intimacy >= 50.
        let mut response = ZN2C_ResFriendMsg { friend_uin: req.friend_uin, result: sns_err::FAIL };
        if let Ok(receiver) = u32::try_from(req.friend_uin)
            && receiver != s.state.uin
            && !req.msg.is_empty()
            && let Some(nick) = s.state.nickname.as_deref()
            && self.store.nickname_of(receiver)?.is_some()
        {
            let friend = self.store.friends(s.state.uin)?.into_iter().find(|f| f.uin == receiver);
            if friend.is_some_and(|f| f.chummy >= LEAVE_MESSAGE_INTIMACY) {
                let content: Vec<u8> = req.msg.chars().map(|ch| ch as u8).chain([0]).collect();
                self.store.save_mail(&NewMail {
                    receiver,
                    sender: s.state.uin,
                    sender_nickname: nick,
                    operator_id: EOMI_FRIENDMSG,
                    content: &content,
                    sent_at: self.now(),
                })?;
                response.result = sns_err::SUCC;
            } else {
                response.result = SNS_FAIL_CHUMMY_INSUFFICIENT;
            }
        }
        // Only login replay for friend notes. An unsolicited partial AB02 sequence
        // has no verified receiver contract.
        Ok(vec![response.frame()?])
    }

    fn send_present_mail(&mut self, s: &ZoneSession, req: C2ZN_ReqSendPresentMessage) -> Result<Vec<AppFrame>> {
        // TGOnlineShopData.OnBuyComplete follows SHOP_ERR_SUCC with
        // OnlineRequest_SendMessage(EPLAYERMSGTYPE_PRESENT, ConsignneUin, GiveText, BuyedCommodity).
        // The client never uses this request alone to grant a prop.
        let Some(sender_nick) = s.state.nickname.as_deref() else { return Ok(Vec::new()) };
        let Ok(receiver) = u32::try_from(req.receiver_uin) else { return Ok(Vec::new()) };
        // NOT DERIVED: correlating EPLAYERMSGTYPE_DEMAND to an order.
        // GfxMovie_ShopBuySingle.BuyCommodity passes BuyCommodity_BuySingle
        // on the fallback path and PH A505 lacks a demand RequestId.
        if req.info.message_type != EPLAYERMSGTYPE_PRESENT || req.info.commodity_list.is_empty() {
            return Ok(Vec::new());
        }
        let sent_at = self.now();
        let content = req.info.to_bytes()?;
        let msg = NewMail { receiver, sender: s.state.uin, sender_nickname: sender_nick, operator_id: EOMI_PRESENT, content: &content, sent_at };
        // Inferred transaction policy: correlate the authenticated payer, consignee,
        // commodity IDs and price indices to a paid cart before accepting a note.
        if let Some(id) = self.store.save_present_mail(&msg, req.info.commodity_list.iter().map(|c| (c.commodity_id, c.price_index)))? {
            let frame = present_frame(id, s.state.uin, sender_nick.into(), sent_at, req.info)?;
            self.push_mail(receiver, [frame]);
        }
        Ok(Vec::new())
    }

    pub(crate) fn buy_gift(&mut self, s: &mut ZoneSession, req: ReqBuyCommodity, mut response: ResBuyCommodity) -> Result<Vec<AppFrame>> {
        // GfxMovie_ShopGiveSingle.OnConfrimGive takes UIN/name of the selected friend;
        // TGOnlineShopData.BuyCommodity fills the catalog ID, price selector and
        // one pay type. OnBuyComplete reads the response's order type, UIN, nickname,
        // commodity IDs and price selectors to send A31D.
        response.result = err::SHOP_FAIL;
        response.tp_balance = s.state.wallet.ap;
        let Ok(receiver) = u32::try_from(req.consignee) else { return Ok(vec![response.frame()?]) };
        if !self.cfg.features.enable_gifts || receiver == s.state.uin || s.state.nickname.is_none() {
            return Ok(vec![response.frame()?]);
        }
        let Some(friend) = self.store.friends(s.state.uin)?.into_iter().find(|f| f.uin == receiver && !f.nickname.is_empty()) else {
            return Ok(vec![response.frame()?]);
        };
        response.consignee_nickname = friend.nickname;
        let now = self.now();
        // AnalysisBuyErrorCode maps SNS_BEFRIEND_WITHIN_SEVENDAY. The clock comparison
        // implements the named rule using the server's persisted friendship creation time.
        if now.saturating_sub(friend.since) < 7 * 24 * 60 * 60 {
            response.result = SNS_BEFRIEND_WITHIN_SEVENDAY;
            return Ok(vec![response.frame()?]);
        }
        if req.buy_type == EBUY_PRESENT_SINGLE && req.commodities.len() > 1 {
            return Ok(vec![response.frame()?]);
        }

        // A second connection may still hold an earlier wallet snapshot. Read the
        // persisted state under the zone lock before quoting and debiting it.
        let Some(mut payer) = self.store.load_player(s.state.uin)? else { return Ok(vec![response.frame()?]) };
        response.tp_balance = payer.wallet.ap;
        let request = BuyRequest { consignee: req.consignee, pay_type: req.pay_type, convert_mp: req.convert_mp, commodities: &req.commodities };
        let offer = match quote(&self.catalog, payer.wallet, &request, true) {
            Ok(offer) => offer,
            Err((result, _)) => {
                response.result = result;
                return Ok(vec![response.frame()?]);
            }
        };
        let lines: Vec<_> = offer.lines.iter().map(|line| GiftLine {
            commodity: line.commodity.id,
            price_index: line.price_index,
            hours: line.hours,
            item_ids: &line.commodity.item_ids,
        }).collect();
        // The A508 fixed list carries every claimed item (TGUI_GiftList.OnConfirmGift).
        // Reject a catalog bundle that we cannot describe before debiting the payer.
        if lines.iter().any(|line| line.item_ids.len() > CONFIRM_ITEM_CAP || line.commodity < 0 || line.item_ids.iter().any(|id| self.catalog.item(*id).is_none())) {
            response.result = SHOP_ERR_COMMODITY_CANNOTPRESENT;
            return Ok(vec![response.frame()?]);
        }
        let previous_tp = payer.wallet.ap;
        let flow = offer.debit(&mut payer.wallet, now);
        let cost = offer.cost;
        response.result = err::SHOP_SUCC;
        response.tp_balance = payer.wallet.ap;
        response.consume_tp = cost.tp;
        response.consume_gp = cost.gp;
        response.consume_mp = cost.mp;
        // Paid gift entries are separate from the buyer's props; the gift callback
        // consumes only the echoed IDs and indices. The normal shop update carries
        // the buyer balance and existing Consumer List records.
        response.commodities = lines.iter().map(|line| ShopResBuyCommodity {
            commodity_id: line.commodity, price_index: line.price_index, props: Vec::new(),
        }).collect();
        let first = response.frame()?;
        let purchase = GiftPurchase { receiver, receiver_nickname: &response.consignee_nickname, created_at: now, lines: &lines };
        let gifts = match self.store.save_gift_purchase(&payer, &flow, &purchase) {
            Ok(gifts) => gifts,
            Err(e) => {
                eprintln!("[af-server] A505 gift save failed: {e}");
                // GfxMovie_ShopGiveSingle.OnBuyComplete handles non-success and
                // TGOnlineShopData.AnalysisBuyErrorCode has a generic failure branch.
                return Ok(vec![ResBuyCommodity {
                    result: err::SHOP_FAIL, buy_type: req.buy_type, pay_type: req.pay_type,
                    consignee_nickname: response.consignee_nickname, consignee_uin: response.consignee_uin,
                    tp_balance: previous_tp, ..Default::default()
                }.frame()?]);
            }
        };
        s.state = payer;

        let mut frames = vec![first];
        frames.extend(self.update_frames(s, update_reason::BUY, update_op::ADD, &[], cost)?);
        frames.extend(self.moneyflow_frames(s, &flow)?);
        frames.extend(gift_frames(s.state.uin, EGIFTOPERATION_ADD, &gifts)?);
        self.push_mail(receiver, gift_frames(receiver, EGIFTOPERATION_ADD, &gifts)?);
        Ok(frames)
    }

    fn confirm_gift(&mut self, s: &mut ZoneSession, req: C2ZN_ReqConfirmGift) -> Result<Vec<AppFrame>> {
        // TGUI_GiftList.ConfirmGift passes the selected ID and displayed friend name.
        // The persisted receiver and gift ID authorize the grant. NickName is a
        // display snapshot and does not authorize the operation.
        let mut res = C2ZN_ResConfirmGift { result: DLH_ERR_FAIL, gift_id: req.gift_id, ..Default::default() };
        let Some(mut gift) = self.store.received_gift(s.state.uin, req.gift_id)? else { return Ok(vec![res.frame()?]) };
        if gift.claimed {
            return Ok(vec![res.frame()?]);
        }
        // Allocate against the persisted inventory, including previous claims on
        // another connection for this recipient.
        let Some(state) = self.store.load_player(s.state.uin)? else { return Ok(vec![res.frame()?]) };
        let mut next = ZoneSession { state, ..*s };
        let props = build_commodity_props(&mut next.state, &self.catalog, self.cfg.player.template_uin, &gift.item_ids, gift.hours, self.now());
        next.state.props.extend(props.iter().cloned());
        // TGUI_GiftList.OnConfirmGift (DLH_ERR_SUCC) displays ItemIDArray and refreshes
        // the gift list. Populate the inventory and list before invoking its reply callback.
        res.result = DLH_ERR_SUCC;
        res.count = props.len() as i32;
        res.item_id_lst = props.iter().map(|p| p.item_id).collect();
        let reply = res.frame()?;
        let mut frames = self.update_frames(&next, UPDATE_REASON_PRESENT, update_op::ADD, &props, Cost::default())?;
        gift.claimed = true;
        frames.extend(gift_frames(s.state.uin, EGIFTOPERATION_MOD, [&gift])?);
        frames.push(reply);
        match self.store.claim_gift(&next.state, gift.id) {
            Ok(true) => {}
            result => {
                if let Err(e) = result {
                    eprintln!("[af-server] A507 gift claim save failed: {e}");
                }
                // TGUI_GiftList.OnConfirmGift restores the claim button on failure.
                return Ok(vec![C2ZN_ResConfirmGift { result: DLH_ERR_FAIL, gift_id: req.gift_id, ..Default::default() }.frame()?]);
            }
        }
        s.state = next.state;
        self.push_mail(gift.payer, gift_frames(gift.payer, EGIFTOPERATION_MOD, [&gift])?);
        Ok(frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_catalog::Catalog;
    use af_config::ServerToml;
    use af_proto::ids::{cmd, live};
    use af_proto::{NtfPlayerProps, NtfUpdatePlayerProperty, ShopCommodity, login};
    use af_store::Store;
    use std::path::PathBuf;

    const BUYER: u32 = 10001;
    const RECEIVER: u32 = 10002;
    const OTHER: u32 = 10003;
    const NOW: i64 = 1_798_000_000;
    const GIFT: i32 = 200097;
    const ITEM: i32 = 100002;

    struct Fixture {
        zone: ZoneService,
        dir: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let mut random = [0u8; 8];
            getrandom::fill(&mut random).unwrap();
            let dir = std::env::temp_dir().join(format!("af-mail-{:016x}", u64::from_le_bytes(random)));
            std::fs::create_dir(&dir).unwrap();
            let db = dir.join("mail.sqlite3");
            let cfg = ServerToml::parse("[game]\nverify_protocol = \"off\"\n[features]\nenable_gifts = true\n").unwrap();
            let commodities = [
                crate::tests::COMMS,
                b"RawCommodityDatas=(nCommodityID=200097,sCommodityType=MP,nPriceArray=(750,1500),nAvailPreiodArray=(72,168),nItemIDArray=(100002),bGiveAndAskable=(true,false))\n",
            ].concat();
            let catalog = Catalog::from_plaintext(crate::tests::ITEMS, &commodities).unwrap();
            let mut zone = ZoneService::new(cfg, catalog, Store::open(&db).unwrap());
            zone.clock = || NOW;
            for (uin, nickname) in [(BUYER, "Alpha"), (RECEIVER, "Bravo"), (OTHER, "Charlie")] {
                zone.open_session(uin).unwrap();
                assert!(zone.store.claim_nickname(uin, nickname).unwrap());
            }
            zone.store.add_friends(BUYER, RECEIVER, NOW - 7 * 86400).unwrap();
            let sql = rusqlite::Connection::open(db).unwrap();
            sql.execute("UPDATE rs_friend SET chummy = ? WHERE uin = ? AND friend_uin = ?", (LEAVE_MESSAGE_INTIMACY, BUYER, RECEIVER)).unwrap();
            Self { zone, dir }
        }

        fn reopen(&mut self) {
            self.zone.store = Store::open(&self.dir.join("mail.sqlite3")).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.zone.store = Store::in_memory().unwrap();
            std::fs::remove_dir_all(&self.dir).unwrap();
        }
    }

    fn send<M: Message>(zone: &mut ZoneService, c: &mut Client, msg: &M) -> Vec<AppFrame> {
        let raw = ClientFrame { seq: 1, frame: msg.frame().unwrap() }.encode().unwrap();
        zone.handle_client(c, &ClientFrame::decode(&raw).unwrap()).unwrap()
    }

    fn frames<M: Message>(out: &[AppFrame]) -> Vec<M> {
        out.iter().filter(|f| f.cmd == M::CMD).map(|f| M::from_bytes(&f.body).unwrap()).collect()
    }

    fn one<M: Message>(out: &[AppFrame]) -> M {
        let mut decoded = frames(out);
        assert_eq!(decoded.len(), 1, "expected one {:#06x} frame", M::CMD);
        decoded.pop().unwrap()
    }

    fn login(zone: &mut ZoneService, uin: u32) -> (Client, Vec<AppFrame>) {
        let mut c = Client::new(uin);
        zone.on_connect(uin);
        one::<login::ResLogin>(&send(zone, &mut c, &login::ReqLogin::default()));
        let out = send(zone, &mut c, &login::NtfAntibotCliVer(9060));
        (c, out)
    }

    fn buy_request() -> ReqBuyCommodity {
        ReqBuyCommodity {
            buy_type: EBUY_PRESENT_SINGLE,
            pay_type: live::PAY_MP,
            consignee: RECEIVER.into(),
            consignee_nickname: "Bravo".into(),
            commodities: vec![ShopCommodity { commodity_id: GIFT, price_index: 1, price: 1, voucher_id: 0 }],
            ..Default::default()
        }
    }

    fn present_request() -> C2ZN_ReqSendPresentMessage {
        C2ZN_ReqSendPresentMessage {
            receiver_uin: RECEIVER.into(),
            info: FriendPresentInfo {
                message_type: EPLAYERMSGTYPE_PRESENT,
                remark: "Enjoy your gift!".into(),
                count: 1,
                commodity_list: vec![PresentCommodity { commodity_id: GIFT, price_index: 1 }],
            },
        }
    }

    #[test]
    fn offline_friend_mail_survives_reopen_and_only_recipient_can_read_or_delete() {
        let mut f = Fixture::new();
        let zone = &mut f.zone;
        let (mut payer, _) = login(zone, BUYER);
        let note = C2ZN_ReqFriendMsg { friend_uin: RECEIVER.into(), msg: "See you soon".into() };
        let ack = one::<ZN2C_ResFriendMsg>(&send(zone, &mut payer, &note));
        assert_eq!((ack.result, ack.friend_uin), (sns_err::SUCC, u64::from(RECEIVER)));
        assert!(zone.rooms.take_outbox(RECEIVER).is_empty());
        f.reopen();
        let zone = &mut f.zone;
        let (mut receiver, out) = login(zone, RECEIVER);
        let list = one::<ZN2C_NtfOfflineMsgList>(&out);
        assert_eq!((list.count, list.is_last_pkg), (1, 1));
        let msg = &list.msg_list[0];
        let id = msg.msg_id;
        assert_eq!((msg.sender_uin, msg.sender_nickname.as_str(), msg.operator_id, msg.flags), (BUYER.into(), "Alpha", EOMI_FRIENDMSG, 0));
        assert_eq!(msg.time, TdrDateTime::from_unix_utc(NOW));
        assert_eq!(msg.msg_content.blob_len, 13);
        assert_eq!(msg.msg_content.blob_data.iter().map(|&b| b as u8).collect::<Vec<_>>(), b"See you soon\0");

        let read = C2ZN_NtfReadOfflineMsg { msg_count: 2, msg_id_lst: vec![id, u64::MAX] };
        let del = C2ZN_NtfDelOfflineMsg { msg_count: 1, msg_id_lst: vec![id] };
        assert!(send(zone, &mut payer, &read).is_empty());
        assert!(send(zone, &mut payer, &del).is_empty());
        assert_eq!(one::<ZN2C_NtfOfflineMsgList>(&zone.mail_frames(RECEIVER).unwrap()).msg_list[0].flags, 0);
        assert!(send(zone, &mut receiver, &read).is_empty());
        let msg = one::<ZN2C_NtfOfflineMsgList>(&zone.mail_frames(RECEIVER).unwrap()).msg_list.remove(0);
        assert_eq!((msg.msg_id, msg.flags), (id, EOMI_READ));
        assert!(send(zone, &mut receiver, &del).is_empty());
        assert!(send(zone, &mut receiver, &del).is_empty());
        assert_eq!(one::<ZN2C_NtfOfflineMsgList>(&zone.mail_frames(RECEIVER).unwrap()).count, 0);
    }

    #[test]
    fn mail_batches_and_checks_friend_intimacy() {
        let mut f = Fixture::new();
        let z = &mut f.zone;
        let (mut payer, _) = login(z, BUYER);
        let (mut receiver, _) = login(z, RECEIVER);
        let low = C2ZN_ReqFriendMsg { friend_uin: BUYER.into(), msg: "Below fifty".into() };
        assert_eq!(one::<ZN2C_ResFriendMsg>(&send(z, &mut receiver, &low)).result, SNS_FAIL_CHUMMY_INSUFFICIENT);
        let empty = C2ZN_ReqFriendMsg { friend_uin: RECEIVER.into(), msg: String::new() };
        assert_eq!(one::<ZN2C_ResFriendMsg>(&send(z, &mut payer, &empty)).result, sns_err::FAIL);
        let note = C2ZN_ReqFriendMsg { friend_uin: RECEIVER.into(), msg: "Queued".into() };
        for _ in 0..=MAX_OFFLINEMSG_COUNT {
            assert_eq!(one::<ZN2C_ResFriendMsg>(&send(z, &mut payer, &note)).result, sns_err::SUCC);
        }
        z.on_disconnect(RECEIVER);
        let (_, out) = login(z, RECEIVER);
        let batches = frames::<ZN2C_NtfOfflineMsgList>(&out);
        assert_eq!(batches.iter().map(|b| (b.count, b.is_last_pkg)).collect::<Vec<_>>(), [(20, 0), (1, 1)]);
    }

    #[test]
    fn paid_present_note_replays_offline_and_cannot_be_forged_or_duplicated() {
        let mut f = Fixture::new();
        let z = &mut f.zone;
        let (mut payer, _) = login(z, BUYER);
        let note = present_request();
        assert!(send(z, &mut payer, &note).is_empty());
        assert!(z.store.mailbox(RECEIVER).unwrap().is_empty());
        let order = one::<ResBuyCommodity>(&send(z, &mut payer, &buy_request()));
        assert_eq!((order.result, order.consignee_uin, order.consignee_nickname.as_str()), (err::SHOP_SUCC, u64::from(RECEIVER), "Bravo"));
        assert_eq!((order.commodities[0].commodity_id, order.commodities[0].price_index), (GIFT, 1));
        assert!(order.commodities[0].props.is_empty());
        let mut wrong = note.clone();
        wrong.info.commodity_list[0].price_index = 0;
        send(z, &mut payer, &wrong);
        assert!(z.store.mailbox(RECEIVER).unwrap().is_empty());
        send(z, &mut payer, &note);
        send(z, &mut payer, &note);
        assert_eq!(z.store.mailbox(RECEIVER).unwrap().len(), 1);
        f.reopen();
        let z = &mut f.zone;

        let (mut receiver, out) = login(z, RECEIVER);
        let list = one::<ZN2C_NtfPlayerGifts>(&out);
        assert_eq!((list.oper_type, list.batch_count, list.gift_lst[0].type_), (EGIFTOPERATION_ADD, 1, EGIFTTYPE_RECEIVE));
        let message = one::<ZN2C_NtfPresentMessage>(&out);
        assert_eq!((message.sender_uin, message.sender_nick_name, message.info), (BUYER.into(), "Alpha".into(), note.info));
        assert_eq!(message.time, TdrDateTime::from_unix_utc(NOW));
        assert_ne!(message.msg_id, 0);
        let read = C2ZN_NtfReadOfflineMsg { msg_count: 1, msg_id_lst: vec![message.msg_id] };
        send(z, &mut receiver, &read);
        assert!(frames::<ZN2C_NtfPresentMessage>(&z.mail_frames(RECEIVER).unwrap()).is_empty());
    }

    #[test]
    fn claim_grants_catalog_item_once_and_publishes_both_gift_views() {
        let mut f = Fixture::new();
        let z = &mut f.zone;
        let (mut payer, _) = login(z, BUYER);
        let (mut receiver, _) = login(z, RECEIVER);
        let (mut other, _) = login(z, OTHER);
        let mp = payer.session.as_ref().unwrap().state.wallet.mp;
        let out = send(z, &mut payer, &buy_request());
        assert_eq!(one::<ResBuyCommodity>(&out).consume_mp, 1500);
        assert_eq!(z.store.load_player(BUYER).unwrap().unwrap().wallet.mp, mp - 1500);
        assert_eq!(z.store.load_moneyflow(BUYER, 5).unwrap().last().unwrap().number, -1500);
        let sent = one::<ZN2C_NtfPlayerGifts>(&out);
        assert_eq!(sent.gift_lst[0].type_, EGIFTTYPE_PRESENT);
        let pushed = one::<ZN2C_NtfPlayerGifts>(&z.rooms.take_outbox(RECEIVER));
        let id = pushed.gift_lst[0].gift_id;
        assert_eq!((id, pushed.gift_lst[0].state), (sent.gift_lst[0].gift_id, EGIFTSTATE_CREATE));
        assert!(z.store.load_player(RECEIVER).unwrap().unwrap().props.iter().all(|p| p.item_id != ITEM));
        let note = present_request();
        send(z, &mut payer, &note);
        assert_eq!(one::<ZN2C_NtfPresentMessage>(&z.rooms.take_outbox(RECEIVER)).info, note.info);

        let claim = C2ZN_ReqConfirmGift { gift_id: id, friend_nick_name: "Alpha".into() };
        assert_eq!(one::<C2ZN_ResConfirmGift>(&send(z, &mut other, &claim)).result, DLH_ERR_FAIL);
        let out = send(z, &mut receiver, &claim);
        assert_eq!(out.iter().map(|f| f.cmd).collect::<Vec<_>>(), [cmd::NTF_UPDATEPLAYERPROPERTY, ZN2C_NtfPlayerGifts::CMD, C2ZN_ResConfirmGift::CMD]);
        let reply = one::<C2ZN_ResConfirmGift>(&out);
        assert_eq!((reply.result, reply.gift_id, reply.count, reply.item_id_lst[0]), (DLH_ERR_SUCC, id, 1, ITEM));
        assert_eq!(reply.item_id_lst.len(), CONFIRM_ITEM_CAP);
        assert_eq!(one::<NtfUpdatePlayerProperty>(&out).reason, UPDATE_REASON_PRESENT);
        assert_eq!(one::<ZN2C_NtfPlayerGifts>(&out).gift_lst[0].state, EGIFTSTATE_CONFIRM);
        assert_eq!(one::<ZN2C_NtfPlayerGifts>(&z.rooms.take_outbox(BUYER)).oper_type, EGIFTOPERATION_MOD);
        assert_eq!(one::<C2ZN_ResConfirmGift>(&send(z, &mut receiver, &claim)).result, DLH_ERR_FAIL);
        let stored = z.store.load_player(RECEIVER).unwrap().unwrap();
        let items: Vec<_> = stored.props.iter().filter(|p| p.item_id == ITEM).collect();
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].avail_hours, items[0].expires_at), (168, NOW + 168 * 3600));
        assert!(z.store.load_player(BUYER).unwrap().unwrap().props.iter().all(|p| p.item_id != ITEM));
        z.on_disconnect(RECEIVER);
        let (_, next_profile) = login(z, RECEIVER);
        assert!(frames::<NtfPlayerProps>(&next_profile).iter().flat_map(|f| &f.props).any(|p| p.item_id == ITEM));
    }

    #[test]
    fn gift_cart_and_claim_transactions_roll_back_and_can_retry() {
        let mut f = Fixture::new();
        let db = rusqlite::Connection::open(f.dir.join("mail.sqlite3")).unwrap();
        let z = &mut f.zone;
        let (mut payer, _) = login(z, BUYER);
        let (mut receiver, _) = login(z, RECEIVER);
        let initial_mp = payer.session.as_ref().unwrap().state.wallet.mp;
        let mut cart = buy_request();
        cart.buy_type = EBUY_PRESENT_CAR;
        cart.commodities.push(ShopCommodity { price_index: 0, ..cart.commodities[0] });
        let req = ClientFrame { seq: 1, frame: cart.frame().unwrap() };

        db.execute_batch("CREATE TRIGGER fail_gift BEFORE INSERT ON rs_mail_gift BEGIN SELECT RAISE(ABORT, 'test'); END;").unwrap();
        assert_eq!(one::<ResBuyCommodity>(&z.handle_client(&mut payer, &req).unwrap()).result, err::SHOP_FAIL);
        assert_eq!(z.store.load_player(BUYER).unwrap().unwrap().wallet.mp, initial_mp);
        assert!(z.store.load_moneyflow(BUYER, 5).unwrap().is_empty());
        assert!(z.store.player_gifts(RECEIVER).unwrap().is_empty());
        db.execute_batch("DROP TRIGGER fail_gift").unwrap();
        let reply = one::<ResBuyCommodity>(&z.handle_client(&mut payer, &req).unwrap());
        assert_eq!((reply.result, reply.consume_mp, reply.commodities.len()), (err::SHOP_SUCC, 2250, 2));
        let gifts = one::<ZN2C_NtfPlayerGifts>(&z.rooms.take_outbox(RECEIVER));
        let mut note = present_request();
        note.info.count = 2;
        note.info.commodity_list.insert(0, PresentCommodity { commodity_id: GIFT, price_index: 0 });
        send(z, &mut payer, &note);
        assert_eq!(one::<ZN2C_NtfPresentMessage>(&z.rooms.take_outbox(RECEIVER)).info, note.info);
        let claim = C2ZN_ReqConfirmGift { gift_id: gifts.gift_lst[0].gift_id, friend_nick_name: "Alpha".into() };
        let req = ClientFrame { seq: 2, frame: claim.frame().unwrap() };

        db.execute_batch("CREATE TRIGGER fail_claim BEFORE INSERT ON player_inventory BEGIN SELECT RAISE(ABORT, 'test'); END;").unwrap();
        assert_eq!(one::<C2ZN_ResConfirmGift>(&z.handle_client(&mut receiver, &req).unwrap()).result, DLH_ERR_FAIL);
        assert!(!z.store.received_gift(RECEIVER, claim.gift_id).unwrap().unwrap().claimed);
        assert!(z.store.load_player(RECEIVER).unwrap().unwrap().props.iter().all(|p| p.item_id != ITEM));
        db.execute_batch("DROP TRIGGER fail_claim").unwrap();
        let mut stale = Client::new(RECEIVER);
        z.ensure_session(&mut stale).unwrap();
        assert_eq!(one::<C2ZN_ResConfirmGift>(&z.handle_client(&mut receiver, &req).unwrap()).result, DLH_ERR_SUCC);
        assert!(z.store.received_gift(RECEIVER, claim.gift_id).unwrap().unwrap().claimed);
        let second = C2ZN_ReqConfirmGift { gift_id: gifts.gift_lst[1].gift_id, ..claim };
        assert_eq!(one::<C2ZN_ResConfirmGift>(&send(z, &mut stale, &second)).result, DLH_ERR_SUCC);
        let saved = z.store.load_player(RECEIVER).unwrap().unwrap();
        let hours: Vec<_> = saved.props.iter().filter(|p| p.item_id == ITEM).map(|p| p.avail_hours).collect();
        assert_eq!(hours, [168, 72]);
    }

    #[test]
    fn rejected_gifts_do_not_charge_or_create_records() {
        let mut f = Fixture::new();
        let z = &mut f.zone;
        let (mut payer, _) = login(z, BUYER);
        let initial = payer.session.as_ref().unwrap().state.clone();
        let mut wrong_pay = buy_request();
        wrong_pay.pay_type = live::PAY_GP;
        assert_eq!(one::<ResBuyCommodity>(&send(z, &mut payer, &wrong_pay)).result, SHOP_ERR_PRESENTPAYTYPE);
        let mut unavailable = buy_request();
        unavailable.commodities[0].commodity_id = 200002;
        assert_eq!(one::<ResBuyCommodity>(&send(z, &mut payer, &unavailable)).result, SHOP_ERR_COMMODITY_CANNOTPRESENT);
        z.clock = || NOW - 1;
        assert_eq!(one::<ResBuyCommodity>(&send(z, &mut payer, &buy_request())).result, SNS_BEFRIEND_WITHIN_SEVENDAY);
        z.cfg.features.enable_gifts = false;
        assert_eq!(one::<ResBuyCommodity>(&send(z, &mut payer, &buy_request())).result, err::SHOP_FAIL);
        assert_eq!(payer.session.as_ref().unwrap().state, initial);
        assert_eq!(z.store.load_player(BUYER).unwrap().unwrap(), initial);
        assert!(z.store.player_gifts(RECEIVER).unwrap().is_empty());
    }
}
