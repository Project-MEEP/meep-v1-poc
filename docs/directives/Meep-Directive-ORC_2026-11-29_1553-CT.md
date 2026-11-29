# Meep-Directive-ORC_2026-11-29_1553-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-test-harness` off `main`: spec 002 T031 (temporary store helper, crash-test child process and two-process helper) and T032 (raw-byte scan helper) |
| Expected head | `main` with **#57 merged** (T024/T025 KeyStore; its head was `484fe26`). This directive inserts a CI step right after the one #57 adds. **Stop if** `.github/workflows/ci.yml` has no line `run: cargo test -p meep-storage --features in-memory-key-store`. #56 (guard) may or may not be merged; it touches none of this directive's files. Otherwise, if `main` has moved past #57, run `git diff --name-only <#57 merge commit> origin/main` and continue only if none of the files this directive names changed. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** none needed. This builds test tooling the Confirmed plan already calls for (PLAN-18, PLAN-27, PLAN-16, FOUND-07), and it changes no product behavior. The orchestrator made these reversible choices (H-01); the owner sees them in the merge ask:
- The crash child supports `create`, `open` and `hold` today, wrapped in its own failpoints `crash_child.before` and `crash_child.after`. The store core's own failpoints come with the record operations (T034 on), and they fire inside the child unchanged.
- The child gets its key as a fill byte on the command line (`DbKey::from_bytes([fill; 32])`), never in an environment variable.
- The crash self-tests are the first tests in the single crash target `tests/crash/` that PLAN-18 names.
- The scan helper reads the free list from the SQLite file header itself (free pages), as well as scanning the whole file and its log.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_1553-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green` on the latest run, then **stop and report to the orchestrator** without marking it ready. While you wait, keep your turn going: poll every 60 seconds for up to 40 minutes, and never end your turn while saying you are waiting.
- After the orchestrator marks the PR ready, handle Codex: fix a finding only if the fix is under 20 lines and has a test; otherwise answer the thread and stop. Every thread must end fixed or answered (CLAUDE.md rule 11). Confirm with the GraphQL `reviewThreads` count, and report it. Then send the A6 report.
- Tests first: the S1 self-test commit comes before the S2 harness, and its message says it fails to compile.
- **EXACT** blocks land verbatim, written with the Write or Edit tool, never through shell command text.
- Before using any new name, check that it isn't already taken. Pair every test-name check with `cargo test`, because `cargo test` passes when no test matches.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing, and on any Stop-if. Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` and no "Generated with" lines (owner D2-A). Synthetic data only.
- No local paths in any file, commit, PR title, PR body or comment; use `<repo>`. CI's guard (SEC-06) scans the PR title and body, and each body edit re-runs CI, so make all body edits in one save.
- Don't install anything. Windows builds are slow (SQLCipher with vendored OpenSSL): use the repository's own `target` folder.

## Verified facts (orchestrator, `main` at `695996a` plus #57 at `484fe26`, 2026-11-29 15:53 CT)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `crates/meep-core/src/failpoint.rs` provides:
  - `configure_from_env()`, which reads `MEEP_FAILPOINTS` (`FAILPOINTS_ENV`) as `name=action;…`, with the actions `terminate`, `disk-full` and `permission-denied`
  - `hit` and the exported `failpoint!` macro
  - `FAILPOINT_EXIT_CODE = 86` for a `terminate` failpoint
  
  All of it is active only with meep-core's `failpoints` feature (or in meep-core's own tests).
