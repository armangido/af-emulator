//! The built-in web site, served by `af-server serve` next to the game listeners:
//!
//! * `/register`: players create a game account (the same account rules as `account-create`).
//! * `/admin`: operators see who is online and manage accounts (create, new password,
//!   disable or enable logins). Off until `[web] admin_password` is set.
//!
//! Who may open each part is set in `[web]` (`registration_access`, `admin_access`):
//! `local` (this computer only, the default), `lan` (private network addresses too) or `any`.
//! The check uses the visitor's address as the socket sees it, so a reverse proxy in front of
//! the server makes every visitor look like the proxy.
//!
//! Plain HTTP on std's TcpListener, one thread per request, no extra dependencies. Requests are
//! small (16 KiB at most) and every connection closes after one answer.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use af_config::{WebAccess, WebConfig};
use af_store::admin::{LogEntry, Undo};
use af_store::mail::GiftLine;

use crate::net::Shared;

const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 16 * 1024;
const ADMIN_SESSION: Duration = Duration::from_secs(8 * 3600);
const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);
const LOGIN_FAILURES: usize = 5;
const COOKIE: &str = "af_admin";
const NAV: &str = "<p><a href=\"/admin\">Accounts</a> | <a href=\"/admin/log\">Activity log</a></p>";

/// Is a visitor at `ip` allowed by `access`?
pub fn allowed(ip: IpAddr, access: WebAccess) -> bool {
    let ip = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 => v4,
    };
    match access {
        WebAccess::Any => true,
        WebAccess::Local => ip.is_loopback(),
        WebAccess::Lan => ip.is_loopback() || is_private(ip),
    }
}

fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => is_unique_local(v6) || is_unicast_link_local(v6),
    }
}

fn is_unique_local(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xfe00) == 0xfc00
}

fn is_unicast_link_local(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xffc0) == 0xfe80
}

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    fn cookie(&self, name: &str) -> Option<String> {
        self.header("cookie")?
            .split(';')
            .filter_map(|c| c.trim().split_once('='))
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.to_string())
    }

    fn form(&self) -> Vec<(String, String)> {
        parse_urlencoded(&String::from_utf8_lossy(&self.body))
    }

    fn query_value(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

fn field<'a>(form: &'a [(String, String)], name: &str) -> &'a str {
    form.iter().find(|(k, _)| k == name).map_or("", |(_, v)| v.as_str())
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Response {
    fn html(status: u16, body: String) -> Self {
        Self { status, headers: vec![("Content-Type".into(), "text/html; charset=utf-8".into())], body }
    }

    fn redirect(to: &str) -> Self {
        Self { status: 303, headers: vec![("Location".into(), to.into())], body: String::new() }
    }

    fn with_header(mut self, k: &str, v: String) -> Self {
        self.headers.push((k.into(), v));
        self
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        303 => "See Other",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Error",
    }
}

/// `%XX` and `+` decoding for form fields and query strings.
pub fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn parse_urlencoded(s: &str) -> Vec<(String, String)> {
    s.split('&')
        .filter(|p| !p.is_empty())
        .take(64)
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (url_decode(k), url_decode(v))
        })
        .collect()
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

fn token() -> String {
    af_net::crypto::random_bytes::<32>().iter().map(|b| format!("{b:02x}")).collect()
}

fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Read one HTTP/1.x request.
pub fn read_request(s: &mut impl Read) -> io::Result<Request> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
        if buf.len() > MAX_HEAD {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "request head too large"));
        }
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"));
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let method = first.next().unwrap_or("").to_string();
    let target = first.next().unwrap_or("/").to_string();
    let headers: Vec<(String, String)> =
        lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).take(64).collect();
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let mut req = Request { method, path: url_decode(path), query: parse_urlencoded(query), headers, body: Vec::new() };
    let len: usize = req.header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if len > MAX_BODY {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "request body too large"));
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        let n = s.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    req.body = body;
    Ok(req)
}

fn write_response(s: &mut impl Write, r: &Response) -> io::Result<()> {
    let mut out = format!("HTTP/1.1 {} {}\r\n", r.status, reason(r.status));
    for (k, v) in &r.headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: same-origin\r\n");
    out.push_str("Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'\r\n");
    out.push_str("Cache-Control: no-store\r\n");
    out.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", r.body.len()));
    s.write_all(out.as_bytes())?;
    s.write_all(r.body.as_bytes())?;
    s.flush()
}

struct AdminSession {
    expires: Instant,
    csrf: String,
}

#[derive(Default)]
struct WebState {
    admins: HashMap<String, AdminSession>,
    registrations: HashMap<IpAddr, Vec<Instant>>,
    login_failures: HashMap<IpAddr, Vec<Instant>>,
}

fn recent(list: &mut Vec<Instant>, window: Duration) -> usize {
    let now = Instant::now();
    list.retain(|t| now.duration_since(*t) < window);
    list.len()
}

pub struct Web {
    shared: Arc<Shared>,
    cfg: WebConfig,
    admin_password: Option<String>,
    started: Instant,
    state: Mutex<WebState>,
}

impl Web {
    pub fn new(shared: Arc<Shared>, cfg: WebConfig, admin_password: Option<String>) -> Arc<Self> {
        Arc::new(Self { shared, cfg, admin_password, started: Instant::now(), state: Mutex::default() })
    }

