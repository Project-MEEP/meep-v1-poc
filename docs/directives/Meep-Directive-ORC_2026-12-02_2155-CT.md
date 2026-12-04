# Meep-Directive-ORC_2026-12-02_2155-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-envelope` from `origin/main`. Wave 4a of spec 002: T060 and the envelope part of T055. |
| Expected head | `main` at `d92bf8d`, the 3d-2 merge (PR #82, directive `Meep-Directive-ORC_2026-12-01_1225-CT`), or a later `main` that contains it. Check F1 to F7 first; stop if any is false. |
| Not in this directive | The saved-record part of T055 (every record the store saves carries the whole envelope, with the store's one account ID). It needs the record store and lands with T062. |
| Standard | STD-02 |

**Owner confirmation:** none needed. Everything here is in the spec as written:
- T060 names `crates/meep-core/src/envelope.rs`, and plan.md's layout lists `envelope.rs` in meep-core. T019 (PR for the ports) put `Envelope` and `Provenance` in `ports.rs`. This directive moves both into `envelope.rs` unchanged and has `ports` re-export them, so no caller changes (`fragment.rs`, `testing.rs`, the fakes and spec 001 keep the `meep_core::ports` path).
- data-model.md records.provenance is "text from a small set: entered, imported, restored", and records.authority is "always the value `none`". This directive adds that text: `AUTHORITY`, `Provenance::ALL`, `Provenance::as_str` and `Provenance::from_stored` (exact match, since the store writes only these words).
- FR-007: the display label "Alpha" is never an account ID. `AccountId` parsing (T019) already refuses it; a test now says so.

No new crate: `proptest` 1.12.0 is already a meep-core dev-dependency (`detail_props.rs`), so `Cargo.lock` does not change.

## Standing rules

As in 1225-CT:
- Copy EXACT blocks byte for byte. Tests are committed before the code.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs.
- Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on PATH) applies.
- No formatting macro, `concat!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker (PL-31). This directive does not touch `meep-storage`.
- Add no dependency. Don't change `crates/meep-web/src/main.rs` (D34-A).
- A failing proptest run writes `crates/meep-core/tests/envelope.proptest-regressions`. Delete it after every mutant run, and never commit it.
- No trailers. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. `origin/main` is `d92bf8d` or contains it, and `docs/directives/Meep-Directive-ORC_2026-12-01_1225-CT.md` exists.
- F2. Neither `crates/meep-core/src/envelope.rs` nor `crates/meep-core/tests/envelope.rs` exists.
- F3. `crates/meep-core/src/ports.rs` has each of these lines exactly once:
  - `use crate::ids::{AccountId, RecordId};`
  - `/// Where a record came from (data-model.md records.provenance, PLAN-24).`
  - `pub struct Envelope {`
  - `impl Envelope {`
  - `/// A record as read back: its envelope and its decrypted content.`

  `grep -c 'AccountId' crates/meep-core/src/ports.rs` prints `2` (the import and `pub account_id: AccountId,`). Between the `/// Where a record came from` line and the `/// A record as read back` line there is exactly this text: `pub enum Provenance { Entered, Imported, Restored }` with its derive, the `/// The standard outer wrapper` doc comment, `pub struct Envelope { ... }` with its derive, `impl Envelope { ... }` with `fn authority`, and one blank line.
- F4. `crates/meep-core/src/lib.rs` has the line `pub mod detail;` once and no line `pub mod envelope;`.
- F5. `crates/meep-core/Cargo.toml` has `proptest = "1.12.0"` under `[dev-dependencies]`.
- F6. In `specs/002-foundation/tasks.md`, the lines starting `- [ ] T055 [P] [US2] Write failing tests in `crates/meep-storage/tests/envelope.rs`` and `- [ ] T060 [US2] Implement the envelope in `crates/meep-core/src/envelope.rs`` each occur once.
- F7. `tests/fixtures/records.json` contains `Alpha.Meep.Personal.Identity.Names` and `Alpha.Meep.Personal.Notes.Sample`.

---

## S0. Record

- **S0.1** Create branch `feat/002-envelope` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-02_2155-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-12-02_2155-CT.md && bash .github/scripts/guard.sh`

## S1. Tests first (T060, T055's envelope rules; FR-006, FR-007, R9)

- **S1.1** Create `crates/meep-core/tests/envelope.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The record envelope (spec 002 T060, and T055's rules for the envelope itself; FR-006, FR-007,
  //! R9). data-model.md records.id, records.address, records.provenance, records.authority,
  //! records.created_at, records.updated_at. That every saved record carries it, with the store's
  //! one account ID, is `crates/meep-storage/tests/envelope.rs`, with the record store (T055, T062).

  #![allow(clippy::unwrap_used, clippy::expect_used)]

  use meep_core::address::Address;
  use meep_core::envelope::{AUTHORITY, Envelope, Provenance};
  use meep_core::ids::{AccountId, RecordId};
  use proptest::prelude::*;
  use time::OffsetDateTime;

  /// The synthetic fixture addresses (tests/fixtures/records.json).
  const ADDRESSES: [&str; 2] = [
      "Alpha.Meep.Personal.Identity.Names",
      "Alpha.Meep.Personal.Notes.Sample",
  ];

  /// The provenance texts data-model.md allows, in its order.
  const STORED: [&str; 3] = ["entered", "imported", "restored"];

  /// The last second of the year 9999, the latest time `time` represents by default.
  const LATEST: i64 = 253_402_300_799;

  fn envelope(provenance: Provenance, address: &str, created: i64, changed: i64) -> Envelope {
      Envelope {
          id: RecordId::new(),
          account_id: AccountId::new(),
          address: Address::parse(address).unwrap(),
          provenance,
          created_at: OffsetDateTime::from_unix_timestamp(created).unwrap(),
          updated_at: OffsetDateTime::from_unix_timestamp(changed).unwrap(),
      }
  }

  /// `records.authority` holds this text on every record (FR-006).
  #[test]
  fn the_authority_text_is_none() {
      assert_eq!(AUTHORITY, "none");
  }

  /// The provenance texts are exactly data-model.md's set, and each reads back as itself.
  #[test]
  fn provenance_text_is_the_data_model_set() {
      let texts: Vec<&str> = Provenance::ALL.iter().map(|p| p.as_str()).collect();
      assert_eq!(texts, STORED);
      for provenance in Provenance::ALL {
          assert_eq!(
              Provenance::from_stored(provenance.as_str()),
              Some(provenance)
          );
      }
  }

  /// Features keep using the ports path; it names the same types.
  #[test]
  fn the_ports_envelope_is_this_envelope() {
      let envelope: meep_core::ports::Envelope = envelope(Provenance::Entered, ADDRESSES[0], 0, 0);
      let provenance: meep_core::ports::Provenance = envelope.provenance;
      assert_eq!(provenance, Provenance::Entered);
  }

  /// The display label "Alpha" is never an account ID, and each new account ID is random (FR-007).
  #[test]
  fn the_label_alpha_is_not_an_account_id() {
      assert!("Alpha".parse::<AccountId>().is_err());
      assert_ne!(AccountId::new(), AccountId::new());
  }

  proptest! {
      /// Whatever its other fields, an envelope says Meep claims no authority over the record,
      /// and its provenance stores as one of the three words (FR-006).
      #[test]
      fn every_envelope_claims_no_authority(
          p in 0..Provenance::ALL.len(),
          a in 0..ADDRESSES.len(),
          created in 0..=LATEST,
          changed in 0..=LATEST,
      ) {
          let envelope = envelope(Provenance::ALL[p], ADDRESSES[a], created, changed);
          prop_assert_eq!(envelope.authority(), "none");
          prop_assert_eq!(envelope.provenance.as_str(), STORED[p]);
      }

      /// Only the three words are a provenance; any other text is not.
      #[test]
      fn only_the_three_words_are_a_provenance(text in "\\PC{0,12}") {
          prop_assert_eq!(
              Provenance::from_stored(&text).is_some(),
              STORED.contains(&text.as_str())
          );
      }

      /// The match is exact: the store writes only the lower-case words.
      #[test]
      fn a_changed_case_is_not_a_provenance(p in 0..STORED.len(), first in any::<bool>()) {
          let word = STORED[p];
          let changed = if first {
              let mut chars = word.chars();
              let head = chars.next().unwrap().to_ascii_uppercase();
              std::iter::once(head).chain(chars).collect::<String>()
          } else {
              word.to_ascii_uppercase()
          };
          prop_assert_eq!(Provenance::from_stored(&changed), None);
      }
  }
  ```
- **S1.2** Commit S1.1 as one commit citing 002:T055, T060, FR-006, FR-007 and this directive. No trailers.
- **S1.3** Two-sided, first side. On that commit run `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-core --test envelope` (hint H1). It must not compile, with exactly one error: `error[E0432]: unresolved import `meep_core::envelope``. Report that line.

## S2. The envelope (T060; FR-006, FR-007)

- **S2.1** Create `crates/meep-core/src/envelope.rs` with exactly the EXACT text.

  EXACT:
  ```
  //! The record envelope (spec 002 T060; FR-006, FR-007, R9): the standard outer wrapper every
  //! record carries. data-model.md records.id, records.address, records.provenance,
  //! records.authority, records.created_at and records.updated_at; the account ID is
  //! store_header.account_id. `ports` re-exports these types, so features keep using
  //! `meep_core::ports::Envelope`.

  use crate::address::Address;
  use crate::ids::{AccountId, RecordId};
  use time::OffsetDateTime;

  /// The text of `records.authority` on every record: Meep claims no authority over the content
  /// (FR-006).
  pub const AUTHORITY: &str = "none";

  /// Where a record came from (data-model.md records.provenance, PLAN-24).
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum Provenance {
      Entered,
      Imported,
      Restored,
  }

  impl Provenance {
      /// Every provenance, in data-model.md's order.
      pub const ALL: [Provenance; 3] = [
          Provenance::Entered,
          Provenance::Imported,
          Provenance::Restored,
      ];

      /// The text kept in `records.provenance`.
      pub const fn as_str(self) -> &'static str {
          match self {
              Provenance::Entered => "entered",
              Provenance::Imported => "imported",
              Provenance::Restored => "restored",
          }
      }

      /// The provenance kept as `text` in `records.provenance`, or `None` for any other text. The
      /// match is exact, since the store writes only `as_str`'s text.
      pub fn from_stored(text: &str) -> Option<Provenance> {
          Provenance::ALL.into_iter().find(|p| p.as_str() == text)
      }
  }

  /// The standard outer wrapper of every record (FR-006). Meep claims no authority over the
  /// content, so `authority` is always `none`.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct Envelope {
      pub id: RecordId,
      pub account_id: AccountId,
      pub address: Address,
      pub provenance: Provenance,
      pub created_at: OffsetDateTime,
      pub updated_at: OffsetDateTime,
  }

  impl Envelope {
      /// The statement that Meep claims no authority over the record (FR-006): always `none`.
      pub fn authority(&self) -> &'static str {
          AUTHORITY
      }
  }
  ```
- **S2.2** In `crates/meep-core/src/lib.rs`, directly after the line `pub mod detail;`, insert the EXACT line.

  EXACT:
  ```
  pub mod envelope;
  ```
- **S2.3** In `crates/meep-core/src/ports.rs`, replace the line `use crate::ids::{AccountId, RecordId};` with the EXACT line.

  EXACT:
  ```
  use crate::ids::RecordId;
  ```
- **S2.4** In the same file, replace everything from the line `/// Where a record came from (data-model.md records.provenance, PLAN-24).` up to and including the closing `}` of `impl Envelope { ... }` (the F3 text, without the blank line after it) with the EXACT text. Keep the blank line and the `/// A record as read back` line after it. Change nothing else.

  EXACT:
  ```
  /// The record envelope and its provenance live in `envelope` (T060); features keep this path.
  pub use crate::envelope::{Envelope, Provenance};
  ```
