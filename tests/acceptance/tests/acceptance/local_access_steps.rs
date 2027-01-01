//! Steps of `local_access.feature` (spec 002 T116; Story 6). They run on the public functions of
//! meep-web as the program uses them: `bind_fresh`, `Session::generate`, `Exchange::begin`,
//! `write_launch_page`, `guarded` and `serve`. The only page behind the guard is a stand-in (T161
//! builds the real ones). Requests are raw HTTP over a real socket on a loopback address, so a
//! missing or repeated `Host`, an absolute-form target and the like can be sent. Synthetic values
//! only; the names of "another site" are in the reserved `.test` domain.

use super::Computer;
use axum::Router;
use axum::routing::get;
use cucumber::{given, then, when};
use meep_storage::lock::{self, LockOutcome, StoreLock};
use meep_web::address::bind_fresh;
use meep_web::launch::Exchange;
use meep_web::launch_page::write_launch_page;
use meep_web::server::{guarded, serve};
use meep_web::session::Session;
use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tempfile::TempDir;
use tokio::runtime::{Builder, Runtime};

/// The body of the stand-in page, so that a step can tell Meep's page from anyone else's answer.
const PAGE_MARKER: &str = "meep-acceptance-stand-in-page";
/// How long a connect or a read may take before it counts as no answer.
const TIMEOUT: Duration = Duration::from_secs(10);
/// A name in the reserved `.test` domain, for "another site".
const OTHER_SITE: &str = "other-site.test";
/// The four headers of every response (contracts/local-access.md, "Responses").
const SECURITY_HEADERS: [(&str, &str); 4] = [
    ("cache-control", "no-store"),
    ("x-content-type-options", "nosniff"),
    (
        "content-security-policy",
        "default-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'",
    ),
    ("referrer-policy", "same-origin"),
];
/// The owner's page on keeping records safe, read for its statements.
const KEEPING_RECORDS_SAFE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/keeping-records-safe.md"
);

/// One request: the request line, the header lines and a form body.
#[derive(Clone)]
struct Ask {
    request_line: String,
    lines: Vec<String>,
    body: String,
}

impl Ask {
    fn new(method: &str, target: &str) -> Ask {
        Ask {
            request_line: format!("{method} {target} HTTP/1.1"),
            lines: Vec::new(),
            body: String::new(),
        }
    }

    fn line(mut self, line: impl Into<String>) -> Ask {
        self.lines.push(line.into());
        self
    }

    /// Takes out every header line of this name.
    fn without(mut self, name: &str) -> Ask {
        let prefix = format!("{}:", name.to_ascii_lowercase());
        self.lines
            .retain(|line| !line.to_ascii_lowercase().starts_with(&prefix));
        self
    }

    fn form(mut self, body: impl Into<String>) -> Ask {
        self.body = body.into();
        self
    }

    fn raw(&self) -> Vec<u8> {
        let mut text = format!("{}\r\n", self.request_line);
        for line in &self.lines {
            text += line;
            text += "\r\n";
        }
        if !self.body.is_empty() {
            text += "Content-Type: application/x-www-form-urlencoded\r\n";
            text += &format!("Content-Length: {}\r\n", self.body.len());
        }
        text += "\r\n";
        text += &self.body;
        text.into_bytes()
    }
}

/// An answer as it came over the wire.
#[derive(Debug)]
struct Reply {
    status: u16,
    /// Names in lower case, in the order sent.
    headers: Vec<(String, String)>,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// Everything but the `Date` header, which the HTTP library adds with the current second.
    fn stable(&self) -> (u16, Vec<(String, String)>, String) {
        let mut headers: Vec<(String, String)> = self
            .headers
            .iter()
            .filter(|(n, _)| n != "date")
            .cloned()
            .collect();
        headers.sort();
        (self.status, headers, self.body.clone())
    }
}

fn parse(raw: &[u8]) -> Option<Reply> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    Some(Reply {
        status,
        headers,
        body: String::from_utf8_lossy(&raw[split + 4..]).into_owned(),
    })
}

/// Sends `ask` on a new connection and reads until the server closes it.
fn send(address: SocketAddrV4, ask: &Ask) -> io::Result<Reply> {
    let mut stream = TcpStream::connect_timeout(&SocketAddr::V4(address), TIMEOUT)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.write_all(&ask.raw())?;
    let mut received = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => received.extend_from_slice(&chunk[..n]),
            Err(error) if received.is_empty() => return Err(error),
            Err(_) => break,
        }
    }
    parse(&received).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no reply head"))
}