    fn state(&self) -> std::sync::MutexGuard<'_, WebState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn sessions(&self) -> std::sync::MutexGuard<'_, af_net::sessions::SessionStore> {
        self.shared.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A one-line summary for the start-up log.
    pub fn summary(&self) -> String {
        let a = |x: WebAccess| match x {
            WebAccess::Local => "this PC only",
            WebAccess::Lan => "local network",
            WebAccess::Any => "anyone",
        };
        let reg = if self.cfg.registration { a(self.cfg.registration_access) } else { "off" };
        let admin = if self.admin_password.is_some() { a(self.cfg.admin_access) } else { "off (no admin_password)" };
        format!("registration: {reg}; admin panel: {admin}")
    }

    /// Answer one request from `peer`.
    pub fn respond(&self, req: &Request, peer: IpAddr) -> Response {
        let path = req.path.trim_end_matches('/');
        if path.is_empty() {
            if self.cfg.registration && allowed(peer, self.cfg.registration_access) {
                return Response::redirect("/register");
            }
            if allowed(peer, self.cfg.admin_access) {
                return Response::redirect("/admin");
            }
            return forbidden();
        }
        if path == "/register" {
            if !self.cfg.registration {
                return page(404, "Registration", "<p>Registration is turned off on this server. Ask its operator for an account.</p>");
            }
            if !allowed(peer, self.cfg.registration_access) {
                return forbidden();
            }
            return match req.method.as_str() {
                "GET" => register_page("", "", ""),
                "POST" => self.register(req, peer),
                _ => page(405, "Registration", "<p>Method not allowed.</p>"),
            };
        }
        if path == "/admin" || path.starts_with("/admin/") {
            if !allowed(peer, self.cfg.admin_access) {
                return forbidden();
            }
            let Some(password) = &self.admin_password else {
                return page(
                    404,
                    "Admin panel",
                    "<p>The admin panel is off. Set <code>admin_password</code> (or <code>admin_password_file</code>) under <code>[web]</code> in server.toml and restart the server.</p>",
                );
            };
            return self.admin(req, peer, path, password);
        }
        page(404, "Not found", "<p>There is nothing here. Try <a href=\"/register\">/register</a> or <a href=\"/admin\">/admin</a>.</p>")
    }

    fn register(&self, req: &Request, peer: IpAddr) -> Response {
        let form = req.form();
        let (user, pw, confirm) = (field(&form, "username").trim(), field(&form, "password"), field(&form, "confirm_password"));
        if pw != confirm {
            return register_page(user, "The two passwords are different.", "");
        }
        {
            let mut st = self.state();
            let list = st.registrations.entry(peer).or_default();
            if recent(list, Duration::from_secs(3600)) as u32 >= self.cfg.registrations_per_ip_per_hour {
                let mut r = register_page(user, "Too many new accounts from your address in the last hour. Try again later.", "");
                r.status = 429;
                return r;
            }
        }
        let made = self.sessions().create_account_from_web(user, pw, peer);
        match made {
            Ok(acc) => {
                self.state().registrations.entry(peer).or_default().push(Instant::now());
                eprintln!("[af-server] WEB registered {} (uin {}) from {peer}", acc.username, acc.uin);
                self.log(peer, "register", acc.uin, &format!("registered {} on the registration page", acc.username), &Undo::Created);
                register_page(
                    "",
                    "",
                    &format!("Account <strong>{}</strong> is ready. Log in with it in the game launcher; the game asks for your character name the first time.", esc(&acc.username)),
                )
            }
            Err(e) => register_page(user, &e.to_string(), ""),
        }
    }

    fn admin(&self, req: &Request, peer: IpAddr, path: &str, password: &str) -> Response {
        let session = req.cookie(COOKIE).filter(|t| {
            let mut st = self.state();
            let now = Instant::now();
            st.admins.retain(|_, s| s.expires > now);
            st.admins.contains_key(t)
        });
        match (req.method.as_str(), path) {
            ("POST", "/admin/login") => self.admin_login(req, peer, password),
            (_, _) if session.is_none() => login_page(""),
            ("GET", "/admin") => self.dashboard(req, session.as_deref().unwrap_or("")),
            ("GET", "/admin/player") => self.player_page(req, session.as_deref().unwrap_or("")),
            ("GET", "/admin/log") => self.log_page(req, session.as_deref().unwrap_or("")),
            ("POST", p) => {
                let token = session.unwrap_or_default();
                let form = req.form();
                let csrf_ok = {
                    let st = self.state();
                    st.admins.get(&token).is_some_and(|s| ct_eq(&s.csrf, field(&form, "csrf")))
                };
                if !csrf_ok {
                    return page(403, "Admin panel", "<p>This form has expired. Go back to <a href=\"/admin\">the admin panel</a> and try again.</p>");
                }
                self.admin_action(p, &form, &token, peer)
            }
            _ => page(404, "Admin panel", "<p>Not found.</p>"),
        }
    }

    fn admin_login(&self, req: &Request, peer: IpAddr, password: &str) -> Response {
        {
            let mut st = self.state();
            let list = st.login_failures.entry(peer).or_default();
            if recent(list, LOGIN_WINDOW) >= LOGIN_FAILURES {
                let mut r = login_page("Too many wrong passwords from your address. Wait 15 minutes.");
                r.status = 429;
                return r;
            }
        }
        let form = req.form();
        if !ct_eq(field(&form, "password"), password) {
            self.state().login_failures.entry(peer).or_default().push(Instant::now());
            eprintln!("[af-server] WEB admin login failed from {peer}");
            let mut r = login_page("Wrong password.");
            r.status = 401;
            return r;
        }
        let t = token();
        self.state().admins.insert(t.clone(), AdminSession { expires: Instant::now() + ADMIN_SESSION, csrf: token() });
        eprintln!("[af-server] WEB admin signed in from {peer}");
        Response::redirect("/admin").with_header("Set-Cookie", format!("{COOKIE}={t}; HttpOnly; SameSite=Strict; Path=/admin; Max-Age={}", ADMIN_SESSION.as_secs()))
    }

    fn admin_action(&self, path: &str, form: &[(String, String)], token: &str, peer: IpAddr) -> Response {
        let uin: u32 = field(form, "uin").parse().unwrap_or(0);
        let back = |msg: &str| {
            let to = if field(form, "back") == "player" { format!("/admin/player?uin={uin}&") } else if field(form, "back") == "log" { "/admin/log?".into() } else { "/admin?".into() };
            Response::redirect(&format!("{to}msg={}", url_encode(msg)))
        };
        let msg = match path {
            "/admin/logout" => {
                self.state().admins.remove(token);
                return Response::redirect("/admin").with_header("Set-Cookie", format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/admin; Max-Age=0"));
            }
            "/admin/accounts/create" => {
                let made = self.sessions().create_account(field(form, "username").trim(), field(form, "password"));
                match made {
                    Ok(a) => {
                        self.log(peer, "create", a.uin, &format!("created account {}", a.username), &Undo::Created);
                        format!("Created {} (UIN {}).", a.username, a.uin)
                    }
                    Err(e) => format!("Not created: {e}"),
                }
            }
            "/admin/accounts/password" => {
                let set = self.sessions().set_password(uin, field(form, "password"));
                match set {
                    Ok(true) => {
                        self.log(peer, "password", uin, "set a new password", &Undo::None);
                        format!("New password set for UIN {uin}.")
                    }
                    Ok(false) => format!("No account with UIN {uin}."),
                    Err(e) => format!("Password not changed: {e}"),
                }
            }
            "/admin/accounts/status" => {
                let active = field(form, "active") == "1";
                let was = self.sessions().account_active(uin).ok().flatten();
                let set = self.sessions().set_account_status(uin, active);
                match (set, was) {
                    (Ok(true), Some(was_active)) => {
                        let what = if active { "turned logins on" } else { "turned logins off" };
                        self.log(peer, "status", uin, what, &Undo::Status { was_active });
                        if active {
                            format!("UIN {uin} can log in again.")
                        } else {
                            format!("UIN {uin} can no longer log in. A player who is in the game now stays connected until they leave.")
                        }
                    }
                    (Ok(_), _) => format!("No account with UIN {uin}."),
                    (Err(e), _) => format!("Not changed: {e}"),
                }
            }
            "/admin/wallet" => self.edit_wallet(uin, form, peer),
            "/admin/items/add" => self.add_items(uin, field(form, "commodity"), peer),
            "/admin/items/remove" => self.remove_item(uin, field(form, "gid").parse().unwrap_or(0), peer),
            "/admin/gift" => self.send_gift(uin, field(form, "commodity"), field(form, "from"), peer),
            "/admin/revert" => self.revert(field(form, "id").parse().unwrap_or(0), peer),
            _ => return page(404, "Admin panel", "<p>Not found.</p>"),
        };
        eprintln!("[af-server] WEB admin ({peer}): {msg}");
        back(&msg)
    }

    fn dashboard(&self, req: &Request, token: &str) -> Response {
        let csrf = self.state().admins.get(token).map(|s| s.csrf.clone()).unwrap_or_default();
        let (name, online, rooms, auto_register) = {
            let z = self.shared.zone.lock().unwrap_or_else(|e| e.into_inner());
            let mut online: Vec<u32> = z.online.iter().copied().collect();
            online.sort_unstable();
            (z.cfg.server.name.clone(), online, z.rooms.len(), z.cfg.features.auto_register)
        };
        let search = req.query_value("q").unwrap_or("").to_string();
        let (count, names, accounts) = {
            let s = self.sessions();
            (s.account_count().unwrap_or(0), s.usernames(&online).unwrap_or_default(), s.list_accounts(&search, 200).unwrap_or_default())
        };
        let up = self.started.elapsed().as_secs();
        let hidden = format!("<input type=\"hidden\" name=\"csrf\" value=\"{csrf}\">");
        let mut b = String::new();
        b.push_str(NAV);
        if let Some(m) = req.query_value("msg") {
            b.push_str(&format!("<p class=\"note\">{}</p>", esc(m)));
        }
        b.push_str(&format!(
            "<h2>Server</h2><table><tr><th>Name</th><td>{}</td></tr><tr><th>Version</th><td>{}</td></tr><tr><th>Running for</th><td>{}h {}m</td></tr>\
             <tr><th>Accounts</th><td>{count}</td></tr><tr><th>Online now</th><td>{}</td></tr><tr><th>Rooms</th><td>{rooms}</td></tr>\
             <tr><th>Web site</th><td>{}</td></tr><tr><th>Accounts on first login</th><td>{}</td></tr></table>",
            esc(&name),
            env!("CARGO_PKG_VERSION"),
            up / 3600,
            (up % 3600) / 60,
            online.len(),
            esc(&self.summary()),
            if auto_register { "on ([features] auto_register)" } else { "off" },
        ));
        b.push_str("<h2>Online</h2>");
        if names.is_empty() {
            b.push_str("<p>Nobody is in the game.</p>");
        } else {
            b.push_str("<p>");
            b.push_str(&names.iter().map(|(u, n)| format!("{} ({u})", esc(n))).collect::<Vec<_>>().join(", "));
            b.push_str("</p>");
        }
        b.push_str(&format!(
            "<h2>New account</h2><form method=\"post\" action=\"/admin/accounts/create\">{hidden}\
             <input name=\"username\" placeholder=\"login name\" required minlength=\"3\" maxlength=\"24\"> \
             <input name=\"password\" type=\"password\" placeholder=\"password (8-72)\" required minlength=\"8\" maxlength=\"72\" autocomplete=\"new-password\"> \
             <button>Create</button></form>"
        ));
        b.push_str(&format!(
            "<h2>Accounts</h2><form method=\"get\" action=\"/admin\"><input name=\"q\" value=\"{}\" placeholder=\"login name or character name\"> <button>Search</button></form>\
             <table><tr><th>UIN</th><th>Login</th><th>Character</th><th>Status</th><th>Created</th><th>Last login</th><th>Registered from</th><th>Logins</th><th>New password</th><th></th></tr>",
            esc(&search)
        ));
        for a in &accounts {
            let active = a.status == "active";
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>\
                 <td><form method=\"post\" action=\"/admin/accounts/status\">{hidden}<input type=\"hidden\" name=\"uin\" value=\"{}\"><input type=\"hidden\" name=\"active\" value=\"{}\"><button>{}</button></form></td>\
                 <td><form method=\"post\" action=\"/admin/accounts/password\">{hidden}<input type=\"hidden\" name=\"uin\" value=\"{}\"><input name=\"password\" type=\"password\" required minlength=\"8\" maxlength=\"72\" autocomplete=\"new-password\"> <button>Set</button></form></td>\
                 <td><a href=\"/admin/player?uin={}\">Wallet, items, gifts</a></td></tr>",
                a.uin,
                esc(&a.username),
                esc(a.nickname.as_deref().unwrap_or("")),
                if active { "active" } else { "<strong>disabled</strong>" },
                esc(a.created_at.get(..16).unwrap_or(&a.created_at)),
                esc(a.last_login_at.as_deref().and_then(|t| t.get(..16)).unwrap_or("")),
                esc(a.registration_ip.as_deref().unwrap_or("")),
                a.uin,
                if active { 0 } else { 1 },
                if active { "Disable" } else { "Enable" },
                a.uin,
                a.uin,
            ));
        }
        b.push_str("</table>");
        if accounts.len() == 200 {
            b.push_str("<p>Showing the newest 200. Search to find others.</p>");
        }
        b.push_str(&format!("<form method=\"post\" action=\"/admin/logout\">{hidden}<button>Sign out</button></form>"));
        page(200, "Admin panel", &b)
    }
}


