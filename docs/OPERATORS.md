# Server operators: run an Assault Fire PH server for other players

This guide is for running `af-server` for other people, on a home network or on the internet, usually on Linux. To play alone on your own Windows PC, use [PLAYERS.md](PLAYERS.md) instead.

## What you need

- A Linux x86-64 machine (Windows works the same way with the Windows build).
- From an **Assault Fire PH v1.0.0.24** install: the `TGame/TDR` and `TGame/Config` folders. The server reads the message layouts and the item and shop catalogs from them and refuses to start if they don't match. Nothing else from the game is needed on the server.
- An address your players can reach: an IPv4 address on your network or a public one. `[server] host` takes an IPv4 address, not a host name.

## 1. Install

Download `af-server-linux-x86_64.tar.gz` from the newest build on the [Releases page](https://github.com/armangido/af-emulator/releases) (every change to `main` publishes one; `SHA256SUMS.txt` holds the checksums) and unpack it:

```sh
sudo mkdir -p /opt/af-server && sudo chown "$USER" /opt/af-server
tar -xzf af-server-linux-x86_64.tar.gz -C /opt/af-server --strip-components=1
cd /opt/af-server
```

To build from source instead: install Rust from <https://rustup.rs>, then `cd rust && cargo build --release -p af-server`; the program is `rust/target/release/af-server`.

## 2. Make the key pair

The launcher encrypts each login with the public key in the client's `TCLS/config/APClient.dat`; the server holds the private key.

```sh
mkdir -p server
openssl genrsa -out server/PRIVATE.PEM 1024
openssl rsa -in server/PRIVATE.PEM -pubout -out APClient.dat
chmod 600 server/PRIVATE.PEM
```

`APClient.dat` is the public half: give it to every player. `PRIVATE.PEM` never leaves the server. If it leaks, make a new pair and send players the new `APClient.dat`.

## 3. Write server.toml

```sh
cp server.example.toml server.toml
```

The settings that matter for a shared server:

```toml
[game]
root = '/srv/assaultfire'      # holds TGame/TDR and TGame/Config
verify_protocol = "strict"     # refuse to start if the game files don't match

[server]
host = "192.0.2.10"            # the address players connect to (yours, not this example)
bind = "0.0.0.0"
name = "My Assault Fire"       # shown in the launcher's server list
database = 'server/assaultfire_accounts.sqlite3'
private_key = 'server/PRIVATE.PEM'
max_connections_per_ip = 16    # lower than the default if the server is public

[features]
auto_register = false          # keep off: anyone could create accounts

[logging]
level = "info"
path = '.logs/af-server.log'
packet_capture = "off"         # "full" records private data, only for debugging
```

Every key has a comment in `server.example.toml`; unknown keys are refused, so a typo stops the server at start-up. `[player]` sets the wallet a new account starts with.

## 4. Accounts: registration page, admin panel or command line

With `auto_register` off, accounts come from one of three places. The player chooses their character name the first time they log in.

**The registration page.** `af-server serve` runs a small web site on `[web] port` (8080 by default). Players create their own account at `/register`: a login name (3-24 letters, digits, `.`, `_` or `-`) and a password (8-72 characters). One address can create `registrations_per_ip_per_hour` accounts per hour (3 by default).

**The admin panel.** `/admin` shows the server's state (version, uptime, accounts, who is online, rooms) and every account, with search. From there you can create an account, set a new password, and turn an account's logins off or on. A player who is in the game when you turn their logins off stays connected until they leave.

Each account's **Wallet, items, gifts** link opens its player page:

- **Wallet:** set AP, GP and MP.
- **Items:** add anything sold in the Mall (pick the item and how long it lasts) to the player's storage, or remove an item. Removing works like the game's own drop: a bag's contents go back to storage, and a character's parts go with it. The character or bag the player is using can't be removed.
- **Gifts:** send anything from the Mall as a gift, from a name you choose ("Server" by default). Nothing is charged; the player claims it in the game's gift list. This works even with `enable_gifts` off, which only controls players buying gifts for each other.

Wallets and items can only be changed while the player is offline, because the game saves the player's own copy when they leave and would overwrite the change. Gifts work while they are online too.

**The activity log** (`/admin/log`, and each player page) lists every change made in the panel and every account made on the registration page, newest first, with the address it came from. **Undo** puts a change back:

| Change | Undo |
|---|---|
| Wallet | Back to the old amounts, if the player hasn't spent or earned since |
| Items added | Removes them again, if they are still there and not the character or bag in use |
| Item removed | Puts it back, with the same item ID and expiry |
| Gift | Takes it back, if the player hasn't claimed it yet |
| Logins off or on | Back to how it was |
| Account created or registered | Turns its logins off (accounts are never deleted) |
| New password | Can't be undone |

Wallet and item undos need the player to be offline too. Each undo is logged itself.

The panel stays off until you set a password of at least 10 characters:

```toml
[web]
admin_password_file = 'server/admin.password'   # or admin_password = "..." in this file
```

After 5 wrong passwords from one address, the panel refuses that address for 15 minutes. A sign-in lasts 8 hours.

**The command line**, from the server's folder:

```sh
./af-server account-create <name> <password> --config server.toml
```

## Who may open the web site

Each part of the site has its own setting, judged by the visitor's address:

| Value | Who may open it |
|---|---|
| `"local"` | Only the server computer itself (default for both parts). |
| `"lan"` | The server computer and private network addresses: 10.x, 172.16-31.x, 192.168.x and link-local. |
| `"any"` | Anyone who can reach the port, including the internet. |

```toml
[web]
enabled = true
port = 8080
registration = true                 # false turns the registration page off
registration_access = "any"         # players sign up from anywhere
admin_access = "local"              # the admin panel only from the server itself
```

While both parts are `"local"`, the site listens on 127.0.0.1 only; otherwise it listens on every network card and refuses visitors that the setting doesn't allow. Visitors who aren't allowed get a "not open to your address" page.

To use the admin panel of a remote server while keeping it `"local"`, tunnel to it over SSH and open <http://127.0.0.1:8080/admin> on your own PC:

```sh
ssh -L 8080:127.0.0.1:8080 you@your-server
```

The site speaks plain HTTP. Passwords typed into it cross the network unencrypted, so keep the admin panel `"local"` (with the SSH tunnel) or `"lan"`. If you open the registration page to the internet and want HTTPS, put a reverse proxy such as Caddy or nginx in front of it, and forward only `/register`: the server sees the proxy's address, so through a proxy on the same machine every visitor would look local, and a forwarded `/admin` would be open to everyone.

## 5. Check and start

```sh
./af-server check --config server.toml
./af-server serve --config server.toml
```

`check` must end with `0 mismatch(es)` and the item and commodity counts. `serve` prints one `listening on` line per listener.

To keep it running and restart it after a crash or reboot, a systemd unit works well (`/etc/systemd/system/af-server.service`):

```ini
[Unit]
Description=Assault Fire PH server (af-server)
After=network-online.target

[Service]
User=afserver
WorkingDirectory=/opt/af-server
ExecStart=/opt/af-server/af-server serve --config /opt/af-server/server.toml
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

Then `sudo systemctl enable --now af-server`, and `journalctl -u af-server -f` or `.logs/af-server.log` for the log.

## 6. Open the ports

Players need to reach these TCP ports (the numbers are `[network]` in `server.toml`; the clients' TCLS files must use the same ones):

| Port | Listener |
|---|---|
| TCP 9060 | VERSION |
| TCP 8000 | AUTH (login) |
| TCP 9010 | DIR (server list) |
| TCP 65005 | ROLE (character and zone list) |
| TCP 65006 | ZONE (lobby, rooms, inventory, shop, clans, friends) |

Open TCP 8080 (`[web] port`) only if you set `registration_access` to `"lan"` or `"any"`.

For matches, players also need the dedicated server's UDP port(s), below. The dedicated server's ticket port (`lobby_port`, TCP 7791 by default) is only between `af-server` and the dedicated server: don't open it to the internet.

## 7. What each player does

Each player needs their own PH v1.0.0.24 client, then:

1. Put your `APClient.dat` in `TCLS\config` (keep a copy of their old one).
2. Run the TCLS check and the TGame date patch from [PLAYERS.md step 3](PLAYERS.md#3-check-and-patch-the-game-client).
3. Point the launcher at your server: edit the four files in `TCLS\config` as in [README step 6](../README.md#6-point-the-game-client-at-your-server-tcls-config), using your `[server] host`. (The hosts-file helper in PLAYERS.md points at `127.0.0.1`, so it is only for a server on the player's own PC.)
4. Make an account on your registration page, or log in with the name and password you created for them.

## Dedicated game server

`af-server` runs the lobby. The match itself runs on a separate dedicated game server, such as the Linux one. Creating and joining rooms works without it; **Start** needs it.

```toml
[dedicated_server]
enabled = true
host = "192.0.2.20"      # where clients send match traffic; empty = [server] host
port = 7790              # its UDP port (LISTEN_PORT in the Linux server's config)
secret = "a-long-random-text-of-your-own"   # e.g. from: openssl rand -hex 24
lobby_port = 7791        # its TCP ticket port (NZQQ_AFPH_LOBBY_PORT)
```

- **Join tickets (`secret`):** every player gets an own random key, and the dedicated server only lets in players this server sent, with the name, rank and items stored here. Put the same text in the first line of the Linux server's `NZQQ_AFPH_LOBBY_SECRET_FILE`. Keep it as private as `PRIVATE.PEM`. Without a secret, everyone shares one key and the Linux server must run with `NZQQ_AFPH_OPEN_LOGIN=1`, which lets anyone who can reach it join under any name: only for private tests.
- **One server:** plays the map it was started with, one match at a time.
- **Many rooms at once:** run the Linux server's lobby manager (`tools/afph/afph_lobbies.py` in that project) with the same `secret` and `lobby_port`. It starts a match per room on the room's map and tells `af-server` which UDP port to send players to. Open its match ports (UDP) to players.

If Start says no game server was found, the `af-server` log names the reason (wrong secret, closed `lobby_port`, or another room still playing).

## Backups

Everything players own is in the SQLite database (`[server] database`, with `-wal` and `-shm` files beside it). Back it up while the server runs with:

```sh
sqlite3 server/assaultfire_accounts.sqlite3 ".backup 'backup-$(date +%F).sqlite3'"
```

Also keep a safe copy of `server/PRIVATE.PEM` and `server.toml`.

## Updating

1. Download the newest build and unpack it over the old one (your `server.toml`, `server/` folder and logs are not in the package, so they stay).
2. Run `./af-server check --config server.toml`.
3. Restart: `sudo systemctl restart af-server`.

Back up the database before updating.

## Security notes

- Keep `auto_register` off on any server other people can reach; use the registration page instead, so every account has a real password.
- Keep the admin panel `"local"` or `"lan"`, use a long admin password, and keep `admin.password` private like `PRIVATE.PEM`.
- `PRIVATE.PEM`, the dedicated-server `secret` and `.logs/` stay private. `packet_capture = "full"` writes logins and other private data to the log.
- `max_connections` and `max_connections_per_ip` limit connections; lower them on a public server.
- The game's own encryption protects logins and lobby traffic; there is no extra TLS layer.

## What works today, and what doesn't yet

Works: login, character names, inventory (equip, take off, drop, repair, extend), the Mall, channels, rooms, starting matches on a dedicated server with join tickets, clans, friends, chat, mail, the registration page and the admin panel (accounts, wallets, items, gifts, activity log with undo). Players buying gifts for each other is off by default (`enable_gifts`).

The admin panel does not kick players who are online or change settings: settings live in `server.toml` and take effect after a restart.

Not yet in the builds: chat, mail and gifts, match results and experience, player records, achievements, missions, clan groups and the clan warehouse, and the other systems listed in [rust/README.md](../rust/README.md). The game sends those requests; the server logs them and does not answer, so the matching screens stay empty or wait.