/// What the owner's browser holds after it has used the launch file.
struct Owner {
    /// `<name>=<value>` of the cookie, as a browser sends it back.
    cookie: String,
    /// The whole `Set-Cookie` value.
    set_cookie: String,
    /// The address the page after the exchange moves on to.
    follow: String,
}

/// One running Meep: its server, and what the launch file carries.
struct Running {
    /// Ends the server when it is dropped, before the folders go.
    _runtime: Runtime,
    address: SocketAddrV4,
    launch_path: String,
    token: String,
    file: PathBuf,
    store: PathBuf,
    /// How many changes reached the stand-in page.
    changes: Arc<AtomicUsize>,
    _lock: StoreLock,
    _root: TempDir,
}

/// The value of `data-<name>="..."` in the launch file's script element.
fn attribute(page: &str, name: &str) -> String {
    let opening = format!("{name}=\"");
    let start = page
        .find(&opening)
        .unwrap_or_else(|| panic!("{name} in the launch file"))
        + opening.len();
    let end = start + page[start..].find('"').expect("the end of the value");
    page[start..end].to_string()
}

/// The one stand-in page: GET and POST on `/`, counting the POSTs that reach it.
fn stand_in_pages(changes: Arc<AtomicUsize>) -> Router {
    Router::new().route(
        "/",
        get(|| async { PAGE_MARKER }).post(move || {
            let changes = Arc::clone(&changes);
            async move {
                changes.fetch_add(1, Ordering::SeqCst);
                PAGE_MARKER
            }
        }),
    )
}

impl Running {
    fn launch() -> Running {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("a runtime");
        let root = tempfile::tempdir().expect("temporary folder");
        let store = root.path().join("store");
        std::fs::create_dir(&store).expect("store folder");
        let LockOutcome::Acquired(lock) = lock::acquire(&store) else {
            panic!("the store lock was not taken");
        };
        let (listener, address) = runtime
            .block_on(bind_fresh(&mut HashSet::new()))
            .expect("a fresh loopback address");
        let session = Session::generate().expect("the system's random source");
        let (exchange, pass) = Exchange::begin().expect("the system's random source");
        let changes = Arc::new(AtomicUsize::new(0));
        let router = guarded(
            stand_in_pages(Arc::clone(&changes)),
            address,
            session,
            Arc::new(exchange),
        );
        drop(runtime.spawn(serve(listener, router)));
        let written = write_launch_page(&lock, &root.path().join("launch"), pass, address)
            .expect("the launch file");
        let file = written.file.path().to_path_buf();
        drop(written);
        let page = std::fs::read_to_string(&file).expect("the launch file");
        Running {
            _runtime: runtime,
            address,
            launch_path: attribute(&page, "data-path"),
            token: attribute(&page, "data-token"),
            file,
            store,
            changes,
            _lock: lock,
            _root: root,
        }
    }

    fn send(&self, ask: &Ask) -> Reply {
        send(self.address, ask).expect("an answer from Meep")
    }

    fn host_line(&self) -> String {
        format!("Host: {}", self.address)
    }

    fn origin(&self) -> String {
        format!("http://{}", self.address)
    }

    /// The launch file's form as Chrome and Edge send it, with `token` in it.
    fn exchange_ask(&self, token: &str) -> Ask {
        Ask::new("POST", &self.launch_path)
            .line(self.host_line())
            .line("Origin: null")
            .line("Sec-Fetch-Site: cross-site")
            .line("Connection: close")
            .form(format!("token={token}"))
    }

    /// A page request the owner's browser sends: the cookie, and the browser's own fetch metadata.
    fn owner_get(&self, owner: &Owner) -> Ask {
        Ask::new("GET", &owner.follow)
            .line(self.host_line())
            .line(format!("Cookie: {}", owner.cookie))
            .line("Sec-Fetch-Site: same-origin")
            .line("Connection: close")
    }

    /// A change request with the cookie and `form`; the caller adds the `Origin` lines.
    fn owner_post(&self, owner: &Owner, form: &str) -> Ask {
        Ask::new("POST", &owner.follow)
            .line(self.host_line())
            .line(format!("Cookie: {}", owner.cookie))
            .line("Connection: close")
            .form(form)
    }
}

