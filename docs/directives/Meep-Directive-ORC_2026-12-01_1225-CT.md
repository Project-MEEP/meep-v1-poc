# Meep-Directive-ORC_2026-12-01_1225-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-recovery-prompt` from `origin/main`. Wave 3d-2 of spec 002: the rest of T151 and T152. |
| Expected head | `main` at `8d8e94a`, the 3d-1 merge (PR #80, directive `Meep-Directive-ORC_2026-11-30_2351-CT`). Check F1 to F8 first; stop if any is false. |
| Not in this directive | Showing the recovery prompt on the shell. T162 builds that page (owner decision D40-A; S3.3 adds it). `meep-web`'s `main` stays `fn main() {}` (D34-A). |
| Standard | STD-02 |

**Owner confirmation:** the owner answered on 2026-12-01:
- **D37-A:** the recovery prompt lists the key ID of every `recovery` slot the store has. In v1.0 that is one; a test with two slots comes with any future way to add one (FOUND-02 item 3 is unchanged).
- **D38-B:** a new message for typed text that is not a recovery key (`FormatError::NotDigits`, `WrongLength` and `OutOfRange`), with the owner-approved text, exact: ID `recovery-key-not-valid`, "That doesn't look like a recovery key. A recovery key is 13 groups of 7 digits. Check it and try again."
- **D39-A:** one `recovery-key-group-mistyped` line per mistyped group, in group order, with the approved text as it is.

Most of T151 and T152 is already built and tested: `crates/meep-storage/src/recovery.rs` and `tests/recovery_key.rs` (T050, #70) cover the 13 groups of 7 digits, the Damm check digit per group, every single-digit and adjacent-swap mistake named by group, and the 8-digit key ID; `slots.rs` (T149, #71) keeps the key ID in the `recovery` slot. This directive adds the owner-facing part:
- `FormatError::messages`: a typed key's mistakes as owner messages (D38-B, D39-A).
- `KeyId::from_stored` and `slots::recovery_key_ids`: the key ID of every `recovery` slot, read without any key (D37-A).
- `startup::recovery_prompt`: a prompt's messages, its lead followed by every key ID, so the key ID is listed at every recovery prompt (FR-056).
- A test that a key passing every check digit but not this store's is refused and changes nothing (T151).

No new crate. No product code outside `meep-core`'s message list and `meep-storage`. T151 is ticked; T152 stays open until the shell shows the prompt (T162, owner decision D40-A).

## Owner question (answered 2026-12-01: D40-A)

- **D40. Which task builds the shell's recovery prompt page.** T161 builds the first-run page only. The recovery prompt (the reason, a box for the recovery key, every key ID, the typed key's mistakes, and a way to say the key is lost) has no task, so T152's "show the key ID at every recovery prompt" has nothing to finish it.
  - A: add T162 to spec 002's tasks.md, Phase 3: "Show the recovery prompt on the shell: the messages from `startup::recovery_prompt` (the lead, then every key ID), a box for the recovery key and a way to say it is lost; on a typed key show `FormatError::messages` or the refusal through `recovery_prompt` again, else call `startup::start` with `Recovery::Key` or `Recovery::Lost` (FR-004, FR-056, PLAN-29, D37-A, D38-B, D39-A) **[DEP-010]**". T152 is ticked when T162 lands.
  - B: widen T161 to cover the recovery prompt as well as the first-run page.
  - C: leave the page to spec 010's task list when that is written.

  **Owner: A.** **Recommendation: A.** It mirrors T161, keeps each page's task small, and tracks the work now by name.

## Standing rules

As in 2351-CT:
- Copy EXACT blocks byte for byte. Tests are committed before the code.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs.
- Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on PATH) applies.
- No formatting macro, `concat!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker (PL-31). Literal keys only in `tests/` (PL-34). Fluent isolation stays on (SEC-05 item 5).
- Don't change `crates/meep-web/src/main.rs` (D34-A). Add no dependency.
- No trailers. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. `origin/main` is `8d8e94a` or contains it, and `docs/directives/Meep-Directive-ORC_2026-11-30_2351-CT.md` exists.
- F2. `crates/meep-storage/src/recovery.rs` has, each once:
  - the line `use hkdf::Hkdf;`;
  - `pub enum FormatError` with the variants `NotDigits`, `WrongLength { digits: usize }`, `MistypedGroups(Vec<usize>)` and `OutOfRange`, whose last line before the closing `}` is `    OutOfRange,`;
  - `pub struct KeyId(u64);` and the line `    /// The form kept in the `recovery` slot: 8 digits, no space.`;
  - `pub fn check_digit(group: &str) -> Option<char>`.
  No line in it contains `impl FormatError` or `fn from_stored`.
