# Contract: Ports (what features may call)

The three capabilities from FOUND-01 and FR-025, described as behavior with the failure each can return. Names (spec 001) and the shared UI (spec 010) use only these; they never touch encryption, storage or the log directly. Signatures are shown as intent, not final Rust.

## RecordStore

| Operation | Behavior | Fails with |
|---|---|---|
| `save(address, content, provenance, events)` | Creates a record with a full envelope (id, account ID, address, provenance, `authority: none`, timestamps), a fresh record key, a `record_created` log entry and the calling feature's `events`, all in one transaction (FR-006, FR-015, FOUND-08) | `AddressInvalid{reason}`; `UnknownKind`; `DetailRefused{key}`; `StoreReadOnly`; `StoreFailed` (nothing changed) |
| `update(id, expected_updated_at, content, events)` | Replaces content in one transaction and appends a `record_updated` entry and the calling feature's `events`; refuses if the record changed since `expected_updated_at` so features can show the stale-save warning (NAMES-05) | `Stale`; `NotFound`; `UnknownKind`; `DetailRefused{key}`; `StoreReadOnly` |
| `read(id)` | Returns the envelope and decrypted content | `NotFound`; `Unreadable{id}` (the record cannot be decrypted or validated) |
| `list(address_prefix?)` | Returns envelopes, optionally for one feature's address | none beyond store state |
| `delete(id, events)` | One transaction: destroy the record key, delete the record, append `record_deleted` with only the date and the calling feature's `events` (FR-010, FR-011, FOUND-08) | `NotFound`; `UnknownKind`; `DetailRefused{key}`; `StoreReadOnly` |
| `apply(changes)` (FOUND-09) | Applies an ordered list of `save`, `update` and `delete` changes, each with its own `events`, in **one transaction**: every change and every event is validated first (stale checks included), then all land or none do. Each change is validated and then written, in order, inside the one transaction, so a change sees the changes before it (a second update of one record is `Stale`); the first failure rolls everything back, so nothing lands partly (D61-A). The log gets, for each change in the order given, the foundation's own entry and then that change's events. No intermediate state is ever stored | The error of the first failing change plus its position `index`; `StoreReadOnly`; `StoreFailed` (nothing changed) |

**Feature events (FOUND-08).** The calling feature passes `events`, a list of `{kind, details}` (the record concerned is the one the call is about). The foundation validates **every** event before writing anything, with the same rules as the change log: the kind must be registered and the detail keys must be registered for that kind, and details that look like content or key material are refused (FR-014, R8). The foundation's own entry (`record_created`, `record_updated` or `record_deleted`) is appended first, then the feature's events in the order given, all in the same transaction as the record change. One invalid event fails the whole call and nothing changes (FR-015).

