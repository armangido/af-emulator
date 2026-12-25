use super::*;
use af_proto::{
    login::*,
    mail::*,
    room::{ReqLeaveMatchRoom, ReqSwitchLocalChannel},
};

const A: u32 = 10001;
const B: u32 = 10002;

fn post<M: Message>(z: &mut ZoneService, c: &mut Client, r: M) -> Vec<AppFrame> {
    send(z, c, M::CMD, &r)
}

fn login(z: &mut ZoneService, uin: u32) -> (Client, Vec<AppFrame>) {
    let mut c = Client::new(uin);
    z.on_connect(uin);
    post(z, &mut c, ReqLogin::default());
    let out = post(z, &mut c, NtfAntibotCliVer(0));
    (c, out)
}

fn request() -> C2ZN_ReqAddFriend {
    C2ZN_ReqAddFriend { respondent_uin: B.into(), remark: "Hi".into(), ..Default::default() }
}

fn reply(id: u32) -> C2ZN_ResAddFriend {
    C2ZN_ResAddFriend { request_id: id, proposer_uin: A.into(), proposer_nickname: "Alpha".into(), result: sns_err::ADDFRIEND_AGREE }
}

fn inbox(frames: &[AppFrame]) -> Vec<ZN2C_OfflineMsg> {
    one::<ZN2C_NtfOfflineMsgList>(frames, ZN2C_NtfOfflineMsgList::CMD).msg_list
}

