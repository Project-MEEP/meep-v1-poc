# Meep-Directive-ORC_2026-11-30_2253-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-refusal-stderr` from `origin/main`. Wave 3c-2 of spec 002 (T145's standard-error part as tested functions, T161 new). |
| Expected head | `main` after the 3c-1 PR (#78, directive `Meep-Directive-ORC_2026-11-30_1508-CT` with its addendum `Meep-Directive-ORC_2026-11-30_2204-CT`) has merged as `bde8889`. Check F1 to F8 first; stop if any is false. |
| Not in this directive | `meep-web`'s `main` starting the store. It stays `fn main() {}` (D34-A): a first run through `main` today would create a store and drop its recovery key unseen, which FR-002 rules out. T161 wires it once the first-run page exists. |
| Standard | STD-02 |

**Owner confirmation:** the owner answered on 2026-11-30:
- **D30-A:** exit code 1 for every refused start.
- **D31-A:** owner text through the T115 Fluent loader (built in 3c-1).
- **D32-ok:** the store folder is `%LOCALAPPDATA%\Meep\store` on Windows and the platform's data folder plus `Meep/store` on macOS and Linux; no environment variable to override it (FR-004). The key store is `OsKeyStore`.
- **D33-A:** add a task to spec 002, Phase 3, for the first-run page that shows the recovery key once, marked [DEP-010]. The owner's answer named it T160, but T160 is already the LOG-01 canary task, so it is **T161**. Only the number differs.
- **D34-A:** build the store-folder lookup and the standard-error refusal now, as tested functions in `meep-web`. `main` calls `startup::start` only when the first-run page lands.

How the platform data folder is read, without a new crate:
- Windows reads `LOCALAPPDATA`, which is what `%LOCALAPPDATA%` means.
- macOS uses `HOME` plus `Library/Application Support`.
- Linux and other Unix systems use `XDG_DATA_HOME`, else `HOME` plus `.local/share` (the XDG base-directory rule).

These are the platform's own variables, not a Meep override, and none of them opens a store without a key (FR-004). A missing, empty or relative value gives no folder, so the store never lands under the working folder. No workspace dependency gives the data folder (no `dirs` or `directories` in `Cargo.lock`), and this directive adds none.

## Owner question (answered 2026-11-30 23:19 CT: D36-A)

- **D36. Should a refusal on standard error keep the direction isolation marks around values?** SEC-05 item 5 (Confirmed) keeps Fluent isolation on. Addendum 2204-CT kept it on and tests it. So a message that carries a value, such as `internal-error` with its code, reaches standard error with U+2068 just before the code and U+2069 just after it. Most terminals show nothing for them. Some older consoles show a box, and a copied code carries the two invisible characters. Of today's refusals, only `internal-error` carries a value.
  - A: keep them. Standard error shows exactly what the screens will show, and SEC-05 stays as it is. This directive builds A, and its test asserts the marks.
  - B: a plain render for standard error only, with no marks. This needs the owner to amend SEC-05 item 5, plus a second, tested render path.

  **Owner: A.** **Recommendation: A.** The only value on standard error today is a fixed `E-...` code, which contains no right-to-left text. Revisit only if a support report shows a problem.

## Standing rules

As in 1508-CT:
- Copy EXACT blocks byte for byte. Tests are committed before the code.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test-feature runs.
- Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on PATH) applies.
- Fluent isolation stays on (SEC-05 item 5). No `set_use_isolating` anywhere.
- Don't change `crates/meep-web/src/main.rs` (D34-A). Add no dependency.
- No trailers. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. 3c-1 is merged. `crates/meep-web/src/i18n.rs` exists, has `pub fn render(message: &OwnerMessage) -> Option<String>`, and contains no `set_use_isolating`. `crates/meep-web/tests/i18n.rs` has `fn rendered_text_is_exact_and_values_are_isolated`.
- F2. `crates/meep-web/src/lib.rs` is exactly these four lines:
  - `//! Meep's web layer (spec 002 foundation). No screens yet; specs 010 and 001 add them.`
  - `#![forbid(unsafe_code)]`
  - an empty line
  - `pub mod i18n;`
