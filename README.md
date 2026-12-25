# Assault Fire Server Emulator

[![Rust](https://img.shields.io/badge/Rust-stable-orange)](https://rustup.rs)
[![CI](https://github.com/armangido/af-emulator/actions/workflows/ci.yml/badge.svg)](https://github.com/armangido/af-emulator/actions/workflows/ci.yml)
[![Engine](https://img.shields.io/badge/Engine-Unreal%20Engine%203-lightgrey)](#)
[![Status](https://img.shields.io/badge/status-preservation%20research-orange)](rust/README.md)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

## Start here

| I want to… | Read this |
|---|---|
| 🎮 **Play on my own PC** | **[Guide for local players](docs/PLAYERS.md)**: download a build, make your key, patch the client, start the server and log in. About 15 minutes, Windows. |
| 🖥️ **Run a server for other players** | **[Guide for server operators](docs/OPERATORS.md)**: install on Linux, accounts, ports, the dedicated game server for matches, backups and updates. |
| ⬇️ **Just get the server** | **[Releases](https://github.com/armangido/af-emulator/releases)**: a Windows and a Linux build of every change to `main`. |

Works today: login, inventory, the Mall, channels, rooms, clans and friends, chat and mail, plus an account registration page and an admin panel for accounts, wallets, items and gifts (this PC only unless you open them up); matches run on a separate dedicated game server. Not yet: match results, records, achievements and missions.

---

An unofficial **Assault Fire PH** preservation/server-emulation project, written in Rust.

The server reads its message layouts from the game's own files and is set up with one file, `server.toml`. It does login, inventory, the Mall, channels, rooms, clans and friends. When a room's owner presses **Start**, the players are sent to a dedicated game server, such as the Linux one. [rust/README.md](rust/README.md) lists what is handled, how each part was checked against the game, and what is not done yet.

> [!NOTE]
> The older Python server is kept unchanged on the [`legacy/python-final`](https://github.com/armangido/af-emulator/tree/legacy/python-final) branch (and the earlier snapshot on [`legacy/python`](https://github.com/armangido/af-emulator/tree/legacy/python)). It is no longer developed.

> [!WARNING]
> **Anti-scam notice — this emulator is free**
>
> The official source for this project is this GitHub repository. The maintainers do **not** sell official builds, licenses, activation keys, required downloads, private access, or paid unlocks for the emulator.
>
> If someone claims that you **must pay** to obtain an "official" copy, activate the emulator, unlock required features, receive a required key, or gain access on behalf of this project, **do not pay**. That claim is not authorized by the maintainers and may be an attempt to scam you.
>
> This repository uses the MIT License, which permits third parties to redistribute or sell copies or related services under its terms. Paying a third party does **not** make their copy, server, support, or service official, endorsed, or affiliated with this project. The emulator itself is available here for free.
>
> When in doubt, verify downloads and instructions against this repository before running files or sending money to anyone.

> [!IMPORTANT]
> **Server independence disclaimer**
>
> This repository provides emulator software and preservation/research tooling only.
>
> Any private, public, community, hosted, or third-party server that uses, modifies, or is based on this repository is **independently operated** and is **not affiliated with, endorsed by, sponsored by, controlled by, or officially operated by this repository or its maintainers**.
>
> The repository maintainers are not responsible for third-party server operators, accounts, rules, moderation, content, security, availability, conduct, or services.

> [!IMPORTANT]
> This project is currently made for **Assault Fire PH v1.0.0.24 only**.
>
> If your game is a different version, stop. Do not force the patches.

> [!WARNING]
> This repository does **not** include the original game client.
>
> You must already have your own Assault Fire PH files.

---

# Setup

You need: your own Assault Fire PH v1.0.0.24 folder, Rust, and Python 3.10 or newer for the client helper tools in `tools/` (key pair, TCLS check and patch, TGame date patch, hosts file). The server itself is only Rust.

**Ready-made builds:** every change to `main` publishes a build on the [Releases page](https://github.com/armangido/af-emulator/releases): `af-server-windows-x86_64.zip` and `af-server-linux-x86_64.tar.gz`. Each holds `af-server`, `server.example.toml`, this README and the `tools/` folder. With a build you can skip installing Rust and step 2; run the commands below from the unpacked folder and use `af-server.exe` (or `./af-server`) where they say `rust\target\release\af-server.exe`, and `server.example.toml` where they say `rust\server.example.toml`.

## 1. Install Rust and Python

Install Rust from <https://rustup.rs> (Windows: run `rustup-init.exe` and accept the defaults) and Python from <https://www.python.org/downloads/>. Then open a new PowerShell window in the `af-emulator` folder and check:

```powershell
cargo --version
python --version
python -m pip install -r requirements.txt
```

`requirements.txt` only holds what the client helper tools need.

## 2. Build the server

From the `af-emulator` folder:

```powershell
cd rust
cargo build --release -p af-server
cd ..
```

The program is now at `rust\target\release\af-server.exe` (`rust/target/release/af-server` on Linux).

## 3. Make your server.toml

Copy the example to the `af-emulator` folder and open it in a text editor:

```powershell
copy rust\server.example.toml server.toml
notepad server.toml
```

Every setting has a comment. The ones to look at first:

| Setting | What to put |
|---|---|
| `[game] root` | Your Assault Fire PH folder, e.g. `'D:\AssaultFirePH'`. The server reads `TGame\TDR` and `TGame\Config` from it. |
| `[server] host` | The address the game client should connect to. `127.0.0.1` if the game runs on the same PC; otherwise the server PC's LAN address, e.g. `192.168.1.50`. |
| `[server] bind` | `0.0.0.0` listens on every network card. |
| `[server] database` | Where accounts and items are kept. The default, `server\assaultfire_accounts.sqlite3`, is the same file the old Python server used, so existing accounts carry over. |
| `[server] private_key` | The `PRIVATE.PEM` that matches the client's `APClient.dat` (step 4). |
| `[features] auto_register` | `true` creates an account the first time someone logs in with a new name. Only for a private test server. |
| `[features] enable_gifts` | `true` lets players buy shop items for friends. Off by default. |
| `[network]` | Ports. Leave the defaults unless you also change them in TCLS (step 6). |
| `[dedicated_server]` | Where rooms go when the owner presses Start (step 8). |
| `[web]` | The registration page and admin panel, and who may open them: `local` (default), `lan` or `any`. See [the operator guide](docs/OPERATORS.md#who-may-open-the-web-site). |

`server.toml` holds paths on your PC, so it is ignored by Git.

## 4. Make the key pair

The launcher encrypts the login with the public key in `TCLS\config\APClient.dat`, and the server needs the matching private key. If your game is in `D:\AssaultFirePH`:

```powershell
python .\tools\setup\generate_local_rsa_keypair.py --client-config-dir "D:\AssaultFirePH\TCLS\config"
```

This writes `server\PRIVATE.PEM` (where `[server] private_key` points by default) and the matching `APClient.dat` into the client's `TCLS\config`, after backing up the old one.

On Linux, or anywhere with OpenSSL, you can make the pair by hand instead:

```sh
openssl genrsa -out PRIVATE.PEM 1024
openssl rsa -in PRIVATE.PEM -pubout -out APClient.dat
```

> [!CAUTION]
> Never upload, commit or share `PRIVATE.PEM`.

## 5. Check the client (TCLS and TGame)

Check that the launcher accepts your key:

```powershell
python .\tools\patches\diagnose_tcls_apclient.py --client-root "D:\AssaultFirePH"
```

You want `exact byte match : YES` and `same RSA key : YES`. If the diagnostic shows the original TCLS SHA-256 `13EAD403452E0F25CF00658369BF4BF5FF34ED1B16027F7833FB27D398386CD1`, close Assault Fire and `client.exe` completely and apply the known compatibility patch (it saves `TCLS.dll.bak` first):

```powershell
python .\tools\patches\patch_tcls_apclient_raw_pem.py "D:\AssaultFirePH\TCLS\Tenio\TCLS.dll" --apply
```

Then run the diagnostic again. If a tool says the DLL or hash is unknown, **stop**; do not force the patch.

TGame needs its date check patched once. This checks your `TGame.exe` and, with `--apply`, patches it after saving `TGame.exe.bak`:

```powershell
python .\tools\patches\tgame_binary.py "D:\AssaultFirePH\Binaries\Win32\TGame.exe"
python .\tools\patches\tgame_binary.py --apply "D:\AssaultFirePH\Binaries\Win32\TGame.exe"
```

[tools/patches/README.md](tools/patches/README.md) explains each tool.

## 6. Point the game client at your server (TCLS config)

The launcher reads four files in `YOUR_GAME_FOLDER\TCLS\config`. You can point them at your server in one of two ways.

**Same PC as the game:** keep `[server] host = "127.0.0.1"` and map the original server names to your own PC. Open **PowerShell as Administrator** in the `af-emulator` folder and run:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\setup\setup_assaultfire_hosts.ps1
```

It backs up your hosts file and maps `tversion.levelupgames.ph`, `tauthproxy.levelupgames.ph` and `tdir.levelupgames.ph` to `127.0.0.1`. You don't edit any file.

**Server on another PC (or you'd rather not touch the hosts file):** edit the files.

1. Close the launcher and `client.exe` completely.
2. Back up the whole folder: copy `TCLS\config` to `TCLS\config.original`.
3. Open each file below in Notepad and change only the `host="..."` value in the line shown to your server's address (the same as `[server] host`). Save in place; don't change the encoding.

   `VersionServerConfig.xml`, line `server1`:

   ```xml
   <server1 host="192.168.1.50" />
   ```

   `APServer.xml`, line `Server1` inside `<APServer>`:

   ```xml
   <Server1 Catalog="" host="192.168.1.50" />
   ```

   `dirserver.xml`, line `Server1` inside **both** `<DirServer>` and `<RoleServer>`:

   ```xml
   <DirServer count="2" SuccessfulServerID="1" SuccessfulPort="9010">
       <Server1 Catalog="" host="192.168.1.50" />
   ...
   <RoleServer count="2" SuccessfulServerID="1" SuccessfulPort="65005">
       <Server1 Catalog="" host="192.168.1.50" />
   ```

   Leave `server2`/`Server2`, `SuccessfulServerID` and the `portlist` lines as they are. The ports there (9060, 8000, 9010, 65005) must match `[network]` in `server.toml`.

4. If you made the key pair by hand, replace `APClient.dat` with the public key from step 4 (the old one is in your backup). The step 4 tool already put it there.
5. If the launcher says the TCLS build doesn't accept the key, go back to step 5.
6. Start the launcher and log in. The server window prints `transport up for uin ...` when the client reaches the lobby.

**To undo:** close the launcher, delete `TCLS\config`, and rename `TCLS\config.original` back to `TCLS\config`.

## 7. Check and start

```powershell
rust\target\release\af-server.exe check --config server.toml
rust\target\release\af-server.exe serve --config server.toml
```

`check` compares every message layout with the game's `proto_c2zn.tdr`, loads the item catalogs and opens the database. Good output ends with `0 mismatch(es)` and the catalog counts. `serve` then prints one line per listener:

```text
[af-server] VERSION listening on ...:9060
[af-server] AUTH listening on ...:8000
[af-server] DIR listening on ...:9010
[af-server] ROLE listening on ...:65005
[af-server] ZONE listening on ...:65006
[af-server] WEB listening on 127.0.0.1:8080 (registration: this PC only; admin panel: off (no admin_password))
```

Players can create accounts at <http://127.0.0.1:8080/register>; the admin panel is at `/admin` once `[web] admin_password` is set.

Leave that window open while you play. To add an account by hand instead of `auto_register`:

```powershell
rust\target\release\af-server.exe account-create <name> <password> --config server.toml
```

## 8. Connect rooms to a dedicated server

Creating and joining rooms works without this. **Start** needs it.

```toml
[dedicated_server]
enabled = true
host = "192.168.1.60"   # the dedicated server's address; empty = [server] host
port = 7790             # its UDP port (LISTEN_PORT in the Linux server's server.conf)
secret = "put-your-own-long-random-text-here"
lobby_port = 7791       # TCP port where the Linux server takes the players (NZQQ_AFPH_LOBBY_PORT)
```

`secret` turns on **join tickets**: every player gets an own random key, and the Linux server only lets in the players this server sent, with the name, rank and items stored here. Nobody can join under someone else's account. Put the same text in the first line of the Linux server's `NZQQ_AFPH_LOBBY_SECRET_FILE`. It needs at least 16 characters and no spaces; `openssl rand -hex 24` makes a good one. Keep it private like `PRIVATE.PEM`.

If Start says that no game server was found, look at this server's log: it names the reason, for example a wrong secret, a closed `lobby_port`, or another room that is still playing (a single Linux server runs one match at a time).

Without `secret` all players share one key (`key`, all zeros by default). The Linux server accepts that only with `NZQQ_AFPH_OPEN_LOGIN=1`, which is meant for private tests: anybody who can reach it can join under any name.

**Many rooms at once:** run `tools/afph/afph_lobbies.py` of the Linux server instead of a single server, with the same `secret` and `lobby_port`. It starts an own match for every room, on the room's map, and this server sends the players to that match's port. Open the match ports (its `PORTS`, UDP) on the Linux computer; `port` above is then not used.

A single dedicated server plays the map it was started with and ignores the room's map choice.


# Project layout

| Path | What it is |
|---|---|
| `rust/` | The server (Cargo workspace). Build, test and design notes: [rust/README.md](rust/README.md). |
| `tools/setup/` | Key pair and hosts-file helpers (step 4 and 6). |
| `tools/patches/` | Client checks and compatibility patches (step 5). |
| `docs/` | The [player](docs/PLAYERS.md) and [operator](docs/OPERATORS.md) guides, launcher error notes and launch requirements. |
| `tests/` | Tests for the Python client tools in `tools/`. |

Run the checks before a pull request:

```powershell
cd rust
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd ..
python -m pytest tests
```