#[test]
fn offline_request_reopens_and_offline_result_and_deletion_keep_their_own_ids() {
    let mut z = svc();
    let path = std::env::temp_dir().join(format!("af-friend-{}-{}.db", std::process::id(), z.now()));
    z.store = af_store::Store::open(&path).unwrap();
    let mut a = player(&mut z, A, "Alpha");
    player(&mut z, B, "Bravo");
    z.on_disconnect(B);
    assert!(post(&mut z, &mut a, request()).is_empty());
    assert!(post(&mut z, &mut a, request()).is_empty());
    assert!(z.rooms.take_outbox(B).is_empty());
    drop(z);
    let mut z = svc();
    z.store = af_store::Store::open(&path).unwrap();
    let (mut b, out) = login(&mut z, B);
    assert!(!out.iter().any(|f| f.cmd == ZN2C_ReqAddFriend::CMD));
    // TGUI_FriendList.FilterMessageList would hide the saved A306 under NONE.
    let flags = one::<NtfPlayerInfo>(&out, NtfPlayerInfo::CMD).info.privacy_flags;
    assert_eq!(flags & PP_IDENTITY, PPT_ADD_BY_VERIFY);
    let msgs = inbox(&out);
    assert_eq!(msgs.len(), 1);
    let m = &msgs[0];
    assert_eq!((m.sender_uin, m.operator_id, m.sender_nickname.as_str()), (A.into(), EOMI_ADDFRIEND, "Alpha"));
    let bytes: Vec<_> = m.msg_content.blob_data.iter().map(|v| *v as u8).collect();
    assert_eq!(&bytes[..3], b"Hi\0");
    assert_eq!(&bytes[256..], &(m.msg_id as u32).to_le_bytes());
    let answer = reply(m.msg_id as u32);
    post(&mut z, &mut b, C2ZN_NtfReadOfflineMsg { msg_count: 1, msg_id_lst: vec![m.msg_id] });
    assert_eq!(inbox(&z.mail_frames(B).unwrap())[0].flags, EOMI_READ);
    let out = post(&mut z, &mut b, answer.clone());
    assert_eq!(one::<ZN2C_NtfSnsInfoList>(&out, ZN2C_NtfSnsInfoList::CMD).friend_count, 1);
    assert!(post(&mut z, &mut b, answer).is_empty());
    assert!(inbox(&z.mail_frames(B).unwrap()).is_empty());
    let (mut a, out) = login(&mut z, A);
    let msgs = inbox(&out);
    assert_eq!(msgs.len(), 1);
    assert_eq!((msgs[0].operator_id, msgs[0].sender_uin), (EOMI_ADDFRIEND_SUCC, B.into()));
    assert_ne!(m.msg_id, msgs[0].msg_id);
    assert_eq!(one::<ZN2C_NtfFriendName>(&out, ZN2C_NtfFriendName::CMD).friend_names, ["Bravo"]);
    z.on_disconnect(B);
    post(&mut z, &mut a, C2ZN_ReqDelFriend { friend_uin: B.into() });
    let (_, out) = login(&mut z, B);
    let deleted = inbox(&out);
    assert_eq!(deleted.len(), 1);
    assert_eq!((deleted[0].operator_id, deleted[0].sender_uin), (EOMI_DELFREIND, A.into()));
    assert!(deleted[0].msg_id > msgs[0].msg_id);
    assert!(z.store.friends(B).unwrap().is_empty());
    drop(z);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn requests_are_bound_to_both_parties_and_cannot_survive_delete_or_block() {
    let mut z = svc();
    let mut a = player(&mut z, A, "Alpha");
    let mut b = player(&mut z, B, "Bravo");
    let mut c = player(&mut z, 10003, "Charlie");
    for action in 0..3 {
        post(&mut z, &mut a, request());
        let m = one::<ZN2C_ReqAddFriend>(&z.rooms.take_outbox(B), ZN2C_ReqAddFriend::CMD);
        let yes = reply(m.request_id);
        post(&mut z, &mut c, yes.clone());
        post(&mut z, &mut b, C2ZN_ResAddFriend { proposer_uin: 10003, ..yes.clone() });
        post(&mut z, &mut b, C2ZN_ResAddFriend { result: sns_err::SUCC, ..yes.clone() });
        assert_eq!(z.store.mailbox(B).unwrap().len(), 1);
        match action {
            0 => {
                post(&mut z, &mut b, C2ZN_NtfDelOfflineMsg { msg_count: 1, msg_id_lst: vec![m.msg_id] });
            }
            1 => {
                post(&mut z, &mut b, C2ZN_ReqAddEnemy { enemy_uin: A.into(), ..Default::default() });
                let deny = post(&mut z, &mut b, C2ZN_ReqAddFriend { respondent_uin: A.into(), ..Default::default() });
                assert_eq!(one::<ZN2C_ResAddFriend>(&deny, ZN2C_ResAddFriend::CMD).result, sns_err::FRIEND_IN_ENEMY_LIST);
                let del = post(&mut z, &mut b, C2ZN_ReqDelEnemy { enemy_uin: A.into() });
                assert_eq!(one::<ZN2C_ResDelEnemy>(&del, ZN2C_ResDelEnemy::CMD).result, sns_err::SUCC);
            }
            _ => {
                z.on_disconnect(A);
                post(&mut z, &mut b, C2ZN_ResAddFriend { result: sns_err::ADDFRIEND_REFUSE, ..yes.clone() });
                let (_, out) = login(&mut z, A);
                assert_eq!(inbox(&out)[0].operator_id, EOMI_ADDFRIEND_FAIL);
            }
        }
        assert!(post(&mut z, &mut b, yes).is_empty());
        assert!(!z.store.is_friend(A, B).unwrap());
    }
}

#[test]
fn privacy_search_follow_and_presence_use_the_right_player_and_relation() {
    let mut z = svc();
    let mut a = player(&mut z, A, "Alpha");
    let mut b = player(&mut z, B, "Bravo");
    let flags = PF_ALLOW_FOLLOW_BY_STRANGER | 0x300;
    post(&mut z, &mut b, C2ZN_NtfSetPrivacyStatus { privacy_flags: flags });
    let find = C2ZN_ReqFindFriend { type_: 1, friend_uin: B.into(), ..Default::default() };
    let search = |z: &mut ZoneService, a: &mut Client, r| one::<ZN2C_ResFindFriend>(&post(z, a, r), ZN2C_ResFindFriend::CMD);
    assert_eq!(search(&mut z, &mut a, find.clone()).result, err::ZONE_FAIL);
    let named = search(&mut z, &mut a, C2ZN_ReqFindFriend { type_: 2, friend_nick_name: "Bravo".into(), ..Default::default() });
    assert_eq!((named.result, named.friend_privacy_flags), (err::ZONE_SUCC, flags));
    let deny = post(&mut z, &mut a, request());
    assert_eq!(one::<ZN2C_ResAddFriend>(&deny, ZN2C_ResAddFriend::CMD).result, sns_err::ADDFRIEND_REFUSE);
    let track = |z: &mut ZoneService, a: &mut Client| {
        one::<ZN2C_ResTrackFriend>(&post(z, a, C2ZN_ReqTrackFriend { friend_uin: B.into(), type_: 1 }), ZN2C_ResTrackFriend::CMD)
    };
    assert_eq!(track(&mut z, &mut a).result, sns_err::SUCC);
    let flags = flags | PPT_ADD_BY_VERIFY | PP_FIND_BY_UIN;
    post(&mut z, &mut b, C2ZN_NtfSetPrivacyStatus { privacy_flags: flags });
    assert_eq!(search(&mut z, &mut a, find).result, err::ZONE_SUCC);
    befriend(&mut z, &mut a, &mut b);
    assert_eq!(track(&mut z, &mut a).result, sns_err::TRACK_REFUSE);
    z.on_disconnect(A);
    // The login text preference must not suppress presence refreshes.
    assert_eq!(one::<ZN2C_NtfFriendLoginOut>(&z.rooms.take_outbox(B), ZN2C_NtfFriendLoginOut::CMD).type_, EFST_LOGOUT);
    z.on_connect(A);
    assert_eq!(one::<ZN2C_NtfFriendLoginOut>(&z.rooms.take_outbox(B), ZN2C_NtfFriendLoginOut::CMD).type_, EFST_LOGIN);
    z.on_disconnect(A);
    z.on_disconnect(B);
    let (mut a, _) = login(&mut z, A);
    assert_eq!(track(&mut z, &mut a).result, sns_err::NOT_LOGIN);
    let (_, out) = login(&mut z, B);
    assert_eq!(one::<NtfPlayerInfo>(&out, NtfPlayerInfo::CMD).info.privacy_flags, flags);
    assert_eq!(one::<ZN2C_NtfFriendLoginOut>(&z.rooms.take_outbox(A), ZN2C_NtfFriendLoginOut::CMD).type_, EFST_LOGIN);
}

#[test]
fn group_names_limits_rename_move_and_delete_survive_login() {
    let mut z = svc();
    let mut a = player(&mut z, A, "Alpha");
    let mut b = player(&mut z, B, "Bravo");
    befriend(&mut z, &mut a, &mut b);
    let add = |z: &mut ZoneService, c: &mut Client, name: &str| {
        one::<ZN2C_ResAddGroup>(&post(z, c, C2ZN_ReqAddGroup { group_name: name.into() }), ZN2C_ResAddGroup::CMD)
    };
    for invalid in ["", "Default", "default", "Blacklist"] {
        assert_eq!(add(&mut z, &mut a, invalid).result, sns_err::BAD_GROUP_NAME);
    }
    assert_eq!(add(&mut z, &mut a, "Team").result, sns_err::SUCC);
    assert_eq!(add(&mut z, &mut a, "Team").result, sns_err::BAD_GROUP_NAME);
    assert_eq!(add(&mut z, &mut a, "team").count, 2);
    let latin = "é".repeat(15);
    assert_eq!(add(&mut z, &mut a, &latin).count, 3);
    assert!(C2ZN_ReqAddGroup { group_name: "a".repeat(16) }.to_bytes().is_err());
    for i in 4..=MAX_FRIENDGROUP_NUM {
        assert_eq!(add(&mut z, &mut a, &i.to_string()).count, i as u16);
    }
    assert_eq!(add(&mut z, &mut a, "Full").result, sns_err::FAIL);
    post(&mut z, &mut a, C2ZN_ReqModFriendGroup { friend_uin: B.into(), new_group_id: 1 });
    for (name, result) in [("team", sns_err::BAD_GROUP_NAME), ("Squad", sns_err::SUCC)] {
        let out = post(&mut z, &mut a, C2ZN_ReqRenameGroup { sns_group_info: SnsGroupInfo { group_id: 1, group_name: name.into() } });
        assert_eq!(one::<ZN2C_ResRenameGroup>(&out, ZN2C_ResRenameGroup::CMD).result, result);
    }
    z.on_disconnect(A);
    let (mut a, out) = login(&mut z, A);
    let list = one::<ZN2C_NtfSnsInfoList>(&out, ZN2C_NtfSnsInfoList::CMD);
    assert_eq!((list.group_count, list.group_list[0].group_name.as_str(), list.friend_list[0].group_id), (10, "Squad", 1));
    assert_eq!(z.store.friends(B).unwrap()[0].group_id, 0);
    assert!(post(&mut z, &mut a, C2ZN_NtfDeleteGroup { group_id: 1 }).is_empty());
    assert_eq!(z.store.friends(A).unwrap()[0].group_id, 0);
    assert_eq!(add(&mut z, &mut a, "New").sns_group_info[0].group_id, 1);
}

#[test]
fn status_invite_and_track_match_the_actual_channel_room_and_recipient() {
    let mut z = svc();
    z.cfg =
        af_config::ServerToml::parse("[[channels]]\nname='East'\nsub_channels=['A','B']\n[[channels]]\nname='West'\nsub_channels=['C']")
            .unwrap();
    let mut a = player(&mut z, A, "Alpha");
    let mut b = player(&mut z, B, "Bravo");
    let mut c = player(&mut z, 10003, "Charlie");
    befriend(&mut z, &mut a, &mut b);
    send(&mut z, &mut a, room_cmd::REQ_SWITCHLOCALCHANNEL, &ReqSwitchLocalChannel(3));
    let poll = |z: &mut ZoneService, b: &mut Client| {
        one::<ZN2C_ResFriendStatus>(
            &post(z, b, C2ZN_ReqFriendsStatus { type_: EGSTE_SNS, ..Default::default() }),
            ZN2C_ResFriendStatus::CMD,
        )
        .friend_status_lst
        .remove(0)
    };
    assert_eq!(poll(&mut z, &mut b).address.sub_channel_id, 3);
    let empty = post(&mut z, &mut b, C2ZN_ReqFriendsStatus { type_: 4, ..Default::default() });
    assert_eq!(one::<ZN2C_ResFriendStatus>(&empty, ZN2C_ResFriendStatus::CMD).count, 0);
    send(
        &mut z,
        &mut a,
        room_cmd::REQ_CREATEMATCHROOM,
        &ReqCreateMatchRoom { name: "West".into(), password: "pw".into(), fighter_capacity: 8, ..Default::default() },
    );
    let status = poll(&mut z, &mut b);
    let addr = status.address;
    assert_eq!((addr.main_channel_id, addr.sub_channel_id, status.status), (2, 3, state::ONLINE));
    assert_ne!(addr.room_id, 0);
    let out = post(&mut z, &mut b, C2ZN_ReqTrackFriend { friend_uin: A.into(), type_: 1 });
    assert_eq!(one::<ZN2C_ResTrackFriend>(&out, ZN2C_ResTrackFriend::CMD).friend_address, addr);
    let invite = C2ZN_ReqInviteFriend { friend_uin: B.into() };
    post(&mut z, &mut a, invite.clone());
    let ask = one::<ZN2C_ReqInviteFriend>(&z.rooms.take_outbox(B), ZN2C_ReqInviteFriend::CMD);
    assert_eq!((ask.invite_address.main_channel_id, ask.invite_address.sub_channel_id), (2, 3));
    let no = C2ZN_ResInviteFriend { request_id: ask.request_id, invite_uin: A.into(), result: sns_err::INVITE_SPECIAL_PANEL, reason: 7 };
    post(&mut z, &mut c, no.clone());
    post(&mut z, &mut b, no);
    let res = one::<ZN2C_ResInviteFriend>(&z.rooms.take_outbox(A), ZN2C_ResInviteFriend::CMD);
    assert_eq!((res.result, res.reason), (sns_err::INVITE_SPECIAL_PANEL, 7));
    post(&mut z, &mut a, C2ZN_ReqInviteLocalPlayer { count: 1, uins: vec![B.into()] });
    assert!(!z.rooms.take_outbox(B).iter().any(|f| f.cmd == ZN2C_NtfInvitedIntoRoom::CMD));
    send(&mut z, &mut b, room_cmd::REQ_SWITCHLOCALCHANNEL, &ReqSwitchLocalChannel(3));
    post(&mut z, &mut a, C2ZN_ReqInviteLocalPlayer { count: 1, uins: vec![B.into()] });
    let local = one::<ZN2C_NtfInvitedIntoRoom>(&z.rooms.take_outbox(B), ZN2C_NtfInvitedIntoRoom::CMD);
    assert_eq!((local.invitee_uin, local.sub_channel_id), (A.into(), 3));
    let join = C2ZN_ReqTraceEnterMatchRoom { type_: 3, room_id: addr.room_id, friend_uin: A.into(), ..Default::default() };
    let out = post(&mut z, &mut b, join.clone());
    assert_eq!(one::<ZN2C_ResTraceEnterMatchRoom>(&out, ZN2C_ResTraceEnterMatchRoom::CMD).result, err::ZONE_SUCC);
    let same = post(&mut z, &mut a, invite.clone());
    assert_eq!(one::<ZN2C_ResInviteFriend>(&same, ZN2C_ResInviteFriend::CMD).result, sns_err::SAME_ADDR);
    send(&mut z, &mut b, room_cmd::REQ_LEAVEMATCHROOM, &ReqLeaveMatchRoom(0));
    let reused = post(&mut z, &mut b, join);
    assert_ne!(one::<ZN2C_ResTraceEnterMatchRoom>(&reused, ZN2C_ResTraceEnterMatchRoom::CMD).result, err::ZONE_SUCC);
    post(&mut z, &mut a, invite.clone());
    z.on_disconnect(B);
    assert!(!z.rooms.take_outbox(B).iter().any(|f| f.cmd == ZN2C_ReqInviteFriend::CMD));
    let off = post(&mut z, &mut a, invite);
    assert_eq!(one::<ZN2C_ResInviteFriend>(&off, ZN2C_ResInviteFriend::CMD).result, sns_err::NOT_LOGIN);
    send(&mut z, &mut a, room_cmd::REQ_LEAVEMATCHROOM, &ReqLeaveMatchRoom(0));
    let (mut b, _) = login(&mut z, B);
    assert_eq!(poll(&mut z, &mut b).address.room_id, 0);
}

#[test]
fn online_clans_exp_and_capacity_checks() {
    let mut z = svc();
    let mut a = player(&mut z, A, "Alpha");
    let mut b = player(&mut z, B, "Bravo");
    z.store.create_clan(&af_store::Clan { name: "West".into(), captain_uin: B, max_members: 10, ..Default::default() }, 1).unwrap();
    let list = post(&mut z, &mut a, C2ZN_ReqPlayerOnline::default());
    assert_eq!(one::<ZN2C_ResPlayerOnline>(&list, ZN2C_ResPlayerOnline::CMD).players[0].uin, u64::from(B));
    let clan = one::<ZN2C_ResPlayerOnlineClan>(&list, ZN2C_ResPlayerOnlineClan::CMD);
    assert_eq!(clan.clan_names[0], PlayerClanName { uin: B.into(), clan_name: "West".into() });
    let exp = post(&mut z, &mut a, C2ZN_ReqPlayerExp { count: 2, type_: 1, uins: vec![B.into(), A.into()] });
    assert_eq!(one::<ZN2C_ResPlayerExp>(&exp, ZN2C_ResPlayerExp::CMD).uins, [B as u64, A as u64]);
    let ghost = post(&mut z, &mut a, C2ZN_ReqAddEnemy { enemy_uin: 99999, ..Default::default() });
    assert_eq!(one::<ZN2C_ResAddEnemy>(&ghost, ZN2C_ResAddEnemy::CMD).result, sns_err::FAIL);
    post(&mut z, &mut a, request());
    let ask = one::<ZN2C_ReqAddFriend>(&z.rooms.take_outbox(B), ZN2C_ReqAddFriend::CMD);
    for u in 20000..20100 {
        z.store.add_friends(B, u, 1).unwrap();
        z.store.add_enemy(A, u, 1).unwrap();
    }
    post(&mut z, &mut b, reply(ask.request_id));
    assert_eq!(one::<ZN2C_ResAddFriend>(&z.rooms.take_outbox(A), ZN2C_ResAddFriend::CMD).result, sns_err::BEYOND_FRIEND_LIMIT);
    assert!(!z.store.is_friend(A, B).unwrap());
    let full = post(&mut z, &mut a, C2ZN_ReqAddEnemy { enemy_uin: B.into(), ..Default::default() });
    assert_eq!(one::<ZN2C_ResAddEnemy>(&full, ZN2C_ResAddEnemy::CMD).result, sns_err::BEYOND_ENEMY_LIMIT);
}
