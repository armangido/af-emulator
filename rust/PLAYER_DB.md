# PH player persistence and login

The PH database metalib describes **41 structures with 264 declared fields**. Its 11-field
`PlayerInfo` differs from the 50-field `PlayerInfo` inside A005. Use PH
`proto_c2zn.tdr` for messages. There is no import of raw v8 records into SQLite.

## What changed in A005

* **LastLoginTime** now uses the previous published login. TGame.exe reads the two halves
  of the DATETIME at body offsets +0x4c and +0x48 at 0x14c8f8e and 0x14c8fce. The call at
  0x237f174 invokes 0x16bd8b0 and stores the converted seconds at 0x237f1ba.
  UTGame.u `TGOnlineClient.LastLoginServerTimeSeconds` distinguishes this from current
  login seconds. `TGTaskManager.IsFirstTimeLoginToday` compares it to the daily boundary.
  Both copies of A005 and later refreshes use the same session snapshot.
* **CreateTime** is account creation in the PH field description. In TGameGfxUI.u,
  `GfxMovie_CreateRole.OnCreateRole` calls `OnlineRequest_CreateAccount` and
  `OnCreateRoleReturn` advances to role selection after success. The additive
  `rs_player_creation` table records that event in the first nickname transaction.
  Existing named profiles retain the recorded `player_profiles.created_at` date when
  there is no A002 timestamp. It may predate nickname selection. Original rows remain
  intact. Blank names, missing dates and unparseable dates produce empty fields.
* **LastLogoutTime** is the last exit in the PH field description. The session reads
  `rs_sns_presence.logout` alongside the previous login. Only a published profile
  has a matching logout. Opening the transport and abandoning login cannot replace it.
  The existing presence write now follows successful frame construction.
* **PrivacyFlags** replays the entire A325 word from `rs_sns_privacy`, including an
  explicit clear. Both PH structures describe the same privacy mask. TGame.exe
  0x13d570a reads the word at +0x80 (result plus +0x7e) and 0x22dab4a writes the
  player data field at +0xd8. `TGUI_FriendList.SavePrivateSettings` calls
  `TGOnlinePlayerData.SetPlayerPrivateInfo` then `OnlineNotification_ChangePlayerPrivate`.
  `GetPrivateSettings` reads it back through `GetPlayerPrivateInfo`.
  `GfxMovie_PlayerDetailInfo.SetMyCardInfo` also reads bits 0x100 and 0x200.
  No privacy defaults are synthesized for a missing row.

The client converts calendar components with `_mktime32` at 0x16bd93a.
`TGTaskManager.GetTodayStartTimeSeconds` subtracts eight hours before applying
the configured start hour. A005 uses PH local calendar time (UTC+8) and A001
retains Unix seconds. Unknown, nonpositive or out-of-range times stay empty.

**NOT DERIVED** includes separate native A005 consumers for CreateTime and
LastLogoutTime, the historical A002 instant for pre-migration profiles, and
per-client timezone handling. The two timestamps come from explicit v11
DATETIME definitions and recorded events. No elapsed-time rewards, resets
or streaks are calculated from these dates.

## PH login and queries

These are observations of the Rust zone after the changes. Existing dispatch,
frame order, level and award formulas and fallback values are described for
comparison. They are not new evidence of original server policy.

