# Meep-Directive-ORC_2026-11-29_1900-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-log-store` off `main`: spec 002 T033 (failing tests for the stored log) and T034 (the stored log) |
| Expected head | `main` at `fb62af2` (#59 merged). If `main` has moved, run `git diff --name-only fb62af2 origin/main` and continue only if none of the files this directive names changed. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** none needed. This builds what the Confirmed plan calls for (PLAN-17, PLAN-18, FR-013 to FR-015). The genesis entry matches the known-answer genesis body that #55 fixed in `crates/meep-core/tests/change_log_entry.rs`: `store_created`, actor `system`, outcome `ok`, no record, `format_version` `"1"`, linked to 64 zeros.

The orchestrator made these reversible choices (H-01); the owner sees them in the merge ask:
- **Row format.** One column per member of the hashed body, plus `hash`. `details` holds the canonical JSON object of the stored texts, the same object that is inside the body (D17-A). The canonical body bytes are not stored a second time; T077's `verify` rebuilds them from the columns.
- **A third trigger.** Besides refusing every update and delete, a trigger refuses any insert whose `seq` is not the next one. Without it, `INSERT OR REPLACE` removes a stored row without firing the delete trigger (SQLite fires delete triggers on a REPLACE only when `recursive_triggers` is on). The same trigger refuses a gap in `seq` (FR-013).
- **The trigger text** is the fixed, content-free `change_log is append-only` (LOG-01). It surfaces only as `StoreFailed` with the SQLite code `SQLITE_CONSTRAINT_TRIGGER`, never to the owner.
- **The API.** `meep_storage::log_store` is public so the integration tests can reach it: `create(&Transaction)`, `append(&Transaction, NewEntry) -> ChainedEntry` and `genesis(ts, format_version)`. Features don't depend on `meep-storage`; they reach the log only through the ports, which T077 and on put in front of this module.
- **Out of scope here:** kind registration and allowed-detail checks (the `ChangeLog` port), `verify` and `read` (T071, T077), and crash tests of an append. An append does no I/O of its own: its atomicity is the caller's transaction, which S1 tests by rollback. The store core's failpoints come with the record operations.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_1900-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green` on the latest run, then **stop and report to the orchestrator** without marking it ready. While you wait, keep your turn going: poll every 60 seconds for up to 40 minutes, and never end your turn while saying you are waiting.
- After the orchestrator marks the PR ready, handle Codex: fix a finding only if the fix is under 20 lines and has a test; otherwise answer the thread and stop. Every thread must end fixed or answered (CLAUDE.md rule 11). Confirm with the GraphQL `reviewThreads` count, and report it. Then send the A6 report.
- Tests first: the S1 test commit comes before the S2 implementation, and its message says it fails to compile.
- **EXACT** blocks land verbatim, written with the Write or Edit tool, never through shell command text.
- Before using any new name, check that it isn't already taken. Pair every test-name check with `cargo test`, because `cargo test` passes when no test matches.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing, and on any Stop-if. Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` and no "Generated with" lines (owner D2-A). Synthetic data only.
- No local paths in any file, commit, PR title, PR body or comment; use `<repo>`. CI's guard (SEC-06) scans the PR title and body, and each body edit re-runs CI, so make all body edits in one save.
- Don't install anything. Windows builds are slow (SQLCipher with vendored OpenSSL): use the repository's own `target` folder.

## Verified facts (orchestrator, `main` at `fb62af2`, 2026-11-29 19:00 CT)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `meep_core::change_log` provides:
  - `ChainHash`, with `GENESIS`, `to_hex` and `from_hex`
  - `ChainedEntry::seal(LogEntryView, ChainHash)`, with `entry()`, `prev_hash()` and `hash()`
  - `canonical_body(&LogEntryView, ChainHash)`
  
  `seal` refuses a `seq` 0 that isn't linked to `GENESIS`, the reverse, and a repeated detail key.
- F2. `meep_core::ports` provides `LogEntryView`, `Actor` (`Owner`, `System`), `Outcome` (`Ok`, `Refused`, `Failed`) and `EventKind`. `DetailValue::FormatVersion(u32)` exists, and `DetailKey::as_str` gives `format_version`.
- F3. On `main`, `crates/meep-storage` has no `log_store` module, no `change_log` table, and no `serde_json`, `serde_json_canonicalizer` or `time` dependency. All three are already in `Cargo.lock` at the versions `meep-core` uses, so only the `meep-storage` dependency list in `Cargo.lock` changes.
- F4. `check-sec05.sh` check 5 scans `crates/meep-storage/src/**`. Every SQL call there takes a string literal or an UPPER_SNAKE_CASE `const &str`. No `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` is allowed. The S2 text keeps to this.
- F5. The CI `unit` job already runs `cargo test --workspace` and `cargo test -p meep-storage --features plaintext-test-store`, so the new target runs in CI with no workflow change.
- F6. **Prototype (orchestrator, Windows, on a scratch copy of `fb62af2`):**
  - S1 alone: `cargo test -p meep-storage --test log_store` fails to compile on the unresolved import `meep_storage::log_store`, plus `serde_json` and `serde_json_canonicalizer`.
  - S1 plus S2:
    - `cargo fmt --all --check` clean
    - `cargo clippy -p meep-storage --all-targets -- -D warnings` clean with no features, `failpoints`, `plaintext-test-store`, both, and `in-memory-key-store`, and so is the workspace clippy
    - `--test log_store`: 9 passed with no features, 10 passed with `plaintext-test-store`
    - `cargo test --workspace` passes, and `cargo test -p meep-storage` passes with each of the three features
    - every `.github/scripts/check-*.sh` and `guard.sh` is clean (see H2 for `check-release-features.sh`)
- F7. None of the file, module, function, test or type names this directive introduces exist on `main`. The `genesis_entry` and `genesis_hash` helpers in `crates/meep-core/tests/change_log_entry.rs` are local to that test and don't clash.

**Hints to check, not facts:**
- H1. F6 was measured on Windows. The trigger codes and `pragma_table_info` should behave the same on Linux CI; report any difference.
- H2. Locally, `check-release-features.sh` needs a Perl that can build vendored OpenSSL in release mode first on `PATH`. If it fails locally on `openssl-sys`, report that and rely on the CI `release-features` job.

---

## S0. Record

- **S0.1** Create branch `feat/002-log-store` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_1900-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_1900-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T033), before the stored log

