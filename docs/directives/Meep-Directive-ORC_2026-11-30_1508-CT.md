# Meep-Directive-ORC_2026-11-30_1508-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-messages-loader` from `origin/main`. Wave 3c-1 of spec 002: T052 (storage part), T115, T146 and PLAN-08. |
| Expected head | `main` after the 3c S1 PR (directive `Meep-Directive-ORC_2026-11-30_1346-CT`, the start-up lock test) has merged. Check F1 to F8 first; stop if any is false. |
| Not in this directive | 3c-2: `meep-web`'s `main` starting the store (D32), the refusal on standard error with exit code 1 (D30-A), and the T145 tick. It follows owner decisions D33-A and D34-A below. |
| Standard | STD-02 |

**Owner confirmation:** the owner answered on 2026-11-30:
- **D29:** the five message texts, exactly as below.
- **D31-A:** PLAN-08 (`fluent-templates`) is Confirmed; build the T115 loader first.
- **D28-C:** T052's storage part is done; the one-time display element moves to the shell's first-run page.
- **D27-A** (earlier the same day): a keychain that cannot be reached counts as a missing key. S2.4's reorder follows from it.

## Owner questions (answered 2026-11-30 17:44 CT: D33-A, D34-A; they do not change this directive)

- **D33. Which task builds the first-run page that shows the recovery key once.** D28-C moves the display there, but no task in specs 001, 002 or 010 builds that page.
  - A: add T160 to spec 002's tasks.md, Phase 3: "Show `store-created-recovery-key` with the printed key and its key ID in a separate element, once, on the shell's first-run page (FR-002, PLAN-29, D28-C) **[DEP-010]**".
  - B: leave it for spec 010's task list when that is written. The note under T052 already says where the display went.

  **Recommendation: A**, so the work is tracked now and spec 010's tasks pick it up by name.
  **Owner: A.**
- **D34. Whether `meep-web`'s `main` starts the store before the first-run page exists.** Today a first run through `main` would create a store and drop its recovery key unseen, which FR-002 rules out.
  - A: build the D32 store-folder lookup and the refusal-to-standard-error path (D30-A) now, as tested functions in `meep-web`. `main` calls `startup::start` only when the first-run page lands (D33).
  - B: wire `main` now, but refuse a first run with a new message (needs owner wording).
  - C: wire `main` now and create the store. Rejected: it loses the recovery key.

  **Recommendation: A.**
  **Owner: A.**

## Standing rules

As in 0244-CT and 1346-CT:
- Copy every EXACT block byte for byte. If one is wrong, stop and report; don't edit it.
- Tests are committed before the code.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test-feature runs. Use a short `CARGO_TARGET_DIR`. Hint H1: put Strawberry Perl first on PATH, or the vendored OpenSSL build fails.
- PL-31: no formatting macro in `crates/meep-storage/src` outside the D11 marker. PL-32: secrets in fixed-size buffers. PL-34: random keys in `src/` unit tests.
- No trailers. No local paths or account names in commits or PR text.

Also for this directive:
- Only `cargo` changes `Cargo.lock` (S2.7). Don't edit it by hand, and don't run `cargo update`.
- Don't change `deny.toml`. If the CI `deps` job reports anything about the new crates (an advisory, a license, a ban), stop and report the finding. The owner decides it.

## Stop-if facts (check before S1)

- F1. 3c S1 is merged: `crates/meep-storage/tests/startup_lock.rs` exists, and the line under the T145 line in `specs/002-foundation/tasks.md` starts `  - **Note 2026-11-30 (orchestrator, reversible):** lock part done:`.
- F2. In `crates/meep-storage/src/startup.rs`:
  - `pub enum Started` has `Created { open: OpenStore, recovery_key: RecoveryKey }`, `Opened(OpenStore)` and `Recovered { open: OpenStore, keychain_key_stored: bool }`;
  - there is no `impl Started`;
  - `use meep_core::messages::{MessageId, OwnerMessage};` is present;
  - the line `/// Why the store was not opened. No refusal carries anything from the store (FR-003).` occurs once;
  - the S2.4 "before" text occurs once, exactly.
