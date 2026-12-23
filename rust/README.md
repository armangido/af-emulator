# af-server (Rust rewrite)

This folder is the Rust rewrite of the Python emulator in `server/`. It is being built in
milestones; the Python server stays in place until the Rust one reaches parity.

**Milestone 1 (this folder today): inventory and shop.** Equip, take off, drop, item expiry,
durability repair, time extension and Mall purchases, persisted in the same SQLite database the
Python server uses. The client cannot connect to the Rust server yet: the login and zone
transport (TCLS VERSION/AUTH/DIR, ROLE and ZONE encryption) is the next milestone. Until then the
handlers are exercised by tests and by `af-server dry-run` against the real game files.

## Source of truth

Behaviour is taken from the game's own files, not guessed:

| What | Where it comes from |
|---|---|
| Message layouts (field order, widths, capacities, refer counts) | `TGame/TDR/proto_c2zn.tdr`, read at start-up by `af-tdr::metalib` and compared field by field (`game.verify_protocol`) |
| Command IDs, result codes, enums | the same file's macro table (`af-proto/src/ids.rs`, also checked at start-up) |
| Item slots, repair type/price, durability, can-unequip, droppable | `TGame/Config/DefaultItemLibrary.ini` (AES-128-ECB + zlib), read by `af-catalog` |
| Prices, validity periods, bundles, currency | `TGame/Config/DefaultCommodityLibrary.ini` |
| Wire framing, GID projection, PropInfo display rules | live-verified Python code paths, cited in each module |

Checked on the owner's Linux server copy of the PH client (`proto_c2zn.tdr` SHA-256
`712d4eeb…58d2`): 23 structs, 113 fields and 66 macros, zero mismatches.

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

Still inferred, to confirm in a live session:

* The repair price formula. The client computes it in the UnrealScript event
  `GetCurrentRepairPriceValue` (compressed `UTGame.u`); the native renew handlers in TGame.exe
  are obfuscated. The server charges `ceil(nRepairPrice × missing / DurableMax)`.
* Whether the client needs the `A00A` follow-up after `A50C`/`A50A` (sent, with `OpType = MOD`).
* `ResDropProp.AddGP` is sent as 0.

## Layout

```
crates/af-tdr      TDR codec, zone app frames, read-only proto_c2zn.tdr reader
crates/af-proto    message structs + IDs, verified against the metalib
crates/af-config   server.toml
crates/af-catalog  encrypted item/commodity library reader
crates/af-game     player state, inventory, renew, shop rules (pure logic)
crates/af-store    SQLite, schema-compatible with server/player_db.py
crates/af-server   zone handlers + `af-server` CLI
```

## Use

```sh
cd rust
cp server.example.toml server.toml   # set [game] root to your PH install
cargo test --workspace
cargo run --release -p af-server -- check   --config server.toml
cargo run --release -p af-server -- dry-run --config server.toml
```

`check` verifies the protocol, loads both catalogs and opens the database. `dry-run` plays a
scripted session for a fresh in-memory player: take off and re-equip the starter shotgun, switch
backpacks, buy a GP durability weapon, wear it down, repair it, buy an MP time-limited weapon,
extend it, then drop the first weapon.

## Next milestones

1. Transport: TCLS VERSION/AUTH/DIR, ROLE (QQTEA bootstrap) and ZONE (mode 3/4) encryption, so
   the stock client logs in to the Rust server and reaches these handlers.
2. Login profile flow (A000-A006), rooms and dedicated-server hand-off.
3. Clans, friends, development web, then retire `server/`.