/// What the scenario keeps from step to step.
#[derive(Default)]
pub struct LocalAccessWorld {
    meep: Option<Running>,
    owner: Option<Owner>,
    /// The answer to the last exchange the owner made.
    opened: Option<Reply>,
    /// The answers to the last batch of requests, each with what it was.
    attempts: Vec<(String, Reply)>,
    /// Names and origins the last batch claimed, which no refusal may repeat.
    claims: Vec<String>,
}

fn running(world: &LocalAccessWorld) -> &Running {
    world.meep.as_ref().expect("Meep's server is running")
}

fn both(world: &LocalAccessWorld) -> (&Running, &Owner) {
    (
        running(world),
        world.owner.as_ref().expect("the owner has Meep open"),
    )
}

/// Sends every request of the batch, in order, and keeps the answers.
fn send_all(world: &mut LocalAccessWorld, asks: Vec<(String, Ask)>) {
    let meep = world.meep.as_ref().expect("Meep's server is running");
    world.attempts = asks
        .into_iter()
        .map(|(label, ask)| {
            let reply = meep.send(&ask);
            (label, reply)
        })
        .collect();
}

/// The owner's browser uses the launch file: the token is posted, the cookie and the link come back.
fn open_launch_file(world: &mut LocalAccessWorld) {
    let meep = running(world);
    let reply = meep.send(&meep.exchange_ask(&meep.token));
    assert_eq!(reply.status, 200, "the launch file's exchange");
    let set_cookie = reply
        .header("set-cookie")
        .expect("a session cookie")
        .to_string();
    let cookie = set_cookie.split(';').next().unwrap_or_default().trim();
    let cookie = cookie.to_string();
    let marker = "content=\"0; url=";
    let at = reply
        .body
        .find(marker)
        .expect("a refresh of 0 seconds to a link")
        + marker.len();
    let follow = reply.body[at..]
        .split('"')
        .next()
        .expect("the link")
        .to_string();
    world.owner = Some(Owner {
        cookie,
        set_cookie,
        follow,
    });
    world.opened = Some(reply);
}

/// `secret` with its last digit changed: as near a miss as there is.
fn near_miss(secret: &str) -> String {
    let (start, last) = secret.split_at(secret.len() - 1);
    format!("{start}{}", if last == "0" { "1" } else { "0" })
}

/// A port that is not `port`.
fn another_port(port: u16) -> u16 {
    port.wrapping_add(1).max(1)
}

/// The next address of the 127 network.
fn neighbour(address: SocketAddrV4) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::from(u32::from(*address.ip()) ^ 1), address.port())
}

/// Whether Meep's page comes back from `at` for a request that Meep's own address would accept.
fn meep_answers_at(at: SocketAddrV4, ask: &Ask) -> bool {
    send(at, ask).is_ok_and(|reply| reply.body.contains(PAGE_MARKER))
}

// Given

#[given("Meep's server is running on its own address")]
fn servers_is_running(computer: &mut Computer) {
    computer.access.meep = Some(Running::launch());
}

#[given("the owner has Meep open in their browser")]
fn owner_has_meep_open(computer: &mut Computer) {
    open_launch_file(&mut computer.access);
}

#[given("the launch file is outside the store folder and readable by the owner's account only")]
fn launch_file_is_private(computer: &mut Computer) {
    let meep = running(&computer.access);
    assert!(
        !meep.file.starts_with(&meep.store),
        "the launch file is never under the store folder"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &std::path::Path| {
            std::fs::metadata(path)
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode(&meep.file), 0o600, "the launch file's mode");
        let folder = meep.file.parent().expect("the launch folder");
        assert_eq!(mode(folder), 0o700, "the launch folder's mode");
    }
}

// When: requests of other pages and programs

#[when("another web page sends Meep requests that would read data")]
fn other_page_reads(computer: &mut Computer) {
    let world = &mut *computer.access;
    let asks = {
        let (meep, owner) = both(world);
        let get = meep.owner_get(owner);
        vec![
            (
                "a page of another site, as the browser labels it".to_string(),
                get.clone()
                    .without("Sec-Fetch-Site")
                    .line("Sec-Fetch-Site: cross-site"),
            ),
            (
                "a page of another site, by its Origin".to_string(),
                get.clone().line(format!("Origin: http://{OTHER_SITE}")),
            ),
            (
                "a page with the origin null".to_string(),
                get.clone().line("Origin: null"),
            ),
            (
                "a page that is not sent the cookie".to_string(),
                get.without("Cookie"),
            ),
        ]
    };
    world.claims = vec![OTHER_SITE.to_string()];
    send_all(world, asks);
}