- F3. `crates/meep-core/src/messages.rs`: the line `    InternalError => "internal-error",` occurs once and is the last entry in `messages! { ... }`. `crates/meep-core/tests/messages.rs` has the line `    assert_eq!(MessageId::ALL.len(), 31);` once.
- F4. `crates/meep-web/locales/en/foundation.ftl` ends with the `internal-error = ` line and a newline.
- F5. In `crates/meep-web`:
  - there is no `src/lib.rs`, no `src/i18n.rs` and no `tests/` folder;
  - `src/main.rs` is the three-line `fn main() {}` crate;
  - the last line of `Cargo.toml` is `cookie = "0.18.2"`.

  In `Cargo.lock`, `grep -c 'name = "fluent-templates"' Cargo.lock` prints `0`, and `walkdir` 2.5.1 and `log` are already present.
- F6. `Keys` in `crates/meep-storage/tests/support/startup_kit.rs` has the `refuse_get` and `refuse_set` cells (1344-CT).
- F7. Each of these occurs exactly once:
  - in `docs/decisions/PLAN-08.md`, the line `- **Status:** Proposed (planning choice; the owner promotes it to Confirmed)`;
  - in `docs/decisions/README.md`, the line `| [PLAN-08](PLAN-08.md) | Interface text | Proposed | 2026-11-19 |`;
  - on line 11 of `specs/002-foundation/plan.md`, the text `(PLAN-26 refines PLAN-08, which names the Fluent crate and is still Proposed)`;
  - in `specs/002-foundation/contracts/owner-messages.md`, the row starting ``| `internal-error` |`` and the text `The last five were added on the owner's instruction (2026-11-21)`.
- F8. In `specs/002-foundation/tasks.md`, the lines starting `- [ ] T052 [US1] Wire the first-run, recovery`, `- [ ] T115 [US6] Implement the Fluent loader` and `- [ ] T146 [P] Add to ` each occur once.

---

## S0. Record

- **S0.1** Create branch `feat/002-messages-loader` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_1508-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-30_1508-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T052, T115, T146; D27-A, D29)

- **S1.1** In `crates/meep-core/tests/messages.rs`, replace the line `    assert_eq!(MessageId::ALL.len(), 31);` with the EXACT line:

  EXACT:
  ```
      assert_eq!(MessageId::ALL.len(), 36);
  ```

  Then append the EXACT text at the end of the file, after one blank line:

  EXACT:
  ```
  /// Owner-approved wording (D29, 2026-11-30; T146). Exact; do not reword.
  #[test]
  fn the_owner_approved_recovery_and_delete_texts_are_exact() {
      let c = catalog();
      assert_eq!(
          c["store-recovered-new-key"],
          "Your data is open. Meep has stored a new key on this computer, so next time it opens without your recovery key."
      );
      assert_eq!(
          c["store-recovered-key-not-stored"],
          "Your data is open, but Meep could not store a new key on this computer. You will be asked for your recovery key next time."
      );
      assert_eq!(
          c["recovery-key-group-mistyped"],
          "Group { $group } of your recovery key has a typing mistake. Check that group and try again."
      );
      assert_eq!(c["recovery-key-id"], "Recovery key ID: { $key_id }");
      assert_eq!(
          c["record-delete-backups-note"],
          "Backups you made before this deletion still contain this item until you delete those backups."
      );
  }
  ```
