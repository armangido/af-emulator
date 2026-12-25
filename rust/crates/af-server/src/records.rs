//! Profile queries. Each matching request gets one response on the requesting connection.
//! IDs, fields, fixed arrays and count links come from PH proto_c2zn.tdr (af_proto::records).
//! TGOnlineClient and TGOnlineMultiGameRoom expose Get* delegates. See each arm for the
//! sending and displaying functions. The client reads subsets of the stored structures.
//!
//! Inferred policy: trust the requested UIN over a stale nickname, use the current profile
//! name, and return ZONE_FAIL_NOACCOUNTEXIST for an unknown subject. Use ZONE_ERR_FAIL
//! for cross-player queries with only local or no observed callers. No GM override.
//! CL has a native declaration and an empty UI callback. Its display semantics, and which
//! unused fields the native delegates consume, remain unknown. Missing rows are zero.
//! No record is written by a client query, quit or load notification.
//!
//! Per-request replies and use of ZONE_ERR_SUCC in callbacks without a result check are
//! inferred. PL redaction is server-side enforcement of the UI gate. Mirroring PlayerUin
//! into PMRecord.Uin and the A005 Level mapping from RankLevel are inferred.
//!
//! Local training is separate. Inferred: send nonempty A368 just before the zone hints,
//! ignore repeated/unknown finishes and award zero GP pending an authenticated formula.
//! A369 has no score, XP or multiplayer result.

use af_proto::Message;
use af_proto::ids::err;
use af_proto::login::login_err;
use af_proto::records::*;
use af_tdr::frame::{AppFrame, ClientFrame};

use crate::lobby::Client;
use crate::{Result, ZoneError, ZoneService, decode};

pub(crate) const RECORDS_HANDLED: &[u16] = &[
    C2ZN_ReqPlayerPVPRecord::CMD,
    C2ZN_ReqPlayerPVERecord::CMD,
    C2ZN_ReqPlayerPLRecord::CMD,
    C2ZN_ReqPlayerCLRecord::CMD,
    C2ZN_ReqDailyRecord::CMD,
    C2ZN_ReqPlayerPVMRecord::CMD,
    C2ZN_ReqPlayerCTMRecord::CMD,
    C2ZN_ReqPlayerTTMRecord::CMD,
    C2ZN_ReqPlayerBIORecord::CMD,
    C2ZN_ReqPlayerMDMRecord::CMD,
    C2ZN_ReqPlayerPVETimes::CMD,
    C2ZN_ReqPlayerBIO2Record::CMD,
    C2ZN_ReqPlayerPPZRecord::CMD,
    C2ZN_ReqPlayerPZ2Record::CMD,
    C2ZN_ReqPlayerSV3Record::CMD,
    C2ZN_Ntf_FinishLocalMatch::CMD,
];

impl ZoneService {
    // GfxMovie_PlayerDetailInfo.OnLoad requires PlayerUin. OnResGetPVPData uses the
    // returned UIN to distinguish a comparison. Never truncate the wire's u64 to u32.
    // TGOnlineClient.ZONE_ERR_SUCC (33024) is tested by OnResGet*Data. Failure choices
    // are inferred from its ZONE_ERR_FAIL and ZONE_FAIL_NOACCOUNTEXIST constants.
    fn record_for<M: Message + Default>(&self, viewer: u32, target: u64, local_only: bool) -> Result<(M, u16, String)> {
        if local_only && target != u64::from(viewer) {
            return Ok((M::default(), err::ZONE_FAIL, String::new()));
        }
        if let Ok(uin) = u32::try_from(target) {
            let name = self.store.nickname_of(uin)?;
            if name.is_some() || uin == viewer {
                return Ok((self.store.player_record(uin)?, err::ZONE_SUCC, name.unwrap_or_default()));
            }
        }
        Ok((M::default(), login_err::NOACCOUNTEXIST, String::new()))
    }

    // GfxMovie_PlayerDetailInfo.bIsFriendOrTeammate checks the viewer's friend and team lists.
    pub(crate) fn friend_or_teammate(&self, viewer: u32, subject: u32) -> Result<bool> {
        if self.store.is_friend(viewer, subject)? {
            return Ok(true);
        }
        let Some((team, _)) = self.store.clan_of(viewer)? else { return Ok(false) };
        Ok(self.store.clan_of(subject)?.is_some_and(|(other, _)| team == other))
    }

