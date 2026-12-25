# af-server (Rust rewrite)

This folder is the Assault Fire PH server, a Rust rewrite of the earlier Python emulator (kept on the `legacy/python-final` branch). It is built in
milestones.

**Milestone 1: inventory and shop.** Equip, take off, drop, item expiry, durability repair,
time extension and Mall purchases, persisted in the same SQLite database the Python server uses.

**Milestone 2: login and the game connection.** `af-server serve` runs every listener the client
talks to: VERSION (9060), AUTH/APAccount (8000), DIR (9010), ROLE (65005: the launcher's TACC role
query and TGame's zone list) and ZONE (65006). A client logs in, creates its character name the
first time, gets its profile, inventory and wallet, and then reaches the inventory and shop
handlers. A TGame restart within the session lifetime reconnects without logging in again.
Accounts and sessions use the Python server's tables, so the two servers can share a database.
The sections below describe rooms, matches, records, missions, achievements, friends and clans.

## Source of truth

Behaviour is taken from the game's own files, not guessed:

| What | Where it comes from |
|---|---|
| Message layouts (field order, widths, capacities, refer counts) | `TGame/TDR/proto_c2zn.tdr`, read at start-up by `af-tdr::metalib` and compared field by field (`game.verify_protocol`) |
| Command IDs, result codes, enums | the same file's macro table (`af-proto/src/ids.rs`, also checked at start-up) |
| Item slots, repair type/price, durability, can-unequip, droppable | `TGame/Config/DefaultItemLibrary.ini` (AES-128-ECB + zlib), read by `af-catalog` |
| Prices, validity periods, bundles, currency | `TGame/Config/DefaultCommodityLibrary.ini` |
| Zone list (GEO) layouts | `TGame/TDR/proto_c2geo.tdr`, checked the same way |
| Connection layer: TPDU base, AUTH/SYN/SYNACK/CHGSKEY/IDENT/RELAY extensions, AP ticket auth | the tconnd metalib compiled into PH's own `Binaries/Win32/ProtocalHandler.dll` (see below) |
| Launcher role query (TACC) and server list (DIR) | PH's own `TCLS/config/tacc_client_protocol.tdr`, `tacc_2_1.dll` and `DirInfo3_0.dll` |
| AUTH handshake (DH group, AP cipher), TPDU mode-3 cipher | the code in PH's own `TCLS/Tenio/TCLS.dll`, `ProtocalHandler.dll` and `tacc_2_1.dll` (see below) |
| Wire framing, GID projection, PropInfo display rules, login order, A001 `0x0401` | live-verified Python code paths, cited in each module |

Checked on the owner's Linux server copy of the PH client (`proto_c2zn.tdr` SHA-256
`712d4eeb…58d2`, `proto_c2geo.tdr` `92476cbf…0f22`): 54 structs, 257 fields and 107 macros,
zero mismatches.

### Connection layer, checked against PH's own Tencent files

The Linux server's PH copy has `TGame.exe` but not its `TCLS` folder. PH's own connection files
were taken from the owner's full Windows copy of the client (whose
`TGame.exe.bak` is byte-identical to the Linux `TGame.exe`, SHA-256 `e73defdb…0ede3`) and
compared with the Ni Zhan copies the first version of this layer was read from:

| PH file (SHA-256) | Compared with Ni Zhan | Result |
|---|---|---|
| `TCLS/config/tacc_client_protocol.tdr` (`141130db…6b9d`) | TACC metalib in Ni Zhan's `tacc_2_1.dll` | byte-identical |
| `DirInfo3_0.dll` (`7fa52c54…42dd`) metalib | Ni Zhan `DirInfo3_0.dll` metalib | byte-identical |
| `tacc_2_1.dll` (`1019623b…6899`) old-base TPDU metalib | Ni Zhan `tacc_2_1.dll` | byte-identical |
| `ProtocalHandler.dll` (`36188914…7ee9`) tconnd metalib | Ni Zhan `ProtocalHandler.dll` | same except `TQQ_UNIFIED_MAX_SIGN_LEN` 1024 vs 256 (QQ unified auth only; the server takes AP auth) |
| `TCLS/Tenio/TCLS.dll` (`3ff351e0…8d56`) DH-key and AP AES functions | Ni Zhan `TCLS.dll` | same DH prime; 163 + 145 instructions identical after address normalisation |
| `ProtocalHandler.dll`, `tacc_2_1.dll` mode-3 AES functions | Ni Zhan builds | 157 + 157 instructions identical |

