# Meep-Directive-ORC_2026-11-29_2102-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `spike/002-keyring` off `main`: spec 002 T035 (the `keyring` 4.2.0 backend spike) |
| Expected head | `main` at `302ec3d` (#61 merged). If `main` has moved, run `git diff --name-only 302ec3d origin/main` and continue only if none of the files this directive names changed. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** the owner gave the go for T035 on 2026-11-29 ("go T035/T038"). The spike builds nothing the product uses. It confirms the backends that the Confirmed PLAN-15 already names and records them. It adds no runtime dependency: `keyring-core` 1.1.0, already in `Cargo.lock` under `keyring`, becomes a dev-dependency only.

**Open for the owner (decision D21, asked in the merge ask; this PR doesn't depend on the answer):** on Windows, a `keyring` `v1` entry is written with `Enterprise` persistence, which Windows also makes visible to the same user's logon sessions on other computers (roaming profiles). FR-005 says the store key "stays on the owner's machine".
- **A (orchestrator's recommendation):** T048 writes the keychain entry with `Local` persistence through `keyring_core::Entry::new_with_modifiers`. `keyring-core` 1.1.0 becomes a normal dependency of `meep-storage`. That adds no new crate to `Cargo.lock`.
- **B:** keep the `v1` default (`Enterprise`). This changes nothing on a computer without a roaming profile.
- **C:** drop `keyring` and use `keyring-core` plus the per-platform store crates directly, which `keyring`'s own documentation advises for applications. This is a larger change, and PLAN-15 names `keyring` 4.2.0.

The orchestrator made these reversible choices (H-01); the owner sees them in the merge ask:
- **Where the spike lives.** `crates/meep-storage/tests/keyring_spike.rs`. Every test in it is `#[ignore]`d, so CI compiles it on every platform but never touches a keychain. T046 (`os_keystore.rs`) replaces it and deletes it.
- **Synthetic values only.** The service is `meep-spike-T035`, the user is a fixed synthetic store id, and the secret is 32 bytes of `0x5a`. A drop guard deletes the entry even when an assertion fails.
- **The second test pins today's library behavior.** It checks that the Windows default is `Enterprise` and that `Local` can be requested. If a later `keyring` changes the default, that test says so.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_2102-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green` on the latest run. Then **stop and report to the orchestrator** without marking it ready. While you wait, keep your turn going: poll every 60 seconds for up to 40 minutes, and never end your turn while saying you're waiting.
- After the orchestrator marks the PR ready, handle Codex: fix a finding only if the fix is under 20 lines and has a test; otherwise answer the thread and stop. Every thread must end fixed or answered (CLAUDE.md rule 11). Confirm with the GraphQL `reviewThreads` count and report it. Then send the A6 report.
- **EXACT** blocks land verbatim, written with the Write or Edit tool, never through shell command text.
- Before using any new name, check that it isn't already taken. Pair every test-name check with a `cargo test` run, because `cargo test` passes when no test matches.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing, and on any Stop-if. Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` and no "Generated with" lines (owner D2-A; CI's `commit-identity` job checks this). Synthetic data only.
- No local paths in any file, commit, PR title, PR body or comment; use `<repo>`. CI's guard (SEC-06) scans the PR title and body, and each body edit re-runs CI, so make all body edits in one save.
- Don't install anything. Windows builds are slow (SQLCipher with vendored OpenSSL): use the repository's own `target` folder.
- **Keychain hygiene.** The hand run in S3.2 writes to this computer's Windows Credential Manager. Use only the synthetic values in the EXACT test file. Afterwards, show that no `meep-spike` entry is left, and print only the count. Never print other entries.

## Verified facts (orchestrator, `main` at `302ec3d`, 2026-11-29 21:00 CT)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `Cargo.lock` pins `keyring` 4.2.0 and `keyring-core` 1.1.0. `crates/meep-storage/Cargo.toml` depends on `keyring = "4.2.0"` with default features (`v1`) and has no `[dev-dependencies]` section. No `.rs` file in `crates/` uses `keyring` yet.
- F2. `keyring` 4.2.0's features are `default = ["v1"]`, `v1` and `cli`. `v1` enables `windows-native-keyring-store` (Windows), `apple-native-keyring-store/keychain` (macOS) and `zbus-secret-service-keyring-store` with `crypto-rust` (other Unix). All of these, and `keyring-core`, are licensed MIT OR Apache-2.0 and are already in `Cargo.lock`.
- F3. `keyring::Entry` (the `v1` module) wraps `keyring_core::Entry` in a public `inner` field and takes no modifiers. `keyring_core::Entry::new_with_modifiers(service, user, &HashMap<&str, &str>)` uses the default store that `keyring::Entry::store_status()` sets up. The Windows store accepts the modifier `persistence` with `Session`, `Local` or `Enterprise`, and defaults to `Enterprise`.
- F4. `crates/meep-storage/tests/keyring_spike.rs`, the test names in S1.1 and the heading `## Spike result (T035` don't exist on `main`.
- F5. **Prototype (orchestrator, Windows 11, scratch copy of `302ec3d` with S1 and S2 applied):**
  - `cargo test -p meep-storage --test keyring_spike` gives 0 passed and 2 ignored. With `-- --ignored --test-threads=1` it gives 2 passed.
  - A PowerShell count of `meep-spike` lines in `cmdkey /list` was 0 before and 0 after. The orchestrator checked that the count works: a synthetic `cmdkey /generic` probe counted 1, and 0 after `cmdkey /delete`.
  - `cargo fmt --all --check` is clean. Clippy with `-D warnings` is clean for the workspace and for meep-storage with no features, `failpoints`, `plaintext-test-store` and `in-memory-key-store`.
  - `cargo test --workspace` and the three per-feature meep-storage runs had 0 failures.
  - Every `.github/scripts/check-*.sh` and `guard.sh` exited 0.
  - `Cargo.lock` changes by one line (`keyring-core` added to meep-storage's dependency list).
- F6. **Two-sided:** on `main`, the S3.1 checks fail. The test target `keyring_spike` doesn't exist, PLAN-15 has no spike section, and T035 is unticked.

**Hints to check, not facts:**
- H1. Cargo prints `warning: unused dependency` for `chacha20poly1305`, `hkdf` and `keyring` in meep-storage, and for others in the workspace. These warnings are already there on `main`, come from Cargo rather than clippy, and don't fail `-D warnings`. Report them only if a new one names `keyring-core`.
- H2. On Linux, `windows_writes_enterprise_persistence_unless_told_local` isn't compiled (`#[cfg(windows)]`), so the CI `unit` job should list only one ignored test for `keyring_spike`. Report what the Linux and Windows CI logs show.
- H3. Locally, `check-forbid-unsafe.sh` and `check-release-features.sh` print `jq: command not found` and still say clean, because without `jq` they read nothing. Report that, and rely on the CI `forbid-unsafe` and `release-features` jobs. `check-release-features.sh` also needs a Perl that can build vendored OpenSSL first on `PATH`.

---

## S0. Record

- **S0.1** Create branch `spike/002-keyring` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_2102-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_2102-CT.md && bash .github/scripts/guard.sh`

## S1. The spike test

- **S1.1** Create `crates/meep-storage/tests/keyring_spike.rs` with exactly this content:

  EXACT:
  ```
  //! Spike for 002:T035 (PLAN-15, FR-005): `keyring` 4.2.0 with its default `v1` feature reaches the
  //! operating system's credential store and can store, read and delete a synthetic secret.
  //!
  //! Every test here is ignored by default, so CI never touches a keychain. Run them by hand with
  //! `cargo test -p meep-storage --test keyring_spike -- --ignored --test-threads=1`.
  //! T046 (`os_keystore.rs`) replaces this file and deletes it.

  /// A synthetic service name. No real store uses it.
  const SERVICE: &str = "meep-spike-T035";
  /// A synthetic store id (the real entry is named by store_header.store_id).
  const USER: &str = "00000000-0000-4000-8000-000000000035";
  /// A synthetic 32-byte secret, the size of the keychain slot's wrapping key (FOUND-12).
  const SECRET: [u8; 32] = [0x5a; 32];

  /// Deletes the spike's entry when dropped, so a failed assertion still leaves nothing behind.
  struct Cleanup;

  impl Drop for Cleanup {
      fn drop(&mut self) {
          if let Ok(entry) = keyring::Entry::new(SERVICE, USER) {
              let _ = entry.delete_credential();
          }
      }
  }

  #[test]
  #[ignore = "touches the operating system's credential store; run by hand (T035)"]
  fn the_default_store_stores_reads_and_deletes_a_synthetic_secret() {
      let _cleanup = Cleanup;
      assert!(
          keyring::Entry::store_status().is_ok(),
          "the platform credential store is unavailable"
      );
      let entry = keyring::Entry::new(SERVICE, USER).expect("create the entry");
      entry.set_secret(&SECRET).expect("store the secret");
      assert_eq!(entry.get_secret().expect("read the secret"), SECRET);
      entry.delete_credential().expect("delete the secret");
      assert!(matches!(entry.get_secret(), Err(keyring::Error::NoEntry)));
  }

  #[cfg(windows)]
  #[test]
  #[ignore = "touches the Windows Credential Manager; run by hand (T035)"]
  fn windows_writes_enterprise_persistence_unless_told_local() {
      let _cleanup = Cleanup;
      assert!(keyring::Entry::store_status().is_ok());

      // The default the `v1` entry writes.
      let plain = keyring::Entry::new(SERVICE, USER).expect("create the entry");
      plain.set_secret(&SECRET).expect("store the secret");
      let persistence =
          plain.inner.get_attributes().expect("read the attributes")["persistence"].clone();
      assert_eq!(persistence, "Enterprise");
      plain.delete_credential().expect("delete the secret");

      // The same entry written with local-only persistence through keyring-core.
      let modifiers = std::collections::HashMap::from([("persistence", "Local")]);
      let local = keyring_core::Entry::new_with_modifiers(SERVICE, USER, &modifiers)
          .expect("create the local entry");
      local.set_secret(&SECRET).expect("store the secret");
      assert_eq!(local.get_secret().expect("read the secret"), SECRET);
      let persistence = local.get_attributes().expect("read the attributes")["persistence"].clone();
      assert_eq!(persistence, "Local");
      local.delete_credential().expect("delete the secret");
      assert!(matches!(
          local.get_secret(),
          Err(keyring_core::Error::NoEntry)
      ));
  }
  ```
- **S1.2** In `crates/meep-storage/Cargo.toml`, after the last line (`required-features = ["failpoints"]` of the `crash_child` `[[bin]]`), add one blank line and then exactly these lines:

  EXACT:
  ```
  # The keyring spike reads a credential's persistence through keyring-core (T035, PLAN-15).
  [dev-dependencies]
  keyring-core = "1.1.0"
  ```
  Then run `cargo build -p meep-storage --tests` so `Cargo.lock` updates. The only change to `Cargo.lock` must be the line `"keyring-core",` added to the `meep-storage` dependency list.
- Commit S1 as one commit. The message cites 002:T035, PLAN-15 and FR-005.
- **Stop if:**
  - `Cargo.lock` changes in any other way, for example a new crate or version
  - `cargo deny` (the CI `deps` job) reports anything new
  - either hand-run test in S3.2 fails. Report the output; don't change the assertions.

## S2. The records

- **S2.1** At the end of `docs/decisions/PLAN-15.md`, add one blank line and then exactly this text:

  EXACT:
  ```
  ## Spike result (T035, 2026-11-29)

  Checked against the sources of `keyring` 4.2.0, `keyring-core` 1.1.0 and the three platform store crates, and by `crates/meep-storage/tests/keyring_spike.rs` run by hand on Windows 11.

  - **Features.** `keyring` 4.2.0 is a thin layer over `keyring-core` 1.1.0. Its default feature `v1` picks one store per platform; `cli` links every store and is not needed. Meep keeps the default feature set, so no dependency changes for the backends.
  - **Windows.** `v1` uses `windows-native-keyring-store` 1.1.0: a generic credential in the Windows Credential Manager whose target name is `<user>.<service>`, holding at most 2,560 bytes (the 32-byte wrapping key fits). Verified: a synthetic secret is stored, read and deleted, and no entry is left afterwards.
  - **Windows persistence.** A `v1` entry is written with `Enterprise` persistence, which Windows also makes visible to the same user's logon sessions on other computers (a roaming profile). `Local` persistence keeps the credential on this computer. It needs `keyring_core::Entry::new_with_modifiers` with `persistence` set to `Local`, because a `v1` entry takes no modifiers. Both verified on Windows 11. Which one T048 uses is owner decision D21.
  - **macOS.** `v1` uses `apple-native-keyring-store` 1.0.2 with its `keychain` feature: a generic-password item in the legacy (login) keychain, through `security-framework`. Not run here; T046 runs it in the macOS CI job (T038).
  - **Linux and other Unix.** `v1` uses `zbus-secret-service-keyring-store` 1.0.1 with `crypto-rust`: the Secret Service over the session D-Bus. It needs a running session bus and a Secret Service provider (for example GNOME Keyring or KeePassXC). The store connects when it is created, so without them every entry fails with `NoDefaultStore`. GitHub's Linux runners have neither, which is why T046 is ignored there. The kernel keyutils store is reachable only through `cli`, so it is not used.
  - **Licenses.** All four crates are MIT OR Apache-2.0 and already in `Cargo.lock`, so `cargo deny` sees no new crate. The spike adds `keyring-core` 1.1.0 as a dev-dependency only.
  ```
- **S2.2** In `specs/002-foundation/research.md`, replace four whole lines. Each old line must match exactly once; if one doesn't, stop.
  - The verification-log row that starts `| Operating-system keychain backends |` becomes:

    EXACT:
    ```
    | Operating-system keychain backends | Sources of `keyring` 4.2.0, `keyring-core` 1.1.0 and the platform store crates; `crates/meep-storage/tests/keyring_spike.rs` run by hand on Windows 11 (T035, 2026-11-29) | **Settled.** The default `v1` feature picks the Windows Credential Manager, the macOS legacy keychain and the Secret Service on Linux; no feature change is needed. Verified on Windows: a synthetic secret is stored, read and deleted, and no entry is left. Windows writes `Enterprise` persistence unless an entry asks for `Local` (owner decision D21). Details in PLAN-15. |
    ```
  - The Spike status line that starts `- **Still to confirm in the scaffold:**` becomes:

    EXACT:
    ```
    - **Still to confirm in the scaffold:** the macOS and Linux builds. The `keyring` per-platform backends are settled (T035, PLAN-15).
    ```
  - The D3 line `- **Open**: exact recovery-key encoding and length as shown to the owner; per-platform `keyring` backend features.` becomes:

    EXACT:
    ```
    - **Open**: exact recovery-key encoding and length as shown to the owner. The per-platform `keyring` backends are settled by T035 (PLAN-15).
    ```
  - The remaining-open-items line `2. `keyring` per-platform backend features, (the recovery-key presentation is settled by PLAN-29).` becomes:

    EXACT:
    ```
    2. `keyring` per-platform backend features, (the recovery-key presentation is settled by PLAN-29). Settled by T035 (2026-11-29, PLAN-15); the Windows persistence choice is owner decision D21.
    ```
- **S2.3** In `specs/002-foundation/tasks.md`, tick T035 (`- [ ] T035 ` becomes `- [x] T035 `). Change no other text.
- Commit S2 as one commit, citing 002:T035, PLAN-15 and research.md open item 2.

## S3. Accept when

Run from the repository root. Put the raw output in the PR body, with build lines cut to `Compiling`, `Finished` and test results, and any local path replaced by `<repo>`.

- **S3.1** Names paired with runs, and the records:
  ```
  for t in the_default_store_stores_reads_and_deletes_a_synthetic_secret windows_writes_enterprise_persistence_unless_told_local; do grep -q "fn $t" crates/meep-storage/tests/keyring_spike.rs || { echo "missing $t"; exit 1; }; done \
  && cargo test -p meep-storage --test keyring_spike 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 0 passed; 0 failed; 2 ignored' \
  && grep -q '^## Spike result (T035, 2026-11-29)$' docs/decisions/PLAN-15.md \
  && grep -q '^| Operating-system keychain backends | Sources of `keyring` 4.2.0' specs/002-foundation/research.md \
  && ! grep -q 'per-platform `keyring` backend features\.$' specs/002-foundation/research.md \
  && grep -qE '^- \[x\] T035 ' specs/002-foundation/tasks.md
  ```
- **S3.2** The hand run (Windows only; this is the spike itself). Do it in PowerShell:
  ```
  (cmdkey /list | Select-String -Pattern 'meep-spike' -SimpleMatch).Count
  cargo test -p meep-storage --test keyring_spike -- --ignored --test-threads=1
  (cmdkey /list | Select-String -Pattern 'meep-spike' -SimpleMatch).Count
  ```
  Accept when the first count is `0`, the test run says `test result: ok. 2 passed; 0 failed`, and the last count is `0`. Put only these three results in the PR body. If the first count isn't `0`, stop and report; don't delete anything.
- **S3.3** Gates. Run every check script, not only the ones this directive names (PL-23):
  ```
  cargo fmt --all --check \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features failpoints -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features plaintext-test-store -- -D warnings \
  && cargo clippy -p meep-storage --all-targets --features in-memory-key-store -- -D warnings \
  && cargo test --workspace \
  && cargo test -p meep-storage --features plaintext-test-store \
  && cargo test -p meep-storage --features in-memory-key-store \
  && cargo test -p meep-storage --features failpoints \
  && for s in .github/scripts/check-*.sh .github/scripts/guard.sh; do echo "== $s"; bash "$s" || { echo "FAILED $s"; exit 1; }; done
  ```

## S4. Finish

- **S4.1** Whole-PR check on the final tree:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = "Cargo.lock crates/meep-storage/Cargo.toml crates/meep-storage/tests/keyring_spike.rs docs/decisions/PLAN-15.md docs/directives/Meep-Directive-ORC_2026-11-29_2102-CT.md specs/002-foundation/research.md specs/002-foundation/tasks.md " ] \
  && [ "$(git diff origin/main -- Cargo.lock | grep -cE '^[+-] ')" = "1" ] \
  && bash .github/scripts/guard.sh
  ```
- **S4.2** Open the PR as a draft, titled `Spike: keyring 4.2.0 backends per platform (002:T035; PLAN-15, FR-005)`. Its body lists:
  - every instruction ID with its Accept-when command and raw output
  - the three S3.2 results
  - the `keyring_spike` lines from the Linux and Windows CI `unit` logs (H2)
  - every Deviation
- **S4.3** Wait for `all-green` on the latest run. Then **stop and report to the orchestrator** (stop point). Don't mark it ready.
- **S4.4** When the orchestrator says the PR is ready, wait for Codex and handle each thread under the standing rules. Then send the A6 report with the thread count. Don't merge.

## Out of scope (not this PR)

- `OsKeyStore` and `keychain.rs` (T048). Its persistence setting waits for D21.
- `os_keystore.rs` and running keychain tests in CI on Windows and macOS (T046). That PR deletes `keyring_spike.rs`.
- The macOS build job (T038, a separate PR).