    // TGame.exe 0x14f46b0..0x14f46ea scans all 16 bytes of LocalMode.InfoList,
    // appending each nonzero value as a finished mode (TGOnlinePlayerData.LocalMatchInfo).
    pub(crate) fn local_match_info(&self, uin: u32) -> Result<Option<AppFrame>> {
        let info_list = self.store.completed_local_modes(uin)?;
        if info_list.is_empty() {
            return Ok(None);
        }
        Ok(Some(ZN2C_NtfLocalMatchInfo { local_mode: LocalModeRecord { info_list } }.frame()?))
    }

    pub(crate) fn handle_record(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let body = &req.frame.body;
        // TGOnlineClient/TGOnlineMultiGameRoom.OnlineRequest_Get*Data take
        // (PlayerUin, PlayerNickName). Preserve the full named record with its extensions.
        macro_rules! profile {
            ($request:ty, $response:ty, $local_only:expr) => {{
                let target = decode::<$request>(body)?.player_uin;
                let (mut reply, result, name) = self.record_for::<$response>(c.uin, target, $local_only)?;
                reply.result = result;
                reply.player_uin = target;
                reply.player_nickname = name;
                reply
            }};
        }
        let frame = match req.frame.cmd {
            // GfxMovie_PlayerDetailInfo.ReqGetPVPData/ReqComparePVPData and ReqGetPVEData
            // -> OnResGetPVPData (totals, modes, gun kills) / OnResGetPVEData (maps, levels).
            C2ZN_ReqPlayerPVPRecord::CMD => profile!(C2ZN_ReqPlayerPVPRecord, ZN2C_ResPlayerPVPRecord, false).frame()?,
            C2ZN_ReqPlayerPVERecord::CMD => profile!(C2ZN_ReqPlayerPVERecord, ZN2C_ResPlayerPVERecord, false).frame()?,
            // TGOnlinePersonalGame.OnlineRequest_GetSingleMatchData (0x1530fe7).
            // 0x1548a80 checks PMRecord.IsAvailable == 1. Match the visibility branch
            // in GfxMovie_PlayerDetailInfo.OnResGetSingleMatchData before sending stats.
            C2ZN_ReqPlayerPLRecord::CMD => {
                let mut reply = profile!(C2ZN_ReqPlayerPLRecord, ZN2C_ResPlayerPLRecord, false);
                if reply.result == err::ZONE_SUCC {
                    let subject = u32::try_from(reply.player_uin).expect("validated profile UIN");
                    // F203 0x14baf58, GfxMovie_PlayerDetailInfo.OnResGetSingleMatchData.
                    // INFERRED: private overrides the visibility byte on personal records.
                    if let Some(private) = self.store.match_private(subject, 0)? {
                        reply.pm_record.is_available = u8::from(!private);
                    }
                    if reply.pm_record.is_available != 1 && subject != c.uin && !self.friend_or_teammate(c.uin, subject)? {
                        reply = ZN2C_ResPlayerPLRecord {
                            result: reply.result,
                            player_uin: reply.player_uin,
                            player_nickname: reply.player_nickname,
                            ..Default::default()
                        };
                    }
                    reply.pm_record.uin = reply.player_uin;
                }
                reply.frame()?
            }
            // TGOnlineClient.OnlineRequest_GetTeamMatchData / GfxMovie_PlayerDetailInfo.OnResTeamMatchData
            // (empty). A129/A12A pairing and CL score, rank and award fields are metalib-only.
            C2ZN_ReqPlayerCLRecord::CMD => profile!(C2ZN_ReqPlayerCLRecord, ZN2C_ResPlayerCLRecord, true).frame()?,
            // GfxMovie_QuitGame.OnLoad and GfxMovie_RankList.UpdateListByType request local UIN.
            // Both OnGetPlayerDailyRecord delegates take Result, PlayerUin and PlayerDailyRecord.
            C2ZN_ReqDailyRecord::CMD => {
                let target = decode::<C2ZN_ReqDailyRecord>(body)?.player_uin;
                let (mut reply, result, _) = self.record_for::<ZN2C_ResDailyRecord>(c.uin, target, true)?;
                reply.result = result;
                reply.player_uin = target;
                reply.frame()?
            }
            // GfxMovie_PlayerDetailInfo.ReqGetPVMData sends all six for the selected player.
            // OnResGet{PVM,CTM,TTM,BIO,MDM,BIO2}Data take PlayerPVMData or integer arrays.
            // TGame.exe reply reads in that order (first is a log xref):
            // 0x14d2804, 0x1535670, 0x1535820, 0x1535a00, 0x1535eb0, 0x1535c30.
            C2ZN_ReqPlayerPVMRecord::CMD => profile!(C2ZN_ReqPlayerPVMRecord, ZN2C_ResPlayerPVMRecord, false).frame()?,
            C2ZN_ReqPlayerCTMRecord::CMD => profile!(C2ZN_ReqPlayerCTMRecord, ZN2C_ResPlayerCTMRecord, false).frame()?,
            C2ZN_ReqPlayerTTMRecord::CMD => profile!(C2ZN_ReqPlayerTTMRecord, ZN2C_ResPlayerTTMRecord, false).frame()?,
            C2ZN_ReqPlayerBIORecord::CMD => profile!(C2ZN_ReqPlayerBIORecord, ZN2C_ResPlayerBIORecord, false).frame()?,
            C2ZN_ReqPlayerMDMRecord::CMD => profile!(C2ZN_ReqPlayerMDMRecord, ZN2C_ResPlayerMDMRecord, false).frame()?,
            C2ZN_ReqPlayerBIO2Record::CMD => profile!(C2ZN_ReqPlayerBIO2Record, ZN2C_ResPlayerBIO2Record, false).frame()?,
            // GfxMovie_MultiPlayerRoom.OnLoad -> OnlineRequest_GetPVEGameStatus (0x1530ca1).
            // 0x1536440 forwards Result, UIN, SV/IF/LD/ATD to OnResGetPVEGameStatus.
            C2ZN_ReqPlayerPVETimes::CMD => {
                let target = decode::<C2ZN_ReqPlayerPVETimes>(body)?.uin;
                let (mut reply, result, _) = self.record_for::<ZN2C_ResPlayerPVETimes>(c.uin, target, true)?;
                reply.result = result;
                reply.uin = target;
                reply.frame()?
            }
            // TGOnlineClient.Get{PPZ,PZ2,SV3}Data request/response log xrefs respectively:
            // 0x14c0960/0x14d260b, 0x14c0b40/0x14d5924, 0x14c0d20/0x14d5c41.
            // GfxMovie_PlayerDetailInfo.OnResGet*Data reads zombie totals/arrays and SV3
            // submodes. TGOnlineMultiGameRoom.bCanEnterSuperHeroRoom requests local SV3.
            C2ZN_ReqPlayerPPZRecord::CMD => profile!(C2ZN_ReqPlayerPPZRecord, ZN2C_ResPlayerPPZRecord, true).frame()?,
            C2ZN_ReqPlayerPZ2Record::CMD => profile!(C2ZN_ReqPlayerPZ2Record, ZN2C_ResPlayerPZ2Record, true).frame()?,
            C2ZN_ReqPlayerSV3Record::CMD => profile!(C2ZN_ReqPlayerSV3Record, ZN2C_ResPlayerSV3Record, true).frame()?,
            // TGGfxUISceneClient.OnCallBackNewGuideOpened -> GfxMovie_NewGuide.NotifyFinishTask
            // -> TGOnlineClient.OnlineRequest_NotifyFinishNewGuidTask (0x14bc005, mode byte).
            C2ZN_Ntf_FinishLocalMatch::CMD => {
                let mode = decode::<C2ZN_Ntf_FinishLocalMatch>(body)?.local_mode_id;
                if !TRAINING_MODES.contains(&mode) {
                    return Ok(Vec::new());
                }
                self.ensure_session(c)?;
                // OnNtfFinishLocalMatch appends, so don't send duplicate entries. 0x14c9dca
                // forwards mode and RewardGP. The script displays GP but supplies no formula.
                if !self.store.finish_local_match(c.uin, mode)? {
                    return Ok(Vec::new());
                }
                ZN2C_Ntf_FinishLocalMatch { local_mode_id: mode, reward_gp: 0 }.frame()?
            }
            other => return Err(ZoneError::Unhandled(other)),
        };
        Ok(vec![frame])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_proto::TdrStruct;

    const OWNER: u32 = 10001;
    const VIEWER: u32 = 10002;

    fn setup() -> ZoneService {
        let mut z = crate::tests::service();
        for (uin, name) in [(OWNER, "Alpha"), (VIEWER, "Bravo")] {
            z.open_session(uin).unwrap();
            assert!(z.store.claim_nickname(uin, name).unwrap());
        }
        z
    }

    fn query<M: Message>(z: &mut ZoneService, viewer: u32, request: &impl Message) -> M {
        let req = ClientFrame { seq: 1, frame: request.frame().unwrap() };
        let out = z.handle_client(&mut Client::new(viewer), &req).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, M::CMD);
        assert!(z.rooms.take_outbox(OWNER).is_empty());
        M::from_bytes(&out[0].body).unwrap()
    }