- F3. `crates/meep-storage/src/slots.rs` has the line `use crate::recovery::RecoveryKey;` once, the line `/// Unwrap the data key through the keychain slot. `Ok(None)` when the keychain holds no wrapping` once, `pub key_id: Option<String>,` in `pub struct Slot`, and `fn unreadable() -> Error`. No line contains `recovery_key_ids`.
- F4. `crates/meep-storage/src/startup.rs` has the line `/// Take the store in `dir`: create it on first run, open it on every later run.` once, imports `use meep_core::messages::{MessageId, OwnerMessage};` and `use std::path::Path;`, and has no `recovery_prompt`.
- F5. `crates/meep-core/src/messages.rs` has the line `    RecordDeleteBackupsNote => "record-delete-backups-note",` once, as the last entry of `messages! { ... }`. `crates/meep-core/tests/messages.rs` has the line `    assert_eq!(MessageId::ALL.len(), 36);` once and no `recovery-key-not-valid`.
- F6. `crates/meep-web/locales/en/foundation.ftl` ends with the line `record-delete-backups-note = Backups you made before this deletion still contain this item until you delete those backups.` and a newline.
- F7. `specs/002-foundation/contracts/owner-messages.md` has, each once: the line starting `| `record-delete-backups-note` |`, and the line starting `The last five rows were added on the owner's instruction (2026-11-30, D29, T146)`.
- F8. In `specs/002-foundation/tasks.md` the lines starting `- [ ] T151 [P] [US1] Write failing tests in `crates/meep-storage/tests/recovery_format.rs`` and `- [ ] T152 [US1] Implement the recovery-key format` each occur once. `crates/meep-storage/tests/recovery_format.rs` does not exist.

---

## S0. Record