/// Commodity choice from the "id:price index" field.
fn parse_choice(v: &str) -> Option<(i32, usize)> {
    let (c, i) = v.trim().split_once(':').unwrap_or((v.trim(), "0"));
    Some((c.trim().parse().ok()?, i.trim().parse().ok()?))
}

/// The item's name, or the Mall name of a commodity that sells it, or its ID.
fn item_label(catalog: &af_catalog::Catalog, id: i32) -> String {
    catalog
        .item(id)
        .map(|i| i.name.clone())
        .filter(|n| !n.is_empty())
        .or_else(|| catalog.commodities.values().find(|c| c.item_ids.first() == Some(&id)).map(|c| c.name.clone()))
        .unwrap_or_else(|| format!("item {id}"))
}

fn period_text(hours: i32) -> String {
    match hours {
        h if h <= 0 => "permanent".into(),
        h if h % 24 == 0 => format!("{} day(s)", h / 24),
        h => format!("{h} hour(s)"),
    }
}

fn when(unix: i64) -> String {
    let t = af_tdr::TdrDateTime::from_unix_utc(unix);
    format!("{:04}-{:02}-{:02} {:02}:{:02} UTC", t.year, t.month, t.day, t.hour, t.minute)
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

const OFFLINE_ONLY: &str = "is in the game now. Wallets and items can only be changed while the player is offline, so the game doesn't overwrite the change when they leave. A gift works while they are online.";

impl Web {
    fn zone(&self) -> std::sync::MutexGuard<'_, crate::ZoneService> {
        self.shared.zone.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Write one activity-log line; returns its ID (0 if the log could not be written).
    fn log(&self, peer: IpAddr, action: &str, uin: u32, summary: &str, undo: &Undo) -> u64 {
        match self.zone().store.log_admin(unix_now(), &peer.to_string(), action, uin, summary, undo) {
            Ok(id) => id,
            Err(e) => {
                eprintln!("[af-server] WEB activity log write failed: {e}");
                0
            }
        }
    }

    fn edit_wallet(&self, uin: u32, form: &[(String, String)], peer: IpAddr) -> String {
        let parse = |k: &str| field(form, k).trim().parse::<u32>().ok().filter(|v| *v <= i32::MAX as u32);
        let (Some(ap), Some(gp), Some(mp)) = (parse("ap"), parse("gp"), parse("mp")) else {
            return "Wallet not changed: AP, GP and MP must be whole numbers from 0 to 2147483647.".into();
        };
        let mut z = self.zone();
        if z.online.contains(&uin) {
            return format!("Wallet not changed: UIN {uin} {OFFLINE_ONLY}");
        }
        let mut st = match z.store.load_player(uin) {
            Ok(Some(st)) => st,
            Ok(None) => return format!("UIN {uin} has not entered the game yet, so there is no wallet to change."),
            Err(e) => return format!("Wallet not changed: {e}"),
        };
        let before = [st.wallet.ap, st.wallet.gp, st.wallet.mp];
        st.wallet = af_game::Wallet { ap, gp, mp };
        if let Err(e) = z.store.save_player(&st, &[], "admin-wallet") {
            return format!("Wallet not changed: {e}");
        }
        drop(z);
        let summary = format!("wallet AP {} GP {} MP {} -> AP {ap} GP {gp} MP {mp}", before[0], before[1], before[2]);
        self.log(peer, "wallet", uin, &summary, &Undo::Wallet { before, after: [ap, gp, mp] });
        format!("Wallet of UIN {uin} set to AP {ap}, GP {gp}, MP {mp}.")
    }

    fn add_items(&self, uin: u32, choice: &str, peer: IpAddr) -> String {
        let Some((cid, idx)) = parse_choice(choice) else { return "Pick an item from the list (commodity ID and price option).".into() };
        let mut z = self.zone();
        if z.online.contains(&uin) {
            return format!("Nothing added: UIN {uin} {OFFLINE_ONLY}");
        }
        let (name, item_ids, hours) = match z.catalog.commodity(cid) {
            Some(c) if !c.item_ids.is_empty() => match c.period(idx) {
                Some(h) => (c.name.clone(), c.item_ids.clone(), h),
                None => return format!("Commodity {cid} has no price option {idx}."),
            },
            _ => return format!("Commodity {cid} is not in the game's catalog."),
        };
        let mut st = match z.store.load_player(uin) {
            Ok(Some(st)) => st,
            Ok(None) => return format!("UIN {uin} has not entered the game yet."),
            Err(e) => return format!("Nothing added: {e}"),
        };
        let template = z.cfg.player.template_uin;
        let props = af_game::shop::build_commodity_props(&mut st, &z.catalog, template, &item_ids, hours, unix_now());
        st.props.extend(props.iter().cloned());
        if let Err(e) = z.store.save_player(&st, &[], "admin-items") {
            return format!("Nothing added: {e}");
        }
        drop(z);
        let gids: Vec<u64> = props.iter().map(|p| p.gid).collect();
        let summary = format!("added {name} ({cid}, {}), {} item(s)", period_text(hours), gids.len());
        self.log(peer, "items", uin, &summary, &Undo::Added(gids));
        format!("Added {name} ({}) to UIN {uin}'s storage.", period_text(hours))
    }

    fn remove_item(&self, uin: u32, gid: u64, peer: IpAddr) -> String {
        let mut z = self.zone();
        if z.online.contains(&uin) {
            return format!("Nothing removed: UIN {uin} {OFFLINE_ONLY}");
        }
        let mut st = match z.store.load_player(uin) {
            Ok(Some(st)) => st,
            Ok(None) => return format!("UIN {uin} has not entered the game yet."),
            Err(e) => return format!("Nothing removed: {e}"),
        };
        if gid == 0 || st.prop(gid).is_none() {
            return "That item is not in the player's inventory any more.".into();
        }
        if gid == st.current_role_gid || gid == st.current_bag_gid {
            return "That is the character or bag the player is using now. The player has to switch to another one in the game first.".into();
        }
        // Same as the game's own drop and expiry: a bag's contents go back to storage,
        // a character's parts go with it.
        let removed = af_game::inventory::Inventory::new(&mut st, &z.catalog).remove_tree(&[gid]);
        if let Err(e) = z.store.save_player(&st, &[], "admin-items") {
            return format!("Nothing removed: {e}");
        }
        let root = removed.iter().find(|p| p.gid == gid).map_or(0, |p| p.item_id);
        let name = item_label(&z.catalog, root);
        drop(z);
        let summary = format!("removed {name} (item {root}, {} prop(s))", removed.len());
        self.log(peer, "items", uin, &summary, &Undo::Removed(removed));
        format!("Removed {name} from UIN {uin}.")
    }

    fn send_gift(&self, uin: u32, choice: &str, from: &str, peer: IpAddr) -> String {
        let Some((cid, idx)) = parse_choice(choice) else { return "Pick an item from the list (commodity ID and price option).".into() };
        let from = from.trim();
        let from = if from.is_empty() { "Server" } else { from };
        if from.chars().count() > 16 {
            return "The sender name can be at most 16 characters.".into();
        }
        let mut z = self.zone();
        let (name, item_ids, hours) = match z.catalog.commodity(cid) {
            Some(c) if !c.item_ids.is_empty() => match c.period(idx) {
                Some(h) => (c.name.clone(), c.item_ids.clone(), h),
                None => return format!("Commodity {cid} has no price option {idx}."),
            },
            _ => return format!("Commodity {cid} is not in the game's catalog."),
        };
        let nickname = match z.store.load_player(uin) {
            Ok(Some(st)) => st.nickname.unwrap_or_default(),
            Ok(None) => return format!("UIN {uin} has not entered the game yet, so it can't receive gifts."),
            Err(e) => return format!("Gift not sent: {e}"),
        };
        let lines = [GiftLine { commodity: cid, price_index: idx as u16, hours, item_ids: &item_ids }];
        let gifts = match z.store.save_admin_gift(uin, &nickname, from, unix_now(), &lines) {
            Ok(g) => g,
            Err(e) => return format!("Gift not sent: {e}"),
        };
        let online = z.online.contains(&uin);
        if online && let Err(e) = z.push_new_gifts(uin, &gifts) {
            eprintln!("[af-server] WEB gift notice failed: {e}");
        }
        drop(z);
        let ids: Vec<u64> = gifts.iter().map(|g| g.id).collect();
        let summary = format!("gift {name} ({cid}, {}) from \"{from}\"", period_text(hours));
        self.log(peer, "gift", uin, &summary, &Undo::Gifts(ids));
        let seen = if online { "It shows in their gift list now" } else { "It shows in their gift list at their next login" };
        format!("Sent {name} ({}) to UIN {uin} as a gift from \"{from}\". {seen}; they claim it there.", period_text(hours))
    }

    fn revert(&self, id: u64, peer: IpAddr) -> String {
        let entry: LogEntry = match self.zone().store.admin_log_entry(id) {
            Ok(Some(e)) => e,
            Ok(None) => return format!("There is no activity entry #{id}."),
            Err(e) => return format!("Not undone: {e}"),
        };
        if entry.reverted_at.is_some() {
            return format!("Entry #{id} was already undone.");
        }
        let uin = entry.target_uin;
        let done: Result<String, String> = match &entry.undo {
            Undo::None => Err("this kind of change can't be undone".into()),
            Undo::Status { was_active } => match self.sessions().set_account_status(uin, *was_active) {
                Ok(true) => Ok(if *was_active { "logins turned back on".into() } else { "logins turned back off".into() }),
                Ok(false) => Err("the account no longer exists".into()),
                Err(e) => Err(e.to_string()),
            },
            Undo::Created => match self.sessions().set_account_status(uin, false) {
                Ok(true) => Ok("the account's logins are turned off (accounts are never deleted)".into()),
                Ok(false) => Err("the account no longer exists".into()),
                Err(e) => Err(e.to_string()),
            },
            Undo::Gifts(ids) => {
                let mut z = self.zone();
                match z.store.any_gift_claimed(ids) {
                    Ok(true) => Err("the player has already claimed the gift".into()),
                    Ok(false) => match z.store.delete_unclaimed_gifts(ids) {
                        Ok(0) => Err("the gift is already gone".into()),
                        Ok(_) => Ok("gift taken back; an online player stops seeing it at their next login".into()),
                        Err(e) => Err(e.to_string()),
                    },
                    Err(e) => Err(e.to_string()),
                }
            }
            undo @ (Undo::Wallet { .. } | Undo::Added(_) | Undo::Removed(_)) => self.revert_player(uin, undo),
        };
        match done {
            Ok(what) => {
                let new = self.log(peer, "undo", uin, &format!("undid #{id} ({}): {what}", entry.summary), &Undo::None);
                if let Err(e) = self.zone().store.mark_reverted(id, unix_now(), new) {
                    eprintln!("[af-server] WEB activity log update failed: {e}");
                }
                format!("Undid #{id}: {what}.")
            }
            Err(why) => format!("Entry #{id} not undone: {why}."),
        }
    }

    fn revert_player(&self, uin: u32, undo: &Undo) -> Result<String, String> {
        let mut z = self.zone();
        if z.online.contains(&uin) {
            return Err(format!("UIN {uin} {OFFLINE_ONLY}"));
        }
        let mut st = z.store.load_player(uin).map_err(|e| e.to_string())?.ok_or("the player has no game data")?;
        let what = match undo {
            Undo::Wallet { before, after } => {
                if [st.wallet.ap, st.wallet.gp, st.wallet.mp] != *after {
                    return Err("the wallet has changed since (the player spent or earned money), so it was left alone".into());
                }
                st.wallet = af_game::Wallet { ap: before[0], gp: before[1], mp: before[2] };
                format!("wallet back to AP {} GP {} MP {}", before[0], before[1], before[2])
            }
            Undo::Added(gids) => {
                let left: Vec<u64> = gids.iter().copied().filter(|g| st.prop(*g).is_some()).collect();
                if left.is_empty() {
                    return Err("those items are no longer in the inventory".into());
                }
                if left.contains(&st.current_role_gid) || left.contains(&st.current_bag_gid) {
                    return Err("the player is using that character or bag now; they have to switch to another one in the game first".into());
                }
                let n = af_game::inventory::Inventory::new(&mut st, &z.catalog).remove_tree(&left).len();
                format!("{n} item(s) removed again")
            }
            Undo::Removed(props) => {
                if props.iter().any(|p| st.prop(p.gid).is_some()) {
                    return Err("an item with the same ID is in the inventory already".into());
                }
                st.props.extend(props.iter().cloned());
                format!("{} item(s) put back", props.len())
            }
            _ => unreachable!("only player-data entries come here"),
        };
        z.store.save_player(&st, &[], "admin-undo").map_err(|e| e.to_string())?;
        Ok(what)
    }

    fn player_page(&self, req: &Request, token: &str) -> Response {
        let uin: u32 = req.query_value("uin").and_then(|v| v.parse().ok()).unwrap_or(0);
        let csrf = self.state().admins.get(token).map(|s| s.csrf.clone()).unwrap_or_default();
        let hidden = format!("<input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><input type=\"hidden\" name=\"uin\" value=\"{uin}\"><input type=\"hidden\" name=\"back\" value=\"player\">");
        let account = self.sessions().list_accounts("", u32::MAX).ok().and_then(|v| v.into_iter().find(|a| a.uin == uin));
        let Some(account) = account else { return page(404, "Player", &format!("{NAV}<p>No account with UIN {uin}.</p>")) };
        let (online, state, options, names, log) = {
            let z = self.zone();
            let state = z.store.load_player(uin).ok().flatten();
            let mut options = String::new();
            for c in z.catalog.commodities.values().filter(|c| !c.item_ids.is_empty()) {
                for (i, h) in c.periods.iter().enumerate() {
                    options.push_str(&format!("<option value=\"{}:{i}\">{} - {}</option>", c.id, esc(&c.name), period_text(*h)));
                }
            }
            let names: HashMap<i32, String> = state
                .iter()
                .flat_map(|s| s.props.iter())
                .map(|p| (p.item_id, item_label(&z.catalog, p.item_id)))
                .collect();
            (z.online.contains(&uin), state, options, names, z.store.admin_log(uin, 50).unwrap_or_default())
        };
        let mut b = String::from(NAV);
        if let Some(m) = req.query_value("msg") {
            b.push_str(&format!("<p class=\"note\">{}</p>", esc(m)));
        }
        b.push_str(&format!(
            "<table><tr><th>UIN</th><td>{uin}</td></tr><tr><th>Login</th><td>{}</td></tr><tr><th>Character</th><td>{}</td></tr><tr><th>Logins</th><td>{}</td></tr><tr><th>In the game now</th><td>{}</td></tr></table>",
            esc(&account.username),
            esc(account.nickname.as_deref().unwrap_or("")),
            esc(&account.status),
            if online { "yes: wallet and items are locked until they leave" } else { "no" },
        ));
        b.push_str(&format!("<datalist id=\"commodities\">{options}</datalist>"));
        b.push_str(&format!(
            "<h2>Send a gift</h2><p>The player claims it in the game's gift list. Nothing is charged.</p>\
             <form method=\"post\" action=\"/admin/gift\">{hidden}<input name=\"commodity\" list=\"commodities\" placeholder=\"type to search the Mall\" required size=\"40\"> \
             From <input name=\"from\" value=\"Server\" maxlength=\"16\" size=\"12\"> <button>Send gift</button></form>"
        ));
        let Some(st) = state else {
            b.push_str("<p>This player has not entered the game yet, so there is no wallet or inventory to show.</p>");
            return page(200, "Player", &b);
        };
        let lock = if online { " disabled" } else { "" };
        b.push_str(&format!(
            "<h2>Wallet</h2><form method=\"post\" action=\"/admin/wallet\">{hidden}\
             AP <input name=\"ap\" type=\"number\" min=\"0\" max=\"2147483647\" value=\"{}\" required> \
             GP <input name=\"gp\" type=\"number\" min=\"0\" max=\"2147483647\" value=\"{}\" required> \
             MP <input name=\"mp\" type=\"number\" min=\"0\" max=\"2147483647\" value=\"{}\" required> <button{lock}>Save wallet</button></form>",
            st.wallet.ap, st.wallet.gp, st.wallet.mp
        ));
        b.push_str(&format!(
            "<h2>Items</h2><form method=\"post\" action=\"/admin/items/add\">{hidden}<input name=\"commodity\" list=\"commodities\" placeholder=\"type to search the Mall\" required size=\"40\"> <button{lock}>Add to storage</button></form>\
             <table><tr><th>GID</th><th>Item</th><th>Name</th><th>Where</th><th>Expires</th><th></th></tr>"
        ));
        let mut props: Vec<&af_game::Prop> = st.props.iter().collect();
        props.sort_by_key(|p| (p.owner_gid != 0, p.owner_gid, p.gid));
        for p in props {
            let place = if p.gid == st.current_role_gid {
                "character in use"
            } else if p.gid == st.current_bag_gid {
                "bag in use"
            } else if p.owner_gid != 0 {
                "on a character"
            } else {
                "storage"
            };
            let in_use = p.gid == st.current_role_gid || p.gid == st.current_bag_gid;
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{place}</td><td>{}</td><td>{}</td></tr>",
                p.gid,
                p.item_id,
                esc(names.get(&p.item_id).map_or("", String::as_str)),
                if p.expires_at > 0 { when(p.expires_at) } else { "never".into() },
                if in_use {
                    String::new()
                } else {
                    format!("<form method=\"post\" action=\"/admin/items/remove\">{hidden}<input type=\"hidden\" name=\"gid\" value=\"{}\"><button{lock}>Remove</button></form>", p.gid)
                },
            ));
        }
        b.push_str("</table>");
        b.push_str("<h2>Activity for this player</h2>");
        b.push_str(&log_table(&log, &csrf, "player", uin));
        page(200, "Player", &b)
    }

    fn log_page(&self, req: &Request, token: &str) -> Response {
        let csrf = self.state().admins.get(token).map(|s| s.csrf.clone()).unwrap_or_default();
        let log = self.zone().store.admin_log(0, 300).unwrap_or_default();
        let mut b = String::from(NAV);
        if let Some(m) = req.query_value("msg") {
            b.push_str(&format!("<p class=\"note\">{}</p>", esc(m)));
        }
        b.push_str("<p>Every change made in this panel and every account made on the registration page, newest first. <strong>Undo</strong> puts a change back if nothing has changed since; wallet and item changes need the player to be offline.</p>");
        b.push_str(&log_table(&log, &csrf, "log", 0));
        page(200, "Activity log", &b)
    }
}

