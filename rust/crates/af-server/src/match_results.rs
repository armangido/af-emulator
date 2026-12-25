//! Common-room match exit and loading notifications.
//!
//! `TGPlayerController.Destroyed` and `UTGameViewportClient.SetProgressMessage` issue A117.
//! `TGPlayerController.PostBeginPlay` and `TGGfxUISceneClient.ConnectDSFailed` issue A11C.
//! The client reads the seat in A119/A11D and uses A122 bit 0 for the room's in-game state.
//!
//! Inferred zone behavior: use A119 for a loading failure, update everyone in the room on
//! departures including the caller, and send A122 after the last active seat changes. A118
//! precedes the caller's notifications. Repeated exits have no additional side effects.
//!
//! TGGame.EndGame calls TGOnlineDS.SendGameOverReport. In TGame.exe 0x15052f0 the DS
//! writes a leading word of 1 (0x1505324) and hands the packet to its transport (0x1507420).
//! TGOnlineScoreBoard receives ZN2C_NtfEndMatch at 0x155cb00 -> 0x155ad80.
//! TGScoreBoardController.GetHeadData and GfxMovie_Scoreboard.ShowOwnerPlayer consume
//! earned XP and GP. Neither an inbound zone report nor an award formula is defined by
//! proto_c2zn.tdr. A117/A11C cannot establish a result. Neither credits a player.

use af_proto::ids::err;
use af_proto::match_results::{C2ZN_ReqQuitMatch, ZN2C_NtfQuitMatch, ZN2C_NtfSyncMatchRoomState};
use af_proto::room::{NtfSetInMatch, ReqSetInMatch, ResQuitMatch, cmd, player};
use af_proto::Message;
use af_tdr::frame::{AppFrame, ClientFrame};

use crate::lobby::Client;
use crate::{Result, ZoneError, ZoneService, decode};

pub(crate) const MATCH_RESULTS_HANDLED: &[u16] = &[C2ZN_ReqQuitMatch::CMD, cmd::REQ_SETINMATCH];

impl ZoneService {
    pub(crate) fn handle_match_results(&mut self, client: &Client, req: &ClientFrame) -> Result<Vec<AppFrame>> {
        let uin = client.uin;
        let mut out = Vec::new();
        match req.frame.cmd {
            C2ZN_ReqQuitMatch::CMD => {
                // TGame.exe 0x152b9a0 forwards one caller-side byte (metalib Padding).
                // `Destroyed` and `SetProgressMessage` carry no match statistics.
                let _: C2ZN_ReqQuitMatch = decode(&req.frame.body)?;
                // TGame.exe 0x15344c0 forwards Result to the quit delegate. Retain the zone
                // success code (`TGOnlineMultiGameRoom.ZONE_ERR_SUCC`) for this acknowledgment.
                out.push(ResQuitMatch(err::ZONE_SUCC).frame()?);
            }
            cmd::REQ_SETINMATCH => {
                // TGame.exe 0x152bb20 sends the successful-load bool as one byte.
                let request: ReqSetInMatch = decode(&req.frame.body)?;
                if request.0 != 0 {
                    // TGame.exe 0x1534400 marks SeatIndex in-match. The movie's
                    // OnPlayerSetInMatch only updates other seats. Require a prior start/join.
                    if let Some(room) = self.rooms.room_of(uin).filter(|room| room.playing)
                        && let Some(member) = room.member(uin).filter(|member| member.state == player::STATE_IN_MATCH)
                    {
                        let frame = NtfSetInMatch(member.seat).frame()?;
                        self.rooms.notify(room.id, Some(uin), &frame);
                    }
                    return Ok(out);
                }
                // ConnectDSFailed resets the client's seat to PS_UNREADYTOMATCH. A119 is the
                // corresponding seat update for the room, inferred from 0x1534570.
            }
            other => return Err(ZoneError::Unhandled(other)),
        }

        self.matchmodes.finish_player(uin);
        if let Some((room, seat_index, waiting)) = self.rooms.leave_match(uin) {
            // TGame.exe 0x1534570 reads SeatIndex and `OnPlayerQuitMatch` refreshes that seat
            // for peers and for the caller. Inferred broadcast scope and ordering.
            let frame = ZN2C_NtfQuitMatch { seat_index }.frame()?;
            self.rooms.notify(room, Some(uin), &frame);
            out.push(frame);
            if waiting {
                // TGame.exe 0x15346d0 reads RoomFlags bit 0. Clearing it takes the waiting
                // branch in `GfxMovie_MultiPlayerRoom.OnNotifyMatchRoomState`.
                let frame = ZN2C_NtfSyncMatchRoomState { room_flags: 0 }.frame()?;
                self.rooms.notify(room, Some(uin), &frame);
                out.push(frame);
            }
        }
        Ok(out)
    }
}
