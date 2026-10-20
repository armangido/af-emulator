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


### Trampoline capture and ServerMove-v5 candidate (2026-10-21)

Received and analyzed the PH movement capture: 2,976 samples across 61.687 seconds, one TGBioPlayerController (vtable 0x01E42FE0), and zero reported read failures. The screenshot shows a trampoline on a water/pool deck with a Queen pawn in Mutation. Server velocity reaches 1,400 units/s. Several launches show positive upward velocity while position drops toward the pad. Example: at t=4.125 s Z=59.3, Vz=1307.8; at t=4.171 s Z=13.2, Vz=1252.4. Sampling demonstrates a server-state inconsistency with simple free ascent, not by itself an exact function trace. The 30.89 s large horizontal relocation is not classified as a trampoline failure; respawn/teleport context is absent.

Confirmed ABI defect: reflected Engine.PlayerController.ServerMoveHandleClientError parameters are TimeStamp, FVector Accel, FVector ClientLoc, UBOOL MoveAutonomousDone, FLOAT ClientDeltTime (optional), FLOAT MovingScale (optional). The v4 wrapper incorrectly forwarded ServerMove's MoveFlags, ClientRoll and packed View into the final three slots and used unscaled network acceleration. V5 passes decoded acceleration, an explicit completion flag, simulated delta, and the optional scale default 0.0.

Additional native behavior: generic PH correction can take a client-position-adoption path. A bounded x86 emulation of the original routine with an ordinary 50 ms update interval and a rising pawn reproduced position changing from Z=60 to the client-reported Z=13 while Vz remained 1300. V5 adds an anchored trampoline at 0x008F27E3: preserve native forced adjustments; after completed simulation, use the existing native squared-error threshold 3.0 to select either good-move ACK or the existing authoritative correction builder. That builder preserves native base-relative positions, physics, velocity, rotation, timestamps and output state. No-simulation behavior retains the original path. Speed checks and launch scripts are not bypassed.

Delivery: tools/patches/tgame_servermove_v5.py is an explicit opt-in candidate. It accepts a verified stock or v4 PH image, adds .afm5, patches the shared entry and correction branch, and saves an exact .servermove-v5.bak. Input/build/native-branch validation and complete output readback are mandatory. The v4 setup tool delegates verification of an installed .afm5 to its sibling v5 verifier and leaves it installed. V4 remains the default patch for unmodified installations; v5 is not promoted as live-verified.

Offline acceptance passed: native overwrite reproduction; candidate preserving Z/Vz and queuing authoritative Z/Vz; small-error ACK; skipped-simulation fallback; ClientLoc sentinel; actual machine-code correction call arguments for completion flags 0 and 1; three relocation addresses; loader's 32-byte entry signature; exact backup; idempotent patching; and v4 launcher's preservation of v5. Verification used the existing user-supplied PH file only in a temporary copy with a synthetic x86 CPU/memory fixture. No Windows game was run. No game binaries or captures are committed.

To try: update to this review branch, leave the room and ensure TGame_AFDEV.exe has stopped, then run:
py -3.12 tools/patches/tgame_servermove_v5.py "D:\\AssaultFirePH\\Binaries\\Win32\\TGame_AFDEV.exe" --apply
Recreate the Bio room and test the trampoline. Restore by copying the exact .servermove-v5.bak over the patched executable while AFDEV is stopped. Existing normal TGame.exe is not changed.

Remaining: Windows trampoline reproduction is pending. Automatic-mech purchase heading and old-rotation bookkeeping remain unverified and have not been altered by this candidate. Do not claim those bugs fixed.


### Second Bio capture: patch identity unresolved (2026-10-21)

The second capture contains 1,375 samples over 28.484 seconds with zero reported read failures. All samples use TGBioPlayerController vtable 0x01E42FE0 and pawn vtable 0x01E42080. There is no recorded pawn-type transition to diagnose transformation behavior directly. Server Vz again reaches 1400. A simple detector (falling before/after, Vz >500 before/after, Z drop >15 units) finds 76 position-drop samples during ascent; the earlier capture has 107 over its longer interval. These counts are not normalized measures of improvement.

