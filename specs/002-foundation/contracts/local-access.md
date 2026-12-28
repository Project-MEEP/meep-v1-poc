# Contract: Local access rules

R5, FR-020, FR-021, FOUND-02, PLAN-25, SEC-05, D203 (option C, 2026-12-10). Meep is reachable only from the owner's own machine, with no sign-in in v1.0.

## Binding

Rewritten 2026-12-13 for the fresh address (owner decision D203, SHELL S1; `crates/meep-web/src/address.rs`).

- Every launch listens on a **fresh loopback address**: a random `127.x.y.z`, chosen evenly from 127.0.0.2 to 127.255.255.254 by rejection sampling from the system's random source, never twice in one run. Never `127.0.0.1`, never `127.255.255.255`, never `::1` (IPv6 is dropped by D203), never `0.0.0.0` or any other interface, so another machine on the network cannot connect (FR-020).
- The port is chosen by the operating system (port 0, ephemeral). After binding, the bound address is read back and its IP must be the one asked for; otherwise the listener is closed and the try counts as failed.
- Up to five fresh addresses are tried; then the start fails with an error. There is no fallback to `127.0.0.1` or any other address.
- The address is not printed for the owner: a typed address has no session cookie (T113 as amended by D203).
- macOS: Meep does not launch, and opens no listener, until option B is tested on a Mac (D203, question Q7). macOS answers only on `127.0.0.1` by default.
- The system random source is wired with S2 (`meep-web` names no random crate until question Q4 is answered); S1 takes the source as an argument.

## Accepted requests

Rewritten 2026-12-13 for the raw `Host` rule, proxy signs and the `Upgrade` and worker refusals (D203, SHELL S1; `crates/meep-web/src/guard.rs`). The checks run as one layer in front of every route and the router's fallback, before routing.

A request is accepted only if all of these hold; otherwise it gets **the one refusal** (below) with the owner-visible message `request-refused` (FR-021):