| Frame or subsystem | Persisted and returned | Empty or conditional |
|---|---|---|
| A000 / A001 | A000 supplies settings CRCs. A001 has current server seconds, channel IDs, result and returning AP/GP. | First nickname path has zero AP/GP. FreePropCount is zero and FreeProps empty. |
| A002 / A146 | An accepted name gets preliminary A005 with zero CurRoleGID. The profile follows A147 for creation or FF05 on regular login. | A146 takes two indices. No index-to-owned-GID grant rule was derived. |
| A005 / A006 | A005 brackets the inventory chunks. A006 includes GainType as well as the v8 equivalents below. | ResFlag and UseHour zero. Stored validity is not a confirmation history. |
| A007 / AB02 / A31E | Gift history, offline friend messages and unread presents from mail tables. | No direct v8 OfflineMsg serialization. Unsupported operators have no replay. |
| A008 / A009 / A00A / A00B | Prop operations update inventory and equipped role. The login A00A publishes AP/GP/MP. Changed props use A00A outside login. | Login A00A has no props, XP, HappyPoint, EvolutionPoint or CardPoint update. A009 is a response and A00B is an optional operation notification. |
| A134 | `rs_settings` keeps preference, system and expiry payloads. A134 sends the pair and expiry list on CRC mismatch, absent CRCs with saved settings or nonempty expiry. | Missing halves and ChatLimit default to zero. Separate client flags and match settings have no traced A134 slot. |
| A323 / A340 | Contact lists, groups, private remarks, impressions, names. | Names only for nonempty lists. A304 presence is queried separately. |
| A367 / A368 | Wallet ledger up to the configured limit and completed local training modes. | No rows produce no frames. |
| A124–A12C and A14E–A160 | Query replies use `rs_player_records` keyed by UIN and reply command. PVP totals, modes, gun category counts, PVE, ladder, daily and mode-specific snapshots are separate. | No unsolicited record dump. Missing snapshots have zero stats. Queries use current identity and visibility checks. No match earnings from client quit/load. |
| C001–C012 | `rs_achievement_progress`, `rs_achievement_history`, `rs_achievement_claim` and `rs_player_card` back detail, history, award and card queries. A005 carries the selected card, score and award flags. | No full detail list at login. Profile checks can emit C005. Missing card uses the existing default 10000. |
| D004 / D013 / D001 | `rs_mission_finishes` and `rs_missions` supply completion counts and dates, mission IDs, states, progress and timers. The board also supplies pre-random lists. | Conditional on loaded tasks and board contents. No fabricated completed tasks. |

### All 50 A005 PlayerInfo fields

| Fields | Source and result |
|---|---|
| `Uin`, `NickName`, `Experience`, `CurRoleGID` | Profile, with the current GID projected to the session. |
| `TGamePoint`, `GoldPoint`, `MonthPoint`, `HappyPoint` | Wallet AP/GP/MP and rs_happy_points. |
| `LastLoginTime`, `CreateTime`, `LastLogoutTime`, `PrivacyFlags` | See the four changes above. |
| `ClanID`, `CardId`, `AchScore`, `AchAwardFlags`, `VoteStaus`, `Level` | Clan membership, card selection, achievement score and claims, mode votes and catalog rank from XP. Existing inferred mappings retained. |
| `SVRewardCard`, `IFRewardCard`, `LDRewardCard`, `ATDRewardCard` | rs_reward_cards by kind. TGame.exe reads +0xe2 through +0xe8 at 0x22dd7dc, 0x22dd859, 0x22dd8d0 and 0x22dd941. No grant policy added. |
| `VerifyKey`, `RoleType`, `CommonFlag` | Zero. NOT DERIVED verification value, role entitlements and common bits. |
| `LastAddHappyPointTime`, `TodayAddCount`, `LastClearMPTime`, `LastClearCardTime`, `MonthLimitCommodityInfoClearTime` | Zero. NOT DERIVED grants and reset policies. |
| `SkillScore`, `ZombieSkillScore`, `PMProtectScore`, `TotalOnlineTime`, `LevelUpTime` | Zero. NOT DERIVED score and time accounting. A13B is not an authoritative score source. |
| `FreezeEndDate`, `BannedEndDate`, `FreezeReason`, `BannedReason`, `QuitClanDate` | Zero including all three date entries. NOT DERIVED sanctions and departure history rules. |
| `LoginDayCtn`, `LoginDayCtnInBar`, `ActiveDaysPerMonth`, `ActvStatID`, `ActvStatFlag`, `DailyNoticeData` | Zero. NOT DERIVED streaks, venue, event and daily credit rules. 0x232eb2f reads +0x110 and 0x232cc5c writes OnlineCumulateTime. This does not establish which time earns credit. |
| `NewTipsCount`, `BackTipsCount`, `TipsTime`, `OfflineStolenSnsCard` | Zero. NOT DERIVED successful external QQ invitations, daily quotas or card theft. TGUI_QQFriendList.OnRecruitBtnClicked reads counters. No local success event supplies these updates. |

