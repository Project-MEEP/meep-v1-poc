# ENG-04: No-change window and incident exception

- **ID:** ENG-04
- **Status:** Superseded (2026-12-08, owner decision D179: the window is lifted)
- **Date:** 2026-11-27
- **Owner:** Owner (D35 for the window hours, 2026-11-30, replacing D19-A's earlier hours from 2026-11-29; D5-A for the exception, 2026-11-27)
- **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md` and `docs/directives/Meep-Directive-ORC_2026-11-30_2136-CT.md`, recording the owner's answers given in chat

## Decision

1. Nothing reaches `main` between 00:00 and 06:00 US Central time: no merges and no pushes. Work on branches and draft pull requests may go on.
2. Exception (D5-A): stabilizing an active incident, by a revert or by switching a feature off, may reach `main` inside the window, and only with the owner's explicit go for that change.

## Why

A quiet period keeps unattended changes out of `main` overnight. The exception keeps a way to stop an active incident.

## Superseded, 2026-12-08 (D179)

The owner, 2026-12-08 (recorded by the decision desk, relayed by Executive Coordination): "I'm also lifting the hours for changing because I now have an accountable system. We won't have the problems that we were preventing by that wholesale rule."

The 00:00 to 06:00 CT window (item 1, D35) and its incident exception (item 2, D5-A) no longer apply. Merges and pushes may happen at any hour under the normal gates: the owner's go for each PR, the merge queue's checks, and the rule that a PR whose merge question has gone to the owner takes no more changes.