- **S1.1** Create `crates/meep-storage/tests/log_store.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The stored change log (spec 002 T033; FR-013, FR-014, FR-015, PLAN-17, PLAN-18): the rows of
  //! `change_log` hold exactly the entry body (data-model.md change_log.seq, change_log.prev_hash,
  //! change_log.hash), triggers refuse any update or delete of a row, and an append is part of the
  //! caller's transaction. Synthetic values only.

  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use meep_core::address::Address;
  use meep_core::change_log::{ChainHash, ChainedEntry, canonical_body};
  use meep_core::clock::parse_rfc3339;
  use meep_core::detail::DetailValue;
  use meep_core::ports::{Actor, EventKind, Outcome};
  use meep_storage::log_store::{self, NewEntry};
  use rusqlite::Connection;
  use serde_json::{Map, Value};

  const TS: &str = "2026-11-29T16:00:00Z";
  const ALIAS: &str = "alias-0001";
  const ADDRESS: &str = "Alpha.Meep.Personal.Notes.Sample";
  const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

  /// The columns of `change_log`, in order: the entry body's members plus its own hash.
  const COLUMNS: [&str; 9] = [
      "seq",
      "ts",
      "record_alias",
      "actor",
      "outcome",
      "kind",
      "details",
      "prev_hash",
      "hash",
  ];

  /// One stored row, as text and numbers.
  #[derive(Debug, Clone, PartialEq, Eq)]
  struct Row {
      seq: i64,
      ts: String,
      record_alias: Option<String>,
      actor: String,
      outcome: String,
      kind: String,
      details: String,
      prev_hash: String,
      hash: String,
  }

  fn genesis() -> NewEntry {
      log_store::genesis(parse_rfc3339(TS).unwrap(), 1)
  }

  fn record_created() -> NewEntry {
      NewEntry {
          ts: parse_rfc3339(TS).unwrap(),
          record_alias: Some(ALIAS.to_string()),
          actor: Actor::Owner,
          outcome: Outcome::Ok,
          kind: EventKind::new("record_created"),
          details: vec![DetailValue::Address(Address::parse(ADDRESS).unwrap())],
      }
  }

  /// An in-memory database with the `change_log` table and its triggers.
  fn log_db() -> Connection {
      let mut conn = Connection::open_in_memory().unwrap();
      let tx = conn.transaction().unwrap();
      log_store::create(&tx).unwrap();
      tx.commit().unwrap();
      conn
  }

  /// `log_db` holding the genesis entry and one `record_created` entry.
  fn two_entries() -> (Connection, Vec<ChainedEntry>) {
      let mut conn = log_db();
      let tx = conn.transaction().unwrap();
      let sealed = vec![
          log_store::append(&tx, genesis()).unwrap(),
          log_store::append(&tx, record_created()).unwrap(),
      ];
      tx.commit().unwrap();
      (conn, sealed)
  }

  fn rows(conn: &Connection) -> Vec<Row> {
      let mut stmt = conn
          .prepare(
              "SELECT seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash
               FROM change_log ORDER BY seq",
          )
          .unwrap();
      stmt.query_map([], |r| {
          Ok(Row {
              seq: r.get(0)?,
              ts: r.get(1)?,
              record_alias: r.get(2)?,
              actor: r.get(3)?,
              outcome: r.get(4)?,
              kind: r.get(5)?,
              details: r.get(6)?,
              prev_hash: r.get(7)?,
              hash: r.get(8)?,
          })
      })
      .unwrap()
      .map(|row| row.unwrap())
      .collect()
  }

  /// The entry body rebuilt from a stored row's columns, in canonical form.
  fn body_from_row(row: &Row) -> Vec<u8> {
      let mut body = Map::new();
      body.insert("seq".to_string(), Value::from(row.seq));
      body.insert("ts".to_string(), Value::String(row.ts.clone()));
      body.insert(
          "record_alias".to_string(),
          row.record_alias.clone().map_or(Value::Null, Value::String),
      );
      body.insert("actor".to_string(), Value::String(row.actor.clone()));
      body.insert("outcome".to_string(), Value::String(row.outcome.clone()));
      body.insert("kind".to_string(), Value::String(row.kind.clone()));
      body.insert(
          "details".to_string(),
          serde_json::from_str(&row.details).unwrap(),
      );
      body.insert(
          "prev_hash".to_string(),
          Value::String(row.prev_hash.clone()),
      );
      serde_json_canonicalizer::to_vec(&Value::Object(body)).unwrap()
  }

  /// True when `result` failed because a trigger raised (SQLITE_CONSTRAINT_TRIGGER).
  fn refused_by_trigger(result: rusqlite::Result<usize>) -> bool {
      matches!(result, Err(rusqlite::Error::SqliteFailure(e, _))
          if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_TRIGGER)
  }

  /// data-model.md change_log: the table has exactly the body's members plus `hash`, and nothing
  /// else (no record id, no content).
  #[test]
  fn the_table_has_exactly_the_body_columns() {
      let conn = log_db();
      let mut stmt = conn
          .prepare("SELECT name FROM pragma_table_info('change_log') ORDER BY cid")
          .unwrap();
      let names: Vec<String> = stmt
          .query_map([], |r| r.get(0))
          .unwrap()
          .map(|n| n.unwrap())
          .collect();
      assert_eq!(names, COLUMNS);
  }

  /// FR-013, PLAN-17 (change_log.seq, change_log.prev_hash, change_log.hash): each row rebuilds the
  /// exact canonical body that was hashed, and stores that hash.
  #[test]
  fn rows_hold_exactly_the_entry_body() {
      let (conn, sealed) = two_entries();
      let stored = rows(&conn);
      assert_eq!(stored.len(), 2);
      for (row, entry) in stored.iter().zip(&sealed) {
          let expected = canonical_body(entry.entry(), entry.prev_hash()).unwrap();
          assert_eq!(body_from_row(row), expected, "body of seq {}", row.seq);
          assert_eq!(row.hash, entry.hash().to_hex(), "hash of seq {}", row.seq);
          assert_eq!(row.prev_hash, entry.prev_hash().to_hex());
      }
      assert_eq!(stored[0].seq, 0);
      assert_eq!(stored[1].seq, 1);
      assert_eq!(stored[1].prev_hash, stored[0].hash, "the chain links");
  }

  /// PLAN-17, contracts/change-log-entry.md: the genesis entry is `store_created` at seq 0, by the
  /// system, with no record and only `format_version`, linked to 64 zeros.
  #[test]
  fn the_genesis_entry_is_store_created_at_seq_zero() {
      let (conn, _) = two_entries();
      let first = rows(&conn).remove(0);
      assert_eq!(
          first,
          Row {
              seq: 0,
              ts: TS.to_string(),
              record_alias: None,
              actor: "system".to_string(),
              outcome: "ok".to_string(),
              kind: "store_created".to_string(),
              details: r#"{"format_version":"1"}"#.to_string(),
              prev_hash: ZEROS.to_string(),
              hash: first.hash.clone(),
          }
      );
      assert_eq!(first.prev_hash, ChainHash::GENESIS.to_hex());
      let second = rows(&conn).remove(1);
      assert_eq!(second.record_alias.as_deref(), Some(ALIAS));
      assert_eq!(second.actor, "owner");
      assert_eq!(
          second.details,
          r#"{"address":"Alpha.Meep.Personal.Notes.Sample"}"#
      );
  }

  /// FR-013, FR-014: triggers refuse every way of changing or removing a stored row, and the rows
  /// are unchanged afterwards.
  #[test]
  fn triggers_refuse_any_update_or_delete() {
      let (conn, _) = two_entries();
      let before = rows(&conn);
      let attempts = [
          "UPDATE change_log SET kind = 'record_deleted' WHERE seq = 1",
          "UPDATE change_log SET hash = prev_hash",
          "DELETE FROM change_log WHERE seq = 1",
          "DELETE FROM change_log",
          // A REPLACE removes the old row without firing delete triggers; the insert trigger
          // refuses it because its seq is not the next one.
          "INSERT OR REPLACE INTO change_log
               (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
               SELECT seq, ts, record_alias, actor, outcome, 'record_deleted', details, prev_hash, hash
               FROM change_log WHERE seq = 1",
          "INSERT INTO change_log
               (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
               SELECT seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash
               FROM change_log WHERE seq = 1
               ON CONFLICT (seq) DO UPDATE SET kind = 'record_deleted'",
      ];
      for sql in attempts {
          assert!(refused_by_trigger(conn.execute(sql, [])), "refused: {sql}");
      }
      assert_eq!(rows(&conn), before, "no row changed");
  }

  /// FR-013: a row can only be added as the next entry; a gap in `seq` is refused.
  #[test]
  fn an_insert_out_of_sequence_is_refused() {
      let (conn, _) = two_entries();
      let before = rows(&conn);
      let gap = "INSERT INTO change_log
           (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
           SELECT 5, ts, record_alias, actor, outcome, kind, details, hash, hash
           FROM change_log WHERE seq = 1";
      assert!(refused_by_trigger(conn.execute(gap, [])));
      assert_eq!(rows(&conn), before);
  }

  /// FR-015, PLAN-18: an append is part of the caller's transaction, so a rolled-back transaction
  /// leaves no entry, even after several appends.
  #[test]
  fn a_rolled_back_transaction_leaves_no_entry() {
      let mut conn = log_db();
      {
          let tx = conn.transaction().unwrap();
          log_store::append(&tx, genesis()).unwrap();
          log_store::append(&tx, record_created()).unwrap();
          assert_eq!(rows(&tx).len(), 2, "visible inside the transaction");
          // Dropped without commit: rolled back.
      }
      assert!(rows(&conn).is_empty());
  }

  /// FR-015: a later failure in the same transaction takes the append with it.
  #[test]
  fn a_failure_after_the_append_takes_the_entry_with_it() {
      let mut conn = log_db();
      let tx = conn.transaction().unwrap();
      log_store::append(&tx, genesis()).unwrap();
      assert!(
          tx.execute("INSERT INTO no_such_table VALUES (1)", [])
              .is_err()
      );
      tx.rollback().unwrap();
      assert!(rows(&conn).is_empty());
  }

  /// PLAN-17: the previous hash is read in the appending transaction, so an entry appended in a
  /// later transaction links to the last committed one.
  #[test]
  fn a_later_transaction_links_to_the_last_committed_entry() {
      let mut conn = log_db();
      let tx = conn.transaction().unwrap();
      let first = log_store::append(&tx, genesis()).unwrap();
      tx.commit().unwrap();

      let tx = conn.transaction().unwrap();
      let second = log_store::append(&tx, record_created()).unwrap();
      tx.commit().unwrap();

      assert_eq!(second.entry().seq, 1);
      assert_eq!(second.prev_hash(), first.hash());
      assert_eq!(rows(&conn).len(), 2);
  }

  /// PLAN-17: the first entry of an empty log gets seq 0 and the zero link, whatever its kind.
  #[test]
  fn the_first_entry_gets_seq_zero_and_the_zero_link() {
      let mut conn = log_db();
      let tx = conn.transaction().unwrap();
      let first = log_store::append(&tx, record_created()).unwrap();
      tx.commit().unwrap();
      // The first entry always gets seq 0 and the zero link; the genesis kind is the caller's job,
      // and store creation is the one caller that writes it.
      assert_eq!(first.entry().seq, 0);
      assert_eq!(first.prev_hash(), ChainHash::GENESIS);
  }

  /// data-model.md state transitions: creating a store writes the genesis entry in the same
  /// transaction as the header, and the created store's log refuses a delete.
  #[cfg(feature = "plaintext-test-store")]
  #[test]
  fn store_creation_writes_the_genesis_entry() {
      use meep_core::clock::FixedClock;
      use meep_storage::store::Store;

      let dir = tempfile::tempdir().unwrap();
      let clock = FixedClock::new(parse_rfc3339(TS).unwrap());
      drop(Store::create_plaintext(dir.path(), &clock).unwrap());
      let conn = Connection::open(dir.path().join("store.db")).unwrap();
      let stored = rows(&conn);
      assert_eq!(stored.len(), 1, "only the genesis entry");
      let genesis = &stored[0];
      assert_eq!(genesis.seq, 0);
      assert_eq!(genesis.ts, TS);
      assert_eq!(genesis.kind, "store_created");
      assert_eq!(genesis.actor, "system");
      assert_eq!(genesis.record_alias, None);
      assert_eq!(genesis.details, r#"{"format_version":"1"}"#);
      assert_eq!(genesis.prev_hash, ZEROS);
      assert!(refused_by_trigger(
          conn.execute("DELETE FROM change_log", [])
      ));
      assert_eq!(rows(&conn).len(), 1);
  }
  ```
