# Meep-Directive-ORC_2026-12-08_0059-CT

| Field | Value |
|---|---|
| Targets | New branch `fix/002-durable-folders` from `origin/main`. A durability defect in merged 7b code, fixed ahead of 7c2b with a new standard-library-only crate, `meep-durable`. Design: `Meep-WDP-7c` Revision 3 (N1, N8), Revision 4 (X3) and Revision 5 (section 6), and the clean-code review's F7, F25, F33, F34 and F35 (accepted by Executive Coordination, 2026-12-08) |
| Expected base | `origin/main` at `d5c71d6` or later. Check F1 to F3 first |
| Owner gate | Executive Coordination (owner relay), 2026-12-08: the crate and its conditions (no `unsafe`, no new third-party crate), the fix PR ahead of 7c2b, and scope additions (a) and (b) below. D158 is Open: this directive keeps the merged writer's behaviour (option a), which D158 can change with one word |
| Not in this directive | Restore (7c2a, 7c2b); `layout.rs` and the backup file-name value object (review F10 to F12, before 7c2b); `StoreFailed` causes (review F1, alongside 7c) |
| Standard | STD-02 |
| Review path | Touches `.github/scripts/check-release-features.sh`: it needs the review-path label (D142-A, as amended) |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). A5 is self-checked; the dry run is its evidence.

