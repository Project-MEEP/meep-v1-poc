# Meep-Directive-ORC_7c2b: the restore itself (DRAFT, not issued)

**Status: DRAFT for Executive Coordination's design review.** This is the rest of 7c2b, from WDP-7c Revisions 5, 5.1, 5.2 and 6, and the owner decisions D154 a, D155 a, D156 a, D157 b, D160, D161 S2 and D165. Its first item, R7 (XDL11), the staged store re-exported and compared, is `Meep-Directive-ORC_7c2b-R7_DRAFT.md`. That item is **referenced here, not repeated**: its section I is the interface P5 provides below. Byte-exact patches, counts and final break expressions are fixed on the prototype, as in earlier waves.

| Field | Value |
|---|---|
| Targets | Wave 7c2b of spec 002 (Story 5), as three PRs (section 0): T093 (restore through `restore_records`), T095 (the interrupted-restore table, now a generated model check plus kill rows), T096 (fidelity), T097 (one transaction for the data, one commit record for the swap), T143's "Replace everything" half. Build criteria R1 to R5 of Revision 5.2, **verbatim** in section 2; R6 (one pass, restated by the streaming item); R7 (XDL11, the first item); R8 lifted by the streaming item. M1 to M14 |
| Expected base | `origin/main` after #143, #141, N2, 7c2a and the streaming item, in that order (D166, EXE reviews of 2026-12-08) |
| Owner gates | D154 a, D155 a, D156 a, D157 b, D160, D161 S2, D165: Confirmed. Every new owner text ships as **Proposed** under the D167 batch (section 9) |
| Not in this wave | "Undo restore" and "Remove the safety copy" (Revision 6's two flows; **Q2**); the D165 first-run half (the first-run item, `confirm_first_run`); D163's sync-folder warning (own item); XDL13's outcome (D167 C1) |
| Standard | STD-02 |

**Stop-if facts (check before S1; stop and report if any is false):**
- F1. `meep-durable` exports `sync_dir`, `remove_durably`, `rename_no_replace` and `rename_no_replace_with`, with X3's order (link, flush the target folder, remove, flush the source folder).
- F2. `meep-core` has `RestoreSink`, `RestoredRecord`, `FakeRestoreSink` (7c2a) and `BackupFragment::record_ids` (#143). `FakeStore`'s log starts with `store_created` (N2).
- F3. `meep-backup` has the streaming `check_archive_from(source, visitor)` and an `ArchiveSource` test double that fails its read after N bytes (streaming item). `STREAMING` and `r8_guard.rs` are gone.
- F4. `Store::open_read_only` leaves `store.db` byte-identical (`store.rs`, V7). If it writes the main file, stop: the M13 verify plan (section 4.4) depends on it.
- F5. No `crates/meep-storage/src/restore/` exists, and `start()` checks `store.creating` before the `(has_store, has_slots)` match.

## Standing rules
- Tests first. Each PR's S1 commit holds only its tests and the directive; every S1 test fails, or fails to compile, on that PR's base, for the reason named.
- No trailers, no attribution, no local paths or account names in commits or PR text (COMMIT-ID, D2-A). Spec IDs in titles and bodies.
- Every break below is run by `breaks.sh` from `breaks/7c2b.breaks`, not claimed (L10). A model-check break must make the **generated** check fail, naming its invariant.
- No silent skip (D152, L12). No recovery path deletes by prefix or by guess (L11); every deletion is a fixed name (Z9) or a hash-matched name.
- Every finding goes into `docs/known-issues.md` in the PR that finds it.
- Invariants are enforced in code (tier 0): the live-id guard (Z1), "no store opened below Committed or Done" (Rev 5 section 2), "a safety copy is never deleted by a restore path" (M14).

## 0. The split (STD-02 size)
| PR | Contents | Depends on | Size (code + tests) |
|---|---|---|---|
| **7c2b1** | The file-system port and its two adapters (std over `meep-durable`; the in-memory persistence model, V10); the record in generations (section 1); `route()` as a decision table with its completeness test (R1); `start()` wired to `route()` for every **no-record and refusal** row (`OpenNormally`, `LeaveStrayFolder`, `RefuseOldStranded`, `RefuseRecordUnreadable`, `RefuseTooNew`); the computer id made at every start (Y1, Z2, Z10). No prepare, no commit | base | about 750 |
| **7c2b2** | `restore_prepare` P1 to P6 over the streaming import (one pass), R7 (the first item), the in-call rollback, `Prepared::cancel` and `Drop` (N14), D165's type-back token, the model check harness for the prepare half (crash points up to Staged), kill rows to Staged | 7c2b1 | about 850 |
| **7c2b3** | `restore_commit` C0 to C2, Committed, the safety copy (D161 S2: verify, then move into `dir/safety/<UTC>/`), Done, start recovery for every phase (`RollBack`, `RollForward`, `FinishDone`, the recovery-key path and adoption, Y2 to Y4, Z3), the full model check M1 to M14 including the second crash inside recovery, the remaining kill and injection rows (DL34 (ii)) | 7c2b2 | about 900 |

Total about 2,500 lines, against WDP-7c's 700. The difference is the generated model check (Revision 5 section 5), the safety copy (Revision 6) and D165, all added after that estimate. Each PR is reviewable alone and leaves `main` safe: 7c2b1 only adds refusals for artefacts no shipped code creates; 7c2b2's prepare is reachable only from tests until 7c2b3 adds commit (the shell has no restore button before 7c2b3).

## 1. The record (7c2b1)
`crates/meep-storage/src/restore/record.rs`:
```rust
pub(crate) const RECORD_PREFIX: &str = "store.restore.";      // store.restore.<N>, N a u64 parsed as an integer (R5)
pub(crate) const RECORD_FORMAT: FormatVersion = FormatVersion::new(1, 0);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Phase { Prepared, Staged, Swapping, Committed, RollingBack, Done }

pub(crate) struct RestoreRecord {
    pub format_version: FormatVersion,
    pub generation: u64,
    pub phase: Phase,
    pub old_store_id: StoreId,
    pub new_store_id: StoreId,                 // chosen at P2 (N5)
    pub old_files: Vec<(FileName, Sha256)>,    // exactly store.db and store.keys (V6)
    pub staged_files: Vec<(FileName, Sha256)>, // set at Staged
    pub computer_id: ComputerId,               // read back at P2 (X4(c))
    pub adopted_by_recovery_key: bool,
    pub keychain_pending: Vec<StoreId>,        // never a kept store's id (D161, M14)
    pub safety: Option<SafetyCopy>,            // set at Committed (M13): { dir: "safety/<UTC>", old_store_id, hashes }
    // checksum: SHA-256 of the canonical encoding of every field above, stored with them
}

pub(crate) fn write_next(fs: &dyn RestoreFs, dir: &Path, record: &RestoreRecord) -> Result<(), Error>; // Rev 5 s1 steps 1-4, then V1's sweep
pub(crate) fn read_highest(fs: &dyn RestoreFs, dir: &Path) -> RecordRead; // None | Valid(record) | Unreadable | TooNew
pub(crate) fn remove_below(fs: &dyn RestoreFs, dir: &Path, generation: u64) -> Result<(), Error>; // D2: only after an acting route
```
- **Write (Rev 5 s1):** remove `store.restore.<N+1>.tmp` by exact name; write it `create_new`, flush; `rename_no_replace` to `store.restore.<N+1>`; remove `store.restore.<N>`, flush the folder. **V2:** a new restore over a Done record `k` starts at `k+1` and carries `k`'s `keychain_pending`.
- **Read (D1, R5):** a `*.tmp` is never a record. Any generation file above the highest valid one, or files present with none valid, is `Unreadable` (V3 a, D1). A newer major format is `TooNew` (N21).
- **Sweep (V1 amended by D2):** generations below the chosen one are deleted only after `route()` returns an acting action, never on a refusal (M10).

## 2. `route()` (7c2b1)
`crates/meep-storage/src/restore/route.rs`, pure, no I/O:
```rust
pub(crate) fn route(record: &RecordRead, observed: &Observed, computer: ComputerIdRead, keychain: KeychainState) -> Action;
pub(crate) enum Action {
    OpenNormally, LeaveStrayFolder { folder: FolderName },
    RefuseOldStranded { folder: FolderName }, RefuseRecordUnreadable, RefuseTooNew,
    RefuseOtherComputer, RefuseInconsistent,
    AskRecoveryKey(Which),                  // Which::Old | Which::New, from the phase (Y3)
    RollBack, RollForward, FinishDone,
}
```
**Precedence (V5, D3, R4), first match wins:**
1. `RefuseTooNew`; 2. `RefuseRecordUnreadable`;
3. records below Done only: a different computer id gives `RefuseOtherComputer`; a Done record with a different id gives `OpenNormally`, record untouched (D3, V4);
4. evidence: `RefuseOldStranded`, `RefuseInconsistent` (**before** the key path, R4);
5. computer id missing or keychain unavailable, below Done: `AskRecoveryKey(Which)`;
6. phase: `RollBack` (Prepared, Staged, Swapping, RollingBack), `RollForward` (Committed), `FinishDone` (Done);
7. no record: `RefuseOldStranded` when a restore folder holds a store file `dir` lacks (R5: **any** such file), `LeaveStrayFolder` when it holds only files `dir` also has or none, else `OpenNormally`.
8. Functional escalation: anything unmatched is `RefuseInconsistent`.

Observed evidence uses hashes only where the phase allows (Swapping and RollingBack: yes; Committed and later: presence and `store_id` only, X1, Z7). `-wal` and `-shm` are never evidence (V6).

**Build criteria, verbatim (Revision 5.2):**
- **R1:** the completeness test asserts that a first match exists for every input class and that every row is reachable (about 26,000 cases), not "exactly one".
- **R2:** the RollingBack read-only open helps only after the moves back are done; the design says so. On a full disk, the new files are deleted from `dir` by their staged hash before the RollingBack record is written, which frees space for that write.
- **R3:** an empty `-wal` is removed before C1 only if it is still 0 bytes at that moment. Otherwise the restore rolls back with "store busy".
- **R4:** evidence refusals (`RefuseOldStranded`, `RefuseInconsistent`) are tried before the recovery-key path, so the owner is never asked for a key only to be refused, and adoption can never write a record first.
- **R5:** a stray restore folder missing **any** store file that `dir` lacks is `RefuseOldStranded`, and the message names the folder. Generation numbers are parsed as integers. A `*.tmp` file is never read as a record.

**`start()` (7c2b1):** after the test-feature guard and the lock, and **before** the `store.creating` check and the `(has_store, has_slots)` match (Rev 1 item 6, N2's "never fall through to `create()`"), `start()` reads the highest record, observes, reads the computer id and calls `route()`. 7c2b1 implements the no-record and refusal actions; `RollBack`, `RollForward`, `FinishDone` and `AskRecoveryKey` return `Refusal::Failed(Error::RestoreInconsistent)` until 7c2b2 and 7c2b3 implement them (unreachable on `main`: no shipped code writes a record). Then, with no record and no id, it makes `meep-computer-id` best effort and silently (Z2, Z10, Y1).

## 3. Prepare (7c2b2)
`crates/meep-storage/src/restore/mod.rs` (T097):
```rust
pub fn restore_prepare(
    records: Records,                   // consumed; keeps the lock (R6 of Rev 2)
    key_store: &dyn KeyStore,
    import: &mut dyn RestoreImport,     // the streaming one-pass import (Q1), from the preview's source
    pin: &PreviewPin,                   // the preview's whole-file SHA-256 and live head seq (N11, streaming s5)
    confirm: ReplaceConfirmation,       // NotNeeded (empty store) | Typed(String), checked against "Replace everything" (T143, NAMES-07, DL18)
    clock: &dyn Clock,
) -> Result<Prepared, RestoreRefusal>;

pub struct Prepared { /* the record's generation, ids, staged hashes, lock, the new recovery key */ }
impl Prepared {
    pub fn recovery_key(&self) -> &RecoveryKey;                                    // shown once (D155 a)
    pub fn confirm_recovery_key(&self, typed: &str) -> Result<KeyConfirmed, KeyMismatch>; // D165 set-time type-back
    pub fn cancel(self) -> Result<OpenStore, Refusal>;                             // rolls back (N14)
}
impl Drop for Prepared { /* cancel, best effort; a failed cancel leaves the record for the next start (N14) */ }
pub struct KeyConfirmed(/* private: only confirm_recovery_key makes one, bound to this Prepared's key id */);
pub struct KeyMismatch { pub group: usize }  // the first group that differs (D165, WCAG 3.3.8)
pub struct RestoreRefusal { pub reason: Error, pub reopened: Option<Result<OpenStore, Refusal>> } // W4, N10
```
`meep-core/src/restore.rs` (new port, **Q1**):
```rust
pub trait RestoreImport {
    /// One pass over the archive: check it, hand each known fragment's checked value to
    /// `apply(value, sink)`, and return the whole-file SHA-256 computed in that same pass.
    fn import(&mut self, sink: &dyn RestoreSink) -> Result<Imported, Error>;
}
pub struct Imported { pub archive_sha256: [u8; 32], pub store: StoreData, pub warnings: Vec<Problem> }
```
`meep-backup` implements it as `StreamingImport { source, fragments }` over `check_archive_from(source, ApplyVisitor)`. `meep-storage` depends only on `meep-core` (dependency arrows inward, A1).

**The steps (Rev 2 R3 as amended by Rev 3 to 5.2; each writes nothing outside `dir`'s fixed names):**
- **P1. Pre-flight**, touching nothing: `route()` on the current disk must give `OpenNormally` or `FinishDone` (a Done record's keychain work is retried first; V2 carries what still fails); a stray folder refuses `E-RESTORE-LEFTOVERS` naming it (N4, R7 of Rev 3). Path length (N17, `E-RESTORE-PATH-TOO-LONG`). `ReplaceConfirmation` against `store_is_empty` (DL18).
- **P2. Identity and close:** read back `meep-computer-id`; none refuses `E-RESTORE-NO-COMPUTER-ID` before anything is written (X4(c)). Choose `new_store_id` (N5). `PRAGMA wal_checkpoint(TRUNCATE)` and close; a non-empty `-wal` refuses in the call, "store busy" (V6). Hash `store.db` and `store.keys` into `old_files`. Check the live head seq equals `pin`'s (N11).
- **P3. Record Prepared** (generation k+1 per V2). Failpoint `restore.record.prepared`.
- **P4. Staging:** create `restore.staging/`, flush `dir`; link probe `link-probe` and `link-probe.2`, removed by those names (X10, `E-RESTORE-NO-HARD-LINKS`); `Store::create_with_account` in staging with the backup's account id, `slots::create`, the keychain entry under `new_store_id` (failpoint `restore.keychain.set`).
- **P5. One pass (streaming condition (a)):** `import.import(&printing_sink)` inside one `restore_records` transaction (D154 a), then `restored_from_backup`; **the returned `archive_sha256` must equal `pin`'s**, else discard staging, `E-RESTORE-BACKUP-CHANGED`. A read error at any point in the pass rolls back in the call (streaming condition (b), DL34). Then verify, **R7** (the first item, its S2.5 steps 3 to 5), close and checkpoint; `-wal`/`-shm` left in staging refuses (N7, I38). Failpoints `restore.staged.compared`, `restore.staged.closed`.
- **P6. Record Staged** with `staged_files` and their hashes. Failpoint `restore.record.staged`.
- **Return `Prepared`.** The shell shows the key, the owner types it back (D165), then calls `restore_commit`.
- **In-call rollback (before Swapping):** delete staging by fixed names (N12, Z9), the new keychain entry (N5's id), write RollingBack then Done (or remove the record when nothing is pending), reopen through the normal path (W4). A rollback after the key was shown carries `restore-key-not-used` with its key id (N19).

## 4. Commit, the safety copy, Done (7c2b3)
```rust
pub fn restore_commit(prepared: Prepared, confirmed: KeyConfirmed) -> Result<Restored, RestoreRefusal>;
pub struct Restored { pub open: OpenStore, pub safety: SafetyCopy, pub cleanup_pending: Option<Step> } // W2
pub struct SafetyCopy { pub folder: String /* "safety/<UTC>" */, pub replaced_at: OffsetDateTime }
```
`KeyConfirmed` is checked to belong to this `Prepared` (key id); a mismatch is `Error::RestoreKeyNotConfirmed` and rolls back in the call.

- **Swapping record** (failpoint `restore.record.swapping`). Remove an empty `-wal` by fixed name only if still 0 bytes (R3); remove `-shm` by fixed name (V6).
- **C0.** Create `restore.old/`, flush `dir` (`restore.old.created`).
- **C1.** `rename_no_replace` `dir/store.db` and `dir/store.keys` into `restore.old/` (`restore.old.moved@1..2`). A link failure maps to `E-RESTORE-NO-HARD-LINKS` and rolls back.
- **C2.** `rename_no_replace` each staged file into `dir` (`restore.new.moved@N`). Check every staged file in `dir` by hash, both stores closed (N9).
- **4.4 The safety copy verify (M13, D161 S2), still before Committed:** open `restore.old/` **read-only** with the old keychain key (`Store::open_read_only`, which leaves `store.db` unchanged, F4/V7), `quick_check`, verify the chain (`verify_store`, DL35), close; remove any `-wal`/`-shm` the open made there by fixed name; re-check `restore.old/store.db` and `store.keys` against `old_files`. Any failure rolls back in the call with `E-RESTORE-NO-SAFETY-COPY` (failpoint `restore.safety.verified`). (**Q3**: this is the one store opened below Committed, read-only.)
- **Committed record**, the commit point: `safety = { dir: "safety/<UTC of P2>", old_store_id, hashes }`, `keychain_pending = []` (the old entry stays while the copy is kept, D161). Failpoint `restore.record.committed`.
- **F-s1.** Create `dir/safety/` and `dir/safety/<UTC>/` if absent, flush each parent (folder creation is a name operation, V10).
- **F-s2.** `rename_no_replace` `restore.old/store.db` and `store.keys` into `safety/<UTC>/` (`restore.safety.moved@1..2`), identified by fixed name (V9). Replaces Revision 2's F1 to F3 (D160: nothing is shredded).
- **F-s3.** Remove `restore.old/` and `restore.staging/` side files by fixed names (Z9), then each folder if empty; a name outside Z9 stays and is reported (V3 b).
- **Done record** (V8), then the store is opened (the new key's keychain entry), then the record is removed once `keychain_pending` is empty (Z6, V1 sweep). A failed F-step returns `Restored { cleanup_pending: Some(step) }`: the store opens, the next start finishes (W2, Z5: on a full disk the new store opens **read-only** with `cleanup_pending`).
- **The keychain (M6 amended):** after any outcome, exactly one store keychain entry **per kept store**: the live store's, plus one for each safety copy (D161; I13 amended by Revision 6). The computer id is not counted.

**Start recovery (7c2b3):** `RollBack` walks Revision 2's R2 rule per file with Revision 3's W1 guard and W5 (evidence by hash, M8), then N7 (staged names not in `old_files` deleted by hash), the RollingBack record, the moves back, the folder flushes, the new keychain entry deleted (pending on failure, Y5 in the record), Done. `RollForward` from Committed redoes F-s1 to F-s3 by presence and `store_id` (Z7, V9), then Done. `FinishDone` retries `keychain_pending` (never a kept store's id, Z1 refuses the live id). `AskRecoveryKey(which)` checks the key against the hash-matched slot copy (Y4), then adopts: record first with the new computer id and `adopted_by_recovery_key`, then the keychain (Z3, Y2).

## 5. S1 tests (each with its break)
**7c2b1 (`crates/meep-storage/tests/restore_route.rs`, `restore_record.rs`, `restore_fs_model.rs`, `restore_start.rs`):**
| Test | Clause | Break |
|---|---|---|
| `route_has_a_first_match_for_every_input_class` (generated, ~26,000) | R1, V5 | RT1 |
| `every_route_row_is_reachable` | R1 | RT2 |
| one unit test per action row, plus the no-match escalation | V5 | RT3 to RT13 (one per row) |
| `evidence_refusals_come_before_the_key_path` | R4 | RT14 |
| `a_done_record_from_another_computer_opens_normally_untouched` | D3, V4 | RT15 |
| `a_record_write_is_flushed_before_the_old_generation_goes` | Rev 5 s1, X3 | RC1 |
| `a_torn_or_higher_unreadable_generation_refuses` | D1, V3 a | RC2 |
| `a_tmp_file_is_never_a_record` / `generations_parse_as_integers` | R5 | RC3, RC4 |
| `a_refusing_start_deletes_no_generation` | D2, M10 | RC5 |
| `stale_generations_are_all_swept_after_an_acting_route` | V1 | RC6 |
| `the_model_fs_loses_any_subset_of_unflushed_name_ops` | V10 (the model itself) | FM1 |
| `a_stray_folder_missing_a_live_file_refuses_and_names_it` | R5, N2, I35 | ST1 |
| `start_never_creates_a_store_while_a_restore_artefact_exists` | N2 | ST2 |
| `every_start_makes_a_computer_id_when_none` | Y1, Z10 | ST3 |

**7c2b2 (`restore_prepare.rs`, `restore_key_confirm.rs`, `crash/restore.rs`):**
| Test | Clause | Break |
|---|---|---|
| `a_store_with_data_needs_replace_everything_typed` | DL18, T143 | P1 |
| `prepare_imports_in_the_same_pass_that_hashes` (file changed after the preview; and mid-pass) | DL32, streaming (a) | S13 (split the pass) |
| `a_read_error_mid_stream_rolls_back_with_nothing_staged` (manifest, fragment, after the last entry) | DL34 (iii), streaming (b) | S14 (leave staging) |
| `a_full_disk_while_staging_rolls_back_in_the_call` | DL34 (i), M8 | P2 (rollback skipped) |
| `no_computer_id_refuses_before_anything_is_written` | X4(c) | P3 |
| `a_busy_wal_refuses_store_busy` | V6, R3 | P4 |
| `no_hard_links_refuses_before_c1` | X10, I44 | P5 |
| `a_restore_keeps_ids_times_provenance_and_content` | DL20, T093, T096, I6, I9 | P6 (restore through `save`) |
| `the_new_log_is_created_then_restored_from_backup` | I9, T097 | P7 |
| `cancel_and_drop_roll_back_and_reopen` | N14, W4 | P8 |
| `a_rollback_after_the_key_was_shown_names_the_key_not_used` | N19 | P9 |
| R7's S1.1 and S1.2 tests | R7 (XDL11) | V1 to V14, P1 to P3 of the first item (renumbered R7-V*, R7-P*) |
| `the_key_must_be_typed_back_before_commit` | D165 set | K1 (`confirm_recovery_key` accepts any text) |
| `a_mismatch_names_the_first_differing_group` | D165, WCAG | K2 |
| `a_pasted_key_with_spaces_and_dashes_is_accepted` | D165, SC 3.3.8 | K3 (paste-only separators refused) |
| `a_confirmation_for_another_prepare_is_refused` | D165 | K4 |

**7c2b3 (`restore_commit.rs`, `restore_safety.rs`, `restore_model.rs`, `restore_recovery.rs`, `crash/restore.rs`):**
| Test | Clause | Break |
|---|---|---|
| `model_check_full_restore_cancel_and_refused_prepare` (generated: every crash point, every subset, a second crash inside recovery) | M1 to M14 | MC1 to MC10 below |
| `no_commit_without_a_verified_safety_copy` | M13 | M13 (Committed written before the verify) |
| `no_path_deletes_a_safety_copy` | M14 | M14 (the Done phase deletes `dir/safety/`) |
| `a_restore_over_unreadable_rows_keeps_them_in_the_safety_copy` | XDL12, M13 | SC1 (verify skips `quick_check`) |
| `the_safety_copy_opens_with_the_old_keys_and_matches_the_old_hashes` | DL31, M13 | SC2 |
| `a_later_restore_keeps_every_earlier_safety_copy` | M14 | SC3 |
| `a_full_disk_after_committed_opens_read_only_and_finishes_next_start` | DL34 (ii), Z5, V8 | C1 (open writable) |
| `a_record_from_another_computer_is_refused_at_every_phase` | D157, I32, DL23 | C2 |
| `no_id_takes_the_key_path_and_the_right_key_adopts` / `a_wrong_key_changes_nothing` | I33, Y2 to Y4, M10 | C3, C4 |
| `the_key_path_never_asks_twice` | I40, M11, D165 use | C5 |
| `rollback_restores_the_old_files_byte_identical` | M8 | C6 |
| `a_failed_f_step_returns_cleanup_pending_and_the_next_start_finishes` | W2, I26 | C7 |
| kill rows `crash/restore.rs`: one per record write and per F-s step (Prepared, Staged, `staged.compared`, Swapping, `old.moved@1..2`, `new.moved@N`, `safety.verified`, Committed, `safety.moved@1..2`, Done, record removed), plus inside rollback and roll-forward | ties M1 to M14 to the real file system (Rev 5 s5) | each row's own expected outcome |

**Model-check breaks (Rev 5 s5, V11, Rev 6), each must fail the generated check on the named invariant:**
| Break | Change | Must fail |
|---|---|---|
| MC1 | a record written after its step instead of before | M1 |
| MC2 | no folder flush in the record write | M1 or M12 |
| MC3 | Committed recovery routed to `RollBack` | M1 |
| MC4 | the Z1 live-id guard removed | M2 |
| MC5 | a hash check in Committed | M5 |
| MC6 | the store opened before Done is durable | M8 or M12 |
| MC7 | lower generations swept on a refusal | M10 |
| MC8 | `keychain_pending` holds the old store id at Committed | M6 (amended) |
| MC9 | F-s2 deletes instead of moving | M13 |
| MC10 | a rollback deleting by prefix | M7 |

## 6. Breaks file (`breaks/7c2b.breaks`; expressions final on the prototype)
Format `ID | selector | test | file | perl`. The expressions below target the code shapes in sections 1 to 4; the builder fixes them on the prototype and every one must be run.
```
RT1 | -p meep-storage --test restore_route | route_has_a_first_match_for_every_input_class | crates/meep-storage/src/restore/route.rs | s/        _ => Action::RefuseInconsistent,\n//
RT14 | -p meep-storage --test restore_route | evidence_refusals_come_before_the_key_path | crates/meep-storage/src/restore/route.rs | s/(    if let Some\(a\) = evidence\(.*?\)\? \{ return a; \}\n)(    if let Some\(a\) = key_path\(.*?\)\? \{ return a; \}\n)/$2$1/s
RC5 | -p meep-storage --test restore_record | a_refusing_start_deletes_no_generation | crates/meep-storage/src/startup.rs | s/    if action\.acts\(\) \{\n        record::remove_below/    if true {\n        record::remove_below/
ST2 | -p meep-storage --test restore_start | start_never_creates_a_store_while_a_restore_artefact_exists | crates/meep-storage/src/startup.rs | s/        Action::RefuseOldStranded \{ folder \} => return Err\(Refusal::RestoreOldStranded \{ folder \}\),\n//
S13 | -p meep-storage --features failpoints --test restore_prepare | prepare_imports_in_the_same_pass_that_hashes | crates/meep-storage/src/restore/mod.rs | s/let imported = import\.import\(&printing\)\?;/let _hash_pass = import.import(\&NullSink)?; let imported = import.import(\&printing)?;/
S14 | -p meep-storage --features failpoints --test restore_prepare | a_read_error_mid_stream_rolls_back_with_nothing_staged | crates/meep-storage/src/restore/mod.rs | s/            return Err\(rollback_in_call\(/            return Err(no_rollback(/
K1 | -p meep-storage --test restore_key_confirm | the_key_must_be_typed_back_before_commit | crates/meep-storage/src/restore/mod.rs | s/if !typed_key\.ct_eq\(self\.recovery_key\(\)\) \{/if false {/
M13 | -p meep-storage --features failpoints --test restore_safety | no_commit_without_a_verified_safety_copy | crates/meep-storage/src/restore/commit.rs | s/(    verify_safety_copy\(.*?\)\?;\n)(    record::write_next\(.*?Phase::Committed.*?\)\?;\n)/$2$1/s
M14 | -p meep-storage --features failpoints --test restore_model | model_check_full_restore_cancel_and_refused_prepare | crates/meep-storage/src/restore/commit.rs | s/(fn finish_done\(.*?\{\n)/$1    let _ = fs.remove_tree(\&dir.join("safety"));\n/s
```
The remaining IDs in section 5 (RT2 to RT13, RT15, RC1 to RC4, RC6, FM1, ST1, ST3, P1 to P9, K2 to K4, SC1 to SC3, C1 to C7, MC1 to MC10, and the first item's R7-V and R7-P breaks) get their expressions on the prototype. None is optional.

## 7. Docs (each PR updates the ones it changes)
- `specs/002-foundation/contracts/ports.md`: `RestoreImport` (Q1); the restore flow (`restore_prepare`, `Prepared`, `confirm_recovery_key`, `restore_commit`, `RestoreRefusal`); the record and phases; I13 amended to one entry per kept store.
- `specs/002-foundation/contracts/backup-archive-format.md`: the restore steps, one pass with the hash at its end (R6, DL32), the safety copy.
- `specs/002-foundation/contracts/diagnostic-codes.md` and `owner-messages.md`: every new code and text in section 9, as Proposed.
- `specs/002-foundation/spec.md`: D156 a's Clarification for SC-005 and T095 ("the old store exactly, or the complete new store, never a mix"); CHK035 superseded by D160; FR-018 now checked per restore (R7).
- `specs/002-foundation/tasks.md`: notes on T093, T095, T096, T097, T143; the I-to-M map (section 8).
- `docs/known-issues.md`: rows closed (section 10) and any new findings.
- CaaS: `risks.md` (no change: AR-01 was amended by the streaming item), `lessons.md` (nothing new unless found).

## 8. The invariant map (Rev 5 s5 carry-over)
| Old clause | Now |
|---|---|
| I1, I2, I27, I29 | M1, M8 |
| I3, I17a, I17b, I23, I24, I30 | M3, M5 (I30 = X6's narrowed liveness) |
| I4, I10, I13, I31, I36 | M6 (amended per D161), M11 |
| I5, I8, I41 | M1, M12; I8's "old recovery key fails" is **withdrawn** with M9 (D160) |
| I6, I7, I9 | T093, T096 tests by name (DL20) |
| I11, I18 | **withdrawn** (M9 withdrawn by D160: the old key material is kept in the safety copy) |
| I12, I19 | `a_restore_keeps_…` (no keyless row after restore) |
| I14, I21 | M7 |
| I20 | DL32 test (S13) |
| I22, I26 | M1, W2 test |
| I25, I28, I43 | route() rows `RefuseRecordUnreadable`, `RefuseInconsistent` (Rev 5 replaced the plan) |
| I32, I33, I40 | C2 to C5 |
| I34 | M1 via MC2; `meep-durable`'s own probe tests |
| I35, I37, I38, I39, I42, I44 | ST1, route rows, P5 checks, `RefuseTooNew`, M12, P5 test |
| `.committed`, `swapped`, `rolled_back`, the pending file | withdrawn with their mechanisms (Rev 5) |

## 9. Owner texts, all Proposed for the D167 batch
Already in the batch (B1 to B14, A1, A2): `restore-replaced` (A1), `restore-new-recovery-key` (A2, keep the old key), `E-RESTORE-NO-SAFETY-COPY`, `E-RESTORE-INCONSISTENT`, `E-RESTORE-OLD-STRANDED`, `E-RESTORE-PATH-TOO-LONG`, `E-RESTORE-OTHER-COMPUTER`, `E-RESTORE-CANNOT-TELL`, `E-RESTORE-NO-COMPUTER-ID`, `E-RESTORE-NO-HARD-LINKS`, `restore-plan-too-new`, `restore-restart-to-finish`, `restore-key-not-used`, `restore-cleanup-pending`, the recovery-key prompt line, `restore-mismatch`, `E-RESTORE-BACKUP-CHANGED`.
**New for the batch (not yet in it):**
- `E-RESTORE-RECORD-UNREADABLE`: Revision 5 replaced the plan with the record, so B2 (`E-RESTORE-PLAN-UNREADABLE`) is renamed to this; same meaning.
- `E-RESTORE-LEFTOVERS`: a stray restore folder blocks a new restore (P1), naming the folder and saying it is safe to remove once Meep opens normally (N4).
- `restore-store-busy`: V6/R3, the store could not be closed cleanly; try again.
- `recovery-key-confirm` and `recovery-key-mismatch-group`: D165's type-back prompt and its mismatch text, naming the group.
- `E-RESTORE-KEY-NOT-CONFIRMED`: commit called with a confirmation for another prepare (an internal-error class; **Q6**).

## 10. Data-loss rows 7c2b closes
| Row | How | Proof (test, break) | PR |
|---|---|---|---|
| DL18 | Replace everything typed when the store holds data | `a_store_with_data_needs_replace_everything_typed`, P1 | 7c2b2 |
| DL19 | Never a mix: M1 to M14 over every crash point and persistence subset | `model_check_…`, MC1 to MC10, kill rows | 7c2b3 |
| DL20 | Fidelity, kept exactly (D154 a) | `a_restore_keeps_…`, P6; R7's tests | 7c2b2 |
| DL22 | The archive cannot change between preview and import: the hash at the end of the one pass | `prepare_imports_in_the_same_pass_that_hashes`, S13 | 7c2b2 |
| DL23 | A record from another computer refused, touching nothing; the key path when it cannot be told | C2 to C4 | 7c2b3 |
| DL24 | A stick removed mid-restore: a read error mid-stream rolls back in the call (supersedes "nothing is read after preview") | `a_read_error_mid_stream_…`, S14 | 7c2b2 |
| DL31 | A wrong or older backup over good data: the safety copy kept, verified, never auto-deleted | SC2, SC3, M13, M14 | 7c2b3 |
| DL32 | One pass, one check, one parse (R6 as restated) | S13 | 7c2b2 |
| **DL34, updated row** | **Removed drive:** the archive is no longer in memory; a read error during prepare's single pass rolls back in the call before Staged, with nothing half-staged and the live store and keychain untouched. **Full disk:** before Committed it rolls back in the call (M8); after Committed the new store opens read-only and the next start finishes (Z5, V8). Under D161 S2 the copy needs no space (a rename) | (i) `a_full_disk_while_staging_…`, P2; (ii) `a_full_disk_after_committed_…`, C1; (iii) `a_read_error_mid_stream_…`, S14 | 7c2b2, 7c2b3 |
| XDL11 | Fidelity half by R7 (first item); unknown-members half by each fragment's `validate` warning (EXE review) | the first item's tests, V14 | 7c2b2 |
| XDL12 | Unreadable rows kept exactly in the safety copy (S2) | `a_restore_over_unreadable_rows_…`, SC1 | 7c2b3 |
| XDL6/XDL14, restore half | The restore's new key confirmed by type-back before commit (D165) | K1 to K4 | 7c2b2 |
The WDP-7c table rows DL24 and DL34 are rewritten with this text when the design is finalised.

## 11. Checks (each PR)
```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo test -p meep-storage --features in-memory-key-store
cargo test -p meep-storage --features failpoints
cargo test -p meep-storage --features plaintext-test-store
cargo test -p meep-backup --features failpoints
cargo test -p meep-core --features testing
cargo test --test acceptance
bash tools/orc/breaks.sh breaks/7c2b.breaks <worktree>   # every break caught
```
The model check (7c2b3) is about 2.4 million runs, a few minutes (V10): **Q5** on where it runs in CI.

## 12. Finish (each PR)
Push, open a **draft** PR titled `Restore: <part> (002:T093, T095, T096, T097, T143; D154-a, D155-a, D156-a, D157-b, D160, D161-S2, D165; WDP-7c Rev 5-6)`. The body lists each test and its break, every test changed on purpose, the Proposed texts, the known-issues rows closed or added, and the I-to-M map. No attribution, no local paths. Wait for CI. Don't mark it ready or merge.

## Q. Open questions (each with a recommendation)
1. **Where prepare meets the archive.** Rev 1 put `restore_prepare` in `meep-storage` taking the archive and fragments, which would make storage depend on `meep-backup` in production (today only under `failpoints`). **Recommend** a `RestoreImport` port in `meep-core`, implemented by `meep-backup`'s `StreamingImport`, composed by the shell: both crates keep depending only on `meep-core` (A1), and the hash still comes from the same pass that applies (streaming condition (a)).
2. **Undo restore and Remove the safety copy** (Rev 6's two flows). **Recommend** their own item, 7c2c, right after 7c2b3: each is an owner action with its own texts and shell page, and M14 is provable without them (no path deletes a copy). Until 7c2c, a copy is removed only by hand, which the D167 text says.
3. **The read-only verify before Committed** (section 4.4) is the one store opened below Committed, against Rev 5's "no store opened before Committed or Done". **Recommend** allowing it: `open_read_only` leaves `store.db` unchanged (V7, stop-if F4), the side files it makes are not evidence (V6) and are removed by fixed name, and M13 requires "opens with its own keys". The model check covers a crash inside the verify.
4. **D165, "a restore's new key never confirmed is minted again at the next start by a durable rewrap".** With D155 a, the type-back happens **before** commit, so an unconfirmed key never reaches a committed store: leaving or a crash rolls back (Prepared/Staged), and the key is never used. **Recommend** dropping the re-mint for restores (no rewrap path is added, FOUND-02 item 3), and replacing its break with K1 (commit without confirmation). The first-run half is unchanged.
5. **The model check in CI.** **Recommend** its own CI job on Linux and Windows, required by `all-green`, with a fixed seed-free exhaustive enumeration; a time budget of 15 minutes, with a measured runtime reported in the PR.
6. **`E-RESTORE-KEY-NOT-CONFIRMED`** (a confirmation from another `Prepared`). The type makes this a programmer error, not an owner state. **Recommend** mapping it to the internal-error class (`InternalError`), with no new owner text; the diagnostic code stays.
7. **The safety folder's name.** `safety/<UTC>/` from P2's clock. **Recommend** `YYYYMMDDTHHMMSSZ` (no colons, valid on Windows), and refusing P1 if that exact folder exists (clock stepped back), rather than adding a suffix.
8. **A restore while earlier safety copies exist.** Revision 6 keeps every copy. **Recommend** no limit in 7c2b, a known-issues row for disk use (each copy is a whole store), and a health line listing copies in 7c2c.
9. **Kill rows on macOS.** The `crash_child` rows run on all three CI platforms today. **Recommend** keeping that; the model check carries the subsets, the kill rows only tie it to real file systems.

## Estimate
About 2,500 lines of code and tests across three PRs (7c2b1 about 750, 7c2b2 about 850, 7c2b3 about 900), plus about 150 lines of docs. Test counts: 7c2b1 about 30 (including the generated completeness test), 7c2b2 about 30 plus the first item's 17, 7c2b3 about 25 plus 14 kill rows and the generated model check. Breaks: 79 named (7c2b1 25: RT1 to RT15, RC1 to RC6, FM1, ST1 to ST3; 7c2b2 15: P1 to P9, S13, S14, K1 to K4, plus the first item's 17; 7c2b3 22: M13, M14, SC1 to SC3, C1 to C7, MC1 to MC10).

## EXE design review folded in (2026-12-08): OK, with the three-PR split 7c2b1 → 7c2b2 → 7c2b3
- **Size, in every PR body:** the growth from WDP-7c's estimate of about 700 lines to about 2,500 is the generated model check (M1–M14), the D160/D161 S2 safety copy and D165's type-back, all of which came after that estimate.
- **Q3, the invariant exception (7c2b3):**
  - The read-only open of the safety copy before Committed is allowed only if it cannot write. Open it with SQLite's `immutable=1` URI parameter, which creates no `-wal` or `-shm` and runs no recovery.
  - The exception is stated beside the invariant "no store opened before Committed or Done": *"except the safety copy's verify, opened immutable=1, proven byte-identical before and after (V7)"*.
  - Test `the_safety_copy_verify_writes_nothing`: SHA-256 and the listing of every file in the safety folder, before and after the verify, must be equal, with no `-wal` or `-shm` created.
  - Break M15 opens it read-write (drops `immutable=1` and uses the normal open). The test catches the created `-wal`/`-shm` or the changed bytes.
- **Q4, recorded as EXE's reading of D165:** the restore's new key is typed back before commit, so an unconfirmed key never reaches a committed store, and the re-mint is dropped for restores. This is implementation within the owner's "Confirm the key 2times when setting", not a new decision. Break K1 commits without confirmation.
- **Q8, disk space (7c2b2, P1 pre-flight, and checked again at P6):**
  - Safety copies are never auto-deleted (D160), so a full disk is the risk. The move into `safety/<UTC>/` is a rename on the same volume and uses no new space; the new store being staged does.
  - The pre-flight therefore refuses, touching nothing, with `E-RESTORE-NO-SPACE` (text Proposed, D167 batch), when the free space is below **the staged store's estimated size plus a safe margin**.
  - **Proposed margin:** the larger of 512 MiB and 10% of the volume's free space before the restore. **Proposed, folded into D168** (EXE recommends accepting). The margin is built as a single named constant, so the owner's answer changes one line.
  - The estimate is the archive's known-data size from the streaming pass. P6 re-checks with the actual staged size before Staged.
  - Tests: an injected free-space probe below the threshold refuses at P1; one that drops below it during staging refuses at P6. In both cases nothing is staged and the live store is unchanged.
  - Breaks D1 skips the P1 check; D2 skips the P6 re-check.
  - The known-issues row for safety-copy disk use stays open until the removal UI in 7c2c.
- **Q1, Q2 and Q5–Q9:** accepted as drafted.
- **Owner texts:** the six new texts, plus `E-RESTORE-NO-SPACE`, join D167 as Proposed.

## 7c2b1 prototype findings, ruled (TPM, 2026-12-08; proto/7c2b1 14b9e0c on proto/7c2a)
Built in full: the `RestoreFs` port with `StdFs` over meep-durable, the V10 persistence model, the generation record, `observe`, the pure `route()` (13 rows held as data, last row escalates), and `at_start`, with every refusal row and the computer id. Rulings on the builder's items:
1. **Accepted:** completeness over 144,000 input classes, not about 26,000. The class count is larger because each file in the store folder is old, new, unknown or absent; a restore folder can be absent or present and empty; adoption doubles the record classes; and both keychain inputs are enumerated in full. More coverage, same rule.
2. **Accepted** (evidence per phase): rollback phases prove each old file by hash in `dir` or `restore.old/`, and an unknown file refuses; Committed and Done need both files in `dir`. **Carried to 7c2b3:** Committed is checked against `store_id` (Z7) and the safety folder.
3. **Accepted:** hashes are used in Prepared and Staged too, which is conservative, since no store has been opened since P2.
4. **Accepted** (Rev 4 Y2): another computer's id on an *adopted* record takes the key path, not `RefuseOtherComputer`. It is added to the precedence list.
5. **For EXE:** N2 rule 3 applied literally means an empty stray restore folder with no store refuses start (`E-RESTORE-INCONSISTENT`) instead of creating a store. That is the safe direction, never `create()` over an artefact. The cost is that the owner must remove the folder by hand. TPM recommends keeping it, and adding the folder name to the text and a known-issues row.
6. **Accepted:** the computer id is made only on OpenNormally or LeaveStrayFolder, never on a refusal (M10); the read-back is P2's, in 7c2b2.
7. **Accepted** as transitional: acting routes sweep, then refuse with a stand-in until 7c2b2 and 7c2b3.
8. **Accepted:** the provided `KeyStore` methods default to an error read as "unavailable", and a wrong-length entry is never overwritten. Known-issues row KEY-01: the `OsKeyStore` computer-id path has no real-keychain test.
9. **Accepted** (record shape).
10. **Ruled: refuse.** A restore record with a newer **minor** version is refused (`E-RESTORE-TOO-NEW`), not read with unknown members ignored. Records drive deletions in 7c2b3, so ignoring an unknown member there could delete on a misread (D152). FR-039's newer-minor tolerance stays for data, where N1f warns. A test and a break are added.
11, 12, 13: **accepted** (names fail closed; the exact-name `.tmp` sweep for k ≤ N; `pub` visibility for the tests; `OldStranded` as an `Error` variant).
14. **Owner text (next batch):** add `{ $folder }` to B4 (`E-RESTORE-OLD-STRANDED`), so the message names the folder as R5 says.
15. **Next batch:** the codes `E-RESTORE-RECORD-UNREADABLE` (B2's text under that code), `E-RESTORE-TOO-NEW` (new text), and the four message ids.
16. **Accepted;** known-issues row STRAY-01: a stray folder is silent at start and is seen only at P1 (`E-RESTORE-LEFTOVERS`). A health warning is a candidate for 7c2c.
17. **Carried to 7c2b2 and 7c2b3:** the model gains keychain loss and reordering (V10), plus injected failures (disk full, failed flush).
18. Known-issues rows for the real 7c2b1 PR: items 2 (Z7 deferred), 5, 7, 8 (KEY-01), 13, 14 and 16 (STRAY-01).

### Item 5, EXE ruling (2026-12-08): keep the refusal and add an owner action, in 7c2b1
The refusal stays: start never calls `create()` over an artefact. A patient is never made to delete folders by hand, so 7c2b1 also ships the owner action **"Remove the empty leftover restore folder"**. TPM call: it goes in **7c2b1**, so the refusal never ships without its remedy.
- `pub fn remove_empty_leftover(dir, folder: RestoreFolder) -> Result<(), Error>` in `restore/at_start.rs` or a sibling module:
  - takes the store lock;
  - re-proves the folder is empty: no entries at any depth, re-read when the action runs, never taken from the start-up observation;
  - removes only that folder, through meep-durable (`remove_if_present` on the folder, then a folder flush of `dir`);
  - refuses with `E-RESTORE-LEFTOVER-NOT-EMPTY` if anything is in it, and touches nothing.
- The refusal text names the folder, `{ $folder }`, and offers the action. Both texts are Proposed for the next batch.
- Tests:
  - `removing_an_empty_leftover_folder_lets_start_continue`: after removal, start creates or opens normally;
  - `a_leftover_folder_with_a_file_is_not_removed`: one file at depth 2; refused, and the file is still there;
  - `a_file_that_appears_after_observe_stops_the_removal`: observe sees it empty, a file is then planted, and the action refuses (proves the re-read).
- Breaks:
  - LR1 drops the emptiness check;
  - LR2 uses the start-up observation instead of re-reading;
  - LR3 removes recursively, so a non-empty folder would be deleted.

### Item 5 and ruling 10 built (proto/7c2b1 ecde67b; verified by the TPM: 48 of 48 breaks caught, workspace 595/595)
- Ruling 10: a newer record format, minor included, is `TooNew` (RC10).
- Item 5: `remove_empty_leftover` (LR1 to LR4). Rulings on the builder's three points:
  1. **Accepted:** start beside a leftover folder now refuses with its own `E-RESTORE-LEFTOVER-FOLDER`, which names the folder and offers the action. The confirmed B3 text cannot name a folder. A Done record from another computer stays `E-RESTORE-INCONSISTENT`. Texts `restore-leftover-folder` and `restore-leftover-not-empty` are Proposed for the next batch.
  2. **Accepted, a recorded adaptation of EXE's "through meep-durable":** meep-durable has no folder removal. The removal is `std::fs::remove_dir` through the port, which refuses a non-empty folder by itself, a second guard behind the re-read. The flush is meep-durable's `sync_dir`. A removal failure, including a file that arrives after the check, reports `StoreFailed`, so LR1 stays detectable. A known-issues row records adding `remove_empty_dir` to meep-durable later (DUR-01).
  3. **Accepted:** the action refuses while Meep holds the store (`StoreReadOnly`), as `discard_unfinished_first_run` does.