- **S1.2** Commit S1.1 alone. The message says it fails to compile until S2 (no `log_store` module, no `serde_json` or `serde_json_canonicalizer` dependency).
  - **Accept when** (run on the S1 commit; it is meant to fail):
    ```
    out=$(cargo test -p meep-storage --test log_store 2>&1); s=$?; printf '%s\n' "$out" | grep -E '^error' ; [ $s -ne 0 ] && printf '%s\n' "$out" | grep -q 'unresolved import `meep_storage::log_store`'
    ```

## S2. The stored log (T034)

- **S2.1** In `crates/meep-storage/Cargo.toml`, insert the EXACT lines right after the line `tempfile = "3"` in `[dependencies]`. Change nothing else in the file. Let `cargo` update `Cargo.lock`, which changes only the `meep-storage` dependency list (F3).

  EXACT:
  ```
  # The stored change log: the details object as canonical JSON, and entry times (T034, PLAN-17).
  serde_json = "1"
  serde_json_canonicalizer = "0.4.1"
  time = "0.3"
  ```
- **S2.2** Create `crates/meep-storage/src/log_store.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The stored change log (spec 002 T034; FR-013, FR-014, FR-015, PLAN-17, PLAN-18).
  //! One `change_log` row per entry: the members of the hashed body (data-model.md change_log.seq,
  //! change_log.kind, change_log.prev_hash) plus its hash (change_log.hash). Triggers refuse any
  //! update or delete of a row and any insert that is not the next `seq`. An append runs inside the
  //! caller's transaction and reads the previous hash in that same transaction, so the entry lands
  //! with the change it records or not at all. Kind registration, allowed-detail checks and
  //! `verify()` come with the ports (T077 and on).

  use meep_core::change_log::{ChainHash, ChainedEntry};
  use meep_core::clock::to_rfc3339;
  use meep_core::detail::DetailValue;
  use meep_core::errors::{Cause, Error};
  use meep_core::ports::{Actor, EventKind, LogEntryView, Outcome};
  use rusqlite::{OptionalExtension, Transaction, params};
  use serde_json::{Map, Value};
  use time::OffsetDateTime;

  /// The kind of the genesis entry (contracts/change-log-entry.md).
  const STORE_CREATED: &str = "store_created";

  /// The table and its triggers. The error text is fixed and content-free (LOG-01).
  const CREATE_CHANGE_LOG: &str = "CREATE TABLE change_log (
      seq INTEGER PRIMARY KEY CHECK (seq >= 0),
      ts TEXT NOT NULL,
      record_alias TEXT,
      actor TEXT NOT NULL CHECK (actor IN ('owner', 'system')),
      outcome TEXT NOT NULL CHECK (outcome IN ('ok', 'refused', 'failed')),
      kind TEXT NOT NULL,
      details TEXT NOT NULL,
      prev_hash TEXT NOT NULL CHECK (length(prev_hash) = 64),
      hash TEXT NOT NULL CHECK (length(hash) = 64)
  ) STRICT;
  CREATE TRIGGER change_log_no_update BEFORE UPDATE ON change_log
  BEGIN
      SELECT RAISE(ABORT, 'change_log is append-only');
  END;
  CREATE TRIGGER change_log_no_delete BEFORE DELETE ON change_log
  BEGIN
      SELECT RAISE(ABORT, 'change_log is append-only');
  END;
  CREATE TRIGGER change_log_next_seq_only BEFORE INSERT ON change_log
  WHEN NEW.seq IS NOT (SELECT coalesce(max(seq) + 1, 0) FROM change_log)
  BEGIN
      SELECT RAISE(ABORT, 'change_log is append-only');
  END;";

  const SELECT_LAST: &str = "SELECT seq, hash FROM change_log ORDER BY seq DESC LIMIT 1";

  const INSERT_ENTRY: &str = "INSERT INTO change_log
      (seq, ts, record_alias, actor, outcome, kind, details, prev_hash, hash)
      VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";

  /// An entry to append. Its `seq` and `prev_hash` come from the log itself.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct NewEntry {
      pub ts: OffsetDateTime,
      pub record_alias: Option<String>,
      pub actor: Actor,
      pub outcome: Outcome,
      pub kind: EventKind,
      pub details: Vec<DetailValue>,
  }

  /// The genesis entry written when a store is created: `store_created` by the system, with no
  /// record and only `format_version` (contracts/change-log-entry.md).
  pub fn genesis(ts: OffsetDateTime, format_version: u32) -> NewEntry {
      NewEntry {
          ts,
          record_alias: None,
          actor: Actor::System,
          outcome: Outcome::Ok,
          kind: EventKind::new(STORE_CREATED),
          details: vec![DetailValue::FormatVersion(format_version)],
      }
  }

  /// Create the `change_log` table and its triggers inside `tx`.
  pub fn create(tx: &Transaction<'_>) -> Result<(), Error> {
      tx.execute_batch(CREATE_CHANGE_LOG)
          .map_err(|e| store_failed(&e))
  }

  /// Append `new` as the next entry inside `tx`: the previous entry's `seq` and hash are read in
  /// `tx`, the entry is sealed, and its row is inserted. Nothing is kept unless the caller commits.
  pub fn append(tx: &Transaction<'_>, new: NewEntry) -> Result<ChainedEntry, Error> {
      let last: Option<(i64, String)> = tx
          .query_row(SELECT_LAST, [], |r| Ok((r.get(0)?, r.get(1)?)))
          .optional()
          .map_err(|e| store_failed(&e))?;
      let unreadable = Error::StoreFailed { cause: Cause::None };
      let (seq, prev_hash) = match last {
          None => (0, ChainHash::GENESIS),
          Some((last_seq, last_hash)) => {
              let next = u64::try_from(last_seq)
                  .ok()
                  .and_then(|s| s.checked_add(1))
                  .ok_or_else(|| unreadable.clone())?;
              let prev = ChainHash::from_hex(&last_hash).ok_or_else(|| unreadable.clone())?;
              (next, prev)
          }
      };
      let sealed = ChainedEntry::seal(
          LogEntryView {
              seq,
              ts: new.ts,
              record_alias: new.record_alias,
              actor: new.actor,
              outcome: new.outcome,
              kind: new.kind,
              details: new.details,
          },
          prev_hash,
      )?;
      let entry = sealed.entry();
      let ts = to_rfc3339(entry.ts).map_err(|_| unreadable.clone())?;
      let details = details_text(&entry.details).ok_or_else(|| unreadable.clone())?;
      tx.execute(
          INSERT_ENTRY,
          params![
              i64::try_from(entry.seq).map_err(|_| unreadable)?,
              ts,
              entry.record_alias,
              actor_text(entry.actor),
              outcome_text(entry.outcome),
              entry.kind.as_str(),
              details,
              sealed.prev_hash().to_hex(),
              sealed.hash().to_hex(),
          ],
      )
      .map_err(|e| store_failed(&e))?;
      Ok(sealed)
  }

  /// The `details` member as stored: the canonical JSON object of each key's stored text, the same
  /// object that is inside the hashed body (D17-A).
  fn details_text(details: &[DetailValue]) -> Option<String> {
      let mut map = Map::new();
      for value in details {
          map.insert(
              value.key().as_str().to_string(),
              Value::String(value.to_stored()),
          );
      }
      serde_json_canonicalizer::to_string(&Value::Object(map)).ok()
  }

  fn actor_text(actor: Actor) -> &'static str {
      match actor {
          Actor::Owner => "owner",
          Actor::System => "system",
      }
  }

  fn outcome_text(outcome: Outcome) -> &'static str {
      match outcome {
          Outcome::Ok => "ok",
          Outcome::Refused => "refused",
          Outcome::Failed => "failed",
      }
  }

  fn store_failed(e: &rusqlite::Error) -> Error {
      let cause = match e {
          rusqlite::Error::SqliteFailure(err, _) => Cause::Sqlite(err.extended_code),
          _ => Cause::None,
      };
      Error::StoreFailed { cause }
  }
  ```