So no wire format or cipher changed; the Rust code stands as written. The four ciphers (AP, TPDU
mode 3 and 4, QQ TEA) were also cross-checked against the Python implementation in both
directions. PH's version-server metalib (`ver_30.dll`) has an older `ClientCommCfg` than Ni
Zhan's, but the server's VERSION reply only echoes the client's 65-byte request, so it is not
affected.

Differences from the Python server that come from the binary data:

* Shop failure codes are `0x02xx` (`SHOP_ERR_FAIL = 0x200`, `NOTENOUGHMONEY = 0x20C`, …). Python
  sends `0x82xx`.
* `EUpdatePropertyType_BUY` is 2. Python sends 8, which is `ADDAVAILD` in the metalib.
* Weapon durability comes from `DurableMax` (e.g. M4A1 2160). Python stored 100.
* `bCanUnequip = false` blocks take-off and `bDroppable = false` blocks drop.
* Repair (`0xA50B`) and time extension (`0xA509`) are new; Python had neither.
* Season-time replies (`0xF125`/`0xF127`) are six `i32` with no Result field. Python put a
  `u16` Result first, shifting every field by two bytes.
* `0xA357`/`0xA358` is `DetailedMainChnlList`. It lists all configured main channels
  and the numbered sub-channel ranges on this zone.
* Permanent props depend on the item library's `ConsumeType`. The client shows a duration only
  through `GetAvailTimeStr(hours)` (decrypted `UTGame.u`): `-1` is "Permanent", anything `<= 0`
  is "1Hour", otherwise days or hours. Timed items (`ConsumeType = 1`, e.g. QBS09) pass
  `OnComputeSpaceTime(now, ObtainTime + AvailbilityHour × 3600 − 1)`, computed in 32-bit seconds
  and never -1, so they can't read "Permanent"; permanent timed props go out as 596523 hours (the
  largest that fits, shown as 24856Day; confirmed live). Python's `2 × 876000` overflowed and
  showed "1Hour". Other items go out as `-1`, which the PVE room panel shows as "Permanent".
* `0xC119`/`0xC11A` is `DailyNoticeRSC` (Python called it current online time); the four zero
  bytes both send are `Count = 0`. The real online-time pair is `0xC111`/`0xC112`.

Still inferred, to confirm in a live session:

* The repair price formula. The client computes it in the UnrealScript event
  `GetCurrentRepairPriceValue` (encrypted `UTGame.u`); the native renew handlers in TGame.exe
  are obfuscated. The server charges `ceil(nRepairPrice × missing / DurableMax)`.
* Whether the client needs the `A00A` follow-up after `A50C`/`A50A` (sent, with `OpType = MOD`).
* Drop settlement follows the GP preview in `GfxMovie_AvatarRoom.DropItem`.
* A001 result `0x0401` for an account without a nickname. It is not a metalib macro. The Python
  server's live tests found that `GfxMovie_Loading`/`TGameAction_Login` routes it to the
  create-character screen. That routing lives in the script packages, which are encrypted in PH
  (no UE3 package tag; the `.int` files are encrypted too), and the native handler
  `UTGOnlineClient::HandleMessage_Response_Login` sits in TGame.exe's obfuscated `.xdat1`
  section, so neither could be read statically yet.
* The login publish order (A005 with role, A006, A005 with role, A00A, FF13, only after FF05)
  and the first-character order (A003 and A005, A006 only after A146/A147). TGame.exe confirms
  native handlers for each of these messages (login, CheckNickName, CreateAccount,
  ChangeLoginRole, NtfPlayerInfo, ZoneHints, channel lists, online time, daily notice, season
  times), but not the order it needs them in.

## PH equipment

A008 selects a role or bag, equips a weapon, skill, appearance part or function item,
or takes an item off. Storage has owner zero and keeps the item location. Login repairs
older storage rows marked as bag 12. A005 carries the selected role and A006 carries
each prop’s owner and location. The server keeps a role per camp and each bag’s loadout.
A33C prompts an expiry check against server time. A363 handles the inventory drop button.

For a single Mall character purchase (sale type 3, subtype 5), all A00A inventory
updates precede A506. `TGOnlineShopData.IsEquipCommodity` looks up the new role
when the success prompt opens. OK sends A008 to select it. Cancel leaves the
previous role selected. Carts and other bundles keep their existing reply order.

TGame applies equipment in both A009 and A00B. The inferred default sends A009 once.
Explicit `inventory.prop_operation_notify = "metalib"` also sends A00B for testing.
The legacy A00A setting now behaves like `"none"` because A00A carries property updates.
Failure mappings, expiry fallback order and profile timing still need client confirmation.
The client checks character family for sockets. No independent sex or owned-skill rank
check was found. To repeat the in-memory replay against installed item data, run
`AF_EQUIP_CONFIG_DIR=/path/to/TGame/Config cargo test -p af-server tests::equip::`.