- F2. `crates/meep-storage/Cargo.toml` has the features `plaintext-test-store` and `in-memory-key-store`, no `failpoints` feature, and no `[[bin]]`. `crates/meep-storage/src/bin/` and `crates/meep-storage/tests/support/` do not exist.
- F3. `.github/scripts/check-release-features.sh` already lists `failpoints` as test-only (step 1 defaults, step 2 release feature tree). Step 3 builds `cargo build --release --workspace` and scans the artifacts. A `[[bin]]` with `required-features = ["failpoints"]` is not built there, so the script needs no change. With the S2 manifest, `cargo tree --workspace --exclude meep-acceptance --edges normal,build -e features` shows no `failpoints` feature, and no package has a default feature.
- F4. `check-sec05.sh` check 5 and `check-logging.sh` scan `crates/meep-storage/src/**`, including `src/bin/`. So the child uses no `format!`/`write!`/`writeln!`/`println!`, and it writes stdout with `write_all`.
- F5. The workspace clippy lints deny `unwrap_used` and `expect_used` in product code (the child must not use them). Test targets allow them with `#![allow(clippy::unwrap_used, clippy::expect_used)]`, as `store_core.rs` does.
- F6. **Prototype (orchestrator, on a copy of #57's head, Windows):** the S1–S3 text below, applied as is, gives:
  - `cargo fmt --all --check` clean
  - `cargo clippy -p meep-storage --all-targets -- -D warnings` clean with no features, with `failpoints`, with `plaintext-test-store`, with both, and with `in-memory-key-store`
  - `cargo test -p meep-storage --features failpoints --test crash`: 5 passed
  - `cargo test -p meep-storage --features plaintext-test-store --test scan_helper`: 5 passed
  - `cargo test -p meep-storage` passes with no features and with each feature
  - `check-sec05.sh` and `check-logging.sh` clean
  - `cargo build -p meep-storage` with no features builds no `crash_child`
- F7. None of the file, test, function or binary names this directive introduces exist on `main`.

**Hints to check, not facts:**
- H1. F6 was measured on Windows. On Linux CI, the child exit codes and the `free_pages` reading should behave the same; report any difference.

---

## S0. Record

- **S0.1** Create branch `feat/002-test-harness` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_1553-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_1553-CT.md && bash .github/scripts/guard.sh`

## S1. Harness self-tests (T031, T032), before the harness

- **S1.1** Create `crates/meep-storage/tests/crash/main.rs` with exactly the EXACT text. It is the crash target PLAN-18 names, and these are its first tests.

  EXACT:
  ```
  //! Crash and fault tests: the single target PLAN-18 names (`tests/crash/`). These first tests
  //! prove the crash harness itself (spec 002 T031; FR-015, PLAN-18, PLAN-27); the stored log and
  //! record operations add theirs here. Built only with the test-only `failpoints` feature.
  #![cfg(feature = "failpoints")]
  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  #[path = "../support/mod.rs"]
  mod support;

  use meep_storage::store::Store;
  use support::{HeldStore, child_exit, key, run_child, temp_store};

  /// PLAN-18: a child stopped by a `terminate` failpoint ends with the failpoint exit code, and the
  /// store it had open still opens with its key and keeps its header.
  #[test]
  fn a_child_terminated_at_a_failpoint_exits_with_its_code_and_the_store_still_opens() {
      let dir = temp_store(0x11);
      let before = Store::open(dir.path(), &key(0x11))
          .unwrap()
          .header()
          .unwrap();
      let code = run_child("open", dir.path(), 0x11, "crash_child.after=terminate");
      assert_eq!(code, child_exit::TERMINATED);
      let after = Store::open(dir.path(), &key(0x11))
          .unwrap()
          .header()
          .unwrap();
      assert_eq!(after.store_id.to_string(), before.store_id.to_string());
  }

  /// PLAN-27: with no failpoint armed, the child completes its operation.
  #[test]
  fn a_child_with_no_failpoint_completes_its_operation() {
      let dir = tempfile::tempdir().unwrap();
      assert_eq!(run_child("create", dir.path(), 0x22, ""), child_exit::OK);
      assert!(Store::open(dir.path(), &key(0x22)).is_ok());
  }

  /// PLAN-18 analysis fix: an injected I/O error is reported by its own exit code, and an error
  /// before `create` leaves the directory empty.
  #[test]
  fn an_injected_io_error_is_reported_and_nothing_is_created() {
      let dir = tempfile::tempdir().unwrap();
      let code = run_child("create", dir.path(), 0x22, "crash_child.before=disk-full");
      assert_eq!(code, child_exit::INJECTED);
      assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
  }

  /// The child reports a store refusal (a wrong key) by its own exit code, not as a crash.
  #[test]
  fn a_store_refusal_in_the_child_has_its_own_exit_code() {
      let dir = temp_store(0x11);
      assert_eq!(
          run_child("open", dir.path(), 0x33, ""),
          child_exit::STORE_ERROR
      );
  }

  /// FR-024, PLAN-27: the two-process helper holds the store open in a second process until it is
  /// released, and the child then exits cleanly.
  #[test]
  fn a_second_process_holds_the_store_until_released() {
      let dir = temp_store(0x11);
      let held = HeldStore::start(dir.path(), 0x11);
      assert_eq!(held.release(), child_exit::OK);
      assert!(Store::open(dir.path(), &key(0x11)).is_ok());
  }
  ```
- **S1.2** Create `crates/meep-storage/tests/scan_helper.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Proof that the raw-byte scan helper works (spec 002 T032; SC-002, FR-010, PLAN-16, FOUND-07):
  //! it finds planted content where it is and misses it where it is not. Built only with the
  //! test-only `plaintext-test-store` feature.
  #![cfg(feature = "plaintext-test-store")]
  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  mod support;

  use meep_storage::store::Store;
  use support::clock;
  use support::scan::{FAKE_KEY, SENTINEL, plant, scan, unplant};

  fn plaintext_store() -> tempfile::TempDir {
      let dir = tempfile::tempdir().unwrap();
      drop(Store::create_plaintext(dir.path(), &clock()).unwrap());
      dir
  }

  /// SC-002: a planted sentinel and fake key are found in the store file once the log is folded in.
  #[test]
  fn the_scan_finds_a_planted_sentinel_and_key() {
      let dir = plaintext_store();
      let conn = plant(dir.path(), 64);
      conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
          .unwrap();
      drop(conn);
      assert!(scan(dir.path(), SENTINEL).store_file);
      assert!(scan(dir.path(), &FAKE_KEY).store_file);
  }

  /// SC-002: the scan reports nothing in a store where nothing was planted.
  #[test]
  fn the_scan_finds_nothing_that_was_never_planted() {
      let dir = plaintext_store();
      assert!(!scan(dir.path(), SENTINEL).anywhere());
      assert!(!scan(dir.path(), &FAKE_KEY).anywhere());
  }

  /// PLAN-16: the scan reads the write-ahead log before it is folded into the store file.
  #[test]
  fn the_scan_reads_the_write_ahead_log() {
      let dir = plaintext_store();
      let conn = plant(dir.path(), 64);
      let found = scan(dir.path(), SENTINEL);
      drop(conn);
      assert!(found.wal);
  }

  /// PLAN-16: with `secure_delete` off, deleted content stays on the free pages, and the scan sees
  /// it there. This is the control that proves the free-page scan can find a leftover.
  #[test]
  fn the_scan_sees_deleted_content_on_free_pages_when_secure_delete_is_off() {
      let dir = plaintext_store();
      let conn = plant(dir.path(), 20_000);
      conn.execute_batch("PRAGMA secure_delete = OFF; PRAGMA wal_checkpoint(TRUNCATE);")
          .unwrap();
      unplant(&conn);
      drop(conn);
      let found = scan(dir.path(), SENTINEL);
      assert!(found.free_pages, "{found:?}");
      assert!(scan(dir.path(), &FAKE_KEY).free_pages);
  }

  /// PLAN-16, FR-010: with `secure_delete` on, the deleted content is gone from the store file, its
  /// log and its free pages.
  #[test]
  fn deleted_content_is_gone_everywhere_when_secure_delete_is_on() {
      let dir = plaintext_store();
      let conn = plant(dir.path(), 20_000);
      conn.execute_batch("PRAGMA secure_delete = ON; PRAGMA wal_checkpoint(TRUNCATE);")
          .unwrap();
      unplant(&conn);
      drop(conn);
      assert_eq!(scan(dir.path(), SENTINEL), support::scan::Found::default());
      assert_eq!(scan(dir.path(), &FAKE_KEY), support::scan::Found::default());
  }
  ```
- **S1.3** Commit S1.1 and S1.2 together. The message says they fail to compile until S2 (no `support` module, no `crash_child` binary, no `failpoints` feature).

## S2. The harness (T031, T032)

- **S2.1** In `crates/meep-storage/Cargo.toml`, replace the two feature lines `plaintext-test-store = []` and `in-memory-key-store = []` (the end of the `[features]` table) with the EXACT block. Change nothing else in the file.

  EXACT:
  ```
  plaintext-test-store = []
  in-memory-key-store = []
  # Crash hooks and the crash-test child process (PLAN-18, T031).
  failpoints = ["meep-core/failpoints"]

  # The crash-test child process: built only with the test-only `failpoints` feature, so a release
  # build never contains it (FOUND-07, T031).
  [[bin]]
  name = "crash_child"
  path = "src/bin/crash_child.rs"
  required-features = ["failpoints"]
  ```
- **S2.2** Create `crates/meep-storage/src/bin/crash_child.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Crash-test child process (spec 002 T031; PLAN-18, PLAN-27, FR-015). Built only with the
  //! test-only `failpoints` feature, so a release build never contains it (FOUND-07).
  //!
  //! Usage: `crash_child <create|open|hold> <absolute store dir> <key fill byte>`. Failpoints come
  //! from `MEEP_FAILPOINTS`. `crash_child.before` and `crash_child.after` wrap the operation; the
  //! store core's own failpoints fire inside it as they are added. `hold` opens the store, writes
  //! `ready` on stdout and keeps it open until stdin closes (the two-process helper).

  use meep_core::clock::SystemClock;
  use meep_storage::store::{DbKey, Store};
  use std::io::{Read, Write};
  use std::path::Path;
  use std::process::ExitCode;

  /// The operation finished.
  const EXIT_OK: u8 = 0;
  /// The arguments or the failpoint spec could not be read.
  const EXIT_USAGE: u8 = 2;
  /// A failpoint returned an injected I/O error.
  const EXIT_INJECTED: u8 = 3;
  /// The store refused or failed the operation.
  const EXIT_STORE_ERROR: u8 = 4;

  fn main() -> ExitCode {
      let args: Vec<String> = std::env::args().collect();
      let (Some(op), Some(dir), Some(fill)) = (args.get(1), args.get(2), args.get(3)) else {
          return ExitCode::from(EXIT_USAGE);
      };
      let Ok(fill) = fill.parse::<u8>() else {
          return ExitCode::from(EXIT_USAGE);
      };
      if meep_core::failpoint::configure_from_env().is_err() {
          return ExitCode::from(EXIT_USAGE);
      }
      let dir = Path::new(dir);
      let key = DbKey::from_bytes([fill; 32]);
      if meep_core::failpoint!("crash_child.before").is_err() {
          return ExitCode::from(EXIT_INJECTED);
      }
      let opened = match op.as_str() {
          "create" => Store::create(dir, &key, &SystemClock),
          "open" | "hold" => Store::open(dir, &key),
          _ => return ExitCode::from(EXIT_USAGE),
      };
      let Ok(store) = opened else {
          return ExitCode::from(EXIT_STORE_ERROR);
      };
      // The store is still open here, so a `terminate` failpoint ends the process with it open.
      if meep_core::failpoint!("crash_child.after").is_err() {
          return ExitCode::from(EXIT_INJECTED);
      }
      if op == "hold" {
          hold();
      }
      drop(store);
      ExitCode::from(EXIT_OK)
  }

  /// Tell the parent the store is open, then wait until the parent closes stdin.
  fn hold() {
      let mut out = std::io::stdout();
      if out.write_all(b"ready\n").and_then(|()| out.flush()).is_ok() {
          let mut sink = Vec::new();
          let _ = std::io::stdin().read_to_end(&mut sink);
      }
  }
  ```
- **S2.3** Create `crates/meep-storage/tests/support/mod.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Shared test harness for the storage tests (spec 002 T031; PLAN-27, FR-015, FR-024).
  //! Each test target includes it with `mod support;`; not every target uses every helper.
  #![allow(dead_code)]

  use meep_core::clock::{FixedClock, parse_rfc3339};
  use meep_storage::store::{DbKey, Store};

  pub mod scan;

  /// The store file name inside a store directory (data-model.md file names).
  pub const STORE_FILE: &str = "store.db";
  /// The write-ahead log beside it.
  pub const WAL_FILE: &str = "store.db-wal";
  /// The fixed creation time the harness clock reports.
  pub const CREATED_AT: &str = "2026-11-29T16:00:00Z";

  /// A synthetic database key: 32 copies of `fill`.
  pub fn key(fill: u8) -> DbKey {
      DbKey::from_bytes([fill; 32])
  }

  /// A clock fixed at `CREATED_AT`.
  pub fn clock() -> FixedClock {
      FixedClock::new(parse_rfc3339(CREATED_AT).expect("CREATED_AT is RFC 3339"))
  }

  /// A temporary directory holding a closed store keyed with `key(fill)`. The directory and the
  /// store are removed when the returned value is dropped.
  pub fn temp_store(fill: u8) -> tempfile::TempDir {
      let dir = tempfile::tempdir().expect("temporary directory");
      drop(Store::create(dir.path(), &key(fill), &clock()).expect("create the store"));
      dir
  }

  /// True when `needle` occurs anywhere in `haystack`.
  pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
      !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
  }

  /// Exit codes of `crash_child` (see `src/bin/crash_child.rs`).
  pub mod child_exit {
      pub const OK: i32 = 0;
      pub const USAGE: i32 = 2;
      pub const INJECTED: i32 = 3;
      pub const STORE_ERROR: i32 = 4;
      /// A `terminate` failpoint (meep-core `FAILPOINT_EXIT_CODE`).
      pub const TERMINATED: i32 = meep_core::failpoint::FAILPOINT_EXIT_CODE;
  }

  /// Run one `crash_child` operation on `dir` with `key(fill)` and the failpoints in `spec`
  /// (`name=action;…`, empty for none), and return its exit code.
  #[cfg(feature = "failpoints")]
  pub fn run_child(op: &str, dir: &std::path::Path, fill: u8, spec: &str) -> i32 {
      std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
          .arg(op)
          .arg(dir)
          .arg(fill.to_string())
          .env(meep_core::failpoint::FAILPOINTS_ENV, spec)
          .status()
          .expect("start crash_child")
          .code()
          .expect("crash_child exited with a code")
  }

  /// A second process holding the store open (the two-process helper for the lock tests).
  #[cfg(feature = "failpoints")]
  pub struct HeldStore {
      child: std::process::Child,
  }

  #[cfg(feature = "failpoints")]
  impl HeldStore {
      /// Start a child that opens the store at `dir` with `key(fill)` and wait until it has.
      pub fn start(dir: &std::path::Path, fill: u8) -> HeldStore {
          use std::io::BufRead;
          let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_crash_child"))
              .arg("hold")
              .arg(dir)
              .arg(fill.to_string())
              .env(meep_core::failpoint::FAILPOINTS_ENV, "")
              .stdin(std::process::Stdio::piped())
              .stdout(std::process::Stdio::piped())
              .spawn()
              .expect("start crash_child hold");
          let stdout = child.stdout.take().expect("child stdout");
          let mut line = String::new();
          std::io::BufReader::new(stdout)
              .read_line(&mut line)
              .expect("read from crash_child");
          assert_eq!(line, "ready\n", "the holding child opened the store");
          HeldStore { child }
      }

      /// Close the child's stdin so it closes the store and exits; return its exit code.
      pub fn release(mut self) -> i32 {
          drop(self.child.stdin.take());
          self.child
              .wait()
              .expect("wait for crash_child hold")
              .code()
              .expect("crash_child exited with a code")
      }
  }
  ```
- **S2.4** Create `crates/meep-storage/tests/support/scan.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Raw-byte scan helper (spec 002 T032; SC-002, FR-010, PLAN-16, FOUND-07). It works on a store
  //! made with the test-only `plaintext-test-store` feature, so page bytes are visible: it plants a
  //! sentinel and a known fake key, and scans the store file, its write-ahead log and its free
  //! pages. The destruction tests use it to prove that deleted content is gone.

  use super::{STORE_FILE, WAL_FILE, contains};
  use std::path::Path;

  /// Synthetic content the destruction tests look for.
  pub const SENTINEL: &[u8] = b"MEEP-T032-SENTINEL-5B1E";
  /// A known fake key, never a real one: 32 bytes of 0xA5.
  pub const FAKE_KEY: [u8; 32] = [0xA5; 32];
  /// The table the plant writes to.
  pub const PROBE_TABLE: &str = "scan_probe";

  /// Where a needle was found.
  #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
  pub struct Found {
      /// Anywhere in `store.db`, free pages included.
      pub store_file: bool,
      /// Anywhere in `store.db-wal`, if it exists.
      pub wal: bool,
      /// In a page on the store file's free list.
      pub free_pages: bool,
  }

  impl Found {
      /// True when the needle was found anywhere.
      pub fn anywhere(&self) -> bool {
          self.store_file || self.wal || self.free_pages
      }
  }

  /// Plant `SENTINEL` and `FAKE_KEY` in the plaintext store at `dir`, each in its own row of
  /// `PROBE_TABLE`, padded to `pad` bytes so a large `pad` puts them on their own overflow pages.
  /// Returns the connection so the caller controls `secure_delete` and checkpoints.
  pub fn plant(dir: &Path, pad: usize) -> rusqlite::Connection {
      let conn = rusqlite::Connection::open(dir.join(STORE_FILE)).expect("open the plaintext store");
      conn.execute_batch(
          "CREATE TABLE IF NOT EXISTS scan_probe (id INTEGER PRIMARY KEY, body BLOB NOT NULL);",
      )
      .expect("create the probe table");
      for (id, needle) in [(1_i64, SENTINEL), (2_i64, &FAKE_KEY[..])] {
          let mut body = needle.to_vec();
          body.resize(pad.max(needle.len()), 0x20);
          conn.execute(
              "INSERT INTO scan_probe (id, body) VALUES (?1, ?2)",
              rusqlite::params![id, body],
          )
          .expect("plant a probe row");
      }
      conn
  }

  /// Delete the planted rows and fold the log into the store file.
  pub fn unplant(conn: &rusqlite::Connection) {
      conn.execute_batch("DELETE FROM scan_probe; PRAGMA wal_checkpoint(TRUNCATE);")
          .expect("delete the probe rows");
  }

  /// Scan the store at `dir` for `needle`.
  pub fn scan(dir: &Path, needle: &[u8]) -> Found {
      let db = std::fs::read(dir.join(STORE_FILE)).expect("read store.db");
      let wal = std::fs::read(dir.join(WAL_FILE)).unwrap_or_default();
      Found {
          store_file: contains(&db, needle),
          wal: contains(&wal, needle),
          free_pages: free_pages(&db).iter().any(|page| contains(page, needle)),
      }
  }

  /// The bytes of every page on the free list of the SQLite file `db` (file format: page size at
  /// offset 16, first trunk page at 32; a trunk page holds the next trunk, a leaf count and the
  /// leaf page numbers). Trunk pages are included: they are free pages too.
  pub fn free_pages(db: &[u8]) -> Vec<&[u8]> {
      if db.len() < 100 {
          return Vec::new();
      }
      let page_size = match u16::from_be_bytes([db[16], db[17]]) {
          1 => 65_536,
          n => usize::from(n),
      };
      let page = |n: u32| -> Option<&[u8]> {
          let start = (n as usize).checked_sub(1)?.checked_mul(page_size)?;
          db.get(start..start.checked_add(page_size)?)
      };
      let be = |b: &[u8], at: usize| u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
      let mut pages = Vec::new();
      let mut trunk = be(db, 32);
      let mut seen = 0_usize;
      while trunk != 0 && seen <= db.len() / page_size {
          let Some(t) = page(trunk) else { break };
          pages.push(t);
          let leaves = (be(t, 4) as usize).min((page_size - 8) / 4);
          for i in 0..leaves {
              if let Some(leaf) = page(be(t, 8 + 4 * i)) {
                  pages.push(leaf);
              }
          }
          trunk = be(t, 0);
          seen += 1;
      }
      pages
  }
  ```
- **S2.5** In `.github/workflows/ci.yml`, in the `unit` job, insert the EXACT lines right after the line `        run: cargo test -p meep-storage --features in-memory-key-store`. Change nothing else in the workflow.

  EXACT:
  ```
        - if: hashFiles('Cargo.toml') != ''
          run: cargo test -p meep-storage --features failpoints
  ```
- **S2.6** In `specs/002-foundation/tasks.md`, tick T031 and T032 (`- [ ]` becomes `- [x]`). Change no other text.
- No `unwrap`, `expect`, `panic!`, logging, printing or `format!` in `src/` (F4, F5). No change to `store.rs`, `lib.rs` or any product behavior.
- **Stop if:**
  - a self-test fails after S2 (report its output)
  - `the_scan_sees_deleted_content_on_free_pages_when_secure_delete_is_off` fails on Linux CI. That would mean the free-list reading is wrong there; report it instead of loosening the test.
  - `cargo build -p meep-storage` with no features builds a `crash_child` binary

## S3. Accept when

Run from the repository root. Put the raw output in the PR body, with build lines cut to `Compiling`, `Finished` and test results, and any local path replaced by `<repo>`.

- **S3.1** Self-tests, names paired with runs:
  ```
  for t in a_child_terminated_at_a_failpoint_exits_with_its_code_and_the_store_still_opens a_child_with_no_failpoint_completes_its_operation an_injected_io_error_is_reported_and_nothing_is_created a_store_refusal_in_the_child_has_its_own_exit_code a_second_process_holds_the_store_until_released; do grep -q "fn $t" crates/meep-storage/tests/crash/main.rs || { echo "missing $t"; exit 1; }; done \
  && for t in the_scan_finds_a_planted_sentinel_and_key the_scan_finds_nothing_that_was_never_planted the_scan_reads_the_write_ahead_log the_scan_sees_deleted_content_on_free_pages_when_secure_delete_is_off deleted_content_is_gone_everywhere_when_secure_delete_is_on; do grep -q "fn $t" crates/meep-storage/tests/scan_helper.rs || { echo "missing $t"; exit 1; }; done \
  && cargo test -p meep-storage --features failpoints --test crash 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 5 passed' \
  && cargo test -p meep-storage --features plaintext-test-store --test scan_helper 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 5 passed'
  ```
- **S3.2** Gates:
  ```
  cargo fmt --all --check \
  && cargo clippy -p meep-storage --all-targets -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features failpoints -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features plaintext-test-store -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features failpoints,plaintext-test-store -- -D warnings \
  && cargo test -p meep-storage \
  && bash .github/scripts/check-sec05.sh && bash .github/scripts/check-logging.sh \
  && grep -q 'required-features = \["failpoints"\]' crates/meep-storage/Cargo.toml \
  && grep -q 'run: cargo test -p meep-storage --features failpoints$' .github/workflows/ci.yml \
  && grep -qE '^- \[x\] T031 ' specs/002-foundation/tasks.md && grep -qE '^- \[x\] T032 ' specs/002-foundation/tasks.md
  ```
- **S3.3** The release tree has no `failpoints`: `[ "$(cargo tree --workspace --exclude meep-acceptance --edges normal,build -e features --prefix none 2>/dev/null | grep -c 'feature "failpoints"')" -eq 0 ]`

## S4. Finish

- **S4.1** Whole-PR check on the final tree:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = ".github/workflows/ci.yml crates/meep-storage/Cargo.toml crates/meep-storage/src/bin/crash_child.rs crates/meep-storage/tests/crash/main.rs crates/meep-storage/tests/scan_helper.rs crates/meep-storage/tests/support/mod.rs crates/meep-storage/tests/support/scan.rs docs/directives/Meep-Directive-ORC_2026-11-29_1553-CT.md specs/002-foundation/tasks.md " ] \
  && bash .github/scripts/guard.sh
  ```
- **S4.2** Open the PR as a draft, titled `Foundation: test harness and raw-byte scan helper (002:T031, T032; PLAN-18, PLAN-16)`. Its body lists every instruction ID with its Accept-when command and raw output, the Linux result of the crash and scan tests from the CI `unit` log (H1), and every Deviation.
- **S4.3** Wait for `all-green` on the latest run. Then **stop and report to the orchestrator** (stop point). Don't mark it ready.
- **S4.4** When the orchestrator says the PR is ready, wait for Codex and handle each thread under the standing rules. Then send the A6 report with the thread count. Don't merge.

## Out of scope (not this PR)

- Failpoints inside the store core: they come with the operations they guard (T034 on).
- The one-running-copy lock (PLAN-19). `HeldStore` is its two-process helper. Lock assertions belong to the lock task.
- Moving the existing helpers in `store_core.rs` and `engine_behavior.rs` onto `support/`. New targets use `support`; the old ones stay as they are, so this PR changes no passing test.
