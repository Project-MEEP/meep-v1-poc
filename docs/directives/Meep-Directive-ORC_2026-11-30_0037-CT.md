# Meep-Directive-ORC_2026-11-30_0037-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-recovery-key` off `main`: the recovery key's generation, printed form, reading back and key ID (002:T050) |
| Expected head | `main` at `edc7b83` (#68, the OS key store, merged). If `main` has moved, run `git diff --name-only edc7b83 origin/main`. Continue unless `crates/meep-storage/src/lib.rs` changed in its `pub mod` lines, or `docs/decisions/PLAN-29.md` or the T050 line of `specs/002-foundation/tasks.md` changed; otherwise stop and report. Parallel wave-2 PRs (key hierarchy T043/T049 in `keys.rs`, store header T044) may add their own `pub mod` line and tick other task lines: merge `main` in and keep both sides. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** the owner approves wave 2 before this is sent. PLAN-29 (Confirmed 2026-11-20) fixes the scheme: 78 digits in 13 groups of 6, one Damm check digit per group (91 printed digits), and an 8-digit key ID from HKDF-SHA-256 under its own label. Three details PLAN-29 does not name are filled by the orchestrator, reversible until the first key is shown to an owner, and listed for the owner below (open items O1 to O3). The directive is sent only after the owner answers them.

**Open for the owner (asked with the wave-2 go):**
- **O1. Key ID label and mapping.** PLAN-29 says "HKDF-SHA-256 of the key under its own label". Proposed: no salt, label `meep/recovery-key-id/v1`, the first 8 output bytes read as a big-endian number modulo 10^8, zero-padded. Recommend **accept**. The alternative, salting with the store id, would give the same key a different ID per store; a recovery key belongs to one store, so it adds nothing.
- **O2. Digit order.** Proposed: the key read as one big-endian 256-bit number, most significant digit first, and reading back refuses a number of 2^256 or more (PLAN-29's "78-digit decimal number"). Recommend **accept**.
- **O3. What may be typed between digits.** Proposed: spaces and hyphens are ignored; any other character is refused as "not digits". Recommend **accept**.

**Orchestrator choices (H-01), reversible, for the merge ask:**
- **Scope.** T050's text also derives the wrap key and wraps the data key in the `recovery` slot. That moves to T149, which builds `key_slots` and reworks `recovery.rs` for it (FOUND-12). This PR leaves `recovery.rs` as generation, printing, reading and the key ID, so T149 adds the wrap step without rewriting it. The interface T149 needs is the crate-private `RecoveryKey::secret(&self) -> &[u8; 32]`, from which T149 derives the wrap key (HKDF with salt = store id, label `meep/recovery-wrap/v1`, data-model.md key hierarchy; the derivation itself is T049's `keys.rs`). A task note under T050 records the move.
- **Format errors are a local type.** `FormatError` (`NotDigits`, `WrongLength`, `MistypedGroups(groups)`, `OutOfRange`) is not mapped to an owner message or a diagnostic code yet; T152 does that with the recovery prompt. No change to `errors.rs`.
- **`check_digit` is public,** so the tests can check the Damm table against its standard worked example (`572` gives `4`).
- **Random source:** `rand::random()` (the thread-local generator seeded from the operating system).

**Instruction IDs:** `Meep-Directive-ORC_2026-11-30_0037-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a check command; otherwise answer the thread and stop. Every thread must end fixed or answered. Confirm the count with the GraphQL `reviewThreads` query before the A6 report.
- **Keep your turn going** while you wait for CI or Codex: poll every 60 seconds. Never end your turn while saying you are waiting.
- **EXACT** blocks land verbatim, copied with the Write or Edit tool, not through shell command text (the Bash tool collapses backslashes). Remove the two-space indent of the block; everything else is content. Everything outside an EXACT block is instruction, not content.
- Change only the text each step names.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A; CI's `commit-identity` job checks this). No local paths in any file, commit, PR title, PR body or comment; use `<repo>` instead. Make all PR body edits in one save.
- Don't install anything. Test runs with a test-only feature need `MEEP_ALLOW_TEST_FEATURES=1` (D13).

## Verified facts (orchestrator, `main` at `edc7b83`, 2026-11-30 00:37 CT)

- F1. `crates/meep-storage/src/lib.rs` has `pub mod log_store;` followed by `pub mod sql;`, and no `recovery` module.
- F2. `crates/meep-storage/Cargo.toml` already depends on `hkdf` 0.13, `sha2` 0.11, `rand` 0.10, `subtle` 2 and `zeroize` 1. No dependency change is needed, and `Cargo.lock` does not change.
- F3. Line 108 of `specs/002-foundation/tasks.md` starts `- [ ] T050 [US1] Implement the recovery key`, and line 109 starts `- [ ] T051 `.
- F4. `docs/decisions/PLAN-29.md` ends with the line `Amends the encoding in PLAN-15 (base32 replaced). Nothing is open.` and a final newline.
- F5. The expected values in the S1 tests were computed outside Rust (Python's `hmac`/`hashlib`, the standard Damm table) from the definitions above: `000…0` prints as thirteen `0000000` groups, ID `1519 0066`; `ff…ff` prints from `1157925`, ID `3465 2318`; bytes `00 01 … 1f` print from `0000013 7807314`, ID `4319 8636`.

---

## S0. Record

- **S0.1** Create branch `feat/002-recovery-key` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_0037-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-30_0037-CT.md && bash .github/scripts/guard.sh`

## S1. Tests (T050), before the code

- **S1.1** Create `crates/meep-storage/tests/recovery_key.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The recovery key's format and key ID (spec 002 T050; FR-002, FR-056, PLAN-29, FOUND-02).
  //! 78 digits in 13 groups of 6, one Damm check digit per group (91 printed digits), and an
  //! 8-digit key ID. The expected values were computed outside Rust from the same definitions.
  #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

  use meep_storage::recovery::{self, FormatError, RecoveryKey};

  const ZERO_PRINTED: &str = "0000000 0000000 0000000 0000000 0000000 0000000 0000000 0000000 \
                              0000000 0000000 0000000 0000000 0000000";
  const MAX_PRINTED: &str = "1157925 0892376 3161950 4235705 9850084 6879071 8532690 9846654 \
                             6405646 0394572 5840075 9131296 6399357";
  const SEQ_PRINTED: &str = "0000013 7807314 8606275 7000441 9607229 5683760 5922004 7423291 \
                             6373034 1997549 5475983 3699794 4406716";

  fn seq_bytes() -> [u8; 32] {
      let mut bytes = [0u8; 32];
      for (i, b) in bytes.iter_mut().enumerate() {
          *b = u8::try_from(i).unwrap();
      }
      bytes
  }

  fn digits_of(printed: &str) -> Vec<u8> {
      printed
          .bytes()
          .filter(u8::is_ascii_digit)
          .map(|b| b - b'0')
          .collect()
  }

  fn text_of(digits: &[u8]) -> String {
      digits.iter().map(|d| char::from(b'0' + d)).collect()
  }

  #[test]
  fn the_check_digit_is_the_damm_check_digit() {
      // The standard worked example of the Damm algorithm.
      assert_eq!(recovery::check_digit("572"), Some('4'));
      assert_eq!(recovery::check_digit("000000"), Some('0'));
      assert_eq!(recovery::check_digit("12a"), None);
  }

  #[test]
  fn the_key_prints_as_13_groups_of_7_digits() {
      assert_eq!(*RecoveryKey::from_bytes([0u8; 32]).printed(), ZERO_PRINTED);
      assert_eq!(*RecoveryKey::from_bytes([0xff; 32]).printed(), MAX_PRINTED);
      assert_eq!(*RecoveryKey::from_bytes(seq_bytes()).printed(), SEQ_PRINTED);

      let printed = RecoveryKey::generate().printed();
      let groups: Vec<&str> = printed.split(' ').collect();
      assert_eq!(groups.len(), recovery::GROUPS);
      for group in groups {
          assert_eq!(group.len(), recovery::GROUP_DIGITS + 1);
          assert!(group.bytes().all(|b| b.is_ascii_digit()));
          let (body, check) = group.split_at(recovery::GROUP_DIGITS);
          assert_eq!(recovery::check_digit(body), check.chars().next());
      }
      assert_eq!(digits_of(&printed).len(), recovery::PRINTED_DIGITS);
  }

  #[test]
  fn a_printed_key_reads_back_to_the_same_key() {
      for _ in 0..50 {
          let key = RecoveryKey::generate();
          let printed = key.printed();
          assert!(RecoveryKey::parse(&printed).unwrap().ct_eq(&key));
          // Typing may drop the spaces or use hyphens.
          let compact: String = printed.chars().filter(|c| *c != ' ').collect();
          assert!(RecoveryKey::parse(&compact).unwrap().ct_eq(&key));
          assert!(
              RecoveryKey::parse(&printed.replace(' ', "-"))
                  .unwrap()
                  .ct_eq(&key)
          );
      }
      let max = RecoveryKey::parse(MAX_PRINTED).unwrap();
      assert!(max.ct_eq(&RecoveryKey::from_bytes([0xff; 32])));
  }

  #[test]
  fn every_single_digit_mistake_is_flagged_and_names_its_group() {
      let digits = digits_of(SEQ_PRINTED);
      for position in 0..digits.len() {
          for delta in 1..10u8 {
              let mut typed = digits.clone();
              typed[position] = (typed[position] + delta) % 10;
              let group = position / (recovery::GROUP_DIGITS + 1) + 1;
              assert_eq!(
                  RecoveryKey::parse(&text_of(&typed)).unwrap_err(),
                  FormatError::MistypedGroups(vec![group]),
                  "digit {position} changed by {delta}"
              );
          }
      }
  }

  #[test]
  fn every_swap_of_two_adjacent_digits_in_a_group_is_flagged() {
      let digits = digits_of(SEQ_PRINTED);
      let size = recovery::GROUP_DIGITS + 1;
      let mut swaps = 0;
      for group in 0..recovery::GROUPS {
          for i in 0..size - 1 {
              let at = group * size + i;
              if digits[at] == digits[at + 1] {
                  continue;
              }
              let mut typed = digits.clone();
              typed.swap(at, at + 1);
              assert_eq!(
                  RecoveryKey::parse(&text_of(&typed)).unwrap_err(),
                  FormatError::MistypedGroups(vec![group + 1]),
                  "swap at {at}"
              );
              swaps += 1;
          }
      }
      assert!(swaps > 40, "the fixture exercises enough swaps ({swaps})");
  }

  #[test]
  fn several_mistyped_groups_are_all_named() {
      let mut typed = digits_of(SEQ_PRINTED);
      typed[0] = (typed[0] + 1) % 10;
      typed[7 * 12 + 3] = (typed[7 * 12 + 3] + 5) % 10;
      assert_eq!(
          RecoveryKey::parse(&text_of(&typed)).unwrap_err(),
          FormatError::MistypedGroups(vec![1, 13])
      );
  }

  #[test]
  fn a_key_of_the_wrong_length_or_with_other_characters_is_refused() {
      assert_eq!(
          RecoveryKey::parse(&SEQ_PRINTED[..SEQ_PRINTED.len() - 1]).unwrap_err(),
          FormatError::WrongLength { digits: 90 }
      );
      assert_eq!(
          RecoveryKey::parse("").unwrap_err(),
          FormatError::WrongLength { digits: 0 }
      );
      let mut lettered = SEQ_PRINTED.to_string();
      lettered.replace_range(0..1, "O");
      assert_eq!(
          RecoveryKey::parse(&lettered).unwrap_err(),
          FormatError::NotDigits
      );
  }

  #[test]
  fn a_number_too_large_for_256_bits_is_refused_even_with_good_check_digits() {
      let group = "999999";
      let check = recovery::check_digit(group).unwrap();
      let typed: Vec<String> = (0..recovery::GROUPS)
          .map(|_| format!("{group}{check}"))
          .collect();
      assert_eq!(
          RecoveryKey::parse(&typed.join(" ")).unwrap_err(),
          FormatError::OutOfRange
      );
  }

  #[test]
  fn the_key_id_is_8_digits_printed_as_two_groups_of_4() {
      assert_eq!(
          RecoveryKey::from_bytes([0u8; 32]).key_id().to_string(),
          "1519 0066"
      );
      assert_eq!(
          RecoveryKey::from_bytes([0xff; 32]).key_id().to_string(),
          "3465 2318"
      );
      let id = RecoveryKey::from_bytes(seq_bytes()).key_id();
      assert_eq!(id.to_string(), "4319 8636");
      assert_eq!(id.stored(), "43198636");

      let key = RecoveryKey::generate();
      assert_eq!(key.key_id(), key.key_id());
      assert_ne!(key.key_id(), RecoveryKey::generate().key_id());
  }

  #[test]
  fn the_key_never_shows_in_debug_output() {
      let key = RecoveryKey::from_bytes(seq_bytes());
      let shown = format!("{key:?}");
      assert_eq!(shown, "RecoveryKey(<redacted>)");
      assert!(!shown.contains("7807314"));
  }

  #[test]
  fn generated_keys_differ() {
      let a = RecoveryKey::generate();
      let b = RecoveryKey::generate();
      assert!(!a.ct_eq(&b));
      assert_ne!(*a.printed(), *b.printed());
  }
  ```
- **S1.2** Commit S1 alone. The message cites 002:T050, FR-056 and PLAN-29.
  - **Accept when (tests first):** `cargo test -p meep-storage --test recovery_key` fails to compile with `unresolved import` of `meep_storage::recovery`. Report the error line.

## S2. The recovery key (T050)

- **S2.1** Create `crates/meep-storage/src/recovery.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The recovery key (spec 002 T050; FR-002, FR-056, PLAN-15, PLAN-29, FOUND-02). A random 256-bit
  //! key, shown to the owner once and never stored (FOUND-02). It is printed as one 78-digit decimal
  //! number in 13 groups of 6, each group followed by its Damm check digit (91 digits in all), with
  //! an 8-digit key ID (PLAN-29). This module only generates, prints and reads the key. Wrapping the
  //! data key in the `recovery` slot is T149's (FOUND-12): it derives the wrap key from
  //! `RecoveryKey::secret` and the store id (data-model.md, `meep/recovery-wrap/v1`). Nothing here
  //! logs or prints key bytes, and no operation replaces a recovery key (FOUND-02 item 3).

  use hkdf::Hkdf;
  use sha2::Sha256;
  use std::fmt;
  use subtle::ConstantTimeEq;
  use zeroize::Zeroizing;

  /// Decimal digits of the key: 10^78 is the smallest power of ten above 2^256.
  pub const DIGITS: usize = 78;
  /// Groups the digits are printed in.
  pub const GROUPS: usize = 13;
  /// Digits in each group, before its check digit.
  pub const GROUP_DIGITS: usize = 6;
  /// Digits as printed: each group plus its check digit.
  pub const PRINTED_DIGITS: usize = GROUPS * (GROUP_DIGITS + 1);

  /// The key ID's own HKDF label, apart from every wrap key (PLAN-29).
  const KEY_ID_LABEL: &[u8] = b"meep/recovery-key-id/v1";
  const KEY_ID_DIGITS: u64 = 100_000_000;

  /// The Damm algorithm's quasigroup of order 10 (H. M. Damm, 2004). It catches every single-digit
  /// error and every swap of two adjacent digits.
  const DAMM: [[u8; 10]; 10] = [
      [0, 3, 1, 7, 5, 9, 8, 6, 4, 2],
      [7, 0, 9, 2, 1, 5, 4, 8, 6, 3],
      [4, 2, 0, 6, 8, 7, 1, 3, 5, 9],
      [1, 7, 5, 0, 9, 8, 3, 4, 2, 6],
      [6, 1, 2, 3, 0, 4, 5, 9, 7, 8],
      [3, 6, 7, 4, 2, 0, 9, 5, 8, 1],
      [5, 8, 6, 9, 7, 2, 0, 1, 3, 4],
      [8, 9, 4, 5, 3, 6, 2, 0, 1, 7],
      [9, 4, 3, 8, 6, 1, 7, 2, 0, 5],
      [2, 5, 8, 1, 4, 3, 6, 7, 9, 0],
  ];

  /// Why typed text is not a recovery key. A mistyped group is named, so the owner knows where to
  /// look (FR-056); groups count from 1, as printed.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub enum FormatError {
      /// Something other than digits, spaces and hyphens was typed.
      NotDigits,
      /// The digit count is not 91.
      WrongLength { digits: usize },
      /// These groups fail their check digit.
      MistypedGroups(Vec<usize>),
      /// Every check digit passes, but the number does not fit in 256 bits.
      OutOfRange,
  }

  /// The recovery key. It is wiped when dropped, cannot be copied, cloned or serialized, and its
  /// `Debug` output never shows it.
  pub struct RecoveryKey(Zeroizing<[u8; 32]>);

  impl RecoveryKey {
      /// A new key from the operating system's secure random source.
      pub fn generate() -> RecoveryKey {
          RecoveryKey(Zeroizing::new(rand::random()))
      }

      pub fn from_bytes(bytes: [u8; 32]) -> RecoveryKey {
          RecoveryKey(Zeroizing::new(bytes))
      }

      /// The key bytes, for deriving the `recovery` slot's wrap key inside this crate (T149).
      #[allow(dead_code)]
      pub(crate) fn secret(&self) -> &[u8; 32] {
          &self.0
      }

      /// Constant-time comparison, so tests can compare keys without exposing them.
      pub fn ct_eq(&self, other: &RecoveryKey) -> bool {
          self.0.as_slice().ct_eq(other.0.as_slice()).into()
      }

      /// The key as printed: 13 groups of 7 digits separated by single spaces.
      pub fn printed(&self) -> Zeroizing<String> {
          let digits = to_decimal(&self.0);
          let mut out = Zeroizing::new(String::with_capacity(PRINTED_DIGITS + GROUPS));
          for (i, group) in digits.chunks(GROUP_DIGITS).enumerate() {
              if i > 0 {
                  out.push(' ');
              }
              for d in group {
                  out.push(char::from(b'0' + d));
              }
              out.push(char::from(b'0' + damm(group)));
          }
          out
      }

      /// Reads a typed key. Spaces and hyphens are ignored; every group's check digit is checked
      /// before the number is read.
      pub fn parse(typed: &str) -> Result<RecoveryKey, FormatError> {
          let mut digits = Zeroizing::new(Vec::with_capacity(PRINTED_DIGITS));
          for c in typed.chars() {
              match c {
                  '0'..='9' => digits.push(c as u8 - b'0'),
                  ' ' | '-' => {}
                  _ => return Err(FormatError::NotDigits),
              }
          }
          if digits.len() != PRINTED_DIGITS {
              return Err(FormatError::WrongLength {
                  digits: digits.len(),
              });
          }
          let mistyped: Vec<usize> = digits
              .chunks(GROUP_DIGITS + 1)
              .enumerate()
              .filter(|(_, group)| damm(group) != 0)
              .map(|(i, _)| i + 1)
              .collect();
          if !mistyped.is_empty() {
              return Err(FormatError::MistypedGroups(mistyped));
          }
          let mut number = Zeroizing::new([0u8; DIGITS]);
          for (slot, d) in number.iter_mut().zip(
              digits
                  .chunks(GROUP_DIGITS + 1)
                  .flat_map(|group| group.iter().take(GROUP_DIGITS)),
          ) {
              *slot = *d;
          }
          from_decimal(&number)
              .map(RecoveryKey)
              .ok_or(FormatError::OutOfRange)
      }

      /// The short, non-secret key ID printed with the key and listed at recovery prompts (FR-056).
      pub fn key_id(&self) -> KeyId {
          let mut okm = Zeroizing::new([0u8; 8]);
          // Expanding 8 bytes from SHA-256 cannot fail; a failure would leave the zero ID.
          let _ = Hkdf::<Sha256>::new(None, self.0.as_slice()).expand(KEY_ID_LABEL, okm.as_mut());
          KeyId(u64::from_be_bytes(*okm) % KEY_ID_DIGITS)
      }
  }

  impl fmt::Debug for RecoveryKey {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str("RecoveryKey(<redacted>)")
      }
  }

  /// A recovery key's ID: 8 digits, printed as two groups of 4 (data-model.md key_slots.key_id).
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub struct KeyId(u64);

  impl KeyId {
      /// The form kept in the `recovery` slot: 8 digits, no space.
      pub fn stored(&self) -> String {
          format!("{:08}", self.0)
      }
  }

  impl fmt::Display for KeyId {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          write!(f, "{:04} {:04}", self.0 / 10_000, self.0 % 10_000)
      }
  }

  /// The Damm check digit of a group typed as text, or `None` if it holds anything but digits.
  pub fn check_digit(group: &str) -> Option<char> {
      let digits: Vec<u8> = group
          .chars()
          .map(|c| c.to_digit(10).and_then(|d| u8::try_from(d).ok()))
          .collect::<Option<_>>()?;
      Some(char::from(b'0' + damm(&digits)))
  }

  /// Runs the Damm algorithm; a group followed by its check digit gives 0.
  fn damm(digits: &[u8]) -> u8 {
      digits.iter().fold(0u8, |interim, &d| {
          DAMM.get(usize::from(interim))
              .and_then(|row| row.get(usize::from(d)))
              .copied()
              .unwrap_or(u8::MAX)
      })
  }

  /// The 256-bit big-endian number as 78 decimal digits, most significant first.
  fn to_decimal(bytes: &[u8; 32]) -> Zeroizing<[u8; DIGITS]> {
      let mut number = Zeroizing::new(*bytes);
      let mut digits = Zeroizing::new([0u8; DIGITS]);
      for slot in digits.iter_mut().rev() {
          let mut remainder: u16 = 0;
          for byte in number.iter_mut() {
              let value = (remainder << 8) | u16::from(*byte);
              *byte = u8::try_from(value / 10).unwrap_or(u8::MAX);
              remainder = value % 10;
          }
          *slot = u8::try_from(remainder).unwrap_or(u8::MAX);
      }
      digits
  }

  /// 78 decimal digits back to 256 bits, or `None` if the number is 2^256 or more.
  fn from_decimal(digits: &[u8; DIGITS]) -> Option<Zeroizing<[u8; 32]>> {
      let mut number = Zeroizing::new([0u8; 32]);
      for &d in digits {
          let mut carry = u16::from(d);
          for byte in number.iter_mut().rev() {
              let value = u16::from(*byte) * 10 + carry;
              *byte = (value & 0xff) as u8;
              carry = value >> 8;
          }
          if carry != 0 {
              return None;
          }
      }
      Some(number)
  }
  ```
- **S2.2** In `crates/meep-storage/src/lib.rs`, insert the EXACT line right after `pub mod log_store;`. Change nothing else.

  EXACT:
  ```
  pub mod recovery;
  ```
- **S2.3** Commit S2. The message cites 002:T050, FR-002, FR-056, PLAN-29 and FOUND-02.

## S3. Records

- **S3.1** In `specs/002-foundation/tasks.md`, change `- [ ] T050 ` to `- [x] T050 ` at the start of the T050 line, and insert the EXACT line as a new line right after the T050 line, before the T051 line. Change nothing else.

  EXACT:
  ```
    - **Note 2026-11-30 (orchestrator, reversible):** this task builds the key's generation, its PLAN-29 printed form, reading it back with every group's check digit, and the key ID, in `recovery.rs` with tests in `tests/recovery_key.rs`. Deriving the wrap key from the key and the store id, and wrapping and unwrapping the data key in the `recovery` slot, move to T149, which builds `key_slots` (FOUND-12). T149 reads the key through the crate-private `RecoveryKey::secret`.
  ```
- **S3.2** At the end of `docs/decisions/PLAN-29.md`, after its last line, add one blank line and then the EXACT line. Change nothing else.

  EXACT:
  ```
  - **Implementation note 2026-11-30 (orchestrator, reversible until the first key is shown; T050):** the 78 digits are the key read as one big-endian 256-bit number, most significant digit first; reading back refuses a number of 2^256 or more. Spaces and hyphens may be typed between digits. The key ID is HKDF-SHA-256 of the key with no salt and the label `meep/recovery-key-id/v1`, its first 8 bytes read as a big-endian number modulo 10^8, zero-padded to 8 digits. Known-answer tests in `crates/meep-storage/tests/recovery_key.rs` fix the format.
  ```
- **S3.3** Commit S3. The message cites 002:T050 and PLAN-29.

## S4. Accept when

- **S4.1** Run from the repo root:
  ```
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && for f in "" plaintext-test-store in-memory-key-store failpoints; do MEEP_ALLOW_TEST_FEATURES=1 cargo clippy -p meep-storage --all-targets ${f:+--features $f} -- -D warnings || exit 1; done \
  && cargo test -p meep-storage --test recovery_key \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
  && for f in plaintext-test-store in-memory-key-store failpoints; do MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --features $f || exit 1; done \
  && grep -c '^- \[x\] T050 ' specs/002-foundation/tasks.md | grep -qx 1 \
  && grep -q 'meep/recovery-key-id/v1' docs/decisions/PLAN-29.md \
  && test "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-storage/src/lib.rs crates/meep-storage/src/recovery.rs crates/meep-storage/tests/recovery_key.rs docs/decisions/PLAN-29.md docs/directives/Meep-Directive-ORC_2026-11-30_0037-CT.md specs/002-foundation/tasks.md " \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
  `recovery_key` must report `11 passed; 0 failed`.
- **S4.2 Two-sided:** on `origin/main`, `crates/meep-storage/tests/recovery_key.rs` does not exist and `grep -c 'meep/recovery-key-id/v1' docs/decisions/PLAN-29.md` gives `0`. Report both.
- **Hint H1:** `jq` is missing on the owner's machine, so `check-forbid-unsafe.sh` and `check-release-features.sh` pass there without checking anything; rely on the CI jobs and say so. If the vendored OpenSSL build fails under Git Bash's perl, put Strawberry Perl first on `PATH` or rely on the CI `release-features` job, and say which. Cargo already warns about unused dependencies on `main`; those warnings don't fail `-D warnings`.
- **Stop if** any `recovery_key` test fails on any CI runner, or the expected values differ: the expected values are the specification. Report the failing assertion; don't edit the test.

## S5. Finish

- **S5.1** Push. Open a draft PR titled `Foundation: recovery key format and key ID (002:T050; FR-056, PLAN-29)`. The body lists this directive's IDs with their output, the S1.2 tests-first error, the S4.2 results, the open items O1 to O3 with the owner's answers, and the orchestrator choices above.
- **S5.2** Wait for `all-green`, keeping your turn going and polling every 60 seconds. Then stop and report to the orchestrator. Don't mark the PR ready, and don't merge.

## Out of scope (not this PR)

- Deriving the recovery wrap key, and wrapping or unwrapping the data key in the `recovery` slot (T149, with `keys.rs` from T049).
- Showing the key and its ID to the owner, and the recovery prompt (T051, T052, T152).
- Mapping `FormatError` to owner messages and codes (T152).
