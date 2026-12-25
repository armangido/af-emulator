use super::*;
use af_proto::records::*;
use std::cmp::Reverse;

impl ZoneService {
    pub(super) fn rank_list(&self, kind: u8, date: Option<u8>) -> Result<Vec<PlayerRankInfo>> {
        // GfxMovie_RankList.OnGetPlayerDailyRecord sets date 1. NOT DERIVED:
        // historical dates, snapshot rollover, rank changes and Extend01.
        // INFERRED: read the same current snapshot as the client's DailyRecord
        // query, without synthesizing a reset clock. Ignore zero/missing scores.
        // NOT DERIVED: type 21 has its request commented out in
        // GfxMovie_RankList.UpdateListByType. No score for that board.
        match (date, kind) {
            (Some(1), RANK_DAILY_EXP | RANK_DAILY_NZCONSUME) | (None, RANK_EXP..=RANK_KNIFE | RANK_PL..=RANK_PL_HEADSHOT) => {}
            _ => return Ok(vec![]),
        }
        let mut list = Vec::new();
        for (uin, nick, expe) in self.store.ranked_profiles()? {
            let value = match kind {
                // TGRankListManager.GetMyData
                RANK_EXP => expe,
                RANK_ACH => self.achievement_score(uin)?,
                // GfxMovie_RankList.OnResGetCTMData/TTMData read element 3:
                // TGame 0x1535712 / 0x15358c2 load KillTimes (+0x36).
                // OnResGetMDMData reads index 3 (+0x32 TopScore, 0x1535f52).
                // OnResGetBIOData index 13 (+0x62 TimesKill low, 0x1535bb0).
                RANK_CTM => {
                    self.store
                        .player_record::<ZN2C_ResPlayerCTMRecord>(uin)?
                        .ctm_record
                        .kill_times
                }
                RANK_TTM => {
                    self.store
                        .player_record::<ZN2C_ResPlayerTTMRecord>(uin)?
                        .ttm_record
                        .kill_times
                }
                RANK_MDM => self.store.player_record::<ZN2C_ResPlayerMDMRecord>(uin)?.mdm_record.top_score,
                RANK_BIO => {
                    self.store
                        .player_record::<ZN2C_ResPlayerBIORecord>(uin)?
                        .bio_record
                        .times_kill as u32
                }
                // TGTaskManager.GetTaskFinishedSum adds TaskInfoDone.Count.
                // INFERRED: use all persisted finishes, without UI filters.
                RANK_MIS => self.store.mission_finishes(uin)?.iter().map(|f| u32::from(f.times)).sum(),
                // OnResGetSingleMatchData and TGRankListManager.GetMyData.
                // INFERRED: only public PL snapshots, truncate fractional
                // percentages to the integer Value carried by PlayerRankInfo.
                RANK_PL | RANK_PL_KD | RANK_PL_HEADSHOT => {
                    let p = self.store.player_record::<ZN2C_ResPlayerPLRecord>(uin)?.pm_record;
                    if p.is_available != 1 {
                        continue;
                    }
                    match kind {
                        RANK_PL => p.fight_score.max(0) as u32,
                        RANK_PL_KD if p.times_be_killed == 0 => {
                            if p.times_kill > 0 {
                                255
                            } else {
                                0
                            }
                        }
                        RANK_PL_KD => p.times_kill.wrapping_mul(100) / p.times_be_killed,
                        _ => p.times_head_shot.wrapping_mul(100).checked_div(p.times_kill).unwrap_or(0),
                    }
                }
                // GfxMovie_RankList.OnGetPlayerDailyRecord
                RANK_DAILY_EXP | RANK_DAILY_NZCONSUME => {
                    let d = self.store.player_record::<ZN2C_ResDailyRecord>(uin)?.daily_record;
                    if kind == RANK_DAILY_EXP { d.exp_win } else { d.nz_consume }
                }
                // OnResGetPVMData and OnResGetPVEData take mode XP and
                // the maximum submode TopRecord for ID_MT_PVE_SV/IF/LD.
                RANK_PVM => self.store.player_record::<ZN2C_ResPlayerPVMRecord>(uin)?.pvm_record.exp,
                RANK_SV | RANK_IF | RANK_LD => {
                    let mode = match kind {
                        RANK_SV => 8193,
                        RANK_IF => 8194,
                        _ => 8195,
                    };
                    let r = self.store.player_record::<ZN2C_ResPlayerPVERecord>(uin)?;
                    r.pve_record
                        .mode_record
                        .iter()
                        .chain([&r.pve_sv_altar_record, &r.pve_ld_hideout_record, &r.pve_if2_record])
                        .filter(|m| m.game_mode == mode)
                        .flat_map(|m| &m.mode_record)
                        .map(|m| m.top_record)
                        .max()
                        .unwrap_or(0)
                }
                // GfxMovie_RankList.OnResGetPVPData
                _ => {
                    let r = self.store.player_record::<ZN2C_ResPlayerPVPRecord>(uin)?;
                    let p = r.pvp_record;
                    let guns = r.pvp_kill_record;
                    match kind {
                        RANK_PVP => p.times_kill,
                        RANK_HEADSHOT => p.times_headshot,
                        RANK_RIFLE => guns.times_rifle,
                        RANK_SNIPE => guns.times_snipe,
                        RANK_SMG => guns.times_smg,
                        RANK_EMMAGEE => guns.times_emmagee,
                        RANK_PISTOL => guns.times_pistol,
                        RANK_GRENADE => p.times_kill_by_bomb,
                        RANK_KNIFE => p.times_kill_by_melee,
                        _ => unreachable!(),
                    }
                }
            };
            if value != 0 {
                list.push(PlayerRankInfo {
                    uin: uin.into(),
                    nick,
                    expe,
                    value: value.into(),
                    ..Default::default()
                });
            }
        }
        // INFERRED: named zone profiles, descending score, stable UIN tie
        // break. Both PH List arrays hold at most 100 PlayerRankInfo entries.
        list.sort_unstable_by_key(|p| (Reverse(p.value), p.uin));
        list.truncate(100);
        Ok(list)
    }
}

// GfxMovie_PVETopRank.OnResGetPVETopRankList matches MapId. GameType
// selects the PH ZN2CPVETopStatis arm. NOT DERIVED: no verified per-map
// team results. Leave the three fixed level records empty. No default arm.
pub(super) fn pve_top(r: C2ZN_ReqPVETopRecord) -> Option<ZN2C_ResPVETopRecord> {
    use ZN2CPVETopStatis as Top;
    let map_id = r.map_id;
    let record = match r.game_type {
        259 => Top::SV3TopRecord(SVTopRecord {
            map_id,
            ..Default::default()
        }),
        8193 => Top::SVTopRecord(SVTopRecord {
            map_id,
            ..Default::default()
        }),
        8194 => Top::IFTopRecord(IFTopRecord {
            map_id,
            ..Default::default()
        }),
        8195 => Top::LDTopRecord(LDTopRecord {
            map_id,
            ..Default::default()
        }),
        8197 => Top::ATDTopRecord(ATDTopRecord {
            map_id,
            ..Default::default()
        }),
        _ => return None,
    };
    Some(ZN2C_ResPVETopRecord {
        game_type: r.game_type,
        record,
    })
}