## Layout

```
crates/af-tdr      TDR codec, zone app frames, read-only proto_c2zn.tdr reader
crates/af-proto    message structs + IDs, verified against the metalib
crates/af-config   server.toml
crates/af-catalog  encrypted item, commodity and achievement library reader
crates/af-game     player state, inventory, renew, shop rules (pure logic)
crates/af-store    SQLite, schema-compatible with the Python server's database
crates/af-net      login and connection: AUTH/AP, DIR, TACC role query, TPDU, ciphers, sessions
crates/af-server   zone and lobby handlers, TCP listeners, `af-server` CLI
```

## Use

Step-by-step setup, including the client's TCLS config, is in the main [README](../README.md#-rust-server-new).

```sh
cd rust
cp server.example.toml server.toml   # set [game] root to your PH install
cargo test --workspace
cargo run --release -p af-server -- check   --config server.toml
cargo run --release -p af-server -- dry-run --config server.toml
cargo run --release -p af-server -- account-create <username> <password> --config server.toml
cargo run --release -p af-server -- serve   --config server.toml
```

`serve` needs `server.private_key`, the RSA key whose public half is in the client's
`APClient.dat` (the same `PRIVATE.PEM` the Python server uses). Logins check the `accounts` table;
existing website registrations work unchanged.

`check` verifies the protocol and loads the catalogs without opening the player database.
Set `AF_CHECK_IN_MEMORY=1` to also check the schema in an isolated database.
`dry-run` plays a
scripted session for a fresh in-memory player: take off and re-equip the starter shotgun, switch
backpacks, buy a GP durability weapon, wear it down, repair it, buy an MP time-limited weapon,
extend it, then drop the first weapon.

## Rooms and the dedicated server

Channel switch (A12E/A12F), room list, create, enter, leave, camp, ready, settings, start, late
join and quit are in `crates/af-server/src/rooms.rs`; every layout and ID is read from PH's
`proto_c2zn.tdr` (`check` covers them). The client waits for the A12F answer before it shows the
room list, which is why entering a channel used to hang.

### Lobby directory and room refresh

Each `[[channels]]` entry supplies a main channel for A355/A356, A132/A133 and
A357/A358. Sub-channel IDs run from 1 across all entries. A133 carries literal
names. A358 expands numbered ranges, so use labels like `Channel 1` and
`Channel 2` for consistent display. For unnumbered names the server infers a
number from the position within the main channel. The client reserves `%` for
the number position. The detailed directory replaces literal percent signs with spaces.

A100 polls every four seconds. The zone filters the current sub-channel by
mode, map, spectator option and minimum player count (fighters inferred),
then applies the requested offset and count. A102 sends up to 32 rows per
packet. The first clears the list and the last triggers a redraw, including
when the last room closes. The client sorts these rows. The server derives lock,
in-match and full flags from live rooms and preserves the host's spectator
option. The PH room-info-by-ID native returns without sending a request.

This zone advertises a single endpoint. A130/A131 declines remote handoff
and A137/A138 accepts cancellation. These are inferred single-zone policies.
FF02, FF03 and FF20 receive no reply. Panel presence forwarding is unimplemented.

### Room actions and search

The host can rename the room (A210–A212), transfer ownership (A603/A604 and A10C)
and change mode or map (A11E/A330/A11F). A601/A602 switches the caller between
fighter and observer seats. A10F tells everyone where the player moved. PH uses
two banks of 16 seats, with fighters first in each bank.

A10A and A11E use the PH `DefaultEngine.ini` mode, map, capacity and rule
tables. A refused create leaves the old room intact. A330 restores the current
settings on refusal. A successful edit sends A11F to members and appears in
the next A102 list and A105 entry. Capacity and password stay fixed. Team and
free-for-all changes preserve seat numbers and readiness. A10D also accepts
the observer camp. Ready players cannot move, and active rooms block edits.

The ordinary client sends empty MapString and zero RecodeType and LiveDelaySec.
Other values are unsupported. Applying UI restrictions at the zone and choosing
generic failure codes are inferred. Per-map hero eligibility and server-side
ready resets remain unverified. Set `AF_PH_CONFIG_DIR` to the installed
`TGame/Config` to run the real-table tests outside the default install path.

A104 uses the supplied map list and channel scope. Both quick paths check
mode, submode, option bits, passwords, fighter seats and join flags. Map
membership, first eligible room and A104 creation on a miss are inferred.
The empty QuickEnter template has no derived defaults and returns a failure.

