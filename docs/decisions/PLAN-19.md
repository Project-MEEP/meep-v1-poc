# PLAN-19: One running copy

- **ID:** PLAN-19
- **Status:** Confirmed (owner, 2026-11-20, as proposed in the plan for spec 002); one try amended (owner, 2026-12-27, [SEC-08](SEC-08.md))
- **Date:** 2026-11-19
- **Owner:** Owner (proposed in the plan for spec 002)

## Decision

At start open `store.lock` and call the standard library's `File::try_lock`; hold the handle for the life of the process; on WouldBlock or any error refuse with `store-already-open`; never read a marker's owner. After an unexpected stop the OS has released the lock, so the next start checks the store and chain.

**Amended 2026-12-27 (owner, SEC-08; built in SHELL S2 slice 10, not used by the program yet):** on WouldBlock the start does not refuse at once. When the store is held by a Meep that has had no launch exchange, the start waits until that Meep has stopped, and then opens. Any other error still refuses at once. The lock alone says who holds the store. Technical additions, confirmed by the owner as a whole on 2026-12-27 (SEC-08, "How a second start waits"): the start takes a launch file that is at most 70 seconds old as the sign of such a Meep, which can be wrong; it waits at most 70 seconds, tries for 2 seconds when there is no such file, and then refuses with `store-already-open`.

## Alternatives considered

`fs4` 1.1.0 or `fd-lock` 4.0.4; a PID marker file.

## Notes

Verified on this PC: refused while held, free after a hard kill. No crate needed. Limit: network drives and some cloud-synced folders may not honor locks.