#[when("another web page sends Meep requests that would change data")]
fn other_page_changes(computer: &mut Computer) {
    let world = &mut *computer.access;
    let asks = {
        let (meep, owner) = both(world);
        let own_origin = meep.origin();
        let change = "note=changed";
        let made_up = format!("form_token={}&{change}", "0".repeat(64));
        vec![
            (
                "a change from another site".to_string(),
                meep.owner_post(owner, change)
                    .line(format!("Origin: http://{OTHER_SITE}"))
                    .line("Sec-Fetch-Site: cross-site"),
            ),
            (
                "a change from a page with the origin null".to_string(),
                meep.owner_post(owner, change)
                    .line("Origin: null")
                    .line("Sec-Fetch-Site: cross-site"),
            ),
            (
                "a change with no form token".to_string(),
                meep.owner_post(owner, change)
                    .line(format!("Origin: {own_origin}"))
                    .line("Sec-Fetch-Site: same-origin"),
            ),
            (
                "a change with a made-up form token".to_string(),
                meep.owner_post(owner, &made_up)
                    .line(format!("Origin: {own_origin}"))
                    .line("Sec-Fetch-Site: same-origin"),
            ),
        ]
    };
    world.claims = vec![OTHER_SITE.to_string()];
    send_all(world, asks);
}

#[when("a request claims a name for Meep that is not the owner's local one")]
fn claims_a_name(computer: &mut Computer) {
    let world = &mut *computer.access;
    let asks = {
        let (meep, owner) = both(world);
        let at = meep.address;
        let port = at.port();
        let get = meep.owner_get(owner);
        let with_host = |host: String| get.clone().without("Host").line(format!("Host: {host}"));
        vec![
            (
                "the name localhost".to_string(),
                with_host(format!("localhost:{port}")),
            ),
            (
                "the address 127.0.0.1".to_string(),
                with_host(format!("127.0.0.1:{port}")),
            ),
            (
                "the IPv6 address ::1".to_string(),
                with_host(format!("[::1]:{port}")),
            ),
            (
                "a domain name".to_string(),
                with_host(OTHER_SITE.to_string()),
            ),
            (
                "a domain name with Meep's port".to_string(),
                with_host(format!("{OTHER_SITE}:{port}")),
            ),
            (
                "a neighbouring local address".to_string(),
                with_host(neighbour(at).to_string()),
            ),
            (
                "Meep's address on another port".to_string(),
                with_host(format!("{}:{}", at.ip(), another_port(port))),
            ),
            (
                "Meep's address without a port".to_string(),
                with_host(at.ip().to_string()),
            ),
            (
                "Meep's address with a dot after it".to_string(),
                with_host(format!("{}.:{port}", at.ip())),
            ),
            ("no Host at all".to_string(), get.clone().without("Host")),
            (
                "two Host lines".to_string(),
                get.clone().line(format!("Host: {OTHER_SITE}")),
            ),
            (
                "a request line that names another site".to_string(),
                Ask::new("GET", &format!("http://{OTHER_SITE}{}", owner.follow))
                    .line(meep.host_line())
                    .line(format!("Cookie: {}", owner.cookie))
                    .line("Sec-Fetch-Site: same-origin")
                    .line("Connection: close"),
            ),
        ]
    };
    world.claims = [OTHER_SITE, "localhost", "127.0.0.1", "[::1]"]
        .map(str::to_string)
        .to_vec();
    send_all(world, asks);
}

