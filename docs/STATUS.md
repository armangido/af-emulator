# Project Status

This page tracks the **public stable baseline only**.

Current public baseline: **v143b**

Experimental or unverified work is excluded from `main` until it is reproducibly verified with the Assault Fire PH client.

## Status legend

| Mark | Meaning |
|---|---|
| ✅ Working | Reproducible in the current public baseline |
| 🟡 Partial | Implemented enough for testing/research, but not complete or not fully live-verified |
| 🔴 Broken / unavailable | Known not to work, intentionally excluded, or missing required protocol behavior |
| 🛠 Wanted | A feature we want contributors to help implement or verify |

## What currently works

| Area | Status | Notes |
|---|---:|---|
| VERSION service | ✅ | Local version-service response path is implemented. |
| AUTH handshake | ✅ | RSA/DH/AES authentication path used by the local client is implemented. |
| DIR/server discovery | ✅ | Local directory response and server endpoint discovery are implemented. |
| ROLE/ZONE connection foundation | ✅ | The public v143b baseline can bring the existing local profile through the established login path. |
| Existing local player/profile state | ✅ | v143b has a known local player/profile path and persisted player state. |
| Local username/password registration | ✅ | The development website creates accounts in the shared SQLite database used by game AUTH; the one-click launcher opens it on loopback. |
| PlayerInfo / property delivery | ✅ | Stable player information and property/inventory messages used by v143b are implemented. |
| Shop foundation | ✅ | Stable shop/balance/purchase work from the pre-v95 branch is present. |
| Clan ID persistence | ✅ | Creation and invited membership confirmed in the PH client; authoritative SQLite membership projects ClanID at login and refresh. See [CLANS.md](CLANS.md). |
| Clan name verification/create request shapes | ✅ | B00F/B010 and B001/B002 use recovered PH schemas and 32-bit clan result codes; creation confirmed in-game. |
| DS UDP bridge v9 | ✅ | Multi-peer first-packet latch bridge used by the integrated v143b PvE handoff. |
| AFDEV PvE loader v48 | ✅ | Lazy multi-instance AFDEV loader started on the first valid DS UDP packet; launches the room-selected installed map/game class and requires the verified disk ServerMove-v4 path. |
| Native ServerMove v4 | ✅ | Public one-click setup patches only the local `TGame_AFDEV.exe`; live traces verified the exact reconstructed body driving authoritative movement in Survival and Steel Fortress. The older runtime movement bridge is retired; Steel/TGIF defers v4 only during map OPEN and restores it after LoadMap stage 7. |
| PvE dedicated-server/gameplay handoff + map selection | ✅ | v143b integrates the lazy v48 AFDEV + v9 bridge path, zero-DSKey readiness gate, stock A10A/A11E map/settings propagation, and player-scoped DS cleanup. |
| Dedicated-server reservation and UE3 handoff | ✅ | A10A reserves capacity, A3A0/A113 arm the DS path, A11A assigns the endpoint, and AFDEV starts lazily on the first valid DS UDP packet. |

## Partial or research-grade features

| Area | Status | Current limitation |
|---|---:|---|
| Lobby browser | ✅ | Live two-stock-client PH validation covers automatic A100/A102 first paint, enterable room rows, and shared room visibility. A102 now uses verified FIRST|LAST page flags, so the stock list paints without a manual filter toggle. |
| Room create/list behavior | ✅ | Core two-client create/list/join/leave/ready/camp-switch behavior is live-verified. Stock A103 room entry, shared A105/A106 state, cleanup/owner transfer, and the With32 sparse camp-seat layout are integrated. Larger-scale production policy remains separate. |
| Friends | 🟡 | v143b includes A303-A30A foundation and a local test friend path; real two-client persisted social behavior belongs to later experimental work and is not part of the public baseline. |
| Private chat | 🟡 | v143b uses a LocalFriend echo/test path. Real friend-to-friend online/offline delivery is not part of this stable baseline. |
| Clans | 🟡 | Persistent creation, rosters, announcements, expansion, catalog badge purchases/defaults/equipment and invitations are integrated. Creation, expansion, badge setting and invitations confirmed in-game; dynamic appointments, immediate disband and paid expansion are implemented with live confirmation pending. See [CLANS.md](CLANS.md). |
| Inventory/equipment | 🟡 | The stable profile/property path works, but not every item/equipment/UI edge case is verified. |
| Match allocation / capacity policy | 🟡 | The stock A10A/A11A handoff and lazy per-room DS path are integrated, but production-grade pooling, capacity policy, abuse limits, and large-scale multi-host orchestration still need work. |
| Legacy kernel security-driver compatibility | 🟡 | The original client security driver can cause startup/crash problems on modern Windows independently of the emulator. Track separately in Issue #4; system-level changes are outside the supported emulator implementation. |
| TDR/protocol documentation | 🟡 | Many structures/opcodes are known, but documentation and exact field verification are incomplete. |
| Native AP/TP refresh | ✅ | PH v1.0.0.24 live-verified: `OnlineRequest_UpdateTPValue()` emits A50E; the server reloads the authoritative SQLite wallet and publishes AP through the 36-byte A00A UpdatePlayerProperty schema with TP flag `0x01` and TPBALANCE reason `0x2A`. Repeated refreshes are read-only/idempotent. |
| GP/MP live wallet refresh | 🟡 | Integrated on the same A50E boundary using the recovered A00A bitmask flags GP `0x02` and MP `0x10`. The server republishes absolute SQLite AP/GP/MP values without process-memory writes; GP/MP still need one live stock-client display verification before promotion to ✅. |
| Consumer List purchase history | 🟡 | Issue #42. PH v1.0.0.24 live-verified `ZN2C_NtfMoneyFlow` command `0xA367`: successful AP and GP purchases render with signed debit and resulting balance. Purchases are now stored in SQLite `player_moneyflow` atomically with wallet/inventory state and replayed on login in chunks of at most 90 rows (latest 360). TDR `datetime` uses the verified 8-byte scalar encoding. Persistence/replay is implemented and awaiting one live relog/server-restart verification; richer item-detail text remains follow-up work. |

