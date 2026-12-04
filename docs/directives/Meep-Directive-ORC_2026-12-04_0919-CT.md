# Meep-Directive-ORC_2026-12-04_0919-CT

| Field | Value |
|---|---|
| Targets | PR #87, its head branch. Addendum to `Meep-Directive-ORC_2026-12-04_0845-CT`. |
| Expected head | `faf4932`. Stop if the PR head differs. |
| Supersedes | In the S1.1 EXACT `crates/meep-storage/tests/record_crypto.rs` of 0845-CT: the four lines from `/// Synthetic inputs only.` to `const SUBKEY_BYTES: [u8; 32] = [9u8; 32];`, and every later use of `KEY_BYTES` and `SUBKEY_BYTES`. Only as changed below. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 0845-CT directive, the same one fixed for key slots by `Meep-Directive-ORC_2026-11-30_0253-CT`. CodeQL (`rust/hard-coded-cryptographic-value`) reports 2 critical alerts on `record_crypto.rs` lines 23 and 24: the literal byte arrays `[7u8; 32]` and `[9u8; 32]` reach a key parameter. They are test keys, not product keys, but the check fails the PR, and dismissing alerts is not the builder's or the orchestrator's call. The fix draws the two test keys at random once per test run. Every test checks the same things as before. `rand` 0.10.4 is already a `meep-storage` dependency, so nothing new is added and `Cargo.lock` does not change.

## Standing rules

The 0845-CT standing rules apply unchanged. Don't dismiss, close or comment on any code-scanning alert. Change no other file.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-04_0919-CT.md`.

## S1. Random test keys

All edits are in `crates/meep-storage/tests/record_crypto.rs`.

- **S1.1** Replace these four lines with the EXACT text:

  ```
  /// Synthetic inputs only.
  const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";
  const KEY_BYTES: [u8; 32] = [7u8; 32];
  const SUBKEY_BYTES: [u8; 32] = [9u8; 32];
  ```

  EXACT:
  ```
  /// Synthetic inputs only. The test keys are drawn at random once per run, so no key is written in
  /// the source (CodeQL `rust/hard-coded-cryptographic-value`).
  const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";
  static TEST_KEYS: std::sync::OnceLock<([u8; 32], [u8; 32])> = std::sync::OnceLock::new();

  /// The record key's bytes, the same for the whole run.
  fn key_bytes() -> [u8; 32] {
      TEST_KEYS.get_or_init(|| (rand::random(), rand::random())).0
  }

  /// The record-wrap subkey's bytes, the same for the whole run.
  fn subkey_bytes() -> [u8; 32] {
      TEST_KEYS.get_or_init(|| (rand::random(), rand::random())).1
  }
  ```
- **S1.2** In the rest of the file, replace every `SUBKEY_BYTES` with `subkey_bytes()` first, and then every remaining `KEY_BYTES` with `key_bytes()`. The order matters, because `SUBKEY_BYTES` contains `KEY_BYTES`. One way: `sed -i -e 's/SUBKEY_BYTES/subkey_bytes()/g' -e 's/\bKEY_BYTES\b/key_bytes()/g' crates/meep-storage/tests/record_crypto.rs`, run after S1.1.
- **Accept when:**
  ```
  ! grep -n 'KEY_BYTES' crates/meep-storage/tests/record_crypto.rs \
  && ! grep -nE '\[(7|9)u8; 32\]' crates/meep-storage/tests/record_crypto.rs \
  && [ "$(git diff --name-only HEAD -- . ':!docs/directives')" = "crates/meep-storage/tests/record_crypto.rs" ] \
  && cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && cargo test -p meep-storage --test record_crypto \
  && cargo test --workspace \
  && bash .github/scripts/guard.sh
  ```
  `cargo test -p meep-storage --test record_crypto` must show `9 passed`. The workspace must show 259 passed, 0 failed.
- Commit S0 and S1 as one commit citing 002:T056, FR-009 and this directive. No trailers.

## S2. Finish

Push to the PR's branch. Wait for `all-green`, and report the head, the checks and the CodeQL result. The two alerts should close on the new head. If CodeQL raises any alert, stop and report it. Don't mark the PR ready and don't merge it.