#[when("a request claims an origin that is not the owner's local one")]
fn claims_an_origin(computer: &mut Computer) {
    let world = &mut *computer.access;
    let asks = {
        let (meep, owner) = both(world);
        let at = meep.address;
        let port = at.port();
        let get = meep.owner_get(owner);
        let with_origin = |origin: String| get.clone().line(format!("Origin: {origin}"));
        vec![
            (
                "the origin localhost".to_string(),
                with_origin(format!("http://localhost:{port}")),
            ),
            (
                "the origin 127.0.0.1".to_string(),
                with_origin(format!("http://127.0.0.1:{port}")),
            ),
            (
                "another site".to_string(),
                with_origin(format!("http://{OTHER_SITE}")),
            ),
            (
                "the origin null".to_string(),
                with_origin("null".to_string()),
            ),
            (
                "Meep's address on another port".to_string(),
                with_origin(format!("http://{}:{}", at.ip(), another_port(port))),
            ),
            (
                "Meep's address over https".to_string(),
                with_origin(format!("https://{at}")),
            ),
            (
                "two Origin lines".to_string(),
                with_origin(meep.origin()).line(format!("Origin: {}", meep.origin())),
            ),
            (
                "a site of the same family".to_string(),
                get.clone()
                    .without("Sec-Fetch-Site")
                    .line("Sec-Fetch-Site: same-site"),
            ),
        ]
    };
    world.claims = [OTHER_SITE, "localhost", "127.0.0.1"]
        .map(str::to_string)
        .to_vec();
    send_all(world, asks);
}

#[when("a program of another account, that has not read the launch file, tries the port")]
fn stranger_tries_the_port(computer: &mut Computer) {
    let world = &mut *computer.access;
    let asks = {
        let meep = running(world);
        let plain = |target: &str| {
            Ask::new("GET", target)
                .line(meep.host_line())
                .line("Connection: close")
        };
        vec![
            ("a request with no cookie".to_string(), plain("/")),
            (
                "a guess at the session address".to_string(),
                plain(&format!("/{}/", "0".repeat(64))),
            ),
            (
                "the launch address with a wrong token".to_string(),
                meep.exchange_ask(&near_miss(&meep.token)),
            ),
            (
                "the launch address with an empty token".to_string(),
                meep.exchange_ask(""),
            ),
        ]
    };
    world.claims = Vec::new();
    send_all(world, asks);
}

#[when("a program replays the launch token the owner used")]
fn replays_the_token(computer: &mut Computer) {
    let world = &mut *computer.access;
    let asks = {
        let meep = running(world);
        vec![(
            "the token a second time".to_string(),
            meep.exchange_ask(&meep.token),
        )]
    };
    world.claims = Vec::new();
    send_all(world, asks);
}

#[when("a program that knows the session address but has not the owner's cookie asks for it")]
fn knows_the_address_only(computer: &mut Computer) {
    let world = &mut *computer.access;
    let asks = {
        let (meep, owner) = both(world);
        vec![(
            "the session address with no cookie".to_string(),
            meep.owner_get(owner).without("Cookie"),
        )]
    };
    world.claims = Vec::new();
    send_all(world, asks);
}

// When: the owner

#[when("the owner opens the launch file Meep wrote, as their browser does")]
fn owner_opens_launch_file(computer: &mut Computer) {
    open_launch_file(&mut computer.access);
}

#[when("the owner then opens the launch file")]
fn owner_then_opens_launch_file(computer: &mut Computer) {
    open_launch_file(&mut computer.access);
}

#[when("the owner's browser follows the link that page gave")]
fn owner_follows_link(computer: &mut Computer) {
    let world = &mut *computer.access;
    let asks = {
        let (meep, owner) = both(world);
        vec![("the link".to_string(), meep.owner_get(owner))]
    };
    send_all(world, asks);
}

#[when("the owner opens a second tab with the same cookie")]
fn owner_opens_second_tab(computer: &mut Computer) {
    let world = &mut *computer.access;
    let asks = {
        let (meep, owner) = both(world);
        // A tab the owner opened by typing the address: the browser says `none`.
        let tab = meep
            .owner_get(owner)
            .without("Sec-Fetch-Site")
            .line("Sec-Fetch-Site: none");
        vec![("the second tab".to_string(), tab)]
    };
    send_all(world, asks);
}

// Then: the listener

#[then("Meep listens on an address that only this machine can use")]
fn listens_only_here(computer: &mut Computer) {
    let address = running(&computer.access).address;
    let ip = *address.ip();
    assert_eq!(ip.octets()[0], 127, "an address of the 127 network");
    assert_ne!(ip, Ipv4Addr::LOCALHOST, "never 127.0.0.1");
    assert_ne!(
        ip,
        Ipv4Addr::new(127, 255, 255, 255),
        "never the broadcast address"
    );
    assert!(!ip.is_unspecified(), "never every address");
    assert_ne!(address.port(), 0, "a port the system gave");
}

