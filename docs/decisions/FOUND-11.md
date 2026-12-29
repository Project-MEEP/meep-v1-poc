# FOUND-11: Launch-token exchange for local access (amends FOUND-02 item 2)

- **ID:** FOUND-11
- **Status:** Confirmed
- **Date:** 2026-11-20
- **Owner:** Owner

## Decision

Spec 002 FR-052. The cookie is issued only through a one-time launch-token exchange, never to an ordinary page load. The anti-forgery token (the form token) is given only inside the forms of pages that require that cookie. (History: as decided on 2026-11-20, both were issued only through the exchange. The owner changed this on 2026-12-27; see "cookie first" below.) The launch token expires 60 seconds after launch; the HttpOnly, SameSite=Strict cookie is the session credential afterwards. The token reaches the browser through a launch file readable only by the current operating-system user (Windows: under `%LOCALAPPDATA%\Meep`; Linux and macOS: mode 0600 in a 0700 directory; never a shared temporary folder), never on a command line, never left in a URL. The file is deleted after the exchange or, without one, when Meep stops at the token's end, as its last step before it releases the store (SEC-08); stale files at start-up. The exchange is a POST from a file page (Origin `null`), with the token in the form, and has a narrow SEC-05 exemption: POST only, changes no data, accepts only a valid unused token, answers with a page that moves on by itself to a clean URL; it applies to no other route. (History: as decided on 2026-11-20 it was a GET that redirected. The owner's decision D203 of 2026-12-10 replaced both.)

## Why

local-access.md previously handed the cookie and anti-forgery token to any page load, so another local account could fetch them. The file is encrypted and the keychain is per user, so the port was the only path between local accounts.

## Update 2026-11-20: exchange route exemption (owner, T153)

The launch file is a page opened from disk, so the exchange request is cross-site, has no cookie yet and may carry `Origin: null`. The owner chose to exempt the exchange route, and only that route, from the cookie check, the `Origin: null` refusal and the `Sec-Fetch-Site: cross-site` refusal. (History: D203 has since replaced the GET by a POST and the redirect by a page that moves on by itself.) Fences that stay: GET only, no data change, one valid unused token within 60 seconds, a redirect to a clean URL, and the `Host` check. Rejected: starting the browser at a URL carrying the token, which would put the token in a URL or on a command line (FR-052).

## Update 2026-12-27: start-up check (owner, SEC-08)

Before the launch file hands over the token, it asks Meep to prove that it is Meep. Without a valid proof it sends no token and says so. The launch file needs JavaScript for the check, so without JavaScript Meep does not start. As an addition of the design review, the check is a second POST form at the exchange route's own address, so the exemption still applies to no other route. A valid proof is the only answer with a CORS header. See [SEC-08](SEC-08.md).

## Update 2026-12-27: cookie first (owner)

The question on the card: may the sign-in step hand the browser only the session cookie, with the form token then coming only inside pages that already need that cookie? The owner's answer: "Yes, cookie first (Recommended)".

- The exchange issues the cookie and no form token.
- The form token is given only inside the forms of pages that require that cookie, so never in an answer to a request without the cookie.

An addition of the security review (Proposed; the owner can veto it): the form token is never in an address, a link or a GET form. The card did not ask about this.

Why: the exchange answers with a page without a script, and such a page has no way to keep a form token for the pages after it. What the first rule protected stays: a page load without the cookie gets neither of the two.

## Amendment to FOUND-02 item 2

v1.0 blocks other local operating-system accounts at the port. The same account and administrator or root access remain out of scope and the documentation says so (one person, one Meep account, one operating-system account; see the access decisions).

## More than one launch in one session (2026-12-29)

While Meep is open, opening it again makes another launch, with a one-time token of its own, into the same session (owner, [SEC-08](SEC-08.md) point 7). Each token is still used at most once and ends after 60 seconds, and at most one is alive at a time.