- **S2.5** Second side: `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-core --test envelope` gives `test result: ok. 7 passed; 0 failed`. Report that line.
- **S2.6** Mutants, none committed. For each: make the one change in `crates/meep-core/src/envelope.rs`, run S2.5's command, report the failing test names and their `left`/`right` lines, then run `git checkout -- crates/meep-core/src/envelope.rs` and `rm -f crates/meep-core/tests/envelope.proptest-regressions`, and check that `git status --short` prints nothing.
  - **M1** In `from_stored`, replace `p.as_str() == text` with `p.as_str().eq_ignore_ascii_case(text)`. Expected: `a_changed_case_is_not_a_provenance` fails (`left: `Some(Entered)``, `right: `None``).
  - **M2** Replace `pub const AUTHORITY: &str = "none";` with `pub const AUTHORITY: &str = "None";`. Expected: `the_authority_text_is_none` and `every_envelope_claims_no_authority` fail.
  - **M3** Replace `Provenance::Imported => "imported",` with `Provenance::Imported => "import",`. Expected: `provenance_text_is_the_data_model_set` and `every_envelope_claims_no_authority` fail.
- Commit S2.1 to S2.4 as one commit citing 002:T060, FR-006, FR-007, PLAN-24 and this directive. No trailers.

## S3. Tasks (T060 ticked, T055 noted)

