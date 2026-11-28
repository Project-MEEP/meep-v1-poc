# Meep-Directive-ORC_2026-11-28_1155-CT

| Field | Value |
|---|---|
| Targets | PR #51, branch `feat/002-store-core`, an addendum to `Meep-Directive-ORC_2026-11-28_0730-CT` |
| Expected head | `66a3e57`. Stop if the PR head differs. |
| Supersedes | Within the 0730 directive: the S4.2 opening order, the S4.3 "create refuses an existing store" mechanism, and the S5.2 check 5 rules, each only as amended below. Everything else in 0730 stands. |
| Standard | STD-02 |

**Owner confirmation:** none needed. Each item fixes a finding from the pre-merge conformance audit (`Meep-Review-Conformance-PR51_2026-11-28`) or Codex on #51, and changes no owner decision. It records in a file the S4.2 order change that was first given in chat (STD-02 A1). The owner sees every item, and the residual risk, in the merge ask.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-28_1155-CT#S<step>.<item>`.

## Standing rules

The 0730 standing rules apply unchanged, including the stop point: push, wait for `all-green`, report to the orchestrator. Tests first: each fix's test is committed, and fails, before the fix.

## Verified facts (orchestrator and auditor, PR head `66a3e57`)

- F1. `open` on a zero-byte `store.db` writes a 4096-byte encrypted page before the key is proven, even with a wrong key. SQLite then deletes a `store.db-wal` sitting next to it. Auditor test; this is the data-loss path H-61 forbids.
- F2. On Unix, `store.db-wal` and `store.db-shm` are created with the umask default mode (typically `0644`). Only `store.db` is set to `0o600`, and only after initialization. Codex P1 thread on `store.rs:159`. SQLite gives `-wal` and `-shm` the same mode as the main file when the main file exists first (estimate, from SQLite's unix VFS; the test in S2.1 proves it or fails).
- F3. URI filenames are compiled on in the bundled build (`libsqlite3-sys` `build.rs:184`), so a path that starts with `file:` would be read as a URI, whether or not `SQLITE_OPEN_URI` is set.
- F4. SQLCipher writes a log line to stderr when a key is rejected. LOG-01 allows no output outside the typed log API.
- F5. `check-sec05.sh` check 5(b) misses:
  - the call form `Connection::execute(c, …)`
  - a string literal followed by `.replace(…)`
  - an `UPPER_SNAKE_CASE` local variable
  - a second `// SEC-05 exception (D11)` marker
- F6. A `create` that fails after SQLite has made `store.db` leaves a partial file behind. Every later `create` then refuses with `StoreExists`.
- F7. The PR body contains a local absolute Windows path three times, inside build output. It also wrongly says a `store.db` path can never be read as a `file:` URI, and still describes the PR as a draft.

## S0. Record

- **S0.1** The next commit on the branch adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-28_1155-CT.md`.

## S1. No write before the key is proven (F1)

- **S1.1** Test `opening_a_short_file_is_refused_and_changes_nothing`. Write a zero-byte `store.db` and a `store.db-wal` of synthetic bytes. `open` returns `Err(Error::StoreKeyRejected)`, and both files are byte-identical afterwards.
- **S1.2** Test `a_wrong_key_with_a_wal_present_changes_nothing`. Create a store, write a header, and close it so that a `-wal` remains. If closing removes the `-wal`, copy the `-wal` and `-shm` aside while the store is still open, then put them back after closing. Then `open` with a wrong key returns `StoreKeyRejected`, and `store.db` and `store.db-wal` are byte-identical afterwards.
  - **Stop if:** you can't keep a `-wal` in place to test with. Report what you tried.
- **S1.3** Fix: `open` refuses with `StoreKeyRejected`, before connecting, when `store.db` is shorter than 4096 bytes (one SQLCipher page). If S1.2 fails after this fix, stop and report. Don't redesign the open path.

## S2. Owner-only files from the first byte (F2, the Codex P1)

- **S2.1** Test `the_store_files_are_owner_only_on_unix` (`#[cfg(unix)]`), replacing `the_store_file_is_owner_only_on_unix`. While the store is open, after a header write, `store.db`, `store.db-wal` and `store.db-shm` all have mode `0o600`.
- **S2.2** Fix: `create` makes `store.db` itself first, with `std::fs::OpenOptions::new().write(true).create_new(true)` and, on Unix, `.mode(0o600)` (`std::os::unix::fs::OpenOptionsExt`). Only then does SQLite open it.
  - An `AlreadyExists` error from `create_new` is `StoreExists`. This replaces the existence check in S4.3, so the check and the create happen in one step.
  - `create` still also refuses if `store.db-wal` or `store.db-shm` exists.
  - Remove the late `set_permissions`.
  - **Stop if:** S2.1 shows `-wal` or `-shm` still not `0o600`. Report it, and don't change the process umask.

## S3. Paths are never read as URIs (F3)

- **S3.1** Test `a_relative_store_directory_is_refused`: `create` and `open` with a relative `dir` both return `Err(Error::StoreOpenFailed { cause: Cause::None })`.
- **S3.2** Fix: `create` and `open` require `dir.is_absolute()`, checked before anything touches the filesystem. An absolute path can never start with `file:`. Correct the PR body's URI statement to say exactly this.

## S4. SQLCipher says nothing on stderr (F4, LOG-01)

- **S4.1** Make `PRAGMA cipher_log_level = NONE` the very first statement on every connection, keyed and plaintext, before `cipher_memory_security`.
  - Add `pub cipher_log_level: String` to `StoreSettings` and read it back like the others.
  - Add the step `"cipher-log-level"` first in the order test's expected lists.
  - Extend `the_settings_are_in_effect_after_open` to assert `NONE`.
- **S4.2** Test `a_rejected_key_writes_nothing_to_stderr`, if it can be observed honestly with a child process (`std::process::Command` running the test binary with a filter and capturing stderr). If it can't be done without product code changes, leave it out and say so in the report.
- **Stop if:** the bundled SQLCipher rejects `cipher_log_level` or reads it back differently.

## S5. Harden check 5 (F5)

- **S5.1** Extend check 5 in `.github/scripts/check-sec05.sh`:
  - (a) Add `.replace(` to the banned list.
  - (b) Also match the path-call form, `::execute(`, `::execute_batch(`, `::prepare(`, `::prepare_cached(`, `::query_row(` and `::query_map(`, with the SQL as the second argument.
  - (c) An `UPPER_SNAKE_CASE` first argument passes only if it is declared as `const NAME: &str` or `static NAME: &str` somewhere in `crates/meep-storage/src`.
  - (d) Fail unless `crates/meep-storage/src` holds exactly one `// SEC-05 exception (D11)` marker.
- **S5.2** Negative dry run, with the output in the PR body. Stage a probe file containing each of the four F5 evasions on its own line, plus the two original probes. The script must fail and name every probe line, and (d) must fire. Then `git rm --cached` and delete the probe file. It must not be committed.

## S6. A failed create leaves nothing behind (F6)

- **S6.1** Test `a_failed_create_leaves_the_directory_empty`. Make `create` fail after `store.db` exists. Suggested way: a `FixedClock` at a year above 9999, which `to_rfc3339` cannot format, so the header write fails. Then `create` returns an error and the directory is empty afterwards.
- **S6.2** Fix: if `create` fails after it has made `store.db`, close the connection and remove `store.db`, `store.db-wal` and `store.db-shm`. This call made those files, so they hold no owner data. Return the original error. Never remove files the call didn't create.
  - **Stop if:** the test can't make `create` fail at that point without adding product API.

## S7. Test citations and the PR body (0730 S3.1 and F7)

- **S7.1** Add the FR the test covers to the five tests that cite only a decision ID. Keep the decision ID too.
- **S7.2** Rewrite the PR body:
  - Remove every local absolute path (anything like `C:\Users\…`, a worktree path or a home directory). Show build output only from `Compiling`, `Finished` and test-result lines, with the paths cut.
  - Correct the URI statement (S3.2).
  - Describe the current state: ready for review, not a draft.
  - List every 1155 instruction ID with its Accept-when output.
  - Never put a local absolute path in PR text again; add that to your notes.

## S8. Codex and finish

- **S8.1** Reply on the Codex thread at `store.rs:159` with the fix commit and S2.1's test name, then resolve it. Handle any new Codex thread under the standing rules.
- **S8.2** Push, wait for `all-green`, then report to the orchestrator: head SHA, per-ID status with raw output, deviations, and anything not verified.

## Accept when

```
for t in opening_a_short_file_is_refused_and_changes_nothing a_wrong_key_with_a_wal_present_changes_nothing the_store_files_are_owner_only_on_unix a_relative_store_directory_is_refused a_failed_create_leaves_the_directory_empty; do grep -q "fn $t" crates/meep-storage/tests/store_core.rs || { echo "missing $t"; exit 1; }; done \
&& ! grep -q 'fn the_store_file_is_owner_only_on_unix' crates/meep-storage/tests/store_core.rs \
&& grep -q 'cipher_log_level = NONE' crates/meep-storage/src/store.rs \
&& ! grep -q 'set_permissions' crates/meep-storage/src/store.rs \
&& grep -q 'create_new(true)' crates/meep-storage/src/store.rs \
&& cargo test -p meep-storage && cargo test -p meep-storage --features plaintext-test-store \
&& cargo clippy -p meep-storage --all-targets -- -D warnings \
&& bash .github/scripts/check-sec05.sh \
&& ! gh pr view 51 --json body -q .body | grep -qiE '[A-Z]:\\Users\\|/home/|/Users/|worktrees'
```

## Out of scope (orchestrator follow-up, not this PR)

- **Lookaside slots:** small reuse buffers in SQLite (lookaside) may keep copies of the key text unwiped (auditor, from `sqlcipher.c:32378-32398`). The orchestrator researches whether disabling lookaside at build time applies to the bundled SQLCipher. If so, that change lands as its own small PR, after an owner decision on the residual risk.
- **Type-level enforcement:** the type-level guarantee for static SQL is T127's SQL wrapper. Check 5 is a grep gate and stays best effort.
