# SEC-08: The launch file checks that it reached Meep before it hands over the token

- **ID:** SEC-08
- **Status:** Confirmed (owner, 2026-12-27) for the check, its two exceptions, the failure text, and what happens when Meep is opened again; and, on a later card of the same day, for the sections "Additions of the design review" and "How a second start waits" as a whole
- **Date:** 2026-12-27
- **Owner:** Owner
- **Amends:** SEC-05 item 3, FOUND-11, FOUND-04 item 1 and PLAN-19 (and with them 002:FR-021, 002:FR-024 and 002:FR-052)
- **State:** a rule for SHELL S2 slices 7 and 8. Of it, the exchange route is built (slice 7), with the token and its end after 60 seconds, and so are the check and the launch file's page (slice 8), but the program does not use them yet, and no browser has run the page against Meep itself. What slice 8 chose where this decision leaves something open is in `specs/002-foundation/contracts/local-access.md`, Confirmed (owner, 2026-12-28). The stop without an exchange, the wait of a second start and the closing message are built too (slice 10), and the program does not use them yet either.

## Context

Meep opens in the owner's web browser, over plain http on an address of this computer. A browser cannot tell by itself whether the answer comes from Meep. If the browser sends this computer's own addresses through a proxy, or if another program has taken an address that Meep used before, the launch file would hand its one-time token to whoever answers, and the owner would see that party's page.

The launch file is a page opened from disk. A browser lets such a page read an answer from Meep only if the answer carries a CORS header that allows it. SEC-05 and FR-021 allow no CORS header, so the check needs an exception to a confirmed rule.

## Decision

The owner's answers, 2026-12-27, on question cards:

- The start-up check: "Yes, add the check (Recommended)". Recorded with that answer: the tests must still prove that the check works, and two exceptions to confirmed rules come with it. Exactly one route answers with a CORS header, and without JavaScript Meep does not start.
- The text when the check fails: "Full warning (Recommended)", then, later that day, "Take the sentence out", which removed one sentence. The text was proposed to the owner, who chose it. It is in `specs/002-foundation/contracts/owner-messages.md`, "Planned messages".
- The text of the launch file when JavaScript is off: "Yes, as written (Recommended)". It stands in the same place.
- Opening Meep again after a failed check: "Second one waits (Recommended)". The card explained it: "A Meep that nobody signed in to stops by itself after its 60 seconds, and the second one waits for that and then opens. Opening again just works, with up to a minute's wait."

What the owner's answers mean:

1. **The check.** Before it sends the token, the launch file sends Meep a fresh random number and asks for a proof that only this launch's Meep can give. The launch file checks the proof itself. Without a valid proof it sends no token and shows the text the owner chose.
2. **Exception 1, one route with a CORS header.** Only a valid proof carries `Access-Control-Allow-Origin: null`. With it goes the proof and no data: no record, no cookie, no token.
3. **Exception 2, JavaScript.** The check needs JavaScript. If it is off when the launch file opens, Meep does not start, and the launch file sends neither the number nor the token. JavaScript switched off later, in a Meep that is open, is the other case: pages stay readable and forms are off (D207, 010:FR-040).
4. **Every other route keeps the rules of SEC-05, FR-021, FR-052 and FOUND-11.**
5. **No exchange, no Meep.** A Meep that has had no exchange when its token runs out stops and releases the store. After an exchange it does not stop for this reason.
6. **A second start waits for such a Meep.** If a start finds the store held by a Meep that has had no exchange, it waits until that one has stopped, and then opens. The owner's card speaks of "up to a minute's wait". The exact limit, what happens when it is reached, and how the start knows such a Meep are technical details that the owner confirmed on a later card; they are in "How a second start waits".
7. **Opening Meep again shows the running Meep (owner, 2026-12-28 and 2026-12-29; built in the library, not used by the program yet).** When Meep is open and the owner opens it again, the browser shows the running Meep, and both tabs work. The second start gets no access to the store: it asks through the private launch folder, and the running Meep answers with a new launch file, with an address, a key and a token of their own. The check of point 1 holds for each launch. **Accepted limit:** a program of the same account can ask too, without a sign on the screen. It could already read a launch file, and FOUND-11 leaves the same account out of scope. The rules are in `specs/002-foundation/contracts/local-access.md`, "Opening Meep again".