Both capture headers report shared entry bytes e92b572101 -> 0x025BE000. Upgrading the earlier supplied .afm4 image with v5 produces e92b672101 -> 0x025BF000, but a stock-derived layout could place v5 at the earlier address. Therefore the entry jump alone neither proves v5 is active nor proves it is absent. The existing sampler lacks live body/correction-branch identity, executable path, and section names. Do not describe this log as a verified v5 failure or change mutant handling on that assumption.

Updated af_movement_probe.py: --inspect-only prints the actual live executable path, section names, shared target, correction branch and known v4/v5 signature classification, then exits without a gameplay capture. --require-v5 refuses a new capture unless live v5 candidate signatures match. Capture start records now include this identity. Signature classification is explicitly partial, not full executable validation.

Bounded checks passed for syntax and v4/v5/incomplete-installation classification against the original supplied PH file and a temporary v5-patched copy. No new game execution. Next: inspect the running process once (no trampoline attempt needed); resolve active patch/path, then characterize the user's reported mutant behavior (e.g. position snapping, sliding, speed or jump anomaly) before further behavioral edits.


### Experimental movement correction policy (2026-10-20)

The latest capture confirms v5 was active and lacks the earlier sampled server position drops, but mutant airborne rubber-banding is still reported. This is not a verified gameplay fix. The v5 patcher now supports `--native-correction` to retain the corrected ServerMove argument ABI while restoring the original eight-byte correction branch; `--server-correction` restores the experimental strict policy. Both modes validate the entire v5 body and native anchors, preserve exact policy backups, and are recognized by the read-only probe. `--apply` preserves an already installed policy. Offline x86 checks and policy round-trip checks pass; live mutant and trampoline behavior remain unverified. Mech purchase heading remains unresolved.


### Experimental launch-scoped correction candidate (2026-10-20)

The native-policy capture af_movement_20261021_003643_4112 has 479 samples over 9.906 seconds and 18 downward Z steps greater than 15 units while both adjacent upward velocities exceed 500 in PHYS_Falling. Header confirms v5 ABI with the original correction branch. Reverting correction wholesale reintroduces the trampoline failure. Strict v5 removes those sampled drops but mutant airborne rubber-banding remains reported; neither policy is a verified complete fix.

Added explicit `--launch-correction` in tools/patches/tgame_servermove_v5.py. It preserves the v5 ABI body, adds an RX .afl6 guard and separate 1 KiB RW .afld6 state table, and redirects only the correction decision. Ordinary movement uses native correction. A flight is protected after PHYS_Falling upward velocity exceeds the current pawn's positive finite JumpZ without the native pressed-jump bit; protection continues until a non-falling correction update or pawn change. Native forced corrections, rate limits, small-error ACKs, and no-simulation fallback remain. The table holds 64 controller/pawn records; saturation falls back to native. No collision, gravity, speed or jump-strength values are modified. Both previous policy switches remain available, and repeated installs reuse sections.

Evidence: PH dump reflection resolves Engine.Pawn.JumpZ to +0x2A8; disassembly of native MoveAutonomous maps input bit 0x20 to controller +0x384 bit 0x02. Assembly source is tools/research/servermove_launch_guard_x86.S; runtime installation needs only Python. Probe recognizes v5-launch-scoped-signatures and records JumpZ and pressed_jump.

Bounded offline x86 checks pass for native ordinary-jump fallback, jump-input exclusion, boost activation, protected ascent/descent, landing/pawn reset, small-error ACK, skipped simulation, stack cleanup, policy toggles, full-body corruption rejection and v4 launcher compatibility. These synthetic cases do not establish live mutant gameplay correctness. Detection is a heuristic: a special ability exceeding JumpZ without jump input may also activate protection, and a launch not exceeding JumpZ may be missed. No live fix claimed; next step is a mutant/trampoline capture with this explicit candidate. Mech purchase heading remains unresolved.