- **S2.3** In `crates/meep-storage/src/lib.rs`, insert the EXACT line right after the line `pub mod keychain;`. Change nothing else.

  EXACT:
  ```
  pub mod log_store;
  ```
- **S2.4** In `crates/meep-storage/src/store.rs`, make exactly these three changes. Change nothing else.
  - (a) Insert the EXACT line right before the line `use data_encoding::HEXLOWER;`.

    EXACT:
    ```
    use crate::log_store;
    ```
  - (b) Replace these four lines, which start `write_header`:
    ```
    /// Create the header table and its one row, in one transaction (data-model.md store_header).
    fn write_header(conn: &mut Connection, clock: &dyn Clock) -> Result<(), Error> {
        let created_at =
            to_rfc3339(clock.now()).map_err(|_| Error::StoreOpenFailed { cause: Cause::None })?;
    ```
    with the EXACT text:
    ```
    /// Create the header table and its one row, and the change log with its genesis entry, in one
    /// transaction (data-model.md store_header and change_log; PLAN-17, T034).
    fn write_header(conn: &mut Connection, clock: &dyn Clock) -> Result<(), Error> {
        let now = clock.now();
        let created_at = to_rfc3339(now).map_err(|_| Error::StoreOpenFailed { cause: Cause::None })?;
    ```
  - (c) In `write_header`, replace the line `    tx.commit().map_err(|e| open_failed(&e))` and the `}` that closes the function with the EXACT text:
    ```
        log_store::create(&tx).map_err(during_create)?;
        log_store::append(&tx, log_store::genesis(now, FORMAT_VERSION)).map_err(during_create)?;
        tx.commit().map_err(|e| open_failed(&e))
    }

    /// A store failure while the store is being created is reported as a failed create.
    fn during_create(e: Error) -> Error {
        match e {
            Error::StoreFailed { cause } => Error::StoreOpenFailed { cause },
            other => other,
        }
    }
    ```
