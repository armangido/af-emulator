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

use crate::net::Shared;

const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 16 * 1024;
const ADMIN_SESSION: Duration = Duration::from_secs(8 * 3600);
const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);
const LOGIN_FAILURES: usize = 5;
const COOKIE: &str = "af_admin";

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
        let msg = match path {
            "/admin/logout" => {
                self.state().admins.remove(token);
                return Response::redirect("/admin").with_header("Set-Cookie", format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/admin; Max-Age=0"));
            }
            "/admin/accounts/create" => match self.sessions().create_account(field(form, "username").trim(), field(form, "password")) {
                Ok(a) => format!("Created {} (UIN {}).", a.username, a.uin),
                Err(e) => format!("Not created: {e}"),
            },
            "/admin/accounts/password" => match self.sessions().set_password(uin, field(form, "password")) {
                Ok(true) => format!("New password set for UIN {uin}."),
                Ok(false) => format!("No account with UIN {uin}."),
                Err(e) => format!("Password not changed: {e}"),
            },
            "/admin/accounts/status" => {
                let active = field(form, "active") == "1";
                match self.sessions().set_account_status(uin, active) {
                    Ok(true) if active => format!("UIN {uin} can log in again."),
                    Ok(true) => format!("UIN {uin} can no longer log in. A player who is in the game now stays connected until they leave."),
                    Ok(false) => format!("No account with UIN {uin}."),
                    Err(e) => format!("Not changed: {e}"),
                }
            }
            _ => return page(404, "Admin panel", "<p>Not found.</p>"),
        };
        eprintln!("[af-server] WEB admin ({peer}): {msg}");
        Response::redirect(&format!("/admin?msg={}", url_encode(&msg)))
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
             <table><tr><th>UIN</th><th>Login</th><th>Character</th><th>Status</th><th>Created</th><th>Last login</th><th>Registered from</th><th>Logins</th><th>New password</th></tr>",
            esc(&search)
        ));
        for a in &accounts {
            let active = a.status == "active";
            b.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>\
                 <td><form method=\"post\" action=\"/admin/accounts/status\">{hidden}<input type=\"hidden\" name=\"uin\" value=\"{}\"><input type=\"hidden\" name=\"active\" value=\"{}\"><button>{}</button></form></td>\
                 <td><form method=\"post\" action=\"/admin/accounts/password\">{hidden}<input type=\"hidden\" name=\"uin\" value=\"{}\"><input name=\"password\" type=\"password\" required minlength=\"8\" maxlength=\"72\" autocomplete=\"new-password\"> <button>Set</button></form></td></tr>",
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
