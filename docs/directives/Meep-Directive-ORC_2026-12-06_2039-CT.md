# Meep-Directive-ORC_2026-12-06_2039-CT

| Field | Value |
|---|---|
| Targets | PR #119, branch `feat/002-backup-manifest`. Addendum to `Meep-Directive-ORC_2026-12-06_1502-CT` (v2). Fix round 1 of 2. |
| Expected head | `392d4f1`. Stop if the PR head differs. |
| Supersedes | In 1502-CT's S2.1 `crates/meep-backup/src/manifest.rs`: the doc comment and the read in `read_archive_manifest`, only as changed below. In 1502-CT's S4: the expected counts (`run 372 --workspace`, `run 23 -p meep-backup`) and the file list, which gains this file. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 1502-CT text (the `take(MANIFEST_LIMIT)` read), inside the two-round fix cap (ENG-05). No owner decision changes.

**Why:** Codex's review of #119 at `392d4f1` (P2, `crates/meep-backup/src/manifest.rs:140`) found that `take(MANIFEST_LIMIT)` stops at 16 MiB. A `manifest.json` holding a valid manifest, then spaces to the 16 MiB boundary, then junk, parses as success from `read_archive_manifest`, though `read_manifest` given the whole entry would refuse it. The orchestrator judged it valid: a damaged backup must be `BackupDamaged` (D91-B), whatever its size.

**Prepared by:** this session holds both the ORC and TPM roles for now (owner, 2026-12-06). The A5 check of this addendum is therefore self-checked, not independent; the dry run below is its evidence.

## Standing rules

The 1502-CT standing rules apply unchanged: patches byte for byte, tests before code, `MEEP_ALLOW_TEST_FEATURES=1`, a short `CARGO_TARGET_DIR`, Hint H1, no lock or manifest change, no trailers, no local paths or account names in commits or PR text, and don't dismiss, close or comment on any code-scanning alert.

## Stop-if facts (check before S1)

- F1. The PR head is `392d4f1`.
- F2. `crates/meep-backup/src/manifest.rs` has `        .take(MANIFEST_LIMIT)` once and `const MANIFEST_LIMIT: u64 = 16 * 1024 * 1024;` once.
- F3. `crates/meep-backup/tests/version.rs` has no `fn a_manifest_entry_over_the_limit_is_damaged_even_with_a_valid_prefix`.

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-06_2039-CT.md`.

## S1. Test first

- **S1.1** Apply this patch (`git apply`):

````diff
diff --git a/crates/meep-backup/tests/version.rs b/crates/meep-backup/tests/version.rs
index 7a488f7..7cba3dd 100644
--- a/crates/meep-backup/tests/version.rs
+++ b/crates/meep-backup/tests/version.rs
@@ -217,3 +217,23 @@ fn an_archive_without_a_readable_manifest_is_damaged() {
     let without = zip.finish().unwrap().into_inner();
     assert_eq!(read_archive_manifest(&without), Err(Error::BackupDamaged));
 }
+
+#[test]
+fn a_manifest_entry_over_the_limit_is_damaged_even_with_a_valid_prefix() {
+    // A valid manifest padded with spaces to one byte past the 16 MiB limit, then junk: a reader
+    // that stops at the limit, or reads past it without checking, parses the valid prefix and
+    // misses the junk (Codex P2 on #119). The whole entry is over the limit, so it is damaged.
+    const LIMIT: usize = 16 * 1024 * 1024;
+    let mut bytes = manifest().to_string().into_bytes();
+    bytes.resize(LIMIT + 1, b' ');
+    bytes.push(b'x');
+    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
+    zip.start_file(
+        "manifest.json",
+        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
+    )
+    .unwrap();
+    zip.write_all(&bytes).unwrap();
+    let oversized = zip.finish().unwrap().into_inner();
+    assert_eq!(read_archive_manifest(&oversized), Err(Error::BackupDamaged));
+}
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Backup: an oversized manifest entry is damaged, test first (002:T087; D91-B)`. No trailers.
- **S1.3** First side: `cargo test -p meep-backup --test version` gives `test result: FAILED. 12 passed; 1 failed`, and the failure is `a_manifest_entry_over_the_limit_is_damaged_even_with_a_valid_prefix` at its `assert_eq!`. Report the result line.

