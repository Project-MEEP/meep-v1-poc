# FOUND-16: Keep evidence of a damaged write-ahead log

- **Date** 2026-12-29
- **Status** Owner confirmed the warning, refusal and torn commit rule. The owner confirmed retention after deletion on 2026-12-29.
- **Refs** #262, FOUND-WAL, FOUND-02, PLAN-20, FR-024, FR-045, #273

## Standards alignment

| Element | Standard | Disposition | Reason |
|---|---|---|---|
| Inspection | [SQLite file format, section 4](https://sqlite.org/fileformat2.html#walformat) | Adopt | Check the readable prefix without replaying any page. |
| Publication | meep-durable private folders, exclusive creation, flush and no-replace publication | Adopt | Keep earlier evidence and fail closed on an unverified copy. |
| Retention | PLAN-20 and FR-045 | Adapt | Keep the evidence apart from the disposable working copy and restore safety folders. |

## Decision

An intact older state can pass the history check when SQLite stops reading the pending log early. Before opening a sound store for writing, inspect the log under the store lock. Warn and keep copies if a damaged header has frame data or an apparent commit lies beyond the readable prefix. A short final frame with the complete, nonzero commit field counts even if it was an interrupted write (owner, 2026-12-29). A short frame without that evidence stays quiet.

This is a warning about possible loss. Checksums cannot establish provenance. A valid foreign log can pass this check. The existing store identity and health checks still apply. A lost suffix that ends on a valid boundary, or a lost commit field, can leave no evidence. After a reset SQLite can retain old frames. An older first salt by serial arithmetic and a different second salt suggest reuse. Damage imitating both can go unseen.

Before spending space, compare any previously published pair by length and fresh hashes of both live and retained files. Reuse a match only after checking its log again and ruling out a hard link to either live counterpart. Otherwise require room for both files and the restore margin (D168, the larger of 512 MiB or ten percent of free space). This estimate cannot reserve space against other writers.

Reserve a new private `wal-copies/pending-<id>/` per preservation attempt. Keep only the encrypted `store.db` and `store.db-wal`. Compare lengths and hashes against the originals before and after copying, flush, then publish the log's final name without replacement. A failure stops writable opening. On error remove only the unpublished files this attempt created, so repeated failures do not consume the space the owner frees. A crash can leave a partial folder. That is evidence against fresh setup, never a source for automatic restore. After a proven copy and successful writable open, try a truncating checkpoint. If it is busy or fails, continue with the warning. A later start may see the same damage again. Never sweep this tree as a working copy. A pending warning survives a restart while its pair is available. A missing or unusable old reminder is left alone and reported once per scan by a fixed diagnostic code without a path. Only the pair required by the current start must pass verification to allow writable opening. After the owner sees it, acknowledgement changes the directory name to `<id>`. A crash before acknowledgement can show the warning again. The warning names the stable wal-copies folder. A restart matches pending pairs by the SQLCipher database salt, a reminder hint only. It is never proof of identity or a reason to replay a page.

On Unix a symbolic link to a data file uses the resolved target's log. If that log suggests damage or the target or log cannot be checked, Meep stops without changing either file. Keeping a copy through a link is deferred. The approved refusal's disk-space advice does not address this case.

## Free space

On 2026-12-30 the owner approved fs4 1.1.1 for this reading only, with default features off. StoreVolume implements the existing FreeSpace port with available_space on the existing store folder. Windows can return a volume reading even for a missing folder, so the reading never proves existence. An unavailable reading refuses a new copy. A verified identical pair needs no new copy.

## Keys and deletion

The live `store.keys` can unlock the pair while the store key remains the same and a matching keychain entry or recovery key is available. The archive has no key slots of its own. A different store after a restore can have a different key. No recovery is promised.

**Confirmed by the owner on 2026-12-29** Keep and say so. A pre-deletion copy can contain both the sealed record and its wrapped key even after a live checkpoint. FR-010 excepts backups, restore safety copies and pending log copies. The delete confirmation names the retained copies. Deleting a record never deletes them. Discarding unfinished setup must refuse archive evidence. A future whole-store destruction operation must scan and remove this tree too. No such operation exists today.