**Multi-record changes (FOUND-09).** A feature operation that must change more than one record at once (for example names' "Make this my legal name", which retires the old Legal name and promotes another so that exactly one Legal name exists, R12) MUST use `apply`, never two separate calls. A single-record operation keeps using `save`, `update` or `delete`. A batch of one change behaves like the matching single call. The earlier "one record per call" limit of FOUND-08 is superseded.

Rules: addresses go through the shared checker on every save and update (FR-008); a failure leaves nothing changed (FR-015); a read-only store refuses every write operation with `StoreReadOnly` (FR-028); a store whose change-log head does not name its last entry refuses every write operation with `ChainBroken{first_seq}`, a data-integrity block (principle 26; FR-028, FR-029, FOUND-03), which in `apply` carries no position (D66-A, D67-A).

## ChangeLog

| Operation | Behavior | Fails with |
|---|---|---|
| `register_kind(kind, allowed_detail_keys)` | A feature declares an event kind and the only detail keys it may carry | `KindExists` |
| `register_address(address)` | A feature declares a whole address it owns (FOUND-13). `save`, `update` and every Address-type event detail are accepted only for a registered address, compared ignoring ASCII case; the original case is kept. `Address::parse` stays syntax-only and `from_stored` has no registry access | `AddressInvalid{AlreadyRegistered}` on a second registration; `AddressInvalid{Unregistered}` (`E-ADDRESS-UNREGISTERED`) on save, update or an event detail |
| `append(kind, record_id?, details)` (the foundation stores the record's alias, not the id, FR-048) | **Foundation-internal** (store-level kinds such as `store_created`, `backup_made`, `restored_from_rescue_backup`); features do not call it. Appends one entry at the end, linked to the previous; refuses detail keys that were not registered or that look like content or keys (FR-014) | `UnknownKind`; `DetailRefused{key}`; `StoreReadOnly` |
| `verify()` | Recomputes the chain from the genesis entry; returns the number of entries checked, or the first broken `seq` (FR-013) | `ChainBroken{first_seq}` |
| `read(range)` | Returns entries; there is no operation to change or remove an entry (FR-014) | none |

Features add entries only by passing `events` to `save`, `update` and `delete` (FOUND-08), so an entry and the change it describes are always in one transaction (PLAN-18). `append` is used by the foundation for store-level kinds (`store_created`, `restored_from_rescue_backup`, `backup_made`).

## KeyCustody

| Operation | Behavior | Fails with |
|---|---|---|
| `purpose_value(record_id, purpose, input)` | Returns a keyed, non-reversible value tied to the record's own key and the named purpose (for example the edit fingerprint, NAMES-02); meaningless after the record key is destroyed (FR-012) | `NotFound`; `RecordKeyDestroyed` |
| `destroy_record_key(record_id)` | Destroys the record's wrapped key; only `delete` and restore call it (FR-010) | `NotFound` |

Features never receive a record key, the store key or the recovery key. There is no operation that returns key material (FR-025, principle 15). Unlock methods and their wrapped copies of the data key (FOUND-12) are foundation-internal; no port exposes them, and v1.0 offers no way to add or replace one.

## BackupLedger (foundation-internal)

The record of owner backups. `meep-backup` reaches the store only through it, so the backup crate never depends on storage. Features do not call it (FOUND-08).

| Operation | Behavior | Fails with |
|---|---|---|
| `record_backup(as_of, record_count)` | In one transaction, sets the store's last successful backup time to `as_of` and appends `backup_made` with `AsOf` and `RecordCount` (owner decision D97-A). Returns the `seq` of that entry | `StoreReadOnly`; `StoreFailed` (both writes roll back) |
| `changed_after(snapshot_seq, own)` | Whether the change log holds an entry after `snapshot_seq` other than `own`, the seq `record_backup` returned. With `own` none, because recording failed (D98-A), every later entry counts (FR-042, SC-016) | `StoreFailed` |
| `last_successful_backup()` | The last successful backup time, or none before the first one (FR-044). Stored text that does not read is an error, never none | `StoreFailed` |

"Changed after" is decided by `seq`, never by clock time, so a clock that steps back cannot hide a later change.

## BackupFragment (contributed by each feature)

| Member | Behavior |
|---|---|
| `fragment_id()` | Stable id, for example `names`: lowercase letters, digits and hyphens, starting with a letter; `store` and `manifest` are reserved |
| `fragment_version()` | The `major.minor` version of the fragment's data, kept in the manifest (CHK042; owner decision D90-A) |
| `record_count(data)` | How many records `data` holds, counted the feature's way, so the count can be checked again from data read back or restored; none when `data` is not in the fragment's shape (owner decision D90-A) |
| `record_ids(data)` | The id of each record `data` holds, once per record, so the writer can check that every listed record is claimed exactly once by id; none when `data` is not in the fragment's shape. Its length must equal `record_count`. A record no fragment claims, one claimed twice, or an id the snapshot does not list refuses the backup with `BackupRecordsUnclaimed`, so a missing record and a duplicate cannot cancel (D152, DL27) |
| `export(snapshot)` | Returns the feature's data for the owner backup, read from one consistent snapshot (FR-041). It skips every id in `snapshot.key_destroyed()` and returns every other read `Err`, so the writer can refuse a backup with unreadable records (D145-C, D147); `record_count` then counts what was exported |
| `schema()` | Returns the machine-readable schema of that data (FR-036) |
| `readme_section()` | Returns the feature's part of READ-ME-FIRST.txt, including how its fields map to standard formats where relevant (FR-037) |
| `validate(data)` | Checks imported data against the feature's own rules and returns every problem found (FR-017) |
| `unknown_members(data)` | **Duty of every fragment** (XDL11's second half; EXE review of the R7 item): every member of `data` this version of the fragment does not read, which a newer version may have written, is reported as a named **warning**, never dropped silently (D152). A warning does not refuse the restore, which still needs the typed confirmation, as for the store data's `STOREVAL-06` (WDP-7c N1f). Member names only, never their values. The sample fragment's is `SAMPLE-07`: one warning whose location lists them all, sorted (`records[i].<name>` for a record's). Spec 001's names fragment inherits the duty |
| `apply(data, sink)` | Writes validated data through `RestoreSink`; a record that does not read is `BackupDamaged`, never skipped (D152, D154 a) |

The foundation's `Snapshot`, which `export` reads, is one consistent read of the store (FR-041): `as_of()`, `list(prefix)` and `read(id)`, plus `account_id()` and `log_head()` (the last change-log entry's `seq` and hash, FOUND-10), all from the same moment (owner decision D90-A). `log_hash_at(seq)` is the hash of the entry at `seq` as of the snapshot, `None` when the log has no entry there; a read that fails is its error, never "no entry" (T159; WDP-7c R5; directive 7c2a Q4). The store's snapshot reads the stored hash in its own transaction, so a later save is not seen; the stored hash is trusted, because the chain is verified at open and checked at every write's head, and an emptied log does not verify (DL35). The fake's computes its chain as its head does. `left_out()` is how many records the snapshot could not read and so left out of `list`, counted once when it is taken and the same on every call (D51-C, D54-A); what a non-zero count means for a backup is the writer's decision (D145). The fake's is zero unless a test sets it with `FakeSnapshot::set_left_out`. The store's snapshot (`Records::snapshot`, T092) opens its own read-only connection with no lock held, then under the write mutex begins its read transaction with the log head as the first read (checked as every write checks it) and takes `as_of`; a save made while it is open commits at once and is not in it. When it closes, the record store retries an owed checkpoint (D56-A, D101-A). `key_destroyed()` lists the records whose key alone was destroyed (D55-A), fixed when the snapshot is taken, in id order; they still list and still read as `Unreadable`, and they are not in `left_out` (D147). The partition is exact: every stored row is either listed or counted in `left_out`, never both, and `key_destroyed` is a subset of the listed records, so a damaged record whose key row is also gone counts as left out, not as destroyed.

## RestoreSink (owner decision D154 a)

Where a fragment's `apply` puts restored records. One method, `restore(record)`, takes a `RestoredRecord`: `id`, `address`, `provenance`, `created_at`, `updated_at` and `content`, kept as the backup holds them and never regenerated, so a restore reproduces each record exactly (SC-004). A fragment never calls `RecordStore::save` during a restore. A record id given twice, within one fragment or across fragments, is refused with `BackupDamaged`, the archive-integrity class (D91-B; directive 7c2a Q7). The storage sink is `Records::restore_records(fill)` (7c2b2): in one transaction of the staged store, `fill` hands the sink to the import, each record is written with its id, address, provenance and both times kept and its content sealed under a fresh record key, with no log entry of its own, and then one `restored_from_backup` entry with the date is appended (D154 a, I9, T097); an address no feature registered is refused, as a save refuses it (FOUND-13), and any error keeps nothing. `meep-core` provides `FakeRestoreSink` behind the `testing` feature, which keeps records in the order given, and `FakeStore` is a `RestoreSink` too, the fake of the staged store (R7 Q1).

## Restore preview (meep-backup)

`restore_preview(snapshot, source, fragments)` reads the archive from an `ArchiveSource` (a file, or an in-memory test double), checks it once and builds everything from that one check (WDP-7c R6); it writes nothing. It reads the source as a stream, once and in file order, as "Reading a supplied archive" in backup-archive-format.md says: nothing is held whole, and each fragment's data is validated and dropped before the next is read, so it holds one fragment's parsed data at a time (accepted risk AR-01, revision 2). A source whose length is over D159's 2 GiB total plus D168's 64 MiB archive overhead, or whose end record claims more than D168's 4,096 entries, is refused as damaged (`BackupDamaged`) before its central directory is read. A source that fails while it is read, for example a removed drive, is refused with `BackupUnreadable` (`restore-backup-unreadable`, D170 B3 a). Build criterion R8 is retired (D164, D166). Its `Preview` holds:

- `checked`: `Ready`, or `Refused` with every problem, the store data's (`STOREVAL-01` to `STOREVAL-05`, under `store`) before the fragments' in manifest order (FR-017, WDP-7c N1);
- `needs_replace_everything`: the live store is not empty (FR-017, T143);
- `history`: `None` when the check refused the backup, which is never compared (7c2a Q2); otherwise `History`: `Empty` (the live store is empty; no text is shown), `Same` (`restore-same-history`), `Back(n)` (`restore-goes-back` with `count`), or `CannotCompare` (`restore-cannot-compare`: another account, another entry at the backup's head, a head past the live one, or a rescue backup with no head) (FOUND-10, T159; D153; WDP-7c R5, item 12);
- `warnings`: named warnings that do not refuse the restore, which still needs the typed confirmation: `STOREVAL-06` names the store data's members this Meep does not know (N1f; D152, XDL11), then each known fragment's `unknown_members`, in manifest order (XDL11);
- `file_sha256`: the SHA-256 of the whole backup file, 64 lowercase hex characters, taken in the same read as the check. Prepare (7c2b) takes it again in its own one read and refuses the restore when it differs (WDP-7c R6 as restated; DL32);
- `pin`: what prepare must find again (`meep_core::restore::PreviewPin`, N11): the file's SHA-256 as bytes, the live store's change-log head seq, the backup's account id, and the known fragments' data size the manifest lists, which is the staged store's estimate for D168's free-space pre-flight. `None` when the check refused the backup.

`store_is_empty`, the one rule for "empty" (FR-017, T143), is `meep_core::restore::store_is_empty`, which the preview and prepare both call; `meep_backup::restore_check` re-exports it.

## Restore import (meep-core port, meep-backup adapter; directive 7c2b Q1)

`meep_core::restore::RestoreImport` is how prepare, in `meep-storage`, reads an archive it may not depend on (clean code A1; the shell composes them):

| Member | Behavior |
|---|---|
| `import(sink)` | One pass over the archive: it is checked as the preview checks it, each known fragment's data is checked against the fragment's own rules and handed to `apply(data, sink)` as it is read, and `Imported` is returned with the whole-file SHA-256 taken in that same pass (streaming condition a; R6 as restated, DL32), the store data, and the warnings. A source that fails at any point is `BackupUnreadable` (condition b, DL34), damage `BackupDamaged`, and a fragment whose data breaks its own rules `BackupDamaged`; the caller's transaction then keeps nothing |
| `compare(staged)` | Build criterion R7 (XDL11; FR-018, SC-004, DL20): the staged store, read through a snapshot of it, compared with what the last `import` handed the sink (view A), as stored (view C) and as re-exported by every known fragment (view B), each record reduced to its address, provenance, both times and content hash. Any difference, a record of another account, or a row the snapshot left out, is `RestoreMismatch { count }`, where `count` is the number of distinct record ids that differ plus the rows left out (R7 Q4) |

`meep-backup` implements it as `restore_import::StreamingImport::new(source, fragments)`, over the one archive check, with `restore_compare::PrintingSink` wrapping the staged store's sink so view A costs no second parse.

## Restore prepare (meep-storage, 7c2b2)

`restore::restore_prepare(records, key_store, import, pin, confirm, clock, space) -> Result<Prepared, RestoreRefusal>` prepares a restore (T093, T097; directive 7c2b section 3). `records` is consumed and its lock kept; `pin` is the confirmed preview's; `confirm` is `ReplaceConfirmation::NotNeeded` or `Typed(text)`, checked against "Replace everything" exactly when the live store holds data (DL18); `space` is the free-space port (`restore::space::FreeSpace`, D168). P1 to P6 run over three ports and one for the database work (`restore::prepare::PrepareStore`), so the model check runs the same code (`prepare_staged`). Nothing of the live store moves before commit (7c2b3).

- **P1**, touching nothing but a Done record's keychain work: the start-up route must be "open normally" or "finish Done"; a leftover restore folder refuses with `RestoreLeftovers`, another computer's Done record with `RestoreOtherComputer` (D3: it stays untouched); every name the restore makes must fit the platform's path limit (`RestorePathTooLong`, N17); a store with data needs the typed confirmation (`RestoreNeedsReplaceEverything`); and the free space must hold the estimate plus D168's margin (`RestoreNoSpace`).
- **P2:** this computer's id read back (`RestoreNoComputerId`, X4 c); the live head checked against the pin (`RestoreStoreChanged`, N11); the new store id chosen (N5); the live store checkpointed (TRUNCATE) and closed, and a write-ahead log not then empty refuses (`RestoreStoreBusy`, V6); its two files hashed.
- **P3:** the record, Prepared (failpoint `restore.record.prepared`). A volume without hard links fails this first record write, which gets its name by a link, with `RestoreNoHardLinks`.
- **P4:** `restore.staging/`; the link probe `link-probe` and `link-probe.2` (`RestoreNoHardLinks`, X10); the staged store with the new id and the pin's account, its key slots for a new data key, keychain key and recovery key (D155 a), and its keychain entry (`restore.keychain.set`).
- **P5:** the import in one `restore_records` transaction; its SHA-256 must be the pin's (`RestoreBackupChanged`); then the history verified, R7 (`RestoreMismatch`; `restore.staged.compared`), the staged store closed with no side file left (`RestoreStoreBusy`, N7; `restore.staged.closed`).
- **P6:** the staged files hashed, D168 checked again with their actual size, and the record, Staged (`restore.record.staged`).

Any failure after P2 rolls back in the call (`restore::rollback`): `restore.staging/` removed by its fixed names and then only if empty (N12, Z9), the new keychain entry deleted by the record's id and never the live one (N5, Z1), then the record removed by its exact names, or rewritten as Done with the entries still to delete (N6). Then the live store is opened again through the normal start path (W4). `RestoreRefusal { reason, reopened }`: `reopened` is `None` only when the rollback could not finish, and the next start finishes it.

`Prepared` holds the lock, the record and the new recovery key:

| Member | Behavior |
|---|---|
| `recovery_key()` | The new key, shown once (D155 a); showing it is remembered |
| `confirm_recovery_key(typed)` | D165's type-back: `KeyConfirmed` when `typed` is the key as shown, separators (spaces, tabs, line breaks, hyphens) ignored, so a pasted key is accepted (WCAG 2.2 SC 3.3.8); otherwise `KeyMismatch { group }`, the first group that differs, counted from 1 (`recovery-key-mismatch-group`). The digits are compared in constant time |
| `check_confirmed(confirmed)` | Whether a `KeyConfirmed` is this restore's (its key and its new store); commit (7c2b3) refuses any other with `RestoreKeyNotConfirmed` (Q6) |
| `cancel()` | Rolls back and opens the live store again: `Cancelled { reopened, key_not_used }`, where `key_not_used` is `restore-key-not-used` naming the key's ID when the key was shown (N19) |
| `Drop` | A `Prepared` dropped unused rolls back, best effort; a rollback that fails leaves the record, and the next start rolls back (N14) |

Start-up (`restore::at_start`) now acts on two more rows: `RollBack` of a Prepared or Staged record with nothing set aside in `restore.old/`, by the same rollback; and `FinishDone`, which retries a Done record's keychain deletes and removes the record once none is left. A rollback after the swap began, `RollForward` and the recovery-key path stay the stand-in `RestoreInconsistent` until 7c2b3 (known issue STANDIN-01).

## Restore commit, the safety copy and start recovery (meep-storage, 7c2b3)

`restore::restore_commit(prepared, confirmed) -> Result<Restored, RestoreRefusal>` (T093, T097; directive 7c2b section 4; D160, D161 S2, D165). `confirmed` must be this `Prepared`'s own (`RestoreKeyNotConfirmed` otherwise, rolled back, Q6). Commit runs over the file-system port, the keychain and the safety copy's verify (`restore::commit::commit_staged` with `CommitPorts`), so the model check runs the same code:

- **Swapping** record; an empty `store.db-wal` removed only while still 0 bytes, else `RestoreStoreBusy` (R3); `store.db-shm` removed by name (V6). **C0** `restore.old/`; **C1** both store files into it; **C2** both staged files into the store folder, checked there by hash (N9). Every move is `rename_no_replace`.
- **The safety copy's verify** (M13, Q3): `restore::safety::SafetyVerify`; the product's `SqliteSafety` opens `restore.old/store.db` with `immutable=1` (`Store::open_immutable`: no `-wal`, no `-shm`, no recovery) with the old keychain entry, and needs SQLCipher's page check clean, `quick_check` `ok` and the history verified (`checks_run`, the one place that rule lives); then both files are re-checked against the record's hashes (`commit::verify_safety_copy`). Failure: `RestoreNoSafetyCopy`, rolled back.
- **Committed**, naming `safety/<UTC>` (`YYYYMMDDTHHMMSSZ` from the clock at prepare; a folder of that name already there refuses prepare with `RestoreSafetyFolderExists`, Q7) and the old hashes; the old store's entry is never pending (D161).
- **F-s1** `safety/` and `safety/<UTC>/`; **F-s2** both old files moved in by name (both names proven by hash when a move was cut short); **F-s3** `restore.old/` and `restore.staging/` emptied of their fixed names and removed when empty (Z9); **Done**. The store then opens through the normal start, whose `FinishDone` removes the record.

`Restored { open, safety_folder, cleanup_pending }`: `open` is `Result<OpenStore, Refusal>` (the restore happened even if the open is refused, for example when the new keychain entry was lost and the new recovery key is needed); `cleanup_pending` names the F-step left, with the store open read-only until the next start finishes it (W2, Z5; `OpenStore::restore_finish_pending`). `Restored::message` is `restore-replaced` naming the folder, or `restore-finished-read-only`.

Start-up (`restore::at_start::at_start_with(fs, dir, keys, recovery)`, which `startup::start` calls with the owner's `Recovery`) now acts on every row: `RollBack` of any phase below Committed (`rollback::undo`, `undo_swap`: new files deleted by staged hash where the old file is proven aside, the RollingBack record, the moves back, the folders, the new entry, Done); `RollForward` (Z7: `store.keys` must name the new store, then F-s1 to Done; an F-step failing opens read-only); and the key path: with no key, `RestoreCannotTell { which: Some(Old | New) }` (`restore-ask-old-key`, `restore-ask-new-key`), with `Recovery::Lost`, `RestoreCannotTell { which: None }` (`restore-cannot-tell`); a key is checked against the slot copy the record's hash identifies, a wrong one is `WrongKey` and changes nothing, the right one adopts the record (written first with this computer's id, then the id to the keychain) and the same start rolls back or forward. A start-up rollback or roll forward that fails is `RestoreRecoveryFailed` (`restore-recovery-failed`, #164). `OpenStore::warnings` carries `restore-undone-at-start`, `restore-finished-at-start` or `restore-finished-read-only`.

**Keychain listing and M6b** (D190): `KeyStore::store_ids() -> StoreIds` (`Listed(ids)` or `CannotTell`, the provided default). `OsKeyStore` uses keyring-core's store `search` and lists only this service's store entries, never `meep-computer-id`. After a start that leaves nothing of a restore, `restore::sweep::sweep` deletes every listed entry whose id is neither the live store's nor any `safety/*/store.keys`'s; it deletes nothing when it cannot tell (no listing, a record or restore folder present, a slot file that does not read). I13 is amended to M6a (every kept store opens, with its entry or the recovery key the owner confirmed in the restore) and M6b (orphaned entries removed at a later start).

## Restore record and start-up routing (meep-storage, 7c2b1)

Foundation-internal; no feature calls them. They are public in `meep-storage` so the integration tests and the model check can drive them; the shell calls only `startup::start`.

- **The file-system port** (`restore::fs::RestoreFs`): `list`, `read`, `sha256`, `write_new` (create new, write, flush the content), `remove_file` (a file already gone is not an error), `create_dir`, `remove_empty_dir` (meep-durable's `remove_empty_dir_durably`: an empty folder only, never recursive, a folder already gone is not an error, then its parent folder is flushed; known issue DUR-01), `flush_dir` and `rename_no_replace` (meep-durable's order: link, flush the target's folder, remove, flush the source's folder; no fallback without hard links). Two adapters: `StdFs` over `std::fs` and `meep-durable`, and the in-memory persistence model in the tests (WDP-7c V10), which enumerates every state a power loss may leave.
- **The record** (`restore::record`): `store.restore.<N>`, one generation per change, canonical JSON with a SHA-256 checksum of every other member. `write_next` writes generation N to `store.restore.<N>.tmp`, flushes it, renames it without replacing, and only then removes every older generation and every temporary record file at or below N, by exact name, and flushes the folder (Revision 5 section 1, V1); it refuses, writing nothing, when the folder already holds generation N or a higher one. `read_highest` reads the highest generation only: `None`, `Valid`, `Unreadable` (torn, tampered, misnamed, or a name in the namespace that is no generation number) or `TooNew` (a newer format, major or minor: a record is never read with members it does not know; TPM ruling 10) (D1, V3 a, N21, R5). `remove_below` is called only after the start-up route acts (D2).
- **The computer id** (`keychain::ComputerId`): a random 128-bit id the keychain keeps under the fixed name `meep-computer-id` (WDP-7c N16). `KeyStore::computer_id` and `set_computer_id`; a key store that keeps none answers with an error (the provided default), which start-up reads as "cannot tell".
- **Routing** (`restore::route::route(record, observed, computer, keychain) -> Action`): a pure decision table, first match wins, ending in functional escalation (V5, D3, R4). `observed` is each of `store.db` and `store.keys` in the store folder, `restore.old/` and `restore.staging/`, identified by hash only below Committed (X1, Z7); `-wal` and `-shm` are never evidence (V6).
- **Start-up** (`restore::at_start`): runs in `startup::start` after the lock and before the first-run marker. The no-record and refusal rows are built; a refusal changes no file and no keychain entry (M10, I32). The computer id is made, best effort and silently, when there is no record and the keychain answered with none (Y1, Z2, Z10). While any restore artefact is in the folder, a start never makes a new store (N2); beside a leftover restore folder it refuses with `RestoreLeftoverFolder`, naming the folder.
- **Removing an empty leftover restore folder** (`restore::leftover::remove_empty_leftover(dir, folder)`, 7c2b1 item 5): the owner action the shell offers for that refusal. It takes the store lock, re-reads the folder when it runs (never the start-up observation), removes it only when it holds nothing at any depth, through meep-durable's `remove_empty_dir_durably` (not recursive; then the store folder is flushed; a folder already gone is not an error); otherwise `RestoreLeftoverNotEmpty`, and nothing is touched. A Meep that holds the store makes it refuse, as `discard_unfinished_first_run` does, with its own `RestoreLeftoverStoreOpen` naming the folder (D186). A removal or flush that fails is `RestoreLeftoverRemoveFailed`, naming the folder, with the I/O kind as its diagnostic cause (the desk's ruling on #157); a failure to list the folder stays `StoreFailed`.

## Test doubles

`meep-core` provides in-memory fakes of the three ports behind a `testing` cargo feature so other crates and features can be tested before the real store lands (BUILD-01). The fakes follow the same rules above.

The fake store starts, like the real store, with its genesis entry `store_created` at seq 0, so its first save is seq 1 and a fake snapshot always has a head (WDP-7c N2). A test that needs a store with no head, which the real store cannot be, builds that `Snapshot` explicitly in the test.

For R7 (7c2b2): `FakeStore::with_account(clock, account)` is a staged store of the backup's account, and `FakeStore` is a `RestoreSink`; `FakeSnapshot::set_left_out(n)` counts `n` rows no listing holds, and `FakeSnapshot::set_account_of(id, account)` makes one envelope report another account. `meep-storage` provides `keychain::FileKeyStore` behind the test-only `failpoints` feature: a keychain kept in one file, which a crash-test child process and the test that checks it share.