- **S1.2** Create `crates/meep-storage/tests/started_messages.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! How the store was opened maps to its owner message (spec 002 T052; FR-002, FR-004, PLAN-26,
  //! owner decisions D27-A and D29).
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use meep_core::messages::{MessageId, OwnerMessage};
  use meep_storage::recovery::RecoveryKey;
  use meep_storage::startup::{Recovery, Started};
  use support::startup_kit::*;

  fn message(id: MessageId) -> Option<OwnerMessage> {
      Some(OwnerMessage {
          id,
          args: Vec::new(),
      })
  }

  /// FR-002: a first run is told its recovery key is shown once.
  #[test]
  fn a_first_run_has_the_recovery_key_message() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
      assert!(matches!(started, Started::Created { .. }));
      assert_eq!(
          started.message(),
          message(MessageId::StoreCreatedRecoveryKey)
      );
  }

  /// FR-003: a normal open says nothing.
  #[test]
  fn a_normal_open_has_no_message() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      made_store(dir.path(), &keys);
      let started = start(dir.path(), &keys, Recovery::NotGiven).unwrap();
      assert!(matches!(started, Started::Opened(_)));
      assert_eq!(started.message(), None);
  }

  /// FR-004, D29: the recovery key opened the store and a fresh key was stored on this computer.
  #[test]
  fn a_recovery_that_stored_a_fresh_key_says_so() {
      let dir = tempfile::tempdir().unwrap();
      made_store(dir.path(), &Keys::new());
      // A key store that holds nothing for this store: the key on this computer is missing.
      let keys = Keys::new();
      let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
      let started = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap();
      assert!(matches!(
          started,
          Started::Recovered {
              keychain_key_stored: true,
              ..
          }
      ));
      assert_eq!(started.message(), message(MessageId::StoreRecoveredNewKey));
  }

  /// FR-004, D27-A, D29: the recovery key opened the store but no fresh key could be stored.
  #[test]
  fn a_recovery_that_could_not_store_a_fresh_key_says_so() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      made_store(dir.path(), &keys);
      keys.refuse_get.set(true);
      keys.refuse_set.set(true);
      let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
      let started = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap();
      assert!(matches!(
          started,
          Started::Recovered {
              keychain_key_stored: false,
              ..
          }
      ));
      assert_eq!(
          started.message(),
          message(MessageId::StoreRecoveredKeyNotStored)
      );
  }
  ```
- **S1.3** Create `crates/meep-storage/tests/recovery_keeps_slot.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! A recovery open that cannot store a fresh key leaves the keychain slot as it was (spec 002 T052;
  //! FR-004, owner decision D27-A). The slot is rewrapped only after the fresh key is stored, so a
  //! keychain that comes back still opens the store with no typing.
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use meep_storage::recovery::RecoveryKey;
  use meep_storage::slots::SLOTS_FILE;
  use meep_storage::startup::{Recovery, Started};
  use support::startup_kit::*;

  #[test]
  fn a_recovery_that_cannot_store_a_fresh_key_changes_no_slot() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      made_store(dir.path(), &keys);
      let slots_before = std::fs::read(dir.path().join(SLOTS_FILE)).unwrap();
      keys.refuse_get.set(true);
      keys.refuse_set.set(true);

      let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
      let Started::Recovered {
          open,
          keychain_key_stored,
      } = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap()
      else {
          panic!("the recovery key opens the store");
      };
      assert!(!keychain_key_stored);
      drop(open);
      assert!(
          std::fs::read(dir.path().join(SLOTS_FILE)).unwrap() == slots_before,
          "store.keys changed"
      );

      // The keychain comes back with the key it always held: the store opens with no typing.
      keys.refuse_get.set(false);
      keys.refuse_set.set(false);
      assert!(matches!(
          start(dir.path(), &keys, Recovery::NotGiven).unwrap(),
          Started::Opened(_)
      ));
  }
  ```