- **S2.5** In `specs/002-foundation/tasks.md`, tick T033 and T034 (`- [ ]` becomes `- [x]`). Change no other text.
- No `unwrap`, `expect`, `panic!`, logging, printing or `format!` in `src/` (F4).
- **Stop if:**
  - a test fails after S2 (report its output)
  - `triggers_refuse_any_update_or_delete` fails on Linux CI. Report it instead of loosening the test.
  - an existing test in `store_core.rs`, `engine_behavior.rs`, `scan_helper.rs` or `tests/crash/` fails after S2. The genesis entry is a new row in every new store; report which test fails and how.

## S3. Accept when

Run from the repository root. Put the raw output in the PR body, with build lines cut to `Compiling`, `Finished` and test results, and any local path replaced by `<repo>`.

- **S3.1** Tests, names paired with runs:
  ```
  for t in the_table_has_exactly_the_body_columns rows_hold_exactly_the_entry_body the_genesis_entry_is_store_created_at_seq_zero triggers_refuse_any_update_or_delete an_insert_out_of_sequence_is_refused a_rolled_back_transaction_leaves_no_entry a_failure_after_the_append_takes_the_entry_with_it a_later_transaction_links_to_the_last_committed_entry the_first_entry_gets_seq_zero_and_the_zero_link store_creation_writes_the_genesis_entry; do grep -q "fn $t" crates/meep-storage/tests/log_store.rs || { echo "missing $t"; exit 1; }; done \
  && cargo test -p meep-storage --test log_store 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 9 passed' \
  && cargo test -p meep-storage --features plaintext-test-store --test log_store 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 10 passed'
  ```