- **S0.1** Create branch `feat/002-recovery-prompt` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-01_1225-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-12-01_1225-CT.md && bash .github/scripts/guard.sh`

## S1. Tests first (T151; FR-056, D37-A, D38-B, D39-A)

- **S1.1** Create `crates/meep-storage/tests/recovery_format.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The recovery key as the owner types it, and the recovery prompt (spec 002 T151, T152; FR-056,
  //! FR-032, PLAN-29, owner decisions D37-A, D38-B and D39-A).
  #![cfg(feature = "in-memory-key-store")]
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  mod support;

  use meep_core::errors::Error;
  use meep_core::messages::{MessageId, OwnerMessage};
  use meep_storage::keychain::KeyStore;
  use meep_storage::recovery::{self, FormatError, RecoveryKey};
  use meep_storage::startup::{self, Recovery, Refusal};
  use support::startup_kit::*;

  /// The printed key with one digit changed in each of `groups` (counted from 1, as printed).
  fn mistyped(printed: &str, groups: &[usize]) -> String {
      let mut chars: Vec<char> = printed.chars().collect();
      for group in groups {
          // Each group is 7 digits followed by one space.
          let at = (group - 1) * 8;
          let digit = chars[at].to_digit(10).unwrap();
          chars[at] = char::from_digit((digit + 1) % 10, 10).unwrap();
      }
      chars.into_iter().collect()
  }

  fn group_message(group: &str) -> OwnerMessage {
      OwnerMessage {
          id: MessageId::RecoveryKeyGroupMistyped,
          args: vec![("group", group.to_string())],
      }
  }

  fn not_valid() -> Vec<OwnerMessage> {
      vec![OwnerMessage {
          id: MessageId::RecoveryKeyNotValid,
          args: Vec::new(),
      }]
  }

  fn key_id_message(key: &RecoveryKey) -> OwnerMessage {
      OwnerMessage {
          id: MessageId::RecoveryKeyId,
          args: vec![("key_id", key.key_id().to_string())],
      }
  }

  /// D39-A: every mistyped group gets its own line, in group order, naming the group.
  #[test]
  fn each_mistyped_group_is_named_in_its_own_message() {
      let printed = RecoveryKey::from_bytes(RECOVERY_KEY).printed();
      let error = RecoveryKey::parse(&mistyped(&printed, &[2, 5])).unwrap_err();
      assert_eq!(error, FormatError::MistypedGroups(vec![2, 5]));
      assert_eq!(
          error.messages(),
          vec![group_message("2"), group_message("5")]
      );
  }

  /// D38-B: text that is not a recovery key at all gets `recovery-key-not-valid`, never
  /// `store-wrong-key`, because the key was never read.
  #[test]
  fn text_that_is_not_a_recovery_key_gets_the_not_valid_message() {
      let other_characters = RecoveryKey::parse("1234567 abcdefg").unwrap_err();
      assert_eq!(other_characters, FormatError::NotDigits);
      let too_short = RecoveryKey::parse("1234567 1234567").unwrap_err();
      assert_eq!(too_short, FormatError::WrongLength { digits: 14 });
      // 13 groups of 999999, each with its correct check digit: every check passes, but the
      // number does not fit in 256 bits.
      let group = [
          "999999",
          &recovery::check_digit("999999").unwrap().to_string(),
      ]
      .concat();
      let too_large = RecoveryKey::parse(&vec![group.as_str(); 13].join(" ")).unwrap_err();
      assert_eq!(too_large, FormatError::OutOfRange);
      for error in [other_characters, too_short, too_large] {
          assert_eq!(error.messages(), not_valid(), "{error:?}");
      }
  }

  /// T151: a key that passes every check digit but is not this store's fails to unwrap, is
  /// refused with `store-wrong-key`, and changes nothing.
  #[test]
  fn a_key_that_passes_every_check_digit_but_is_wrong_is_refused() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);
      keys.delete(&store_id).unwrap();
      let before = files(dir.path());

      let typed = RecoveryKey::from_bytes([0x18; 32]).printed();
      let wrong = RecoveryKey::parse(&typed).expect("every check digit passes");
      let refusal = start(dir.path(), &keys, Recovery::Key(&wrong))
          .err()
          .unwrap();
      assert_eq!(refusal, Refusal::WrongKey);
      assert_eq!(refusal.message().id, MessageId::StoreWrongKey);
      assert_eq!(files(dir.path()), before);
      assert!(keys.get(&store_id).unwrap().is_none(), "nothing was stored");
  }

  /// FR-056, D37-A: the recovery prompt leads with why the key is asked for, then lists the key
  /// ID of every recovery slot (one in v1.0), as printed with the key. It reads `store.keys`
  /// only and changes nothing.
  #[test]
  fn the_recovery_prompt_lists_the_key_id_of_every_recovery_slot() {
      let dir = tempfile::tempdir().unwrap();
      let keys = Keys::new();
      let store_id = made_store(dir.path(), &keys);
      keys.delete(&store_id).unwrap();
      let before = files(dir.path());

      let lead = Refusal::NeedsRecoveryKey.message();
      let prompt = startup::recovery_prompt(dir.path(), vec![lead.clone()]).unwrap();
      let expected = key_id_message(&RecoveryKey::from_bytes(RECOVERY_KEY));
      assert_eq!(prompt, vec![lead, expected.clone()]);

      let shown = &expected.args[0].1;
      assert_eq!(shown.len(), 9, "{shown}");
      assert!(
          shown
              .char_indices()
              .all(|(i, c)| if i == 4 { c == ' ' } else { c.is_ascii_digit() }),
          "{shown}"
      );
      assert_eq!(files(dir.path()), before);
  }

  /// FR-056: the key ID is listed at every recovery prompt, whatever led to it: a wrong key, or
  /// mistyped groups.
  #[test]
  fn the_key_id_follows_every_kind_of_recovery_prompt() {
      let dir = tempfile::tempdir().unwrap();
      made_store(dir.path(), &Keys::new());
      let id_line = key_id_message(&RecoveryKey::from_bytes(RECOVERY_KEY));

      let wrong = Refusal::WrongKey.message();
      assert_eq!(
          startup::recovery_prompt(dir.path(), vec![wrong.clone()]).unwrap(),
          vec![wrong, id_line.clone()]
      );

      let printed = RecoveryKey::from_bytes(RECOVERY_KEY).printed();
      let groups = RecoveryKey::parse(&mistyped(&printed, &[13]))
          .unwrap_err()
          .messages();
      assert_eq!(
          startup::recovery_prompt(dir.path(), groups).unwrap(),
          vec![group_message("13"), id_line]
      );
  }

  /// With no slot file there is no prompt to make: the refusal says why.
  #[test]
  fn a_missing_slot_file_is_a_refusal_not_a_prompt() {
      let dir = tempfile::tempdir().unwrap();
      assert_eq!(
          startup::recovery_prompt(dir.path(), Vec::new()).unwrap_err(),
          Refusal::Failed(Error::StoreMissing)
      );
  }
  ```
- **S1.2** In `crates/meep-core/tests/messages.rs`, replace the line `    assert_eq!(MessageId::ALL.len(), 36);` with the EXACT line:

  EXACT:
  ```
      assert_eq!(MessageId::ALL.len(), 37);
  ```
- **S1.3** At the end of the same file, after its last line, add one empty line and then the EXACT text.

  EXACT:
  ```
  /// Owner-approved wording (D38-B, 2026-12-01; T151, T152). Exact; do not reword.
  #[test]
  fn the_owner_approved_recovery_key_not_valid_text_is_exact() {
      let c = catalog();
      assert_eq!(
          c["recovery-key-not-valid"],
          "That doesn't look like a recovery key. A recovery key is 13 groups of 7 digits. Check it and try again."
      );
  }
  ```
- **S1.4** Commit S1.1 to S1.3 as one commit citing 002:T151, FR-056, D37-A, D38-B, D39-A and this directive. No trailers.
- **S1.5** Two-sided, first side. On that commit, run each and report the lines quoted:
  - `cargo test -p meep-core --test messages` shows `2 failed`: `message_ids_are_lowercase_hyphenated_and_unique` (panicked at `messages.rs:50`) and `the_owner_approved_recovery_key_not_valid_text_is_exact` (panicked at `messages.rs:169`).
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store --test recovery_format` does not compile. Its errors are 4 of `error[E0425]: cannot find function `recovery_prompt` in module `startup``, 3 of `error[E0599]: no method named `messages` found for enum `FormatError``, and 1 of `error[E0599]: no variant, associated function, or constant named `RecoveryKeyNotValid` found for enum `MessageId``.