#[then("Meep does not answer on the address 127.0.0.1")]
fn no_answer_on_localhost(computer: &mut Computer) {
    let (meep, owner) = both(&computer.access);
    let at = SocketAddrV4::new(Ipv4Addr::LOCALHOST, meep.address.port());
    assert!(!meep_answers_at(at, &meep.owner_get(owner)));
}

#[then("Meep does not answer on a neighbouring local address")]
fn no_answer_on_neighbour(computer: &mut Computer) {
    let (meep, owner) = both(&computer.access);
    assert!(!meep_answers_at(
        neighbour(meep.address),
        &meep.owner_get(owner)
    ));
}

// Then: the answers

fn assert_the_one_refusal(label: &str, reply: &Reply) {
    assert_eq!(reply.status, 403, "{label}: status");
    assert_eq!(
        reply.header("content-type"),
        Some("text/plain; charset=utf-8"),
        "{label}: content type"
    );
    assert_eq!(
        reply.header("connection"),
        Some("close"),
        "{label}: connection"
    );
    for (name, value) in SECURITY_HEADERS {
        assert_eq!(reply.header(name), Some(value), "{label}: {name}");
    }
    let forbidden = |name: &str| {
        name.starts_with("access-control-") || name == "set-cookie" || name == "location"
    };
    assert!(
        !reply.headers.iter().any(|(name, _)| forbidden(name)),
        "{label}: a CORS, cookie or redirect header"
    );
    assert!(!reply.body.contains(PAGE_MARKER), "{label}: Meep's page");
}

#[then("every one of these requests is refused")]
fn every_request_is_refused(computer: &mut Computer) {
    let attempts = &computer.access.attempts;
    assert!(!attempts.is_empty(), "a batch of requests was sent");
    for (label, reply) in attempts {
        assert_the_one_refusal(label, reply);
    }
}

#[then(expr = "every refusal says {string}")]
fn every_refusal_says(computer: &mut Computer, text: String) {
    for (label, reply) in &computer.access.attempts {
        assert_eq!(reply.body, text, "{label}");
    }
}

#[then("all these refusals are the same bytes")]
fn refusals_are_the_same(computer: &mut Computer) {
    let attempts = &computer.access.attempts;
    let (first_label, first) = attempts.first().expect("a batch of requests was sent");
    for (label, reply) in attempts {
        assert_eq!(
            reply.stable(),
            first.stable(),
            "{label} differs from {first_label}"
        );
    }
}

#[then("no refusal repeats a name or origin the request claimed")]
fn refusals_repeat_nothing(computer: &mut Computer) {
    let world = &computer.access;
    for (label, reply) in &world.attempts {
        for claim in &world.claims {
            let in_headers = reply.headers.iter().any(|(_, value)| value.contains(claim));
            assert!(
                !reply.body.contains(claim) && !in_headers,
                "{label}: the refusal repeats {claim}"
            );
        }
    }
}

#[then("no page of Meep was shown and nothing was changed")]
fn nothing_shown_nothing_changed(computer: &mut Computer) {
    let world = &computer.access;
    for (label, reply) in &world.attempts {
        assert!(!reply.body.contains(PAGE_MARKER), "{label}: Meep's page");
    }
    assert_eq!(running(world).changes.load(Ordering::SeqCst), 0, "changes");
}

#[then("the cookie Meep gave is kept from other sites and from scripts")]
fn cookie_is_kept_back(computer: &mut Computer) {
    let (_, owner) = both(&computer.access);
    let parts: Vec<String> = owner
        .set_cookie
        .split(';')
        .map(|part| part.trim().to_ascii_lowercase())
        .collect();
    for wanted in ["httponly", "samesite=strict", "secure"] {
        assert!(
            parts.iter().any(|p| p == wanted),
            "the cookie lacks {wanted}"
        );
    }
    let path = format!("path={}", owner.follow.to_ascii_lowercase());
    assert!(
        parts.contains(&path),
        "the cookie is for the session address only"
    );
    for unwanted in ["domain=", "expires=", "max-age="] {
        assert!(
            !parts.iter().any(|p| p.starts_with(unwanted)),
            "the cookie has {unwanted}"
        );
    }
}

