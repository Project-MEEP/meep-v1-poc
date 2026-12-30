# FOUND-02: Foundation clarifications (spec 002)

- **ID:** FOUND-02
- **Status:** Confirmed
- **Date:** 2026-11-19
- **Owner:** Owner decision (spec 002 clarification)

## Decision

1. The owner backup is a plain, open, documented file. Meep warns the owner when making it that anyone who has the file can read everything in it, and suggests keeping it somewhere safe.
2. v1.0 does not guard against other user accounts on the same computer. It assumes the computer is used by one person and says so in its documentation. **Amended 2026-11-20 (FOUND-11):** v1.0 blocks other local operating-system accounts at the port with the launch-token exchange; the same account and administrator or root access remain out of scope.
3. The recovery key is shown once and cannot be replaced after setup in v1.0. The owner backup is the protection against losing the normal key as well. The v1.1 revisit of key custody (R7) may reopen this.

Cross-reference (2026-11-20): item 2 is amended by FOUND-11; access layers are ACCESS-02; key wrapping is FOUND-12.

See FOUND-14 for owner-backup encryption from v1.1.

- **Amendment 2026-12-29 (owner, #175, D165).** This replaces D26's completion point below. The owner may already have seen the key when a first run stops. Keep `store.creating` until the owner types the key back correctly. Only then remove the marker durably and allow use of the store. A mismatch names the first differing group and changes nothing. On restart replace only a proven empty unfinished store, issue a new key and warn the owner to discard the earlier one. If proof fails, keep the files and refuse. The confirmed words are in the owner message catalog.
  - **Implementation, 2026-12-29 (#175).** Checkpoint the new database before showing the key. After a match write SQLite `user_version = 1` in the encrypted database, checkpoint again, then remove the marker durably. A verified 1 beside the marker means confirmation already happened. Remove only the marker and open normally. Only 0 with independent proof of an empty unfinished setup permits replacement of an existing store. Any other value beside the marker blocks replacement. The store format remains in `store_header.format_version`.
  - Earlier builds ignore this flag and cannot recognize a completed setup from it. Earlier completed stores can still have 0. Without the marker they open as before. If a marker is copied beside such a store with only its creation entry, no records and no other evidence, it remains indistinguishable from unfinished setup.
  - An unreadable or nonempty write-ahead log blocks replacement even if SQLite reports an empty store. A restore artefact beside the marker also blocks replacement. A safety folder or a damaged-store work copy that is not empty blocks both replacement and first creation, even without a marker.
  - If a stop during creation or cleanup leaves incomplete evidence, the next start refuses to replace the store. A failed deletion can leave only part of the setup. The owner cannot yet choose to discard it in Meep. T161 will provide that step.
- **Update 2026-11-30 (owner, D26; T051):** a first run writes `store.creating` before it makes anything and removes it, durably, before the recovery key is returned. A start that finds the file removes what that unfinished run made, keychain entry included, and makes the store again: the owner never saw that run's recovery key, and nothing in it is data. A store file without its `store.keys` and without the marker is not a first run; it is kept as it is and refused with `store-unreadable`.