The v8 comments call RegularRoleGID the last used role and RebelRoleGID the other
camp role. `TGOnlineClient.CheckRoleInfoValid` queries both local prop IDs.
`GfxMovie_CreateRole.ReqChangeLoginRole` maps selections to free-role indices.
Neither proves how the service allocates those props. The v11 field CurRoleGID
means the current role. RoleType is a union of player role flags. Sending a
second GID or an A146 index there would change its meaning.

## Every field in player_db.tdr

Each row applies to every listed field. Arrays count once. Nested members appear under their own structure. “No” means the zone drops that v8 field. A v11 snapshot means `rs_player_records` can retain the corresponding modern reply and replay it on request, with zeros when absent. It does not ingest v8 reports or compute match results. Field correspondences describe coverage only. They do not authorize loading old binary records.

| v8 structure | Fields | SQLite or other source | Zone output |
|---|---|---|---|
| SnsInfo | `Uin` | rs_friend / rs_enemy | A323, type by list and enemy intimacy zero |
| SnsInfo | `NickName` | player_profiles | A340 by list |
| SnsInfo | `GroupName` | rs_friend_group | A323 groups and per-contact group ID |
| SnsInfo | `ChummyDegree`, `Type` | rs_friend / rs_enemy | A323, type by list and enemy intimacy zero |
| FriendStatus | `FriendUin` | Contact or requested UIN | A304 on request |
| FriendStatus | `Address`, `Status` | Live only | A304 room/channel and presence, no saved address string |
| SnsMessageInfo | `MessageType`, `SenderUin`, `SenderNickName`, `Remark` | Partial, rs_mail_message for supported mail | AB02 or typed notifications such as A31E. A306 friend requests are transient |
| PlayerIdentifierData | `Uin`, `Nickname` | player_profiles lookup | A310 result identity, no saved union |
| PlayerIdentifier | `Type`, `Data` | Request only | Lookup by UIN or name, no v8 union returned |
| GameServerInfo | `Ip`, `Port` | Configuration or allocation | A11A on match start |
| GameServerInfo | `BusIp` | No | No BusIp in v11 GameServerInfo |
| MatchReport | `WinningCamp` | No | No v8 field replay |
| ShopCommodity | `CommodityId`, `AvalidPeriod` | Gift lines only, commodity and price_index | A506 order result, A007 gift selector is PriceIndex |
| ShopCommodity | `Price` | No per-line price, wallet ledger records debits | No per-line replay |
| SHOP_FileVerify | `FileId`, `FileCrcCode` | No | File verification requests discarded |
| SHOP_FileVerifyResult | `FileId`, `VerifyResult`, `FileServeCrcCode` | No | File verification requests discarded |
| GiftInfo | `PayerNickName`, `ConsignneNickName` | rs_mail_purchase | A007 for visible history |
| GiftInfo | `GiftId`, `CommodityId`, `AvalidPeriod` | rs_mail_gift | A007 uses PriceIndex for the term selector |
| GiftInfo | `Type`, `State` | Parties and claimed flag | A007 direction by viewer and claim state |
| GiftInfo | `CreateTime` | rs_mail_purchase | A007 for visible history |
| PropRenewInfo | `PropGid`, `ItemId`, `Durability` | player_inventory | A006 and A00A, renewed GIDs in A50C |
| GunsTimeList | `Type`, `UseTime` | No | No v8 field replay |
| MatchTypeTimeList | `MatchType`, `UseTime` | No | No v8 field replay |
| MapTimeList | `MapType`, `UseTime` | No | No v8 field replay |
| PlayerBasicRecord | `Exp` | No | No overall PVP Exp. A005 Experience is account XP |
| PlayerBasicRecord | `TimesKill`, `TimesAssist`, `TimesBeKilled`, `TimesKillMistake`, `TimesHeadshot`, `TimesWin`, `TimesDraw`, `TimesLose`, `TimesForceQuit`, `DamageValue`, `BeDamagedValue`, `GameTime`, `ValidGameTime` | v11 snapshot | A124 PVPCommonRecord totals |
| PlayerBasicRecord | `GunTimeInfo`, `MatchTypeTimeInfo`, `MapTimeInfo` | No | No such arrays in A124 |
| SubBasicRecord | `Exp`, `TimesKill`, `TimesAssist`, `TimesBeKilled`, `DamageValue`, `BeDamagedValue`, `TimesWin`, `TimesDraw`, `TimesLose`, `GameTime`, `ValidGameTime`, `MaxKillPerGame`, `MaxExpPerGame`, `KeepKillNum`, `TimesACE`, `TimesMVP` | v11 snapshot | A124 PVPModeRecord in mode arrays |
| PlayerBasicRecordTDM | `TDMBasicRecord` | v11 snapshot | A124 generic mode rows only, no named v8 slot |
| PlayerBasicRecordTDM | `TimesRevenge` | No | No v8 field replay |
| PlayerBasicRecordBM | `BMBasicRecord` | v11 snapshot | A124 generic mode rows only, no named v8 slot |
| PlayerBasicRecordBM | `TimesRound`, `TimesRoundWin`, `TimesRoundLose`, `TimesRegularRound`, `TimesRegularRoundWin`, `TimesRegularRoundLose`, `TimesC4Defuse`, `TimesRebelRound`, `TimesRebelRoundWin`, `TimesRebelRoundLose`, `TimesC4Plant`, `TimesC4DefuseExpert`, `TimesC4PlantExpert` | No | No v8 field replay |
| PlayerBasicRecordANNI | `ANNIBasicRecord` | v11 snapshot | A124 generic mode rows only, no named v8 slot |
| PlayerPersonalRecord | `TimesACE`, `TimesMVP`, `KeepKillNum`, `MaxExpPerGame`, `MaxKillPerGame`, `TimesRebelStar`, `TimesRegularStar` | No | No personal aggregate. Similar per-mode counters are independent |
| PlayerSpecRecord | `GameType`, `TimesRevenge`, `TimesBeKilledRevenge`, `TimesHeadshot`, `TimesTopGuns`, `TimesGrenadesKill`, `TimesGrenadesHeadshot`, `TimesXWallKill`, `TimesXWallHeadshot`, `TimesDaggerKill`, `TimesDaggerHeadshot`, `TimesAxKill`, `TimesAxHeadshot`, `TimesStar`, `TimesPKKill`, `TimesButcher`, `TimesButcherKiller`, `TimesFirstBlood`, `TimesLastBlood`, `TimesKill2`, `TimesKillX` | No | No special kill rows. A124 totals are independent |
| PlayerGunDetailRecord | `GunID`, `TimesKill`, `TimesReload`, `Damagevalue`, `NumberShotBullet`, `NumberShotBulletHit`, `UseTime` | No | No weapon detail rows. A124 category totals are independent |
| PlayerGunsRecord | `GunsType`, `UseTime`, `TimesKill`, `TimesHeadShot`, `TimesReload`, `NumberShotBullet`, `NumberShotBulletHit`, `Damagevalue`, `GunsCount`, `GunsDetailRecord` | No | No weapon detail rows. A124 category totals are independent |
| PlayerMeleeDetailRecord | `MeleeType`, `TimesKill`, `Damagevalue`, `UseTime` | No | No weapon detail rows. A124 category totals are independent |
| PlayerMeleeRecord | `UseTime`, `TimesKill`, `TimesHeadShot`, `MeleesCount`, `MeleeDetailRecord` | No | No weapon detail rows. A124 category totals are independent |
| PlayerDetailedThrowWeaponRecord | `ThrowWeaponType`, `ThrowTime`, `TimesKill`, `TimesDamage` | No | No weapon detail rows. A124 category totals are independent |
| PlayerThrowWeaponRecord | `ThrowTime`, `TimesKill`, `TimesDamage`, `Damagevalue`, `ThrowWeaponCount`, `DetailedThrowWeaponRecord` | No | No weapon detail rows. A124 category totals are independent |
| PlayerRecordInfo | `Uin` | player_profiles and snapshot key | Subject UIN in query replies |
| PlayerRecordInfo | `BasicRecord`, `BasicRecordTDM`, `BasicRecordBM`, `BasicRecordANNI` | v11 snapshot | Partial A124 totals and mode arrays only |
| PlayerRecordInfo | `PersonalRecord`, `MatchTypeCount`, `SpecRecord`, `GunsTypeCount`, `GunsRecord`, `MeleeRecord`, `ThrowWeaponRecord` | No | No v8 field replay |
| PlayerRoundStatis | `DamageValue`, `RoundTime`, `RoundPlayerCount`, `WinningCamp` | No | No v8 match report ingestion or replay |
| GunStatis | `GunsTypeCount`, `GunsRecord` | No | No v8 match report ingestion or replay |
| PlayerStatis | `Uin`, `PlayerCamp`, `RoundCount`, `RoundStatisList`, `DamageValue`, `BeDamageValue`, `GameTime`, `GameValidTime`, `TimesKill`, `TimesKeepKill`, `TimesAssist`, `TimesBeKilled`, `TimesKillMistake`, `TimesC4Defuse`, `TimesC4Plant`, `SpecRecord` | No | No v8 match report ingestion or replay |
| GameStatis | `GameTime`, `PlayerCount`, `RebelScore`, `RegularScore`, `WinningCamp`, `StarUin`, `ACEUin`, `MVPUin`, `C4PlantExpert`, `C4DefuseExpert` | No | No v8 match report ingestion or replay |
| ModeStatic | `GameType`, `TimesWin`, `TimesDraw`, `TimesLose`, `Kill`, `BeKilled`, `Assist` | v11 snapshot | A124 mode ID and corresponding W/D/L, kills, deaths, assists. No separate v8 array |
| BlogField | `BlobLen`, `BlobData` | Content bytes in rs_mail_message | AB02 calculates length. No v8 PlayerRecord blob |
| PlayerInfo | `Uin` | player_profiles | A005 |
| PlayerInfo | `VerifyKey` | No | A005 zero, NOT DERIVED |
| PlayerInfo | `NickName` | player_profiles | A005 |
| PlayerInfo | `TGamePoint`, `GoldPoint` | player_wallets ap and gp | A001 after creation, A005, A00A |
| PlayerInfo | `Experience` | player_profiles | A005 |
| PlayerInfo | `LastLoginTime` | rs_sns_presence.login | A005 previous login snapshot, empty if unknown |
| PlayerInfo | `CreateTime` | rs_player_creation or legacy profile creation | A005, empty if unknown |
| PlayerInfo | `RegularRoleGID` | Only current_role_gid, no separate camp | A005 CurRoleGID for the current role only |
| PlayerInfo | `RebelRoleGID` | No | No second GID in A005 |
| PlayerInfo | `RoleType` | No | A005 zero, NOT DERIVED |
| PropInfo | `Uin`, `GID`, `ItemId` | player_inventory | A006 and changed A00A props, session GIDs |
| PropInfo | `StackNum` | rs_prop_stacks, implicit one | A006 and changed A00A props |
| PropInfo | `ObtainTime` | player_inventory.obtained_at | A006 and A00A, current time when absent |
| PropInfo | `Validity` | player_inventory.validity | A006 and A00A recompute activity from hours and obtain time |
| PropInfo | `Durability`, `DurabilityMax`, `OwnerGID`, `Location` | player_inventory | A006 and changed A00A props, session GIDs |
| PropInfo | `AvailbilityHour` | player_inventory.avail_hours | A006 and A00A capped hours, permanent representation by item type |
| PropInfo | `UseHour` | No | A006 and A00A zero, NOT DERIVED |
| FriendInfo | `Uin` | Owner key in rs_friend / rs_enemy | Recipient context, no owner column in A323 |
| FriendInfo | `FriendUin` | rs_friend / rs_enemy | A323 by list, intimacy zero for enemies |
| FriendInfo | `FriendNickName` | player_profiles | A340 current name |
| FriendInfo | `FriendType` | rs_friend / rs_enemy | A323 by list, intimacy zero for enemies |
| FriendInfo | `GroupName` | rs_friend_group and membership | A323 group lookup by ID |
| FriendInfo | `ChummyDegree` | rs_friend / rs_enemy | A323 by list, intimacy zero for enemies |
| OfflineMsg | `Uin` | rs_mail_message.receiver | Recipient scope only |
| OfflineMsg | `MsgId`, `OperatorId` | rs_mail_message | AB02 friend messages, unread demands and presents via typed notifications |
| OfflineMsg | `OperatorResultId` | No | Absent from v11 ZN2C_OfflineMsg |
| OfflineMsg | `SenderUin`, `SenderNickname`, `MsgContent` | rs_mail_message | AB02 friend messages, unread demands and presents via typed notifications |
| OfflineMsg | `Extern1`, `Extern2` | No | Absent from v11 ZN2C_OfflineMsg |
| PlayerRecord | `Uin` | player_profiles and snapshot key | Subject UIN in query replies |
| PlayerRecord | `PlayerRecordInfo` | v11 snapshots only | No v8 BlogField replay, query-specific records |
| PlayerGiftInfo | `Uin` | rs_mail_purchase parties | Viewer context only |
| PlayerGiftInfo | `PayorUin` | rs_mail_purchase.payer | A007 PayerUin |
| PlayerGiftInfo | `GiftId` | rs_mail_gift | A007 uses PriceIndex for the term selector |
| PlayerGiftInfo | `PayerNickName`, `ConsignneNickName` | rs_mail_purchase | A007 for visible history |
| PlayerGiftInfo | `CommodityId`, `AvalidPeriod` | rs_mail_gift | A007 uses PriceIndex for the term selector |
| PlayerGiftInfo | `GiftType`, `GiftState` | Parties and claimed flag | A007 direction by viewer and claim state |
| PlayerGiftInfo | `CreateTime` | rs_mail_purchase | A007 for visible history |
| PlayerGiftInfo | `Count` | Item IDs in rs_mail_gift | No A007 count per gift. A508 returns item count at claim |
| PlayerGiftInfo | `PropGidLst` | No | A00A grants props on claim, no stored gift-to-GID list |

## Audit method

The PH v8 metalib SHA-256 is `b7bff4939f2c409c40b86b4cc36d7f3882b7d59ddfd98eec2d319b562dfdee14`.
The structure count at 0x24 is 41. Add the relative offset at 0x58 to the 0xa4 base.
Each structure has a 188-byte header with its name at +120 and field count at +44.
Each 192-byte field has its name at +136. Advance by the complete structure span
at +20, including trailing key metadata. The final cursor is 0x12954. Each
(structure, field) pair occurs once in the table. The v8 PlayerRecord field
named PlayerRecordInfo references BlogField, so the similarly named structure
alone does not prove how that blob is encoded.

The v11 comparison uses PH `proto_c2zn.tdr` and the Rust codecs and handlers
in af-proto, af-server and af-store. The database comparison covers stored
columns, encoded replies and live-only state. No player database was inspected.
