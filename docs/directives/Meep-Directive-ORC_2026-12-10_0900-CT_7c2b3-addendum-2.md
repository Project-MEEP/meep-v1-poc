# Meep-Directive-ORC_7c2b3 addendum 2: damaged live data (D197) and the limited sweep (D198)

Status: issued for 7c2b3 (#215). Base: feat/002-restore-commit at c5f5630. It amends directive 0632 section 4, the first 7c2b3 addendum and M13. Issues #210 (XDL12) and #211 (SWEEP-01). Owner texts: Confirmed on 2026-12-10 (D199), with three of them changed from section C (`restore-cannot-tell`, `restore-finished-at-start`, `restore-finished-at-start-unverified`). The wording of record is `specs/002-foundation/contracts/owner-messages.md`.

## A. Restore over damaged live data (D197, #210)

**M13, new wording:** "No restore reaches Committed unless the earlier store's files are set aside byte-identical, proven by hash, and named in the record. The record and the kept folder say whether the copy also verified. After any outcome the copy's hashes equal the pre-restore files'."

1. **Unreadable is its own state, never "empty" and never "no head".** `PreviewPin.head_seq: Option<u64>` becomes a `LiveHead` enum: `At(Option<u64>)` or `Unreadable`.
2. **Preview.** `restore_preview` accepts a live store whose snapshot cannot be taken. The caller passes "no snapshot: unreadable"; it never passes a made-up empty one. Then `needs_replace_everything` is true, the pin says `Unreadable`, and the history is a new `History::LiveUnreadable` with its own text. A history read that fails on a snapshot that did open gives the same result. This amends 7c2a Q4 ("a read that fails refuses the preview") under D197. `CannotCompare` is never shown for damage: its text says the histories differ, which would be untrue.
3. **P1.** A live snapshot that cannot be read counts as holding data, so "Replace everything" must be typed. Nothing else in P1 changes.
4. **P2.**
   - Head: compare `LiveHead` with the pin. Any difference refuses `RestoreStoreChanged`, including readable at the preview and unreadable now.
   - Store id: if the header cannot be read, use the slot file's id. Start-up already proved they match.
   - Pending log: if the live store was opened read-only because its health check failed, a `store.db-wal` that is not empty is part of the owner's data. Hash it at P2 and set it aside with the other two files. A sound store with a log that is not empty still refuses `RestoreStoreBusy` (R3).
   - A file that cannot be read to hash it refuses `RestoreNoSafetyCopy`. Nothing has been written at that point.
5. **Record.** `Hashes` gains an optional log hash, and `SafetyCopy` gains `verified: bool`. No release has written a record, so the format number stays; say so in the code and the PR.
6. **Commit.**
   - The log moves aside in C1 and must be gone from the store folder before C2 puts the new `store.db` there. An old log must never sit beside a new store.
   - After the moves, the hashes of every set-aside file must equal the record's, else `RestoreNoSafetyCopy` and an in-call rollback.
   - A C1 move that fails is also `RestoreNoSafetyCopy`, except a volume without hard links, which keeps its own refusal.
   - The existing verify (opens `immutable=1`, page checks, `quick_check`, chain) now gives `verified` true or false. It no longer refuses. With a log present the copy is `verified: false`, because an immutable open ignores the log.
7. **The kept folder.** F-s1 to F-s3 carry the log too. When `verified` is false, F-s2 also makes an empty file `did-not-verify` in `safety/<UTC>/`, flushed before `Done`, so the mark outlives the record. 7c2c reads it.
8. **Rollback and roll forward** treat the log by hash and fixed name like the other two files, at every crash point. A rolled-back damaged store is byte-identical, log included.
9. **Messages.** `Restored` and the start-up roll-forward outcome carry `verified` and choose the text by it (section C).
10. **Out of reach, record it.** A store that cannot be opened at all (damaged first page or `store.keys`) is refused at start, so no restore can begin from it. Add known-issues row `DMG-01` for this. Do not build it.

Tests, each with a break: a damaged page with no log; a damaged page with a pending log; a broken history; each through preview, prepare, commit and start. Assert the typed confirmation is required, the kept files are byte-identical, the mark is there, the new store is live and writable, and an old log is never beside the new store. Also: an unreadable file refuses; a readable pin then damage refuses `RestoreStoreChanged`; a sound store's behaviour and texts do not change. Extend the model check with a damaged live store with a log. Extend the kill rows for the log's move and the mark.

## B. The sweep only removes keys a restore made or replaced (D198, #211)

1. **The list.** The folder `restored-keys/` in the store folder holds one empty file per store id. Before P4 sets the new keychain entry, and after the Prepared record is durable, prepare adds the old and the new store id and flushes the folder. A failure rolls back in the call. An id already there is fine.
2. **Never pruned, never rewritten.** Under the strict reading (D189) a finished delete can be lost, so "no entry seen" does not prove the entry is gone. Two empty files per restore is the cost.
3. **The sweep** deletes an entry only if it is listed in the keychain, named in `restored-keys/`, and used by no kept store. All existing "cannot tell, delete nothing" rules stay. A missing folder, or a name that is not a store id, removes nothing.
4. A rolled-back restore leaves `restored-keys/` behind. It holds no data and blocks nothing: not start, first run, a later restore, or the leftover-folder action. Update the "nothing left" helpers to allow exactly this folder.
5. Path limit (N17): add the new longest names.
6. **Known limit, for the SWEEP-01 row:** a byte-for-byte copy of the same store folder shares its store id, and so its keychain entry. If that id was replaced by a restore here and its safety copy was removed by hand, the sweep removes the shared entry.

Tests, each with a break: another folder's entry survives a start that sweeps; every leftover a restore can make is still swept (a lost delete after a rollback, a hand-removed safety copy); the ids are listed before the keychain entry exists, at every crash point. In the model, put a foreign entry in the keychain from the start and assert it is never deleted.

## C. Proposed texts (word for word; "Proposed (7c2b3 batch 2, desk pending)")

| ID | Text |
|---|---|
| `restore-replaced` | Meep restored your backup. Your earlier data was kept, unchanged, as a safety copy in the folder { $folder }, and Meep never deletes it. Keep your old recovery key for as long as you keep that copy: you may need it to open the copy. |
| `restore-replaced-unverified` (new) | Meep restored your backup. Meep could not check your earlier data, which may be damaged, so it kept it exactly as it was in the folder { $folder }, and never deletes it. Some of it may not open again. Keep your old recovery key for as long as you keep that folder. |
| `restore-no-safety-copy` | Meep could not keep an exact copy of your current data, so it did not restore. Nothing was changed. Check that the drive that holds your data is connected and working, then try again. |
| `restore-cannot-tell` | A restore was interrupted, and Meep needs a recovery key to go on, so it has not changed anything. If you started the restore on another computer, open Meep there. Otherwise, find your recovery key, then open Meep again. |
| `restore-ask-old-key` | A restore was interrupted and must be undone, but this computer's password store does not have the key for your earlier data. That data is still saved. Type the recovery key you had before the restore to undo it. |
| `restore-ask-new-key` | A restore was interrupted after your backup was put in place, but this computer's password store does not have its key. Your data is still saved. Type the new recovery key the restore showed you to finish it. |
| `restore-undone-at-start` | unchanged |
| `restore-finished-at-start` | unchanged; shown only when the copy verified |
| `restore-finished-at-start-unverified` (new) | A restore was interrupted after your backup was put in place, so Meep finished it when it started. Your restored data is open. Meep could not check your earlier data, which may be damaged, so it kept it exactly as it was in the folder { $folder }. |
| `restore-recovery-failed` | A restore was interrupted, and Meep could not finish putting your data in order when it started, so it has not opened it. Your data is still saved in its folder. Close Meep and open it again. If this keeps happening, do not move or delete anything in that folder. |
| `restore-finished-read-only` | unchanged |
| `restore-safety-folder-exists` | unchanged |
| `restore-live-unreadable` (new; the preview) | Some of your current data could not be read, so Meep cannot say how much this restore would change. Before it restores, Meep keeps your current data exactly as it is now. |

## D. Additions after issue (the coordinator, 2026-12-10)

1. **Silent recoveries at start.** `roll_back` and `roll_forward` (`restore/at_start.rs`) returned `Proceed::BesideRecord` when they finished but keychain work was left, so the owner got no message. In that same start the owner must still see `restore-undone-at-start`, or `restore-finished-at-start` (the unverified variant when the copy did not verify). What `BesideRecord` does today stays: start never makes a new store beside a record, and the sweep does not run. A later start that only retries a Done record's keychain work stays silent, because the owner was already told. An in-call commit or rollback must not show a start-up message as well as its own.
2. **Both finished-at-start outcomes carry the safety copy's folder,** even though `restore-finished-at-start` does not use it yet. The desk may add { $folder } to that text. No wording changes now.
3. **Known-issues rows, with their issue numbers:**
   - DMG-01: issue #218.
   - DMG-02 (new, Medium, open): issue #219. A data file the drive cannot read fails the hash, so every restore over that store is refused with `E-RESTORE-NO-SAFETY-COPY` while the fault lasts; nothing is changed.
   - SHAREDKEY-01 (new, Low, open): issue #220. The shared-keychain-entry limit of section B item 6 moves into this row; SWEEP-01 closes and points to it.
   - TOLD-01 (new, Low, open): issue #221. A stop after the Done record is written and before the result is shown leaves no message at the next start. No fix is built here.
4. **The live files are proven again before anything moves.** Before the Swapping record is written, commit hashes the files the record names in the store folder, a damaged store's log included, and compares them with the record. A file that changed or became unreadable since prepare is `RestoreNoSafetyCopy`, found while nothing has moved, so the rollback from Staged finishes in the call and the live store opens again. One proof function serves this check and the one after the move, which stays. A sound store with a log that is not empty is still `RestoreStoreBusy`, and an empty `-wal` still lets it go on. What is left is a change between this check and the move, recorded in DMG-02.
