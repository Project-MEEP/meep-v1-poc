# SEC-08: The launch file checks that it reached Meep before it hands over the token

- **ID:** SEC-08
- **Status:** Confirmed (owner, 2026-12-27) for the check, its two exceptions and the choice of the failure text. Not confirmed by the owner: the section "Additions of the design review". Not decided: the points under "Open"
- **Date:** 2026-12-27
- **Owner:** Owner
- **Amends:** SEC-05 item 3, FOUND-11 (and with them 002:FR-021 and 002:FR-052)
- **State:** a rule for SHELL S2 slices 7 and 8. Nothing of it is built yet: today Meep has no launch file page and no exchange route, and it removes every CORS header.

## Context

Meep opens in the owner's web browser, over plain http on an address of this computer. A browser cannot tell by itself whether the answer comes from Meep. If the browser sends this computer's own addresses through a proxy, or if another program has taken an address that Meep used before, the launch file would hand its one-time token to whoever answers, and the owner would see that party's page.

The launch file is a page opened from disk. A browser lets such a page read an answer from Meep only if the answer carries a CORS header that allows it. SEC-05 and FR-021 allow no CORS header, so the check needs an exception to a confirmed rule.

## Decision

The owner's answers, 2026-12-27, on question cards:

- The start-up check: "Yes, add the check (Recommended)". Recorded with that answer: the tests must still prove that the check works, and two exceptions to confirmed rules come with it. Exactly one route answers with a CORS header, and without JavaScript Meep does not start.
- The text when the check fails: "Full warning (Recommended)". The text was proposed to the owner, who chose it. It is in `specs/002-foundation/contracts/owner-messages.md`, "Planned messages".

What the owner's answer means:

1. **The check.** Before it sends the token, the launch file sends Meep a fresh random number and asks for a proof that only this launch's Meep can give. The launch file checks the proof itself. Without a valid proof it sends no token and shows the text the owner chose.
2. **Exception 1, one route with a CORS header.** Only a valid proof carries `Access-Control-Allow-Origin: null`. With it goes the proof and no data: no record, no cookie, no token.
3. **Exception 2, JavaScript.** The check needs JavaScript. If it is off when the launch file opens, Meep does not start, and the launch file sends neither the number nor the token. JavaScript switched off later, in a Meep that is open, is the other case: pages stay readable and forms are off (D207, 010:FR-040).
4. **Every other route keeps the rules of SEC-05, FR-021, FR-052 and FOUND-11.**

## Additions of the design review

The owner has not confirmed these one by one. They carry out the decision, and none of them lets a route answer more than the exceptions allow.

**One address.** The check and the exchange share the launch address, as two POST forms: the first carries the number, the second the token. So the exchange route stays the only route open to a page from a file, as FOUND-11 says. Anything that is not exactly one of the two forms gets the one refusal. **Hypothesis:** that a POST from the launch file behaves this way in Chrome and in Edge. A trial has to show it before slice 7 is built.

**The route:**
- For the launch address only, these do not apply: the cookie, the session's random part, the form token (the exchange alone issues them), and the refusals of `Origin: null` and `Sec-Fetch-Site: cross-site`. The checks of `Host`, the request target, proxy signs, `Upgrade`, workers and any other foreign `Origin` do. Only POST is taken; `OPTIONS` is refused like every other method.
- The CORS header is on a valid proof only, with exactly the value `null`, and it is the only `Access-Control-*` header there. The answer to the exchange and every refusal, this route's included, have none. The refusal stays the same bytes as everywhere.
- The value `null` does not say that the launch file is asking, because a website can also produce a page with that origin. So the route relies on its secret random part, the exact `Host`, and an answer with only the proof in it.
- The launch address has a random part of its own, at least 128 bits from the system's random source. It is never the session's, because the request for the proof may reach a proxy.
- The check ends with the token: at the exchange, or 60 seconds after launch, measured on the monotonic clock. Then the key is gone, and the address refuses everything with the one refusal.

**The proof:**
- The number is 128 bits, new for every check, written as exactly 32 lowercase hex characters. Any other form gets the one refusal.
- The proof is an HMAC-SHA-256 over a fixed label for this purpose, the address, the port and the number.
- The key is 256 bits from the system's random source, new at every launch and used for nothing but this proof. Only the launch file carries it to the browser, and it is never sent.
- The key, the token, the random part and the number appear in no log, no error text and no crash text.

**The launch file:**
- Its markup cannot send the token: it has no form, no link and no button for that. Its script makes the form only after a valid proof.
- It sends the number without credentials and follows no redirect. It never runs or shows anything it receives.
- If the proof is missing, late or false, or the browser cannot calculate it, no token was sent, and the text the owner chose appears.
- Without JavaScript it shows its own text for that case, which stands in the page from the start ("Planned messages" too).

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

- **A program on the same computer that passes everything on to the real Meep.** It gets a valid proof, then the token, and with it the owner's session. The check does not stop this. Meep refuses requests that show signs of a proxy, but such a program can leave those signs out.
- **Anything after the check.** Each request is separate. A valid proof says nothing about where the browser sends the next one, for example when a proxy is set after the start or when an add-on picks a way per request.
- **An old tab.** The launch file, and so the check, plays no part when a page is reloaded or restored. After Meep has closed, another program at the old address could show a false page there. This remaining risk came with the sign-in design (D203) and stays.
- **Someone who can read the launch file while it is live.** It holds the key and the token. The file's permissions are the barrier (FOUND-11); the same operating-system account and an administrator are out of scope (FR-022).

## Evidence

- **Tested (2026-12-14):** on Windows 11 Pro build 26300, with Chrome 158 and Edge 158, headless and in a normal window with a fresh profile. A page opened from a file asked a throwaway server on a `127.x.y.z` address for a proof, read it and found it correct, with no prompt. Without the CORS header (headless only) the page could not read the answer. The test is kept in the project's process records.
- **Not tested:** that a false answer is refused; a browser that uses a proxy; Meep's own request checks in front of the route (the test server had none); the check sent as a POST, and one address for check and exchange (the test used GET); Firefox; Linux; a browser that prefers https; JavaScript turned off. macOS does not launch at all (D203).
- So the good path works in two browsers on one system. That the check stops a false Meep is the design's expectation until the tests show it.

## Consequences

- Once the trial of the two POST forms has passed, slice 7 may build the exchange and slice 8 the launch page with the check, within these limits.
- Slice 8 changes what is true today in `crates/meep-web/src/headers.rs` and `server.rs` (no CORS header, ever) and in the guard. The tests that find no CORS header today stay for every other route.
- Forms without JavaScript (D207, 010:FR-040): pages stay readable without JavaScript only in a Meep that is already open.
- The access documentation (T116, T140) states what the check does not protect against.

## Open

- **The failure text and the rule on intruders.** The contract for messages says that none implies an intruder. "Do not type anything into a page that opened instead" comes close to that. Whether the text is an exception to the rule is the owner's question.
- **What ends a Meep that never got its exchange.** The failure text says "open Meep again". The Meep that waits for the exchange still holds the store's lock, so the new start can answer that Meep may already be open. What ends the waiting one, and when, is the owner's question.

## Look at it again

- When the trial before slice 7 fails: then the one address has to be thought through again.
- When a test of the acceptance run fails, above all with a proxy, with Firefox or on Linux.
- When a browser stops letting a page from a file reach an address of this computer, or starts asking the owner first.
- When Meep gets a window of its own, or a launch on macOS is planned.