- **S3.1** In `specs/002-foundation/tasks.md`, directly after the line starting `- [ ] T055 [P] [US2] Write failing tests in `crates/meep-storage/tests/envelope.rs``, insert the EXACT line. Leave T055 unticked.

  EXACT:
  ```
    - **Note 2026-12-02 (orchestrator, reversible):** the envelope's own rules are tested in `crates/meep-core/tests/envelope.rs` (directive `Meep-Directive-ORC_2026-12-02_2155-CT`): `authority` is always `none`, provenance is one of entered, imported, restored, and the label "Alpha" is not an account ID. The saved-record part (every record the store saves carries the whole envelope, with the store's one account ID) needs the record store and lands with T062.
  ```
- **S3.2** In the same file, on the line starting `- [ ] T060 [US2] Implement the envelope in `crates/meep-core/src/envelope.rs``, change `- [ ] T060` to `- [x] T060`. Change nothing else on the line. Directly after it, insert the EXACT line.

  EXACT:
  ```
    - **Note 2026-12-02 (orchestrator, reversible):** done. `Envelope` and `Provenance` moved from `ports.rs` (T019) to `envelope.rs`, which plan.md's layout names; `ports` re-exports both, so no caller changes. Added `AUTHORITY` (`none`), `Provenance::ALL`, `as_str` and `from_stored` for the text kept in records.provenance (exact match).
  ```
