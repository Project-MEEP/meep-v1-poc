# ENG-04: No-change window and incident exception

- **ID:** ENG-04
- **Status:** Confirmed
- **Date:** 2026-11-27
- **Owner:** Owner (D35 for the window hours, 2026-11-30, replacing D19-A's earlier hours from 2026-11-29; D5-A for the exception, 2026-11-27)
- **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md` and `docs/directives/Meep-Directive-ORC_2026-11-30_2136-CT.md`, recording the owner's answers given in chat

## Decision

1. Nothing reaches `main` between 00:00 and 06:00 US Central time: no merges and no pushes. Work on branches and draft pull requests may go on.
2. Exception (D5-A): stabilizing an active incident, by a revert or by switching a feature off, may reach `main` inside the window, and only with the owner's explicit go for that change.

## Why

A quiet period keeps unattended changes out of `main` overnight. The exception keeps a way to stop an active incident.