### Launch policy installer header-space repair (2026-10-20)

The user image rejected the two-section launch layout because no two free PE headers remain. The rejection occurred before any write. New --launch-correction installs now place the unchanged launch guard in verified zero .afm5 raw padding and extend that final virtual section with a zero-filled 1 KiB flight table. No extra headers, file growth or section relocation is needed. The combined .afm5 section becomes RWX to permit table writes; earlier split RX/RW layouts remain validated and supported. Exact v5 body/guard checks, empty-padding checks, final-section checks, backups and reversible policy switches remain enforced.

Verified against a synthetic header-full image: section count and file length unchanged, launch policy installs and the live signature probe identifies it; v4 loader validation succeeds and modified guard bytes are rejected. Existing bounded x86 movement cases pass with the compact layout. This repairs installation only; live mutant/trampoline behavior remains unverified.


### Launch guard revision 2: immediate re-jump reset (2026-10-20)

Capture af_movement_20261021_004740_3796 confirms compact launch policy with 1,103 samples over 22.844 seconds and no read errors. Zero adjacent falling samples have a Z drop greater than 15 with both upward velocities above 500. JumpZ changes from 470 to 564; jump-input samples include upward Vz about 545 after earlier boost flights. Absence of the earlier server-drop signature does not prove client rubber-banding is fixed.

Found and reproduced a reset defect in launch guard revision 1: landing and immediately jumping within simulation can leave PHYS_Falling at correction time, so the guard never observes a grounded state and retains the previous boost latch. Revision 2 records the previous correction's Vz in the existing table's unused fourth word. A pressed-jump pulse with positive rising Vz at or below JumpZ clears protection and takes native correction. Pressing jump while Vz decreases does not clear it. The table tracks velocity on each falling correction; this is still heuristic, not event-level proof of landing or a native pad hook.

The revised guard fits existing .afm5 padding (230 bytes), needs no new headers or file growth, and retains the same 1 KiB table. Full validation recognizes both previous and current guard encodings, --launch-correction upgrades revision 1 in place, and output/probe reports launch_guard_version 2. Exact backups and native/server policy reversal remain available.

Bounded native x86 reproduction: revision 1 stays protected across descent to an immediate ordinary jump without a walking correction; revision 2 resets and subsequent ordinary moves use native correction. Mid-flight decreasing-velocity jump input remains protected; exact revision-1-to-2 file upgrade and probe version recognition pass. Live cause/remaining gameplay symptoms remain unverified. Next: capture the reported failure using revision 2 and identify whether it is trampoline launch, ordinary mutant jumping, or both. Mech heading remains unresolved.


### Small airborne stepping: observation update (2026-10-20)

Capture af_movement_20261021_005238_8400 confirms launch guard revision 2: 1,229 samples over 25.453 seconds, no read errors, and zero earlier adjacent falling/upward-velocity Z drops greater than 15 units. The user still reports small robotic airborne movement. ServerMove world-time updates advance by about 50 ms in 507 intervals; this is observed movement-update cadence, not proof of packet send cadence or the cause of client jitter. A descent-to-pad-launch transition at t=11.688 is not the earlier upward-flight reset signature.

Extended read-only probe with native pending-adjustment timestamp, physics, position, velocity, base, rotation, good-move ACK, last correction world time, and the current controller/pawn launch-protection record plus previous Vz. Layouts follow the native correction builder disassembly. Pending position may be base-relative when base is non-null. Sampling is not atomic and queued adjustment contents do not prove RPC transmission. State-table read errors are reported without suppressing the pawn sample.

Validation: Python syntax compilation; native offsets cross-checked against correction builder and emitted guard's table-address relocation. No new movement patch or gameplay fix claimed. Next evidence: one short capture with the updated probe during the small airborne stepping, to correlate launch protection and queued adjustments before changing tolerance or timing. Original v2 executable can remain installed.


### Launch guard revision 3: vertical-only error decision (2026-10-20)