    #[test]
    fn profile_queries_zero_then_stored_and_only_visible_to_allowed_viewers() {
        let mut z = setup();
        macro_rules! check {
            ($req:ident, $res:ident, $public:expr, $record:ident, $set:block) => {{
                let request = $req { player_uin: u64::from(OWNER), player_nickname: "stale".into() };
                let zero = $res {
                    result: err::ZONE_SUCC, player_uin: u64::from(OWNER), player_nickname: "Alpha".into(), ..Default::default()
                };
                let reply: $res = query(&mut z, OWNER, &request);
                assert_eq!(reply.to_bytes().unwrap(), zero.to_bytes().unwrap());
                let mut $record = $res::default();
                $set
                z.store.save_player_record(OWNER, &$record).unwrap();
                let expected = $res {
                    result: zero.result, player_uin: zero.player_uin, player_nickname: zero.player_nickname, ..$record
                };
                let reply: $res = query(&mut z, OWNER, &request);
                assert_eq!(reply.to_bytes().unwrap(), expected.to_bytes().unwrap());
                let peer: $res = query(&mut z, VIEWER, &request);
                if $public {
                    assert_eq!(peer, reply);
                } else {
                    let denied = $res { result: err::ZONE_FAIL, player_uin: request.player_uin, ..Default::default() };
                    assert_eq!(peer.to_bytes().unwrap(), denied.to_bytes().unwrap());
                }
            }};
        }
        check!(C2ZN_ReqPlayerPVPRecord, ZN2C_ResPlayerPVPRecord, true, r, {
            r.pvp_record.times_kill = 35;
            r.pvp_kill_record.times_rifle = 17;
            r.pvp_ext1_record.mode_record.push(PVPModeRecord { times_win: 4, ..Default::default() });
        });
        check!(C2ZN_ReqPlayerPVERecord, ZN2C_ResPlayerPVERecord, true, r, {
            r.pve_record.times_win = 9;
            r.pve_sv_altar_record.mode_record.push(PVESubModeRecord {
                cyborg_count: 1,
                cyborg_record: vec![CyborgRecord { cyborg_type: 3, kill_count: 2, head_shot_count: 1 }],
                ..Default::default()
            });
            r.pve_if2_record.game_mode = 12;
        });
        check!(C2ZN_ReqPlayerCLRecord, ZN2C_ResPlayerCLRecord, false, r, {
            r.cl_score = 234;
            r.cl_level_require_match_count = 8;
        });
        check!(C2ZN_ReqPlayerPVMRecord, ZN2C_ResPlayerPVMRecord, true, r, {
            r.pvm_record.m_kill = 18;
        });
        check!(C2ZN_ReqPlayerCTMRecord, ZN2C_ResPlayerCTMRecord, true, r, {
            r.ctm_record.game_times = 3;
        });
        check!(C2ZN_ReqPlayerTTMRecord, ZN2C_ResPlayerTTMRecord, true, r, {
            r.ttm_record.destroy_base = 5;
        });
        check!(C2ZN_ReqPlayerBIORecord, ZN2C_ResPlayerBIORecord, true, r, {
            r.bio_record.times_kill = u64::MAX;
        });
        check!(C2ZN_ReqPlayerMDMRecord, ZN2C_ResPlayerMDMRecord, true, r, {
            r.mdm_record.destroy_core = 3;
        });
        check!(C2ZN_ReqPlayerBIO2Record, ZN2C_ResPlayerBIO2Record, true, r, {
            r.bio2_record.times_zombie_pickup = 10;
        });
        check!(C2ZN_ReqPlayerPPZRecord, ZN2C_ResPlayerPPZRecord, false, r, {
            r.ppz_record.zombie_use_count = 1;
            r.ppz_record.zombie_record.push(PPZZombieRecord { zombie_assist: 4, ..Default::default() });
        });
        check!(C2ZN_ReqPlayerPZ2Record, ZN2C_ResPlayerPZ2Record, false, r, {
            r.pz2_record.game_times = 8;
        });
        check!(C2ZN_ReqPlayerSV3Record, ZN2C_ResPlayerSV3Record, false, r, {
            r.sv3_record.mode_record.push(PVESubModeRecord { top_record: 63, ..Default::default() });
        });
    }