- **S3.2** Gates. Run every check script, not only the ones this directive names (PL-23):
  ```
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features failpoints -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features plaintext-test-store -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features failpoints,plaintext-test-store -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features in-memory-key-store -- -D warnings \
  && cargo test --workspace \
  && cargo test -p meep-storage --features plaintext-test-store \
  && cargo test -p meep-storage --features in-memory-key-store \
  && cargo test -p meep-storage --features failpoints \
  && for s in .github/scripts/check-*.sh .github/scripts/guard.sh; do echo "== $s"; bash "$s" || { echo "FAILED $s"; exit 1; }; done \
  && grep -qE '^- \[x\] T033 ' specs/002-foundation/tasks.md && grep -qE '^- \[x\] T034 ' specs/002-foundation/tasks.md
  ```

## S4. Finish

- **S4.1** Whole-PR check on the final tree:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = "Cargo.lock crates/meep-storage/Cargo.toml crates/meep-storage/src/lib.rs crates/meep-storage/src/log_store.rs crates/meep-storage/src/store.rs crates/meep-storage/tests/log_store.rs docs/directives/Meep-Directive-ORC_2026-11-29_1900-CT.md specs/002-foundation/tasks.md " ] \
  && bash .github/scripts/guard.sh
  ```
- **S4.2** Open the PR as a draft, titled `Foundation: stored change log with append-only triggers and genesis entry (002:T033, T034; PLAN-17, PLAN-18)`. Its body lists:
  - every instruction ID with its Accept-when command and raw output
  - the Linux result of `--test log_store` from the CI `unit` log (H1)
  - every Deviation
- **S4.3** Wait for `all-green` on the latest run. Then **stop and report to the orchestrator** (stop point). Don't mark it ready.
- **S4.4** When the orchestrator says the PR is ready, wait for Codex and handle each thread under the standing rules. Then send the A6 report with the thread count. Don't merge.

## Out of scope (not this PR)

- `ChangeLog::register_kind`, allowed-detail checks, `verify` and `read` (T071, T077). `append` takes any kind and any typed details today; the ports put the registry in front of it.
- `FoundationLog` and the record operations that append (`record_created` and on), and the store core's failpoints that come with them.
- Opening a store made before this PR: no released store exists, and `open` doesn't check for the table.