Capture af_movement_20261021_005636_7716 confirms revision 2, 1,372 samples over 28.406 s, no read errors. The correction-world-time field changes 102 times, 85 during active launch protection. Pending adjustment fields often persist after timestamp is cleared; false ACK or a stale payload alone must not be counted as a newly sent correction. These observations support investigating repeated corrections but do not measure client-side correction application or isolate horizontal versus vertical error.

Revision 2 used total XYZ error to force adjustment during a protected boost. Revision 3 instead compares squared vertical error (native correction local ESP+0x1C) with the same native float 3.0 tolerance. If vertical error is small, use the original native path for horizontal discrepancy handling; if vertical error is large, retain the original native adjustment builder. Native forced corrections remain first priority. This removes the guard's horizontal-only intervention without weakening the large vertical-rollback check or changing speeds, gravity, tick rate or tolerance. It is a scoped candidate based on native code behavior, not a proven cause of the reported live microstutter.

The 236-byte guard still fits existing .afm5 raw padding. Full validation recognizes guard revisions 1/2/3; --launch-correction upgrades either previous revision in place and reports launch_guard_version 3. Probe recognizes revision 3 and continues recording its previous-Vz table field. Corrected the probe's +0x448 adjustment field label from rotation to floor (FVector); PH reflection confirms Pawn.Floor at +0x2D4, which the native builder copies there. Earlier logged integer rotation values at that offset must not be interpreted as orientation.

Bounded offline x86 comparison: revision 2 forces a correction for a 10-unit horizontal/1-unit vertical discrepancy; revision 3 follows native adoption/ACK. A large vertical discrepancy still queues the server position and native forced correction still wins. Exact revision-2 upgrade, revision-1 upgrade, immediate re-jump reset, boost ascent/descent, native stack cleanup and existing policy checks pass. No tests or game files added to the repo. Live smoothness remains unverified; use revised probe if another capture is needed. Mech heading remains unresolved.


### Horizontal pause during pad launch (2026-10-20)

Capture af_movement_20261021_010213_6588 confirms launch guard revision 3, 465 samples over 9.64 s, no read errors. Horizontal velocity drops from about 182 to 0 at t=1.859 while Vz reaches 1372, then stays zero until t=2.203. Another drop from about 384 to 0 at t=5.703 with Vz=1345 persists until t=6.172. Both coincide with pad boost transitions. These are measured server velocity pauses, not solely the earlier position-reset signature. Later horizontal velocity changes while some pending adjustment values remain stale; stale payloads do not prove new RPC transmission.

Read PH UDKJumpPad.PostTouch script references from the existing dump: it writes Actor.Velocity (+0x140) from JumpVelocity (+0x2AC), writes Pawn.AirControl (+0x2B4) from JumpAirControl (+0x2C4), and references Actor.Acceleration (+0x14C) in the following reset. The affected map's exact executing class is still unverified. The capture lacks input acceleration and AirControl, so the source of the post-launch pause remains unresolved.

Extended the read-only probe with pawn acceleration, AirControl, AirSpeed, GroundSpeed and CustomTimeDilation using verified PH offsets. Python syntax compilation passes; no new game patch or behavior fix claimed. Next: a short sample while holding a movement key continuously before touching the pad and through launch, to determine whether input acceleration is present during the freeze and whether AirControl changes. Keep revision 3 executable for the controlled observation. Mech heading remains unresolved.

### Frozen horizontal air velocity analysis (2026-10-21)

Capture af_movement_20261021_010615_10524 (723 samples, ~15 s, no read errors, revision 3 guard). With launch_protection false and physics 2, horizontal velocity stays constant (t=1.125-1.485, [252.26, 36.85]) or zero (t=12.53-13.64 after respawn, new pawn) while acceleration is nonzero and air_control is 1.0 throughout. Server move timestamps advance normally. last_correction_world_time is constant during the first window, so no correction was issued there; with launch_protection false the guard takes the native path. Horizontal velocity responds again after pad launches. Cause unresolved; this is sampling, not causal attribution.