## Broken, unavailable, or intentionally excluded

| Area | Status | Why |
|---|---:|---|
| First-game nickname/profile initialization | 🔴 | Website account registration works, but the separate stock-client first-login nickname/profile flow is not yet considered stable. |
| First-login nickname UI | 🔴 | Not part of v143b and not yet reproducibly verified for the public baseline. |
| New-account starter inventory/profile lifecycle | 🔴 | Depends on the experimental account-creation work and is intentionally excluded. |
| Real multi-account login lifecycle | 🟡 | Native AP login now verifies the registered account's password token and uses its SQLite UIN. Full multi-account game-session and inventory isolation still needs end-to-end validation. |
| Real two-client friends/private chat | 🔴 | Not included in v143b; later work still needs proper stock-client validation before promotion. |
| Full clan UI/detail/member rendering | 🟡 | Metadata-based detail/roster responses and reopen refresh are integrated. Immediate disband clears all members; captain transfer, named groups, offline notifications and progression remain pending. |
| Survival enemy/round backend lifecycle | 🔴 | Not implemented as a complete public stable backend. |
| Full match start → gameplay → result lifecycle | 🔴 | Not complete in v143b. |
| Match history / ranking / player-card stock UI | 🔴 | Later backend experiments exist, but exact retail-client wire/UI integration is not part of v143b. |
| Party/squad/team matchmaking | 🔴 | Not implemented in the stable public baseline. |
| Quick-match queue | 🔴 | Not implemented in v143b. |
| Mail/inbox | 🔴 | Not implemented in the stable public baseline. |
| Achievements/missions full stock UI integration | 🔴 | Not implemented in v143b. |
| Calendar/daily-login UI | 🔴 | Not part of v143b. |

## What we want to implement

These are good contribution targets:

1. **Protocol documentation** — turn recovered command IDs and packet layouts into readable, reproducible documentation.
2. **Tests** — add unit tests and sanitized packet fixtures for VERSION, AUTH, DIR, ROLE, and ZONE behavior.
3. **PvE result/reward lifecycle** — recover authoritative completion plus the stock results/rewards presentation for every supported stock-selected PvE map, then award/persist EXP/AP exactly once.
4. **Two-client social verification** — implement and verify friends, presence, friend requests, private chat, and reconnect behavior without depending on the broken first-login work.
5. **Clan completion** — confirm promotion/demotion in the PH client, confirm disband/paid expansion, then finish captain transfer, offline notifications and progression.
6. **Existing-account persistence cleanup** — make stable existing-profile persistence easier to configure and test.
7. **PvE lifecycle follow-up** — current priority: authoritative round completion, reward calculation/persistence, and stock client result/reward UI now that the lobby/room and generic DS handoff paths are integrated.
8. **Dedicated-server scaling and capacity controls** — harden DS pooling, capacity rejection, one-lobby-per-player rules, rate limits, idempotency, and multi-host orchestration.
9. **Match lifecycle** — room start, loading, gameplay session, match completion, rewards/results, and clean teardown.
10. **Developer tooling** — packet decoders, protocol inspectors, sanitized logging, automated smoke tests, and reproducible test harnesses.

## Promotion rule

A feature should not move into the stable public baseline just because a backend implementation exists.

Before promotion to `main`, we want evidence that:

- the expected stock Assault Fire PH client request is observed;
- the response schema is based on verified protocol evidence rather than guessed nested structures;
- the feature does not regress the existing v143b login/profile path or solved PvE runtime;
- secrets, copyrighted assets, and personal data are not included;
- reproduction steps are documented.

If you are researching an incomplete feature, opening an issue with logs, packet IDs, sanitized hex, or static-analysis findings is already a useful contribution.

## Solved PvE handoff and map selection

The v143b server, lazy DS spawner, v48 AFDEV loader and v9 multi-peer latch bridge are integrated. A10A is reserve-only and seeds the selected room map/settings; A11E can replace them before start; A3A0/A113 arm the match path; AFDEV starts on the first valid DS UDP packet; SESSION_READY is gated by the verified runtime state. See [PVE_RUNTIME.md](PVE_RUNTIME.md).

## Experimental direct startup (2026-10-20)

The `afdev-direct-startup-v4` branch integrates the native DirectMap v3 server build with the v48 loader. It supplies the room URL through a private child environment, verifies the initial native URL/world/game class and skips the second `OPEN`. Older server builds retain the existing launch path. No game binaries or assets are included.

