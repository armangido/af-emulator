# af-server (Rust rewrite)

This folder is the Rust rewrite of the Python emulator in `server/`. It is being built in
milestones; the Python server stays in place until the Rust one reaches parity.

**Milestone 1: inventory and shop.** Equip, take off, drop, item expiry, durability repair,
time extension and Mall purchases, persisted in the same SQLite database the Python server uses.

**Milestone 2: login and the game connection.** `af-server serve` runs every listener the client
talks to: VERSION (9060), AUTH/APAccount (8000), DIR (9010), ROLE (65005: the launcher's TACC role
query and TGame's zone list) and ZONE (65006). A client logs in, creates its character name the
first time, gets its profile, inventory and wallet, and then reaches the inventory and shop
handlers. A TGame restart within the session lifetime reconnects without logging in again.
Accounts and sessions use the Python server's tables, so the two servers can share a database.
Rooms, matches, friends and clans are not ported yet; their commands are logged and ignored.

## Source of truth

Behaviour is taken from the game's own files, not guessed:

| What | Where it comes from |
|---|---|
| Message layouts (field order, widths, capacities, refer counts) | `TGame/TDR/proto_c2zn.tdr`, read at start-up by `af-tdr::metalib` and compared field by field (`game.verify_protocol`) |
| Command IDs, result codes, enums | the same file's macro table (`af-proto/src/ids.rs`, also checked at start-up) |
| Item slots, repair type/price, durability, can-unequip, droppable | `TGame/Config/DefaultItemLibrary.ini` (AES-128-ECB + zlib), read by `af-catalog` |
| Prices, validity periods, bundles, currency | `TGame/Config/DefaultCommodityLibrary.ini` |
| Zone list (GEO) layouts | `TGame/TDR/proto_c2geo.tdr`, checked the same way |
| Connection layer: TPDU base, AUTH/SYN/SYNACK/CHGSKEY/IDENT/RELAY extensions, AP ticket auth | the tconnd metalib compiled into Tencent's `ProtocalHandler.dll` (see below) |
| Launcher role query (TACC) and server list (DIR) | the metalibs compiled into Tencent's `tacc_2_1.dll` and `DirInfo3_0.dll` |
| Wire framing, GID projection, PropInfo display rules, cipher details, login order | live-verified Python code paths, cited in each module |

Checked on the owner's Linux server copy of the PH client (`proto_c2zn.tdr` SHA-256
`712d4eeb…58d2`, `proto_c2geo.tdr` `92476cbf…0f22`): 54 structs, 257 fields and 107 macros,
zero mismatches.

The Linux server's PH copy has `TGame.exe` but not its `TCLS` folder, so PH's own
`ProtocalHandler.dll`, `tacc_2_1.dll` and `DirInfo3_0.dll` are not there. The connection-layer
layouts were read from the same Tencent libraries in the Ni Zhan client on that server (tconnd
2.3.11 `tqqapi`): `TPDUBase`, `TPDUExtSyn/SynAck/ChgSkey/Ident/Relay/AuthInfo`, `TApAuthInfo`,
`TQQUnifiedSig`, `TACCCliPkg`, `GetDirTreeRsp`. Every byte the Python server proved live matches
those tables. The four ciphers (AP, TPDU mode 3 and 4, QQ TEA) were cross-checked against the
Python implementation in both directions.

Differences from the Python server that come from the binary data:

* Shop failure codes are `0x02xx` (`SHOP_ERR_FAIL = 0x200`, `NOTENOUGHMONEY = 0x20C`, …). Python
  sends `0x82xx`.
* `EUpdatePropertyType_BUY` is 2. Python sends 8, which is `ADDAVAILD` in the metalib.
* `ID_ZN2C_NTF_PROPOPERATION` is `0xA00B`. Python sends the equip echo as `0xA00A`
  (`UpdatePlayerProperty`). `inventory.prop_operation_notify = "legacy-a00a"` restores the old
  behaviour for side-by-side live testing.
* Weapon durability comes from `DurableMax` (e.g. M4A1 2160). Python stored 100.
* `bCanUnequip = false` blocks take-off and `bDroppable = false` blocks drop.
* Repair (`0xA50B`) and time extension (`0xA509`) are new; Python had neither.
* Season-time replies (`0xF125`/`0xF127`) are six `i32` with no Result field. Python put a
  `u16` Result first, shifting every field by two bytes.
* `0xA357`/`0xA358` is `DetailedMainChnlList`, not a channel ping. The Rust server answers with
  Result and zero rows; Python sent Result and an empty string.
* `0xC119`/`0xC11A` is `DailyNoticeRSC` (Python called it current online time); the four zero
  bytes both send are `Count = 0`. The real online-time pair is `0xC111`/`0xC112`.

Still inferred, to confirm in a live session:

* The repair price formula. The client computes it in the UnrealScript event
  `GetCurrentRepairPriceValue` (compressed `UTGame.u`); the native renew handlers in TGame.exe
  are obfuscated. The server charges `ceil(nRepairPrice × missing / DurableMax)`.
* Whether the client needs the `A00A` follow-up after `A50C`/`A50A` (sent, with `OpType = MOD`).
* `ResDropProp.AddGP` is sent as 0.
* A001 result `0x0401` for an account without a nickname. It is not a metalib macro; the Python
  server traced the client's login error routing to the create-character screen with it.
* The login publish order (A005 without role, A006, A005 with role, A00A, FF13, only after FF05)
  and the first-character order (A003 and A005, A006 only after A146/A147).

## Layout

```
crates/af-tdr      TDR codec, zone app frames, read-only proto_c2zn.tdr reader
crates/af-proto    message structs + IDs, verified against the metalib
crates/af-config   server.toml
crates/af-catalog  encrypted item/commodity library reader
crates/af-game     player state, inventory, renew, shop rules (pure logic)
crates/af-store    SQLite, schema-compatible with server/player_db.py
crates/af-net      login and connection: AUTH/AP, DIR, TACC role query, TPDU, ciphers, sessions
crates/af-server   zone and lobby handlers, TCP listeners, `af-server` CLI
```

## Use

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

`check` verifies the protocol, loads both catalogs and opens the database. `dry-run` plays a
scripted session for a fresh in-memory player: take off and re-equip the starter shotgun, switch
backpacks, buy a GP durability weapon, wear it down, repair it, buy an MP time-limited weapon,
extend it, then drop the first weapon.

## Next milestones

1. Rooms, matches and the dedicated-server hand-off.
2. Friends, clans, nickname change, development web, then retire `server/`.
