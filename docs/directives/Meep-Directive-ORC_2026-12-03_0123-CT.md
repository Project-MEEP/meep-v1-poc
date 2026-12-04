# Meep-Directive-ORC_2026-12-03_0123-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-alias` from `origin/main`. Wave 4b of spec 002: the parts of T128 and T129 that need no record store. |
| Expected head | `main` with wave 4a merged (PR #84, directive `Meep-Directive-ORC_2026-12-02_2155-CT`), or a later `main` that contains it. Check F1 to F6 first; stop if any is false. |
| Not in this directive | Storing the alias in `records.alias`, the uniqueness check at save (D43), a deleted record's alias resolving to nothing, and the history log writing `record_alias` from an `Alias`. All need the record store and land with T062 (4d). `ports::LogEntry.record_alias` stays `Option<String>`, and the in-memory fake (`testing.rs`) keeps its own stand-in alias source. |
| Standard | STD-02 |

**Owner confirmation:**
- **D41-A (owner, 2026-12-03): the alias alphabet is the 25 symbols `256789BCDFGHJKMNPQRSTVWXZ`.** PLAN-28 (Confirmed) asked for "a 32-symbol vowel-free alphabet", and plan.md asked for "no look-alike characters". Upper-case ASCII has only 31 symbols without vowels (10 digits and 21 consonants), so 32 cannot be met. The chosen set also leaves out Y (it acts as a vowel), L (it looks like 1), and 0, 1, 3 and 4 (they read as O, I or L, E and A). So no alias can spell a word or a name, even in digit-for-letter spelling. This replaces PLAN-28's "32".
- **D42-A (owner, 2026-12-03): an alias is two groups of four symbols joined by a hyphen, upper case,** for example `K7XB-9PMD`. That gives 25^8, about 1.5 × 10^11, aliases. PLAN-28 said "two groups of three or four", and plan.md's example `K7X-4PM` is three and three.

Everything else is in the spec as written: random (FR-048, LOG-01 item 5), never derived from content (PLAN-28 rejected hashing the id), assigned at creation. Drawing uses `rand::random_range`, the thread generator seeded from the operating system, which meep-storage already uses for its keys. The read-back is exact because the store writes only what `Alias::new` makes.

No new crate: `rand` 0.10.4 is already a meep-core dependency and `proptest` 1.12.0 a dev-dependency, so `Cargo.lock` does not change.

## Standing rules

As in 2155-CT:
- Copy EXACT blocks byte for byte. Tests are committed before the code.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs.
- Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on PATH) applies.
- PL-31 for `crates/meep-storage/src`. This directive does not touch `meep-storage`.
- Add no dependency. Don't change `crates/meep-web/src/main.rs` (D34-A).
- A failing proptest run writes `crates/meep-core/tests/alias.proptest-regressions`. Delete it after every mutant run, and never commit it.
- No trailers. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. `origin/main` contains wave 4a: `docs/directives/Meep-Directive-ORC_2026-12-02_2155-CT.md` and `crates/meep-core/src/envelope.rs` both exist.
- F2. Neither `crates/meep-core/src/alias.rs` nor `crates/meep-core/tests/alias.rs` exists.
- F3. `crates/meep-core/src/lib.rs` has the line `pub mod address;` once and no line `pub mod alias;`.
- F4. `crates/meep-core/Cargo.toml` has `rand = "0.10.4"` under `[dependencies]` and `proptest = "1.12.0"` under `[dev-dependencies]`.
- F5. In `specs/002-foundation/tasks.md`, the lines starting `- [ ] T128 [P] Write failing tests in `crates/meep-core/tests/alias.rs`` and `- [ ] T129 Implement alias generation in `crates/meep-core/src/alias.rs`` each occur once.
- F6. `grep -rn 'meep_core::alias' crates tests` prints nothing.

---

## S0. Record