- Commit S3 as one commit citing 002:T055, T060 and this directive. No trailers.

## S4. Accept when (the final tree)

```
test -f crates/meep-core/src/envelope.rs \
&& [ "$(grep -c '^pub use crate::envelope::{Envelope, Provenance};$' crates/meep-core/src/ports.rs)" = 1 ] \
&& ! grep -q 'pub struct Envelope' crates/meep-core/src/ports.rs \
&& [ "$(grep -c '^- \[x\] T060 ' specs/002-foundation/tasks.md)" = 1 ] \
&& [ "$(grep -c '^- \[ \] T055 ' specs/002-foundation/tasks.md)" = 1 ] \
&& git diff --quiet origin/main -- Cargo.lock crates/meep-core/Cargo.toml crates/meep-storage crates/meep-web crates/meep-backup tests \
&& [ -z "$(git status --short)" ] \
&& cargo fmt --all --check \
&& cargo clippy --workspace --all-targets -- -D warnings \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
&& MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

The orchestrator's dry run on `d92bf8d`:
- S1.3 gave the one `E0432` error as quoted.
- S2.5 gave 7 passed.
- M1, M2 and M3 each failed as expected, and the tree was clean after each once the regressions file was deleted.
- S4: `cargo test --workspace` gave 242 passed, 0 failed (235 before, plus 7). The acceptance run gave 8 scenarios and 41 steps passed. fmt, clippy, every `check-*.sh` and `guard.sh` were clean, and `Cargo.lock` was unchanged.

`cargo clippy` also prints the existing `unused dependency` manifest warnings for `meep-backup` and `meep-web`. They are not errors, and this directive leaves them alone. If jq is missing locally, `check-forbid-unsafe.sh` and `check-release-features.sh` may prove little; report that and rely on CI.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the S1.3 line, the S2.5 pass line, the M1 to M3 failure lines and the S4 output;
   - that `Envelope` and `Provenance` moved unchanged to `envelope.rs` and `ports` re-exports them;
   - that T060 is ticked and T055 stays open until T062 (the saved-record part);
   - that no dependency was added and no owner decision was needed.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
