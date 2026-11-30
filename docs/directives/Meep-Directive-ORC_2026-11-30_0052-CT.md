# Meep-Directive-ORC_2026-11-30_0052-CT

| Field | Value |
|---|---|
| Targets | Branch `feat/002-recovery-key` (not yet pushed). Addendum to `Meep-Directive-ORC_2026-11-30_0037-CT`. |
| Expected head | `86b056c`, the builder's local S3 commit. Stop if the branch head differs. |
| Supersedes | In the S2.1 EXACT `crates/meep-storage/src/recovery.rs` of 0037: the body of `KeyId::stored` and the body of `impl fmt::Display for KeyId`, only as changed below. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 0037 directive. Its EXACT `recovery.rs` uses `format!` (in `KeyId::stored`) and `write!` (in `KeyId`'s `Display`). `.github/scripts/check-sec05.sh` check 5 refuses any formatting macro in `crates/meep-storage/src` outside the one D11-marked statement, and allows exactly one marker. The 0037 prototype's check run missed this. The behaviour is unchanged: `stored()` gives 8 zero-padded digits, and `Display` gives two groups of 4 joined by one space. The S1 tests are unchanged.

## Standing rules

The 0037 standing rules apply unchanged.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_0052-CT.md`.

## S1. Digits without formatting macros

- **S1.1** In `crates/meep-storage/src/recovery.rs`, replace the whole `pub fn stored(&self) -> String { ... }` function inside `impl KeyId` (its doc comment stays) and the whole `impl fmt::Display for KeyId { ... }` block with the EXACT text. Keep the doc comment line `/// The form kept in the `recovery` slot: 8 digits, no space.` above `pub fn stored`, and keep the closing `}` of `impl KeyId`. Change nothing else.

  EXACT:
  ```
      pub fn stored(&self) -> String {
          // Digits built by arithmetic, not a formatting macro: SEC-05 check 5 allows no
          // formatting macro in this crate outside the one D11 statement.
          let mut digits = ['0'; 8];
          let mut rest = self.0;
          for slot in digits.iter_mut().rev() {
              let digit = u8::try_from(rest % 10).unwrap_or(0);
              *slot = char::from(b'0' + digit);
              rest /= 10;
          }
          digits.iter().collect()
      }
  }

  impl fmt::Display for KeyId {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          let stored = self.stored();
          let (first, second) = stored.split_at(4);
          f.write_str(first)?;
          f.write_str(" ")?;
          f.write_str(second)
      }
  }
  ```
- **Accept when:**
  ```
  ! grep -nE 'format!|write!' crates/meep-storage/src/recovery.rs \
  && bash .github/scripts/check-sec05.sh \
  && cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test recovery_key \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
- **Two-sided:** on `86b056c`, before this step, `check-sec05.sh` fails on `recovery.rs` lines 158 and 164. Report that line as well as the passing run.
- **Hint H1:** as in 0037.
- Commit S0 and S1 as one commit citing 002:T050, SEC-05 and this directive. No trailers.

## S2. Finish

Go on with 0037 S5 (push, draft PR, wait for `all-green`, report). In the PR body, list this addendum's IDs with their output next to 0037's. Record the owner's answers to O1–O3 as the dispatch prompt gave them.
