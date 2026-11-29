# Meep-Directive-ORC_2026-11-28_2030-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-engine-spike` off `main`: spec 002 T028 (engine behavior spike) and the owner's D15-A (a read-only key check before the read-write open) |
| Expected head | `main` at `89d6601` (#52 merged). If `main` has moved, run `git diff --name-only 89d6601 origin/main`. Continue only if none of the files this directive names changed; otherwise stop and report. A merged #53 (CI guard) touches none of them. |
| Supersedes | Nothing. Carries out the "A with T028" half of D15-A. |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** sending this carries out **D15-A**, given by the owner at the #51 merge on 2026-11-28 ("S-D2 residual, read-only key check with T028"). It accepted, for now, that a refused open can remove a log beside the store file, and moved the fix (prove the key on a read-only connection first) into this PR. Two details are the orchestrator's reversible choices (H-01), told to the owner in the merge ask:
- the read-only proof also checks for the `store_header` table
- after the read-only connection closes, `open` removes only a side file that this open made (F4)

**Instruction IDs:** `Meep-Directive-ORC_2026-11-28_2030-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B, 2026-11-27):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a test; otherwise answer the thread and stop. Then send the A6 report.
- Tests first for product changes: the S3 test commit comes before the S4 code, and its message says it fails. The S1 engine tests describe the engine, not Meep code, so they pass when first written. Say so in their commit message.
- Before using any new name, test name or ID, check that it isn't already taken.
- **EXACT** blocks land verbatim, copied with a file tool (Edit or Write), not through shell command text.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing, and on any Stop-if.
- Test-name checks pair `grep` with `cargo test`, because `cargo test` passes when no test matches.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A). Synthetic data only. No local paths in any file, commit, PR title, PR body or comment; use `<repo>`. CI checks the PR title and body once #53 is merged, and a body edit then re-runs CI, so make body edits in one save.
- Don't install anything. If `scripts/check-windows-prereqs.ps1` reports a missing prerequisite, stop and report.
- **History note:** `main` was rewritten on 2026-11-28 (owner decision D14-A). Branch only from the current `origin/main`.

## Verified facts (orchestrator, `main` at `89d6601`, 2026-11-28 20:30 CT)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `crates/meep-storage/src/store.rs`:
  - `open` (lines 98-108) has a doc comment, lines 101-105, saying a refused read-write open "may still checkpoint" the log.
  - `open_with` (lines 194-228): an absolute-path check, a missing-file check, a short-file check (`MIN_STORE_FILE_BYTES`, lines 200-209), then **one read-write connection** (lines 210-211), `start` (212-215) and a `store_header` check (216-226).
  - `start` (lines 241-292) runs `cipher_log_level`, `cipher_memory_security`, the key (keyed path only), `cipher_compatibility` and the first read (lines 245-276), then the journal and other pragmas and the read-back (lines 277-291).
  - Test-only `trace` steps mark the first five.
  - The unit test `memory_security_is_on_before_the_key_is_applied` (lines 468-500) expects exactly the keyed list `["cipher-log-level", "memory-security", "key", "cipher-compatibility", "first-read"]` for both `create` and `open`, and the plain list (the same without `"key"`) for `create_plaintext` and `open_plaintext`.
  - File-name constants `STORE_FILE`, `STORE_WAL_FILE` and `STORE_SHM_FILE` are at lines 18-20.
- F2. `crates/meep-storage/tests/store_core.rs`:
  - helpers `key`, `clock`, `store_path`, `create_closed` and `dir_entries` (lines 16-36)
  - `WAL_FILE` and `SHM_FILE` (lines 199-200)
  - `a_wrong_key_open_keeps_the_committed_data` (lines 228-280) builds a crash-state copy: a store whose extra rows exist only in its `-wal`, copied while a raw keyed connection is still open. Reuse that recipe.
- F3. **Measured by the orchestrator on this PC** (bundled SQLCipher 4.20.0; a throwaway test, raw `rusqlite` connections, page size 4096). The tests below must prove these again; they are facts for this directive, not for the record.

  | Case | `store.db` | `-wal` | `-shm` |
  |---|---|---|---|
  | Crash-state copy, read-write open in place, **right** key, one read | changed (4096 to 8192 bytes) | removed | removed |
  | Same, **wrong** key (`SQLITE_NOTADB`, extended code 26) | changed | removed | removed |
  | Crash-state copy, **read-only** open, right or wrong key | byte-identical | byte-identical | created (32768 bytes) when absent, rewritten when present |
  | Closed store (no side files), read-only, right key | byte-identical | created, **0 bytes** | created |
  | Closed store, read-only, wrong key | byte-identical | none | none |
  | 8192 synthetic bytes as `store.db` plus 4120 synthetic bytes as `-wal`, read-only | byte-identical | byte-identical | created |
  | Same, read-write (today's `open`) | byte-identical | **removed** | none |

  - After a read-only wrong-key probe, removing the `-shm` it created and then opening read-write with the right key read every committed row.
  - `PRAGMA cipher_integrity_check` on a clean store returned no rows. After one byte at offset `2 * 4096 + 100` was flipped, it returned one row, `HMAC verification failed for page 3`.
  - Unencrypted WAL database with `secure_delete = ON`: a planted sentinel was in `store.db` after a truncating checkpoint, and gone from `store.db` and its `-wal` after `DELETE` and another `wal_checkpoint(TRUNCATE)`. With `secure_delete = OFF` the sentinel stayed in `store.db`.
- F4. From F3: a read-only probe never changes `store.db` or an existing `-wal`, but it can leave behind a `-shm`, or an empty `-wal`, that did not exist before. A leftover side file makes a later `create` refuse with `StoreExists` (store.rs line 159), so the probe cleans up only what it made.
- F5. `specs/002-foundation/research.md`:
  - The verification log table header is lines 7-8.
  - Line 15 is the row starting `| SQLite and SQLCipher behaviors`, which says they were not machine-verified.
  - Line 21 starts `- **Done and verified:**` under "Spike status".
- F6. `specs/002-foundation/tasks.md` line 69 is `- [ ] T028 [P] Behavior spike with tests …`.
- F7. CI runs tests on Linux in the `unit` job (`cargo test --workspace`, then `cargo test -p meep-storage --features plaintext-test-store`) and on Windows in `build-windows` (`cargo test --workspace`). So the feature-gated test in S1 runs on Linux CI and locally.
- F8. None of the test names, function names or trace step names this directive introduces exist on `main`.

**Hints to check, not facts:**

- H1. F3 was measured on Windows only. Linux and the CI runners may differ in side-file details (sizes, whether `-shm` is rewritten). Assert only what S1 and S3 say.
- H2. If a read-only connection to a store in a directory the process can't write to fails with `SQLITE_CANTOPEN` or `SQLITE_READONLY_CANTINIT`, that is not covered here; report it if you see it.

---

## S0. Record

- **S0.1** Create branch `feat/002-engine-spike` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-28_2030-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-28_2030-CT.md`

## S1. Engine behavior tests (T028)

- **S1.1** Create `crates/meep-storage/tests/engine_behavior.rs`. Its first line is a `//!` comment saying these tests prove engine claims the plan relies on (T028; PLAN-14, PLAN-16, PLAN-20), with raw `rusqlite` connections where the claim is about the engine itself. Give each test a comment naming the FR and decision it covers. Use `tempfile` directories and synthetic bytes only. A test-local helper that opens a raw keyed connection may build `PRAGMA key` with `format!`, as `store_core.rs` already does; CI's static-SQL check covers `src/` only. Add these tests:

  | Test function | What it does and asserts |
  |---|---|
  | `an_in_place_open_changes_a_store_with_a_pending_log` | FR-029, PLAN-20. Build a crash-state copy (F2 recipe). Record the bytes of `store.db` and `store.db-wal`. Open the copy **in place** with a raw read-write connection and the **right** key, run only `SELECT count(*) FROM sqlite_master`, and drop the connection. Assert that `store.db` differs from before, or that `store.db-wal` is gone or differs. Assert also that the right key still reads every committed row. |
  | `cipher_integrity_check_flags_a_corrupted_page` | FR-010, PLAN-14. `Store::create`, then a raw keyed connection inserts 20 rows of `randomblob(1000)` into a test table and runs `PRAGMA wal_checkpoint(TRUNCATE)`, then the connection is dropped. A fresh raw keyed connection's `PRAGMA cipher_integrity_check` returns no rows. Flip one byte at offset `2 * 4096 + 100` of `store.db`. A fresh raw keyed connection's `PRAGMA cipher_integrity_check` returns at least one row, and one row contains `page 3`. |
  | `secure_delete_zeroes_freed_content` | `#[cfg(feature = "plaintext-test-store")]`. PLAN-16, FR-015. `Store::create_plaintext`, then drop it. A raw unencrypted connection sets `PRAGMA secure_delete = ON`, inserts the synthetic sentinel `MEEP-T028-SENTINEL-7F3A9C` and one other row, and runs `PRAGMA wal_checkpoint(TRUNCATE)`. Assert the sentinel bytes are in `store.db`. Delete that row, run `PRAGMA wal_checkpoint(TRUNCATE)` again, and assert the sentinel bytes are in neither `store.db` nor `store.db-wal` (if present). |
  | `secure_delete_off_leaves_freed_content` | `#[cfg(feature = "plaintext-test-store")]`. The control that proves the scan can see a leftover: the same steps with `PRAGMA secure_delete = OFF`, and the sentinel is still in `store.db` after the delete and checkpoint. |

- **Stop if:**
  - `an_in_place_open_changes_a_store_with_a_pending_log` fails, so an in-place open does **not** change the files. PLAN-20's reason for copying damaged stores would no longer hold, and revisiting PLAN-20 is an owner decision. Report the before and after sizes.
  - Either of the other two claims fails. Report the output.
- **Accept when:**
  ```
  for t in an_in_place_open_changes_a_store_with_a_pending_log cipher_integrity_check_flags_a_corrupted_page secure_delete_zeroes_freed_content secure_delete_off_leaves_freed_content; do grep -q "fn $t" crates/meep-storage/tests/engine_behavior.rs || { echo "missing $t"; exit 1; }; done \
  && cargo test -p meep-storage --test engine_behavior \
  && cargo test -p meep-storage --test engine_behavior --features plaintext-test-store -- secure_delete 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 2 passed'
  ```

## S2. Record the results (T028)

- **S2.1** In `specs/002-foundation/research.md`, insert the three EXACT rows as new lines right after the row that starts `| SQLite and SQLCipher behaviors`. Leave that row as it is; it records what was known on 2026-11-19.

  EXACT:
  ```
  | In-place open of a store with a pending log (T028 a, 2026-11-28) | `crates/meep-storage/tests/engine_behavior.rs` `an_in_place_open_changes_a_store_with_a_pending_log`, run locally on Windows and in CI | **Holds.** A read-write open in place, with the right key and only one read, changed `store.db` and removed its `-wal` and `-shm` when the connection closed (the log was checkpointed). PLAN-20's copy-first rule stands. A wrong key does the same, which is why `open` now proves the key on a read-only connection first (D15-A). |
  | `cipher_integrity_check` (T028 b, 2026-11-28) | `engine_behavior.rs` `cipher_integrity_check_flags_a_corrupted_page` | **Holds.** A clean store reports no rows; one changed byte in the third page reports `HMAC verification failed for page 3`. |
  | `secure_delete` (T028 c, 2026-11-28) | `engine_behavior.rs` `secure_delete_zeroes_freed_content`, with the control `secure_delete_off_leaves_freed_content`, in the unencrypted test-store run | **Holds.** After a delete and a truncating checkpoint, a planted sentinel is gone from `store.db` and its log; with `secure_delete` off it stays in `store.db`. |
  ```
- **S2.2** In the same file, insert the EXACT line as a new line right after the line that starts `- **Done and verified:**`.

  EXACT:
  ```
  - **Done and verified 2026-11-28 (T028):** an in-place open changes a store that has a pending log; `cipher_integrity_check` flags a corrupted page; `secure_delete` zeroes freed content. `Store::open` proves the key on a read-only connection before it opens read-write (D15-A).
  ```
- **Stop if:** a result in S1 differs from what an EXACT row says. Report it instead of rewording the row.
- **Accept when:** `grep -q '^| In-place open of a store with a pending log (T028 a, 2026-11-28) |' specs/002-foundation/research.md && grep -q '^| `cipher_integrity_check` (T028 b, 2026-11-28) |' specs/002-foundation/research.md && grep -q '^| `secure_delete` (T028 c, 2026-11-28) |' specs/002-foundation/research.md && grep -q '^- \*\*Done and verified 2026-11-28 (T028):\*\*' specs/002-foundation/research.md`

## S3. Tests for the read-only key check (D15-A), before the code

- **S3.1** In `crates/meep-storage/tests/store_core.rs`, add the test `a_refused_open_leaves_the_store_and_its_log_unchanged`, commented FR-003, FR-015, FR-029, PLAN-20 (D15-A). Three cases, each in its own `tempfile` directory:
  1. A crash-state copy (F2 recipe) with its `store.db-shm` deleted. `Store::open` with `key(0x22)`.
  2. A crash-state copy with its `store.db-shm` kept. `Store::open` with `key(0x22)`.
  3. `store.db` of 8192 synthetic bytes and `store.db-wal` of 4120 synthetic bytes (the pattern `opening_a_short_file_is_refused_and_changes_nothing` uses). `Store::open` with `key(0x11)`.

  In every case:
  - the result is `Err(Error::StoreKeyRejected)`
  - `store.db` and `store.db-wal` are byte-identical to before
  - in cases 1 and 3, the directory holds exactly the files it held before (`dir_entries`), so no `-shm` is left behind

  After case 1, `Store::open` with `key(0x11)` succeeds and reads the same header the store had before it was copied.
- **S3.2** In the unit test `memory_security_is_on_before_the_key_is_applied` in `store.rs`, change the **open** expectations only:
  - `open` must trace `"read-only-open"`, the keyed list, `"read-write-open"`, then the keyed list again.
  - `open_plaintext` must trace the same, with the plain list in both places.
  - Leave the `create` and `create_plaintext` expectations unchanged.
- **S3.3** Commit S3.1 and S3.2 together. The message says they fail: on `main` today, the refused read-write open removes the `-wal` and nothing traces the new steps.
- **Accept when:** after S4, `grep -q 'fn a_refused_open_leaves_the_store_and_its_log_unchanged' crates/meep-storage/tests/store_core.rs && cargo test -p meep-storage --test store_core a_refused_open_leaves_the_store_and_its_log_unchanged 2>&1 | grep -q 'test result: ok. 1 passed'`

## S4. The read-only key check (D15-A)

- **S4.1** In `store.rs`, move the first part of `start` (the statements from `cipher_log_level` through the first read, lines 245-276 with their `trace` calls and comments) into a new private function `prove(conn: &Connection, key: Option<&DbKey>) -> Result<(), Start>`. `start` calls `prove(conn, key)?` first, then runs the rest as today. `create`'s behavior and trace don't change.
- **S4.2** Move the `store_header` query in `open_with` (lines 216-223) into a new private function `has_store_header(conn: &Connection) -> Result<bool, rusqlite::Error>`, with the SQL unchanged as a string literal.
- **S4.3** In `open_with`, after the short-file check and before the read-write connection:
  1. Record whether `store.db-wal` and `store.db-shm` exist (with `exists`).
  2. `#[cfg(test)] trace("read-only-open")`, then open a connection with `OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX`.
  3. Run `prove` on it. Map `Start::NotADatabase` to `StoreKeyRejected` and `Start::Failed(c)` to `StoreOpenFailed { cause: c }`. Then run `has_store_header`; `false` is `StoreKeyRejected`.
  4. Close the read-only connection (drop it) whatever the result.
  5. Remove each of `store.db-wal` and `store.db-shm` that **did not exist** before step 2 and exists now. Never remove a file that existed before step 2. A `NotFound` error is fine. Any other removal error is `StoreOpenFailed { cause: Cause::Io(kind) }`.
  6. If step 3 refused, return that error now. The read-write connection is never opened.
  7. Otherwise `#[cfg(test)] trace("read-write-open")` and continue as today: the read-write connection, `start` (which proves the key again on that connection, because the key is per connection), and the `store_header` check through `has_store_header`.
  - The plaintext path (`open_plaintext`, `key` is `None`) goes through the same steps.
- **S4.4** Replace lines 101-105 of the `open` doc comment (from `/// A file shorter than one page` through `/// stores are therefore copied before they are opened.`) with the EXACT lines.

  EXACT:
  ```
      /// A file shorter than one page is refused before any connection is made. The key is then
      /// proven on a read-only connection, which never changes `store.db` or its write-ahead log; a
      /// side file that connection created is removed again. Only a proven key opens the read-write
      /// connection, so a refused open leaves the store and its log as they were (D15-A, T028). An
      /// in-place read-write open does change a store that has a pending log (T028), so damaged
      /// stores are still copied before they are opened (PLAN-20).
  ```
- **S4.5** In `specs/002-foundation/tasks.md`, tick T028 (`- [ ]` becomes `- [x]`). Change no other text.
- No logging, printing, `unwrap`, `expect` or `PoisonError::into_inner` in `src`. All SQL stays a string literal or a `const` (SEC-05).
- **Stop if:**
  - a read-only connection on a valid store, with the right key, fails for any reason other than a wrong key (H2)
  - step 5 would have to remove a `-wal` that is not empty
  - S3.1 still fails after S4.3

  Report what you saw. Don't redesign the open path.
- **Accept when:**
  ```
  cargo clippy -p meep-storage --all-targets -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features plaintext-test-store -- -D warnings \
  && cargo test -p meep-storage \
  && cargo test -p meep-storage --features plaintext-test-store \
  && grep -q 'fn prove(' crates/meep-storage/src/store.rs \
  && grep -q 'fn has_store_header(' crates/meep-storage/src/store.rs \
  && grep -q 'SQLITE_OPEN_READ_ONLY' crates/meep-storage/src/store.rs \
  && grep -q 'trace("read-only-open")' crates/meep-storage/src/store.rs && grep -q '"read-write-open"' crates/meep-storage/src/store.rs \
  && grep -q 'proven on a read-only connection' crates/meep-storage/src/store.rs \
  && ! grep -q 'may still checkpoint' crates/meep-storage/src/store.rs \
  && bash .github/scripts/check-sec05.sh && bash .github/scripts/check-logging.sh \
  && grep -qE '^- \[x\] T028 ' specs/002-foundation/tasks.md
  ```

## S5. Finish

- **S5.1** Whole-PR check on the final tree:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = "crates/meep-storage/src/store.rs crates/meep-storage/tests/engine_behavior.rs crates/meep-storage/tests/store_core.rs docs/directives/Meep-Directive-ORC_2026-11-28_2030-CT.md specs/002-foundation/research.md specs/002-foundation/tasks.md " ] \
  && bash .github/scripts/guard.sh
  ```
- **S5.2** Open the PR as a draft, titled `Foundation: engine behavior spike and read-only key check (002:T028; D15-A)`. Its body lists:
  - every instruction ID with its Accept-when command and raw output (build lines cut to `Compiling`, `Finished` and test results; any local path replaced by `<repo>`)
  - the S3.1 before-and-after evidence, including whether a `-shm` appeared and was removed
  - every Deviation
- **S5.3** Wait for `all-green` on the latest run. Then **stop and report to the orchestrator** (stop point in the standing rules). Don't mark the PR ready.
- **S5.4** When the orchestrator says the PR is ready, wait for Codex and handle each thread under the standing rules. Then send the A6 report. Don't merge.

## Out of scope (not this PR)

- The copy-first recovery flow itself (PLAN-20) belongs to its own task.
- The one-running-copy lock (PLAN-19) that will rule out a second process racing the probe's cleanup in S4.3 step 5.
- A `Store::open` read-only mode for damaged stores.