    #[test]
    fn daily_and_pve_status_use_the_local_uin() {
        let mut z = setup();
        let uin = u64::from(OWNER);
        let daily = C2ZN_ReqDailyRecord { player_uin: uin };
        let times = C2ZN_ReqPlayerPVETimes { uin };
        let mut d = ZN2C_ResDailyRecord { player_uin: uin, result: err::ZONE_SUCC, ..Default::default() };
        let mut t = ZN2C_ResPlayerPVETimes { uin, result: err::ZONE_SUCC, ..Default::default() };
        assert_eq!(query::<ZN2C_ResDailyRecord>(&mut z, OWNER, &daily), d);
        assert_eq!(query::<ZN2C_ResPlayerPVETimes>(&mut z, OWNER, &times), t);
        d.daily_record.exp_win = 72;
        d.daily_record_ext1.sv_daily.top_score = 123;
        t = ZN2C_ResPlayerPVETimes { sv_times: 3, if_times: 1, ld_times: 2, atd_times: 4, ..t };
        z.store.save_player_record(OWNER, &d).unwrap();
        z.store.save_player_record(OWNER, &t).unwrap();
        assert_eq!(query::<ZN2C_ResDailyRecord>(&mut z, OWNER, &daily), d);
        assert_eq!(query::<ZN2C_ResPlayerPVETimes>(&mut z, OWNER, &times), t);
        let denied: ZN2C_ResDailyRecord = query(&mut z, VIEWER, &daily);
        assert_eq!(denied, ZN2C_ResDailyRecord { player_uin: uin, result: err::ZONE_FAIL, ..Default::default() });
        let denied: ZN2C_ResPlayerPVETimes = query(&mut z, VIEWER, &times);
        assert_eq!(denied, ZN2C_ResPlayerPVETimes { uin, result: err::ZONE_FAIL, ..Default::default() });
    }