## S2. The messages and the prompt (T152; FR-056, D37-A, D38-B, D39-A)

- **S2.1** In `crates/meep-core/src/messages.rs`, insert the EXACT line directly after the line `    RecordDeleteBackupsNote => "record-delete-backups-note",`.

  EXACT:
  ```
      RecoveryKeyNotValid => "recovery-key-not-valid",
  ```
- **S2.2** At the end of `crates/meep-web/locales/en/foundation.ftl`, add the EXACT line, ending with a newline.

  EXACT:
  ```
  recovery-key-not-valid = That doesn't look like a recovery key. A recovery key is 13 groups of 7 digits. Check it and try again.
  ```
- **S2.3** In `specs/002-foundation/contracts/owner-messages.md`:
  - Insert the EXACT line directly after the line starting `| `record-delete-backups-note` |`.

    EXACT:
    ```
    | `recovery-key-not-valid` | Typed text is not a recovery key: other characters, the wrong number of digits, or a number too large (FR-056, PLAN-29) | "That doesn't look like a recovery key. A recovery key is 13 groups of 7 digits. Check it and try again." |
    ```
  - In the line starting `The last five rows were added on the owner's instruction (2026-11-30, D29, T146)`, replace only its first four words, `The last five rows`, with the EXACT text. Change nothing else on the line.

    EXACT:
    ```
    The five rows from `store-recovered-new-key` to `record-delete-backups-note`
    ```
  - Directly after that line, insert one empty line and then the EXACT line.

    EXACT:
    ```
    The last row, `recovery-key-not-valid`, was added on the owner's instruction (2026-12-01, D38-B), with the wording approved by the owner and exact (tests assert it). It is shown at the recovery prompt (T151, T152) for typed text that is not a recovery key; a mistyped group gets `recovery-key-group-mistyped` instead, one line per group (D39-A).
    ```
- **S2.4** In `crates/meep-storage/src/recovery.rs`:
  - Insert the EXACT line directly after the line `use hkdf::Hkdf;`.

    EXACT:
    ```
    use meep_core::messages::{MessageId, OwnerMessage};
    ```
  - Directly after the closing `}` of `pub enum FormatError` (the line after `    OutOfRange,`), insert one empty line and then the EXACT text.

    EXACT:
    ```
    impl FormatError {
        /// The owner messages for this mistake (FR-056): one `recovery-key-group-mistyped` line per
        /// mistyped group, in group order (owner decision D39-A), and `recovery-key-not-valid` for
        /// text that is not a recovery key at all (D38-B).
        pub fn messages(&self) -> Vec<OwnerMessage> {
            match self {
                FormatError::MistypedGroups(groups) => groups
                    .iter()
                    .map(|group| OwnerMessage {
                        id: MessageId::RecoveryKeyGroupMistyped,
                        args: vec![("group", group.to_string())],
                    })
                    .collect(),
                FormatError::NotDigits | FormatError::WrongLength { .. } | FormatError::OutOfRange => {
                    vec![OwnerMessage {
                        id: MessageId::RecoveryKeyNotValid,
                        args: Vec::new(),
                    }]
                }
            }
        }
    }
    ```
  - Directly before the line `    /// The form kept in the `recovery` slot: 8 digits, no space.`, insert the EXACT text followed by one empty line.

    EXACT:
    ```
        /// The key ID from its stored form (8 digits, no space), or `None` for anything else.
        pub fn from_stored(stored: &str) -> Option<KeyId> {
            if stored.len() != 8 || !stored.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            stored.parse().ok().map(KeyId)
        }
    ```