## Additions of the design review

The owner confirmed these and "How a second start waits" together, not one by one (2026-12-27, on a card): "Yes, confirm them (Recommended)". The card said that most of them are never seen, and named the three an owner could notice: a second start says that Meep may already be open after 2 seconds, or after 70 at most, and in two rare cases too early or too late; a Meep that nobody signs in to closes after 60 seconds and shows a message only if no other one was opened meanwhile; two stores in one account of the operating system are not supported. The additions carry out the decision, and none of them lets a route answer more than the exceptions allow.

**One address.** The check and the exchange share the launch address, as two POST forms: the first carries the number, the second the token. So the exchange route stays the only route open to a page from a file, as FOUND-11 says. Anything that is not exactly one of the two forms gets the one refusal. **Tested (2026-12-27):** a trial in Chrome and in Edge showed that a POST from the launch file behaves this way ("Evidence").

**The route:**
- For the launch address only, these do not apply: the cookie, the session's random part, the form token (a browser has none of them before the exchange, which issues the cookie; the form token comes later, only inside the forms of pages that require the cookie: owner, 2026-12-27, FOUND-11), and the refusals of `Origin: null` and `Sec-Fetch-Site: cross-site`. The checks of `Host`, the request target, proxy signs, `Upgrade`, workers and any other foreign `Origin` do. Only POST is taken; `OPTIONS` is refused like every other method.
  - **Added 2026-12-28, not part of what the owner confirmed on 2026-12-27:** any `Expect` header is refused here too. It is a stricter rule, taken from the contract (`local-access.md`, "Accepted requests"), where it holds at every address.
- The CORS header is on a valid proof only, with exactly the value `null`, and it is the only `Access-Control-*` header there. The answer to the exchange and every refusal, this route's included, have none. The refusal stays the same bytes as everywhere.
- The value `null` does not say that the launch file is asking, because a website can also produce a page with that origin. So the route relies on its secret random part, the exact `Host`, and an answer with only the proof in it.
- The launch address has a random part of its own, at least 128 bits from the system's random source. It is never the session's, because the request for the proof may reach a proxy.
- The check ends with the token: at the exchange, or 60 seconds after launch, measured on the monotonic clock. From that moment the key and the token are dead in memory, and the address refuses everything with the one refusal, whether or not the launch file is still on the disk.

**The proof:**
- The number is 128 bits, new for every check, written as exactly 32 lowercase hex characters. Any other form gets the one refusal.
- The proof is an HMAC-SHA-256 over a fixed label for this purpose, the address, the port and the number.
- The key is 256 bits from the system's random source, new at every launch and used for nothing but this proof. Only the launch file carries it to the browser, and it is never sent.
- The key, the token, the random part and the number appear in no log, no error text and no crash text.

**The launch file:**
- Its markup cannot send the token: it has no form, no link and no button for that. Its script makes the form only after a valid proof. The form then stands in a second page that takes the launch file's place in the browser's history, unless the browser declines that (owner, 2026-12-28; `specs/002-foundation/contracts/local-access.md`, "The launch file leaves the browser's history"). No rule of this decision changes with it.
- It sends the number without credentials and follows no redirect. It never runs or shows anything it receives.
- If the proof is missing, late or false, or the browser cannot calculate it, no token was sent, and the text the owner chose appears.
- Without JavaScript it shows its own text for that case, which stands in the page from the start ("Planned messages" too).

The tests that must hold this are in `specs/002-foundation/contracts/local-access.md`, "Tests".

## How a second start waits

Technical decisions of the project that carry out points 5 and 6. The owner confirmed them as a whole (see "Additions of the design review").