fn log_table(log: &[LogEntry], csrf: &str, back: &str, uin: u32) -> String {
    if log.is_empty() {
        return "<p>Nothing yet.</p>".into();
    }
    let mut b = String::from("<table><tr><th>#</th><th>When</th><th>By</th><th>Account</th><th>What</th><th></th></tr>");
    for e in log {
        let action = match (&e.reverted_by, e.undo.can_undo()) {
            (Some(by), _) => format!("undone by #{by}"),
            (None, true) => format!(
                "<form method=\"post\" action=\"/admin/revert\"><input type=\"hidden\" name=\"csrf\" value=\"{csrf}\"><input type=\"hidden\" name=\"back\" value=\"{back}\"><input type=\"hidden\" name=\"uin\" value=\"{uin}\"><input type=\"hidden\" name=\"id\" value=\"{}\"><button>Undo</button></form>",
                e.id
            ),
            (None, false) => String::new(),
        };
        let account = if e.target_uin == 0 { String::new() } else { format!("<a href=\"/admin/player?uin={0}\">{0}</a>", e.target_uin) };
        b.push_str(&format!("<tr><td>{}</td><td>{}</td><td>{}</td><td>{account}</td><td>{}</td><td>{action}</td></tr>", e.id, when(e.at), esc(&e.actor), esc(&e.summary)));
    }
    b.push_str("</table>");
    b
}