- **S2.5** In `crates/meep-storage/src/slots.rs`:
  - Replace the line `use crate::recovery::RecoveryKey;` with the EXACT line.

    EXACT:
    ```
    use crate::recovery::{KeyId, RecoveryKey};
    ```
  - Directly before the line starting `/// Unwrap the data key through the keychain slot.`, insert the EXACT text followed by one empty line.

    EXACT:
    ```
    /// The key ID of every `recovery` slot, in slot order, read without any key (FR-056, owner
    /// decision D37-A). v1.0 has one; listing them all lets an owner holding several printed keys
    /// find the one that fits. A recovery slot without a readable key ID makes the file unreadable.
    pub fn recovery_key_ids(dir: &Path) -> Result<Vec<KeyId>, Error> {
        read(dir)?
            .slots
            .iter()
            .filter(|s| s.method == Method::Recovery)
            .map(|s| {
                s.key_id
                    .as_deref()
                    .and_then(KeyId::from_stored)
                    .ok_or_else(unreadable)
            })
            .collect()
    }
    ```
- **S2.6** In `crates/meep-storage/src/startup.rs`, directly before the line `/// Take the store in `dir`: create it on first run, open it on every later run.`, insert the EXACT text followed by one empty line.

  EXACT:
  ```
  /// The messages of a recovery prompt: `lead`, which says why the recovery key is asked for (a
  /// refusal's message, or a typed key's `FormatError::messages`), then one `recovery-key-id` line
  /// per recovery slot, so the key ID is listed at every recovery prompt (FR-056, T152, owner
  /// decision D37-A). It reads `store.keys` only, takes no lock and changes nothing. Showing the
  /// prompt is the shell's.
  pub fn recovery_prompt(dir: &Path, lead: Vec<OwnerMessage>) -> Result<Vec<OwnerMessage>, Refusal> {
      let ids = slots::recovery_key_ids(dir).map_err(Refusal::Failed)?;
      let mut messages = lead;
      messages.extend(ids.iter().map(|id| OwnerMessage {
          id: MessageId::RecoveryKeyId,
          args: vec![("key_id", id.to_string())],
      }));
      Ok(messages)
  }
  ```
- **S2.7** Two-sided, second side. Both pass:
  - `cargo test -p meep-core --test messages`: `10 passed`.
  - `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features in-memory-key-store --test recovery_format`: `6 passed`.
- **S2.8** Mutant checks, after S2 and not committed. For each: make the one change, run the `recovery_format` command from S2.7, report the failing test and its first failure line, then `git checkout -- crates` and check that `git status --short` is empty.
  - **M1** In `crates/meep-storage/src/recovery.rs`, in `FormatError::messages`, change the line `                .iter()` that follows `FormatError::MistypedGroups(groups) => groups` to `                .iter().take(1)`. Expected: `each_mistyped_group_is_named_in_its_own_message` fails, its left side holding only the group 2 message.
  - **M2** In `crates/meep-storage/src/slots.rs`, in `recovery_key_ids`, change `.filter(|s| s.method == Method::Recovery)` to `.filter(|s| s.method == Method::Keychain)`. Expected: `the_recovery_prompt_lists_the_key_id_of_every_recovery_slot` and `the_key_id_follows_every_kind_of_recovery_prompt` fail.
  - **M3** In `crates/meep-storage/src/recovery.rs`, in `FormatError::messages`, change `id: MessageId::RecoveryKeyNotValid,` to `id: MessageId::StoreWrongKey,`. Expected: `text_that_is_not_a_recovery_key_gets_the_not_valid_message` fails with `left: [OwnerMessage { id: StoreWrongKey, args: [] }]`.
- Commit S2 (before the mutants) as one commit citing 002:T152, FR-056, PLAN-29, D37-A, D38-B, D39-A and this directive. No trailers.