- **S1.4** Create `crates/meep-web/tests/i18n.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The Fluent loader gives the catalog text for every foundation message (spec 002 T115; R10,
  //! PLAN-08, PLAN-26).

  // ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use meep_core::messages::{MessageId, OwnerMessage};
  use meep_web::i18n::render;
  use std::collections::BTreeMap;

  const CATALOG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/locales/en/foundation.ftl");

  /// A value for every named value a foundation message uses.
  const VALUES: [(&str, &str); 7] = [
      ("seq", "42"),
      ("time", "2026-11-30 09:15"),
      ("problems", "the file is cut short"),
      ("unreadable", "2 records"),
      ("code", "E-KIND-EXISTS"),
      ("group", "7"),
      ("key_id", "1234 5678"),
  ];

  /// The catalog's `id = text` lines (every foundation message is a single line).
  fn catalog() -> BTreeMap<String, String> {
      std::fs::read_to_string(CATALOG)
          .expect("catalog file")
          .lines()
          .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
          .map(|l| {
              let (id, text) = l.split_once(" = ").expect("`id = text` line");
              (id.to_string(), text.to_string())
          })
          .collect()
  }

  fn with_values(id: MessageId) -> OwnerMessage {
      OwnerMessage {
          id,
          args: VALUES.iter().map(|(n, v)| (*n, (*v).to_string())).collect(),
      }
  }

  /// Every message renders as its catalog text, with each named value put in its place.
  #[test]
  fn every_foundation_message_renders_as_its_catalog_text() {
      let c = catalog();
      for id in MessageId::ALL {
          let mut expected = c[id.as_str()].clone();
          for (name, value) in VALUES {
              expected = expected.replace(&["{ $", name, " }"].concat(), value);
          }
          assert_eq!(render(&with_values(*id)), Some(expected), "{}", id.as_str());
      }
  }

  /// The owner-specified text is rendered exactly, with no direction marks around values.
  #[test]
  fn rendered_text_is_exact_and_has_no_direction_marks() {
      let none = |id| OwnerMessage {
          id,
          args: Vec::new(),
      };
      assert_eq!(
          render(&none(MessageId::StoreAlreadyOpen)).unwrap(),
          "Meep may already be open. If it isn't, restart your computer and try again."
      );
      let code = OwnerMessage {
          id: MessageId::InternalError,
          args: vec![("code", "E-STORE-TOO-NEW".to_string())],
      };
      let text = render(&code).unwrap();
      assert_eq!(
          text,
          "Something went wrong inside Meep. If this keeps happening, report this code: E-STORE-TOO-NEW"
      );
      for id in MessageId::ALL {
          let text = render(&with_values(*id)).unwrap();
          assert!(
              !text.contains(['\u{2068}', '\u{2069}']),
              "{} has direction marks",
              id.as_str()
          );
      }
  }
  ```
- **S1.5** Two-sided check. Commit S1.1 to S1.4 as one commit citing 002:T052, T115, T146, D29 and this directive. On that commit, before S2, run each of these and report the line quoted:
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store --test recovery_keeps_slot` fails at `recovery_keeps_slot.rs:33:5` with `store.keys changed`.
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store --test started_messages` does not compile: `error[E0599]: no method named `message` found for enum `Started``.
  - `cargo test -p meep-core --test messages` shows `2 failed`: `message_ids_are_lowercase_hyphenated_and_unique` (line 50) and `the_owner_approved_recovery_and_delete_texts_are_exact`.
  - `cargo test -p meep-web --test i18n` does not compile: `error[E0433]` for `meep_web`.

## S2. Code

- **S2.1** In `crates/meep-core/src/messages.rs`, insert the EXACT lines right after the line `    InternalError => "internal-error",` (F3).

  EXACT:
  ```
      StoreRecoveredNewKey => "store-recovered-new-key",
      StoreRecoveredKeyNotStored => "store-recovered-key-not-stored",
      RecoveryKeyGroupMistyped => "recovery-key-group-mistyped",
      RecoveryKeyId => "recovery-key-id",
      RecordDeleteBackupsNote => "record-delete-backups-note",
  ```
- **S2.2** At the end of `crates/meep-web/locales/en/foundation.ftl`, after the `internal-error = ` line, append the EXACT lines (F4). The file ends with a newline.

  EXACT:
  ```
  store-recovered-new-key = Your data is open. Meep has stored a new key on this computer, so next time it opens without your recovery key.
  store-recovered-key-not-stored = Your data is open, but Meep could not store a new key on this computer. You will be asked for your recovery key next time.
  recovery-key-group-mistyped = Group { $group } of your recovery key has a typing mistake. Check that group and try again.
  recovery-key-id = Recovery key ID: { $key_id }
  record-delete-backups-note = Backups you made before this deletion still contain this item until you delete those backups.
  ```
