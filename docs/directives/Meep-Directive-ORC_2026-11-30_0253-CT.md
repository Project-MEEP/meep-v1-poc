# Meep-Directive-ORC_2026-11-30_0253-CT

| Field | Value |
|---|---|
| Targets | PR #71, branch `feat/002-key-slots`. Addendum to `Meep-Directive-ORC_2026-11-30_0213-CT`. |
| Expected head | `64b0800`. Stop if the PR head differs. |
| Supersedes | In the S2 EXACT `crates/meep-storage/src/slots.rs` of 0213, inside the unit test `replacing_a_slot_rewraps_the_data_key_and_leaves_the_database_unchanged`, four lines, only as changed below. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 0213 directive. CodeQL (`rust/hard-coded-cryptographic-value`) reports 3 critical alerts at `slots.rs` lines 405, 421 and 424. In that test the literal byte arrays `[0x3C; 32]` and `[0xC3; 32]` reach `open`'s and `replace`'s wrapping-key parameter. They are test keys, not product keys, but the check fails the PR, and dismissing alerts is not the builder's or the orchestrator's call. The fix makes the two test keys random. The test still checks the same things, and `assert_ne!` guards against the two random keys being equal.

## Standing rules

The 0213 standing rules apply unchanged. Don't dismiss, close or comment on any code-scanning alert.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_0253-CT.md`.

## S1. Random test keys

All edits are in `crates/meep-storage/src/slots.rs`, inside the test `replacing_a_slot_rewraps_the_data_key_and_leaves_the_database_unchanged`. Change nothing else.

- **S1.1** Replace the line

  ```
          let old = KeychainKey::from_bytes([0xC3; 32]);
  ```

  with the EXACT text:

  EXACT:
  ```
          // Random test keys: CodeQL flags a hard-coded value that reaches a key parameter.
          let old_bytes: [u8; 32] = rand::random();
          let new_bytes: [u8; 32] = rand::random();
          assert_ne!(old_bytes, new_bytes);
          let old = KeychainKey::from_bytes(old_bytes);
  ```
- **S1.2** In the `replace(` call of that test, replace the argument line `            &[0x3C; 32],` with the EXACT line:

  EXACT:
  ```
              &new_bytes,
  ```
- **S1.3** Replace the line `        let opened = open(&store_id, new_slot, &[0x3C; 32]).unwrap();` with the EXACT line:

  EXACT:
  ```
          let opened = open(&store_id, new_slot, &new_bytes).unwrap();
  ```
- **S1.4** Replace the line `            open(&store_id, new_slot, &[0xC3; 32]),` with the EXACT line:

  EXACT:
  ```
              open(&store_id, new_slot, &old_bytes),
  ```
- **Accept when:**
  ```
  ! grep -nE '\[0x(3C|C3); 32\]' crates/meep-storage/src/slots.rs \
  && cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --lib slots \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-storage --test key_slots \
  && MEEP_ALLOW_TEST_FEATURES=1 cargo test --workspace \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
- **Hint H1:** as in 0213.
- Commit S0 and S1 as one commit citing 002:T149 and this directive. No trailers.

## S2. Finish

- **S2.1** Push. In one body save, add this addendum's IDs with their output to the PR body.
- **S2.2** Wait for `all-green` and the `CodeQL` check on the latest run, keeping your turn going and polling every 60 seconds. Report the new head and whether `CodeQL` passed. If CodeQL still reports an alert, stop and report its rule, file and line. Don't dismiss it.