- F3. `crates/meep-web/src/main.rs` contains `fn main() {}`. `crates/meep-web/Cargo.toml` lists `meep-core` and `meep-storage` under `[dependencies]`.
- F4. None of these exist: `crates/meep-web/src/store_dir.rs`, `crates/meep-web/src/refusal.rs`, `crates/meep-web/tests/store_dir.rs`, `crates/meep-web/tests/refusal.rs`.
- F5. `crates/meep-storage/src/startup.rs` has `pub enum Refusal` with `AlreadyOpen`, `NeedsRecoveryKey`, `LostBothKeys`, `WrongKey` and `Failed(Error)`, and `pub fn message(&self) -> OwnerMessage` on it. `crates/meep-core/src/errors.rs`:
  - maps `Error::StoreTooNew` to `MessageId::StoreVersionTooNew`;
  - maps `Error::StoreExists` to `MessageId::InternalError` with its code;
  - has `Error::StoreExists => "E-STORE-EXISTS"`.
- F6. `crates/meep-web/locales/en/foundation.ftl` has each of these lines once:
  - `store-already-open = Meep may already be open. If it isn't, restart your computer and try again.`
  - `store-needs-recovery-key = Meep cannot find the key it keeps on this computer. Enter your recovery key to open your data.`
  - `store-lost-both-keys = Your data cannot be opened without a key, and there is no way around this. If you have an owner backup, you can restore it into a new store.`
  - `store-wrong-key = That key does not open this store. Check it and try again.`
  - `store-version-too-new = This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed.`
  - `internal-error = Something went wrong inside Meep. If this keeps happening, report this code: { $code }`
- F7. In `specs/002-foundation/tasks.md`:
  - the line starting `- [ ] T053 [US1] Run the acceptance feature` occurs once;
  - the line starting `  - **Note 2026-11-30 (orchestrator, reversible):** lock part done:` occurs once;
  - the line starting `- [ ] T160 LOG-01 item 9` occurs once;
  - no line starts `- [ ] T161 ` or `- [x] T161 `.
- F8. `git grep -nE '"dirs"|"directories"' Cargo.lock` prints nothing. The lookup must not need a new crate.

---

## S0. Record