- **S0.1** Create branch `feat/002-alias` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-03_0123-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-12-03_0123-CT.md && bash .github/scripts/guard.sh`

## S1. Tests first (T128's store-free parts; FR-048, LOG-01 item 5, PLAN-28, R8)

- **S1.1** Create `crates/meep-core/tests/alias.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The record alias (spec 002 T128, the parts that need no record store; FR-048, LOG-01 item 5,
  //! PLAN-28, R8). data-model.md records.alias. That the alias is stored in `records.alias`, is
  //! unique among records at save, and resolves to nothing after `delete` is tested with the record
  //! store (T129, T062).

  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use meep_core::alias::{ALPHABET, Alias, GROUP_LEN};
  use proptest::prelude::*;
  use std::collections::HashSet;

  /// The alphabet the owner chose (D41), in its order.
  const CHOSEN: &str = "256789BCDFGHJKMNPQRSTVWXZ";

  /// Vowels, including Y, and the characters that read as a vowel or as L: none is in the alphabet,
  /// so an alias cannot spell a word or look like a name (PLAN-28).
  const BANNED: &str = "AEIOUY0134L";

  /// Every word of the synthetic fixtures: spec 001's five names and tests/fixtures/records.json.
  const FIXTURE_WORDS: [&str; 17] = [
      "Jordan",
      "Lee",
      "Rivera",
      "Okafor",
      "Pak",
      "María",
      "José",
      "García",
      "López",
      "Alpha",
      "Meep",
      "Personal",
      "Identity",
      "Names",
      "Notes",
      "Sample",
      "synthetic",
  ];

  /// How many aliases the sampling tests draw.
  const DRAWS: usize = 20_000;

  /// The alphabet is the chosen one: upper-case ASCII, no symbol twice, none of the banned ones.
  #[test]
  fn the_alphabet_is_the_chosen_one() {
      assert_eq!(ALPHABET, CHOSEN);
      let symbols: HashSet<char> = ALPHABET.chars().collect();
      assert_eq!(symbols.len(), ALPHABET.len());
      for c in ALPHABET.chars() {
          assert!(c.is_ascii_uppercase() || c.is_ascii_digit(), "{c}");
          assert!(!BANNED.contains(c), "{c}");
      }
  }

  /// An alias is two groups of `GROUP_LEN` alphabet symbols joined by one hyphen (D42).
  #[test]
  fn an_alias_is_two_groups_from_the_alphabet() {
      assert_eq!(GROUP_LEN, 4);
      for _ in 0..DRAWS {
          let alias = Alias::new();
          let (first, second) = alias.as_str().split_once('-').unwrap();
          assert_eq!(first.len(), GROUP_LEN, "{alias}");
          assert_eq!(second.len(), GROUP_LEN, "{alias}");
          assert!(
              first
                  .chars()
                  .chain(second.chars())
                  .all(|c| ALPHABET.contains(c)),
              "{alias}"
          );
      }
  }

  /// No fixture word can appear in an alias: each has a letter the alphabet leaves out, and none
  /// appears in any drawn alias, in any case.
  #[test]
  fn no_alias_contains_a_fixture_word() {
      for word in FIXTURE_WORDS {
          let upper = word.to_uppercase();
          assert!(upper.chars().any(|c| !ALPHABET.contains(c)), "{word}");
      }
      for _ in 0..DRAWS {
          let alias = Alias::new();
          for word in FIXTURE_WORDS {
              assert!(
                  !alias.as_str().contains(&word.to_uppercase()),
                  "{alias} {word}"
              );
          }
      }
  }

  /// Aliases are random: thousands of draws are almost all different, so two records with
  /// identical content get different aliases, and every symbol turns up in every position. With
  /// 25^8 possible aliases, 20,000 draws repeat one about once in 760 runs, and three repeats in one
  /// run happen less than once in a billion; the store's check at save handles repeats (T129).
  #[test]
  fn aliases_are_random() {
      let mut seen = HashSet::new();
      let mut by_position = vec![HashSet::new(); 2 * GROUP_LEN + 1];
      for _ in 0..DRAWS {
          let alias = Alias::new();
          for (i, c) in alias.as_str().chars().enumerate() {
              by_position[i].insert(c);
          }
          seen.insert(alias);
      }
      assert!(
          seen.len() >= DRAWS - 2,
          "{} different in {DRAWS}",
          seen.len()
      );
      for (i, symbols) in by_position.iter().enumerate() {
          let expected = if i == GROUP_LEN { 1 } else { ALPHABET.len() };
          assert_eq!(symbols.len(), expected, "position {i}");
      }
  }

  /// A new alias reads back from its stored text as itself.
  #[test]
  fn a_new_alias_reads_back_as_itself() {
      for _ in 0..1_000 {
          let alias = Alias::new();
          assert_eq!(Alias::from_stored(alias.as_str()), Some(alias.clone()));
          assert_eq!(alias.to_string(), alias.as_str());
      }
  }

  proptest! {
      /// Any text in the alias shape is an alias, and reads back unchanged.
      #[test]
      fn text_in_the_shape_is_an_alias(text in "[256789BCDFGHJKMNPQRSTVWXZ]{4}-[256789BCDFGHJKMNPQRSTVWXZ]{4}") {
          prop_assert_eq!(Alias::from_stored(&text).map(|a| a.as_str().to_string()), Some(text));
      }

      /// Text outside the shape is not an alias.
      #[test]
      fn other_text_is_not_an_alias(text in "\\PC{0,12}") {
          let in_shape = text.len() == 2 * GROUP_LEN + 1
              && text.chars().enumerate().all(|(i, c)| {
                  if i == GROUP_LEN { c == '-' } else { ALPHABET.contains(c) }
              });
          prop_assert_eq!(Alias::from_stored(&text).is_some(), in_shape);
      }

      /// The match is exact: the store writes only upper case, so an alias with a letter in it is
      /// not an alias once lower-cased.
      #[test]
      fn lower_case_is_not_an_alias(text in "[256789BCDFGHJKMNPQRSTVWXZ]{4}-[256789BCDFGHJKMNPQRSTVWXZ]{4}") {
          let lower = text.to_ascii_lowercase();
          prop_assert_eq!(Alias::from_stored(&lower).is_some(), lower == text);
      }
  }
  ```
- **S1.2** Commit S1.1 as one commit citing 002:T128, FR-048, LOG-01, PLAN-28, D41, D42 and this directive. No trailers.
- **S1.3** Two-sided, first side. On that commit run `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-core --test alias` (hint H1). It must not compile, and it must give exactly one error: `error[E0432]: unresolved import `meep_core::alias``. Report that line.

## S2. The alias (T129's generation part; FR-048, PLAN-28, D41, D42)

- **S2.1** Create `crates/meep-core/src/alias.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The record alias (spec 002 T129, the part that needs no record store; FR-048, LOG-01 item 5,
  //! PLAN-28, R8): a short random name the logs use instead of a record's id or content.
  //! data-model.md records.alias. It is drawn from the operating system-seeded secure generator,
  //! never derived from anything, and its alphabet has no vowels and nothing that reads as one, so
  //! an alias cannot spell a word or look like a name. The store keeps it in `records.alias` and
  //! checks it is unique at save (T129, T062).

  use std::fmt;

  /// The alias alphabet (D41): digits and consonants, without vowels, Y, L, or the digits that
  /// read as a vowel or as L (0, 1, 3, 4).
  pub const ALPHABET: &str = "256789BCDFGHJKMNPQRSTVWXZ";

  /// Symbols in each of the alias's two groups (D42).
  pub const GROUP_LEN: usize = 4;

  /// The text length of an alias: two groups and the hyphen between them.
  const LEN: usize = 2 * GROUP_LEN + 1;

  /// A record alias, for example `K7XB-9PMD`.
  #[derive(Debug, Clone, PartialEq, Eq, Hash)]
  pub struct Alias(String);

  impl Alias {
      /// A new random alias: each symbol drawn uniformly from `ALPHABET`.
      #[allow(clippy::new_without_default)]
      pub fn new() -> Alias {
          let symbols = ALPHABET.as_bytes();
          let text = (0..LEN)
              .map(|i| {
                  if i == GROUP_LEN {
                      '-'
                  } else {
                      char::from(symbols[rand::random_range(0..symbols.len())])
                  }
              })
              .collect();
          Alias(text)
      }

      /// The alias kept as `text` in `records.alias`, or `None` if `text` is not in the alias
      /// shape. The match is exact, since the store writes only what `new` makes.
      pub fn from_stored(text: &str) -> Option<Alias> {
          let in_shape = text.len() == LEN
              && text.chars().enumerate().all(|(i, c)| {
                  if i == GROUP_LEN {
                      c == '-'
                  } else {
                      ALPHABET.contains(c)
                  }
              });
          in_shape.then(|| Alias(text.to_string()))
      }

      /// The text kept in `records.alias`.
      pub fn as_str(&self) -> &str {
          &self.0
      }
  }

  impl fmt::Display for Alias {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str(&self.0)
      }
  }
  ```
- **S2.2** In `crates/meep-core/src/lib.rs`, directly after the line `pub mod address;`, insert the EXACT line.

  EXACT:
  ```
  pub mod alias;
  ```
- **S2.3** Second side: `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-core --test alias` gives `test result: ok. 8 passed; 0 failed`. Report that line.
- **S2.4** Mutants, none committed. For each one, make the one change in `crates/meep-core/src/alias.rs` and run S2.3's command. Report the failing test names and their `left`/`right` lines or panic message. Then run `git checkout -- crates/meep-core/src/alias.rs` and `rm -f crates/meep-core/tests/alias.proptest-regressions`, and check that `git status --short` prints nothing.
  - **M1** In `from_stored`, replace `ALPHABET.contains(c)` with `ALPHABET.contains(c.to_ascii_uppercase())`. Expected: `lower_case_is_not_an_alias` fails (`left: `true``, `right: `false``).
  - **M2** Replace `"256789BCDFGHJKMNPQRSTVWXZ"` in `ALPHABET` with `"256789BCDFGHJKLMNPQRSTVWXZ"` (L added). Expected: `the_alphabet_is_the_chosen_one` fails.
  - **M3** In `new`, replace `symbols[rand::random_range(0..symbols.len())]` with `symbols[0]`. Expected: `aliases_are_random` fails (`1 different in 20000`).
  - **M4** In `new`, replace `rand::random_range(0..symbols.len())` with `rand::random_range(0..symbols.len() - 1)`. Expected: `aliases_are_random` fails (`left: 24`, `right: 25`).
  - **M5** Replace `pub const GROUP_LEN: usize = 4;` with `pub const GROUP_LEN: usize = 3;`. Expected: `an_alias_is_two_groups_from_the_alphabet` and `text_in_the_shape_is_an_alias` fail. `aliases_are_random` may fail as well, because three-and-three aliases repeat often in 20,000 draws.
- Commit S2.1 and S2.2 as one commit citing 002:T129, FR-048, PLAN-28, D41, D42 and this directive. No trailers.

## S3. Tasks (T128 and T129 noted, neither ticked)

- **S3.1** In `specs/002-foundation/tasks.md`, directly after the line starting `- [ ] T128 [P] Write failing tests in `crates/meep-core/tests/alias.rs``, insert the EXACT line. Leave T128 unticked.

  EXACT:
  ```
    - **Note 2026-12-03 (orchestrator, reversible):** the parts that need no record store are tested in `crates/meep-core/tests/alias.rs` (directive `Meep-Directive-ORC_2026-12-03_0123-CT`): random, only from the alphabet (D41), two groups of four (D42), no fixture word, exact read-back. Stored in `records.alias`, unique at save, and resolving to nothing after `delete` need the record store and land with T062.
  ```
- **S3.2** In the same file, directly after the line starting `- [ ] T129 Implement alias generation in `crates/meep-core/src/alias.rs``, insert the EXACT line. Leave T129 unticked.

  EXACT:
  ```
    - **Note 2026-12-03 (orchestrator, reversible):** generation is done: `meep_core::alias::Alias` (`new`, `from_stored`, `as_str`), the alphabet `256789BCDFGHJKMNPQRSTVWXZ` (D41) and two groups of four joined by a hyphen (D42). Storing it in `records.alias`, the uniqueness check at save (D43) and the history log's `record_alias` land with T062.
  ```
- Commit S3 as one commit citing 002:T128, T129 and this directive. No trailers.

## S4. Accept when (the final tree)

```
test -f crates/meep-core/src/alias.rs \
&& [ "$(grep -c '^pub mod alias;$' crates/meep-core/src/lib.rs)" = 1 ] \
&& [ "$(grep -c '^- \[ \] T128 ' specs/002-foundation/tasks.md)" = 1 ] \
&& [ "$(grep -c '^- \[ \] T129 ' specs/002-foundation/tasks.md)" = 1 ] \
&& git diff --quiet origin/main -- Cargo.lock crates/meep-core/Cargo.toml crates/meep-core/src/ports.rs crates/meep-core/src/testing.rs crates/meep-storage crates/meep-web crates/meep-backup tests \
&& [ -z "$(git status --short)" ] \
&& cargo fmt --all --check \
&& cargo clippy --workspace --all-targets -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

The orchestrator's dry run on the 4a tree (`f266c75`):
- S1.3 gave the one `E0432` error as quoted.
- S2.3 gave 8 passed.
- M1 to M5 each failed as expected (M5 also failed `aliases_are_random`, with `19995 different in 20000`). The tree was clean after each one once the regressions file was deleted.
- S4: `cargo test --workspace` gave 250 passed, 0 failed (242 before, plus 8). The acceptance run gave 8 scenarios and 41 steps passed. fmt, clippy, every `check-*.sh` and `guard.sh` were clean. `Cargo.lock` was unchanged.

`cargo clippy` also prints the existing `unused dependency` manifest warnings for `meep-backup` and `meep-web`. They are not errors, and this directive leaves them alone. If jq is missing locally, `check-forbid-unsafe.sh` and `check-release-features.sh` may prove little. Report that and rely on CI.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the S1.3 line, the S2.3 pass line, the M1 to M5 failure lines and the S4 output;
   - D41-A and D42-A as the owner's answers, and that D41-A replaces PLAN-28's "32-symbol" alphabet;
   - that T128 and T129 stay open until T062 (storage, uniqueness at save, delete);
   - that no dependency was added.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code. Report it and leave the rerun to the orchestrator.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