| Check | Rule |
|---|---|
| Host | Exactly one `Host` header, byte-equal to this launch's `<ip>:<port>`. Refused: `localhost`, `127.0.0.1`, `[::1]`, any other 127 address, the right IP with another port, no port, a trailing dot, a space inside, a missing `Host` (HTTP/1.0 included) and a repeated `Host`. This also blocks web pages that point a domain name at the address (DNS rebinding). |
| Request target | Origin-form only (a path starting with `/`). Absolute-form (`http://...` in the request line, which is what a client sends to a proxy), authority-form and asterisk-form are refused. |
| Proxy signs | Any `Via`, `Forwarded` or `X-Forwarded-*` header is refused (SHELL work order N2.1). |
| Upgrade and workers | Any `Upgrade` header (WebSocket and the rest) and any `Service-Worker` request header are refused (F8). |
| Expect | Any `Expect` header is refused. The HTTP library would answer `Expect: 100-continue` with `100 Continue` before the form is checked, and so show that the path and the cookie were right, or that the launch address was. |
| Origin and fetch metadata | On every route: if `Sec-Fetch-Site` is present it is `same-origin` or `none`; if `Origin` is present it equals exactly `http://<ip>:<port>` of this launch (`null` refused). A state-changing request (any method but GET and HEAD) without `Sec-Fetch-Site` must carry that exact `Origin`. A repeated `Origin` or `Sec-Fetch-Site` is refused. |
| HTTP/2 | Not served. The server speaks HTTP/1 only (axum's `http2` feature is off; the lock file has no `h2` crate). |
| Random part | Every page address of a launch starts with `/<random>/`, compared in full; `/<random>` without the slash after it is refused (F5). |
| Session cookie | Every request carries this launch's cookie; without it the request is refused (FR-052). Every cookie of the name is looked at, so one planted by another program does not keep the owner out. |
| Form token | A change (any method but GET and HEAD) carries this launch's form token in its body, whatever `Sec-Fetch-Site` says. The body is split at each `&`, and exactly one part must begin with the literal bytes `form_token=`, with the token as the rest of that part; nothing is decoded first. The `Content-Type` is not checked: a body of any type needs the token in this form. Today only the body counts, not the address and not a request header. A token in a request header is not built; adding it is a change of its own. |
| Form size and time | The body of a change has at most 16 KB and arrives within 10 seconds, counted for the whole body. |

The checks of the request head come first. Then the guard itself reads the body of a change, checks the form token and hands the page the bytes it has checked, so no page can leave the check out. The server takes only a router that has the guard in front of it (`crates/meep-web/src/server.rs`, `Guarded`). A GET or HEAD reaches its page with an empty body.

**What the guard does not catch:** a page that changes data on a GET or HEAD. The form token is asked for by the method, so a page must change data only on the other methods. A review of a new page looks for this.

**The one refusal:** status 403, the English text of `request-refused` (`text/plain; charset=utf-8`), the response headers below and `Connection: close` (the project's own choice, so that an HTTP/1.0 refusal and an HTTP/1.1 one carry the same headers). It is the same bytes for every cause, apart from the `Date` header the HTTP library adds and the version in the status line, which follows the request's. A refused HEAD has the same head and, as HTTP requires, no body, so a HEAD's refusal is compared with a HEAD's. Never a redirect; it never echoes the address, the `Host`, the path or any other request value, and no request value is logged.

Exactly one address is exempt from some of these checks, the launch address (`crates/meep-web/src/launch.rs`, SHELL S2 slice 7); the guard answers it itself, so no page is behind it. Nothing calls it yet: the program does not start the server. (History: until D203, 2026-12-10, the exchange was planned as a GET that redirects.)

**One narrow exemption (SEC-05, FR-052, owner decision T153, 2026-11-20):** the exchange route accepts a request that carries no cookie yet, may carry `Origin: null` (a page opened from a file) and may carry `Sec-Fetch-Site: cross-site`, because the launch file is a page opened from disk; for this route only, the cookie check, the `Origin: null` refusal and the `Sec-Fetch-Site: cross-site` refusal do not apply, while the `Host` check still does. It is POST only, with the token in the form, changes no data, accepts only a valid, unused, unexpired token, and answers with a page that moves on by itself to a clean URL (D203). No other route has this exemption.

How slice 7 builds it (`guard.rs`, `launch.rs`). The checks of `Host`, the request target, proxy signs, `Upgrade`, workers and `Expect` hold there as everywhere. `Expect` stays refused for the reason in the table, and a browser's form does not send it. In place of the page checks:
- **Address:** the whole path is `/<launch random>/`, compared in constant time, with nothing after it and no query, so a token in the address is refused.
- **Sender:** `Sec-Fetch-Site` may also be `cross-site` and `Origin` may also be `null`. Any other foreign value, a repeated header, and a request with neither header are refused. `Sec-Fetch-Mode` and `Sec-Fetch-Dest` are not looked at: they have been seen in Chrome and Edge only.
- **Form:** one `Content-Type`, `application/x-www-form-urlencoded`, compared without its parameters, because a script's form adds `;charset=UTF-8` and a form element's does not. The body is exactly `token=<token>`, within the size and time of every form (16 KB, 10 seconds).
- **Order:** the token is looked at last. A request that is refused uses nothing up.

**The start-up check (SEC-08, 2026-12-27; the check comes with SHELL S2 slice 8 and is not built yet, so today the address takes the exchange's form only):** the exchange route's address takes two POST forms, the check with a number and the exchange with the token. That the two share one address is an addition of the design review; a trial in Chrome and Edge has shown that it works (SEC-08, "Evidence"). The exemption above covers both forms. The session's random part and form token are not asked for either, because only the exchange issues them; the address has a random part of its own. The checks of `Host`, the request target, proxy signs, `Upgrade`, workers and any other foreign `Origin` stay. `OPTIONS`, every other method and every other form get the one refusal. After the exchange, or 60 seconds after launch on the monotonic clock, the check does too.

## Session token

Rewritten 2026-12-27 for SHELL S2 (D203: the cookie is limited to the random path part, and the cookie and the form token are each compared with Meep's own secret; `crates/meep-web/src/session.rs`).

- At start Meep creates a random 256-bit session secret kept only in memory, one each for the random part of the address, the cookie and the form token. They end with the program (D135-A).
- The cookie is `HttpOnly`, `SameSite=Strict`, `Secure` and `Path=/<random>/`, with no `Domain` and no end time. Tabs share it (FR-024). Meep serves plain http, but an address in 127.0.0.0/8 counts as trustworthy (W3C Secure Contexts, section 3.1). `Secure` stays part of the rule: a trial has shown that Chrome and Edge on Windows keep and send such a cookie on these addresses (2026-12-27, against a stand-in for Meep). Firefox, Linux and the real Meep come with SHELL S2 slice 11.
- The cookie and the form token are issued only through the launch-token exchange below, never to an ordinary page load. The exchange's answer sets the cookie; it does not hold the form token, because its page has no script that could keep one. The form token reaches the browser in the forms of the pages behind the cookie.
- Each is compared with Meep's own secret in constant time, never with the other: a made-up pair that matches is refused (F6).
- The token is not a sign-in and does not identify the owner. It only stops other web pages from making Meep act (FR-021).

## Launch token (FR-052, FOUND-11)

Changed with S2 (D203: the token travels in a form, the file is never under `store_dir`, and a wrong owner or mode stops the launch). Slice 6 built the file on disk and slice 7 the token and its exchange (`crates/meep-web/src/launch.rs`). Not built yet: what the file says (slice 8), and that Meep starts the browser, removes the file and stops (slice 10).

- Each launch creates a cryptographically random token, **one-time**, that **expires 60 seconds after launch**. It is never passed on a command line and never left in a URL. It is 256 bits from the system's random source; Meep keeps only its SHA-256 hash, and drops it at the exchange, or at the first look after the end. From 60 seconds on, by the monotonic clock, no exchange succeeds.
- **One winner:** the exchange and the end of the 60 seconds change the token's state under one lock. Two exchanges at once give one session, and after the end has been told no exchange succeeds.
- Meep writes a launch file readable only by the current operating-system user that redirects into Meep. Windows: under `%LOCALAPPDATA%\Meep`, which inherits the per-user permissions. Linux and macOS: a file with mode 0600 in a directory with mode 0700. Never a shared temporary folder.
- The server exchanges a valid, unused token for the cookie and answers with a page that moves on by itself to a clean URL (D203): status 200, a refresh of 0 seconds and a link, no script. It is never a redirect: the browser would withhold the `SameSite=Strict` cookie on it (SEC-08, "Evidence"). The cookie is the session credential afterwards. A request without a valid cookie is refused with `request-refused`.
- The file is deleted at once after the exchange. Without one it stays until Meep has closed the store, and goes as the last step before the lock is released (SEC-08); the token in it is dead from the 60 seconds on. Stale launch files are deleted at start-up.
- **Without an exchange (owner, 2026-12-27, SEC-08, not built yet)** Meep stops when the token runs out, on the monotonic clock, and releases the store. After an exchange it does not. A second start that meets a Meep still waiting for its exchange waits for it and then opens. Technical additions, confirmed by the owner as a whole on 2026-12-27 (SEC-08, "How a second start waits"): it takes a launch file that is at most 70 seconds old as the sign of such a Meep, without opening it, and can be wrong; it waits at most 70 seconds from its first look; without such a file it tries for 2 seconds; then it says that Meep may already be open. The lock alone says who holds the store.
- The token is never logged. This is not a sign-in (R5).
- **The session's random path part is a secret too:** at least 128 bits from the system's random source, new at every launch. Browsers do not separate cookies by port, so a program at the same address on another port would be sent the cookie if it was asked for that path (SEC-08, "Evidence"). The part is never logged, and neither are the request target and the `Referer` header that carry it, nor the launch address in them.
- **Start-up check (SEC-08, slices 7 and 8, not built yet).** Before it sends the token, the launch file sends Meep a fresh random number, without credentials, and checks the proof that comes back. The forms, sizes and lifetimes are in SEC-08, "Additions of the design review". Without a valid proof no token is sent: the launch file shows the text the owner chose (`owner-messages.md`, "Planned messages") and nothing it received. Until then nothing in the file can send the token, by script or by a click. A program that passes everything on to the real Meep does get a valid proof, and then the token; SEC-08 lists this and what else the check does not protect against.
- **JavaScript off at launch:** the launch file sends neither number nor token and shows its text for that case; Meep does not start. **JavaScript switched off later,** with Meep open: pages stay readable and forms are off (010:FR-040).
- Residual risk, stated in the documentation: the same operating-system account, and an administrator or root, can still reach Meep; other operating-system accounts are blocked at the port.

## Responses

Rewritten 2026-12-13 (D203 clause table, SHELL S1; `crates/meep-web/src/headers.rs`). Every response, refusals and the router's own errors included, and in particular every response that contains record data (FR-057), sends exactly:

| Header | Value |
|---|---|
| `Cache-Control` | `no-store` |
| `X-Content-Type-Options` | `nosniff` |
| `Content-Security-Policy` | `default-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'` |
| `Referrer-Policy` | `same-origin` |

They are set by the outermost layer, which replaces any value an inner route gave, so no route can omit or weaken them. No inline script and no inline style needing `unsafe-inline`. The server sends **no CORS headers** at all: there is no CORS layer, and the outer layer removes any `Access-Control-*` header (SEC-05). One exception comes with SHELL S2 slice 8 (SEC-08, not built yet): a valid proof, and no other answer of that route or any other, carries `Access-Control-Allow-Origin: null`, as its only CORS header. Templates escape output by default; `|safe` is forbidden by CI.

**Known exception (independent security review of S1, 2026-12-13, accepted):** the HTTP library's own answers to a request it cannot parse (for example a status 400 for a malformed request line; an HTTP/2 preface gets no answer, the connection is reset) are written before any route or layer runs and carry none of these headers; they carry no body and no record data.

## Not covered in v1.0 (FOUND-02, FOUND-11)

**Windows socket reuse (independent security review of S1, 2026-12-13, L4).** Before slice 9, Meep did not set `SO_EXCLUSIVEADDRUSE` (on Windows it now does, see "Known deviation" below; the text up to there describes the state before slice 9 and what the tables say about the default). On Windows 7 and later it was not needed to stop a second program taking Meep's address and port:
- Before slice 9, Meep's listener bound one specific address with no socket options set by Meep itself, and on Linux it still does. `tokio` 1.54.1 binds through `mio` 1.2.5, which sets `SO_REUSEADDR` on Unix only and deliberately not on Windows (its source cites the page below).
- Microsoft's tables for Windows Server 2003 and later ("Using SO_REUSEADDR and SO_EXCLUSIVEADDRUSE", enhanced socket security), row "first bind: default options, specific address": a second bind on the same specific address and port fails, for the same user and for a different user, with default options (`WSAEADDRINUSE`), with `SO_REUSEADDR` (`WSAEACCES`) and with `SO_EXCLUSIVEADDRUSE` (`WSAEADDRINUSE`). The row for a first bind with `SO_EXCLUSIVEADDRUSE` on a specific address gives the same results, so setting it would change nothing here.
- A bind on the wildcard address with Meep's port, with default options, succeeds under both rows, for the same user and for a different user. The page says of a first bind with `SO_EXCLUSIVEADDRUSE` on a specific address and a wildcard second bind: "the second bind call will succeed. In this particular case, the second caller is bound to all interfaces except the specific address to which the first caller is bound." (Microsoft Learn, https://learn.microsoft.com/en-us/windows/win32/winsock/using-so-reuseaddr-and-so-exclusiveaddruse, section "Enhanced Socket Security", read 2026-12-27.) So this holds with the option on and is documented: slice 11's test expects "allowed". The same page says a wildcard bind that itself sets `SO_EXCLUSIVEADDRUSE` fails while another process holds the port on a specific address; the test's plain wildcard bind does not set it. That requests to Meep's exact address reach Meep is still **observed on Windows 11 Pro build 26300**, not stated on the page.
- Observed on Windows 11 Pro build 26300 on 2026-12-13, same user: the second bind on the exact address was refused with `SO_REUSEADDR` (10013) and without it (10048); the wildcard bind was allowed, and every request to Meep's address reached Meep. `tests/binding.rs` asserts the plain second bind fails, on every system.
- The random address and the exact `Host` check do not provide this protection. The address can be seen in the system's list of ports in use, and the `Host` check runs inside Meep, which a program that took the address would bypass. The protection is the operating system's bind rule.
- Not tested yet: a bind by a second real account. It is a SHELL pass condition, planned on GitHub's Windows and Linux machines with S2.
- **Known deviation (reduced):** the same page says "All server applications must set SO_EXCLUSIVEADDRUSE". On Windows Meep now does (owner decision D-4, L4): `address.rs` creates the socket through `socket2` (safe code, Windows only), sets the option before the bind, reads it back, and returns no listener (`BindError::ExclusivePortNotSet`) if it cannot be set or does not read back as on. Linux has no such option and keeps the plain bind; macOS binds nothing (`UnsupportedPlatform`). `tests/binding.rs` (`the_listener_is_exclusive_on_windows`) reads the option back and shows that a second bind with `SO_REUSEADDR` on Meep's address and port is refused. Still to test: a bind by a **second real Windows account**, and, in the acceptance run (slice 11), that a plain wildcard bind after Meep's own is allowed with the option on, as the page above says, and that requests to Meep's address still reach Meep. On build 26300 the plain second bind was already refused without the option, so the read-back, not the refusal, is what shows the option is on.

Other operating-system accounts are blocked at the port by the launch-token exchange above. The same account, and administrator or root access, are out of scope. The documentation says anyone using the owner's operating-system account can see everything.

## Tests (FR-020, FR-021, SC-006)

Rewritten 2026-12-13 for SHELL S1 (D203); the launch token tests came with S2.

- Launch token (FR-052; `crates/meep-web/tests/launch_token.rs`, `src/launch.rs`): the way in from the exchange to the start page; the answer's page and every one of its headers by name; a reused, expired, missing or wrong token, and one of another launch, refused; the last millisecond accepted and the 60th second refused, on a clock the test sets; eight exchanges at once give one session; an exchange and the end of the time never both win; every other method, and a token in the URL, refused; the exemption on no other address, each part of it by itself; every other check at the launch address, `Expect` included; the content type with and without a parameter. A refusal is compared byte for byte and uses nothing up. For the logs, the test runs itself as a program of its own, which signs in, is refused and crashes: neither of its outputs holds the token, either random part, the cookie or the form token. That the clock is the monotonic one is a check of the source text.
- Binding (`crates/meep-web/tests/binding.rs`, `src/address.rs`): Meep listens on the picked `127.x.y.z` only, on an ephemeral port; `127.0.0.1` on Meep's port and the machine's network address do not reach Meep; two launches never share an address; a read-back mismatch is a failed try; after five failed tries the start fails with nothing bound and `127.0.0.1` never tried; another program listening on all addresses does not take Meep's requests; macOS returns the unsupported error. The address picker's range, no-repeat rule, rejection sampling and spread are unit tests with a fixed source.
- Requests (`crates/meep-web/tests/request_checks.rs`): every refusal case in the table above gets 403 and is byte-identical to one reference refusal; the accepted cases (each with this launch's random part and cookie, and a POST with its form token: a GET with the exact `Host` and neither `Origin` nor `Sec-Fetch-Site`, a GET with `Sec-Fetch-Site: none`, a POST with `Sec-Fetch-Site: same-origin` and the exact `Origin`, a POST with the exact `Origin` only) succeed; an HTTP/2 preface is not answered as HTTP/2; a change with `Sec-Fetch-Site: none` and no form token is refused.
- Session (`crates/meep-web/tests/session.rs`): the random part, the cookie and the form token, each wrong by one digit, missing or taken from another launch; a planted cookie; a made-up pair; the form's size and time limits; a form in chunks; every method on a page that says nothing about the token; dots and percent signs in the path; an `Expect` header; a second request sent right behind a refused one; the refusal byte for byte, a HEAD's compared with a HEAD's, and the same on every page's address; routes, a page's own fallback and HEAD behind the guard; the cookie's attributes; no secret in a `Debug` output. The tests read the secrets through the test-only feature `testing` (FOUND-07).
- Responses (`crates/meep-web/tests/response_headers.rs`): the four headers exactly, on an accepted response, a refusal and the router's own 404; no `Access-Control-*` header; an inner route cannot weaken them; the refusal has no `Location` and does not show the address, port or path.
- These are Rust integration tests that send raw HTTP/1.x over a real socket to a server bound with `bind_fresh` and dummy routes. Raw requests are needed because a missing or repeated `Host`, HTTP/1.0, an absolute-form target and an HTTP/2 preface cannot be sent through tower `oneshot`, and S1 adds no dependency; no browser is needed (SEC-05). Browser-level tests stay with spec 010.
- No egress (`crates/meep-web/tests/no_egress.rs`): no crate in the `deny.toml` ban list is in `Cargo.lock` (FR-027). The check that Meep makes no outbound connection when started comes with S2, when `main` starts the server.
- Start-up check (SEC-08). None of these tests exists yet. The owner's answer asks for proof that the check works; the list, and that slice 8 is accepted only when it holds, are additions of the design review.
  - **CORS:** a valid proof has exactly one `Access-Control-*` header, `Access-Control-Allow-Origin: null`, so none that allows credentials. Every other response has no CORS header at all: the exchange's answer, this route's refusals, every other route, the one refusal and the router's own 404.
  - **The answer:** a valid proof holds the proof only and sets no cookie.
  - **The guard:** at the launch address, a wrong `Host`, a wrong request target, a proxy sign, `Upgrade`, a worker request, any other foreign `Origin`, `OPTIONS` and a GET are refused. Every other route still refuses `Origin: null` and `Sec-Fetch-Site: cross-site`. All of this runs against Meep's own guard.
  - **The address:** its random part differs from the session's, and neither opens the other's pages.
  - **The end:** the check is refused after the exchange, after 60 seconds, and for a number of the wrong form.
  - **Secrecy:** key, token, both random parts and number are in no log, error text or crash text; a logged request holds neither its target nor its `Referer`.
  - **It works:** in Edge or Chrome, in Firefox and in one browser on Linux, with the launch file opened from disk and the browser set to prefer https, the check passes with the real Meep and the browser asks nothing.
  - **No valid proof, no token:** a proxy that cannot reach Meep answers with a page of its own, a false proof, a redirect, or without ever ending. Browsers normally go round a proxy for loopback addresses, so the test forces them through it (Edge or Chrome: the bypass rule `<-loopback>`; Firefox: `network.proxy.allow_hijacking_localhost`). It counts only if the proxy's log shows the check arriving, and no token.
  - **Usual proxy settings:** in Edge or Chrome, and in Firefox, with a proxy entered by hand, and with one given by a set-up script, neither forced, the proxy's log shows nothing from the launch.
  - **What the owner sees:** after a failed check, the fixed text and nothing received. With JavaScript off at launch, the text for that case, and no request at all.
  - **An old launch file,** opened while another program holds its address: no token is sent.
  - **A second real account** can neither share Meep's port nor read the launch file.
  - **The tests themselves:** for each of these rules, and each rule in SEC-08's "Additions of the design review" and "How a second start waits", a test fails when the rule is taken out of the code.
  - **The stop and the second start** (the times come from a clock the test sets; "refuses" means "already open"; every wait ends at the earlier of 2 seconds without a file that counts and 70 seconds since the first look):
    - `stops_and_releases_the_store_when_no_exchange_came`: at 60 seconds the exchange refuses at once; then the store closes, the launch file goes, the lock is released, in this order. Also if the file cannot be removed.
    - `keeps_running_when_the_exchange_came`: the file goes at once, the lock stays, well past 60 seconds; also after an exchange in the last moment.
    - `second_start_opens_when_the_first_closes_late`: the file is seen, the token ends at 60, closing takes until 63. The file is there until then, and the second start opens.
    - `second_start_opens_when_the_first_has_died`: the file is left and the lock is free. It opens at once and removes the file.
    - `second_start_opens_when_the_first_dies_after_removing_its_file`: the file is gone at 63 and the process ends before it releases the lock itself. The system frees the lock, and the second start opens.
    - `second_start_refuses_when_the_release_is_held_up`: the file is gone at 63 and the lock is held for more than 2 seconds after that. It refuses after the 2 seconds (accepted), and the next start after the release opens.
    - `second_start_refuses_when_an_exchange_comes_during_the_wait`: the file goes and the lock stays. It refuses about 2 seconds later.
    - `second_start_refuses_when_no_launch_file_is_written_yet`: the lock is held and there is no file. It refuses after 2 seconds. A file that appears within them ends the 2 seconds, and it waits on, up to 70 seconds since its first look.
    - `second_start_refuses_when_the_file_could_not_be_removed_after_an_exchange`: a file older than 70 seconds does not count, so it refuses after 2 seconds. A younger one counts until it is 70 seconds old; it refuses 2 seconds after that, or 70 seconds since its first look if that is earlier (accepted).
    - `second_start_refuses_when_the_launch_file_is_of_another_store`: not supported. It waits as with a file that could not be removed, then refuses, and leaves the file alone.
    - `second_start_refuses_when_the_folder_cannot_be_listed`: as with no file, after 2 seconds.
    - `launch_file_does_not_count_when_its_kind_name_or_date_is_wrong`: a link, a folder, another name, a date in the future.
    - `second_start_refuses_when_the_limit_is_reached`: 70 seconds after its first look and not later, also if a new launch file appears during the wait or a file stops counting in the last 2 seconds.
    - `closing_message_stays_off_the_screen_when_the_lock_is_held`: 3 seconds after the release: standard error only. Also when the start that holds it then fails: that start shows its own error.
    - `closing_message_shows_as_a_page_when_the_lock_is_free_or_cannot_be_told`: a lock it got is released first.
    - `third_start_opens_when_it_meets_the_short_try`: it gets the lock within its own tries.
  - **Recorded, not stopped:** a program on this computer that relays everything to Meep gets the token. That run is written down as it behaves, in Edge or Chrome and in Firefox. So are a proxy set after the launch, and an old tab after Meep has closed: reloaded and restored, also with a program of a second account at the old address.
