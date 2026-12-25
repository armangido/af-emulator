//! A005 uses TDR calendar fields, distinct from A001 Unix seconds.
//! TGame.exe reads LastLoginTime at +0x48/+0x4c (0x14c8f8e, 0x14c8fce),
//! calls 0x16bd8b0 at 0x237f174 and stores the result at 0x237f1ba.
//! The converter calls _mktime32 (0x16bd93a) on local calendar components.
//! TGTaskManager.GetTodayStartTimeSeconds subtracts 8 hours to get PH
//! midnight in UTC. Send the inverse, independent of the zone host's TZ.
//! CreateTime and LastLogoutTime use the same PlayerInfo DATETIME type.
//! NOT DERIVED: native consumers of those two dates and non-PH time zones.

use af_tdr::TdrDateTime;

pub(super) fn calendar(seconds: Option<i64>) -> TdrDateTime {
    const PH_OFFSET: i64 = 8 * 3600;
    seconds
        .filter(|&t| (1..=i64::from(i32::MAX)).contains(&t))
        .map(|t| TdrDateTime::from_unix_utc(t + PH_OFFSET))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ZoneService, lobby::Client, tests::service};
    use af_proto::{Message, TdrStruct, friend::C2ZN_NtfSetPrivacyStatus, login::*};
    use af_tdr::frame::{AppFrame, ClientFrame};

    const BEFORE_MIDNIGHT: i64 = 1_798_127_998;
    const PLAYER: u32 = 10001;

    fn send(z: &mut ZoneService, c: &mut Client, msg: impl Message) -> Vec<AppFrame> {
        z.handle_client(
            c,
            &ClientFrame {
                seq: 1,
                frame: msg.frame().unwrap(),
            },
        )
        .unwrap()
    }

    fn profiles(frames: &[AppFrame]) -> Vec<PlayerInfo> {
        frames
            .iter()
            .filter(|f| f.cmd == NtfPlayerInfo::CMD)
            .map(|f| NtfPlayerInfo::from_bytes(&f.body).unwrap().info)
            .collect()
    }

    #[test]
    fn account_creation_then_login_across_ph_midnight() {
        let mut z = service();
        let mut c = Client::new(PLAYER);
        send(&mut z, &mut c, ReqLogin::default());
        z.clock = || BEFORE_MIDNIGHT;
        let create = ReqCreateAccount {
            nickname: "Ana".into(),
        };
        let first = profiles(&send(&mut z, &mut c, create.clone()));
        assert_eq!(first.len(), 1);
        let created = TdrDateTime {
            year: 2026,
            month: 12,
            day: 24,
            hour: 23,
            minute: 59,
            second: 58,
        };
        assert_eq!(first[0].create_time, created);
        assert_eq!(first[0].cur_role_gid, 0);
        z.clock = || BEFORE_MIDNIGHT + 1;
        assert!(profiles(&send(&mut z, &mut c, create)).is_empty());
        let published = profiles(&send(
            &mut z,
            &mut c,
            ReqChangeRole {
                regular_role_index: 1,
                rebel_role_index: 5,
            },
        ));
        assert_eq!(published.len(), 2);
        for info in published {
            assert_eq!(info.create_time, created);
            assert_eq!(info.last_login_time, TdrDateTime::default());
            assert_eq!(info.last_logout_time, TdrDateTime::default());
            assert_eq!(info.privacy_flags, af_proto::friend::PPT_ADD_BY_VERIFY);
        }
        let flags = 0x8305;
        assert!(
            send(
                &mut z,
                &mut c,
                C2ZN_NtfSetPrivacyStatus {
                    privacy_flags: flags
                }
            )
            .is_empty()
        );
        z.clock = || BEFORE_MIDNIGHT + 4;
        z.on_disconnect(PLAYER);

        // A000/A001 without the profile publish must not advance either timestamp.
        z.clock = || BEFORE_MIDNIGHT + 40;
        let mut aborted = Client::new(PLAYER);
        send(&mut z, &mut aborted, ReqLogin::default());
        z.on_disconnect(PLAYER);

        let mut c = Client::new(PLAYER);
        z.clock = || BEFORE_MIDNIGHT + 100;
        send(&mut z, &mut c, ReqLogin::default());
        let out = profiles(&send(&mut z, &mut c, NtfAntibotCliVer(0)));
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], out[1]);
        let info = &out[0];
        assert_eq!(info.create_time, created);
        assert_eq!(
            info.last_login_time,
            TdrDateTime {
                second: 59,
                ..created
            }
        );
        assert_eq!(
            info.last_logout_time,
            TdrDateTime {
                year: 2026,
                month: 12,
                day: 25,
                second: 2,
                ..Default::default()
            }
        );
        assert_eq!(info.privacy_flags, flags);
        assert_eq!(
            (info.verify_key, info.role_type, info.total_online_time),
            (0, 0, 0)
        );
        assert!(send(&mut z, &mut c, NtfAntibotCliVer(0)).is_empty());
        assert_eq!(
            z.store.player_times(PLAYER).unwrap().last_login,
            Some(z.now())
        );
        send(
            &mut z,
            &mut c,
            C2ZN_NtfSetPrivacyStatus { privacy_flags: 0 },
        );
        let refresh = z
            .player_info_frame(c.session.as_ref().unwrap(), true)
            .unwrap();
        assert_eq!(
            profiles(&[refresh])[0],
            PlayerInfo {
                privacy_flags: 0,
                ..info.clone()
            }
        );
        z.clock = || BEFORE_MIDNIGHT + 200;
        z.on_transport_ready(&mut c, true).unwrap();
        let relay = profiles(&send(&mut z, &mut c, NtfAntibotCliVer(0)));
        assert_eq!(
            relay[0].last_login_time,
            calendar(Some(BEFORE_MIDNIGHT + 100))
        );
        assert_eq!(relay[0].privacy_flags, 0);
    }

    #[test]
    fn no_epoch_or_overflow_placeholders() {
        for value in [None, Some(0), Some(-1), Some(i64::MAX)] {
            assert_eq!(calendar(value), TdrDateTime::default());
        }
    }
}