Local syntax and focused capability, environment-isolation, direct/legacy branch and readiness-rejection checks passed. Windows gameplay validation is pending; this is not promoted to the stable v143b baseline. Next: launch a room using the locally installed v3 `TGame_AFDEV.exe`, confirm the `[AFDEV-DIRECT-v4] VERIFIED` marker and `initial_map_verified` readiness field, then validate gameplay and teardown.


## AFDEV working-set trim (2026-10-20)

The spawner enables `AF_DS_TRIM_WORKING_SET=1` by default. After the relay reaches `READY` (the first AFDEV UDP reply), it makes one best-effort Windows `EmptyWorkingSet` call for that allocation. Repeated READY reports do not repeat the trim; a fresh allocation gets its own attempt. Failures are nonfatal.

This reduces resident physical memory by evicting cold pages. It does not free game allocations, reduce private committed memory, unload assets, or impose a memory cap. Pages can return during play, potentially causing page faults and brief stutter. Check the `DS-MEM` log and room snapshot fields for before/after working-set and private-memory measurements, attempt status, and errors.

To disable before starting the emulator in PowerShell: `$env:AF_DS_TRIM_WORKING_SET = "0"`.

Validation: Python syntax and bounded source checks; Windows live memory and gameplay verification remains pending.


## ServerMove wrapper audit (2026-10-20)

Review scope: current 639-byte ServerMove-v4 template, relocation builder, loader verification, and native callees in the uploaded PH AFDEV dump. This is a partial static audit, not certification of every movement mode.

- Confirmed defect: the three MULSS instructions at body offsets 0x084, 0x096 and 0x0A8 contain absolute pointers to the embedded 0.1 acceleration scale at template VA 0x025BE27B. Previously only six CALL operands were relocated. When .afm4 is placed elsewhere, acceleration reads the wrong address, potentially corrupting movement or faulting.
- Fix: validate and relocate all three data references to actual body VA + 0x27B. At the observed dump placement 0x025BE000, output remains byte-for-byte identical to the previously live-verified body. Existing correctly placed installations do not require replacement.
- Checked: wrapper preserves EBX/ESI/EDI/EBP and returns with 40-byte argument cleanup. Dump-native CheckSpeedHack, FaceRotation thunk and MoveAutonomous return with 4-, 16- and 32-byte cleanup respectively, matching the wrapper's argument pushes. These checks do not prove every callback path or full gameplay fidelity.
- Unresolved: the wrapper captures rotation after SetRotation. Its yaw delta passed to MoveAutonomous is consequently zero under normal SetRotation behavior. Determine the intended PH delta semantics from a compatible original ServerMove implementation before altering this path.
- Known gap: exact Pawn.MaxPitchLimit offset and swimming/flying pitch clamp remain unrecovered.
- Loader limitation: live validation checks the redirect and 32-byte body prefix, rather than the complete relocated body. Disk classify validates the complete body; direct/manual loader launches have weaker coverage.
- Evidence: bounded Python checks passed for all six call targets and three scale reads at body VAs 0x025BE000, 0x02600000 and 0x027AB000; original-layout SHA256 remains da3cabb501ac8d4eb937aba3759864e029c63af97d2a5964b26e72685c9429c4. No new Windows gameplay run was performed.

Next: verify a relocated local AFDEV image on Windows, recover original rotation/pitch behavior, and strengthen live validation without changing standalone loader packaging. Do not describe this audit as proof of complete stock equivalence.


### Follow-up: reported launch/automatic-mech failures and reference comparison

User reproduction: in a beach-like Bio/Mutation map, a pad sometimes boosts the player upward and then pulls them down. Separately, purchasing an automatically moving mech while facing backward leaves the player/mech with the wrong orientation and can lead to falling off the map; no W input is required. The precise map and whether body heading, camera heading or attachment is incorrect remain unverified. Do not treat this as reversed keyboard input.

Static PH wrapper observation: client view is applied through SetRotation, then the pawn FaceRotation event is dispatched before MoveAutonomous. This is a candidate interaction with scripted vehicle heading, not a confirmed cause. The previously inspected CheckSpeedHack rejection branch can clear pawn velocity, and stock correction compares server/client position; neither branch has been observed during the failed jump.

The existing PH dump contains script-bearing PVEGame.PVEMecha.AttachDriver (290 script bytes), DriverEnter (102), PossessedBy (118) and FaceRotation (229). Recover their class/state behavior before introducing a vehicle-specific bypass.

Compared the supplied Reconstructed-TGames Version 2.0.6.3.3 reference offline: SHA256 8490575c286f023b701fb798b15e26dc2b047ef3b73843d7118293d1c57fec0b. The native registration table identifies execServerMove at 0x0096DEA0. Multiple virtual tables have the adjacent targets ServerMove=0x016B5D40, correction=0x00912620, MoveAutonomous=0x009124B0. The ServerMove target begins C2 44 00 (ret 0x44), so it too is stripped and has a different argument layout from PH ret 0x28. It cannot supply the missing original PH wrapper. No reference executable or driver was run or modified.

Next: decode the relevant PH mech possession/rotation script and trace failed-pad velocity/correction ordering in the affected session. Neither reported gameplay defect is fixed by the relocation repair alone.


### Additional reference: October 2026 v1.0.1.154 directory

