# Meep-Directive-ORC_2026-11-29_2340-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-sql-wrapper` off `main`: the SQL wrapper (002:T126, T127; SEC-05 item 1, FR-051), plus one stale line in `research.md` |
| Expected head | `main` at `442d02a` (#65, the T026/T027 test-features guard, merged). If `main` has moved, run `git diff --name-only 442d02a origin/main` and continue unless a "replace" text below is no longer found exactly once; then stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** the owner gave the go for wave 1 on 2026-11-29 ("go wave"), which includes T126/T127. SEC-05 item 1, FR-051 and D11-A are Confirmed. The orchestrator's reversible choices, told to the owner in the merge ask (H-01):
- **The wrapper's shape:** three functions in `meep_storage::sql`, `execute`, `execute_batch` and `query_row`, each taking `&Connection` (a `Transaction` coerces to it) and SQL as `&'static str`. More (`query_map`, prepared statements) come when a task needs them (T062).
- **The compile-time test lives in the wrapper's documentation.** T126 asks for a `compile_fail` test in `tests/sql_wrapper.rs`, but Rust runs `compile_fail` only as a documentation test, and the repo has no `trybuild`. So `src/sql.rs` holds the `compile_fail` example (a runtime `String` is refused, error E0597) and a passing example, and `tests/sql_wrapper.rs` holds the runtime tests plus a signature test. `cargo test` runs both.
- **CI enforces the routing.** `check-sec05.sh` check 5 now also fails on any method-form SQL call (`.execute(`, `.query_row(` and the rest) in `crates/meep-storage/src` outside `sql.rs`, except the D11 key statement. Inside `sql.rs`, a call is allowed only on the wrapper's own `&'static str` parameter `sql`.
- **The D11 key statement stays where it is** (`apply_key` in `store.rs`), unchanged.
- **`research.md`:** the line that still listed the macOS and Linux builds as unconfirmed (settled by T038, #63) is reworded.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_2340-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a check command; otherwise answer the thread and stop. Every thread must end fixed or answered. Confirm the count with the GraphQL `reviewThreads` query before the A6 report.
- **Keep your turn going** while you wait for CI or Codex: poll every 60 seconds. Never end your turn while saying you are waiting.
- **EXACT** blocks land verbatim, copied with the Write or Edit tool, not through shell command text. A block's two-space indent is not part of the text. Everything outside an EXACT block is instruction, not content. Each "replace" text occurs exactly once in its file; replace it with the "with" text that follows it.
- Change only the text each step names.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A; CI's `commit-identity` job checks this). No local paths in any file, commit, PR title, PR body or comment; use `<repo>` instead. Make all PR body edits in one save.
- Don't install anything.

## Verified facts (orchestrator, `main` at `442d02a`, 2026-11-29 23:40 CT)

These were checked by the orchestrator's prototype. If your work shows one is false, stop and report.

- F1. `crates/meep-storage/src` has no `sql.rs`. Its SQL calls are all method-form calls on a `Connection` or `Transaction`: 20 in `store.rs` (19 in header, `has_store_header`, `start`, `prove`, `read_settings` and `write_header`, plus the D11 `prepare_with_flags` in `apply_key`), and 3 in `log_store.rs` (`create`, `append`). `src/bin/crash_child.rs` and `keychain.rs` have none.
- F2. `check-sec05.sh` check 5 accepts method-form calls whose SQL is a literal or a declared constant; nothing checks that store queries go through a wrapper.
- F3. The repo has no `trybuild` (not in `Cargo.lock`), so a `compile_fail` test runs only as a documentation test.
- F4. Every test touched here uses an in-memory database or the existing store tests; none needs a keychain.
- F5. **Two-sided:** on `main`, `cargo test -p meep-storage --test sql_wrapper` has no such target, and the new `check-sec05.sh` run against `main`'s `store.rs` fails, naming its direct calls.

## Hints

- **H1.** `jq` may be missing locally; then `check-forbid-unsafe.sh` and `check-release-features.sh` pass without checking anything. Report that, and rely on the CI jobs. If the vendored OpenSSL release build fails under Git Bash's perl, put Strawberry Perl first on `PATH` or rely on the CI `release-features` job, and say which.
- **H2.** Since #65, test runs that compile a test-only feature (`cargo test --workspace` and the meep-storage `--features` runs) need `MEEP_ALLOW_TEST_FEATURES=1` set (FOUND-07 item 3, D13). The wrapper's own tests don't open a store, but the workspace run does. CI already sets it on those steps.
- **H3.** A cold build of the vendored OpenSSL takes about 9 minutes. Use a short `CARGO_TARGET_DIR` if a path-length error appears.

---

## S0. Record

- **S0.1** Create branch `feat/002-sql-wrapper` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_2340-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_2340-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T126), before the wrapper

- **S1.1** Create `crates/meep-storage/tests/sql_wrapper.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The SQL wrapper (spec 002 T126; SEC-05 item 1, FR-051): its functions take SQL only as
  //! `&'static str` with bound parameters, so a hostile value is stored and read back as plain data.
  //! That a runtime `String` is refused at compile time is the `compile_fail` example in the
  //! wrapper's own documentation (`src/sql.rs`), which `cargo test` runs. Synthetic values only.

  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use meep_storage::sql;
  use rusqlite::{Connection, params};

  const CREATE_SAMPLE: &str = "CREATE TABLE sample (id INTEGER PRIMARY KEY, v TEXT NOT NULL) STRICT";
  const CREATE_RECORDS: &str = "CREATE TABLE records (id INTEGER PRIMARY KEY) STRICT";
  const INSERT_SAMPLE: &str = "INSERT INTO sample (id, v) VALUES (?1, ?2)";
  const SELECT_SAMPLE: &str = "SELECT v FROM sample WHERE id = ?1";
  const COUNT_SAMPLE: &str = "SELECT count(*) FROM sample";
  const COUNT_TABLES: &str = "SELECT count(*) FROM sqlite_master WHERE type = 'table'";

  /// Values that would change the statement if they were spliced into SQL text.
  const HOSTILE: [&str; 5] = [
      "'; DROP TABLE records;--",
      "Robert'); DROP TABLE sample;--",
      "\" OR 1=1 --",
      "x'00'; PRAGMA key = \"x'00'\";",
      "?1 ?2 :name @name $name",
  ];

  fn db() -> Connection {
      let conn = Connection::open_in_memory().expect("open an in-memory database");
      sql::execute_batch(&conn, CREATE_SAMPLE).expect("create the sample table");
      sql::execute_batch(&conn, CREATE_RECORDS).expect("create the records table");
      conn
  }

  /// SEC-05 item 1: the wrapper's signatures accept SQL only as `&'static str`.
  #[test]
  fn the_wrapper_takes_sql_only_as_static_text() {
      let _: fn(&Connection, &'static str) -> rusqlite::Result<()> = sql::execute_batch;
      let _: fn(&Connection, &'static str, [i64; 1]) -> rusqlite::Result<usize> = sql::execute;
  }

  /// SEC-05 item 1, FR-051: a hostile value is bound, never spliced, so it is stored and read back
  /// unchanged and no statement inside it runs.
  #[test]
  fn a_hostile_value_is_stored_and_read_back_as_plain_data() {
      let conn = db();
      for (i, value) in HOSTILE.iter().enumerate() {
          let id = i64::try_from(i).unwrap();
          let changed = sql::execute(&conn, INSERT_SAMPLE, params![id, value]).unwrap();
          assert_eq!(changed, 1, "one row for {value:?}");
          let back: String = sql::query_row(&conn, SELECT_SAMPLE, [id], |r| r.get(0)).unwrap();
          assert_eq!(back, *value, "read back unchanged");
      }
      let tables: i64 = sql::query_row(&conn, COUNT_TABLES, [], |r| r.get(0)).unwrap();
      assert_eq!(tables, 2, "no DROP TABLE inside a value ran");
      let rows: i64 = sql::query_row(&conn, COUNT_SAMPLE, [], |r| r.get(0)).unwrap();
      assert_eq!(rows, i64::try_from(HOSTILE.len()).unwrap());
  }

  /// The wrapper takes a transaction too (a `Transaction` is a `Connection`), and a rolled-back
  /// transaction keeps nothing it wrote.
  #[test]
  fn the_wrapper_runs_inside_a_transaction() {
      let mut conn = db();
      let tx = conn.transaction().unwrap();
      sql::execute(&tx, INSERT_SAMPLE, params![1_i64, "kept only on commit"]).unwrap();
      drop(tx);
      let rows: i64 = sql::query_row(&conn, COUNT_SAMPLE, [], |r| r.get(0)).unwrap();
      assert_eq!(rows, 0, "the rollback kept nothing");

      let tx = conn.transaction().unwrap();
      sql::execute(&tx, INSERT_SAMPLE, params![2_i64, "committed"]).unwrap();
      tx.commit().unwrap();
      let rows: i64 = sql::query_row(&conn, COUNT_SAMPLE, [], |r| r.get(0)).unwrap();
      assert_eq!(rows, 1, "the commit kept the row");
  }
  ```
- Commit S1 alone. The message cites 002:T126, SEC-05 and FR-051.
- **Accept when (it must fail):** `cargo test -p meep-storage --test sql_wrapper` fails to compile with `unresolved import meep_storage::sql` (one error). Report the error line.

## S2. The wrapper (T127)

- **S2.1** Create `crates/meep-storage/src/sql.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The SQL wrapper (spec 002 T127; SEC-05 item 1, FR-051). Every store query goes through these
  //! functions. They take SQL only as `&'static str`, fixed program text, and every value as a bound
  //! parameter, so no value is ever made part of a statement. The one SQL built at run time is the
  //! SQLCipher key statement in `store.rs` (owner decision D11-A). CI (`check-sec05.sh` check 5)
  //! fails on SQL that is not static text and on any SQL call in `crates/meep-storage/src` that does
  //! not come through here.
  //!
  //! A runtime `String` is refused when the code is compiled:
  //!
  //! ```compile_fail
  //! use meep_storage::sql::execute_batch as run;
  //! let conn = rusqlite::Connection::open_in_memory().unwrap();
  //! let text = String::from("CREATE TABLE sample (v TEXT)");
  //! run(&conn, &text).unwrap();
  //! ```
  //!
  //! while the same SQL as fixed text compiles and runs:
  //!
  //! ```
  //! use meep_storage::sql::execute_batch as run;
  //! let conn = rusqlite::Connection::open_in_memory().unwrap();
  //! run(&conn, "CREATE TABLE sample (v TEXT)").unwrap();
  //! ```

  use rusqlite::{Connection, Params, Row};

  /// Run one statement with bound parameters and return the number of rows it changed.
  pub fn execute<P: Params>(
      conn: &Connection,
      sql: &'static str,
      params: P,
  ) -> rusqlite::Result<usize> {
      conn.execute(sql, params)
  }

  /// Run fixed SQL that takes no parameters: table definitions and settings.
  pub fn execute_batch(conn: &Connection, sql: &'static str) -> rusqlite::Result<()> {
      conn.execute_batch(sql)
  }

  /// Run a query with bound parameters and map its first row with `f`.
  pub fn query_row<T, P, F>(
      conn: &Connection,
      sql: &'static str,
      params: P,
      f: F,
  ) -> rusqlite::Result<T>
  where
      P: Params,
      F: FnOnce(&Row<'_>) -> rusqlite::Result<T>,
  {
      conn.query_row(sql, params, f)
  }
  ```
- **S2.2** In `crates/meep-storage/src/lib.rs`, make the replacement.

  Replacement 1 of 1 in `crates/meep-storage/src/lib.rs`.

  EXACT (replace; it occurs once):
  ```
  pub mod log_store;
  pub mod store;
  ```
  EXACT (with):
  ```
  pub mod log_store;
  pub mod sql;
  pub mod store;
  ```
- **S2.3** In `crates/meep-storage/src/store.rs`, make each replacement. They route every query except the D11 key statement through the wrapper; nothing else changes.

  Replacement 1 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
  use crate::log_store;
  use data_encoding::HEXLOWER;
  ```
  EXACT (with):
  ```
  use crate::log_store;
  use crate::sql;
  use data_encoding::HEXLOWER;
  ```

  Replacement 2 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
      pub fn header(&self) -> Result<StoreHeader, Error> {
          let (store_id, account_id, version, created_at, backup) = self
              .conn
              .query_row(
                  "SELECT store_id, account_id, format_version, created_at, last_successful_backup_at
                   FROM store_header WHERE id = 1",
                  [],
                  |r| {
                      Ok((
                          r.get::<_, String>(0)?,
                          r.get::<_, String>(1)?,
                          r.get::<_, i64>(2)?,
                          r.get::<_, String>(3)?,
                          r.get::<_, Option<String>>(4)?,
                      ))
                  },
              )
              .map_err(|e| store_failed(&e))?;
          let unreadable = Error::StoreFailed { cause: Cause::None };
  ```
  EXACT (with):
  ```
      pub fn header(&self) -> Result<StoreHeader, Error> {
          let (store_id, account_id, version, created_at, backup) = sql::query_row(
              &self.conn,
              "SELECT store_id, account_id, format_version, created_at, last_successful_backup_at
                   FROM store_header WHERE id = 1",
              [],
              |r| {
                  Ok((
                      r.get::<_, String>(0)?,
                      r.get::<_, String>(1)?,
                      r.get::<_, i64>(2)?,
                      r.get::<_, String>(3)?,
                      r.get::<_, Option<String>>(4)?,
                  ))
              },
          )
          .map_err(|e| store_failed(&e))?;
          let unreadable = Error::StoreFailed { cause: Cause::None };
  ```

  Replacement 3 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
  fn has_store_header(conn: &Connection) -> Result<bool, rusqlite::Error> {
      let has_header: i64 = conn.query_row(
          "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'store_header'",
  ```
  EXACT (with):
  ```
  fn has_store_header(conn: &Connection) -> Result<bool, rusqlite::Error> {
      let has_header: i64 = sql::query_row(
          conn,
          "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'store_header'",
  ```

  Replacement 4 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
      let failed = |e: rusqlite::Error| Start::Failed(sqlite_cause(&e));
      conn.execute_batch("PRAGMA journal_mode = WAL;")
          .map_err(failed)?;
      conn.execute_batch("PRAGMA synchronous = FULL;")
          .map_err(failed)?;
      conn.execute_batch("PRAGMA secure_delete = ON;")
          .map_err(failed)?;
      conn.execute_batch("PRAGMA foreign_keys = ON;")
          .map_err(failed)?;
      conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
  ```
  EXACT (with):
  ```
      let failed = |e: rusqlite::Error| Start::Failed(sqlite_cause(&e));
      sql::execute_batch(conn, "PRAGMA journal_mode = WAL;").map_err(failed)?;
      sql::execute_batch(conn, "PRAGMA synchronous = FULL;").map_err(failed)?;
      sql::execute_batch(conn, "PRAGMA secure_delete = ON;").map_err(failed)?;
      sql::execute_batch(conn, "PRAGMA foreign_keys = ON;").map_err(failed)?;
      conn.busy_timeout(Duration::from_millis(BUSY_TIMEOUT_MS))
  ```

  Replacement 5 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
      trace("cipher-log-level");
      conn.execute_batch("PRAGMA cipher_log_level = NONE;")
          .map_err(failed)?;
      // SQLCipher's memory wipe is a process-wide switch that only turns on. It is set before the key
  ```
  EXACT (with):
  ```
      trace("cipher-log-level");
      sql::execute_batch(conn, "PRAGMA cipher_log_level = NONE;").map_err(failed)?;
      // SQLCipher's memory wipe is a process-wide switch that only turns on. It is set before the key
  ```

  Replacement 6 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
      trace("memory-security");
      conn.execute_batch("PRAGMA cipher_memory_security = ON;")
          .map_err(failed)?;
      if let Some(key) = key {
  ```
  EXACT (with):
  ```
      trace("memory-security");
      sql::execute_batch(conn, "PRAGMA cipher_memory_security = ON;").map_err(failed)?;
      if let Some(key) = key {
  ```

  Replacement 7 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
      trace("cipher-compatibility");
      conn.execute_batch("PRAGMA cipher_compatibility = 4;")
          .map_err(failed)?;
      // The first read: this is where SQLCipher finds out whether the key fits the file.
  ```
  EXACT (with):
  ```
      trace("cipher-compatibility");
      sql::execute_batch(conn, "PRAGMA cipher_compatibility = 4;").map_err(failed)?;
      // The first read: this is where SQLCipher finds out whether the key fits the file.
  ```

  Replacement 8 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
      trace("first-read");
      conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
          r.get::<_, i64>(0)
  ```
  EXACT (with):
  ```
      trace("first-read");
      sql::query_row(conn, "SELECT count(*) FROM sqlite_master", [], |r| {
          r.get::<_, i64>(0)
  ```

  Replacement 9 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
  fn read_settings(conn: &Connection) -> Result<StoreSettings, rusqlite::Error> {
      let journal_mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
      let synchronous: i64 = conn.query_row("PRAGMA synchronous", [], |r| r.get(0))?;
      let secure_delete: i64 = conn.query_row("PRAGMA secure_delete", [], |r| r.get(0))?;
      let foreign_keys: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
      let busy_timeout: i64 = conn.query_row("PRAGMA busy_timeout", [], |r| r.get(0))?;
      // SQLCipher reports this one as text: "1" once memory security is on and has run.
      let memory_security: String =
          conn.query_row("PRAGMA cipher_memory_security", [], |r| r.get(0))?;
      let cipher_log_level: String = conn.query_row("PRAGMA cipher_log_level", [], |r| r.get(0))?;
      Ok(StoreSettings {
  ```
  EXACT (with):
  ```
  fn read_settings(conn: &Connection) -> Result<StoreSettings, rusqlite::Error> {
      let journal_mode: String = sql::query_row(conn, "PRAGMA journal_mode", [], |r| r.get(0))?;
      let synchronous: i64 = sql::query_row(conn, "PRAGMA synchronous", [], |r| r.get(0))?;
      let secure_delete: i64 = sql::query_row(conn, "PRAGMA secure_delete", [], |r| r.get(0))?;
      let foreign_keys: i64 = sql::query_row(conn, "PRAGMA foreign_keys", [], |r| r.get(0))?;
      let busy_timeout: i64 = sql::query_row(conn, "PRAGMA busy_timeout", [], |r| r.get(0))?;
      // SQLCipher reports this one as text: "1" once memory security is on and has run.
      let memory_security: String =
          sql::query_row(conn, "PRAGMA cipher_memory_security", [], |r| r.get(0))?;
      let cipher_log_level: String =
          sql::query_row(conn, "PRAGMA cipher_log_level", [], |r| r.get(0))?;
      Ok(StoreSettings {
  ```

  Replacement 10 of 10 in `crates/meep-storage/src/store.rs`.

  EXACT (replace; it occurs once):
  ```
      let tx = conn.transaction().map_err(|e| open_failed(&e))?;
      tx.execute_batch(CREATE_STORE_HEADER)
          .map_err(|e| open_failed(&e))?;
      tx.execute(
          INSERT_STORE_HEADER,
  ```
  EXACT (with):
  ```
      let tx = conn.transaction().map_err(|e| open_failed(&e))?;
      sql::execute_batch(&tx, CREATE_STORE_HEADER).map_err(|e| open_failed(&e))?;
      sql::execute(
          &tx,
          INSERT_STORE_HEADER,
  ```
- **S2.4** In `crates/meep-storage/src/log_store.rs`, make each replacement.

  Replacement 1 of 4 in `crates/meep-storage/src/log_store.rs`.

  EXACT (replace; it occurs once):
  ```

  use meep_core::change_log::{ChainHash, ChainedEntry};
  ```
  EXACT (with):
  ```

  use crate::sql;
  use meep_core::change_log::{ChainHash, ChainedEntry};
  ```

  Replacement 2 of 4 in `crates/meep-storage/src/log_store.rs`.

  EXACT (replace; it occurs once):
  ```
  pub fn create(tx: &Transaction<'_>) -> Result<(), Error> {
      tx.execute_batch(CREATE_CHANGE_LOG)
          .map_err(|e| store_failed(&e))
  }
  ```
  EXACT (with):
  ```
  pub fn create(tx: &Transaction<'_>) -> Result<(), Error> {
      sql::execute_batch(tx, CREATE_CHANGE_LOG).map_err(|e| store_failed(&e))
  }
  ```

  Replacement 3 of 4 in `crates/meep-storage/src/log_store.rs`.

  EXACT (replace; it occurs once):
  ```
  pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error> {
      let last: Option<(i64, String)> = tx
          .query_row(SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
          .optional()
          .map_err(|e| store_failed(&e))?;
      let unreadable = Error::StoreFailed { cause: Cause::None };
  ```
  EXACT (with):
  ```
  pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error> {
      let last: Option<(i64, String)> =
          sql::query_row(tx, SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
              .optional()
              .map_err(|e| store_failed(&e))?;
      let unreadable = Error::StoreFailed { cause: Cause::None };
  ```

  Replacement 4 of 4 in `crates/meep-storage/src/log_store.rs`.

  EXACT (replace; it occurs once):
  ```
      let details = details_text(&entry.details).ok_or_else(|| unreadable.clone())?;
      tx.execute(
          INSERT_ENTRY,
  ```
  EXACT (with):
  ```
      let details = details_text(&entry.details).ok_or_else(|| unreadable.clone())?;
      sql::execute(
          tx,
          INSERT_ENTRY,
  ```
- **Accept when:**
  ```
  cargo fmt --all --check \
  && cargo clippy -p meep-storage --all-targets -- -D warnings \
  && cargo test -p meep-storage --test sql_wrapper \
  && cargo test -p meep-storage --doc \
  && test "$(grep -cE '\.(execute|execute_batch|prepare|prepare_cached|prepare_with_flags|query_row|query_map)\(' crates/meep-storage/src/store.rs)" = 1 \
  && test "$(grep -cE '\.(execute|execute_batch|prepare|prepare_cached|prepare_with_flags|query_row|query_map)\(' crates/meep-storage/src/log_store.rs)" = 0
  ```
  The `--test sql_wrapper` run shows 3 passed. The `--doc` run shows the `sql.rs` example passing and the `compile fail` example passing. The one remaining match in `store.rs` is the D11 `prepare_with_flags`.
- Commit S2. The message cites 002:T127, SEC-05 item 1 and FR-051.

## S3. CI check and records

- **S3.1** In `.github/scripts/check-sec05.sh`, make each replacement.

  Replacement 1 of 4 in `.github/scripts/check-sec05.sh`.

  EXACT (replace; it occurs once):
  ```
  # SEC-05 items 1 and 2: SQL only as static text through the storage wrapper (check 5: static SQL inside crates/meep-storage/src, with the one D11 key-statement exception); templates escape by default.
  # Fails on: Box::leak, String::leak or Vec::leak anywhere; set_use_isolating(false) outside test code; rusqlite use outside crates/meep-storage; `|safe` in any template. Check 5 fails on: a format!, format_args!, concat!, write!, writeln!, .push_str(, .replace(, .replacen( or .add( line in crates/meep-storage/src without the D11 marker; a .execute(, .execute_batch(, .prepare(, .prepare_cached(, .prepare_with_flags(, .query_row( or .query_map( call (or the Type::execute(conn, ...) path form, SQL as second argument) whose SQL argument is neither a string literal nor an UPPER_SNAKE_CASE name declared (outside a comment) as a const or static &str, without the marker; any number of markers other than exactly one.
  # Passes while no Rust or templates exist.
  ```
  EXACT (with):
  ```
  # SEC-05 items 1 and 2: SQL only as static text through the storage wrapper (check 5: static SQL inside crates/meep-storage/src, with the one D11 key-statement exception); templates escape by default.
  # Fails on: Box::leak, String::leak or Vec::leak anywhere; set_use_isolating(false) outside test code; rusqlite use outside crates/meep-storage; `|safe` in any template. Check 5 fails on: a format!, format_args!, concat!, write!, writeln!, .push_str(, .replace(, .replacen( or .add( line in crates/meep-storage/src without the D11 marker; a .execute(, .execute_batch(, .prepare(, .prepare_cached(, .prepare_with_flags(, .query_row( or .query_map( call (or the Type::execute(conn, ...) path form, SQL as second argument) whose SQL argument is neither a string literal nor an UPPER_SNAKE_CASE name declared (outside a comment) as a const or static &str, without the marker; any number of markers other than exactly one; a method-form SQL call (.execute( and the rest) anywhere in crates/meep-storage/src outside the wrapper crates/meep-storage/src/sql.rs without the marker, since every store query goes through the wrapper (T127, FR-051).
  # Passes while no Rust or templates exist.
  ```

  Replacement 2 of 4 in `.github/scripts/check-sec05.sh`.

  EXACT (replace; it occurs once):
  ```
      sql_hits=""
      while IFS= read -r f; do
  ```
  EXACT (with):
  ```
      sql_hits=""
      route_hits=""
      wrapper='crates/meep-storage/src/sql.rs'
      while IFS= read -r f; do
  ```

  Replacement 3 of 4 in `.github/scripts/check-sec05.sh`.

  EXACT (replace; it occurs once):
  ```
          arg=${arg#"${arg%%[![:space:]]*}"}
          if [[ $arg =~ ^(\"|r\"|r#\") ]]; then continue; fi
  ```
  EXACT (with):
  ```
          arg=${arg#"${arg%%[![:space:]]*}"}
          # (e) every store query goes through the wrapper (T127, FR-051): a method-form call is allowed
          #     only inside the wrapper, and there only on its own `&'static str` parameter `sql`
          case $tok in
            .*)
              if [ "$f" = "$wrapper" ] && [[ $arg =~ ^sql[[:space:]]*[,\)] ]]; then continue; fi
              if [ "$f" != "$wrapper" ]; then
                line=$(( $(head -c "$off" "$f" | tr -cd '\n' | wc -c) + 1 ))
                route_hits="$route_hits$f:$line: ${call:0:70}"$'\n'
                continue
              fi
              ;;
          esac
          if [[ $arg =~ ^(\"|r\"|r#\") ]]; then continue; fi
  ```

  Replacement 4 of 4 in `.github/scripts/check-sec05.sh`.

  EXACT (replace; it occurs once):
  ```
      done <<< "$src"
      [ -n "$sql_hits" ] && { echo "FAIL: SQL that is not a string literal or a declared UPPER_SNAKE_CASE &str constant in crates/meep-storage/src (SEC-05 item 1):"; printf '%s' "$sql_hits"; bad=1; }
  ```
  EXACT (with):
  ```
      done <<< "$src"
      [ -n "$route_hits" ] && { echo "FAIL: SQL call in crates/meep-storage/src that does not go through the wrapper sql.rs (SEC-05 item 1, FR-051):"; printf '%s' "$route_hits"; bad=1; }
      [ -n "$sql_hits" ] && { echo "FAIL: SQL that is not a string literal or a declared UPPER_SNAKE_CASE &str constant in crates/meep-storage/src (SEC-05 item 1):"; printf '%s' "$sql_hits"; bad=1; }
  ```
- **S3.2** In `docs/decisions/SEC-05.md`, make the replacement (one line added after the D11-A update).

  Replacement 1 of 1 in `docs/decisions/SEC-05.md`.

  EXACT (replace; it occurs once):
  ```
  - **Update 2026-11-28 (owner, D11-A):** one exception to item 1. SQLCipher cannot take its key as a bound parameter, so the key statement `PRAGMA key = "x'…'"` is the only SQL not written as static text. It is built in one function in `crates/meep-storage/src/store.rs`, from the key's 64 lowercase hex characters only, in a buffer that is wiped after use; CI fails on any other SQL that is not static text.
  - **Note:** The owner called this SEC-01; SEC-01 is already the master spec's open question on plaintext secrets, so it is SEC-05.
  ```
  EXACT (with):
  ```
  - **Update 2026-11-28 (owner, D11-A):** one exception to item 1. SQLCipher cannot take its key as a bound parameter, so the key statement `PRAGMA key = "x'…'"` is the only SQL not written as static text. It is built in one function in `crates/meep-storage/src/store.rs`, from the key's 64 lowercase hex characters only, in a buffer that is wiped after use; CI fails on any other SQL that is not static text.
  - **Implementation note 2026-11-29 (orchestrator, reversible; T126, T127):** the wrapper is `meep_storage::sql` with `execute`, `execute_batch` and `query_row`, each taking its SQL as `&'static str`, and every store query goes through it. `check-sec05.sh` check 5 also fails on a method-form SQL call anywhere in `crates/meep-storage/src` outside `sql.rs`, except the D11 key statement. A runtime `String` is refused at compile time: the `compile_fail` example in `sql.rs`, which `cargo test` runs (T126).
  - **Note:** The owner called this SEC-01; SEC-01 is already the master spec's open question on plaintext secrets, so it is SEC-05.
  ```
- **S3.3** In `specs/002-foundation/research.md`, make the replacement.

  Replacement 1 of 1 in `specs/002-foundation/research.md`.

  EXACT (replace; it occurs once):
  ```
  - **Windows CI:** a `windows-latest` build job (build plus unit tests) is added to the workflow and the `all-green` gate so Windows-only failures are caught. The runner image already provides Perl 5.42.0, the C++ tools and Rust; it was not run yet because the workspace does not exist.
  - **Still to confirm in the scaffold:** the macOS and Linux builds. The `keyring` per-platform backends are settled (T035, PLAN-15).

  ```
  EXACT (with):
  ```
  - **Windows CI:** a `windows-latest` build job (build plus unit tests) is added to the workflow and the `all-green` gate so Windows-only failures are caught. The runner image already provides Perl 5.42.0, the C++ tools and Rust; it was not run yet because the workspace does not exist.
  - **Settled in the scaffold:** the macOS and Linux builds (T038, PLAN-14) and the `keyring` per-platform backends (T035, PLAN-15).

  ```
- **S3.4** In `specs/002-foundation/tasks.md`, change `- [ ] T126 ` to `- [x] T126 ` and `- [ ] T127 ` to `- [x] T127 ` at the starts of those lines. Change no other line.
- Commit S3. The message cites SEC-05, FR-051 and 002:T126, T127.

## S4. Accept when

- **S4.1** Run from the repo root, with `MEEP_ALLOW_TEST_FEATURES=1` set (H2):
  ```
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && for f in plaintext-test-store in-memory-key-store failpoints; do cargo clippy -p meep-storage --all-targets --features "$f" -- -D warnings || exit 1; done \
  && cargo test --workspace \
  && for f in plaintext-test-store in-memory-key-store failpoints; do cargo test -p meep-storage --features "$f" || exit 1; done \
  && grep -qE '^- \[x\] T126 ' specs/002-foundation/tasks.md && grep -qE '^- \[x\] T127 ' specs/002-foundation/tasks.md \
  && grep -q '^- \*\*Implementation note 2026-11-29 (orchestrator, reversible; T126, T127):\*\*' docs/decisions/SEC-05.md \
  && grep -q '^- \*\*Settled in the scaffold:\*\* the macOS and Linux builds (T038, PLAN-14)' specs/002-foundation/research.md \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
  Report the `test result` line counts and failures. If `check-release-features.sh` can't build locally, follow H1.
- **S4.2 Two-sided (the new check catches what T127 removed):** run, then report both results:
  ```
  git show origin/main:crates/meep-storage/src/store.rs > crates/meep-storage/src/store.rs
  bash .github/scripts/check-sec05.sh; echo "rc=$?"
  git checkout -- crates/meep-storage/src/store.rs
  bash .github/scripts/check-sec05.sh; echo "rc=$?"
  ```
  The first run must fail with `FAIL: SQL call in crates/meep-storage/src that does not go through the wrapper sql.rs` and list `store.rs` lines; the second must print `check-sec05: clean`. Confirm `git status` is clean afterwards.
- **S4.3** The PR's changed files are exactly: `.github/scripts/check-sec05.sh`, `crates/meep-storage/src/lib.rs`, `crates/meep-storage/src/log_store.rs`, `crates/meep-storage/src/sql.rs`, `crates/meep-storage/src/store.rs`, `crates/meep-storage/tests/sql_wrapper.rs`, `docs/decisions/SEC-05.md`, `docs/directives/Meep-Directive-ORC_2026-11-29_2340-CT.md`, `specs/002-foundation/research.md`, `specs/002-foundation/tasks.md`. Check with `git diff --name-only origin/main...HEAD`.

## S5. Finish

- **S5.1** Push. Open a draft PR titled `Foundation: SQL wrapper, every store query through it (002:T126, T127; SEC-05, FR-051)`. In one body save, list this directive's IDs with their output: the S1 failing compile, the S2 and S4.1 results, S4.2's two runs, S4.3's file list, and any deviations or H1/H2 notes.
- **S5.2** Wait for `all-green` on the latest run, keeping your turn going and polling every 60 seconds. Then stop and report to the orchestrator. Don't mark the PR ready, and don't merge.

## Out of scope (not this PR)

- `query_map` and prepared-statement helpers (with T062's list).
- The alias (T128, T129) and any record table.
- Any change to the D11 key statement.
