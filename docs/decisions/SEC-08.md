# SEC-08: The launch file checks that it reached Meep before it hands over the token

- **ID:** SEC-08
- **Status:** Confirmed (owner, 2026-12-27); the points under "Open" are not decided
- **Date:** 2026-12-27
- **Owner:** Owner
- **Amends:** SEC-05 item 3, FOUND-11 (and with them 002:FR-021 and 002:FR-052)
- **State:** a rule for SHELL S2 slices 7 and 8. Nothing of it is built yet: today Meep has no launch file page and no exchange route, and it removes every CORS header.

## Context

Meep opens in the owner's web browser, over plain http on an address of this computer. A browser cannot tell by itself whether the answer comes from Meep. If the browser sends this computer's own addresses through a proxy, or if another program has taken an address that Meep used before, the launch file would hand its one-time token to whoever answers, and the owner would see that party's page.

The launch file is a page opened from disk. A browser lets such a page read an answer from Meep only if the answer carries a CORS header that allows it. SEC-05 and FR-021 allow no CORS header, so the check needs an exception to a confirmed rule.

## Decision

The owner's answers, 2026-12-27, on question cards:

- The start-up check: "Yes, add the check (Recommended)". The tests must still prove that it works. Two exceptions to confirmed rules come with it: exactly one route answers with a CORS header, and without JavaScript Meep does not start.
- The text when the check fails: "Full warning (Recommended)". The words are in `specs/002-foundation/contracts/owner-messages.md`, "Planned messages".

What that means:

1. **The check.** Before it sends the token, the launch file sends Meep a fresh random number. Meep answers with a proof: an HMAC over that number, under a key that is new at every launch, is written only in the launch file and is never sent. The launch file checks the proof itself. Without a correct proof it sends no token and shows the owner's text.
2. **Exception 1, one route with a CORS header.** Exactly one route, the one that answers this check, sends `Access-Control-Allow-Origin: null`. Its answer carries the proof and no data: no record, no cookie, no token. That route is open to a request from a file (no cookie yet, `Origin: null`, `Sec-Fetch-Site: cross-site`), as the exchange route is under FOUND-11. The `Host` check stays, and so do the checks of the request target, proxy signs, `Upgrade` and workers. The session's secrets are issued only by the exchange, so this route cannot ask for them.
3. **Exception 2, JavaScript.** The launch file needs JavaScript for the check. In a browser without it, Meep does not start, and the launch file sends nothing.
4. **Every other route keeps the rules of SEC-05, FR-021, FR-052 and FOUND-11 word for word.**

Limits that the design review adds. They only narrow exception 1:

- The header is on a correct proof answer only. A refusal from that route is the one refusal, unchanged and without the header. `Access-Control-Allow-Credentials` is never sent.
- The value `null` does not say that the launch file is asking, because a website can also produce a page with that origin. So the route relies on other things: its secret random part, the exact `Host`, and an answer with only the proof in it.
- The check ends with the token: after the exchange, or 60 seconds after launch, the route gives the one refusal.
- The random part of the check's address is not the session's, because the request for the proof may reach a proxy.
- The key, the token, the random part and the number are in no log and no error text.

The tests that must hold this are in `specs/002-foundation/contracts/local-access.md`, "Tests".

## Standards

| Element | Standard | Disposition | Reason |
|---|---|---|---|
| The proof | HMAC (RFC 2104) as challenge and response | Adopt | Meep needs to show that it knows a key without sending it. The `hmac` crate is in use already |
| Showing the browser who the server is | TLS server authentication (RFC 8446) | Deviate | No public authority certifies a loopback address. Meep's own authority would have to be installed as trusted on every owner's computer; the risk and the effort of that were not assessed |
| Reading the answer from a file page | CORS (Fetch standard) | Adapt | General advice is to avoid the value `null`. Browsers give the launch file that origin and no other, so it is used here, for an answer without data |

## Set aside in the design

- **No check, and accept the risk.** No exception would be needed, but the launch file would give the token to whoever answers.
- **A secret phrase on every real page.** It works only if the owner misses it when it is not there, and it takes room on every page.
- **Reading the computer's proxy settings and refusing to start.** It does not see a browser's own settings or an add-on's.
- **Loading the answer as a script, which needs no CORS header.** That would execute whatever a false Meep sends, on the very page that holds the secrets.
- **Meep in a window of its own instead of a browser tab.** Not studied, so not rejected; see "Look at it again".

## What it does not protect against

- **A program on the same computer that passes everything on to the real Meep.** It gets a correct proof, then the token, and with it the owner's session. The check does not stop this. Meep refuses requests that show signs of a proxy, but such a program can leave those signs out.
- **Anything after the check.** Each request is separate. A correct proof says nothing about where the browser sends the next one, for example when a proxy is set after the start or when an add-on picks a way per request.
- **An old tab.** The launch file, and so the check, plays no part when a page is reloaded or restored. After Meep has closed, another program at the old address could show a false page there. This remaining risk came with the sign-in design (D203) and stays.
- **Someone who can read the launch file while it is live.** It holds the key and the token. The file's permissions are the barrier (FOUND-11); the same operating-system account and an administrator are out of scope (FR-022).

## Evidence

- **Tested (2026-12-14):** on Windows 11 Pro build 26300, with Chrome 158 and Edge 158, headless and in a normal window with a fresh profile. A page opened from a file asked a throwaway server on a `127.x.y.z` address for a proof, read it and found it correct, with no prompt. Without the CORS header (headless only) the page could not read the answer. The test is kept in the project's process records.
- **Not tested:** that a false answer is refused; a browser that uses a proxy; Meep's own request checks in front of the route (the test server had none); the check sent as a POST (the test used GET); Firefox; Linux; a browser that prefers https; JavaScript turned off. macOS does not launch at all (D203).
- So the good path works in two browsers on one system. That the check stops a false Meep is the design's expectation until the tests show it.

## Consequences

- Slice 7 may build the exchange and slice 8 the launch page with the check, within these limits.
- Slice 8 changes what is true today in `crates/meep-web/src/headers.rs` and `server.rs` (no CORS header, ever) and in the guard. The tests that find no CORS header today stay for every other route.
- Forms without JavaScript (D207, 010:FR-040): pages stay readable without JavaScript only in a Meep that is already open.
- The access documentation (T116, T140) states what the check does not protect against.

## Open

- Whether the check and the exchange share one address or have one each. The rules here fit both. To be settled before slice 7 is built.

## Look at it again

- When a test of the acceptance run fails, above all with a proxy, with Firefox or on Linux.
- When a browser stops letting a page from a file reach an address of this computer, or starts asking the owner first.
- When Meep gets a window of its own, or a launch on macOS is planned.