Offline-inspected the exact TGame.exe blob a75adb36c1f8b5da363438090d8ae2c113442985 from Reconstructed-TGames/Version 1.0.1.154 Latest Build October 2026. Size 80,498,688 bytes; SHA256 a586f6cf1b4ccc50abb773a258056daba75cae662eda81ef93b5c8b6ff80dff0. Machine AMD64, PE32+, image base 0x140000000. No game code or drivers were executed.

Registration maps APlayerControllerexecServerMove to 0x14079A2A0. Disassembly proves its virtual dispatch uses slot +0x9A8. APlayerControllerexecMoveAutonomous at 0x14079A6D0 uses +0x9B8. Thirty read-only table references to the generic MoveAutonomous implementation 0x14073C5D0 have the ServerMove slot two pointers earlier pointing to 0x140112E90. That target begins C2 00 00 followed by CC padding: an immediate ret 0, not a full movement wrapper. Adjacent correction implementation is 0x14073C790 in the generic table family; some tables use other correction overrides.

Conclusion scoped to the traced shared native path in this exact TGame.exe: still stripped, so it cannot supply the original PH ServerMove body. This does not inspect every possible alternate movement implementation, the separate TGame_NZQQ_SERVER.exe blob, or the protected executable in that directory. x64 calling conventions and layout differ from PH x86; do not transplant raw code or offsets.


### PH gameplay diagnosis: movement capture helper

Added tools/research/af_movement_probe.py to capture the reported faults without a full dump or process modification. On Windows it auto-selects a single TGame_AFDEV.exe (or accepts --pid), validates the known PH native anchors, samples supported PlayerControllers from the persistent-level actor list, and records pawn/acknowledged-pawn transitions, controller/pawn headings, position, velocity, physics and movement timestamps to JSONL. Process access is VM_READ and QUERY_LIMITED_INFORMATION only. Default duration is 90 seconds, interval 20 ms. Run during the affected room: py -3.12 tools/research/af_movement_probe.py --seconds 90. Multiple AFDEV processes require --pid. No supported controllers produces exit code 2. This is a sampler: brief transitions can be missed, and it cannot establish which native function/RPC caused a correction.

Further static evidence from PH dump:
- PVEPlayerController.PlayerWalking.PlayerMove references PVEMecha and aligns controller Rotation with Pawn.Rotation before movement processing. The observed bytecode has an earlier OldRotation snapshot before rotation update; this supports investigating the wrapper's rotation ordering, but does not by itself establish server-side stock semantics.
- PVEMecha.FaceRotation contains the pawn rotation setter, and TGIFMechaFactory.Active.SpawnVehicle has an explicit SpawnRot argument. The exact automatic-mech purchase/possession transition needs runtime observation before selecting a heading guard.
- Engine.SVehicleSimBase.bAutoDrive belongs to the simulation object, not a generic PVEMecha flag. Do not use a guessed pawn offset for it.
- UDKBase.UDKJumpPad.Touch queues PendingTouch. PostTouch contains the JumpVelocity-to-pawn-Velocity write and associated physics, gravity and air-control handling. This shows a surviving scripted launch path, not proof that the affected Bio map uses that exact class or that the server executes it during a failed launch.

Validation: helper Python syntax compiled on NiZhanTest; no Windows sampling run performed. Both reported gameplay failures remain unresolved. The current patch only fixes constant relocation; no speculative impulse boost, correction bypass, or vehicle yaw inversion has been installed. Next evidence required is one capture covering successful/failed pad use and purchasing while facing backward. It will distinguish persistent heading/possession disagreement from vertical-velocity divergence; event-level tracing may still be necessary.


## Backpack purchase live refresh (2026-10-21)

Experimental branch: `fix/backpack-purchase-live-refresh`, based on main
769929e0f26db135e438d946e422efb99731ac1d. Purchase persistence and the A506
response already existed; successful purchases previously published A006
snapshots without an A00A PROP/ADD notification for the live avatar cache.

Added a post-commit property-add publication before the full A006 snapshot and
PlayerInfo refresh. Reuses AF's 70-byte property encoder with the authenticated
session UIN, sends only new transaction rows (including bundle children), and
chunks additions into at most five rows. Rejected/rolled-back purchases do not
reach this publication. Existing wallet-only A00A calls retain their 36-byte
body. Purchasing does not auto-select a backpack or move weapons.