- **S2.3** In `specs/002-foundation/contracts/owner-messages.md`, make three edits:
  1. Right after the row starting ``| `internal-error` |``, insert the EXACT rows:

  EXACT:
  ```
  | `store-recovered-new-key` | The recovery key opened the store and a fresh key was stored on this computer (FR-004, CHK004) | "Your data is open. Meep has stored a new key on this computer, so next time it opens without your recovery key." |
  | `store-recovered-key-not-stored` | The recovery key opened the store, but no fresh key could be stored on this computer (FR-004, D27-A) | "Your data is open, but Meep could not store a new key on this computer. You will be asked for your recovery key next time." |
  | `recovery-key-group-mistyped` | A group of a typed recovery key fails its check digit (FR-056, PLAN-29) | "Group {group} of your recovery key has a typing mistake. Check that group and try again." |
  | `recovery-key-id` | Shown at every recovery prompt (FR-056, PLAN-29) | "Recovery key ID: {key_id}" |
  | `record-delete-backups-note` | The delete confirmation (FR-010, CHK009) | "Backups you made before this deletion still contain this item until you delete those backups." |
  ```
  2. In the paragraph below the table, replace `The last five were added on the owner's instruction (2026-11-21)` with the EXACT text. Change nothing else in that paragraph.

  EXACT:
  ```
  The five rows from `record-changed` to `internal-error` were added on the owner's instruction (2026-11-21)
  ```
  3. Right after that paragraph, insert one blank line and then the EXACT paragraph:

  EXACT:
  ```
  The last five rows were added on the owner's instruction (2026-11-30, D29, T146), with the wording approved by the owner and exact (tests assert it). Where each is shown: `store-recovered-new-key` and `store-recovered-key-not-stored` with a recovery open (`Started::message`); `recovery-key-group-mistyped` and `recovery-key-id` at the recovery prompt (T151, T152); `record-delete-backups-note` in the delete confirmation (spec 001).
  ```
- **S2.4** In `crates/meep-storage/src/startup.rs`, make two edits:
  1. In `fn open`, replace the "before" text (F2) with the EXACT text. The key is now stored before the slot is rewrapped, so a keychain that refuses the key changes no slot (D27-A, S1.3).

     Before:

  ```
      // FR-004: a fresh key on this computer, so the next start needs no typing. The store is
      // already open; if this fails the owner keeps working and is asked again next time.
      let fresh = KeychainKey::from_bytes(rand::random());
      let keychain_key_stored = slots::replace(
          dir,
          &data_key,
          Method::Keychain,
          fresh.expose(),
          None,
          clock,
      )
      .and_then(|()| key_store.set(&store_id, &fresh))
      .is_ok();
  ```

  EXACT:
  ```
      // FR-004: a fresh key on this computer, so the next start needs no typing. The store is
      // already open; if this fails the owner keeps working and is asked again next time. The key
      // is stored first and the slot rewrapped only after that, so a keychain that cannot take the
      // key leaves the slot as it was, and the key it already holds still opens the store (D27-A).
      let fresh = KeychainKey::from_bytes(rand::random());
      let keychain_key_stored = key_store
          .set(&store_id, &fresh)
          .and_then(|()| {
              slots::replace(
                  dir,
                  &data_key,
                  Method::Keychain,
                  fresh.expose(),
                  None,
                  clock,
              )
          })
          .is_ok();
  ```
  2. Right before the line `/// Why the store was not opened. No refusal carries anything from the store (FR-003).`, insert the EXACT text. It ends with one blank line.

  EXACT:
  ```
  impl Started {
      /// The owner message for how the store was opened, if any (PLAN-26). `Created`'s message goes
      /// with the one-time display of the recovery key, which the shell's first-run page shows
      /// (owner decision D28-C).
      pub fn message(&self) -> Option<OwnerMessage> {
          let id = match self {
              Started::Created { .. } => MessageId::StoreCreatedRecoveryKey,
              Started::Opened(_) => return None,
              Started::Recovered {
                  keychain_key_stored: true,
                  ..
              } => MessageId::StoreRecoveredNewKey,
              Started::Recovered {
                  keychain_key_stored: false,
                  ..
              } => MessageId::StoreRecoveredKeyNotStored,
          };
          Some(OwnerMessage {
              id,
              args: Vec::new(),
          })
      }
  }

  ```
- **S2.5** In `crates/meep-web/Cargo.toml`, insert the EXACT line right after the line `cookie = "0.18.2"` (F5). PLAN-08 names 0.15.1. The default features are off because the default `ignore` feature pulls in a larger tree; the macro needs `walkdir` or `ignore` to find the catalogs.

  EXACT:
  ```
  fluent-templates = { version = "=0.15.1", default-features = false, features = ["macros", "walkdir"] }
  ```