Added read-only `--raw-pawn` to the probe: logs raw pawn bytes 0x000-0x600 whenever non-volatile bytes change, to diff frozen versus responsive states offline. Next: capture with the launch policy disabled (or original executable) to separate patch from native/script behavior.

### Air-control stall: key-state correlation added (2026-10-21)

The latest affected capture (af_movement_20261021_010615_10524) includes PHYS_Falling with nonzero pawn Acceleration and AirControl=1.0 while horizontal velocity is unchanged, even when launch_protection is false and no new native correction is observed. This excludes the launch guard as the sole explanation, but does **not** prove that newly pressed A/D inputs reached MoveAutonomous: the pawn's Acceleration may be left over from an earlier accepted move. ServerMove can skip simulation on non-positive elapsed time, a failed CheckSpeedHack gate, or paused WorldInfo. Root-motion/animation-specific physics is another unverified possibility. Do not alter horizontal velocity, AirControl or speed-check policy without causal evidence.

Added explicit `--capture-movement-keys` opt-in to the read-only Windows movement probe. It samples only A, D, W, S and Space down/up states while a real `TGame.exe` client owns the foreground window, and records the client PID alongside existing server position, Acceleration, Velocity, physics and ServerMove timestamps. Nothing is injected, intercepted or patched, and non-movement keys/text are not recorded. Captures without this flag retain their previous behavior. Foreground access and Windows key-state APIs are observational only; missing key-state observations do not prove that the game missed input.

Focused reproduction command on the same interactive Windows session as the game: `py -3.12 tools/research/af_movement_probe.py --seconds 20 --interval-ms 20 --require-v5 --capture-movement-keys`. Alternate holding A then D for at least 0.5 seconds each while falling after the pad, with the game window focused. If freezes show corresponding key-state changes but server Acceleration stays unchanged, investigate movement-RPC/MoveAutonomous execution and CheckSpeedHack timing next. If acceleration changes but XY Velocity does not, inspect pawn root-motion/physics flags using the existing `--raw-pawn` option. Do not claim gameplay fixed until a successful live reproduction; no modified TGame executable is shipped in this milestone.

### Trampoline lateral snapback: v4 protected-flight guard candidate (2026-10-21)

Input: `af_movement_20261021_014026_7380.jsonl` (965 samples over 19.984 s, 0 read errors, revision-3 launch guard). Foreground real game client sampled in 866 rows; A and D states were both observed. A/D changes correspond to changed decoded XY Acceleration and XY Velocity during protected launches; AirControl stays 1.0. A separate early ordinary-jump period (t=3.500–3.937, launch_protection=false) has constant XY velocity despite changing Acceleration; that period is NOT fixed by the v4 guard and may be legitimate directional speed capping or a separate physics defect.

More decisive evidence: in PHYS_Falling with launch_protection=true and nonzero changing XY velocity, server position returns repeatedly to EXACT XY values at different heights: (-438.235,-160.126) occurs in 24 samples between t=6.203 and 7.734, and (-443.094,-160.065) occurs in 22 samples between t=8.172 and 9.500. Many runs show regular ~10-unit XY jumps and reversals. This strongly supports the observed robotic/paused motion being affected by repeated location adoption/reconciliation; sampling alone does not prove which native instruction rewrites the coordinates.

Revision-3 guard used squared vertical error against the native 3.0 constant, but sent small-vertical-error cases to *native correction logic*, which can adopt client XY. Revision 4 keeps that vertical-only threshold and sends **small vertical error during detected protected flight** straight to native good-move ACK, retaining server-simulated XY. A large vertical error still jumps to the native authoritative adjustment path. Forced adjustments, unprotected movement, no-simulation fallback, pressed-jump reset, boost-latch table and all existing physics/velocity values are unchanged. This avoids revision-2's policy of forcing an adjustment solely for horizontal discrepancy. It can still leave client/server XY differences that need further study; do not claim full synchronized gameplay before a live test.