Reference: Ni-Zhan-Server-Emulator/nzqq/services/zone/inventory_refresh.py,
build_grant_notifications. AF uses its existing 34-byte fixed fields before
Count, rather than the x64 reference's 38. ADD=1 plus PropInfo is adapted from
the reference; PH live handling of this array remains unverified (issue #57).
Five-row chunks are conservative, not a newly recovered PH A00A array limit.
No native offsets, executable patches, or x64 header bytes were transplanted.

Validation: Python AST/syntax and isolated execution of the actual encoders and
sender passed: framing, count/ADD/property rows, 5/5/2 chunk boundaries,
per-account UIN, immutable bag ownership, empty additions, oversized/invalid-flag
rejection, and unchanged wallet packet length. This does not prove stock-client
UI behavior. No broad suite or Windows game run was performed.

Next live check: restart this branch's server and reconnect. Select a bag with
weapons, purchase No.3/4/5 Backpack in Mall, and open Storage without relogging.
Confirm the new bag appears/unlocks immediately, the current bag stays selected,
and its weapons remain intact. Select the new bag, then relog to check persistence.
Capture server logs including `post-buy ADD`, A506 and A006 plus a screenshot if
it remains locked. Do not promote to main until the PH live callback is confirmed.


## Permanent purchase duration display (2026-10-21)

User confirmed PR #74 live backpack unlock works and merged it. Follow-up:
permanent purchases show "1 hour". The shared PH encoder copied duration into
both Validity and AvailHour, including -1/0 unlimited sentinels. The Ni Zhan
reference in nzqq/protocol/modern_zone.py identifies Validity as an active flag
and documents a GetAvailTimeStr permanent threshold of 876000 remaining hours.

The PH shared encoder now emits active=1/0 based on finite expiry and projects
non-positive unlimited sentinels to 1752000 hours plus elapsed acquisition age.
Positive rental durations remain unchanged. Prefer saved avail_hours over the
legacy validity duration. No SQLite values/acquisition times change. Login A006,
purchase A00A and inventory replay use this encoder, including existing bags.

Focused encoder verification covers -1/0 sentinels, timed and expired rentals,
old acquisition times, 70-byte layout, and immutable inputs. No broad suite run.
PH visual behavior still needs confirmation: the threshold is adapted from the
x64 reference, not independently recovered from PH bytecode.

Next: restart/reconnect and inspect the existing permanent bag (no re-purchase
needed). Confirm Permanent instead of 1 hour, buy another permanent item, and
confirm finite rentals retain their duration and immediate unlock still works.


### PH screenshot correction (2026-10-21)

Screenshots show 23290Day on snake weapons and 1Hour on QBS09/Jungle Bolo.
The generic positive-hour conversion was incorrect: Ni Zhan applies that
workaround only to role items. Removed it from the shared PH encoder. Retain
the Validity active flag correction and native -1/0 AvailHour sentinels.
Do not label this visually verified. Finite/legacy rows are not converted to
permanent based on appearance alone. Next: restart/reconnect and inspect an
actual permanent Mall purchase; distinguish these from starter/legacy rows.


### Client Storage dump and PH sentinel correction (2026-10-21)

Analyzed the 1.1 GiB full client dump at
/home/nzbuild/tgameafdevdump/TGame_CLIENT_STORAGE.DMP read-only. Native cached
PlayerPropInfo rows preserve AvailabilityHour=0 for snake items (100479/100480),
-1 for purchased bags, and 87600 with zero acquisition date for legacy starters
QBS09/Jungle Bolo. The symptom is not absence of an inventory refresh.

Recovered PH proto_c2zn metadata contains the exact AvailbilityHour description:
item validity duration, -1 means unlimited. Validity's separate description is
0=invalid, 1=valid after confirmation. Thus retain the active flag fix, but do
not conflate the catalog/backend unlimited sentinel 0 with the PH wire sentinel.

Read-only native/script evidence: client GetAvailTimeStr (527 bytes) compares
hours exactly to -1 for UnitName_Forever. The inspected time-consumed script path
calls OnComputeSpaceTime, native wrapper 0x013AB0B0 -> 0x0152CEF0, whose date
validation/expiry paths return a minimum of one hour. This explains why an
invalid/expired due date is displayed as 1Hour rather than establishing that
ownership really expires in one hour. Do not apply the x64 large-hour workaround.

Implementation: normalize all server unlimited durations <=0 to wire -1 in the
shared PropInfo encoder and A506 buy-result duration. For exact starter template
GID-low/item pairs ONLY, zero acquisition date plus the synthetic 87600-hour
default is projected to permanent. Positive dated rentals, different GIDs/items,
and other positive durations remain unchanged. Saved SQLite rows are untouched.
Both A006 and A00A reuse the shared encoder; no repurchase needed.

Focused checks passed for -1/0, exact cross-account starter matching, finite,
dated and nonstarter preservation, immutable input and 70-byte packet layout.
No broad suite, native patch, or Windows gameplay run. Visual confirmation is
still required; packet/cache/script evidence is not itself a live UI pass.
Next: update fix/permanent-purchase-duration, restart the server and fully exit
and relaunch TGame.exe to clear its UI cache; inspect existing snake weapons,
QBS09/Jungle Bolo, bags and one finite rental. PR #76 carries this follow-up.


### Failed live check: PH Storage ignores unlimited duration in timer branch (2026-10-21)

New supplied 14:59 log/screenshot confirms the current encoder is active:
QBS09, Jungle Bolo, bags and snake weapons are published with Validity=1 and
AvailbilityHour=-1. The screenshot still shows 1Hour. Therefore canonicalizing
the sentinel was necessary but NOT sufficient, and PR #76 is not a verified UI fix.
Do not repeat that live test or change rental durations again without new evidence.

Full existing TGame_CLIENT_STORAGE.DMP analysis identifies the actual Storage paths:
- TGUI_ItemList.UpdateItemDataInfo: 8988 script bytes at 0x21BEA000.
- TGUI_BagContent.UpdateBagContent: 4803 bytes at 0x22DB8C00.
- GfxMovie_BagList.UpdateBagContentShowUI: 4166 bytes at 0x23036400.
All inspect FItemData.ConsumeType (reflected property 0x22204BA0, field offset 44)
and choose OnComputeSpaceTime for ConsumeType=1, without an owned
PlayerPropInfo.AvailabilityHour unlimited guard at that branch.
The native wrapper 0x013AB0B0 calls 0x0152CEF0; invalid/expired date paths return
one hour. GetAvailTimeStr has a separate exact -1 -> UnitName_Forever path, but
the timed branch supplies the computed positive value instead.

Required next implementation: add a PER-OWNED-PROP unlimited guard in the actual
item-list and both bag display paths; preserve catalog consumption mode and
finite rentals. Do not globally change item ConsumeType or patch all 1Hour text.
Need exact PH client UTGame.u to identify disk exports and safely build/verify a
reversible package patch. The file found at workspace/private-game-packages/
original/UTGame.u is a 103963014-byte wrapped package from separate work, not an
established PH source. Do not patch or overwrite it. Requested upload target:
/home/nzbuild/tgameafdevdump/UTGame_PH_STORAGE.u.
No additional server encoding mutation, binary modification, migration or broad
test suite after this failed check. Earlier claims of a complete fix are superseded
by this measured UI-path finding. Exact package identity is the remaining blocker.


### Uploaded package verified; correct UI package identified (2026-10-21)

Uploaded /home/nzbuild/tgameafdevdump/UTGame_PH_STORAGE.u is 33822978 bytes,
SHA256 fee83faf8bcff8df1e9d870d0fdacd407d160e657a82275ac41dc5b267cb0ef3.
Decoded its Tencent AES header and 78 LZO chunks in temporary files only. It is
PH UE3 758/licensee 2 (engine 7026), expanded extent 81260104, 39532 names,
3720 imports, 103173 exports and 728 classes. Original input remains unchanged.
The validated export/name tables do NOT contain TGUI_ItemList,
UpdateItemDataInfo or the requested bag-display functions.

Corrected the earlier package assumption using the full client object chain:
UpdateItemDataInfo -> TGUI_ItemList (0x21A3CC00) -> TGameGfxUI (0x07F43900).
The requested persistent UI fix belongs to TGameGfxUI.u, not UTGame.u.
The previous request for UTGame.u was premature and does not establish a blocker
inside the uploaded package. Do not append invented exports or patch an unrelated
function in UTGame.u.

No TGameGfxUI package was found in the bounded tgameafdevdump/private-game-packages
search. The connected desktop device is offline, so direct local retrieval is
unavailable. Next required input is the installed PH TGameGfxUI.u uploaded as
/home/nzbuild/tgameafdevdump/TGameGfxUI_PH_STORAGE.u. Then decode and verify its
export payloads against the recovered client functions before building the
per-owned-item unlimited guard and reversible installer. No new code/package
patch, data mutation or live display success claimed in this milestone.


### PH UI package guard built; live validation pending (2026-10-21)

Verified the uploaded TGameGfxUI_PH_STORAGE.u: 3,885,948 bytes, SHA256
b418d11744774155c3961668615921038b92e6e6700245285ced4b5b22fcbc5b.
It is the PH 758/2, engine 7026 UI package and contains all three recovered
inventory functions. Original uploaded assets remain untouched.

Built a per-owned-row guard in GfxMovie_BagList.UpdateBagContentShowUI,
TGUI_BagContent.UpdateBagContent, and TGUI_ItemList.UpdateItemDataInfo.
Within the existing ConsumeType=1 branch, initialize the original hours local
to -1 and call OnComputeSpaceTime only when the owned PlayerPropInfo's
AvailabilityHour is not -1. Existing GetAvailTimeStr/localization and item
presentation receive -1 for permanent rows; finite rental calculation is
unchanged. Catalog consumption modes and server/SQLite data are not edited.

Bytecode was parsed against UE3 ScriptSerialization.h. Each insertion adds
39 serialized bytes / 55 VM bytes; object references expand to 8 VM bytes
even in this x86 client. Relocated every absolute branch destination; verified
no relative skip/context span crosses the insertion. Existing token types and
object/property references are preserved at their relocated positions. New
function payloads are appended and only their three export size/offset entries
change. The original Tencent AES/LZO format and package identity are retained;
only compressed chunks 0 and 12 need replacement.

Derived output: 3,907,378 bytes, SHA256
a92d4abcbcce8d783d531b3ff2c33f9bbcd139c891f30362e314d267c375abf9.
Fresh AES decode, all LZO blocks and package-table validation produce a logical
package byte-for-byte identical to the intended patched image. All script
lengths and absolute destination boundaries pass. Focused control-flow checks
cover owned hours -1, 0, 1, 24, 168 and 87600 in all three functions.
These static checks do not establish Windows loader acceptance or live display.

Private PH-Permanent-UI-Fix.zip contains a Python 3.12 standard-library installer
and exact-input binary delta; no game package or delta is committed to GitHub.
The source installer is tools/research/apply_ph_permanent_ui.py and expects
the privately supplied patch.b85 beside it. It verifies original/output hashes,
refuses unrelated versions, atomically replaces the installed file, preserves
a verified backup, and supports --restore. Isolated install, repeat install,
restore, repeat restore and wrong-version rejection passed against temporary
copies of the uploaded source. No additional dependencies or broad suite.

Next: fully close TGame.exe, extract the private ZIP, run INSTALL.cmd and select
the INSTALLED TGameGfxUI.u. Retain PR #76 server normalization to wire -1.
Relaunch and inspect existing permanent weapons/bags, a finite rental, then a
new permanent purchase. Confirm no 1Hour/23290Day and purchase live refresh still
works. Restore via --restore if package loading fails. PR #76 remains unverified
as a complete user-visible fix until this Windows check passes.


### UI patch withdrawn; compare real permanent AP ownership (2026-10-21)

User correctly requested tracing a working permanent AP purchase before changing
the client. The previous PH-Permanent-UI-Fix.zip is withdrawn from the proposed
solution: do not install it. If installed, restore its verified original backup.
Removed tools/research/apply_ph_permanent_ui.py from this branch. The historical
package research above remains evidence, not a required client modification.

Server trace: AP (internally TP) and GP both enter _v140_plan_purchase, obtain
the price-index duration from V140_SHOP_AVAIL_HOURS, allocate through
_v140_build_commodity_props / _v140_make_prop, and publish the same A506 and
shared A00A/A006 property encoders. Currency selects wallet/payment validation;
there is no separate permanent-AP encoder to copy. Both publish <=0 as -1 on
this branch. No new duration, date, currency or inventory mutation was made.

Read-only PH dump comparison now resolves the actual item library, rather than
assuming cached PlayerPropInfo.ConsumeType alone controls presentation:
GetFPSItemByItemID exec 0x013DF0B0 calls 0x015B2280. The getter binary-searches
ItemDatas by nItemID at row+20, stride156, and returns the corresponding catalog
record. Class pointer at 0x020D6CA8 -> 0x09088400; class default object at
class+0x170 -> 0x07F34320; ItemDatas at default+0x3C -> 0x23270000 with 563 rows.
Reflected FItemData.ConsumeType is row+44. This is the field used by the actual
Storage function after GetFPSItemByItemID(owned ResourceIdIndex).

Measured catalog examples:
- No.3/4/5 Backpack items 100035/100036/100037: ConsumeType=0.
- Phantom 100458, Jasmine 100470: ConsumeType=0; owned hours=-1.
- Snake weapons 100479..100484, QBS09 100497, Jungle Bolo 100058:
  ConsumeType=1 (the date-computation display path).
- Permanent AP Super Compound Bow item100627 (commodity200620, AP16900,
  catalog offer -1) also has ConsumeType=1. Existing owned GID-low167 has
  hours=-1 and zero DueDataTime in the supplied dump. Other unlimited AP
  candidates 100587,100410,100629 also have ConsumeType=1.

Thus do NOT assert all permanent AP purchases are non-timed, or that currency
causes this UI behavior. The user did not remember the exact working AP item.
A working AP label has not yet been correlated with one exact item ID in this
dump. The compound bow is a useful existing-item falsifier, not a verified
working example. Inspect it in the unmodified client before selecting a fix.

Searched all563 ItemDatas for records sharing each failing snake/QBS09/Jungle
Bolo ResID: each has exactly one catalog record, all timed. No safe permanent
variant mapping was found; do not substitute an unrelated weapon ID or globally
change consumption mode (which would affect rentals).

Reviewed original screenshot image(20261021-110001).png: shows 1Hour on snake
weapon entries and two equipped weapon slots. It does not prove that the
backpack entitlement's own label is 1Hour. Keep that distinction in further
diagnosis.

Next necessary evidence: with stock TGameGfxUI.u, inspect existing Super Compound
Bow (no purchase required) and capture its duration label. If another AP weapon
shows Permanent, identify that exact weapon/row for comparison. Then compare
its consumed catalog branch and ownership wire fields with a failing snake row.
Until then the server-only mechanism is unresolved; no UI patch, far-future
date, overflow trick, generic huge-hour workaround or another speculative
server change is proposed. PR #76 remains draft and is not a completed fix.
No broad suite run; this milestone is source/native/cache comparison only.


### Super Compound Bow reproduction confirmed (2026-10-21, Dubai)

Inspected both newly supplied screenshots directly. image(20261021-115457).png
shows Mall Super Compound Bow at AP16900 (Permanent), marked Purchased.
image(20261021-115508).png shows the same named bow equipped in Bag1 with
1Hour in Storage, and 1Hour on the equipped weapon slot. This supersedes the
previous request for a working AP comparison: this candidate is confirmed
FAILING, not working. Do not ask the user to repeat this check or repurchase.

The existing dump's bow catalog entry item100627, commodity200620, has
ConsumeType=1, owned hours=-1 and zero DueDataTime. Purchase planning obtains
-1 from the selected permanent offer, _v140_make_prop keeps expires_at=0,
and the shared property encoder emits -1. Mall reads the offer duration;
Storage reads the owned item and uses the catalog's timed display branch.
The exact -1 -> UnitName_Forever branch in GetAvailTimeStr was decoded again
from the original UTGame.u; it exists, but the timed Storage path calls
OnComputeSpaceTime first and passes its positive result instead. Thus the
observed Mall label is not evidence that permanent AP inventory display works.

Additional native investigation is read-only: inspected cached-struct query/
replacement wrappers and related constructors/copy helpers, collected original
client code by respecting minidump memory ranges, and examined the loaded
ProtocalHandler.dll. No additional server permanent flag or callback selecting
a different FItemData consumption branch has been identified. These scans are
NOT a completed trace of every packet-to-cache writer. Do not describe them
as proof that every server-only approach is mathematically impossible.

Bounded diagnosis: canonical server ownership alone is insufficient for this
stock timed display branch. The direct repair supported by current evidence
is a per-owned AvailabilityHour=-1 guard before date computation in the three
Storage/bag display functions, with rentals retaining the original computation.
This changes client duration logic, not UI layout or game ownership. The earlier
private candidate and its static validation exist, but remain withdrawn pending
agreement on client changes; Windows loading/display has not been verified.
Respect the user's requested server-side direction: no client patch is applied,
no new server duration/date guess, catalog mutation or SQLite migration made.

No further screenshot, package upload or purchase is needed to establish this
reproduction. Remaining decision: allow the scoped client duration-logic repair,
or retain server-only scope with that mechanism still unresolved. Keep PR76
draft. STATUS and PR should not promise a server-only fix or a live-verified
client patch.


### Ni Zhan historical fix audited directly (2026-10-21)

At user's request, searched Ni-Zhan-Server-Emulator commit history for permanent,
duration, timer, 1Hours and ConsumeType and inspected the actual patches:

- 23097554e6d16e2869344ef8936a105aaf47b1d9 separates Validity=1 from
  AvailbilityHour=-1. PH branch already implements this distinction.
- eedd60ae42830375ae383c480f7eb267da04cb6d is the user-confirmed permanent
  CHARACTER fix: character_wire_hours applies only when validity_hours=-1
  AND kind='role'. It sends 2*876000 plus acquisition-age hours and applies
  consistently to A006 and A506. All non-role items retain their durations.
  Its threshold belongs to the x64 character formatter. Applying it broadly
  to PH weapons was the previous failed 23290Day workaround; do not repeat.
- c0ad23bdcf1202be1e98a7d81513b30456170015 does NOT fix timed permanent weapon
  labels. It adds client ConsumeType metadata/filtering to the grant UI.
  The template explicitly warns Consume_Time may display Hours/Days even for
  -1 permanent ownership and recommends a verified Consume_None variant for
  no timer. It preserves exact item IDs, grant semantics and client files.
  PH's failing snake/bow entries are Consume_Time; no same-resource permanent
  snake/QBS09/Jungle Bolo variant was found in the inspected563 catalog rows.
- 76848cb120bbf3d8d8bb50206ddeaf258471ea6e tried zero acquisition timestamps
  for permanent characters. 4cb423db2847097bb1b530b847c8670d41c83b9c reverted
  it after live reports of newly broken 1Hours labels. Do not revive it.
- 38d0e85084535913c640a143564e2d59206ad3d0 edits finite rental expiry from now
  while explicitly preserving ConsumeType; it is not a permanent display fix.

Conclusion limited to the inspected history: Ni Zhan tackled this family of
problems, but the confirmed character fix and timed-weapon grant guidance are
different mechanisms. No general timed-permanent-weapon server fix was found
in these commits. Source links are reproducible GitHub commit URLs under
armangido/Ni-Zhan-Server-Emulator/commit/<SHA>.

No production code, client package or data mutation made in this comparison.
No tests run. The existing PH per-owned client guard remains an unverified
candidate; server-only display repair remains unresolved. Do not ask again for
the already-provided bow comparison or claim the Ni Zhan character fix solves
this PH weapon case.


### No-UI-package route: bow configuration alias candidate (2026-10-21)

User explicitly rejected TGameGfxUI.u changes. Closed PR77; do not offer or
install either prior UI ZIP. No .u/native/process modification is allowed by
this continuation. Server-only display encoding remains unestablished.

Found and decoded the existing uploaded DefaultItemLibrary.ini (SHA256
0328404749adf6273ab28e82fe25c53a465276383b4773a2a2e4c2a39892a45f).
It contains563 RawItemDatas; matching PH runtime property has CPF_Config and
ConfigName ItemLibrary. Prepared a separate BOW-ONLY config candidate on
fix/permanent-bow-config-alias. This changes client item configuration, not
UI/script packages, and must not be described as strictly server-only.

Original563 rows are byte-preserved. Appended190627 clones100627, changing only
nItemID and ConsumeType to0. Resources, icon and stats are preserved. Optional
server/permanent_item_aliases.json projects only unlimited bow inventory/A506
to190627; rentals and SQLite keep100627. Manifest absence preserves baseline.
No active manifest or game config is committed. Reproducible builder, installer
source and docs/BOW_PERMANENT_CONFIG_CANDIDATE.md are committed on the candidate.

Earlier converted-row+24 resource comparison actually compared icon IDs.
Rechecked true ResID1/ResID2 in the decoded config; failing weapon resources
still have no existing alternative entry. See candidate docs for correction.

Private PH-Permanent-Bow-Config-Candidate.zip includes the config, optional map,
and standard-library install/restore launchers. Input/output hashes enforced;
backup and temporary-copy restore checked. Focused projection/A506/rental and
config roundtrip checks passed, no broad suite. Nothing installed on Windows.

Next live gate: update the candidate server branch, close client/stop server,
run INSTALL.cmd and select installed DefaultItemLibrary.ini and candidate
server script; restart both. Inspect EXISTING bow, icon/stats/equip and one
rental. No repurchase. Expect normal non-timed presentation, not necessarily
a literal Permanent string. Mall ownership association, client config loading,
and gameplay alias acceptance are unresolved. Do not expand beyond bow or
promote until checked; RESTORE.cmd restores config/removes matching map.