- **S0.1** Create branch `feat/002-refusal-stderr` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_2253-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-30_2253-CT.md && bash .github/scripts/guard.sh`

## S1. Tests first (T145, FR-035, D30-A, D32)

- **S1.1** Create `crates/meep-web/tests/store_dir.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Where the store lives (spec 002; owner decision D32, FR-004). The platform's own data folder,
  //! then `Meep/store`. No Meep variable moves it.

  use meep_web::store_dir::{Platform, store_dir_for};
  use std::ffi::OsString;
  use std::path::PathBuf;

  /// An absolute folder on whichever computer runs the test.
  fn base(name: &str) -> PathBuf {
      std::env::temp_dir().join(name)
  }

  /// A variable lookup that knows only `vars`.
  fn only(vars: Vec<(&'static str, PathBuf)>) -> impl Fn(&str) -> Option<OsString> {
      move |name| {
          vars.iter()
              .find(|(n, _)| *n == name)
              .map(|(_, p)| p.clone().into_os_string())
      }
  }

  #[test]
  fn windows_uses_local_app_data() {
      let local = base("local");
      let found = store_dir_for(
          Platform::Windows,
          only(vec![("LOCALAPPDATA", local.clone())]),
      );
      assert_eq!(found, Some(local.join("Meep").join("store")));
  }

  #[test]
  fn macos_uses_application_support() {
      let home = base("home");
      let found = store_dir_for(Platform::MacOs, only(vec![("HOME", home.clone())]));
      assert_eq!(
          found,
          Some(
              home.join("Library")
                  .join("Application Support")
                  .join("Meep")
                  .join("store")
          )
      );
  }

  #[test]
  fn linux_uses_xdg_data_home_then_local_share() {
      let data = base("data");
      let home = base("home");
      let both = only(vec![
          ("XDG_DATA_HOME", data.clone()),
          ("HOME", home.clone()),
      ]);
      assert_eq!(
          store_dir_for(Platform::Other, both),
          Some(data.join("Meep").join("store"))
      );
      let home_only = only(vec![("HOME", home.clone())]);
      assert_eq!(
          store_dir_for(Platform::Other, home_only),
          Some(home.join(".local").join("share").join("Meep").join("store"))
      );
  }

  /// A missing, empty or relative folder gives no store folder rather than one under the working
  /// folder.
  #[test]
  fn no_usable_folder_gives_none() {
      let relative = PathBuf::from("relative");
      for platform in [Platform::Windows, Platform::MacOs, Platform::Other] {
          assert_eq!(store_dir_for(platform, only(vec![])), None);
          let bad = only(vec![
              ("LOCALAPPDATA", relative.clone()),
              ("HOME", relative.clone()),
              ("XDG_DATA_HOME", PathBuf::new()),
          ]);
          assert_eq!(store_dir_for(platform, bad), None, "{platform:?}");
      }
  }

  /// No variable of Meep's own changes the folder (D32, FR-004).
  #[test]
  fn no_meep_variable_is_read() {
      let local = base("local");
      let asked = std::cell::RefCell::new(Vec::new());
      let lookup = |name: &str| {
          asked.borrow_mut().push(name.to_string());
          (name == "LOCALAPPDATA").then(|| local.clone().into_os_string())
      };
      for platform in [Platform::Windows, Platform::MacOs, Platform::Other] {
          let _ = store_dir_for(platform, lookup);
      }
      let asked = asked.into_inner();
      assert!(!asked.is_empty());
      assert!(
          asked
              .iter()
              .all(|n| ["LOCALAPPDATA", "HOME", "XDG_DATA_HOME"].contains(&n.as_str())),
          "{asked:?}"
      );
  }
  ```
- **S1.2** Create `crates/meep-web/tests/refusal.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! A refused start is written to standard error as one line of owner text, and the program exits
  //! with code 1 (spec 002 T145; FR-035, owner decisions D30-A, D31-A).

  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use meep_core::errors::Error;
  use meep_storage::startup::Refusal;
  use meep_web::refusal::{REFUSED_EXIT, report_refusal};
  use std::io::{self, Write};
  use std::process::ExitCode;

  fn reported(refusal: &Refusal) -> (String, ExitCode) {
      let mut err = Vec::new();
      let code = report_refusal(refusal, &mut err);
      (String::from_utf8(err).unwrap(), code)
  }

  #[test]
  fn each_refusal_is_one_line_of_its_owner_text_and_exit_code_1() {
      let cases = [
          (
              Refusal::AlreadyOpen,
              "Meep may already be open. If it isn't, restart your computer and try again.\n",
          ),
          (
              Refusal::NeedsRecoveryKey,
              "Meep cannot find the key it keeps on this computer. Enter your recovery key to open your data.\n",
          ),
          (
              Refusal::LostBothKeys,
              "Your data cannot be opened without a key, and there is no way around this. If you have an owner backup, you can restore it into a new store.\n",
          ),
          (
              Refusal::WrongKey,
              "That key does not open this store. Check it and try again.\n",
          ),
          (
              Refusal::Failed(Error::StoreTooNew),
              "This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed.\n",
          ),
          // A value keeps its direction isolation marks (SEC-05 item 5).
          (
              Refusal::Failed(Error::StoreExists),
              "Something went wrong inside Meep. If this keeps happening, report this code: \u{2068}E-STORE-EXISTS\u{2069}\n",
          ),
      ];
      for (refusal, expected) in cases {
          let (text, code) = reported(&refusal);
          assert_eq!(text, expected);
          assert_eq!(text.matches('\n').count(), 1);
          assert_eq!(code, ExitCode::from(REFUSED_EXIT));
      }
      assert_eq!(REFUSED_EXIT, 1);
  }

  /// Standard error that cannot be written still gives exit code 1.
  #[test]
  fn an_unwritable_standard_error_still_exits_1() {
      struct Broken;
      impl Write for Broken {
          fn write(&mut self, _: &[u8]) -> io::Result<usize> {
              Err(io::Error::other("closed"))
          }
          fn flush(&mut self) -> io::Result<()> {
              Err(io::Error::other("closed"))
          }
      }
      assert_eq!(
          report_refusal(&Refusal::AlreadyOpen, &mut Broken),
          ExitCode::from(REFUSED_EXIT)
      );
  }
  ```
- **S1.3** Commit S1.1 and S1.2 as one commit citing 002:T145, FR-035, D30-A, D32 and this directive. No trailers.
- **S1.4** Two-sided, first side. On that commit, run `cargo test -p meep-web --test store_dir --test refusal` (hint H1). It must fail to compile with exactly two errors, both `error[E0432]: unresolved import`: one for `meep_web::store_dir`, one for `meep_web::refusal`. Report both lines.

## S2. The functions (D32, D30-A, D34-A)

- **S2.1** Create `crates/meep-web/src/store_dir.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! Where the store lives (spec 002; owner decision D32, FR-004): the platform's own data folder,
  //! then `Meep/store`. On Windows that is `%LOCALAPPDATA%\Meep\store`. No variable of Meep's own
  //! moves it.

  use std::ffi::OsString;
  use std::path::PathBuf;

  /// The platforms whose data folders differ.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum Platform {
      Windows,
      MacOs,
      /// Linux and the other Unix systems: the XDG base-directory rule.
      Other,
  }

  impl Platform {
      /// The platform this program was built for.
      pub fn current() -> Platform {
          if cfg!(windows) {
              Platform::Windows
          } else if cfg!(target_os = "macos") {
              Platform::MacOs
          } else {
              Platform::Other
          }
      }
  }

  /// The store folder on this computer, or `None` when the platform's data folder is not known.
  pub fn store_dir() -> Option<PathBuf> {
      store_dir_for(Platform::current(), |name| std::env::var_os(name))
  }

  /// The store folder for `platform`, reading the platform's own folder variables through `var`.
  /// A missing, empty or relative value counts as not known, so the store never lands under the
  /// working folder.
  pub fn store_dir_for(
      platform: Platform,
      var: impl Fn(&str) -> Option<OsString>,
  ) -> Option<PathBuf> {
      let folder = |name: &str| var(name).map(PathBuf::from).filter(|p| p.is_absolute());
      let data = match platform {
          Platform::Windows => folder("LOCALAPPDATA")?,
          Platform::MacOs => folder("HOME")?.join("Library").join("Application Support"),
          Platform::Other => match folder("XDG_DATA_HOME") {
              Some(data) => data,
              None => folder("HOME")?.join(".local").join("share"),
          },
      };
      Some(data.join("Meep").join("store"))
  }
  ```
- **S2.2** Create `crates/meep-web/src/refusal.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! A refused start, written to standard error (spec 002 T145; FR-035, owner decisions D30-A,
  //! D31-A). The owner text keeps its direction isolation marks around values (SEC-05 item 5).

  use crate::i18n::render;
  use meep_storage::startup::Refusal;
  use std::io::Write;
  use std::process::ExitCode;

  /// The exit code for every refused start (D30-A).
  pub const REFUSED_EXIT: u8 = 1;

  /// Write the refusal's owner text as one line to `err`, and give the exit code for it.
  pub fn report_refusal(refusal: &Refusal, err: &mut dyn Write) -> ExitCode {
      let message = refusal.message();
      // Every message ID has catalog text (tests/i18n.rs); the ID itself is the last resort.
      let text = render(&message).unwrap_or_else(|| message.id.as_str().to_string());
      // If standard error cannot be written, the exit code still reports the refusal.
      let _ = err
          .write_all(text.as_bytes())
          .and_then(|()| err.write_all(b"\n"))
          .and_then(|()| err.flush());
      ExitCode::from(REFUSED_EXIT)
  }
  ```
- **S2.3** Replace the whole of `crates/meep-web/src/lib.rs` with exactly the EXACT text. Leave `src/main.rs` unchanged.

  EXACT:
  ```
  //! Meep's web layer (spec 002 foundation). No screens yet; specs 010 and 001 add them.
  #![forbid(unsafe_code)]

  pub mod i18n;
  pub mod refusal;
  pub mod store_dir;
  ```
- **S2.4** Two-sided, second side: `cargo test -p meep-web --test store_dir --test refusal` passes, with `5 passed` for `store_dir` and `2 passed` for `refusal`.
- Commit S2.1 to S2.3 as one commit citing 002:T145, FR-035, FR-004, D30-A, D31-A, D32, D34-A and this directive. No trailers.
- **S2.5** Mutant check, after that commit and not committed. In `crates/meep-web/src/store_dir.rs`, change `.map(PathBuf::from).filter(|p| p.is_absolute());` to `.map(PathBuf::from);`.
  - Run `cargo test -p meep-web --test store_dir`. `no_usable_folder_gives_none` must fail, with `left: Some(` showing a relative path that ends in `Meep` and `store`.
  - Then run `git checkout -- crates/meep-web/src/store_dir.rs` and check that `git status --short` prints nothing.
  - Report the failure line.

## S3. Tasks (D33-A, T145)

- **S3.1** In `specs/002-foundation/tasks.md`, insert the EXACT line directly after the line starting `- [ ] T053 [US1] Run the acceptance feature`.

  EXACT:
  ```
  - [ ] T161 [US1] Show `store-created-recovery-key` with the printed recovery key and its key ID in a separate element, once, on the shell's first-run page; only then does `meep-web`'s `main` start the store in `store_dir::store_dir()` with `OsKeyStore`, writing a refusal through `refusal::report_refusal` and exiting with its code (FR-002, FR-035, PLAN-29, D28-C, D33-A, D34-A) **[DEP-010]**
  ```
- **S3.2** In the same file, insert the EXACT line directly after the line starting `  - **Note 2026-11-30 (orchestrator, reversible):** lock part done:`. Leave T145 unticked: no process exits on a refusal until T161 has `main` call these functions.

  EXACT:
  ```
    - **Note 2026-11-30 (orchestrator, reversible):** standard-error part built as tested functions (owner decisions D30-A, D31-A, D34-A): `crates/meep-web/tests/refusal.rs` shows each refusal written as one line of its owner text with exit code 1, and `crates/meep-web/tests/store_dir.rs` shows the D32 store folder. T145 stays open until T161 has `main` call them, because until then no process exits on a refusal.
  ```
- Commit S3 as one commit citing 002:T145, T161, D33-A, D34-A and this directive. No trailers.

## S4. Accept when (the final tree)

```
test -f crates/meep-web/src/store_dir.rs && test -f crates/meep-web/src/refusal.rs \
&& grep -q '^fn main() {}$' crates/meep-web/src/main.rs \
&& ! grep -rn 'set_use_isolating' crates/meep-web/src \
&& [ "$(grep -c '^- \[ \] T161 ' specs/002-foundation/tasks.md)" = 1 ] \
&& [ "$(grep -c '^- \[ \] T145 ' specs/002-foundation/tasks.md)" = 1 ] \
&& git diff --quiet origin/main -- Cargo.lock crates/meep-web/Cargo.toml \
&& cargo fmt --all --check \
&& cargo clippy --workspace --all-targets -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

The orchestrator's dry run on 3c-1's head `13a11c4`:
- S1.4 gave the two `E0432` lines.
- S2.4 gave 5 and 2 passed.
- On Windows, S2.5 failed at `no_usable_folder_gives_none` with `left: Some("relative\\Meep\\store")`.
- S4: `cargo test --workspace` gave 192 passed, 0 failed (185 before, plus 7). fmt, clippy, every `check-*.sh` and `guard.sh` were clean.

`cargo clippy` also prints the existing `unused dependency` manifest warnings for `meep-backup` and `meep-web`. They are not errors, and this directive leaves them alone. Locally, jq is missing, so `check-forbid-unsafe.sh` and `check-release-features.sh` may prove nothing. Report that and rely on CI.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the S1.4 error lines, the S2.4 pass lines, the S2.5 mutant failure line and the S4 output;
   - the owner decisions D30-A, D31-A, D32-ok, D33-A (as T161) and D34-A;
   - that `main` is unchanged on purpose (D34-A, FR-002) and T145 stays open until T161;
   - that the owner answered D36-A (isolation marks stay on standard error) and this PR builds it.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