**The defect:**
- **Facts in the code:** the only folder flushes were `cfg(unix)`: the backup writer's `sync_folder` and the first-run marker's `remove_durably`. On Windows, the primary platform, both did nothing.
- **Measured on Windows 11, NTFS:** `std::fs::File::open` on a folder fails with access denied; a folder opened with `GENERIC_READ | GENERIC_WRITE` and `FILE_FLAG_BACKUP_SEMANTICS` (std's `OpenOptionsExt`) can be flushed.
- **Also:**
  - the key-slot rewrap (`slots::replace`) had no folder flush after its rename on any platform;
  - the first-run marker's creation was not flushed before the store was made.

**What it builds:**
- **`crates/meep-durable` (new, `#![forbid(unsafe_code)]`, std only):**
  - `sync_dir` (both platforms; on Windows through the flags above);
  - `remove_durably`, `remove_if_present` and `create_owner_only` (mode 0600 on Unix);
  - `links_unsupported`;
  - `rename_no_replace` and `rename_no_replace_with(from, to, NoLinks, linked)`, which link → flush the target's folder → call `linked` → remove the old name → flush its folder;
  - the test-only `probe` feature, which records each flush with the names the folder held at that moment.

  `rename_no_replace` returns an error only while the new name does not exist yet. After that it reports `Moved { linked, source_kept, flushed }`, and the caller decides what those facts mean.
- **One owner for publishing (F35):** the backup writer publishes through `rename_no_replace_with(..., NoLinks::CheckThenRename, ...)`, with its `backup.published` failpoint in the `linked` callback, so crash row T8 still kills while the file has both names. The writer's own `publish`, `Published`, `links_unsupported` and `sync_folder` are removed, along with four unit tests now covered in meep-durable. The old comment that Windows cannot open a folder goes with `sync_folder` (F25).
- **One owner for the helpers (F7):** `store.rs`, `slots.rs`, `startup.rs` and `writer.rs` use `create_owner_only` and `remove_if_present`.
- **Durability:**
  - the first-run marker's creation and removal are flushed (D26);
  - `slots::replace` flushes after its rename.
- **The test-feature guard (F33, F34):**
  - `#[used]` markers `MEEP_TEST_FEATURE_DURABLE_PROBE` and `MEEP_TEST_FEATURE_BACKUP_FAILPOINTS`;
  - `compiled_test_features()` in meep-durable and meep-backup, which `BuildProfile::current` extends with (meep-backup's under storage's `failpoints`);
  - `check-release-features.sh` lists `probe` and both markers;
  - meep-durable has a dev-dependency on itself with `probe`, so a plain `cargo test -p meep-durable` runs the probe tests.

  CI's `os_keystore` steps, the only storage runs without `MEEP_ALLOW_TEST_FEATURES`, never open a store, and they pass with the probe compiled in.

**Stop-if facts:**
- F1. `crates/` has no `meep-durable`.
- F2. `crates/meep-backup/src/writer.rs` has `fn publish(`.
- F3. `crates/meep-storage/src/startup.rs` has `#[cfg(unix)]` inside `fn remove_durably`.

## Standing rules

- Apply the patches byte for byte with `git apply`. No trailers. No local paths or account names in commits or PR text.
- `Cargo.lock` changes by exactly the new package and its two edges.

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-08_0059-CT.md`.

## S1. Tests first

- **S1.1** Apply:

````diff
diff --git a/Cargo.lock b/Cargo.lock
index fd0b9ef..944cc34 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -1725,6 +1725,7 @@ version = "0.0.0"
 dependencies = [
  "jsonschema",
  "meep-core",
+ "meep-durable",
  "schemars",
  "serde",
  "serde_json",
@@ -1751,6 +1752,14 @@ dependencies = [
  "zeroize",
 ]
 
+[[package]]
+name = "meep-durable"
+version = "0.0.0"
+dependencies = [
+ "meep-durable",
+ "tempfile",
+]
+
 [[package]]
 name = "meep-storage"
 version = "0.0.0"
@@ -1763,6 +1772,7 @@ dependencies = [
  "keyring-core",
  "meep-backup",
  "meep-core",
+ "meep-durable",
  "proptest",
  "rand",
  "rusqlite",
diff --git a/Cargo.toml b/Cargo.toml
index e3dd38d..64d52dc 100644
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -6,6 +6,7 @@ members = [
   "crates/meep-core",
   "crates/meep-storage",
   "crates/meep-backup",
+  "crates/meep-durable",
   "crates/meep-web",
   "tests/acceptance",
 ]
diff --git a/crates/meep-backup/Cargo.toml b/crates/meep-backup/Cargo.toml
index 509a001..1e53876 100644
--- a/crates/meep-backup/Cargo.toml
+++ b/crates/meep-backup/Cargo.toml
@@ -24,6 +24,8 @@ sha2 = "0.11.1"
 time = "0.3"
 
 [dev-dependencies]
+# Test-only flush records, to show the publish is flushed into its folder (FOUND-07).
+meep-durable = { path = "../meep-durable", version = "0.0.0", features = ["probe"] }
 # The synthetic fragments and the fake snapshot; a dev-only edge, so a release build never sees them (FOUND-07).
 meep-core = { path = "../meep-core", version = "0.0.0", features = ["testing"] }
 jsonschema = { version = "0.64.1", default-features = false }
diff --git a/crates/meep-backup/tests/write_verify.rs b/crates/meep-backup/tests/write_verify.rs
index f5c3e90..3fd72ad 100644
--- a/crates/meep-backup/tests/write_verify.rs
+++ b/crates/meep-backup/tests/write_verify.rs
@@ -103,6 +103,23 @@ fn a_backup_is_written_verified_and_named() {
     assert_eq!(manifest.as_of, "2026-11-22T08:00:00Z");
 }
 
+/// FR-043, WDP-7c Revision 3 N1 (break: the folder flush after publishing skipped, as it was on
+/// Windows): the final name is flushed into its folder.
+#[test]
+fn the_final_name_is_flushed_into_its_folder() {
+    let dir = tempfile::tempdir().unwrap();
+    let (store, clock) = support::store(1);
+    meep_durable::probe::take();
+    let outcome = backup(&store, clock.as_ref(), dir.path()).unwrap();
+    let flushes = meep_durable::probe::take_for(dir.path());
+    assert!(
+        flushes
+            .iter()
+            .any(|names| names.contains(&outcome.file_name)),
+        "a flush of the folder holds the final name: {flushes:?}"
+    );
+}
+
 /// FR-044, D97-A: the backup is recorded only after the file has its final name.
 #[test]
 fn the_backup_is_recorded_only_after_the_file_is_named() {
diff --git a/crates/meep-durable/Cargo.toml b/crates/meep-durable/Cargo.toml
new file mode 100644
index 0000000..ef7d8dc
--- /dev/null
+++ b/crates/meep-durable/Cargo.toml
@@ -0,0 +1,23 @@
+[package]
+name = "meep-durable"
+version = "0.0.0"
+edition.workspace = true
+rust-version.workspace = true
+license.workspace = true
+publish.workspace = true
+
+[lints]
+workspace = true
+
+[features]
+# Test-only: record every folder flush (`probe`). Never default, never in a release build (FOUND-07).
+probe = []
+
+# Standard library only: no third-party crate and no unsafe code (VZ-01; WDP-7c Revision 3, N1).
+[dependencies]
+
+[dev-dependencies]
+# The flush probe's tests run with a plain `cargo test -p meep-durable`; a dev-only edge, so a release build
+# never sees it (FOUND-07; review F34, as meep-core does).
+meep-durable = { path = ".", version = "0.0.0", features = ["probe"] }
+tempfile = "3"
diff --git a/crates/meep-durable/src/lib.rs b/crates/meep-durable/src/lib.rs
new file mode 100644
index 0000000..eaaff5f
--- /dev/null
+++ b/crates/meep-durable/src/lib.rs
@@ -0,0 +1,208 @@
+//! Making name changes in a folder durable, the same way everywhere Meep needs it (spec 002
+//! FOUND-06, FR-043; WDP-7c Revision 3, N1 and N8). One owner for one decision: the backup writer,
+//! the first run and the key-slot rewrap use these, and so will restore.
+//!
+//! What each platform promises:
+//! - **Unix:** a folder is opened and `fsync`ed, which POSIX documents as making its entries
+//!   durable.
+//! - **Windows:** a folder is opened with `GENERIC_READ | GENERIC_WRITE` and
+//!   `FILE_FLAG_BACKUP_SEMANTICS` (`CreateFileW` documents that flag as needed to open a folder) and
+//!   flushed with `FlushFileBuffers` (`sync_all`). Microsoft does not document that this persists
+//!   name changes, nor that NTFS recovers them in the order they were made. It is the strongest
+//!   step available without unsafe code, so callers never rely on ordering alone: a recovery checks
+//!   what is on disk (WDP-7c Revision 3).
+#![forbid(unsafe_code)]
+
+use std::fs;
+use std::io;
+use std::path::Path;
+
+/// The test-only marker the release check looks for (FOUND-07): present only with `probe`.
+#[cfg(feature = "probe")]
+#[used]
+static PROBE_MARKER: &str = "MEEP_TEST_FEATURE_DURABLE_PROBE";
+
+/// The test-only features of meep-durable compiled in, as `crate/feature`, for the start-up guard in
+/// meep-storage (FOUND-07 item 3, D13c; review F33). Empty in a product build.
+pub fn compiled_test_features() -> Vec<&'static str> {
+    // Stub until S2: reports nothing.
+    Vec::new()
+}
+
+/// Flush `dir`, so the names created, renamed or removed in it survive a power loss as far as the
+/// platform allows. An error is returned, never swallowed: a folder that cannot be opened or
+/// flushed is not durable.
+pub fn sync_dir(dir: &Path) -> io::Result<()> {
+    // Stub until S2: does nothing, as Windows did before.
+    let _ = dir;
+    Ok(())
+}
+
+/// Remove `path`, which must be in `dir`, if it is there, then flush `dir`. A file already gone
+/// is not an error; a folder that cannot be flushed is.
+pub fn remove_durably(dir: &Path, path: &Path) -> io::Result<()> {
+    // Stub until S2: removes, never flushes.
+    let _ = dir;
+    remove_if_present(path)
+}
+
+/// What `rename_no_replace` does where the file system has no hard links (FAT32 and exFAT, for example a
+/// USB stick), where the no-replace link cannot be made.
+#[derive(Debug, Clone, Copy, PartialEq, Eq)]
+pub enum NoLinks {
+    /// Fail, changing nothing. A restore uses this: its store folder must support links (WDP-7c, X10).
+    Refuse,
+    /// Check the name is free, then rename. The window left is another program creating that exact name in
+    /// between. The backup writer uses this, so a backup can go to a USB stick (owner decision D158).
+    CheckThenRename,
+}
+
+/// What `rename_no_replace` did, once the new name exists. Errors are returned only while the new name does
+/// not exist yet; from then on the facts are reported, and the caller decides what they mean.
+#[derive(Debug, Clone, Copy, PartialEq, Eq)]
+pub struct Moved {
+    /// A hard link was made, so the file had a name at every point; `false` means the `CheckThenRename` path.
+    pub linked: bool,
+    /// The old name could not be removed, so the file has both names, with equal content.
+    pub source_kept: bool,
+    /// Every folder flush succeeded. `false` means the names are in place but may not survive a power loss.
+    pub flushed: bool,
+}
+
+/// Give the file at `from` the name `to`, never replacing a file already called `to`
+/// (`std::fs::rename` replaces it, on every platform), and durably. In order:
+/// 1. link `to` to the same file, which fails if `to` exists;
+/// 2. flush `to`'s folder, so the new name is on disk;
+/// 3. remove `from`;
+/// 4. flush `from`'s folder.
+///
+/// The file has a durable name at every point (WDP-7c Revision 4, X3): without step 2, a power loss that kept
+/// the removal and lost the link would leave the file under neither name. A stop between steps 1 and 3 leaves
+/// both names on one file, with equal content, which the caller resolves from what is on disk. One owner for
+/// this operation: the backup writer publishes with it, and restore moves files with it (review F35).
+pub fn rename_no_replace(from: &Path, to: &Path, no_links: NoLinks) -> io::Result<Moved> {
+    rename_no_replace_with(from, to, no_links, || {})
+}
+
+/// `rename_no_replace`, calling `linked` once the new name is flushed and before the old name is removed: the
+/// moment the file has both names. A caller puts its own crash-test point there (the writer's
+/// `backup.published`), so a kill can be tested in that window without this crate knowing about failpoints.
+/// Not called on the `CheckThenRename` path, which has no such moment.
+pub fn rename_no_replace_with(
+    from: &Path,
+    to: &Path,
+    no_links: NoLinks,
+    linked: impl FnOnce(),
+) -> io::Result<Moved> {
+    // Stub until S2: replaces, as `std::fs::rename` does, and flushes nothing.
+    let _ = no_links;
+    fs::rename(from, to)?;
+    linked();
+    Ok(Moved {
+        linked: true,
+        source_kept: false,
+        flushed: true,
+    })
+}
+
+/// Whether a failed `hard_link` means this file system has no hard links, and nothing else:
+/// `ErrorKind::Unsupported`, or the operating system's own "not supported" code. Linux returns EPERM for a
+/// link on FAT (link(2)); a real permission problem then fails again at the rename, so the fallback never
+/// hides it.
+pub fn links_unsupported(e: &io::Error) -> bool {
+    if e.kind() == io::ErrorKind::Unsupported {
+        return true;
+    }
+    let Some(code) = e.raw_os_error() else {
+        return false;
+    };
+    // Windows: ERROR_INVALID_FUNCTION (1) and ERROR_NOT_SUPPORTED (50), as FAT and exFAT return.
+    #[cfg(windows)]
+    let unsupported = [1, 50];
+    // EPERM (1) and EOPNOTSUPP (95) on Linux; EPERM (1) and ENOTSUP (45) on macOS.
+    #[cfg(target_os = "linux")]
+    let unsupported = [1, 95];
+    #[cfg(target_os = "macos")]
+    let unsupported = [1, 45];
+    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
+    let unsupported: [i32; 0] = [];
+    unsupported.contains(&code)
+}
+
+/// Create a new file at `path` that only its owner can read: `create_new`, so an existing name is never
+/// opened, and mode 0600 on Unix from its first byte, whatever the umask allows. Windows has no mode bits;
+/// there the file takes the protection of its folder (FR-003). One owner for the store, its key slots and
+/// the backup writer (review F7).
+pub fn create_owner_only(path: &Path) -> io::Result<fs::File> {
+    let mut options = fs::OpenOptions::new();
+    options.write(true).create_new(true);
+    #[cfg(unix)]
+    {
+        use std::os::unix::fs::OpenOptionsExt;
+        options.mode(0o600);
+    }
+    options.open(path)
+}
+
+/// Remove the file at `path`; a file already gone is not an error (review F7).
+pub fn remove_if_present(path: &Path) -> io::Result<()> {
+    match fs::remove_file(path) {
+        Ok(()) => Ok(()),
+        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
+        Err(e) => Err(e),
+    }
+}
+
+/// Test-only: a record of every folder flush made on this thread, with the names the folder held
+/// at that moment, so a test can show a flush happened and what it made durable (WDP-7c
+/// Revision 3, N1). Behind the `probe` feature, which only dev-dependencies turn on, so a release
+/// build never has it (FOUND-07).
+#[cfg(feature = "probe")]
+pub mod probe {
+    use std::cell::RefCell;
+    use std::path::{Path, PathBuf};
+
+    /// One flush: the folder, and its names, sorted.
+    #[derive(Debug, Clone, PartialEq, Eq)]
+    pub struct Flush {
+        pub dir: PathBuf,
+        pub names: Vec<String>,
+    }
+
+    thread_local! {
+        static FLUSHES: RefCell<Vec<Flush>> = const { RefCell::new(Vec::new()) };
+    }
+
+    #[allow(dead_code)] // called by `sync_dir` from S2
+    pub(crate) fn record(dir: &Path) {
+        let mut names: Vec<String> = std::fs::read_dir(dir)
+            .map(|entries| {
+                entries
+                    .filter_map(Result::ok)
+                    .map(|e| e.file_name().to_string_lossy().into_owned())
+                    .collect()
+            })
+            .unwrap_or_default();
+        names.sort();
+        FLUSHES.with(|f| {
+            f.borrow_mut().push(Flush {
+                dir: dir.to_path_buf(),
+                names,
+            });
+        });
+    }
+
+    /// Every flush recorded on this thread since the last call, oldest first.
+    pub fn take() -> Vec<Flush> {
+        FLUSHES.with(|f| std::mem::take(&mut *f.borrow_mut()))
+    }
+
+    /// The names held at each flush of `dir` since the last call, oldest first.
+    pub fn take_for(dir: &Path) -> Vec<Vec<String>> {
+        take()
+            .into_iter()
+            .filter(|f| f.dir == dir)
+            .map(|f| f.names)
+            .collect()
+    }
+}
diff --git a/crates/meep-durable/tests/durable.rs b/crates/meep-durable/tests/durable.rs
new file mode 100644
index 0000000..5598688
--- /dev/null
+++ b/crates/meep-durable/tests/durable.rs
@@ -0,0 +1,210 @@
+//! Durable folder changes (spec 002 FOUND-06, FR-043; WDP-7c Revision 3, N1 and N8). A function
+//! that did nothing would pass a test that only expects `Ok`, so each one is also shown failing
+//! where it must: a no-op cannot pass these.
+
+// ERR-01: tests may unwrap and expect.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+use meep_durable::{
+    Moved, NoLinks, create_owner_only, links_unsupported, remove_durably, remove_if_present,
+    rename_no_replace, sync_dir,
+};
+use std::fs;
+use std::io::ErrorKind;
+
+#[test]
+fn a_real_folder_is_flushed() {
+    let dir = tempfile::tempdir().unwrap();
+    fs::write(dir.path().join("a"), b"synthetic").unwrap();
+    sync_dir(dir.path()).unwrap();
+}
+
+/// N1 (break: `sync_dir` as a no-op): flushing opens a handle on the folder, so a missing folder
+/// is an error, not a silent success.
+#[test]
+fn a_missing_folder_cannot_be_flushed() {
+    let dir = tempfile::tempdir().unwrap();
+    let missing = dir.path().join("missing");
+    assert_eq!(sync_dir(&missing).unwrap_err().kind(), ErrorKind::NotFound);
+}
+
+/// N1: why the Windows branch needs its own flags. A plain read-only open of a folder is refused
+/// there, so the Unix way would fail on Windows, and the old code skipped it instead.
+#[cfg(windows)]
+#[test]
+fn on_windows_a_plain_open_of_a_folder_is_refused() {
+    let dir = tempfile::tempdir().unwrap();
+    assert!(fs::File::open(dir.path()).is_err());
+    sync_dir(dir.path()).unwrap();
+}
+
+#[test]
+fn a_file_is_removed_durably_and_a_missing_one_is_fine() {
+    let dir = tempfile::tempdir().unwrap();
+    let path = dir.path().join("marker");
+    fs::write(&path, b"").unwrap();
+    remove_durably(dir.path(), &path).unwrap();
+    assert!(!path.exists());
+    remove_durably(dir.path(), &path).unwrap();
+}
+
+/// N1 (break: the flush skipped after a removal): the folder is flushed even when the file is
+/// already gone, so a folder that cannot be opened is an error.
+#[test]
+fn a_removal_in_a_missing_folder_is_an_error() {
+    let dir = tempfile::tempdir().unwrap();
+    let missing = dir.path().join("missing");
+    assert!(remove_durably(&missing, &missing.join("marker")).is_err());
+}
+
+#[test]
+fn a_file_is_renamed() {
+    let dir = tempfile::tempdir().unwrap();
+    let from = dir.path().join("from");
+    let to = dir.path().join("to");
+    fs::write(&from, b"synthetic").unwrap();
+    let moved = rename_no_replace(&from, &to, NoLinks::Refuse).unwrap();
+    assert_eq!(
+        moved,
+        Moved {
+            linked: true,
+            source_kept: false,
+            flushed: true
+        }
+    );
+    assert!(!from.exists());
+    assert_eq!(fs::read(&to).unwrap(), b"synthetic");
+}
+
+/// N8 (break: `std::fs::rename`, which replaces): an existing name is never replaced, and both
+/// files are left as they were.
+#[test]
+fn an_existing_name_is_never_replaced() {
+    let dir = tempfile::tempdir().unwrap();
+    let from = dir.path().join("from");
+    let to = dir.path().join("to");
+    fs::write(&from, b"new").unwrap();
+    fs::write(&to, b"earlier").unwrap();
+    assert_eq!(
+        rename_no_replace(&from, &to, NoLinks::CheckThenRename)
+            .unwrap_err()
+            .kind(),
+        ErrorKind::AlreadyExists
+    );
+    assert_eq!(fs::read(&from).unwrap(), b"new");
+    assert_eq!(fs::read(&to).unwrap(), b"earlier");
+}
+
+#[test]
+fn a_missing_source_creates_nothing() {
+    let dir = tempfile::tempdir().unwrap();
+    let to = dir.path().join("to");
+    for no_links in [NoLinks::Refuse, NoLinks::CheckThenRename] {
+        assert!(rename_no_replace(&dir.path().join("from"), &to, no_links).is_err());
+        assert!(!to.exists());
+    }
+}
+
+/// N1: a flush is recorded with the names it made durable (the probe the callers' tests use).
+#[cfg(feature = "probe")]
+#[test]
+fn a_flush_is_recorded_with_the_names_it_made_durable() {
+    let dir = tempfile::tempdir().unwrap();
+    fs::write(dir.path().join("b"), b"").unwrap();
+    fs::write(dir.path().join("a"), b"").unwrap();
+    meep_durable::probe::take();
+    sync_dir(dir.path()).unwrap();
+    assert_eq!(
+        meep_durable::probe::take_for(dir.path()),
+        [vec!["a".to_string(), "b".to_string()]]
+    );
+    assert!(sync_dir(&dir.path().join("missing")).is_err());
+    assert!(
+        meep_durable::probe::take().is_empty(),
+        "a failed flush is not recorded"
+    );
+}
+
+/// WDP-7c Revision 4, X3 (breaks: no flush between the link and the removal; no flush after the
+/// removal): the new name is flushed before the old one is removed, so the file has a durable name
+/// at every point, then the removal is flushed. Across two folders, as a restore moves files.
+#[cfg(feature = "probe")]
+#[test]
+fn a_rename_flushes_the_new_name_before_removing_the_old_one() {
+    let dir = tempfile::tempdir().unwrap();
+    let old = dir.path().join("old");
+    fs::create_dir(&old).unwrap();
+    let from = dir.path().join("store.keys");
+    let to = old.join("store.keys");
+    fs::write(&from, b"synthetic").unwrap();
+    meep_durable::probe::take();
+    rename_no_replace(&from, &to, NoLinks::Refuse).unwrap();
+    let flushes: Vec<(std::path::PathBuf, Vec<String>)> = meep_durable::probe::take()
+        .into_iter()
+        .map(|f| (f.dir, f.names))
+        .collect();
+    assert_eq!(
+        flushes,
+        [
+            (old.clone(), vec!["store.keys".to_string()]),
+            (dir.path().to_path_buf(), vec!["old".to_string()]),
+        ],
+        "first the target folder with the new name, while the old name still exists; then the source folder without it"
+    );
+}
+
+/// Only an unsupported link takes the `CheckThenRename` fallback (moved from the writer, review F35): a
+/// real permission or I/O error never does.
+#[test]
+fn only_an_unsupported_link_takes_the_fallback() {
+    assert!(links_unsupported(&std::io::Error::from(
+        ErrorKind::Unsupported
+    )));
+    for kind in [
+        ErrorKind::AlreadyExists,
+        ErrorKind::NotFound,
+        ErrorKind::PermissionDenied,
+        ErrorKind::Other,
+    ] {
+        assert!(!links_unsupported(&std::io::Error::from(kind)), "{kind:?}");
+    }
+    #[cfg(windows)]
+    {
+        assert!(links_unsupported(&std::io::Error::from_raw_os_error(50)));
+        assert!(!links_unsupported(&std::io::Error::from_raw_os_error(5)));
+    }
+}
+
+/// FR-003 (review F7): an owner-only file is new, never an existing name opened.
+#[test]
+fn an_owner_only_file_is_always_new() {
+    let dir = tempfile::tempdir().unwrap();
+    let path = dir.path().join("store.keys");
+    drop(create_owner_only(&path).unwrap());
+    assert_eq!(
+        create_owner_only(&path).unwrap_err().kind(),
+        ErrorKind::AlreadyExists
+    );
+}
+
+/// FR-003: on Unix only its owner can read it, whatever the umask allows.
+#[cfg(unix)]
+#[test]
+fn an_owner_only_file_has_mode_0600() {
+    use std::os::unix::fs::PermissionsExt;
+    let dir = tempfile::tempdir().unwrap();
+    let path = dir.path().join("store.keys");
+    drop(create_owner_only(&path).unwrap());
+    assert_eq!(
+        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
+        0o600
+    );
+}
+
+#[test]
+fn removing_a_missing_file_is_fine_and_a_folder_is_not_removed() {
+    let dir = tempfile::tempdir().unwrap();
+    remove_if_present(&dir.path().join("missing")).unwrap();
+    assert!(remove_if_present(dir.path()).is_err());
+    assert!(dir.path().exists());
+}
diff --git a/crates/meep-storage/Cargo.toml b/crates/meep-storage/Cargo.toml
index bb09e0a..58e6d9e 100644
--- a/crates/meep-storage/Cargo.toml
+++ b/crates/meep-storage/Cargo.toml
@@ -42,6 +42,8 @@ rusqlite = { version = "0.43.0", features = ["bundled-sqlcipher-vendored-openssl
 rusqlite = { version = "0.43.0", features = ["bundled-sqlcipher"] }
 
 [dev-dependencies]
+# Test-only flush records, to show the first run and the rewrap flush their folder (FOUND-07).
+meep-durable = { path = "../meep-durable", version = "0.0.0", features = ["probe"] }
 # The saved-envelope property test (T055), as in meep-core.
 proptest = "1.12.0"
 
diff --git a/crates/meep-storage/src/slots.rs b/crates/meep-storage/src/slots.rs
index 6ce0d10..72a4568 100644
--- a/crates/meep-storage/src/slots.rs
+++ b/crates/meep-storage/src/slots.rs
@@ -425,6 +425,35 @@ mod tests {
         FixedClock::new(parse_rfc3339("2026-11-30T08:00:00Z").unwrap())
     }
 
+    /// WDP-7c Revision 3 N1 (break: no flush after the rename, as before on every platform): the
+    /// rewrapped file's name is flushed into the folder before `replace` returns.
+    #[test]
+    fn a_rewrap_is_flushed_into_the_folder() {
+        let dir = tempfile::tempdir().unwrap();
+        let data_key = DataKey::from_bytes([0x5A; 32]);
+        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), &clock()).unwrap();
+        let store_id = store.header().unwrap().store_id;
+        drop(store);
+        let old = KeychainKey::from_bytes(rand::random());
+        let recovery = RecoveryKey::from_bytes(rand::random());
+        create(dir.path(), &store_id, &data_key, &old, &recovery, &clock()).unwrap();
+        let new_bytes: [u8; 32] = rand::random();
+        meep_durable::probe::take();
+        replace(
+            dir.path(),
+            &data_key,
+            Method::Keychain,
+            &new_bytes,
+            None,
+            &clock(),
+        )
+        .unwrap();
+        let flushes = meep_durable::probe::take_for(dir.path());
+        let last = flushes.last().expect("a flush after the rename");
+        assert!(last.iter().any(|n| n == SLOTS_FILE), "{flushes:?}");
+        assert!(!last.iter().any(|n| n == "store.keys.new"), "{flushes:?}");
+    }
+
     /// FR-055, FOUND-12: replacing a slot rewraps the data key only. The database file is byte for
     /// byte unchanged, the new wrapping key opens the slot with a fresh nonce, the old one no
     /// longer does, and the other slot is untouched.
diff --git a/crates/meep-storage/tests/first_run.rs b/crates/meep-storage/tests/first_run.rs
index 88326be..f520edb 100644
--- a/crates/meep-storage/tests/first_run.rs
+++ b/crates/meep-storage/tests/first_run.rs
@@ -176,3 +176,27 @@ fn the_returned_key_opens_this_store_and_no_other_key_does() {
     ));
     assert_eq!(slots::read(dir.path()).unwrap().slots.len(), 2);
 }
+
+/// D26, WDP-7c Revision 3 N1 (breaks: the marker's creation not flushed; its removal not flushed,
+/// as on Windows before): the marker is made durable before the store is made, and its removal
+/// is made durable before the recovery key is returned.
+#[test]
+fn the_first_run_flushes_the_marker_before_the_store_and_its_removal_after() {
+    let dir = tempfile::tempdir().unwrap();
+    let keys = Keys::new();
+    meep_durable::probe::take();
+    let Started::Created { .. } = start(dir.path(), &keys, Recovery::NotGiven).unwrap() else {
+        panic!("the first start creates the store");
+    };
+    let flushes = meep_durable::probe::take_for(dir.path());
+    let first = flushes.first().expect("a flush after the marker");
+    assert!(first.iter().any(|n| n == CREATING_FILE), "{flushes:?}");
+    assert!(
+        !first.iter().any(|n| n == STORE_FILE || n == SLOTS_FILE),
+        "{flushes:?}"
+    );
+    let last = flushes.last().expect("a flush after the removal");
+    assert!(!last.iter().any(|n| n == CREATING_FILE), "{flushes:?}");
+    assert!(last.iter().any(|n| n == STORE_FILE), "{flushes:?}");
+    assert!(last.iter().any(|n| n == SLOTS_FILE), "{flushes:?}");
+}
diff --git a/crates/meep-storage/tests/test_features_guard.rs b/crates/meep-storage/tests/test_features_guard.rs
index c356eaf..f614950 100644
--- a/crates/meep-storage/tests/test_features_guard.rs
+++ b/crates/meep-storage/tests/test_features_guard.rs
@@ -25,7 +25,12 @@ const STORAGE_TEST_FEATURES: [&str; 3] = [
     "meep-storage/in-memory-key-store",
     "meep-storage/failpoints",
 ];
-const CORE_TEST_FEATURES: [&str; 2] = ["meep-core/testing", "meep-core/failpoints"];
+const CORE_TEST_FEATURES: [&str; 4] = [
+    "meep-core/testing",
+    "meep-core/failpoints",
+    "meep-durable/probe",
+    "meep-backup/failpoints",
+];
 
 /// D13a: with no test-only feature compiled in, the guard passes, release or not, variable or not.
 #[test]
@@ -140,3 +145,14 @@ fn store_create_follows_the_current_profile() {
         }
     }
 }
+
+/// FOUND-07 item 3, review F33 (break: the probe left out of `current`): a test build of storage compiles
+/// meep-durable's flush probe in (a dev-dependency), and the guard sees it, as every test-only feature.
+#[test]
+fn the_flush_probe_is_registered_with_the_guard() {
+    assert!(
+        BuildProfile::current()
+            .test_features
+            .contains(&"meep-durable/probe")
+    );
+}
````

- **S1.2** Commit S0.1 and S1.1 with the subject `Durability: folder-flush and no-replace tests first (002:T091, T041; D26; WDP-7c N1, X3; review F33, F35)`.
- **S1.3** First side: everything compiles. The new crate's functions are stubs that keep the old behaviour. Exactly these tests fail:
  - `durable`: `a_flush_is_recorded_with_the_names_it_made_durable`, `a_missing_folder_cannot_be_flushed`, `a_removal_in_a_missing_folder_is_an_error`, `a_rename_flushes_the_new_name_before_removing_the_old_one` and `an_existing_name_is_never_replaced`;
  - `write_verify`: `the_final_name_is_flushed_into_its_folder`;
  - `first_run`: `the_first_run_flushes_the_marker_before_the_store_and_its_removal_after`;
  - `test_features_guard`: `the_flush_probe_is_registered_with_the_guard`;
  - storage `--lib`: `slots::tests::a_rewrap_is_flushed_into_the_folder`.

## S2. The crate, the callers and the guard

- **S2.1** Apply:

````diff
diff --git a/.github/scripts/check-release-features.sh b/.github/scripts/check-release-features.sh
index 3d10f09..4f492f4 100644
--- a/.github/scripts/check-release-features.sh
+++ b/.github/scripts/check-release-features.sh
@@ -4,8 +4,9 @@
 # Fails closed (PL-56): a missing tool, a failed cargo call or an empty artifact scan is a failure, never a pass.
 set -euo pipefail
 # ERR-01 item 9: the fault-injection (failpoints) and fake-store (testing) features are test-only too.
-FEATURES="plaintext-test-store in-memory-key-store failpoints testing"
-MARKERS="MEEP_TEST_FEATURE_PLAINTEXT_STORE MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE MEEP_TEST_FEATURE_TESTING MEEP_TEST_FEATURE_FAILPOINTS"
+# meep-durable's flush probe is test-only too (review F33).
+FEATURES="plaintext-test-store in-memory-key-store failpoints testing probe"
+MARKERS="MEEP_TEST_FEATURE_PLAINTEXT_STORE MEEP_TEST_FEATURE_IN_MEMORY_KEY_STORE MEEP_TEST_FEATURE_TESTING MEEP_TEST_FEATURE_FAILPOINTS MEEP_TEST_FEATURE_DURABLE_PROBE MEEP_TEST_FEATURE_BACKUP_FAILPOINTS"
 
 if [ ! -f Cargo.toml ]; then
   echo "No Cargo.toml yet; release-feature check skipped."
diff --git a/crates/meep-backup/Cargo.toml b/crates/meep-backup/Cargo.toml
index 1e53876..b3dee06 100644
--- a/crates/meep-backup/Cargo.toml
+++ b/crates/meep-backup/Cargo.toml
@@ -16,6 +16,8 @@ failpoints = ["meep-core/failpoints"]
 
 [dependencies]
 meep-core = { path = "../meep-core", version = "0.0.0" }
+# Folder flushes and no-replace renames, one owner for both crates (WDP-7c Revision 3, N1).
+meep-durable = { path = "../meep-durable", version = "0.0.0" }
 serde = { version = "1", features = ["derive"] }
 zip = { version = "9.8.0", default-features = false, features = ["deflate"] }
 schemars = "1.2.3"
diff --git a/crates/meep-backup/src/lib.rs b/crates/meep-backup/src/lib.rs
index bc6a7dd..148d4fe 100644
--- a/crates/meep-backup/src/lib.rs
+++ b/crates/meep-backup/src/lib.rs
@@ -21,3 +21,18 @@ pub use archive::build_archive;
 pub use ledger::last_backup_message;
 pub use manifest::{FORMAT_VERSION, check_fragment_versions, read_archive_manifest, read_manifest};
 pub use writer::{BackupOutcome, write_backup};
+
+/// The test-only marker the release check looks for (FOUND-07): present only with `failpoints`.
+#[cfg(feature = "failpoints")]
+#[used]
+static FAILPOINTS_MARKER: &str = "MEEP_TEST_FEATURE_BACKUP_FAILPOINTS";
+
+/// The test-only features of meep-backup compiled in, as `crate/feature`, for the start-up guard in
+/// meep-storage (FOUND-07 item 3, D13c; review F33). Empty in a product build.
+pub fn compiled_test_features() -> Vec<&'static str> {
+    if cfg!(feature = "failpoints") {
+        vec!["meep-backup/failpoints"]
+    } else {
+        Vec::new()
+    }
+}
diff --git a/crates/meep-backup/src/writer.rs b/crates/meep-backup/src/writer.rs
index 778079b..dc4b188 100644
--- a/crates/meep-backup/src/writer.rs
+++ b/crates/meep-backup/src/writer.rs
@@ -20,8 +20,9 @@ use meep_core::fragment::{BackupFragment, Snapshot};
 use meep_core::ids::RecordId;
 use meep_core::messages::{MessageId, OwnerMessage};
 use meep_core::ports::BackupLedger;
+use meep_durable::NoLinks;
 use std::collections::BTreeSet;
-use std::fs::{self, OpenOptions};
+use std::fs;
 use std::io::{self, Write};
 use std::path::Path;
 use time::{OffsetDateTime, UtcOffset};
@@ -150,39 +151,27 @@ pub fn write_backup(
 /// on panic without running Drop, and a crash or kill does not run it either: there the next
 /// backup's D103-A sweep removes the stale partial.
 ///
-/// Durability: these steps give process-crash ordering. Power-loss durability rests on the order
-/// `sync_all` on the partial, then the hard link, then the folder sync on POSIX, checked by
-/// review (WDP-7b 7b2c Revision 1, item 5).
+/// Durability: `sync_all` on the partial, then `meep_durable::rename_no_replace`, which links the final
+/// name, flushes the folder, removes the partial and flushes again, on every platform (WDP-7c Revision 3, N1;
+/// Revision 4, X3). Microsoft does not document that a folder flush persists names; that residual is stated
+/// in WDP-7c.
 struct PartialFile<'a> {
     path: &'a Path,
     armed: bool,
 }
 
 impl<'a> PartialFile<'a> {
-    /// Create `path` with `create_new` (mode 0600 on POSIX), returning the guard and the handle.
+    /// Create `path` new and owner-only (`meep_durable::create_owner_only`): the backup is plain
+    /// (FOUND-02), so on POSIX only its owner may read it, whatever the umask allows (review round 2). The
+    /// final name shares these permissions.
     fn create(path: &'a Path) -> Result<(PartialFile<'a>, fs::File), Error> {
-        let mut options = OpenOptions::new();
-        options.write(true).create_new(true);
-        // The backup is plain (FOUND-02): on POSIX only its owner may read it, whatever the
-        // umask allows (review round 2). The hard link shares these permissions.
-        #[cfg(unix)]
-        {
-            use std::os::unix::fs::OpenOptionsExt;
-            options.mode(0o600);
-        }
-        let file = options.open(path).map_err(|e| io_failed(e.kind()))?;
+        let file = meep_durable::create_owner_only(path).map_err(|e| io_failed(e.kind()))?;
         Ok((PartialFile { path, armed: true }, file))
     }
 
-    /// After a hard-link publish the partial is a second name for the finished file: remove it
-    /// now. Returns whether it is still there (reported, never a failure).
-    fn release_linked(mut self) -> bool {
-        self.armed = false;
-        fs::remove_file(self.path).is_err() && self.path.exists()
-    }
-
-    /// After a rename publish the partial name no longer exists, so there is nothing to own.
-    fn release_renamed(mut self) {
+    /// Once the file has its final name, `rename_no_replace` has removed the partial name (or reported that
+    /// it could not), so there is nothing left to own.
+    fn release(mut self) {
         self.armed = false;
     }
 }
@@ -225,85 +214,17 @@ fn write_verify_publish(
     point("backup.verified")?;
 
     point("backup.publish")?;
-    let published = publish(partial, final_path)?;
-    sync_folder(final_path);
-    let _ = point("backup.published");
-    let kept = match published {
-        Published::Linked => owned.release_linked(),
-        Published::Renamed => {
-            owned.release_renamed();
-            false
-        }
-    };
-    Ok((manifest, kept))
-}
-
-/// How `publish` gave the file its final name.
-#[derive(Debug, Clone, Copy, PartialEq, Eq)]
-enum Published {
-    /// A hard link: the partial is a second name for the same file.
-    Linked,
-    /// A rename, where the file system has no hard links: the partial name is gone.
-    Renamed,
-}
-
-/// Give the verified file its final name without ever replacing a file (FR-043). A hard link
-/// fails if the name exists (link(2), CreateHardLinkW). Where the file system has no hard links
-/// (FAT32 and exFAT, for example a USB stick), the name is checked and the file renamed; the
-/// window left is another program creating that exact name in between. Meep cannot race itself:
-/// the store lock admits one running copy (FR-024).
-fn publish(partial: &Path, final_path: &Path) -> Result<Published, Error> {
-    match fs::hard_link(partial, final_path) {
-        Ok(()) => Ok(Published::Linked),
-        Err(e) if links_unsupported(&e) => {
-            if final_path.exists() {
-                return Err(io_failed(io::ErrorKind::AlreadyExists));
-            }
-            fs::rename(partial, final_path)
-                .map(|()| Published::Renamed)
-                .map_err(|e| io_failed(e.kind()))
-        }
-        // The name is taken, the partial vanished, permission, I/O: the backup did not finish.
-        Err(e) => Err(io_failed(e.kind())),
-    }
-}
-
-/// Whether a failed `hard_link` means this file system has no hard links (review S1), so the
-/// fallback may run, and nothing else: `ErrorKind::Unsupported`, or the operating system's own
-/// "not supported" code. Linux returns EPERM for a link on FAT (link(2)); a real permission
-/// problem then fails again at the rename, so the fallback never hides it.
-fn links_unsupported(e: &io::Error) -> bool {
-    if e.kind() == io::ErrorKind::Unsupported {
-        return true;
-    }
-    let Some(code) = e.raw_os_error() else {
-        return false;
-    };
-    // Windows: ERROR_INVALID_FUNCTION (1) and ERROR_NOT_SUPPORTED (50), as FAT and exFAT return.
-    #[cfg(windows)]
-    let unsupported = [1, 50];
-    // EPERM (1) and EOPNOTSUPP (95) on Linux; EPERM (1) and ENOTSUP (45) on macOS.
-    #[cfg(target_os = "linux")]
-    let unsupported = [1, 95];
-    #[cfg(target_os = "macos")]
-    let unsupported = [1, 45];
-    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
-    let unsupported: [i32; 0] = [];
-    unsupported.contains(&code)
-}
-
-/// On POSIX, flush the folder so the new name survives a crash. Windows cannot open a folder to
-/// flush it, and NTFS makes the name durable once the call returns. A failure here leaves a
-/// verified file in place, so it is not an error.
-fn sync_folder(final_path: &Path) {
-    #[cfg(unix)]
-    if let Some(dir) = final_path.parent()
-        && let Ok(folder) = std::fs::File::open(dir)
-    {
-        let _ = folder.sync_all();
-    }
-    #[cfg(not(unix))]
-    let _ = final_path;
+    // FR-043: the final name is never a replaced file. Where the folder has no hard links (a USB stick), the
+    // name is checked and the file renamed (owner decision D158). A flush that fails after the name exists
+    // leaves a verified file in place, so it is not an error.
+    // `backup.published` fires while the file has both names, as before (T8 kills there).
+    let moved =
+        meep_durable::rename_no_replace_with(partial, final_path, NoLinks::CheckThenRename, || {
+            let _ = point("backup.published");
+        })
+        .map_err(|e| io_failed(e.kind()))?;
+    owned.release();
+    Ok((manifest, moved.source_kept))
 }
 
 /// Remove `meep-backup-<8 digits>T<6 digits>Z.zip.partial` files in `target_dir`, and nothing
@@ -459,7 +380,7 @@ mod tests {
     // ERR-01: tests may unwrap and expect.
     #![allow(clippy::unwrap_used, clippy::expect_used)]
 
-    use super::{Class, classify, count_unreadable, is_stale_partial, links_unsupported, publish};
+    use super::{Class, classify, count_unreadable, is_stale_partial};
     use meep_core::address::Address;
     use meep_core::clock::{FixedClock, parse_rfc3339};
     use meep_core::detail::DetailKey;
@@ -468,7 +389,6 @@ mod tests {
     use meep_core::ids::{AccountId, RecordId};
     use meep_core::ports::{ChangeLog, Envelope, Provenance, Record, RecordStore};
     use meep_core::testing::{FakeSnapshot, FakeStore};
-    use std::io::ErrorKind;
     use std::sync::Arc;
 
     /// Review item 8: every error from building the archive has one place, and a new variant does
@@ -534,45 +454,6 @@ mod tests {
         }
     }
 
-    /// Review S1: only "this file system has no hard links" lets the fallback run.
-    #[test]
-    fn only_an_unsupported_link_takes_the_fallback() {
-        use std::io;
-        assert!(links_unsupported(&io::Error::from(
-            io::ErrorKind::Unsupported
-        )));
-        for kind in [
-            io::ErrorKind::NotFound,
-            io::ErrorKind::PermissionDenied,
-            io::ErrorKind::AlreadyExists,
-            io::ErrorKind::StorageFull,
-        ] {
-            assert!(!links_unsupported(&io::Error::from(kind)), "{kind:?}");
-        }
-        #[cfg(windows)]
-        {
-            assert!(links_unsupported(&io::Error::from_raw_os_error(50)));
-            // ERROR_ACCESS_DENIED: a real refusal, not a missing feature.
-            assert!(!links_unsupported(&io::Error::from_raw_os_error(5)));
-        }
-    }
-
-    /// Review S1: a partial that vanished before publishing fails the backup; the fallback rename
-    /// is not tried.
-    #[test]
-    fn a_vanished_partial_fails_publishing() {
-        let dir = tempfile::tempdir().unwrap();
-        let partial = dir.path().join("b.zip.partial");
-        let final_path = dir.path().join("b.zip");
-        assert_eq!(
-            publish(&partial, &final_path),
-            Err(Error::BackupFailed {
-                cause: Cause::Io(ErrorKind::NotFound)
-            })
-        );
-        assert!(!final_path.exists());
-    }
-
     /// Review: the count is the distinct records that could not be read: the rows left out, every
     /// listed record whose read fails, and the one a fragment reported, counted once.
     #[test]
@@ -643,33 +524,4 @@ mod tests {
             self.inner.key_destroyed()
         }
     }
-
-    /// FR-043, Revision 1 item 3 (break: `rename` in place of `hard_link`): publishing never
-    /// replaces a file that already holds the final name, even when it appears after the early
-    /// check, and the file left there is untouched.
-    #[test]
-    fn publishing_never_replaces_an_existing_file() {
-        let dir = tempfile::tempdir().unwrap();
-        let partial = dir.path().join("b.zip.partial");
-        let final_path = dir.path().join("b.zip");
-        std::fs::write(&partial, b"new").unwrap();
-        std::fs::write(&final_path, b"earlier").unwrap();
-        assert_eq!(
-            publish(&partial, &final_path),
-            Err(Error::BackupFailed {
-                cause: Cause::Io(ErrorKind::AlreadyExists)
-            })
-        );
-        assert_eq!(std::fs::read(&final_path).unwrap(), b"earlier");
-    }
-
-    #[test]
-    fn publishing_to_a_free_name_gives_the_file_that_name() {
-        let dir = tempfile::tempdir().unwrap();
-        let partial = dir.path().join("b.zip.partial");
-        let final_path = dir.path().join("b.zip");
-        std::fs::write(&partial, b"new").unwrap();
-        publish(&partial, &final_path).unwrap();
-        assert_eq!(std::fs::read(&final_path).unwrap(), b"new");
-    }
 }
diff --git a/crates/meep-durable/src/lib.rs b/crates/meep-durable/src/lib.rs
index eaaff5f..5e8ba56 100644
--- a/crates/meep-durable/src/lib.rs
+++ b/crates/meep-durable/src/lib.rs
@@ -25,25 +25,52 @@ static PROBE_MARKER: &str = "MEEP_TEST_FEATURE_DURABLE_PROBE";
 /// The test-only features of meep-durable compiled in, as `crate/feature`, for the start-up guard in
 /// meep-storage (FOUND-07 item 3, D13c; review F33). Empty in a product build.
 pub fn compiled_test_features() -> Vec<&'static str> {
-    // Stub until S2: reports nothing.
-    Vec::new()
+    if cfg!(feature = "probe") {
+        vec!["meep-durable/probe"]
+    } else {
+        Vec::new()
+    }
 }
 
 /// Flush `dir`, so the names created, renamed or removed in it survive a power loss as far as the
 /// platform allows. An error is returned, never swallowed: a folder that cannot be opened or
 /// flushed is not durable.
 pub fn sync_dir(dir: &Path) -> io::Result<()> {
-    // Stub until S2: does nothing, as Windows did before.
-    let _ = dir;
+    open_dir(dir)?.sync_all()?;
+    #[cfg(feature = "probe")]
+    probe::record(dir);
     Ok(())
 }
 
+#[cfg(unix)]
+fn open_dir(dir: &Path) -> io::Result<fs::File> {
+    fs::File::open(dir)
+}
+
+#[cfg(windows)]
+fn open_dir(dir: &Path) -> io::Result<fs::File> {
+    use std::os::windows::fs::OpenOptionsExt;
+    // winnt.h; `FlushFileBuffers` needs a handle with write access.
+    const GENERIC_READ: u32 = 0x8000_0000;
+    const GENERIC_WRITE: u32 = 0x4000_0000;
+    // winbase.h; without it, a folder cannot be opened at all.
+    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
+    fs::OpenOptions::new()
+        .access_mode(GENERIC_READ | GENERIC_WRITE)
+        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
+        .open(dir)
+}
+
+#[cfg(not(any(unix, windows)))]
+fn open_dir(_dir: &Path) -> io::Result<fs::File> {
+    Err(io::Error::from(io::ErrorKind::Unsupported))
+}
+
 /// Remove `path`, which must be in `dir`, if it is there, then flush `dir`. A file already gone
 /// is not an error; a folder that cannot be flushed is.
 pub fn remove_durably(dir: &Path, path: &Path) -> io::Result<()> {
-    // Stub until S2: removes, never flushes.
-    let _ = dir;
-    remove_if_present(path)
+    remove_if_present(path)?;
+    sync_dir(dir)
 }
 
 /// What `rename_no_replace` does where the file system has no hard links (FAT32 and exFAT, for example a
@@ -94,14 +121,30 @@ pub fn rename_no_replace_with(
     no_links: NoLinks,
     linked: impl FnOnce(),
 ) -> io::Result<Moved> {
-    // Stub until S2: replaces, as `std::fs::rename` does, and flushes nothing.
-    let _ = no_links;
-    fs::rename(from, to)?;
+    match fs::hard_link(from, to) {
+        Ok(()) => {}
+        Err(e) if no_links == NoLinks::CheckThenRename && links_unsupported(&e) => {
+            if fs::symlink_metadata(to).is_ok() {
+                return Err(io::Error::from(io::ErrorKind::AlreadyExists));
+            }
+            fs::rename(from, to)?;
+            let flushed = sync_dir(parent(to)).is_ok() && sync_dir(parent(from)).is_ok();
+            return Ok(Moved {
+                linked: false,
+                source_kept: false,
+                flushed,
+            });
+        }
+        Err(e) => return Err(e),
+    }
+    let target_flushed = sync_dir(parent(to)).is_ok();
     linked();
+    let source_kept = fs::remove_file(from).is_err() && fs::symlink_metadata(from).is_ok();
+    let source_flushed = source_kept || sync_dir(parent(from)).is_ok();
     Ok(Moved {
         linked: true,
-        source_kept: false,
-        flushed: true,
+        source_kept,
+        flushed: target_flushed && source_flushed,
     })
 }
 
@@ -153,6 +196,14 @@ pub fn remove_if_present(path: &Path) -> io::Result<()> {
     }
 }
 
+/// The folder a path's name lives in; a bare name lives in the current folder.
+fn parent(path: &Path) -> &Path {
+    match path.parent() {
+        Some(dir) if !dir.as_os_str().is_empty() => dir,
+        _ => Path::new("."),
+    }
+}
+
 /// Test-only: a record of every folder flush made on this thread, with the names the folder held
 /// at that moment, so a test can show a flush happened and what it made durable (WDP-7c
 /// Revision 3, N1). Behind the `probe` feature, which only dev-dependencies turn on, so a release
@@ -173,7 +224,6 @@ pub mod probe {
         static FLUSHES: RefCell<Vec<Flush>> = const { RefCell::new(Vec::new()) };
     }
 
-    #[allow(dead_code)] // called by `sync_dir` from S2
     pub(crate) fn record(dir: &Path) {
         let mut names: Vec<String> = std::fs::read_dir(dir)
             .map(|entries| {
diff --git a/crates/meep-storage/Cargo.toml b/crates/meep-storage/Cargo.toml
index 58e6d9e..daf33ec 100644
--- a/crates/meep-storage/Cargo.toml
+++ b/crates/meep-storage/Cargo.toml
@@ -11,6 +11,8 @@ workspace = true
 
 [dependencies]
 meep-core = { path = "../meep-core", version = "0.0.0" }
+# Folder flushes, one owner for both crates (WDP-7c Revision 3, N1).
+meep-durable = { path = "../meep-durable", version = "0.0.0" }
 keyring = "4.2.0"
 # Windows keychain entries are written with `Local` persistence (owner D21-A, PLAN-15, T048).
 keyring-core = "1.1.0"
diff --git a/crates/meep-storage/src/slots.rs b/crates/meep-storage/src/slots.rs
index 72a4568..ad85434 100644
--- a/crates/meep-storage/src/slots.rs
+++ b/crates/meep-storage/src/slots.rs
@@ -136,7 +136,7 @@ pub fn create(
     };
     let bytes = encode(&slots)?;
     let path = dir.join(SLOTS_FILE);
-    let mut file = match owner_only_new_file().open(&path) {
+    let mut file = match meep_durable::create_owner_only(&path) {
         Ok(file) => file,
         Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(Error::StoreExists),
         Err(e) => return Err(io_failed(&e)),
@@ -249,7 +249,7 @@ pub(crate) fn replace(
         Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
         Err(e) => return Err(io_failed(&e)),
     }
-    let written = owner_only_new_file().open(&staged).and_then(|mut file| {
+    let written = meep_durable::create_owner_only(&staged).and_then(|mut file| {
         file.write_all(&bytes)?;
         file.sync_all()
     });
@@ -257,21 +257,10 @@ pub(crate) fn replace(
         let _ = std::fs::remove_file(&staged);
         return Err(io_failed(&e));
     }
-    std::fs::rename(&staged, &path).map_err(|e| io_failed(&e))
-}
-
-/// Options for a new key-slot file: it must not exist yet, and on Unix it is made with mode 0600, so
-/// only the owner can read it from its first byte (FR-003). Windows has no mode bits; there the file
-/// takes the protection of the store folder, as `store.db` does.
-fn owner_only_new_file() -> std::fs::OpenOptions {
-    let mut options = std::fs::OpenOptions::new();
-    options.write(true).create_new(true);
-    #[cfg(unix)]
-    {
-        use std::os::unix::fs::OpenOptionsExt;
-        options.mode(0o600);
-    }
-    options
+    std::fs::rename(&staged, &path).map_err(|e| io_failed(&e))?;
+    // The new name is flushed into the folder, so a power loss cannot bring back the old slot file
+    // after this returns (WDP-7c Revision 3, N1).
+    meep_durable::sync_dir(dir).map_err(|e| io_failed(&e))
 }
 
 /// Seal the data key for one slot: XChaCha20-Poly1305, a fresh random nonce, and associated data
diff --git a/crates/meep-storage/src/startup.rs b/crates/meep-storage/src/startup.rs
index fda8a2f..0e05032 100644
--- a/crates/meep-storage/src/startup.rs
+++ b/crates/meep-storage/src/startup.rs
@@ -507,35 +507,29 @@ fn make_dir(dir: &Path) -> Result<(), Error> {
     builder.create(dir).map_err(|e| io_failed(&e))
 }
 
+/// Create the first-run marker, durably: its name is flushed into the folder before anything else
+/// is made, so a power loss cannot keep a new store and lose the marker (WDP-7c Revision 3, N1).
 fn write_marker(path: &Path) -> Result<(), Error> {
     let file = std::fs::OpenOptions::new()
         .write(true)
         .create_new(true)
         .open(path)
         .map_err(|e| io_failed(&e))?;
-    file.sync_all().map_err(|e| io_failed(&e))
+    file.sync_all().map_err(|e| io_failed(&e))?;
+    match path.parent() {
+        Some(dir) => meep_durable::sync_dir(dir).map_err(|e| io_failed(&e)),
+        None => Ok(()),
+    }
 }
 
-/// Remove `path` and, where the platform allows it, make the removal durable before returning.
+/// Remove `path` and make the removal durable before returning, on every platform (WDP-7c
+/// Revision 3, N1: this was POSIX-only, and Windows skipped the flush).
 fn remove_durably(dir: &Path, path: &Path) -> Result<(), Error> {
-    remove_if_present(path)?;
-    #[cfg(unix)]
-    {
-        std::fs::File::open(dir)
-            .and_then(|d| d.sync_all())
-            .map_err(|e| io_failed(&e))?;
-    }
-    #[cfg(not(unix))]
-    let _ = dir;
-    Ok(())
+    meep_durable::remove_durably(dir, path).map_err(|e| io_failed(&e))
 }
 
 fn remove_if_present(path: &Path) -> Result<(), Error> {
-    match std::fs::remove_file(path) {
-        Ok(()) => Ok(()),
-        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
-        Err(e) => Err(io_failed(&e)),
-    }
+    meep_durable::remove_if_present(path).map_err(|e| io_failed(&e))
 }
 
 /// Whether the database's log or shared-memory file is present in `dir`.
diff --git a/crates/meep-storage/src/store.rs b/crates/meep-storage/src/store.rs
index 583ba3e..da9de0d 100644
--- a/crates/meep-storage/src/store.rs
+++ b/crates/meep-storage/src/store.rs
@@ -190,14 +190,7 @@ impl Store {
         }
         // The file is made here, owner-only from its first byte, so SQLite gives its `-wal` and
         // `-shm` files the same mode (1155 S2.2, FR-003). `create_new` is also the existence check.
-        let mut options = std::fs::OpenOptions::new();
-        options.write(true).create_new(true);
-        #[cfg(unix)]
-        {
-            use std::os::unix::fs::OpenOptionsExt;
-            options.mode(0o600);
-        }
-        match options.open(&path) {
+        match meep_durable::create_owner_only(&path) {
             Ok(file) => drop(file),
             Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                 return Err(Error::StoreExists);
diff --git a/crates/meep-storage/src/test_features.rs b/crates/meep-storage/src/test_features.rs
index cc147d4..6909c5c 100644
--- a/crates/meep-storage/src/test_features.rs
+++ b/crates/meep-storage/src/test_features.rs
@@ -20,10 +20,13 @@ pub struct BuildProfile {
 }
 
 impl BuildProfile {
-    /// This build: its profile, the test-only features of meep-storage and meep-core that are
-    /// compiled in (D13c), and the test variable.
+    /// This build: its profile, the test-only features of meep-storage, meep-core, meep-durable and
+    /// (where linked) meep-backup that are compiled in (D13c; review F33), and the test variable.
     pub fn current() -> BuildProfile {
         let mut test_features = meep_core::compiled_test_features();
+        test_features.extend(meep_durable::compiled_test_features());
+        #[cfg(feature = "failpoints")]
+        test_features.extend(meep_backup::compiled_test_features());
         if cfg!(feature = "plaintext-test-store") {
             test_features.push("meep-storage/plaintext-test-store");
         }
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 03a0667..468ddd3 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -230,6 +230,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
   - **Note 2026-12-07 (owner, D104-A):** the owner approved the text as written, its rescue section included; the template and the published copy are that text, and `the_template_equals_the_owner_approved_text` pins its SHA-256.
 - [x] T091 [US5] Implement the backup writer in `crates/meep-backup/src/writer.rs` and `verify.rs`: temporary name, full verification, flush, rename, then record data-model.md store_header.last_successful_backup_at and append `backup_made`; the `backup-not-encrypted-warning` and `backup-made` messages are produced here (FR-023, FR-043, FR-044, PLAN-21, FOUND-06)
   - **Note 2026-12-08 (orchestrator, reversible):** done in 7b2b2: `meep_backup::write_backup` in `crates/meep-backup/src/writer.rs` and `verify.rs`. The file is written as `.partial`, closed, verified from disk, then published by hard link, which never replaces a file (check-then-rename where the file system has no links). Recording happens after publishing (D97-A, D98-A). D103-A cleanup; D145-C refusal (`BackupRecordsLeftOut`, interim text per D146-A; D148 open); D147 skips destroyed keys. T086 stays open; 7b2c closes it.
+  - **Note 2026-12-08 (orchestrator, reversible):** a durability defect fixed (WDP-7c Revision 3, N1; Revision 4, X3). The writer's folder flush after publishing was POSIX-only, so on Windows it did nothing; `std::fs::File::open` cannot open a folder there. It now goes through the new std-only crate `crates/meep-durable` (`sync_dir`, `remove_durably`, `rename_no_replace`), which opens a folder with write access and `FILE_FLAG_BACKUP_SEMANTICS` on Windows. The same fix covers the first-run marker (its creation is now flushed before the store is made, and its removal is flushed on every platform; D26), and the key-slot rewrap (`slots::replace`), which had no folder flush on any platform. A test-only probe (`meep-durable/probe`) records each flush with the names the folder held, so the tests show each flush happens and what it made durable. Microsoft does not document that a folder flush persists name changes or orders them; recovery logic therefore decides from what is on disk (WDP-7c).
 - [x] T092 [US5] Implement the as-of snapshot in `crates/meep-storage/src/records.rs` (one read transaction for the whole export) and the post-backup check that returns the time for `backup-changes-after` when a change is newer than as-of (FR-018, FR-041, FR-042, FOUND-06)
   - **Note 2026-12-07 (orchestrator, reversible):** 7b2a (WDP-7b addendum): the snapshot is `Records::snapshot` and `StoreSnapshot` in `crates/meep-storage/src/snapshot.rs`, on its own read-only connection opened with no lock held, its moment fixed under the write mutex, closing with an owed-checkpoint retry (D101-A); reads share the record store's `list_in` and `read_in`. The port gained `Snapshot::left_out`, counted once per snapshot (D51-C, D54-A; its meaning for a backup is D145), and the fake `FakeSnapshot::set_left_out`. Executive Coordination's review (revision 1, 12 items) is folded in. The post-backup check is `BackupLedger::changed_after` (7b1, D97-A); the writer (T091) calls both in 7b2b.
 - [ ] T093 [P] [US5] Write failing tests in `crates/meep-storage/tests/restore.rs` (5b, restore): restore into an empty store reproduces every record and re-exporting gives an equal backup; a non-empty store warns and requires "Replace everything"; "Replace everything" destroys the old keys and records and its outcome is stated in the owner-facing message (FR-017, FR-018, SC-004, NAMES-05)
````

- **S2.2** Commit with the subject `Durability: one durable rename, folder flushes on every platform, and the test-feature guard (002:T091, T041; D26; WDP-7c N1, X3; review F7, F25, F33, F34, F35)`.
- **S2.3** Second side: `cargo test -p meep-durable` gives 13 passed on every platform (one Windows-only test and one Unix-only test). `cargo test -p meep-storage --features failpoints` gives 206 passed.

## S3. Accept when

```bash
set -euo pipefail
count() { grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'; }
run() { local want="$1"; shift; local out; out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; count "$out" "$want"; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = ".github/scripts/check-release-features.sh Cargo.lock Cargo.toml crates/meep-backup/Cargo.toml crates/meep-backup/src/lib.rs crates/meep-backup/src/writer.rs crates/meep-backup/tests/write_verify.rs crates/meep-durable/Cargo.toml crates/meep-durable/src/lib.rs crates/meep-durable/tests/durable.rs crates/meep-storage/Cargo.toml crates/meep-storage/src/slots.rs crates/meep-storage/src/startup.rs crates/meep-storage/src/store.rs crates/meep-storage/src/test_features.rs crates/meep-storage/tests/first_run.rs crates/meep-storage/tests/test_features_guard.rs docs/directives/Meep-Directive-ORC_2026-12-08_0059-CT.md specs/002-foundation/tasks.md " ]
[ "$(git diff origin/main...HEAD -- Cargo.lock | grep -E '^[+-][^+-]')" = '+ "meep-durable",
+[[package]]
+name = "meep-durable"
+version = "0.0.0"
+dependencies = [
+ "meep-durable",
+ "tempfile",
+]
+ "meep-durable",' ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 486 --workspace
run 13 -p meep-durable
run 70 -p meep-backup
run 79 -p meep-backup --features failpoints
run 166 -p meep-core --features testing
run 201 -p meep-storage --features plaintext-test-store
run 228 -p meep-storage --features in-memory-key-store
run 206 -p meep-storage --features failpoints
out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; grep -x "35 scenarios (35 passed)" "$out"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
bash .github/scripts/check-unsound-offset.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

The counts are for Windows. Linux and macOS CI differ by the platform-only tests. `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`, so they run in CI.

**Clauses and fail-side breaks (each break applied alone and run mechanically; each test must compile and fail):**

| # | Clause | Break | Must fail |
|---|---|---|---|
| D1 | A folder flush opens a handle, so a missing folder is an error | `sync_dir` does nothing | `a_missing_folder_cannot_be_flushed` |
| D2 | A durable removal flushes even when the file is gone | the flush skipped | `a_removal_in_a_missing_folder_is_an_error` |
| D3 | An existing name is never replaced | `std::fs::rename` | `an_existing_name_is_never_replaced` |
| D4 | The probe records each flush | the record skipped | `a_flush_is_recorded_with_the_names_it_made_durable` |
| D5 | The writer's final name is flushed into its folder | the writer links and removes with no flush | `the_final_name_is_flushed_into_its_folder` |
| D6 | The marker is flushed before the store is made | the creation flush skipped | `the_first_run_flushes_the_marker_before_the_store_and_its_removal_after` |
| D7 | The marker's removal is flushed | the removal flush skipped | same |
| D8 | A rewrap is flushed | no flush after the rename | `slots::tests::a_rewrap_is_flushed_into_the_folder` |
| D9 | The new name is flushed before the old one is removed | no flush between | `a_rename_flushes_the_new_name_before_removing_the_old_one` |
| D10 | The removal is flushed | no flush after | same |
| D11 | The guard sees the probe | `current` leaves meep-durable out | `the_flush_probe_is_registered_with_the_guard` |
| D12 | A clean rename reports `flushed` | `flushed` always false | `a_file_is_renamed` |

**Residual, stated:** Microsoft does not document that a folder flush persists name changes or orders them (WDP-7c Revision 3, N1). These tests prove each flush is made, and where in the sequence. Whether it is durable on NTFS is the stated assumption, which 7c2b's model check builds on.

## S4. Finish

Push, then open a draft PR titled `Durability: one durable rename, and folder flushes on every platform (002:T091, T041; D26; WDP-7c N1, X3; review F7, F33, F35)`. The body includes:
- the defect and the measurement;
- the clause and break table;
- the residual;
- that D158 is Open and the merged behaviour (option a) is kept;
- that it is a review-path PR (the release-features script).

Wait for CI. Don't mark it ready or merge.
