//! Daily lobby messages. PH ScriptText evidence is cited at each branch.
//! INFERRED: one reply on the requesting connection only, echo identifiers,
//! default empty lists/zero amounts and generic failure where no server
//! data is available. Feedback stays private in SQLite, with no push.
//! NOT DERIVED: campaign schedules, draw selection, full reset scope,
//! gift pack contents and reward eligibility. No client-provided payout.
//! NOT DERIVED: A200/A201 have ID macros only, no C2ZNPkgBody arms. Never alias A008.
mod items;
mod ranks;
#[cfg(test)]
mod tests;

use crate::lobby::Client;
use crate::{Result, ZoneError, ZoneService, decode};
use af_proto::Message;
use af_proto::daily::{code::*, *};
use af_proto::ids::err;
use af_tdr::frame::{AppFrame, ClientFrame};

pub(crate) const DAILY_HANDLED: &[u16] = &[
    C2ZN_Req_RankTotal::CMD,
    C2ZN_Req_RankDaily::CMD,
    C2ZN_Req_DailyAward::CMD,
    C2ZN_Req_IsAwardedDaily::CMD,
    C2ZN_ReqStartLuckyDraw::CMD,
    C2ZN_ReqLuckyDrawing::CMD,
    C2ZN_NtfStopLuckyDraw::CMD,
    C2ZN_ReqUseCard::CMD,
    C2ZN_NtfCommitVote::CMD,
    C2ZN_NtfSuggestion::CMD,
    C2ZN_NtfComplaint::CMD,
    C2ZN_ReqPropExchange::CMD,
    C2ZN_ReqRewardCardExchange::CMD,
    C2ZN_ReqFortuneExchange::CMD,
    C2ZN_ReqCalendar::CMD,
    C2ZN_NtfButton::CMD,
    C2ZN_ReqCheckActv::CMD,
    C2ZN_ReqPlayerActvList::CMD,
    C2ZN_NtfDailyNoticeFill::CMD,
    C2ZN_ReqPVETopRecord::CMD,
    C2ZN_ReqChangeRoleName::CMD,
    C2ZN_ReqResetRecord::CMD,
    C2ZN_ReqResetPVPWinLose::CMD,
    C2ZN_ReqLotteryBuyBullet::CMD,
    C2ZN_ReqLotteryFire::CMD,
    C2ZN_ReqLotteryExchange::CMD,
    C2ZN_ReqLotteryMarquee::CMD,
    C2ZN_ReqNewModeVoteStat::CMD,
    C2ZN_NtfNewModeVote::CMD,
];

