//! Assault Fire PH chat messages from `TGame/TDR/proto_c2zn.tdr`.
//! Regenerate chat_wire.rs with gen_tdr_structs.py, prefix CHAT, and the six message names in
//! CHAT_SPECS. Client send and receive references are documented in af-server's chat module.

use crate::{FieldSpec, Message, Spec, TdrStruct};
use af_tdr::metalib::ty::*;
use af_tdr::{Reader, Result, TdrError, Writer};

#[allow(non_camel_case_types, clippy::all)]
mod wire {
    use super::*;

    include!("chat_wire.rs");
}

pub use wire::*;

// Wire values from the metalib's ECHATTYPE macros. TGOnlineChatManager declares separate
// UnrealScript indices (CHATBROADCAST_* and CHATP2P_*) for the UI and native calls.
pub const BRD_CHANNEL: u16 = 0x1;
pub const BRD_ROOM: u16 = 0x2;
pub const BRD_CLAN: u16 = 0x4;
pub const P2P_FRIEND: u16 = 0x100;
pub const P2P_CLAN: u16 = 0x200;
pub const P2P_STRANGER: u16 = 0x400;

// GfxMovie_TGBase.GFXERROR_ZONE_FAIL_CHAT_OFFLINE and both chat movies' OnChatError.
pub const OFFLINE: u32 = 0x10d;
// TGOnlineChatManager.ZONE_FAIL_CHAT_NOTINROOM (268).
pub const NOT_IN_ROOM: u32 = 0x10c;
// PH metalib's generic chat status error. Both OnChatError callbacks have a generic fallback.
pub const STATUS_ERROR: u32 = 0x10f;

pub const CHAT_VALUE_MACROS: &[(&str, i32)] = &[
    ("ECHATTYPE_BrdChannel", BRD_CHANNEL as i32),
    ("ECHATTYPE_BrdRoom", BRD_ROOM as i32),
    ("ECHATTYPE_BrdClan", BRD_CLAN as i32),
    ("ECHATTYPE_P2PFriend", P2P_FRIEND as i32),
    ("ECHATTYPE_P2PClan", P2P_CLAN as i32),
    ("ECHATTYPE_P2PStranger", P2P_STRANGER as i32),
    ("ZONE_FAIL_CHAT_OFFLINE", OFFLINE as i32),
    ("ZONE_FAIL_CHAT_NOTINROOM", NOT_IN_ROOM as i32),
    ("ZONE_FAIL_CHAT_STATUSERROR", STATUS_ERROR as i32),
    ("MAX_CHAT_MSG_LEN", 128),
    ("MAX_CHATPKG_NUM_PER_MSG", 3),
];

fn count_of(count: i64, field: &'static str, cap: usize) -> Result<usize> {
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    if count > cap {
        return Err(TdrError::ArrayTooLong { field, count, cap });
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcast_decodes_the_selected_achievement_arm_and_following_tactic() {
        // PH C2ZN_ReqChatBroadcast -> ChatPkg -> ChatInfo in the metalib. Length-prefixed
        // strings and all numeric values use the zone's TDR wire codec.
        let wire = [
            0, 2, // ECHATTYPE_BrdRoom
            0, 0, 0, 3, b'h', b'i', 0, // ChatMsgBuf
            1, 0, 1, // PkgCount and ChatInfoType (achievement)
            0, 0, 0, 42, 3, // Id and Level
            0, 0, 0, 7, // Date
            0, 0, 0, 0, 0, 0, 0, 9, // Cumulate
            0, 1, 0, 0, 0, 2, b'A', 0, // Flags and NickName
            0, 0, 0, 34, // TacticID follows the selected arm
        ];
        let request = C2ZN_ReqChatBroadcast::from_bytes(&wire).unwrap();
        assert_eq!(
            (
                request.c2_zn_broadcast_type,
                request.chat_msg_buf.as_str(),
                request.tactic_id
            ),
            (BRD_ROOM, "hi", 34)
        );
        assert_eq!(
            request.chat_pkg,
            [ChatPkg {
                chat_info_type: 1,
                chat_info: ChatInfo::AchieveForChat(AchieveForChat {
                    id: 42,
                    level: 3,
                    date: 7,
                    cumulate: 9,
                    flags: 1,
                    nick_name: "A".into(),
                }),
            }]
        );
        assert_eq!(wire.as_slice(), request.to_bytes().unwrap());
        let mut bad = wire;
        bad[11] = 99;
        assert!(matches!(
            C2ZN_ReqChatBroadcast::from_bytes(&bad),
            Err(TdrError::Invalid {
                field: "ChatInfo",
                ..
            })
        ));
        bad = wire;
        bad[9] = 4;
        assert!(matches!(
            C2ZN_ReqChatBroadcast::from_bytes(&bad),
            Err(TdrError::ArrayTooLong {
                field: "ChatPkg",
                ..
            })
        ));
    }
}