- **S2.6** Create `crates/meep-web/src/lib.rs` and `crates/meep-web/src/i18n.rs`, each with exactly its EXACT text. Leave `src/main.rs` unchanged.

  `crates/meep-web/src/lib.rs`:

  EXACT:
  ```
  //! Meep's web layer (spec 002 foundation). No screens yet; specs 010 and 001 add them.
  #![forbid(unsafe_code)]

  pub mod i18n;
  ```

  `crates/meep-web/src/i18n.rs`:

  EXACT:
  ```
  //! The Fluent loader for owner-facing text (spec 002 T115; R10, PLAN-08, PLAN-26). The catalogs in
  //! `locales/` are built into the program; later specs add their own `.ftl` files beside
  //! `foundation.ftl`, and this loader reads them too.

  use fluent_templates::fluent_bundle::FluentValue;
  use fluent_templates::{LanguageIdentifier, Loader, static_loader};
  use meep_core::messages::OwnerMessage;
  use std::borrow::Cow;
  use std::collections::HashMap;

  static_loader! {
      static LOCALES = {
          locales: "./locales",
          fallback_language: "en",
          // The text is also written to standard error, so values are not wrapped in Unicode
          // direction marks. v1.0 is English only (PLAN-08).
          customise: |bundle| bundle.set_use_isolating(false),
      };
  }

  /// The owner-facing text of `message` in English, or `None` when no catalog has its ID.
  pub fn render(message: &OwnerMessage) -> Option<String> {
      let english: LanguageIdentifier = "en".parse().ok()?;
      let args: HashMap<Cow<'static, str>, FluentValue> = message
          .args
          .iter()
          .map(|(name, value)| (Cow::Borrowed(*name), FluentValue::from(value.clone())))
          .collect();
      LOCALES.try_lookup_with_args(&english, message.id.as_str(), &args)
  }
  ```
- **S2.7** Run `cargo build -p meep-web` (hint H1), which updates `Cargo.lock`.
  - **Accept when:** `git diff Cargo.lock | grep -c '^-[^-]'` prints `0` (nothing removed or changed), and `git diff Cargo.lock | grep '^+name = ' | sort` prints exactly these 15 lines:

    ```
    +name = "fluent-bundle"
    +name = "fluent-langneg"
    +name = "fluent-syntax"
    +name = "fluent-template-macros"
    +name = "fluent-templates"
    +name = "intl-memoizer"
    +name = "intl_pluralrules"
    +name = "proc-macro-hack"
    +name = "rustc-hash"
    +name = "self_cell"
    +name = "type-map"
    +name = "unic-langid"
    +name = "unic-langid-impl"
    +name = "unic-langid-macros"
    +name = "unic-langid-macros-impl"
    ```

    The orchestrator read their licenses: all MIT or Apache-2.0, except `self_cell`, which is Apache-2.0 OR GPL-2.0-only, so Apache-2.0 applies. All are within PLAN-30. `cargo-deny` is not installed locally, so the CI `deps` job is the evidence.
- Commit S2 as one commit citing 002:T052, T115, T146, PLAN-08, D27-A, D29, D31-A and this directive. No trailers.

## S3. Records

- **S3.1** In `docs/decisions/PLAN-08.md`, replace the line `- **Status:** Proposed (planning choice; the owner promotes it to Confirmed)` with the EXACT line:

  EXACT:
  ```
  - **Status:** Confirmed (owner, 2026-11-30, owner decision D31-A)
  ```

  Then insert the EXACT line right after the line `- **Owner:** Owner (proposed in the plan for spec 001, names)`:

  EXACT:
  ```
  - **Update 2026-11-30 (owner, D31-A):** confirmed as proposed. `fluent-templates` 0.15.1 is in `meep-web` with its default features off and only `macros` and `walkdir` on: the macro needs one of `ignore` or `walkdir` to find the catalogs, and `walkdir` is the smaller tree. The loader is `crates/meep-web/src/i18n.rs` (spec 002 T115). Values are not wrapped in Unicode direction marks: v1.0 is English only, and the same text is meant for standard error as well as pages (T145).
  ```