A390/A391 returns up to 15 matches across all local channels. It distinguishes
Hero from Advanced Hero and filters state, rules, options and vacant seats.
A392/A393 recommends a room with an open fighter seat. Both replies identify
the room's main and sub-channel.
A direct A103 rechecks channel capacity and clan membership before moving the player.
On a quick-game miss the client can start room creation. The zone infers
reply order, generic refusal codes, first-free seat choice, flag matching and
room ordering. Search has no remote-zone ranking or progression checks.

### Starting a match

A successful A113 sends the owner A114 and the room A11A. The owner and
ready players receive DS credentials. Unready members see the start with empty
DSInfo and need A115 to travel. This credential policy follows the travel
branch in `TGOnlineMultiGameRoom.TGOnlineDelegateHandler_NotifyStartMatch`.
A110 readies fighters and A111 readies observers. A watching host needs a
ready fighter. PvE requires all non-host fighters to be ready.

A115 must match the seat (0 fighter, 1 observer). Admission checks the room
password at entry. The zone infers a one-use waiver for a matching invitation.
A new arrival needs both the host option (0x8) and the game permission
(0x4000). PvE permits a free observer seat when only the game permission
is missing. Observation needs 0x20 and capacity. The zone reads stored
permissions and has no DS progress feed. Retrying an active seat keeps its role.

The following configuration selects the dedicated endpoint.

```toml
[dedicated_server]
enabled = true
host = "192.0.2.10"      # where the client connects; empty = [server] host
port = 7790              # the dedicated server's UDP port (LISTEN_PORT)
secret = "..."           # join tickets; the same text as in the Linux server's secret file
lobby_port = 7791        # the dedicated server's TCP port for the tickets
```

With a `secret`, the zone registers each travelling player's key, name, camp,
experience and items before sending the endpoint. Failed registration blocks
travel. A retry keeps the key. Clan name is omitted. Without tickets or DSM,
the zone only supplies a static endpoint and shared key.

#### Linux helper room line

The ticket protocol in `crates/af-server/src/tickets.rs` keeps its four original
decimal fields first. Read by name, ignore unknown fields and retain the old
defaults for missing extensions. Only a new match includes the room line.

```text
room mode=4098 map=75 flags=20488 max=8 submode=0 ruletype=1 rulevalue=8 respawn=3 timelimit=8 rounds=0 kills=0 options=6
```

This extension is an inferred helper convention. Apply the stored mode, map,
submode and flags with `TGGame.GameSpecificSettings` before play. Keep
`max` as fighter capacity. `ruletype` and `rulevalue` preserve the selection.
Pass the projected values below to the game and let its mode script set
GoalScore and the replicated clock. DSM accepts only these four values.

| Field | PH meaning |
| --- | --- |
| `respawn` | RespawnTime in seconds, independent of the limit |
| `timelimit` | TimeLimit in minutes for type 1, default 10 for zero |
| `rounds` | TargetRounds for type 2, default 9 for zero |
| `kills` | TargetKills for type 3, positive only |

Unused limits are zero. Type 0 with value 0 selects no limit. The `options`
byte packs, from bit 0 to bit 7, friendly damage, throw weapon, flash/smoke
allowed, headshot, disable armor, dynamic balance, auto balance and replace
round count. Bit 2 inverts flag 0x800. See PH TGame.exe 0x1504fb0 and
0x15051a9. The helper must implement these extensions to apply them. The
native full room-update transport remains unverified. A114, A11A and A116
have no match settings fields.

### Dedicated server manager (synthetic tests only)

`[dsm]` is off by default. PH's `DefaultTGNet.ini` names `DSDSMPkg`, port 9002
and a three-second heartbeat. The supplied Win32 `TGOnlineDS.SendHeartbeat`
dispatch ends at a bare return. The real transport, handshake, encryption,
lease allocation, DS key distribution and command execution remain **not derived**.

For loopback tests set `enabled = true`, `synthetic_tcp = true` and a positive
`response_timeout_ms` in `[dsm]`. This opens bare TDR over TCP on 127.0.0.1
and replaces tickets for match assignment. It uses the configured static
`dedicated_server.key_file` or `key`. The inferred test flow registers on
heartbeat, chooses a Ready DS matching the room map and mode, and waits for
a matching successful settings reply before travel. Only rounds, kills, minutes
and respawn seconds fit the settings request. A timed-out DS needs a fresh
UniqueID or connection. The zone waits synchronously during assignment.