#[then("Meep answers with a page that moves on by itself and not with a redirect")]
fn answers_with_a_moving_page(computer: &mut Computer) {
    let (_, owner) = both(&computer.access);
    let reply = computer
        .access
        .opened
        .as_ref()
        .expect("the exchange's answer");
    assert_eq!(reply.status, 200);
    assert!(reply.header("location").is_none(), "no redirect");
    assert!(
        reply
            .header("content-type")
            .is_some_and(|kind| kind.starts_with("text/html")),
        "a page"
    );
    assert!(reply.body.contains("http-equiv=\"refresh\""), "a refresh");
    assert!(
        reply.body.contains(&format!("href=\"{}\"", owner.follow)),
        "a link"
    );
    assert!(!reply.body.contains("<script"), "no script");
}

#[then("the answer asks for no name, password or code")]
fn asks_for_nothing(computer: &mut Computer) {
    let reply = computer
        .access
        .opened
        .as_ref()
        .expect("the exchange's answer");
    assert_ne!(reply.status, 401);
    assert!(reply.header("www-authenticate").is_none());
    let body = reply.body.to_ascii_lowercase();
    for sign in ["<form", "<input", "password"] {
        assert!(!body.contains(sign), "the answer holds {sign}");
    }
}

#[then("the answer carries Meep's four security headers")]
fn carries_security_headers(computer: &mut Computer) {
    let reply = computer
        .access
        .opened
        .as_ref()
        .expect("the exchange's answer");
    for (name, value) in SECURITY_HEADERS {
        assert_eq!(reply.header(name), Some(value), "{name}");
    }
}

#[then("the page opens")]
fn the_page_opens(computer: &mut Computer) {
    let (label, reply) = computer.access.attempts.last().expect("a request was sent");
    assert_eq!(reply.status, 200, "{label}");
    assert_eq!(reply.body, PAGE_MARKER, "{label}");
    assert!(reply.header("www-authenticate").is_none(), "{label}");
}

#[then("the owner gets in with the launch file")]
fn owner_gets_in(computer: &mut Computer) {
    let reply = computer
        .access
        .opened
        .as_ref()
        .expect("the exchange's answer");
    assert_eq!(reply.status, 200, "the attempts before used nothing up");
    assert!(reply.header("set-cookie").is_some());
}

// Then: the documentation

fn sentences_of_the_page() -> Vec<String> {
    let raw = std::fs::read_to_string(KEEPING_RECORDS_SAFE).expect("docs/keeping-records-safe.md");
    let mut text = String::new();
    let mut rest = raw.as_str();
    while let Some(start) = rest.find("<!--") {
        text.push_str(&rest[..start]);
        text.push(' ');
        rest = match rest[start..].find("-->") {
            Some(end) => &rest[start + end + 3..],
            None => "",
        };
    }
    text.push_str(rest);
    let plain = text.replace('*', "").replace('\u{2019}', "'");
    let words: Vec<&str> = plain.split_whitespace().collect();
    words
        .join(" ")
        .to_lowercase()
        .split(". ")
        .map(str::to_string)
        .collect()
}

/// Some sentence of the page holds every one of `terms`.
fn the_page_says(terms: &[&str]) {
    let found = sentences_of_the_page()
        .iter()
        .any(|sentence| terms.iter().all(|term| sentence.contains(term)));
    assert!(
        found,
        "docs/keeping-records-safe.md has no statement with {terms:?}"
    );
}

#[then(
    "the documentation says that anyone using the owner's computer account can see everything in Meep"
)]
fn docs_same_account_sees_everything(_computer: &mut Computer) {
    the_page_says(&["anyone", "your computer account", "see everything"]);
}

#[then("the documentation says that programs running under the owner's account can reach Meep")]
fn docs_programs_can_reach(_computer: &mut Computer) {
    the_page_says(&["programs", "your account", "reach meep"]);
}

#[then(
    "the documentation says that a one-time check at the opening keeps other computer accounts from connecting"
)]
fn docs_other_accounts_blocked(_computer: &mut Computer) {
    the_page_says(&["one-time check", "other computer accounts", "connecting"]);
}

#[then("the documentation says that Meep cannot protect against someone with administrator access")]
fn docs_administrator_out_of_scope(_computer: &mut Computer) {
    the_page_says(&["cannot protect", "administrator"]);
}