fn forbidden() -> Response {
    page(403, "Not available", "<p>This page is not open to your address. The server's operator can change that under <code>[web]</code> in server.toml.</p>")
}

fn page(status: u16, title: &str, body: &str) -> Response {
    Response::html(
        status,
        format!(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
             <title>{t} - Assault Fire</title><style>\
             body{{font-family:system-ui,sans-serif;max-width:60rem;margin:2rem auto;padding:0 1rem;color:#222}}\
             table{{border-collapse:collapse;margin:.5rem 0}}th,td{{border:1px solid #ccc;padding:.3rem .5rem;text-align:left;font-size:.9rem}}\
             input{{padding:.3rem}}button{{padding:.3rem .7rem}}.err{{color:#a00}}.ok{{color:#060}}.note{{background:#eef;padding:.5rem}}\
             </style></head><body><h1>{t}</h1>{body}</body></html>",
            t = esc(title)
        ),
    )
}

fn register_page(user: &str, error: &str, done: &str) -> Response {
    let mut b = String::new();
    if !done.is_empty() {
        b.push_str(&format!("<p class=\"ok\">{done}</p>"));
    }
    if !error.is_empty() {
        b.push_str(&format!("<p class=\"err\">{}</p>", esc(error)));
    }
    b.push_str(&format!(
        "<form method=\"post\" action=\"/register\">\
         <p><label>Login name<br><input name=\"username\" value=\"{}\" required minlength=\"3\" maxlength=\"24\" autocomplete=\"username\"></label><br><small>3-24 letters, digits, '.', '_' or '-'</small></p>\
         <p><label>Password<br><input type=\"password\" name=\"password\" required minlength=\"8\" maxlength=\"72\" autocomplete=\"new-password\"></label><br><small>8-72 characters</small></p>\
         <p><label>Password again<br><input type=\"password\" name=\"confirm_password\" required minlength=\"8\" maxlength=\"72\" autocomplete=\"new-password\"></label></p>\
         <p><button>Create account</button></p></form>",
        esc(user)
    ));
    page(if error.is_empty() { 200 } else { 400 }, "Create a game account", &b)
}

fn login_page(error: &str) -> Response {
    let e = if error.is_empty() { String::new() } else { format!("<p class=\"err\">{}</p>", esc(error)) };
    page(
        200,
        "Admin panel",
        &format!(
            "{e}<form method=\"post\" action=\"/admin/login\"><p><label>Admin password<br><input type=\"password\" name=\"password\" required autocomplete=\"current-password\"></label></p><p><button>Sign in</button></p></form>"
        ),
    )
}

fn handle(web: &Web, mut stream: TcpStream, peer: SocketAddr) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let resp = match read_request(&mut stream) {
        Ok(req) => web.respond(&req, peer.ip()),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => page(413, "Too large", "<p>The request is too large.</p>"),
        Err(_) => return,
    };
    let _ = write_response(&mut stream, &resp);
}

/// Bind the web listener: 127.0.0.1 when every part is `local`, all addresses otherwise.
pub fn bind(cfg: &WebConfig) -> io::Result<TcpListener> {
    TcpListener::bind((cfg.bind(), cfg.port))
}

/// Serve the web site on `listener` in a background thread.
pub fn spawn(web: Arc<Web>, listener: TcpListener) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(stream) = conn else { continue };
            let Ok(peer) = stream.peer_addr() else { continue };
            let web = Arc::clone(&web);
            std::thread::spawn(move || handle(&web, stream, peer));
        }
    })
}

/// Loopback address for logs and tests.
pub fn loopback() -> IpAddr {
    IpAddr::V4(Ipv4Addr::LOCALHOST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ZoneService;
    use af_net::client::generate_pem;

    struct Dir(std::path::PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    fn web(extra: &str, admin: Option<&str>) -> (Arc<Web>, Dir) {
        let dir = std::env::temp_dir().join(format!("af-web-{}-{}", std::process::id(), token()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("key.pem"), generate_pem()).unwrap();
        let toml = format!(
            "[game]\nverify_protocol = \"off\"\n[server]\ndatabase = '{}'\nprivate_key = '{}'\n{extra}",
            dir.join("db.sqlite3").display(),
            dir.join("key.pem").display()
        );
        let cfg = af_config::ServerToml::parse(&toml).unwrap();
        let webcfg = cfg.web.clone();
        let catalog = af_catalog::Catalog::from_plaintext(crate::tests::ITEMS, crate::tests::COMMS).unwrap();
        let zone = ZoneService::new(cfg, catalog, af_store::Store::in_memory().unwrap());
        let shared = Shared::open(zone).unwrap();
        shared.sessions.lock().unwrap().pbkdf2_iterations = 1000;
        (Web::new(shared, webcfg, admin.map(str::to_string)), Dir(dir))
    }

    fn get(path: &str) -> Request {
        let (p, q) = path.split_once('?').unwrap_or((path, ""));
        Request { method: "GET".into(), path: p.into(), query: parse_urlencoded(q), ..Default::default() }
    }

    fn post(path: &str, body: &str, cookie: Option<&str>) -> Request {
        let mut r = Request { method: "POST".into(), path: path.into(), body: body.as_bytes().to_vec(), ..Default::default() };
        if let Some(c) = cookie {
            r.headers.push(("Cookie".into(), format!("{COOKIE}={c}")));
        }
        r
    }

    fn lan() -> IpAddr {
        "192.168.1.20".parse().unwrap()
    }

    fn internet() -> IpAddr {
        "203.0.113.7".parse().unwrap()
    }

    #[test]
    fn access_levels() {
        let v6local: IpAddr = "::1".parse().unwrap();
        let mapped: IpAddr = "::ffff:192.168.0.5".parse().unwrap();
        let ula: IpAddr = "fd00::1".parse().unwrap();
        assert!(allowed(loopback(), WebAccess::Local) && allowed(v6local, WebAccess::Local));
        assert!(!allowed(lan(), WebAccess::Local) && !allowed(internet(), WebAccess::Local));
        assert!(allowed(lan(), WebAccess::Lan) && allowed(mapped, WebAccess::Lan) && allowed(ula, WebAccess::Lan));
        assert!(allowed("10.1.2.3".parse().unwrap(), WebAccess::Lan) && allowed("172.20.0.1".parse().unwrap(), WebAccess::Lan));
        assert!(!allowed(internet(), WebAccess::Lan) && !allowed("172.32.0.1".parse().unwrap(), WebAccess::Lan));
        assert!(allowed(internet(), WebAccess::Any));
    }

    #[test]
    fn decoding() {
        assert_eq!(url_decode("a+b%21%zz%4"), "a b!%zz%4");
        assert_eq!(parse_urlencoded("username=Ana&password=p%26ss&x"), [("username".into(), "Ana".into()), ("password".into(), "p&ss".into()), ("x".into(), String::new())]);
        assert_eq!(url_decode(&url_encode("Not created: \"a b\" & c")), "Not created: \"a b\" & c");
        assert_eq!(esc("<a href=\"x\">'&"), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;");
    }

    #[test]
    fn reads_a_request_with_a_body() {
        let raw = b"POST /register?x=1 HTTP/1.1\r\nHost: a\r\nContent-Length: 11\r\nCookie: a=1; af_admin=tok\r\n\r\nusername=Bo";
        let r = read_request(&mut &raw[..]).unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str(), r.query_value("x")), ("POST", "/register", Some("1")));
        assert_eq!(r.cookie(COOKIE).as_deref(), Some("tok"));
        assert_eq!(r.form(), [("username".to_string(), "Bo".to_string())]);
        let big = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1);
        assert!(read_request(&mut big.as_bytes()).is_err());
    }

    #[test]
    fn registration_creates_an_account_that_can_log_in_and_is_rate_limited() {
        let (w, _d) = web("[web]\nregistrations_per_ip_per_hour = 2\n", None);
        assert_eq!(w.respond(&get("/register"), loopback()).status, 200);
        let mismatch = w.respond(&post("/register", "username=Ana&password=secret123&confirm_password=secret124", None), loopback());
        assert_eq!(mismatch.status, 400);
        let ok = w.respond(&post("/register", "username=Ana&password=secret123&confirm_password=secret123", None), loopback());
        assert_eq!(ok.status, 200, "{}", ok.body);
        assert!(ok.body.contains("is ready"));
        let token = af_net::sessions::ap_token("secret123");
        let acc = w.sessions().verify_ap_credential("ana", &token).unwrap().expect("launcher login works");
        assert_eq!(acc.username, "Ana");
        let taken = w.respond(&post("/register", "username=ana&password=secret123&confirm_password=secret123", None), loopback());
        assert!(taken.body.contains("taken"));
        assert!(w.respond(&post("/register", "username=Ben&password=secret123&confirm_password=secret123", None), loopback()).body.contains("is ready"));
        let limited = w.respond(&post("/register", "username=Cy&password=secret123&confirm_password=secret123", None), loopback());
        assert_eq!(limited.status, 429);
        assert!(!w.sessions().account_exists("Cy").unwrap());
    }

    #[test]
    fn local_is_the_default_and_outside_visitors_are_refused() {
        let (w, _d) = web("", Some("a-long-admin-password"));
        assert_eq!(w.cfg.bind(), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(w.respond(&get("/register"), lan()).status, 403);
        assert_eq!(w.respond(&get("/admin"), internet()).status, 403);
        assert_eq!(w.respond(&post("/register", "username=Ana&password=secret123&confirm_password=secret123", None), internet()).status, 403);
        assert!(!w.sessions().account_exists("Ana").unwrap());

        let (w, _d) = web("[web]\nregistration_access = \"any\"\nadmin_access = \"lan\"\n", Some("a-long-admin-password"));
        assert_eq!(w.cfg.bind(), IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        assert_eq!(w.respond(&get("/register"), internet()).status, 200);
        assert_eq!(w.respond(&get("/admin"), lan()).status, 200);
        assert_eq!(w.respond(&get("/admin"), internet()).status, 403);
    }

    #[test]
    fn registration_can_be_turned_off_and_admin_needs_a_password() {
        let (w, _d) = web("[web]\nregistration = false\n", None);
        assert_eq!(w.respond(&get("/register"), loopback()).status, 404);
        let r = w.respond(&get("/admin"), loopback());
        assert_eq!(r.status, 404);
        assert!(r.body.contains("admin_password"));
        assert!(af_config::ServerToml::parse("[web]\nadmin_password = \"short\"\n").is_err());
    }

    fn sign_in(w: &Web) -> (String, String) {
        let r = w.respond(&post("/admin/login", "password=a-long-admin-password", None), loopback());
        assert_eq!(r.status, 303);
        let cookie = r.headers.iter().find(|(k, _)| k == "Set-Cookie").unwrap().1.clone();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
        let tok = cookie.split(';').next().unwrap().split_once('=').unwrap().1.to_string();
        let csrf = w.state().admins.get(&tok).unwrap().csrf.clone();
        (tok, csrf)
    }

    #[test]
    fn admin_signs_in_manages_accounts_and_needs_the_form_token() {
        let (w, _d) = web("", Some("a-long-admin-password"));
        assert!(w.respond(&get("/admin"), loopback()).body.contains("Admin password"));
        assert_eq!(w.respond(&post("/admin/login", "password=wrong", None), loopback()).status, 401);
        let (tok, csrf) = sign_in(&w);

        let made = w.respond(&post("/admin/accounts/create", &format!("csrf={csrf}&username=Dana&password=first-pass"), Some(&tok)), loopback());
        assert_eq!(made.status, 303);
        let uin = w.sessions().list_accounts("dana", 10).unwrap()[0].uin;

        let dash = w.respond(&Request { headers: vec![("Cookie".into(), format!("{COOKIE}={tok}"))], ..get("/admin?q=dan") }, loopback());
        assert_eq!(dash.status, 200);
        assert!(dash.body.contains("Dana") && dash.body.contains("Online now"));

        // No form token: refused, nothing changes.
        let forged = w.respond(&post("/admin/accounts/status", &format!("uin={uin}&active=0"), Some(&tok)), loopback());
        assert_eq!(forged.status, 403);
        assert_eq!(w.sessions().list_accounts("dana", 1).unwrap()[0].status, "active");

        w.respond(&post("/admin/accounts/status", &format!("csrf={csrf}&uin={uin}&active=0"), Some(&tok)), loopback());
        let first = af_net::sessions::ap_token("first-pass");
        assert!(w.sessions().verify_ap_credential("Dana", &first).unwrap().is_none(), "disabled account cannot log in");
        w.respond(&post("/admin/accounts/status", &format!("csrf={csrf}&uin={uin}&active=1"), Some(&tok)), loopback());
        assert!(w.sessions().verify_ap_credential("Dana", &first).unwrap().is_some());

        w.respond(&post("/admin/accounts/password", &format!("csrf={csrf}&uin={uin}&password=second-pass"), Some(&tok)), loopback());
        assert!(w.sessions().verify_ap_credential("Dana", &first).unwrap().is_none());
        assert!(w.sessions().verify_ap_credential("Dana", &af_net::sessions::ap_token("second-pass")).unwrap().is_some());

        let out = w.respond(&post("/admin/logout", &format!("csrf={csrf}"), Some(&tok)), loopback());
        assert_eq!(out.status, 303);
        assert!(w.respond(&Request { headers: vec![("Cookie".into(), format!("{COOKIE}={tok}"))], ..get("/admin") }, loopback()).body.contains("Admin password"));
    }

    #[test]
    fn admin_edits_wallets_items_gifts_and_undoes_them() {
        let (w, _d) = web("", Some("a-long-admin-password"));
        let (tok, csrf) = sign_in(&w);
        let ok = |path: &str, body: &str| {
            let r = w.respond(&post(path, &format!("csrf={csrf}&back=player&{body}"), Some(&tok)), loopback());
            assert_eq!(r.status, 303, "{path}");
            let loc = r.headers.iter().find(|(k, _)| k == "Location").unwrap().1.clone();
            url_decode(loc.split("msg=").nth(1).unwrap_or(""))
        };
        let acc = w.sessions().create_account("Ana", "first-pass").unwrap();
        let uin = acc.uin;
        // The player enters the game once, then leaves.
        w.zone().open_session(uin).unwrap();
        let start = w.zone().store.load_player(uin).unwrap().unwrap();

        let page = w.respond(&Request { headers: vec![("Cookie".into(), format!("{COOKIE}={tok}"))], ..get(&format!("/admin/player?uin={uin}")) }, loopback());
        assert_eq!(page.status, 200);
        assert!(page.body.contains("AK47-R - 3 day(s)") && page.body.contains("Save wallet"));

        // Wallet.
        let m = ok("/admin/wallet", &format!("uin={uin}&ap=500&gp=1000&mp=7"));
        assert!(m.contains("AP 500, GP 1000, MP 7"), "{m}");
        assert_eq!(w.zone().store.load_player(uin).unwrap().unwrap().wallet, af_game::Wallet { ap: 500, gp: 1000, mp: 7 });
        assert!(ok("/admin/wallet", &format!("uin={uin}&ap=-1&gp=0&mp=0")).contains("not changed"));

        // Items: add, remove.
        assert!(ok("/admin/items/add", &format!("uin={uin}&commodity=200002:1")).contains("AK47-R (7 day(s))"));
        let st = w.zone().store.load_player(uin).unwrap().unwrap();
        let ak = st.props.iter().find(|p| p.item_id == 100002 && !start.props.iter().any(|q| q.gid == p.gid)).unwrap().clone();
        assert_eq!(ak.avail_hours, 168);
        assert!(ok("/admin/items/remove", &format!("uin={uin}&gid={}", st.current_role_gid)).contains("switch to another"));
        assert!(ok("/admin/items/remove", &format!("uin={uin}&gid={}", ak.gid)).contains("Removed AK47-R"));
        assert!(w.zone().store.load_player(uin).unwrap().unwrap().prop(ak.gid).is_none());

        // Gift: works online too.
        w.zone().online.insert(uin);
        assert!(ok("/admin/wallet", &format!("uin={uin}&ap=1&gp=1&mp=1")).contains("in the game now"));
        assert!(ok("/admin/gift", &format!("uin={uin}&commodity=200001&from=GM+Team")).contains("from \"GM Team\""));
        let gifts = w.zone().store.player_gifts(uin).unwrap();
        assert_eq!((gifts.len(), gifts[0].payer_nickname.as_str(), gifts[0].item_ids.clone()), (1, "GM Team", vec![100001]));
        w.zone().online.remove(&uin);

        // Activity log, newest first: gift, remove, add, wallet.
        let log = w.zone().store.admin_log(uin, 10).unwrap();
        let actions: Vec<&str> = log.iter().map(|e| e.action.as_str()).collect();
        assert_eq!(actions, ["gift", "items", "items", "wallet"]);
        let logpage = w.respond(&Request { headers: vec![("Cookie".into(), format!("{COOKIE}={tok}"))], ..get("/admin/log") }, loopback());
        assert!(logpage.body.contains("GM Team") && logpage.body.contains("Undo"));

        // Undo each, newest first.
        for e in &log {
            let m = ok("/admin/revert", &format!("uin={uin}&id={}", e.id));
            assert!(m.starts_with(&format!("Undid #{}", e.id)), "{m}");
        }
        let end = w.zone().store.load_player(uin).unwrap().unwrap();
        assert_eq!(end.wallet, start.wallet);
        assert!(end.prop(ak.gid).is_none(), "the added item is gone again");
        assert!(w.zone().store.player_gifts(uin).unwrap().is_empty());
        assert!(ok("/admin/revert", &format!("uin={uin}&id={}", log[0].id)).contains("already undone"));
        // Each undo is itself logged and can't be undone.
        assert_eq!(w.zone().store.admin_log(uin, 20).unwrap().iter().filter(|e| e.action == "undo").count(), 4);
    }

    #[test]
    fn undo_refuses_when_things_changed_since() {
        let (w, _d) = web("", Some("a-long-admin-password"));
        let (tok, csrf) = sign_in(&w);
        let send = |path: &str, body: &str| {
            let r = w.respond(&post(path, &format!("csrf={csrf}&{body}"), Some(&tok)), loopback());
            url_decode(r.headers.iter().find(|(k, _)| k == "Location").unwrap().1.split("msg=").nth(1).unwrap_or(""))
        };
        let uin = w.sessions().create_account("Bob", "first-pass").unwrap().uin;
        w.zone().open_session(uin).unwrap();
        send("/admin/wallet", &format!("uin={uin}&ap=10&gp=10&mp=10"));
        // The player then spends money in the game.
        let mut st = w.zone().store.load_player(uin).unwrap().unwrap();
        st.wallet.gp = 4;
        w.zone().store.save_player(&st, &[], "test").unwrap();
        let id = w.zone().store.admin_log(uin, 1).unwrap()[0].id;
        assert!(send("/admin/revert", &format!("id={id}")).contains("wallet has changed since"));

        // A claimed gift can't be taken back.
        send("/admin/gift", &format!("uin={uin}&commodity=200001"));
        let gift = w.zone().store.player_gifts(uin).unwrap()[0].id;
        let st = w.zone().store.load_player(uin).unwrap().unwrap();
        assert!(w.zone().store.claim_gift(&st, gift).unwrap());
        let id = w.zone().store.admin_log(uin, 1).unwrap()[0].id;
        assert!(send("/admin/revert", &format!("id={id}")).contains("already claimed"));

        // A new password can't be undone.
        send("/admin/accounts/password", &format!("uin={uin}&password=second-pass"));
        let e = &w.zone().store.admin_log(uin, 1).unwrap()[0];
        assert!(!e.undo.can_undo());

        // Registrations are logged, and undoing one turns the account's logins off.
        let reg = w.respond(&post("/register", "username=Cyd&password=cy-password&confirm_password=cy-password", None), loopback());
        assert_eq!(reg.status, 200);
        let cy = w.sessions().list_accounts("cyd", 1).unwrap()[0].uin;
        let id = w.zone().store.admin_log(cy, 1).unwrap()[0].id;
        assert!(send("/admin/revert", &format!("id={id}")).contains("logins are turned off"));
        assert_eq!(w.sessions().account_active(cy).unwrap(), Some(false));
    }

    #[test]
    fn wrong_admin_passwords_lock_the_address_out() {
        let (w, _d) = web("", Some("a-long-admin-password"));
        for _ in 0..LOGIN_FAILURES {
            assert_eq!(w.respond(&post("/admin/login", "password=nope", None), loopback()).status, 401);
        }
        assert_eq!(w.respond(&post("/admin/login", "password=a-long-admin-password", None), loopback()).status, 429);
    }

    #[test]
    fn serves_over_a_real_socket() {
        let (w, _d) = web("", None);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        spawn(w, listener);
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(b"GET /register HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(out.contains("Content-Security-Policy") && out.contains("Create a game account"));
    }
}
