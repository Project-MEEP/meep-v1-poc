# Meep-Directive-ORC_2026-12-06_1458-CT

| Field | Value |
|---|---|
| Targets | New branch `fix/r1-hardening` from `origin/main`. Hardening wave R1 (owner decision D115-A): four confirmed low findings from the retroactive AI security reviews (owner decision D113-A), and task T156 (the hyper client feature ban), overdue since #38. |
| Expected base | `origin/main` with 6c (PR #111) and 6d1 (PR #110) merged, or a later `main` that contains both. The dry run used `318d371` (`main` after #112). #113 and #114 change only `docs/decisions`, `docs/standards` and `docs/architecture`, which this wave does not touch, so a `main` with them is fine. Check F1 to F8 first; stop if any is false. |
| Supersedes | Nothing. |
| Not in this directive | Restoring the earlier keychain key when a rewrap fails (owner question D116, below). Wave 6d2, Story 5. |
| Standard | STD-02 |

**Owner confirmation (2026-12-06):**
- **D113-A:** every PR merged during the AI review outage got a real review; findings are triaged by the owner.
- **D115-A:** one small hardening wave for the four confirmed low findings: the key-slot rewrap's file mode (PR #71's review), the guard's unread UTF-16 blobs (#56), the recovery path's comment (#78) and spec 001's deletion wording (#103).
- **T156 (spec 002 tasks, added by the orchestrator to this wave):** "when meep-web first adds hyper or axum: add cargo-deny bans.features entries denying hyper's client feature and hyper-util's client features". meep-web added axum and tokio in #38, so the task is overdue.
- **Earlier, unchanged:** FR-027 (no outside network request), FR-003, FR-004, D27-A, D78-A, D89-A (recovery-key path); spec 002 FR-010, D56-A, D69-A, D70-A, D71-A (deletion); SEC-06 and PL-56 (the guard fails closed); principle 26.

**Settled by the orchestrator (technical, reversible):**
- **#71, key-slot file mode.** `slots::create` makes `store.keys` with `create_new` and mode 0600 on Unix; `slots::replace` staged its file with `File::create`, so the rewrapped `store.keys` took the process umask. One private helper, `owner_only_new_file()`, now gives both the same options. `replace` removes a staged file left by a stopped rewrap first, so `create_new` can make the new one owner-only from its first byte. Windows has no mode bits; there the file takes the store folder's protection, as `store.db` does. The test `a_rewrapped_slot_file_is_owner_only` is Unix-only: a Windows run compiles it out, and CI's Ubuntu `unit` job runs it. The accept block also checks that `File::create` no longer appears in `slots.rs`.
- **#56, the guard.** On `main` the guard already fails closed when `git grep -P` fails (it checks for an exit code above 1; PL-56). The remaining gap: when a blob looks like UTF-16 and `iconv` cannot run, the guard dropped that reading and still printed `guard: clean`. Now `iconv` exit 1 (`-c` skipped bytes it could not convert) keeps today's behaviour: that reading is dropped, and the NUL-stripped reading still covers the blob. Any other exit code, a missing `iconv` (127) included, fails the guard with `FAIL: iconv failed (exit N), so a UTF-16 file was not read:` and the file name. The accept block proves both failure cases in a scratch repository, with a PATH shim for `iconv` and one for `git` that fails `grep -P`; this works in Git Bash and on Ubuntu.
- **#78, the recovery path.** Reordering (rewrap the slot first, then store the key) was checked and rejected: when the keychain cannot take the key, the common D27-A case, the slot would already be rewrapped to a key nobody holds, and a keychain key that worked before would stop opening the store. Today's order is the better one. The code comment claimed more than the order gives, so only the comment changes. A test pins what happens today: when the fresh key is stored but the rewrap fails, the open reports no stored key, `store.keys` is unchanged, and the next start asks for the recovery key, which still opens the store. Nothing is lost. Whether to put the earlier key back is owner question D116.
- **#103, spec 001.** "From the moment of deletion nothing in Meep can read it" becomes FR-010's terms: no feature and not the owner can read it from the moment of deletion; until the post-delete checkpoint completes, someone who holds the store key could still read it from the old pages. Checked against D56-A, D69-A, D70-A and D71-A (L6): it matches FR-010's "cannot be read" sentence and the D69-A clarification, and changes no rule.
- **T156, the hyper client feature ban.** `deny.toml` gains two `[[bans.features]]` entries: hyper's `client`, and hyper-util's `client`, `client-legacy`, `client-pool`, `client-proxy` and `client-proxy-system` (the client features those two crates define at hyper 1.12.0 and hyper-util 0.1.21; `full` turns `client` on, so it is caught too). The syntax is cargo-deny 0.22.2's (`docs/src/checks/bans/cfg.md` at that tag), the version cargo-deny-action v2.1.5 runs (its Dockerfile pins `deny_version="0.22.2"`). **Fact (checked on `318d371`):** the resolved tree enables only hyper's `default`, `http1` and `server` and hyper-util's `default`, `http1`, `server`, `service` and `tokio`, so the bans change nothing today. cargo-deny is not installed locally, so the fail side is CI only: with a client feature turned on, cargo-deny 0.22.2 reports `error[feature-banned]: feature 'client' for crate 'hyper …' is explicitly denied` (`src/bans/diags.rs` at that tag). The PR's `deps` job runs `cargo deny check` on the final tree, which also proves the new entries parse. The accept block checks that the entries are there.
- **#48 and #81, the pinned actions (fact, no change).** Checked on 2026-12-06 against the upstream repositories: every action SHA pinned in `ci.yml` is an upstream commit. `cargo-deny-action` v2.1.5, `rust-cache` v2.9.3 and `codeql-action` v4.39.5 resolve exactly to their pins; `actions/checkout` v7.0.1 and `dtolnay/rust-toolchain` v1 match too. `claude-code-action` is pinned to `4411a9e`, an upstream commit 8 behind the floating `v1` tag. This closes those two findings.

**Owner question D116 (does not block this wave):** when the fresh keychain key is stored but the slot cannot be rewrapped, should start-up put the earlier keychain key back?
- **A:** yes, best effort. Read the keychain's current key just before storing the fresh one; if the rewrap then fails, store the earlier key again (or remove the fresh one when there was none). A keychain key that worked before keeps working, so the next start needs no typing. About 15 lines plus one test, in a later wave.
- **B:** no. Keep today's behaviour, now documented and tested: the owner types the recovery key once more. Nothing is lost.
- **Recommendation: B.** The case needs a keychain that fails a read and then accepts a write in the same start, and then a rewrap that fails. The cost is one more typing of the recovery key, with no data at risk. A adds a third keychain write to a path that exists to recover from keychain trouble.

**How to apply the steps.** Each code step is one patch.
1. Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository.
2. Run `git apply --check <file>` from the repository root.
3. If it passes, run `git apply <file>`. If `--check` fails, stop and report the step number; do not edit by hand.

## Standing rules

- Apply the patches byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- Change no file the steps don't name. `Cargo.lock` and every `Cargo.toml` stay unchanged.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. `origin/main` contains 6c and 6d1: `docs/directives/Meep-Directive-ORC_2026-12-05_2348-CT.md` and `docs/directives/Meep-Directive-ORC_2026-12-06_1149-CT.md` exist.
- F2. `crates/meep-storage/src/slots.rs` has the line `    let written = std::fs::File::create(&staged).and_then(|mut file| {` once, and no `fn owner_only_new_file`.
- F3. `.github/scripts/guard.sh` has the line `    iconv -c -f "$enc" -t UTF-8 < "$work/blob" > "$work/text$k.1" 2>/dev/null || rm -f "$work/text$k.1"` once.
- F4. `crates/meep-storage/src/startup.rs` has the line `    // key leaves the slot as it was, and the key it already holds still opens the store (D27-A).` once.
- F5. `specs/001-identity-names/spec.md` has the text `From the moment of deletion nothing in Meep can read it.` once.
- F6. `crates/meep-storage/tests/recovery_keeps_slot.rs` has exactly one `#[test]`.
- F7. `deny.toml` has no `[[bans.features]]` line, and its `[bans]` `deny` list ends with `  { crate = "surf" },`.
- F8. `specs/002-foundation/tasks.md` has the line start `- [ ] T156 When meep-web first adds hyper or axum:` once.

---

## S0. Record

- **S0.1** Create branch `fix/r1-hardening` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-06_1458-CT.md`.

## S1. Tests first

- **S1.1** Apply this patch. It adds the Unix-only test `a_rewrapped_slot_file_is_owner_only` to `slots.rs`'s unit tests, and to `recovery_keeps_slot.rs` the test `a_stored_key_whose_slot_cannot_be_rewrapped_leaves_the_recovery_key_needed`, which pins today's behaviour (it passes on both sides).

````diff
diff --git a/crates/meep-storage/src/slots.rs b/crates/meep-storage/src/slots.rs
index a49955b..02f8920 100644
--- a/crates/meep-storage/src/slots.rs
+++ b/crates/meep-storage/src/slots.rs
@@ -459,4 +459,44 @@ mod tests {
         ));
         assert!(!dir.path().join("store.keys.new").exists());
     }
+
+    /// FR-003: a rewrapped `store.keys` is owner-only, as the one `create` writes. Unix only: on
+    /// Windows there are no mode bits to check, and the file takes the store folder's protection.
+    #[cfg(unix)]
+    #[test]
+    fn a_rewrapped_slot_file_is_owner_only() {
+        use std::os::unix::fs::PermissionsExt;
+        let dir = tempfile::tempdir().unwrap();
+        let data_key = DataKey::from_bytes(rand::random());
+        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
+        let store_id = store.header().unwrap().store_id;
+        drop(store);
+        let keychain = KeychainKey::from_bytes(rand::random());
+        let recovery = RecoveryKey::from_bytes(rand::random());
+        create(
+            dir.path(),
+            &store_id,
+            &data_key,
+            &keychain,
+            &recovery,
+            &clock(),
+        )
+        .unwrap();
+        let mode =
+            |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
+        assert_eq!(mode(&dir.path().join(SLOTS_FILE)), 0o600, "create");
+
+        let fresh: [u8; 32] = rand::random();
+        replace(
+            dir.path(),
+            &data_key,
+            Method::Keychain,
+            &fresh,
+            None,
+            &clock(),
+        )
+        .unwrap();
+
+        assert_eq!(mode(&dir.path().join(SLOTS_FILE)), 0o600, "replace");
+    }
 }
diff --git a/crates/meep-storage/tests/recovery_keeps_slot.rs b/crates/meep-storage/tests/recovery_keeps_slot.rs
index 047610c..7fed52e 100644
--- a/crates/meep-storage/tests/recovery_keeps_slot.rs
+++ b/crates/meep-storage/tests/recovery_keeps_slot.rs
@@ -43,3 +43,51 @@ fn a_recovery_that_cannot_store_a_fresh_key_changes_no_slot() {
         Started::Opened(_)
     ));
 }
+
+/// What happens today when the fresh key is stored but the slot cannot be rewrapped (FR-004,
+/// D27-A; the retroactive review of PR #78). The open goes on and reports no stored key, the slot
+/// file is unchanged, and the keychain now holds the fresh key, which no slot wraps and which has
+/// replaced the key it held before. So the next start asks for the recovery key, which still opens
+/// the store; nothing is lost. Whether the earlier key should be put back is owner question D116.
+#[test]
+fn a_stored_key_whose_slot_cannot_be_rewrapped_leaves_the_recovery_key_needed() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    made_store(dir.path(), &keys);
+    let slots_before = std::fs::read(dir.path().join(SLOTS_FILE)).unwrap();
+    // The keychain cannot be read, so start-up asks for the recovery key, but it takes the fresh
+    // key. A folder where the rewrap stages its file makes the rewrap fail.
+    keys.refuse_get.set(true);
+    let staged = dir.path().join("store.keys.new");
+    std::fs::create_dir(&staged).unwrap();
+    let sets_before = keys.sets.get();
+
+    let recovery = RecoveryKey::from_bytes(RECOVERY_KEY);
+    let Started::Recovered {
+        open,
+        keychain_key_stored,
+    } = start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap()
+    else {
+        panic!("the recovery key opens the store");
+    };
+    assert!(!keychain_key_stored);
+    assert_eq!(keys.sets.get(), sets_before + 1, "the fresh key was stored");
+    drop(open);
+    assert!(
+        std::fs::read(dir.path().join(SLOTS_FILE)).unwrap() == slots_before,
+        "store.keys changed"
+    );
+
+    // The keychain comes back, holding the fresh key: it does not open the slot, so the owner is
+    // asked for the recovery key, and that key still opens the store.
+    std::fs::remove_dir(&staged).unwrap();
+    keys.refuse_get.set(false);
+    assert!(matches!(
+        start(dir.path(), &keys, Recovery::NotGiven),
+        Err(meep_storage::startup::Refusal::NeedsRecoveryKey)
+    ));
+    assert!(matches!(
+        start(dir.path(), &keys, Recovery::Key(&recovery)).unwrap(),
+        Started::Recovered { .. }
+    ));
+}
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Keys: owner-only rewrap and the stored-key-without-rewrap case, tests first (D115-A; FR-003, FR-004, D27-A)`. No trailers.
- **S1.3** First side. Report each line.
  - `cargo test -p meep-storage --features in-memory-key-store --test recovery_keeps_slot`: 2 passed, 0 failed. The new test describes today's behaviour, which this wave keeps.
  - The owner-only test is compiled out on Windows; CI's Ubuntu `unit` job runs it, and on this commit it fails there (`replace` stages with `File::create`). Locally, the S4 check for `File::create` stands in for it.
  - The guard: run S4's `guard_fails_closed` function alone (copy it and call it). On this commit it stops with `guard: passed with iconv missing`.

## S2. The fixes (D115-A)

- **S2.1** Apply this patch. It adds `owner_only_new_file()` and uses it in `create` and `replace`, makes the guard fail when `iconv` fails with an exit code above 1, corrects the recovery-path comment in `startup.rs`, and adds the hyper and hyper-util client feature bans to `deny.toml` (T156).

````diff
diff --git a/.github/scripts/guard.sh b/.github/scripts/guard.sh
index 6c6c993..f07be6d 100644
--- a/.github/scripts/guard.sh
+++ b/.github/scripts/guard.sh
@@ -75,7 +75,17 @@ while IFS= read -r f; do
   tr -d '\000' < "$work/blob" > "$work/text$k.0"
   enc=$(utf16_kind "$work/blob")
   if [ -n "$enc" ]; then
-    iconv -c -f "$enc" -t UTF-8 < "$work/blob" > "$work/text$k.1" 2>/dev/null || rm -f "$work/text$k.1"
+    # iconv -c skips bytes it cannot convert and then exits 1; that reading is dropped and the
+    # NUL-stripped one still covers the blob. Any other failure, a missing iconv (127) included,
+    # means a UTF-16 blob went unread, so the guard fails (retroactive review of PR #56).
+    rc=0
+    iconv -c -f "$enc" -t UTF-8 < "$work/blob" > "$work/text$k.1" 2>/dev/null || rc=$?
+    if [ "$rc" -ne 0 ]; then
+      rm -f "$work/text$k.1"
+      if [ "$rc" -gt 1 ]; then
+        echo "FAIL: iconv failed (exit $rc), so a UTF-16 file was not read:"; printf '%s\n' "$f"; fail=1
+      fi
+    fi
   fi
 done <<< "$nul_blobs"
 
diff --git a/crates/meep-storage/src/slots.rs b/crates/meep-storage/src/slots.rs
index 02f8920..6ce0d10 100644
--- a/crates/meep-storage/src/slots.rs
+++ b/crates/meep-storage/src/slots.rs
@@ -135,15 +135,8 @@ pub fn create(
         ],
     };
     let bytes = encode(&slots)?;
