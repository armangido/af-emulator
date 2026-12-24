# Local players: play Assault Fire PH on your own PC

This guide is for one player (or a few friends on the same home network) who wants to run the server on the same Windows PC as the game. It takes about 15 minutes the first time. Running a server for other people is in [OPERATORS.md](OPERATORS.md).

You need:

- Your own **Assault Fire PH v1.0.0.24** folder. This project does not include the game. In the examples it is `D:\AssaultFirePH`; use your own folder.
- **Python 3.10 or newer** from <https://www.python.org/downloads/>, for the setup helpers. The server itself does not need Python.

## 1. Download the server

1. Open the [Releases page](https://github.com/armangido/af-emulator/releases) and download `af-server-windows-x86_64.zip` from the newest build.
2. Unzip it, for example to `C:\af-server`. The folder holds `af-server.exe`, `server.example.toml`, `tools\` and this project's README.
3. Open PowerShell in that folder (in Explorer: click the address bar, type `powershell`, press Enter) and install what the helpers need:

```powershell
python -m pip install -r requirements.txt
```

## 2. Make your key pair

The launcher encrypts your login with a public key, and the server needs the matching private key. One command makes both and puts the public key in the game:

```powershell
python .\tools\setup\generate_local_rsa_keypair.py --client-config-dir "D:\AssaultFirePH\TCLS\config"
```

It writes `server\PRIVATE.PEM` next to `af-server.exe` and backs up the game's old `APClient.dat` before replacing it. Never share `PRIVATE.PEM`.

## 3. Check and patch the game client

Close Assault Fire and `client.exe` completely first.

```powershell
python .\tools\patches\diagnose_tcls_apclient.py --client-root "D:\AssaultFirePH"
```

You want `exact byte match : YES` and `same RSA key : YES`. If it shows the original TCLS SHA-256 `13EAD403…6CD1`, apply the known compatibility patch (it saves `TCLS.dll.bak`), then run the check again:

```powershell
python .\tools\patches\patch_tcls_apclient_raw_pem.py "D:\AssaultFirePH\TCLS\Tenio\TCLS.dll" --apply
```

TGame also needs its date check patched once (it saves `TGame.exe.bak`):

```powershell
python .\tools\patches\tgame_binary.py --apply "D:\AssaultFirePH\Binaries\Win32\TGame.exe"
```

If a tool says a file or hash is unknown, stop: your game is a different build and the patch is not safe for it.

## 4. Point the game at your own PC

Open **PowerShell as Administrator** (Start menu, search "PowerShell", right-click, Run as administrator), go to the server folder and run:

```powershell
cd C:\af-server
powershell -ExecutionPolicy Bypass -File .\tools\setup\setup_assaultfire_hosts.ps1
```

It backs up your Windows hosts file and points the game's three server names at `127.0.0.1`. You don't edit any game file.

## 5. Make server.toml

```powershell
copy server.example.toml server.toml
notepad server.toml
```

Change only these lines:

```toml
[game]
root = 'D:\AssaultFirePH'      # your game folder

[server]
host = "127.0.0.1"             # the game runs on this PC

[features]
auto_register = true           # your first login creates the account
```

`auto_register` creates an account with whatever name and password you type in the launcher the first time. That is fine on your own PC; turn it off if other people can reach the server.

Instead of `auto_register`, you can make the account on the server's own web page (step 6).

## 6. Start the server, then the game

```powershell
.\af-server.exe check --config server.toml
.\af-server.exe serve --config server.toml
```

`check` should end with `0 mismatch(es)` and the item and commodity counts. `serve` prints five `listening on` lines. Leave that window open while you play.

`serve` also starts a small web site on this PC, at <http://127.0.0.1:8080>:

- **<http://127.0.0.1:8080/register>** creates a game account: pick a login name (3-24 letters, digits, `.`, `_` or `-`) and a password (8-72 characters).
- **<http://127.0.0.1:8080/admin>** is the admin panel: who is online, every account, new passwords, turning an account's logins off or on, and for each player their wallet, items and gifts, with an activity log that can undo changes. Wallets and items can only be changed while that player is out of the game. It stays off until you set a password for it in `server.toml`:

```toml
[web]
admin_password = "pick-a-long-password"   # at least 10 characters
```

Both pages open only on this PC unless you change `[web]` (see [Playing with friends](#playing-with-friends-on-your-home-network)).

Now open the Assault Fire launcher and log in. The first time, the game asks for your character name.

## Playing with friends on your home network

The server can run on one PC for everyone in the house:

1. On the server PC, set `[server] host` to that PC's network address (for example `192.168.1.50`; `ipconfig` shows it as "IPv4 Address").
2. Each friend points their game at that address by editing the four TCLS files as in [README step 6](../README.md#6-point-the-game-client-at-your-server-tcls-config), and puts the server's `APClient.dat` in their `TCLS\config` (step 2 made it on the server PC).
3. To let friends make their own accounts, open the registration page to the home network:

```toml
[web]
registration_access = "lan"   # this PC and home network addresses
```

   They then open `http://192.168.1.50:8080/register` (with your server's address). Keep `admin_access = "local"` so only you reach the admin panel. Windows may ask to allow `af-server.exe` through the firewall: allow it on private networks only.

## What works today

Login, your character name, inventory (equip, take off, drop, repair, extend), the Mall, channels, rooms, clans and friends, chat and mail, the account registration page and the admin panel. Your accounts and items are kept in `server\assaultfire_accounts.sqlite3`.

Not yet: playing a match needs a separate dedicated game server (see [OPERATORS.md](OPERATORS.md#dedicated-game-server)); without one, **Start** in a room says no game server was found. Chat, mail and gifts, match results and experience, records, achievements and missions are not in the builds yet. [rust/README.md](../rust/README.md) has the full list.

## Updating

Download the newest build, unzip it over the old folder (or into a new one and copy `server.toml` and the `server\` folder across). Your key, accounts and settings stay where they are.

## To undo

- Hosts file: the helper saved the old one as `C:\Windows\System32\drivers\etc\hosts.assaultfire_<date>.bak`. Copy it back over `hosts` (as Administrator), or delete the three `levelupgames.ph` lines.
- `TCLS.dll.bak` and `TGame.exe.bak` next to the patched files are the originals.
- The old `APClient.dat` is in the backup the key tool printed.

## If something goes wrong

- **The launcher says the key or TCLS build is wrong:** run the step 3 check again.
- **`check` reports mismatches:** your game folder is not PH v1.0.0.24, or `[game] root` points at the wrong folder.
- **`serve` says a port is in use:** another server (or an old copy of this one) is still running. Close it. If another program uses port 8080, set `[web] port` to another number, or `[web] enabled = false` to turn the web site off.
- **Launcher error codes:** see [LAUNCHER_ERRORS.md](LAUNCHER_ERRORS.md).
