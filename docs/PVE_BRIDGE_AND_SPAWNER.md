# Stable PvE Bridge and Server Spawner

The current `main` branch carries the integrated local PvE handoff used by the stable **v143b** server. Installed PvE maps selected in the stock room UI flow through the same generic lazy DS path.

## Current components

```text
server/assaultfire_server_v143b.py
server/assaultfire_ds_spawner.py
tools/bridge/af_ds_udp_bridge_v9_multi_peer_latch.py
tools/server_spawner/AFDevLoader_v48_spawner_multi_instance.py
```

The repository does **not** redistribute `TGame_AFDEV.exe`, cooked maps, private keys, or runtime player/server state.

## Current lifecycle

```text
A10A CreateRoom
  -> reserve DS slot only
  -> do not start AFDEV

A11E SetGameSettings
  -> store ModeId / MapId / SubModeId / Flags for the room

A3A0 or A113 Start
  -> arm lightweight bridge
  -> return the A11A DS assignment

first valid client DS UDP
  -> v9 bridge latches the first packet
  -> start the room's v48 AFDEV loader

AFDEV ready
  -> load the room-selected map with PVEGame.TGSVGame
  -> enable the validated native movement/correction path
  -> apply the room map/settings
  -> verify the live zero DS key
  -> write SESSION_READY.json

bridge
  -> release the latched first packet
  -> wait for AFDEV's first reply
  -> normal multi-peer UE3 relay becomes live
```

This prevents the old behavior where merely creating a lobby could start a dedicated server.

## Multi-player lifetime

The DS spawner tracks room membership separately from active match membership.

- `A117 QuitMatch` removes only the sending player from the active match.
- A shared AFDEV instance remains alive while other match players remain.
- The final match player ends the round without destroying the logical room.
- `A107 LeaveRoom` removes room membership.
- Room ownership transfers to a remaining player when needed.
- The final room member releases the DS slot.
- A ZONE disconnect is handled per player instead of tearing down another player's session.

## Room map and difficulty/settings

`A10A` seeds the reserved DS allocation from the stock room selection. `A11E` is the authoritative pre-start settings update: its `MapString`, `MapId`, `SubModeId`/difficulty and flags replace the reservation snapshot before A113 starts the match. The loader resolves the selected map under the local cooked map tree. A PH-client Hard/Normal HUD label mismatch is tracked separately from the working authoritative room/AFDEV state.

## Configuration

Point `AF_GAME_DIR` to your own Assault Fire PH `Binaries\\Win32` directory (any drive/install location), then use the normal DS settings:

```powershell
$env:AF_GAME_DIR = "<full path to your Assault Fire PH Binaries\Win32 folder>"
$env:AF_DS_SPAWNER_ENABLED = "1"
$env:AF_DS_MAX_INSTANCES = "4"
.\.venv\Scripts\python.exe .\server\assaultfire_server_v143b.py
```

The default local slot layout uses public bridge ports beginning at UDP 65008 and AFDEV target ports beginning at UDP 7777. Keep these development listeners on a trusted/local network.

For hosted matches, per-packet decode/logging is disabled by default. It decrypts and reparses every datagram and flushes a diagnostic line to the bridge log, which adds avoidable processing jitter. To temporarily restore packet traces, set `AF_DS_PACKET_DIAGNOSTICS=1` before starting the emulator server, or pass `--packet-diagnostics` when running the bridge directly.

## Linux dedicated server (`linux_dedicated_server`, experimental)

Rooms on chosen maps can use a Linux dedicated server that is already running, instead of AFDEV on this PC. It is off by default.

1. Copy `config/linux_dedicated_server.example.json` to `config/linux_dedicated_server.json` (Git ignores this file).
2. Set `enabled` to `true`, `host` to the Linux server's IPv4 address as the game client sees it, `port` to its UDP port, and `maps` to the
   map package the server is running.
3. Start the Linux server first, then the emulator.

| Setting | Environment override |
| --- | --- |
| `enabled` | `AF_LINUX_DS_ENABLED` |
| `host` | `AF_LINUX_DS_HOST` |
| `port` | `AF_LINUX_DS_PORT` |
| `maps` | `AF_LINUX_DS_MAPS` (comma separated) |

Maps that are not listed keep using AFDEV. The Linux server hosts one match at a time, so a second room on it is refused. The emulator does not check
that the server is reachable, and it does not start or stop it. The Linux server must use the same DSKey that the emulator sends in A11A.
A client join through this path has not been tested yet.

## Validation

The repository includes `tests/test_pve_ds_lifecycle.py`, `tests/test_pve_difficulty.py`, and `tests/test_pve_map_selection.py` for stock-client map propagation invariants. Live Windows validation still depends on a lawfully supplied PH client and AFDEV executable.

See [PvE runtime and map selection](PVE_RUNTIME.md), [Project Status](STATUS.md), and [Architecture](ARCHITECTURE.md).
