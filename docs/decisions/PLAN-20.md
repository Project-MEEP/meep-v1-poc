# PLAN-20: Damaged-store handling

- **ID:** PLAN-20
- **Status:** Confirmed (owner, 2026-11-20, as proposed in the plan for spec 002)
- **Date:** 2026-11-19
- **Owner:** Owner (proposed in the plan for spec 002)
- **Update 2026-11-28 (owner, D15-A):** a refused unlock must leave a store and its log as they were. `Store::open` proves the key on a read-only connection before any read-write open (T028, #54). Until that landed, the owner accepted at the #51 merge that a refused read-write open could checkpoint or remove the log beside the store.
- **Update 2026-12-31 (owner, #273):** a leftover copy that holds more than the live data is kept and the owner is told; version 1 has no automatic way back from it. How Meep decides: a leftover copy is deleted only when each of its files is the same as the live file or a beginning of it; any other copy, and one that cannot be read, is kept and the owner is told. All other leftovers are deleted as before. This amends "a leftover is deleted at the next start" below.
- **Update 2026-12-31 (owner, T104):** the whole data file is copied only when the read-only start check finds damage, not at every start. This amends "never open the damaged file in place" below for that check, which opens read-only. Built (T104): the states a start ends in are in research.md, D8.
- **Update 2027-01-01 (owner, DMG-02):** asked what to do with a damaged data file on a drive too broken to copy, the owner chose "Open original, view only": "You can still see and rescue what's readable. MEEP writes nothing to it." This amends "never open the damaged file in place" below for that case only: the files cannot be read whole, and the original is opened read-only. Built (T104), without the rescue backup, which is made from the copy.

## Decision

Never open the damaged file in place: copy `store.db` and `store.db-wal` byte-for-byte into a private temporary folder, hash the originals before and after, work on the copy, run key check, integrity checks, chain verification and a read-and-validate of every record; outcomes normal, read-only damaged, refused; rescue backup of fully valid records only; delete the copy afterwards.

## Alternatives considered

Open in place with an immutable flag (ignores log content); ask the owner to copy files by hand.

## Notes

The database engine can write when opening a log-mode file, so only a copy makes 'never modifies' provable (FR-029, SC-012).

Analysis fix (2026-11-19): the working copy is private (owner-only), holds only the encrypted store files, is deleted at the end of the session, and a leftover is deleted at the next start (FR-045, SC-017). A behavior spike proves that in-place open can change the file before the copy method is relied on.
