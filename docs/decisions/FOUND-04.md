# FOUND-04: One running copy at a time (spec 002)

- **ID:** FOUND-04
- **Status:** Confirmed
- **Date:** 2026-11-19
- **Owner:** Owner decision (spec 002 clarification, question 2)

## Decision

1. "One copy at a time" is enforced by a lock the operating system holds for the running Meep and releases automatically when it stops, including after a crash or power loss. No marker file whose owner has to be guessed.
2. After an unexpected stop, the next start checks that the store is intact and the change log verifies before opening normally; if either fails, FOUND-03 applies (read-only, rescue backup).
3. If Meep cannot determine whether another copy holds the store, it does not ask the owner to confirm. It refuses with: "Meep may already be open. If it isn't, restart your computer and try again."
4. "Copy" means a running Meep program, not a browser tab or window. Several tabs on one running Meep are allowed; concurrent edits follow the NAMES-05 stale-save warning.

- **Update 2026-12-29 (owner, [SEC-08](SEC-08.md) point 7; built in the library, not used by the program yet):** a second start that finds the lock held asks the running Meep to show itself, and says the sentence of item 3 only when no answer comes in time. The request is no marker: only the lock says who holds the store.
- **Update 2026-12-27 (owner, [SEC-08](SEC-08.md); built in SHELL S2 slice 10, not used by the program yet):** a Meep that has had no launch exchange when its token runs out stops and releases the store. A second start that meets such a Meep waits for it and then opens. Items 1 and 3 stay: the operating system's lock decides, and a start that cannot tell refuses. The limit of the wait, and refusing when it is reached, are technical additions in SEC-08, which the owner confirmed as a whole on 2026-12-27.