    #[test]
    fn personal_visibility_includes_friends_and_teammates() {
        let mut z = setup();
        let req = C2ZN_ReqPlayerPLRecord { player_uin: u64::from(OWNER), ..Default::default() };
        let empty: ZN2C_ResPlayerPLRecord = query(&mut z, OWNER, &req);
        assert_eq!(empty.pm_record.uin, req.player_uin);
        assert_eq!(empty.pm_record.fight_score, 0);
        assert_eq!(empty.result, err::ZONE_SUCC);
        let mut stored = empty.clone();
        stored.pm_record.fight_score = 150;
        stored.award_expected_mp = 12;
        z.store.save_player_record(OWNER, &stored).unwrap();
        assert_eq!(query::<ZN2C_ResPlayerPLRecord>(&mut z, OWNER, &req), stored);
        assert_eq!(query::<ZN2C_ResPlayerPLRecord>(&mut z, VIEWER, &req), empty);
        z.store.add_friends(VIEWER, OWNER, 1).unwrap();
        assert_eq!(query::<ZN2C_ResPlayerPLRecord>(&mut z, VIEWER, &req), stored);
        let third = 10003;
        z.open_session(third).unwrap();
        let team = af_store::Clan { name: "Squad".into(), captain_uin: OWNER, max_members: 2, ..Default::default() };
        let id = z.store.create_clan(&team, 1).unwrap().unwrap();
        assert!(z.store.add_clan_member(id, third, 4, 1).unwrap());
        assert_eq!(query::<ZN2C_ResPlayerPLRecord>(&mut z, third, &req), stored);
        stored.pm_record.is_available = 1;
        z.store.save_player_record(OWNER, &stored).unwrap();
        z.open_session(10004).unwrap();
        assert_eq!(query::<ZN2C_ResPlayerPLRecord>(&mut z, 10004, &req), stored);
    }

