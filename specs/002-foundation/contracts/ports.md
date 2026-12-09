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
| `apply(data, sink)` | Writes validated data through `RestoreSink`; a record that does not read is `BackupDamaged`, never skipped (D152, D154 a) |

The foundation's `Snapshot`, which `export` reads, is one consistent read of the store (FR-041): `as_of()`, `list(prefix)` and `read(id)`, plus `account_id()` and `log_head()` (the last change-log entry's `seq` and hash, FOUND-10), all from the same moment (owner decision D90-A). `log_hash_at(seq)` is the hash of the entry at `seq` as of the snapshot, `None` when the log has no entry there; a read that fails is its error, never "no entry" (T159; WDP-7c R5; directive 7c2a Q4). The store's snapshot reads the stored hash in its own transaction, so a later save is not seen; the stored hash is trusted, because the chain is verified at open and checked at every write's head, and an emptied log does not verify (DL35). The fake's computes its chain as its head does. `left_out()` is how many records the snapshot could not read and so left out of `list`, counted once when it is taken and the same on every call (D51-C, D54-A); what a non-zero count means for a backup is the writer's decision (D145). The fake's is zero unless a test sets it with `FakeSnapshot::set_left_out`. The store's snapshot (`Records::snapshot`, T092) opens its own read-only connection with no lock held, then under the write mutex begins its read transaction with the log head as the first read (checked as every write checks it) and takes `as_of`; a save made while it is open commits at once and is not in it. When it closes, the record store retries an owed checkpoint (D56-A, D101-A). `key_destroyed()` lists the records whose key alone was destroyed (D55-A), fixed when the snapshot is taken, in id order; they still list and still read as `Unreadable`, and they are not in `left_out` (D147). The partition is exact: every stored row is either listed or counted in `left_out`, never both, and `key_destroyed` is a subset of the listed records, so a damaged record whose key row is also gone counts as left out, not as destroyed.

## RestoreSink (owner decision D154 a)

Where a fragment's `apply` puts restored records. One method, `restore(record)`, takes a `RestoredRecord`: `id`, `address`, `provenance`, `created_at`, `updated_at` and `content`, kept as the backup holds them and never regenerated, so a restore reproduces each record exactly (SC-004). A fragment never calls `RecordStore::save` during a restore. A record id given twice, within one fragment or across fragments, is refused with `BackupDamaged`, the archive-integrity class (D91-B; directive 7c2a Q7). The storage sink, which writes the staged store in one transaction, is 7c2b; `meep-core` provides `FakeRestoreSink` behind the `testing` feature, which keeps records in the order given.

## Restore preview (meep-backup)

`restore_preview(snapshot, source, fragments)` reads the archive from an `ArchiveSource` (a file, or an in-memory test double), checks it once and builds everything from that one check (WDP-7c R6); it writes nothing. It reads the source as a stream, once and in file order, as "Reading a supplied archive" in backup-archive-format.md says: nothing is held whole, and each fragment's data is validated and dropped before the next is read, so it holds one fragment's parsed data at a time (accepted risk AR-01, revision 2). A source whose length is over D159's 2 GiB total plus D168's 64 MiB archive overhead, or whose end record claims more than D168's 4,096 entries, is refused as damaged (`BackupDamaged`) before its central directory is read. A source that fails while it is read, for example a removed drive, is refused with `BackupUnreadable` (`restore-backup-unreadable`, D170 B3 a). Build criterion R8 is retired (D164, D166). Its `Preview` holds:

- `checked`: `Ready`, or `Refused` with every problem, the store data's (`STOREVAL-01` to `STOREVAL-05`, under `store`) before the fragments' in manifest order (FR-017, WDP-7c N1);
- `needs_replace_everything`: the live store is not empty (FR-017, T143);
- `history`: `None` when the check refused the backup, which is never compared (7c2a Q2); otherwise `History`: `Empty` (the live store is empty; no text is shown), `Same` (`restore-same-history`), `Back(n)` (`restore-goes-back` with `count`), or `CannotCompare` (`restore-cannot-compare`: another account, another entry at the backup's head, a head past the live one, or a rescue backup with no head) (FOUND-10, T159; D153; WDP-7c R5, item 12);
- `warnings`: named warnings that do not refuse the restore, which still needs the typed confirmation: `STOREVAL-06` names the store data's members this Meep does not know (N1f; D152, XDL11);
- `file_sha256`: the SHA-256 of the whole backup file, 64 lowercase hex characters, taken in the same read as the check. Prepare (7c2b) takes it again in its own one read and refuses the restore when it differs (WDP-7c R6 as restated; DL32).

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