**The order at the end.** The launch file says whether the store's lock will come free, so it goes last:
- **No exchange:** when the token runs out it is dead in memory at once. The launch file stays while Meep closes the store. Removing the file is the last step under the lock, directly before the lock is released. A file that cannot be removed does not keep Meep running.
- **An exchange:** the launch file goes at once, and the lock stays. An exchange and the end of the token cannot both win: one of them takes the token.
- **A Meep that dies** leaves its file and frees the lock, so the next start opens, and removes the file as an old one.

A start reads this as: a file that is there says that the lock will probably come free; a file that is gone, with the lock still held 2 seconds later, says that Meep is probably in use. That is a reading, not a proof; the two ways in which it can be wrong are below.

**What a second start does:**
- **It looks for a launch file, which is there already.** No other account can see more than before. (Amended by point 7: when the lock is held for certain, the start also writes one empty request into the private launch folder.) A file counts only if it is a regular file, its whole name is a launch file's, and by its date it is between 0 and 70 seconds old. A link, another name, an older date and a date in the future do not count. The start never opens the file. (Amended by point 7: it gives the file that answers its own request to the browser.)
- **While a file counts,** it tries the lock again at short intervals, and opens when it gets it.
- **When no file counts,** or the folder cannot be listed, it tries for 2 seconds and then says that Meep may already be open. This is so when Meep is in use. It is also so while the first Meep holds the store and has not written its file yet: if its check of the data takes longer than that, the refusal is right.
- **Two limits, and the earlier one ends the tries:** 2 seconds without a file that counts, or 70 seconds since the start's first look (the token's 60, and 10 for the other Meep to close), both on the monotonic clock. A file that appears within the 2 seconds ends the 2 seconds. Nothing ends or restarts the 70. Then the start says that Meep may already be open.
- If Meep cannot tell whether the store is held (FOUND-04 item 3), it refuses without waiting, as today.
- The file never decides who holds the store. Only the operating system's lock does (FOUND-04).

**Two wrong readings, accepted:**
- **Early:** the file is gone, but the release of the lock is held up for more than 2 seconds, for example by a slow flush or a stalled machine. The start says that Meep may already be open, although the first Meep is about to end. Opening Meep again works.
- **Late:** a file could not be removed after an exchange. The start says the same, up to 70 seconds late.

Why they are accepted: only the lock decides, so there is never a second holder and no data is at risk. The sentence is true in both cases, and opening again once the other Meep has ended works. The owner's card named both ("In two rare cases that message comes too early or late"). Turned down: waiting the full 70 seconds whenever a file was seen. Then a second start would answer a minute late every time an exchange comes during its wait.

**Two stores in one account are not supported.** The folder for launch files belongs to the user, not to one store. The file of a Meep with another store can delay a refusal, and a Meep that starts can remove the live file of the other. Where Meep can tell that this is the case, an error says that it is not supported. No such place is known yet: a fresh file of another store looks the same as one left by a Meep that has just died.

**The closing message** (reported to the owner, who may veto it). A Meep that stopped without an exchange has a message for the owner. It would be wrong on the screen if a second start has just opened. So, as a best effort, the first Meep waits 3 seconds after it has released the lock and tries the lock once:
- **Held:** the message goes to standard error only. This is a look at one moment, not proof that the next start has opened. If that start then fails, it shows its own error.
- **Free, or Meep cannot tell:** the message shows as a page. A lock it got is released first.

The short try can itself be in the way of a third start. That start keeps trying within its own limits, so it normally gets the lock a moment later.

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

- **A program on the same computer that passes everything on to the real Meep.** It gets a valid proof, then the token, and with it the owner's session. The check does not stop this. Meep refuses requests that show signs of a proxy, but such a program can leave those signs out. The owner accepted this, for a program of the same account, as a known limit on 2026-12-28 (RELAY-01 in `docs/known-issues.md`).
- **Anything after the check.** Each request is separate. A valid proof says nothing about where the browser sends the next one, for example when a proxy is set after the start or when an add-on picks a way per request.
- **An old tab.** The launch file, and so the check, plays no part when a page is reloaded or restored. After Meep has closed, another program at the old address could show a false page there. This remaining risk came with the sign-in design (D203) and stays.
- **Someone who can read the launch file while it is live.** It holds the key and the token. The file's permissions are the barrier (FOUND-11); the same operating-system account and an administrator are out of scope (FR-022).