Installer change: `py -3.12 tools/patches/tgame_servermove_v5.py "PATH\\TO\\TGame_AFDEV.exe" --launch-correction` upgrades verified launch-v1/v2/v3 images to v4 in place after exact image validation and writes its existing exact SHA-named backup. V4's 240-byte body fits the existing compact .afm5 code slot (at offset 0x310, ending at 0x400); no new sections/headers are required. v1/v2/v3 remain recognizable for rollback/upgrade inspection. The read-only Windows probe now reports `launch_guard_version=4`.

Local static verification performed: disassembled 236-byte v3 guard and expanded the small-error JBE to rel32; checked resulting 240-byte v4 byte length and all six in-guard branch destinations with GNU objdump / direct displacement checks. Live Windows application and observable stutter improvement remain UNVERIFIED. Next: stop AFDEV, upgrade via --launch-correction, restart, confirm launch_guard_version=4, reproduce alternating A/D in trampoline flight and compare short JSONL position traces to v3. If gameplay regresses restore the exact `.correction-<sha>.bak` for that upgrade.

### Regression: launch guard v4 teleports; withdrawn (2026-10-21)

**Live user report:** after installing the revision-4 protected-flight ACK policy, gameplay exhibits teleporting. There is no post-v4 movement capture yet, so the precise reconciliation or packet path is not proven, but the temporal relationship is sufficient to stop recommending v4. The revision-4 policy intentionally ACKed horizontal disagreement without adopting client XY and could accumulate client/server position divergence.

**Safety action:** revision 4 is retained in the verifier only so already-patched executables can be identified and rolled back; it is no longer the installer default. `--launch-correction` installs only the prior revision-3 guard and refuses to operate on a verified v4 image until explicitly rolled back. `--rollback-launch-v4` replaces only the verified 240-byte guard with exact revision-3 bytes, zeroes the four extra bytes, preserves the current correction policy (including `native`), and saves a SHA-named rollback backup. The standalone `--native-correction` command remains the quickest way to disable experimental launch correction altogether without altering v4 code bytes.

**Required user-side verification:** close AFDEV before modifying its image, then use `--native-correction` for immediate stability; after pulling the branch, `--rollback-launch-v4` can remove the unsafe v4 guard bytes. Check the verifier reports `launch_guard_version: 3`. If the native policy was selected, it should still report `correction_policy: native`. Re-enabling v3 launch correction could bring back the earlier intermittent air-control freeze; neither v3 nor the native path is claimed as a permanent movement fix. No live Windows rollback or gameplay test is claimed.

**Next implementation target:** inspect the actual client/server position discrepancy during movement, especially whether the native correction ACK path suppresses necessary reconciliation. Do not repeat a blanket forced ACK while moving or bypass the native correction path without matched client and server evidence.

### Trampoline stops launching after safe v4 rollback (2026-10-21)

The user reported that touching the trampoline now produces no launch after the v4-teleport workaround. Most likely explanation is the sequence `--native-correction` followed by `--rollback-launch-v4`: the former disables the trampoline guard, and the latter intentionally preserves the selected correction policy. A restored v3 guard in the executable is not active unless `correction_policy: launch` is reported. This hypothesis requires a live `classify` result and is not yet verified on the user's current Windows executable.

The CLI now provides `--restore-trampoline` (an explicit alias of `--launch-correction`) to install/reactivate only v3, never the withdrawn teleporting v4. It also includes a warning when a validated guard exists but `correction_policy: native`, explaining that the native correction path can negate boosted flights. The rollback option's help now warns that it does not re-enable launch protection. No game executable or native physics values changed in this documentation/UX milestone. Prior v3 lateral freezes remain unresolved, and v4 teleporting remains a documented regression.

Recovery on a stopped AFDEV process: pull branch; run `tgame_servermove_v5.py "<installed TGame_AFDEV.exe>" --restore-trampoline`; inspect until `correction_policy: launch` and `launch_guard_version: 3` are both reported. If existing bytes are still v4, first use `--rollback-launch-v4` (full native image validation required) and repeat the restore. Native-only correction is the fallback if v3 remains unstable. Do not claim successful trampoline gameplay until Windows launch is observed.
