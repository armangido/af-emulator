# PH permanent inventory duration candidate

This is an optional client logic candidate, separate from the server encoding
changes in PR #76. It has not been validated by launching the Windows client.
It does not establish a server-only solution.

## Behavior

For the existing catalog ConsumeType=1 branch in each of these functions:

- GfxMovie_BagList.UpdateBagContentShowUI
- TGUI_BagContent.UpdateBagContent
- TGUI_ItemList.UpdateItemDataInfo

the duration computation becomes:

```text
hours = -1
if ownedProp.AvailabilityHour != -1:
    hours = original OnComputeSpaceTime(original arguments)
continue with the original formatter and display assignments
```

The ownedProp expression is copied from the original DueDataTime argument,
with its reflected member changed to the existing AvailabilityHour import.
This preserves the original array/index context and requires no new imports.
It does not change the catalog mode or an item's ownership. Positive rental
durations take the original computation. The UI layout is unchanged.

## Package identity

| Property | Value |
|---|---|
| Input bytes | 3,885,948 |
| Input SHA256 | b418d11744774155c3961668615921038b92e6e6700245285ced4b5b22fcbc5b |
| Output bytes | 3,907,378 |
| Output SHA256 | a92d4abcbcce8d783d531b3ff2c33f9bbcd139c891f30362e314d267c375abf9 |
| Version | PH UE3 758/licensee2, engine7026 |
| Changed compressed chunks | 0 and12 |

Each edited script adds39 serialized bytes /55 VM bytes. Object references
occupy4 bytes in package storage but8 VM bytes in this PH build. Absolute
destinations are relocated; no relative context/skip span crosses the insertion.
Modified function exports are appended, with only their serial offsets/sizes
updated. The original Tencent AES/LZO wrapper and package identity are retained.

## Use

The privately supplied PH-Permanent-Duration-Candidate.zip contains the exact
delta, installer and INSTALL.cmd / RESTORE.cmd launchers. Game assets and the
delta are not committed here. tools/patches/apply_ph_permanent_duration.py is
the same installer source; it expects the private patch.b85 beside it.

Close the game. Extract the archive and run INSTALL.cmd, selecting the installed
TGameGfxUI.u. The installer checks the exact input/output hashes and retains
TGameGfxUI.u.before-permanent-ui.bak. No extra Python packages are needed.

Keep the server normalization from PR76 so permanent catalog zero values and
exact legacy starter placeholders are published as canonical -1.

If loading fails, close the game, run RESTORE.cmd and select the installed
package. Restoration verifies the original backup before replacing the file.

This is the same bytecode candidate as the earlier withdrawn PH-Permanent-UI-Fix
archive, now explicitly separated from server work and supplied with a restore
launcher. Do not describe it as a new server-side discovery.

## Evidence and remaining check

Previously completed on the exact unchanged package: fresh AES/LZO decode to
the intended logical image; package tables; script lengths; absolute branch
boundaries; original token/reference preservation; unlimited/rental guard
control flow; isolated installer backup/idempotency/restore/version rejection.
Packaging reused these results rather than rerunning broad tests.

Remaining: Windows package loading, then inspect the existing Super Compound Bow,
snake weapons and one finite rental in Storage and equipped slots. No repurchase
is needed. A successful package parse alone does not prove the live display.