## Evidence

- **Tested (2026-12-14):** on Windows 11 Pro build 26300, with Chrome 158 and Edge 158, headless and in a normal window with a fresh profile. A page opened from a file asked a throwaway server on a `127.x.y.z` address for a proof, read it and found it correct, with no prompt. Without the CORS header (headless only) the page could not read the answer. The test is kept in the project's process records.
- **Tested (2026-12-27):** the two POST forms at one address, on Windows 11 with Chrome 159 and Edge 159, each run with a fresh profile, against a stand-in for Meep, on random `127.x.y.z` addresses (two in each browser), as Meep uses them.

  Headless and in a window:
  - Neither form causes a preflight. The answer with `Access-Control-Allow-Origin: null` is readable, and the form's headers fit the exemption.
  - The cookie, limited to the session's path, is stored and comes back after the page in between and on the next click.
  - No https was tried and no prompt came, also with the browser set to demand https.

  Headless only:
  - The cookie is withheld after a redirect, because the request still counts as cross-site; so the exchange answers with a page, never with a redirect.
  - No https was tried with the browser set to prefer https either.
  - A cookie never went to another address. A program at the same address on another port does get it when it is asked for the session's path, because browsers do not separate cookies by port. That is why the path has a random part.
- **Tested (2026-12-27), headless and on 127.0.0.1 only:** after a false or an old proof, a redirect, a foreign page, silence, an endless answer, and a proxy forced on the browser, no token left the page. With the check taken out the token did leave, and the trial saw it.
- **Not tested:** Meep's own request checks in front of the route, one use of the token and its 60 seconds (the stand-in repeats the first and has not the others); Firefox; Linux; JavaScript turned off; add-ons; a set-up script for a proxy; a program that passes everything on to the real Meep; a second account of the system; an everyday profile. macOS does not launch at all (D203).
- **Not evidence yet:** that the launch file leaves the browser's history was seen in a throwaway trial with Chrome 159 and Edge 159 on Windows 11 (2026-12-28), headless and against a stand-in. Its output was not kept, so the run in real browsers (slice 11) repeats it against the real Meep, with Firefox and Linux.
- So the two forms and the page in between work in two browsers on one system, against a stand-in. That Meep itself keeps to it is for the tests of slices 7, 8 and 11.

## Consequences

- The trial of the two POST forms has passed (2026-12-27), so slice 7 may build the exchange and slice 8 the launch page with the check, within these limits.
- Slice 8 changes what is true today in `crates/meep-web/src/headers.rs` and `server.rs` (no CORS header, ever) and in the guard. The tests that find no CORS header today stay for every other route.
- Forms without JavaScript (D207, 010:FR-040): pages stay readable without JavaScript only in a Meep that is already open.
- The access documentation (T116, T140) states what the check does not protect against.
- `crates/meep-storage/src/lock.rs` tries once, without waiting. That stays true of one try; the start repeats it (T145).
- The order at the end needs a store that can close and leave the lock held, so that the launch file can go in between, still under the lock. `Records::close` gives the lock back (slice 10).
- The launch file has no expiry of its own: nothing removes it when the 60 seconds end. Without an exchange the caller removes it after the store has closed.

## Look at it again

- When the trial before slice 7 fails: then the one address has to be thought through again.
- When a test of the acceptance run fails, above all with a proxy, with Firefox or on Linux.
- When a browser stops letting a page from a file reach an address of this computer, or starts asking the owner first.
- When the owner vetoes how the closing message is shown.
- When Meep gets a window of its own, or a launch on macOS is planned.