- **S3.2** In `docs/decisions/README.md`, replace the line `| [PLAN-08](PLAN-08.md) | Interface text | Proposed | 2026-11-19 |` with the EXACT line:

  EXACT:
  ```
  | [PLAN-08](PLAN-08.md) | Interface text | Confirmed | 2026-11-19 |
  ```
- **S3.3** On line 11 of `specs/002-foundation/plan.md`, replace `(PLAN-26 refines PLAN-08, which names the Fluent crate and is still Proposed)` with the EXACT text. Change nothing else on the line.

  EXACT:
  ```
  (PLAN-26 refines PLAN-08, which names the Fluent crate; the owner confirmed PLAN-08 on 2026-11-30, owner decision D31-A)
  ```
- **S3.4** In `specs/002-foundation/tasks.md` (F8):
  1. Tick T052: change `- [ ] T052 ` to `- [x] T052 `, and insert the EXACT line right under the T052 line.

  EXACT:
  ```
    - **Note 2026-11-30 (orchestrator, reversible):** done for storage (owner decision D28-C). `Started::message` maps a first run to `store-created-recovery-key`, a recovery open to `store-recovered-new-key` or `store-recovered-key-not-stored`, and a normal open to no message (`crates/meep-storage/tests/started_messages.rs`); T051 mapped the refusals. A recovery open now stores the fresh key before it rewraps the keychain slot, so a keychain that cannot take the key leaves the slot as it was (`tests/recovery_keeps_slot.rs`, D27-A). The one-time display element for the recovery key moves to the shell's first-run page (D28-C); no task builds that page yet (owner question D33).
  ```
  2. Tick T115: change `- [ ] T115 ` to `- [x] T115 `, and insert the EXACT line right under the T115 line.

  EXACT:
  ```
    - **Note 2026-11-30 (orchestrator, reversible):** `crates/meep-web/src/i18n.rs` builds every catalog under `crates/meep-web/locales/` into the program through `fluent-templates` 0.15.1 (PLAN-08, confirmed by the owner on 2026-11-30, D31-A), and `render` gives the English text of an `OwnerMessage`. `crates/meep-web/tests/i18n.rs` shows every foundation message, `request-refused` and the store messages among them, rendering as its catalog text. `meep-web` has a library target (`src/lib.rs`) so its tests, and later its `main`, reach the loader.
  ```
  3. Tick T146: change `- [ ] T146 ` to `- [x] T146 `, and insert the EXACT line right under the T146 line.

  EXACT:
  ```
    - **Note 2026-11-30 (orchestrator, reversible):** wording approved by the owner (D29, 2026-11-30): `record-delete-backups-note`, `store-recovered-new-key`, `recovery-key-group-mistyped` and `recovery-key-id`, plus `store-recovered-key-not-stored` for a recovery open that could not store a fresh key (D27-A). `crates/meep-core/tests/messages.rs` asserts the five texts exactly. They are shown by T052 (`Started::message`), T151 and T152 (the recovery prompt) and spec 001 (the delete confirmation).
  ```

  Leave T145 unticked: its standard-error part is 3c-2.
- Commit S3 as one commit citing 002:T052, T115, T146, PLAN-08 and this directive. No trailers.

## S4. Accept when (the final tree)

```
cargo fmt --all --check \
&& cargo clippy --workspace --all-targets -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo clippy -p meep-storage --all-targets --features in-memory-key-store -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store \
&& cargo test -p meep-web -p meep-core \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

`jq` is missing locally, so `check-forbid-unsafe.sh` and `check-release-features.sh` prove nothing there; say so, and rely on their CI jobs. `forbid-unsafe` matters here: `src/lib.rs` is a new crate root.

**Known limits:**
- `recovery-key-group-mistyped` and `recovery-key-id` are not yet shown anywhere; that is T151 and T152 (3d).
- `record-delete-backups-note` is shown by spec 001's delete confirmation.
- The loader test reads the catalog line by line, as `crates/meep-core/tests/messages.rs` does; every foundation message is one line.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the S1.5 failure lines and the S4 output;
   - the owner decisions D27-A, D28-C, D29 and D31-A;
   - the 15 new crates and their licenses;
   - that D33-A and D34-A are answered and 3c-2 is not built.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `deps` fails on a new crate, stop and report the finding. Don't change `deny.toml`.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