    #[test]
    fn training_finish_persists_once_and_replays_only_to_the_owner() {
        let mut z = setup();
        let before = z.store.load_player(OWNER).unwrap().unwrap();
        assert!(z.local_match_info(OWNER).unwrap().is_none());
        for &mode in TRAINING_MODES.iter().rev() {
            let request = C2ZN_Ntf_FinishLocalMatch { local_mode_id: mode };
            let reply: ZN2C_Ntf_FinishLocalMatch = query(&mut z, OWNER, &request);
            assert_eq!((reply.local_mode_id, reply.reward_gp), (mode, 0));
        }
        let mut client = Client::new(OWNER);
        for mode in [0, 1, 6, 255] {
            let frame = C2ZN_Ntf_FinishLocalMatch { local_mode_id: mode }.frame().unwrap();
            assert!(z.handle_client(&mut client, &ClientFrame { seq: 1, frame }).unwrap().is_empty());
        }
        let after = z.store.load_player(OWNER).unwrap().unwrap();
        assert_eq!((after.experience, after.wallet), (before.experience, before.wallet));
        assert!(z.local_match_info(VIEWER).unwrap().is_none());
        z.on_transport_ready(&mut client, true).unwrap();
        let req = ClientFrame { seq: 2, frame: AppFrame::zone(af_proto::login::cmd::NTF_ANTIBOTCLIVER, vec![]) };
        let frames = z.handle_client(&mut client, &req).unwrap();
        assert_eq!(frames.last().unwrap().cmd, af_proto::login::cmd::NTF_ZONE_HINTS);
        let before_training = &frames[..frames.len() - 2];
        assert!(before_training.iter().any(|f| f.cmd == af_proto::mail::ZN2C_NtfOfflineMsgList::CMD));
        let info = &frames[frames.len() - 2];
        assert_eq!(info.cmd, ZN2C_NtfLocalMatchInfo::CMD);
        assert_eq!(info.body, [1, 2, 3, 4, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn client_cannot_submit_a_scoreboard_or_replace_a_record() {
        let mut z = setup();
        let mut c = Client::new(OWNER);
        z.ensure_session(&mut c).unwrap();
        let before = z.store.load_player(OWNER).unwrap().unwrap();
        let mut forged = ZN2C_ResDailyRecord { player_uin: u64::from(OWNER), ..Default::default() };
        forged.daily_record.exp_win = 400;
        for frame in [forged.frame().unwrap(), AppFrame::zone(0xa11b, vec![0; 12])] {
            let req = ClientFrame { seq: 1, frame };
            assert!(matches!(z.handle_client(&mut c, &req), Err(ZoneError::Unhandled(_))));
        }
        let after = z.store.load_player(OWNER).unwrap().unwrap();
        assert_eq!((after.experience, after.wallet), (before.experience, before.wallet));
        assert_eq!(z.store.player_record::<ZN2C_ResDailyRecord>(OWNER).unwrap(), ZN2C_ResDailyRecord::default());
    }

    #[test]
    fn malformed_and_missing_targets_cannot_alias_a_profile() {
        let mut z = setup();
        for target in [999999, (1u64 << 32) + u64::from(OWNER)] {
            let request = C2ZN_ReqPlayerPVPRecord { player_uin: target, player_nickname: "Alpha".into() };
            let reply: ZN2C_ResPlayerPVPRecord = query(&mut z, OWNER, &request);
            assert_eq!((reply.player_uin, reply.result), (target, login_err::NOACCOUNTEXIST));
        }
        for &cmd in RECORDS_HANDLED {
            let req = ClientFrame { seq: 1, frame: AppFrame::zone(cmd, vec![]) };
            assert!(matches!(z.handle_client(&mut Client::new(OWNER), &req), Err(ZoneError::Decode { .. })));
        }
        assert!(z.store.load_player(999999).unwrap().is_none());
    }
}

#[cfg(test)]
mod progression {
    use af_proto::{NtfPlayerInfo, TdrStruct};
    use std::fmt::Write;

    #[test]
    fn profile_level_uses_stored_experience_and_rank_thresholds() {
        let mut z = crate::tests::service();
        let mut ranks = String::new();
        // Synthetic thresholds exercise the lookup independently of a PH installation.
        for level in 0..=100 {
            writeln!(ranks, "RankDatas = (Level = {level}, ExpValue = {})", (level - 1).max(0) * 50).unwrap();
        }
        z.catalog.load_ranks(ranks.as_bytes()).unwrap();
        assert!(z.catalog.load_ranks(b"RankDatas=(Level=2,ExpValue=100)").is_err());
        let mut player = z.open_session(10001).unwrap();
        for (xp, level) in [(0, 1), (49, 1), (50, 2), (149, 3), (4950, 100), (i32::MAX, 100)] {
            player.state.experience = xp;
            z.store.save_player(&player.state, &[], "test").unwrap();
            let current = z.open_session(10001).unwrap();
            let frame = z.player_info_frame(&current, true).unwrap();
            let info = NtfPlayerInfo::from_bytes(&frame.body).unwrap().info;
            assert_eq!((info.experience, info.level), (xp, level));
        }
    }
}
