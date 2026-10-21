# Bow-only permanent item configuration candidate

This candidate leaves TGameGfxUI.u, other .u packages, executables and process
memory untouched. It requires a matching client DefaultItemLibrary.ini change;
it is not a server-only fix. It is not yet validated in the Windows game.

## Contract

Keep canonical bow100627 in SQLite and retain its GID, owner, slot, timestamp
and duration. Keep the original563 config entries unchanged. Append clone190627,
changing only nItemID and ConsumeType (1 ->0); resource pair ResID1/ResID2, icon,
stats and all other fields remain identical. The server projects unlimited bow
ownership to190627 only on inventory/purchase wire rows. Rentals retain100627.

The alias map is inactive unless permanent_item_aliases.json is placed beside
the server script. It is intentionally NOT checked in at that location.
The loader rejects invalid or colliding aliases. A006/A00A use the existing
shared property encoder; A506 uses the same alias selection helper.
No persistence migration or gameplay loadout rewrite is introduced.

## Source evidence

The existing uploaded DefaultItemLibrary.ini has encrypted SHA256
0328404749adf6273ab28e82fe25c53a465276383b4773a2a2e4c2a39892a45f,
38,388 bytes; F3 AES/zlib decoding gives322,810 bytes and563 RawItemDatas.
Its section is UTGame.TGFPSItemLibrary, and relevant IDs/resource/consumption
fields agree with the PH client dump. It is an older uploaded file: exact
identity with the installed file is enforced by the installer, not assumed.

Dump: TGFPSItemLibrary class ConfigName at class+0x104 is ItemLibrary.
Reflected RawItemDatas has CPF_Config set (flags0x406000, offset72).
The client also retains a loaded DefaultItemLibrary.ini path in its config cache.
ItemDatas itself is a derived array, not a config property (flags0x400000).
These facts support trying a config entry, but do not prove alias acceptance.

Correction to earlier notes: the converted FItemData field at+24 is the icon ID,
not the true resource pair. Rechecked true ResID1/ResID2 in the decoded config:
each inspected failing snake/QBS09/Jungle Bolo/bow resource still has only its
original timed entry. No existing permanent variant was found.

## Build and use

tools/research/build_permanent_bow_config.py builds the exact derived config
and optional server manifest from the local original, requiring cryptography
only on the build machine. It refuses another version and a collision.
The private ZIP supplies the derived config and a Python3.12 standard-library
installer, so the user needs no extra dependencies.

Use this candidate server branch; close game and stop server; extract the ZIP.
Run INSTALL.cmd, select the installed PH Config/DefaultItemLibrary.ini, then
select candidate server/assaultfire_server_v143b.py. Restart both.
The installer verifies original/derived hashes and preserves a backup.
RESTORE.cmd restores the config and removes only its matching server map.

Output config SHA256:
9387d39bab57b555a047c806c9620ca5f8c827196a550256f5f6a6f5a1692564.
Neither config assets nor the active alias manifest are committed.

## Acceptance and limitations

Passed bounded checks: original rows byte-preserved; clone changes two fields;
AES/zlib roundtrip; Python syntax; missing manifest leaves baseline unchanged;
-1/0 aliases and positive rental preservation; immutable input/GID/owner;
A506/inventory consistency; temporary-copy installer backup/repeat/restore.
No broad test suite or live Windows run.

Next necessary live check is existing Super Compound Bow in Storage/equipped
slot: expected no1Hour label via normal Consume_None presentation. Verify icon,
stats and equip/unequip; compare a finite rental. No new purchase is required.
Mall Purchased/renewal association and gameplay are unresolved alias risks;
do not promote or expand to other weapons until those are checked. All clients
using the enabled alias require the matching config. Restore the original UI
if an earlier withdrawn UI candidate was installed, to avoid confounding this
config-only check.