`ZoneService.dsm` exposes `servers`, `room_server`, `control`, `forward_to_ds`
and `on_forward`. Supply a `Route` with the DS handle and explicit LeaseID,
GameRoomKey and DSID. The callback receives that route and opaque bytes.
It runs on the reader thread, so queue any work requiring the zone lock.
No zn2ds payloads are generated here. Run `cargo test -p af-server dsm`.

## PH match modes

`matchmodes` handles personal, solo bounty and Happy Match discovery and queues,
personal standings and dropout snapshots, Happy Point exchanges, and scheduled
online VS rooms. The client receives F107 after the existing dedicated-server
ticket path accepts the roster. Ordinary rooms stay in their own directory.

**NOT DERIVED** — The client supplies no pairing algorithm, paid pool price list,
tournament schedule, initial Happy Points or recharge eligibility. By default the
zone has no open pools or events. A trusted caller can supply `MatchModes::pools`,
`happy_time`, `tops`, `publish_vs` and `ZoneService::start_queued_match`. There is
no automatic allocator. Queue exclusivity, VS permissions and peer delivery are
inferred from the PH handlers and marked in the code.

The legacy F1xx clan actions and VS winner declaration are decode-only. PH uses
the separate CT/BT team flows. E008, E00D and E00F lack packet layouts in PH.
No client packet sets a winner, grants a recharge or supplies a DS address.

## Match results

The zone handles common-room quit (A117–A119), successful loading (A11C/A11D), and
return to the waiting room (A122). A failed load updates the seat with A119. The zone
infers the notification order and releases the room's join tickets after its last
active seat leaves. `match_results.rs` cites the client functions for each message.

### Zone and dedicated-server reports

The transport must supply a trusted `zn2ds::DsId` for each playing room and lease.
For PH v8, pass `ZoneService::build_sync_player_info(ds)` to DSM forwarding.
Use `af_proto::zn2ds::split_forwarded` then `on_ds_packet(ds, cmd, body)`
for 206 and 201. Cancel abandoned assignments with `cancel_ds_match`.
The 4096-byte forwarding limit applies to the whole packet. Fragmentation is unknown.

PH TGame.exe uses a separate local-agent format. `begin_native_match` and
`on_game_over_buffer` accept the original pre-send memory layout for regular PvP.
No listener or transport is enabled here. Neither path accepts client scores.
Each assignment commits once with its replay receipt, PvP records and verified
mission and achievement progress. A11B and personal notices queue after commit.
Delivery order and mapping v8 BaseEXP and GP to direct credits are inferred.
The local-agent report supplies kills but no payout. Bonus formulas, item wear,
other modes and actual agent interoperability remain unverified.
Regenerate with `sh tools/gen_zn2ds.sh /path/to/TGame/TDR`.

## Player database and login

A005 restores saved A325 privacy flags and the recorded creation, previous login and logout dates.
An additive SQLite table records successful A002 creation without replacing existing profiles.
The [PH player database audit](PLAYER_DB.md) maps all 264 v8 fields and 50 v11 A005 fields to
storage and zone replies. Unproven server policy such as role grants and streaks remains unset.

## Player records and training

The 15 queries in A123–A12C and A14D–A160 read generated PH record snapshots from
`rs_player_records`. Missing records have zero counters. The viewer can query other
players for PVP, PVE, PVM, CTM, TTM, BIO, BIO2 and MDM. Personal match data (PL)
follows the profile visibility check for friends and teammates. The zone infers
self-only access for CL, daily, PVE times, PPZ, PZ2 and SV3, and prefers the UIN
over a stale name. Daily rollover and privacy-setting changes remain pending.

Training completion (A369) saves a mode once in `rs_local_match` and returns A36A
with zero GP. The zone infers that A368 should restore completed modes on profile
publish. A005 uses stored XP and the thresholds in `DefaultRankData.ini` when
available. The minimum rank is 1. See `af-server/src/records.rs` for client traces.

## Daily ranks, votes and exchanges

The lobby handles 29 PH commands in `af-server/src/daily.rs`. Rankings use saved
records. Daily boards read the latest daily snapshot. Sorting, ties and the
absence of a reset clock are documented in `daily/ranks.rs`. New-mode votes
persist once per player and mode. Feedback stays in local SQLite.

The `[daily]` section in `server.example.toml` leaves purchases, parts and
reward-card exchanges, renames and PvP win/loss resets off by default. The
enabled paths use PH catalog prices and commit inventory, wallet and account
changes together. Card balances require trusted data. Bullet purchases are
for testing while prize selection remains unknown.

PH marks the daily boards ineligible for awards. The zone returns empty or
failure replies for unavailable events, draws and unverified payouts. It
rejects attempts to enable those payouts. The client defines A200 and A201
IDs without message bodies. A008 continues to handle prop operations.

