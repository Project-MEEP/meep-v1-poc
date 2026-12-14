# PLAN-25: Loopback server and anti-forgery

- **ID:** PLAN-25
- **Status:** Confirmed (owner, 2026-11-20, as proposed in the plan for spec 002); binding and Host amended (owner, 2026-12-10, owner decision D203)
- **Date:** 2026-11-19
- **Owner:** Owner (proposed in the plan for spec 002)

## Decision

`axum` 0.8.9 on `tokio` 1.54.1 with `tower-http` 0.7.1 layers; loopback binding only, on a fresh random `127.x.y.z` address for each launch (amended 2026-12-10, owner decision D203; it replaces 127.0.0.1 and ::1), ephemeral port; Host (this launch's exact address and port only), Origin and Sec-Fetch-Site checks; a per-session random token as an HttpOnly SameSite=Strict cookie plus a matching request token (`cookie` 0.18.2); no-store and content-security headers.

## Alternatives considered

A secret only in the launch address; a sign-in (excluded by R5).

## Notes

With no sign-in these checks are the only barrier against other web pages. Other local user accounts are not covered (FOUND-02). Moves and refines the server part of PLAN-07.

D203 (2026-12-10) replaced the binding: a fresh `127.x.y.z` per launch, never 127.0.0.1 or ::1, and no launch on macOS until a safe address is proven there. The design is SHELL's work order, version 3, kept in the project's process records. The cookie, the launch exchange and the random path change with SHELL's second PR.