impl ZoneService {
    pub(crate) fn handle_daily(&mut self, c: &mut Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let body = &req.frame.body;
        let reply = match req.frame.cmd {
            // GfxMovie_RankList.UpdateListByType sends local UIN and list key.
            C2ZN_Req_RankTotal::CMD => {
                let r = decode::<C2ZN_Req_RankTotal>(body)?;
                let list = self.rank_list(r.type_, None)?;
                ZN2C_Res_RankTotal {
                    uin: r.uin,
                    type_: r.type_,
                    cnt: list.len() as u8,
                    list,
                }
                .frame()?
            }
            C2ZN_Req_RankDaily::CMD => {
                let r = decode::<C2ZN_Req_RankDaily>(body)?;
                let list = self.rank_list(r.type_, Some(r.date))?;
                ZN2C_Res_RankDaily {
                    uin: r.uin,
                    type_: r.type_,
                    date: r.date,
                    cnt: list.len() as u8,
                    list,
                }
                .frame()?
            }
            // TGRankListManager.GetPlayerListAwardInfo requires bHasAward.
            // PH DefaultRankList.ini has false on both daily boards. No claims.
            // GfxMovie_RankList.GetAward -> GetAwardResponse handles RANK_FAIL.
            // TGame 0x153a8f3..0x153a938 reads Result/Award/Type/Date.
            // NOT DERIVED: payout eligibility, including any alternate boards.
            C2ZN_Req_DailyAward::CMD => {
                let r = decode::<C2ZN_Req_DailyAward>(body)?;
                ZN2C_Res_DailyAward {
                    uin: r.uin,
                    type_: r.type_,
                    date: r.date,
                    result: RANK_FAIL,
                    award: 0,
                }
                .frame()?
            }
            // GfxMovie_RankList.UpdateRankListAwardBtn checks the key and treats false as unclaimed
            // (TGame 0x153aa28..0x153aa30 reads Type/Date/Awarded).
            C2ZN_Req_IsAwardedDaily::CMD => {
                let r = decode::<C2ZN_Req_IsAwardedDaily>(body)?;
                ZN2C_Res_IsAwardedDaily {
                    uin: r.uin,
                    type_: r.type_,
                    date: r.date,
                    awarded: 0,
                }
                .frame()?
            }
            // TGOnlineActivity.OnlineRequest_ReqCalendar / OnReceiveCalendar,
            // GfxMovie_ActivitySystem.ShowActivityBoard / UpdateActivityUI.
            // NOT DERIVED: no live activity deployment or calendar epoch.
            C2ZN_ReqCalendar::CMD => {
                decode::<C2ZN_ReqCalendar>(body)?;
                ZN2C_NtfCalendar::default().frame()?
            }
            C2ZN_ReqPlayerActvList::CMD => {
                decode::<C2ZN_ReqPlayerActvList>(body)?;
                ZN2C_NtfPlayerActvList::default().frame()?
            }
            // GfxMovie_ActivitySystem.OnActivityButtonClick waits for OnAskRewardReturn for
            // these two buttons. Other results can mark a stage finished!
            C2ZN_NtfButton::CMD => {
                let r = decode::<C2ZN_NtfButton>(body)?;
                if !matches!(r.type_, EABTE_ASKAWARD | EABTE_GETFINISH) {
                    return Ok(vec![]);
                }
                failed_activity(r.id, r.stage).frame()?
            }
            // TGOnlineActivity.OnResCheckTimerActivity only reschedules TOOEARLY.
            C2ZN_ReqCheckActv::CMD => {
                let r = decode::<C2ZN_ReqCheckActv>(body)?;
                failed_activity(r.id, r.stage).frame()?
            }
            // TGActivityManager.CheckYestoday calls OnFillDailyNotice(0). OnDailyCheckAward
            // would display an actual award, so do not manufacture C118.
            C2ZN_NtfDailyNoticeFill::CMD => {
                decode::<C2ZN_NtfDailyNoticeFill>(body)?;
                return Ok(vec![]);
            }
            // GfxMovie_PVEScoreboard.OnShowChestMovie / OnResStartLuckyDraw
            // calls OnGetChestType. TGame 0x14c99d4 reads Score at +8.
            // Zero is below the first CommonDataLibrary threshold. NOT DERIVED:
            // no authoritative score, valid draw ID or chest selection table.
            C2ZN_ReqStartLuckyDraw::CMD => {
                decode::<C2ZN_ReqStartLuckyDraw>(body)?;
                ZN2C_ResStartLuckyDraw::default().frame()?
            }
            // GfxMovie_ChestMovie.OnResOpenLuckyChest, TGame 0x14d2a4e
            // skips the prop loop for count zero. No valid draw to advance.
            C2ZN_ReqLuckyDrawing::CMD => {
                let r = decode::<C2ZN_ReqLuckyDrawing>(body)?;
                ZN2C_ResLuckyDrawing {
                    valid_id: r.valid_id,
                    box_id: r.box_id,
                    ..Default::default()
                }
                .frame()?
            }
            // GfxMovie_ChestMovie.OnClose ends with OnlineRequest_NtfStopLuckyDraw.
            C2ZN_NtfStopLuckyDraw::CMD => {
                decode::<C2ZN_NtfStopLuckyDraw>(body)?;
                return Ok(vec![]);
            }
            C2ZN_ReqLotteryBuyBullet::CMD => return self.buy_bullets(c, decode(body)?),
            C2ZN_ReqLotteryExchange::CMD => return self.exchange_parts(c, decode(body)?),
            // GfxMovie_LotteryUI.OnFire / OnLotteryFireReturn decrements only for nonzero.
            // DefaultLotteryLibrary.ini LotteryInfoDatas D9 has no PH item.
            // NOT DERIVED: hit count or PresentPosition selection from ChanceRate.
            C2ZN_ReqLotteryFire::CMD => {
                decode::<C2ZN_ReqLotteryFire>(body)?;
                ZN2C_ResLotteryFire::default().frame()?
            }
            // GfxMovie_LotteryUI.RequestLotteryMarquee / OnGetMarqueeReturn iterate gifts.
            C2ZN_ReqLotteryMarquee::CMD => {
                decode::<C2ZN_ReqLotteryMarquee>(body)?;
                ZN2C_ResLotteryMarquee::default().frame()?
            }
            // GfxMovie_AvatarRoom.OnConfrimExchangeProp / OnResExchangeProp.
            // TGItemLibrary.int Description100359..61 advertises names.
            // NOT DERIVED: exact grant IDs, quantities and periods.
            C2ZN_ReqPropExchange::CMD => {
                decode::<C2ZN_ReqPropExchange>(body)?;
                ZN2C_ResPropExchange { result: err::ZONE_FAIL }.frame()?
            }
            C2ZN_ReqRewardCardExchange::CMD => return self.exchange_cards(c, decode(body)?),
            // GfxMovie_AvatarRoom.OnResExchangeChest checks EXCHANGE_ERR_SUCC.
            // DefaultPVECryptWeaponBox.ini lists preview rates for 100501.
            // TGame 0x14bbdf4 requests one key. NOT DERIVED: EncryptionBoxPanel.t3
            // luck bonus or ExchangeChestSuccWithExp duplicate skill conversion.
            C2ZN_ReqFortuneExchange::CMD => {
                decode::<C2ZN_ReqFortuneExchange>(body)?;
                ZN2C_ResFortuneExchange {
                    result: EXCHANGE_ERR_FAIL,
                    ..Default::default()
                }
                .frame()?
            }
            // TGOnlineShopData.UseTheFunctionProp / OnUseFunctionCard.
            // NOT DERIVED: PH has no matching instant (2,8)/(3,2)/(3,3)
            // resource in DefaultItemLibrary. Do not credit from request IDs.
            C2ZN_ReqUseCard::CMD => {
                let r = decode::<C2ZN_ReqUseCard>(body)?;
                ZN2C_ResUseCard {
                    result: err::ZONE_FAIL,
                    func_type: r.func_type,
                    sub_func_type: r.sub_func_type,
                }
                .frame()?
            }
            C2ZN_ReqChangeRoleName::CMD => return self.rename(c, decode(body)?),
            // EquipTheClearRecord / TGOnlineLocalPlayerData.OnClearMatchRecordData.
            // NOT DERIVED: which records to erase. Preserve both card and data.
            C2ZN_ReqResetRecord::CMD => {
                decode::<C2ZN_ReqResetRecord>(body)?;
                ZN2C_ResResetRecord { result: err::ZONE_FAIL }.frame()?
            }
            C2ZN_ReqResetPVPWinLose::CMD => {
                decode::<C2ZN_ReqResetPVPWinLose>(body)?;
                return self.reset_win_loss(c);
            }
            C2ZN_ReqPVETopRecord::CMD => {
                let Some(top) = ranks::pve_top(decode(body)?) else {
                    return Ok(vec![]);
                };
                top.frame()?
            }
            // GfxMovie_NewModeNotice.TimerUpdate / UpdateModeStateUI merge
            // absolute counts by ModeId. INFERRED: zone-wide totals in ID order.
            C2ZN_ReqNewModeVoteStat::CMD => {
                decode::<C2ZN_ReqNewModeVoteStat>(body)?;
                let vote = self.store.mode_counts()?;
                ZN2C_ResNewModeVoteStat {
                    count: vote.len() as u32,
                    vote,
                }
                .frame()?
            }
            // OnVote uses Flags.Low only. TGame 0x14bb488 sets IsWill for true.
            C2ZN_NtfNewModeVote::CMD => {
                let v = decode::<C2ZN_NtfNewModeVote>(body)?;
                if v.mode_id < 32 && v.is_will <= 1 && self.store.has_profile(c.uin)? {
                    self.store.mode_vote(c.uin, v.mode_id, v.is_will == 1)?;
                }
                return Ok(vec![]);
            }
            // TGOnlineClient.OnlineRequest_SubmitVoteResult (no UI consumer found),
            // GfxMovie_FeedSuggestion.OnCommitOk, GfxMovie_Complaint.OnConfirm.
            // NOT DERIVED: downstream vote analysis and moderation.
            cmd @ (C2ZN_NtfCommitVote::CMD | C2ZN_NtfSuggestion::CMD | C2ZN_NtfComplaint::CMD) => {
                match cmd {
                    C2ZN_NtfCommitVote::CMD => {
                        decode::<C2ZN_NtfCommitVote>(body)?;
                    }
                    C2ZN_NtfSuggestion::CMD => {
                        decode::<C2ZN_NtfSuggestion>(body)?;
                    }
                    _ => {
                        decode::<C2ZN_NtfComplaint>(body)?;
                    }
                }
                if self.store.has_profile(c.uin)? {
                    self.store.save_feedback(c.uin, cmd, body)?;
                }
                return Ok(vec![]);
            }
            other => return Err(ZoneError::Unhandled(other)),
        };
        Ok(vec![reply])
    }
}

fn failed_activity(id: i32, stage: i16) -> ZN2C_ResCheckActv {
    ZN2C_ResCheckActv {
        result: ACTV_ERR_ASKAWARD_FAIL,
        id,
        stage,
        delta_value: 0,
    }
}