## Clans

Clans are "Team" in the PH client (`TGOnlineTeamRoom`, `GfxMovie_TeamRoom`). The 67 clan
layouts in `crates/af-proto/src/clan.rs` are generated from PH's `proto_c2zn.tdr` by
`tools/gen_tdr_structs.py` and checked by `af-server check`. Which request the client sends when,
and the result codes it expects, come from the game's own UnrealScript source, which is stored in
the decrypted `UTGame.u` and `TGameGfxUI.u` packages (`TextBuffer ScriptText` exports).

Handled (`crates/af-server/src/clans.rs`): create, name check, search, rank list (the list the
join page shows), recruit list and recruit settings, details, members, another clan's summary,
join (public joins at once, "check" clans queue a request), approve list and approval, invite and
accept, fire, promote and demote, quit, captain transfer, bulletin, introduction, dismiss, player
clan names and empty news. Members who are online get
`ZN2C_NtfRefreshPlayer`, invites and approvals as they happen. A player's clan goes out in
`NtfPlayerInfo.ClanID` at login. Clans live in the `rs_clan*` tables beside the Python server's own.

Inferred: member status values (0 offline, 1 online, the client's `FriendStateType`), immediate
dismissal, new clans hold 50 players and recruit with approval, and which side of
`NtfRefreshPlayer` is the target.

### Clan management

`clans/extra.rs` handles board posts and deletions, captain notices, recruit candidates,
mutes, renaming, safe codes and certified mail, permanent badge purchases and selection,
and the personal contribution query. Existing clan reads include board contents, mutes and
packed badges. Clan codes use salted verifiers. Opening an older database converts existing
nonempty plaintext codes. Back up the database before upgrading.

PH package defaults and scripts price renames at 10 TP per current member, notices at
50 GP per other member and the 40 permanent badge offers at 1 GP each. The wallet,
Consumer List entry and clan change commit together. The board policy, refresh payloads,
delivery order, recruit filtering, role bit interpretation and UTC quota reset are inferred.
Notices reach online members only. Mutes are exposed to the client and block board posts.
The clan chat relay does not yet enforce mutes.

B025/B026 expansion costs 10 AP (TP on the wire) per additional slot up to 1,000.
The caller pays. The server follows the PH TeamRoom button permissions for full
members through captain and treats pending dismissal as frozen. The expansion,
wallet debit and Consumer List row commit together. The quote requires the verified
TeamRoom movie in `CookedPC/UI/TGUI_Movies.upk`, its PH currency label and the
team config. Other members see the updated limit on their next clan read.

`af_catalog::gamedata` also reads the rank, chest, lottery, gift, friend card,
team and prayer tables. Display values alone cannot authorize payouts. Prayer
needs trusted personal reputation and a server cooldown. B011/B012 have IDs
without layouts. Permanent badges cannot be renewed. Personal history has five
empty slots until contributions are recorded.

### Match groups, sub-teams and warehouse

`clans/groups.rs` handles match group invitations, roster management, sub-teams,
type-zero QTalk binding and captain handover with receiver confirmation. Temporary
groups and pending offers are connection-local. Permanent rosters, sub-team assignments
and room settings survive restart. The match service can read `Store::clan_group`,
`clan_group_of` and `clan_group_list`. Rank and match statistics remain empty.

PH defines B070/B071 for individual clan match details. The zone validates B070's
eight-byte `DestUin` and sends nothing. The PH team-match dispatcher skips B071,
and no active sender or record display was identified. The group page uses B06E/B06F.

The PH defaults specify five to eight players for group creation. Mandatory consent
from the exact temporary roster, allocation of local IDs, notification delivery and
some permission checks are inferred. No group creation fee was established. Combine
requests fail without a quote because the client supplies only a display multiplier.

The warehouse transfers individual droppable items and saves inventory and stock
together. Role thresholds use PH script posts. Room numbering, default leader access
and inventory notification order are inferred. The existing level-one clan opens
the mall and one storage room. Moves require two unlocked storage rooms. Contribution
pricing and rewards are unknown and remain zero. Dismissal with unexpired stock is
blocked to avoid item loss. No shop, bundle or stack transfers are implemented.

## Parties and room allocation

The zone handles 57 PH client commands in `crates/af-server/src/teams` and
`teams.rs`. Personal (10xx), bounty (120x–124x), clan (128x–12Ax) and Mode Guide
(13xx) parties support invitations, membership, readiness, matching, game status
and dismissal. Party state lasts for the connection. The membership limits and
notification recipients are inferred from the PH screens and native callbacks.

A3A0 and Mode Guide can launch a single explicit map with the configured
dedicated server. The zone reserves a private room and uses the existing ticket
path for each player's A3A5. The roster size and room seat rules are local
defaults. A3A3 cancels a pending solo request. A3A7 is decoded without selecting
a region. A3A8 releases the player's Mode Guide reservation.

Competitive requests omit the world map. Those and multi-map searches remain
cancellable until an authoritative selector supplies an assignment through
`assign_team_match` or `assign_room_map`. No selector is connected. Competitive
F107 delivery is tested with explicit assignments. Composite mode resolution,
opponent selection, competitive eligibility, bounty billing and rewards remain
open. The server does not guess a rotation or charge the player.

## Friends

The game's own files call friends "SNS". The layouts in `crates/af-proto/src/friend.rs` are
generated from `proto_c2zn.tdr` the same way as the clan ones. Result codes come from the game's
UnrealScript (`TGOnlineClient`, `GfxMovie_AddFriend`, `GfxMovie_GeneralPlayerList`,
`TGUI_FriendList`).

Handled (`crates/af-server/src/friends.rs`): the friend list, blacklist and groups at login (A323
plus names in A340), friend status, add by number or nickname, accept or refuse, delete,
blacklist add and remove, find a player, friend groups (add, rename, delete, move a friend),
privacy flags, inviting a friend to your room and their answer, inviting idle players, following
a friend (A317, then A120 into the room), player experience lookups and the online player list.
A326 carries login and logout. A303/A304 refresh the actual channel, room and
individual match status. A33F supplies clan names for the A33E online list.
Room invitations are scoped to both players, the room and the entry type.

Friend requests, replies and deletions use recipient-owned mailbox IDs.
Online profiles receive A306, A308 or A324. AB02 restores saved messages on
login, including gift requests and refusals. The server infers request ID
allocation, duplicate handling and replay timing. With no saved A325, the
profile advertises verification so PH can show the request. A saved zero
still refuses it. The original initial flags, automatic acceptance,
invitation timeouts and unsolicited movement updates remain unverified.

PH impressions use the selectable IDs from DefaultUI.ini and TGameGfxUI.int.
AC02 totals use zero-based array indices. Recent entries and A323 use the
full IDs. New entries use `rs_friend_impression_ph`. The legacy table cannot
represent these IDs and remains untouched. A319 checks the AskFor flag
independently of Give. The installed PH catalog has no enabled AskFor rows.

## Player settings and friend extras

The zone saves preferences and system bindings (A135, A141) and returns A134
at profile publication. Comparing both login CRCs and replaying the A366 expiry
list are inferred. A134 includes the saved A135 mode and map preferences.
FF04 and A1FD are saved separately. A1FE echoes the player's A1FD flags.
PH reads bit 0 for recording. No login replay or search use of A1FD was
found. Skill selection (A13B) has no confirmed PH consumer and is only decoded.
F203 controls personal record visibility. Team privacy is stored
pending a verified team record path.

The settings module also handles room owner kicks, idle players, name lookups,
friend impressions and remarks, card lookups, gift requests and refusals. QQ
lists use local contacts. The idle filter, impression ordering, presence times,
mail replay and gift history visibility are inferred from PH client code.
Card rewards, external invitations, zone transfers and live streams are unavailable.
The zone validates file and analytics messages without acting on them. GM
notifications grant no powers and the player listing returns an empty last page.
Administration stays in the web panel.

## Chat

The PH Rust zone handles channel, room and clan ("Team") broadcasts (A403/A404) and
stranger, friend and clan-member whispers (A405/A406). Senders get A408 on success or
A402 on failure. The generated layouts and wire values come from `proto_c2zn.tdr`.
`TGOnlineClient`, `TGOnlineChatManager`, the two chat movies and `GfxMovie_FriendWhisper`
show how the PH client submits messages and displays replies.

Channel broadcasts use the zone's single channel. Room and clan broadcasts use current
membership. A whisper blocked by `rs_enemy` gets the same reply as an offline target,
an inferred fallback because the scripts show only client-side blacklist filtering.

Normal speaker chat (A407) requires a matching inventory item. Consuming one
unit and sending A401 to other online zone players are inferred from the client's
stack checks and chat callbacks. Other speaker types, GM chat, banned-word
filtering, voice, clan speech bans and game-specific chat channels remain unavailable.

## Web site

`crates/af-server/src/web.rs` serves a registration page (`/register`) and an admin panel (`/admin`) next to the game listeners, configured in `[web]`. Registration uses the same account rules and verifiers as `account-create` and stores the visitor's address; the admin panel lists the server's state and accounts and can create accounts, set passwords and disable or enable logins (the `status` column the AUTH check already reads). Per player it edits the wallet, adds Mall commodities to storage (`af_game::shop::build_commodity_props`, as a purchase does), removes items (`Inventory::remove_tree`, as drop and expiry do) and sends operator gifts; wallet and item edits are refused while the UIN is in `ZoneService::online`, since the connection's own `PlayerState` is saved over the database. Operator gifts are rows in `rs_mail_purchase`/`rs_mail_gift` with the receiver as payer (the table needs a real profile) and the chosen sender name as `payer_nickname`, so they arrive through the existing A007 gift list and A008 claim; they are pushed at once to an online receiver. That the client shows such a gift as received from that name follows from `UpdateGiftList` reading `PayerNickName` and `Type`, not from a live test. Every panel change and registration goes to `rs_admin_log` (`af-store/src/admin.rs`) with what is needed to undo it; undo refuses when the current state no longer matches what was logged. `registration_access` and `admin_access` (`local`, `lan`, `any`) are checked against each visitor's address; both default to `local`. The admin panel stays off without a password, uses an HttpOnly SameSite=Strict cookie and a per-session form token, and locks an address out after 5 wrong passwords. Plain HTTP with std only, no extra dependencies.

## Achievements and player cards

C001–C012 cover category progress, earned cards, new completions, card edits, score,
recent and per-level history, friend checks, card lookups, match card notices and
score awards. The server loads 355 IDs across 440 stages from
`DefaultTGAchievementSystem.ini` and six item bundles from `DefaultTGAchievementAward.ini`.
Set `AF_PH_CONFIG_DIR` to the installed `TGame/Config` directory when running tests
to exercise the full catalogs. SQLite stores progress, first completions, claims
and the equipped card. A claim commits with the inventory and uses the shop's A00A path.

Clan membership, friend count, GP/AP spending and storage size use server data.
PvP settlement calls `ZoneService::record_achievement_progress(uin, id, total)`
with an absolute verified counter or 1 for a completed event, then delivers the returned
C005 frames to that player. Ladder, other mode objectives and QT voice conditions
remain pending. C00C cannot supply a counter.

The current-stage encoding, timestamp units, rejection codes, C010 audience and
C012-before-A00A order are inferred. The movie disables claims after any award bit
is set. There is no monthly reset or activity-day eligibility rule yet. See
`crates/af-server/src/achievements.rs` for the script references.

## Missions and daily tasks

The zone loads open tasks from `TGame/Data/S_ResourceMission.bin` and rank thresholds from
`DefaultRankData.ini`. D001–D013 cover offers, progress, acceptance, view state, timers,
drop and commit. D020 and D008 cannot grant client-reported progress in this PH catalog.
D014–D019 have rejection or notification handling only. No survey or QT task is open.
A fresh account has no eligible task until rank 2 without a net café entitlement.

`rs_missions` and `rs_mission_finishes` retain progress and completion counts. GP/MP
credits commit with the claim and publish the shop wallet and Consumer List frames.
The per-player random draw, weekly anchor, failed-only drop and notification order are
inferred. Daily cycles roll over at 00:00 UTC. Online time works for missions 37–39.
Regular PvP qualifies tasks 1, 2, 10, 11, 46, 47 and 49–51 using the active
acceptance GID and exact catalog condition. Other modes and clan prestige remain pending. Set `AF_PH_ROOT` to a PH install to run the mission tests with real data.

## Next milestones

1. Pass the room's map and players to the dedicated server, match results.
2. Nickname change and the systems listed as not done above.

## Mail and gifts

Friend notes (A329/A32A) are saved in SQLite and published in the recipient's next
lobby profile (AB02). AB04 marks selected mail as read and AB03 deletes it.
The PH client enables friend notes at 50 intimacy. The current Rust friends service
reports stored intimacy and has no gameplay path that increases it.

Set `[features] enable_gifts = true` to enable catalog gifts for eligible friends.
A505/A506 saves a paid gift, A007 publishes its history, A31D/A31E carries the
optional note, and A507/A508 claims the item through the recipient's inventory.
The catalog supplies the price, contents and duration. Restarting the zone preserves
unclaimed gifts and unread notes. Each claim grants the items once.

The exact native offline gift-blob format remains unverified. Unread present notes
use A31E after the login mailbox and gift list. A319–A31C handle requests and
refusals without charging a wallet. The paid completion link is unverified.
A50D hides eligible history for the requesting viewer and preserves unclaimed
gifts. System gifts remain outside this implementation.