-    let mut options = std::fs::OpenOptions::new();
-    options.write(true).create_new(true);
-    #[cfg(unix)]
-    {
-        use std::os::unix::fs::OpenOptionsExt;
-        options.mode(0o600);
-    }
     let path = dir.join(SLOTS_FILE);
-    let mut file = match options.open(&path) {
+    let mut file = match owner_only_new_file().open(&path) {
         Ok(file) => file,
         Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(Error::StoreExists),
         Err(e) => return Err(io_failed(&e)),
@@ -249,7 +242,14 @@ pub(crate) fn replace(
     let bytes = encode(&slots)?;
     let path = dir.join(SLOTS_FILE);
     let staged = dir.join("store.keys.new");
-    let written = std::fs::File::create(&staged).and_then(|mut file| {
+    // A staged file left by a stopped rewrap is removed first, so the new one is made owner-only
+    // from its first byte, as `create` makes `store.keys`.
+    match std::fs::remove_file(&staged) {
+        Ok(()) => {}
+        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
+        Err(e) => return Err(io_failed(&e)),
+    }
+    let written = owner_only_new_file().open(&staged).and_then(|mut file| {
         file.write_all(&bytes)?;
         file.sync_all()
     });
@@ -260,6 +260,20 @@ pub(crate) fn replace(
     std::fs::rename(&staged, &path).map_err(|e| io_failed(&e))
 }
 
+/// Options for a new key-slot file: it must not exist yet, and on Unix it is made with mode 0600, so
+/// only the owner can read it from its first byte (FR-003). Windows has no mode bits; there the file
+/// takes the protection of the store folder, as `store.db` does.
+fn owner_only_new_file() -> std::fs::OpenOptions {
+    let mut options = std::fs::OpenOptions::new();
+    options.write(true).create_new(true);
+    #[cfg(unix)]
+    {
+        use std::os::unix::fs::OpenOptionsExt;
+        options.mode(0o600);
+    }
+    options
+}
+
 /// Seal the data key for one slot: XChaCha20-Poly1305, a fresh random nonce, and associated data
 /// that binds the slot to this store and this method.
 fn seal(
diff --git a/crates/meep-storage/src/startup.rs b/crates/meep-storage/src/startup.rs
index d6bb46e..472adbe 100644
--- a/crates/meep-storage/src/startup.rs
+++ b/crates/meep-storage/src/startup.rs
@@ -392,7 +392,10 @@ fn open(
     // FR-004: a fresh key on this computer, so the next start needs no typing. The store is
     // already open; if this fails the owner keeps working and is asked again next time. The key
     // is stored first and the slot rewrapped only after that, so a keychain that cannot take the
-    // key leaves the slot as it was, and the key it already holds still opens the store (D27-A).
+    // key leaves the slot as it was, and a key it already holds still opens the store (D27-A).
+    // If the key is stored but the slot cannot be rewrapped, the stored key has replaced any
+    // earlier one and opens no slot, so the next start asks for the recovery key, which still
+    // opens the store; nothing is lost (`recovery_keeps_slot.rs`).
     let fresh = KeychainKey::from_bytes(rand::random());
     let keychain_key_stored = key_store
         .set(&store_id, &fresh)
diff --git a/deny.toml b/deny.toml
index 7caf5e9..8a78ff3 100644
--- a/deny.toml
+++ b/deny.toml
@@ -36,6 +36,16 @@ deny = [
   { crate = "curl" },
   { crate = "surf" },
 ]
+# FR-027, T156: Meep's local web server needs no HTTP client, so the client side of hyper and
+# hyper-util is denied too, whichever crate turns it on. Syntax of cargo-deny 0.22.2, the version
+# cargo-deny-action v2.1.5 runs.
+[[bans.features]]
+crate = "hyper"
+deny = ["client"]
+
+[[bans.features]]
+crate = "hyper-util"
+deny = ["client", "client-legacy", "client-pool", "client-proxy", "client-proxy-system"]
 
 [sources]
 unknown-registry = "deny"
````

- **S2.2** Commit S2.1 as one commit with the subject `Keys and guard: rewrapped slot file owner-only, guard fails when iconv cannot read a UTF-16 file, recovery comment matches the order, hyper client features denied (D115-A; 002:T156; FR-003, FR-004, FR-027, SEC-06)`. No trailers.
- **S2.3** Second side: `recovery_keeps_slot` 2 passed, 0 failed; `guard_fails_closed` prints the two `FAIL:` lines and returns 0.

## S3. Spec 001 wording and T156 (D115-A; spec 002 FR-010)

- **S3.1** Apply this patch. It rewords spec 001's deletion sentence, and ticks T156 in `specs/002-foundation/tasks.md` with its note.

````diff
diff --git a/specs/001-identity-names/spec.md b/specs/001-identity-names/spec.md
index 6a1f324..1d17933 100644
--- a/specs/001-identity-names/spec.md
+++ b/specs/001-identity-names/spec.md
@@ -173,7 +173,7 @@ enable pronouns in Settings, and confirm they then appear as configured.
 - Typing a stray comma before a suffix: Meep never inserts punctuation, so "Smith Jr." exports as "Smith Jr." and "Smith, Jr." appears only if the owner typed the comma (R14).
 - Correcting a typo in an existing name: allowed. Only the new wording is kept; the change history records "name edited", the date, which parts changed, and a protected non-reversible fingerprint of the prior value (spec 002 foundation). The earlier wording is not recoverable from the history, and the fingerprint becomes meaningless when the name is deleted (R8).
 - A real change of name (for example a legal name change) is not an in-place edit: it adds a new name entry under the existing rules (ID-01).
-- Deleting a name: the content is destroyed beyond recovery once the foundation's post-delete checkpoint completes, while the change history records only that a name was deleted, with the date (R8; spec 002 FR-010, D56-A, D70-A). From the moment of deletion nothing in Meep can read it. It never appears in exports made afterwards; files exported or backed up before the deletion still contain it and cannot be recalled (FR-033).
+- Deleting a name: the content is destroyed beyond recovery once the foundation's post-delete checkpoint completes, while the change history records only that a name was deleted, with the date (R8; spec 002 FR-010, D56-A, D70-A). From the moment of deletion no feature of Meep and not the owner can read it; until the post-delete checkpoint completes, someone who holds the store key could still read it from the old pages (spec 002 FR-010, D69-A). It never appears in exports made afterwards; files exported or backed up before the deletion still contain it and cannot be recalled (FR-033).
 - A save, correction, deletion or import that fails or is interrupted partway: nothing changes and a clear message says so (FR-030).
 - The same name saved from a second window after it changed: a warning with "Keep mine" and "Reload", never a silent overwrite (FR-031).
 - Importing an owner backup into a store that already holds names: a warning and an explicit "Replace everything" choice; a backup that breaks a limit or the one-Legal rule is refused whole with every problem listed (FR-029).
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 6edc629..d58c71f 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -308,7 +308,8 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [x] T153 Closed: the owner chose option A on 2026-11-20: the exchange route is exempt from the cookie check, the `Origin: null` refusal and the `Sec-Fetch-Site: cross-site` refusal, and the `Host` check still applies (FR-052, FOUND-11). Was: a page opened from a file is cross-site, so the launch-token exchange request may arrive with `Sec-Fetch-Site: cross-site` and without a cookie. FR-052 confirms only the `Origin: null` exemption. Ask the owner whether the exchange route is also exempt from the cookie check and from the `Sec-Fetch-Site: cross-site` refusal (the `Host` check would still apply), or whether the launch file should start the browser differently; T138 and T139 are unblocked (FR-052, FOUND-11, SEC-05)
 - [ ] T154 Backup import refuses records whose address is not registered; the record is listed as not imported with its diagnostic code. (FOUND-13)
 - [ ] T155 Entries with well-formed but unknown kinds, keys or notice codes are kept unchanged and reported once as written by a newer Meep: diagnostic code E-HISTORY-NEWER, owner message ID history-from-newer-version (approved wording: "Some history was written by a newer version of Meep. It is kept unchanged. Update Meep to see it."). E-HISTORY-UNVERIFIED stays reserved for integrity failures.
-- [ ] T156 When meep-web first adds hyper or axum: add cargo-deny bans.features entries denying hyper's client feature and hyper-util's client features; verify the syntax against the installed cargo-deny version.
+- [x] T156 When meep-web first adds hyper or axum: add cargo-deny bans.features entries denying hyper's client feature and hyper-util's client features; verify the syntax against the installed cargo-deny version.
+  - **Note 2026-12-06 (orchestrator, reversible):** `deny.toml` has `[[bans.features]]` entries denying hyper's `client` feature and hyper-util's `client`, `client-legacy`, `client-pool`, `client-proxy` and `client-proxy-system` features, in the syntax of cargo-deny 0.22.2, the version cargo-deny-action v2.1.5 runs. Overdue since meep-web added axum and tokio (#38). On `main` 318d371 the resolved tree enables only hyper's `default`, `http1` and `server` and hyper-util's `default`, `http1`, `server`, `service` and `tokio`, so the bans change nothing today; a later crate that turns a client feature on fails the CI `deps` job with `feature-banned` (directive `Meep-Directive-ORC_2026-12-06_1458-CT`, D115-A).
 - [ ] T157 Each owner backup records the change-log head (seq and full hash) in its manifest (FOUND-10).
 - [ ] T158 The History view shows the current change-log head seq and the first 12 hex characters of its hash (FOUND-10).
 - [ ] T159 Restoring a backup compares its recorded head with the live store's head and, before the owner confirms, says how many entries back or ahead the restore goes (FOUND-10).
````

- **S3.2** Commit S3.1 as one commit with the subject `Docs: spec 001's deletion sentence matches spec 002 FR-010; T156 ticked (D115-A; 002:T156; FR-010, D69-A)`. No trailers.

## S4. Accept when (the final tree)

Run it as one script in Git Bash (`bash accept.sh`, or paste it into `bash -c`). It stops at the first failure and prints `ACCEPT-OK` only when every step passed. Absence is asserted with `if ...; then exit 1; fi`, never with `!` (PL-65).

```bash
set -euo pipefail
count() { # $1 = output file, $2 = expected passed
  grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'
}
run() { # $1 = expected passed, then the cargo test arguments
  local want="$1"; shift
  local out; out="$(mktemp)"
  MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }
  count "$out" "$want"
}
scenarios() { # $1 = expected scenarios, all passed
  local out; out="$(mktemp)"
  MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }
  grep -x "$1 scenarios ($1 passed)" "$out"
}
guard_fails_closed() { # the guard passes a clean UTF-16 file, and fails when iconv or git grep -P cannot run
  local g s real_git out rc
  g="$PWD/.github/scripts/guard.sh"
  s="$(mktemp -d)"
  git -C "$s" init -q
  printf '\xff\xfeh\x00e\x00l\x00l\x00o\x00\n\x00' > "$s/note.txt"
  git -C "$s" add note.txt
  real_git="$(command -v git)"
  mkdir "$s/.shim-iconv" "$s/.shim-git"
  printf '#!/bin/sh\nexit 127\n' > "$s/.shim-iconv/iconv"
  printf '#!/bin/sh\nfor a in "$@"; do [ "$a" = -P ] && exit 2; done\nexec "%s" "$@"\n' "$real_git" > "$s/.shim-git/git"
  chmod +x "$s/.shim-iconv/iconv" "$s/.shim-git/git"
  rc=0; out="$(cd "$s" && bash "$g" 2>&1)" || rc=$?
  if [ "$rc" -ne 0 ]; then echo "guard: the clean UTF-16 case failed: $out"; exit 1; fi
  rc=0; out="$(cd "$s" && PATH="$s/.shim-iconv:$PATH" bash "$g" 2>&1)" || rc=$?
  if [ "$rc" -eq 0 ]; then echo 'guard: passed with iconv missing'; exit 1; fi
  printf '%s\n' "$out" | grep -F 'FAIL: iconv failed (exit 127)'
  rc=0; out="$(cd "$s" && PATH="$s/.shim-git:$PATH" bash "$g" 2>&1)" || rc=$?
  if [ "$rc" -eq 0 ]; then echo 'guard: passed with git grep -P failing'; exit 1; fi
  printf '%s\n' "$out" | grep -F 'FAIL: git grep failed (exit 2)'
}
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = ".github/scripts/guard.sh crates/meep-storage/src/slots.rs crates/meep-storage/src/startup.rs crates/meep-storage/tests/recovery_keeps_slot.rs deny.toml docs/directives/Meep-Directive-ORC_2026-12-06_1458-CT.md specs/001-identity-names/spec.md specs/002-foundation/tasks.md " ]
if [ -n "$(git diff --name-only origin/main...HEAD -- Cargo.lock '*Cargo.toml')" ]; then echo 'a manifest or the lock changed'; exit 1; fi
if grep -qF 'File::create' crates/meep-storage/src/slots.rs; then echo 'a key-slot file is still made with File::create'; exit 1; fi
if [ "$(grep -c 'owner_only_new_file()' crates/meep-storage/src/slots.rs)" = 3 ]; then :; else echo 'create and replace do not share owner_only_new_file'; exit 1; fi
if grep -qF 'fn a_rewrapped_slot_file_is_owner_only()' crates/meep-storage/src/slots.rs; then :; else echo 'the owner-only test is missing'; exit 1; fi
if grep -qF 'so the next start asks for the recovery key, which still' crates/meep-storage/src/startup.rs; then :; else echo 'the rewrap comment is not corrected'; exit 1; fi
if grep -qF 'nothing in Meep can read it' specs/001-identity-names/spec.md; then echo 'spec 001 still overpromises'; exit 1; fi
if grep -qF 'From the moment of deletion no feature of Meep and not the owner can read it' specs/001-identity-names/spec.md; then :; else echo 'spec 001 sentence missing'; exit 1; fi
if [ "$(grep -c '^\[\[bans.features\]\]$' deny.toml)" = 2 ] && grep -qxF 'deny = ["client"]' deny.toml && grep -qxF 'deny = ["client", "client-legacy", "client-pool", "client-proxy", "client-proxy-system"]' deny.toml; then :; else echo 'the hyper client feature bans are missing (T156)'; exit 1; fi
if grep -qF -- '- [x] T156 ' specs/002-foundation/tasks.md; then :; else echo 'T156 not ticked'; exit 1; fi
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 348 --workspace
run 169 -p meep-storage --features plaintext-test-store
run 191 -p meep-storage --features in-memory-key-store
run 157 -p meep-storage --features failpoints
scenarios 19
bash .github/scripts/guard.sh
guard_fails_closed
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; echo 'the runs left files in the tree'; exit 1; fi
echo ACCEPT-OK
```

The four test runs must print `passed=348`, `passed=169`, `passed=191` and `passed=157`, each with `failed=0`. On the base (`318d371`) they are 347, 169, 190 and 157: the new `recovery_keeps_slot` test runs in the `in-memory-key-store` run and in the workspace run (the workspace build turns that feature on through the acceptance crate), and the owner-only test is Unix-only, so it adds nothing on Windows. The acceptance run stays at 19 scenarios. `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the first-side and second-side lines;
   - the accept-block output;
   - the owner decisions this directive cites;
   - these four lines, as written:
     - "From the retroactive AI security reviews (D113-A, D115-A): the rewrapped key-slot file is owner-only like the first one (#71); the guard fails when iconv cannot read a UTF-16 file (#56); the recovery-path comment now matches its order, and a test pins the stored-key-without-rewrap case (#78); spec 001's deletion sentence uses spec 002 FR-010's terms (#103)."
     - "Every action SHA pinned in ci.yml was checked against its upstream repository; all are upstream commits, and the tagged ones resolve to their pins (closes the #48 and #81 findings)."
     - "T156: deny.toml denies hyper's and hyper-util's client features; nothing in today's tree turns them on, and this PR's `deps` job is the syntax check."
     - "Open for the owner: D116, whether to put the earlier keychain key back when a rewrap fails after the fresh key is stored."
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, the GraphQL `reviewThreads` total and unresolved counts, and the `ai-security-review` Gate summary line from the job log.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