## S3. Tasks (T151 ticked, T152 noted, D40)

- **S3.1** In `specs/002-foundation/tasks.md`, on the line starting `- [ ] T151 [P] [US1] Write failing tests in `crates/meep-storage/tests/recovery_format.rs``, change `- [ ] T151` to `- [x] T151`. Change nothing else on the line. Directly after it, insert the EXACT line.

  EXACT:
  ```
    - **Note 2026-12-01 (orchestrator, reversible):** done (owner decisions D37-A, D38-B, D39-A). `crates/meep-storage/tests/recovery_format.rs` shows: each mistyped group named in its own `recovery-key-group-mistyped` line; text that is not a recovery key gets `recovery-key-not-valid`; a key that passes every check digit but is wrong is refused with `store-wrong-key` and changes nothing; the recovery prompt lists the key ID of every recovery slot (one in v1.0). `crates/meep-storage/tests/recovery_key.rs` (T050) covers the groups and check digits. Printing the key ID with the key on the first-run page is T161's.
  ```
- **S3.2** In the same file, directly after the line starting `- [ ] T152 [US1] Implement the recovery-key format`, insert the EXACT line. Leave T152 unticked.

  EXACT:
  ```
    - **Note 2026-12-01 (orchestrator, reversible):** storage part done: `RecoveryKey::parse` and `KeyId` (T050), `FormatError::messages`, and `startup::recovery_prompt`, which gives a prompt's messages followed by every recovery slot's key ID (D37-A, D38-B, D39-A). T152 stays open until the shell shows the recovery prompt, which T162 builds (owner decision D40-A).
  ```
- **S3.3** In the same file, directly after the line starting `- [ ] T161 [US1] Show `store-created-recovery-key``, insert the EXACT line (owner decision D40-A).

  EXACT:
  ```
  - [ ] T162 [US1] Show the recovery prompt on the shell: the messages from `startup::recovery_prompt` (the lead, then every key ID), a box for the recovery key and a way to say it is lost; on a typed key show `FormatError::messages` or the refusal through `recovery_prompt` again, else call `startup::start` with `Recovery::Key` or `Recovery::Lost`; T152 is ticked when this lands (FR-004, FR-056, PLAN-29, D37-A, D38-B, D39-A, D40-A) **[DEP-010]**
  ```
- Commit S3 as one commit citing 002:T151, T152, T162, D40-A and this directive. No trailers.

## S4. Accept when (the final tree)

```
test -f crates/meep-storage/tests/recovery_format.rs \
&& grep -q '^fn main() {}$' crates/meep-web/src/main.rs \
&& ! grep -rn 'set_use_isolating' crates/meep-web/src \
&& [ "$(grep -c '^- \[x\] T151 ' specs/002-foundation/tasks.md)" = 1 ] \
&& [ "$(grep -c '^- \[ \] T152 ' specs/002-foundation/tasks.md)" = 1 ] \
&& [ "$(grep -c '^- \[ \] T162 \[US1\] Show the recovery prompt on the shell' specs/002-foundation/tasks.md)" = 1 ] \
&& git diff --quiet origin/main -- Cargo.lock crates/meep-web/src crates/meep-web/Cargo.toml crates/meep-storage/Cargo.toml \
&& cargo fmt --all --check \
&& cargo clippy --workspace --all-targets -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

The orchestrator's dry run on `8d8e94a`:
- S1.5 gave the 2 failures and the 8 compile errors as quoted.
- S2.7 gave 10 passed and 6 passed.
- M1, M2 and M3 each failed as expected, and the tree was clean after each.
- S4: `cargo test --workspace` gave 235 passed, 0 failed (228 before, plus 7). The acceptance run gave 8 scenarios and 41 steps passed. fmt, clippy, every `check-*.sh` and `guard.sh` were clean, and `Cargo.lock` was unchanged.

`cargo clippy` also prints the existing `unused dependency` manifest warnings for `meep-backup` and `meep-web`. They are not errors, and this directive leaves them alone. If jq is missing locally, `check-forbid-unsafe.sh` and `check-release-features.sh` may prove little; report that and rely on CI.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the S1.5 lines, the S2.7 pass lines, the M1 to M3 failure lines and the S4 output;
   - the owner decisions D37-A, D38-B (with its text) and D39-A;
   - that T151 is ticked, T162 is added (owner decision D40-A), and T152 stays open until T162 shows the recovery prompt;
   - that `main` is unchanged and no dependency was added.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