## S2. The fix

- **S2.1** Apply this patch:

````diff
diff --git a/crates/meep-backup/src/manifest.rs b/crates/meep-backup/src/manifest.rs
index 9e5d05a..3d35331 100644
--- a/crates/meep-backup/src/manifest.rs
+++ b/crates/meep-backup/src/manifest.rs
@@ -125,18 +125,23 @@ pub fn check_fragment_versions(
 }
 
 /// The manifest of a whole archive, read with `read_manifest`. An archive that does not open as a
-/// zip, or has no `manifest.json`, is damaged. Checking every entry against its recorded size and
+/// zip, has no `manifest.json`, or has one over `MANIFEST_LIMIT`, is damaged. Checking every entry against its recorded size and
 /// SHA-256 is the writer's verification (7b, T084) and the restore's first step (7c, T097).
 pub fn read_archive_manifest(archive: &[u8]) -> Result<Manifest, Error> {
     let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|_| Error::BackupDamaged)?;
     let entry = zip
         .by_name("manifest.json")
         .map_err(|_| Error::BackupDamaged)?;
+    // Read one byte past the limit, so an entry over it is refused whole rather than parsed from
+    // a prefix that happens to be valid JSON (Codex P2 on #119).
     let mut bytes = Vec::new();
     entry
-        .take(MANIFEST_LIMIT)
+        .take(MANIFEST_LIMIT + 1)
         .read_to_end(&mut bytes)
         .map_err(|_| Error::BackupDamaged)?;
+    if u64::try_from(bytes.len()).map_or(true, |len| len > MANIFEST_LIMIT) {
+        return Err(Error::BackupDamaged);
+    }
     read_manifest(&bytes)
 }
 
````

- **S2.2** Commit S2.1 with the subject `Backup: refuse a manifest entry over the limit instead of parsing a prefix (002:T087; D91-B)`. No trailers.
- **S2.3** Second side: the same command gives `test result: ok. 13 passed; 0 failed`.

## S3. Accept when (the final tree)

Run 1502-CT's S4 script with exactly these three changes, and report its output:
- `run 371 --workspace` becomes `run 372 --workspace`;
- `run 22 -p meep-backup` becomes `run 23 -p meep-backup`;
- in the file-list line, `docs/directives/Meep-Directive-ORC_2026-12-06_1502-CT.md ` becomes `docs/directives/Meep-Directive-ORC_2026-12-06_1502-CT.md docs/directives/Meep-Directive-ORC_2026-12-06_2039-CT.md `.

It must print `passed=372`, `passed=23`, `passed=169`, `passed=190`, `passed=157`, each with `failed=0`, `19 scenarios (19 passed)`, the three checks clean, and `ACCEPT-OK`.

## S4. Finish

- **S4.1** Push. In one body save, add this addendum's IDs with their output to the PR body, including the first-side failure line.
- **S4.2** Reply on the Codex thread (`discussion_r4819570925`) with one line: "Fixed in S2 of Meep-Directive-ORC_2026-12-06_2039-CT at <new head SHA>; the regression test is S1's." Don't resolve the thread.
- **S4.3** Wait for `all-green` and the `CodeQL` check on the latest run. Keep your turn going and poll every 60 seconds. Report the new head, the check results, the `ai-security-review` gate's summary line from the pull-request run's job log, and the GraphQL `reviewThreads` total and unresolved counts. If CodeQL reports an alert, stop and report its rule, file and line. Don't dismiss it. Don't mark anything ready or draft, and don't merge.
