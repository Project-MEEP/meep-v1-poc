# Meep-Directive-ORC_2026-12-06_1502-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-backup-manifest` from `origin/main`. Wave 7a of spec 002 (Phase 7, User Story 5): the manifest and the archive, built in memory. Closes T082, T087, T088 and T157, and the per-fragment-version half of T144 (T144 stays open, with a note). |
| Expected base | `origin/main` with wave 6c (PR #111, directive `Meep-Directive-ORC_2026-12-05_2348-CT`) merged, or a later `main`. 6c must be in because both waves edit the message catalogue (`messages.rs`, `foundation.ftl`, `owner-messages.md`, the catalogue count test). The dry run used `318d371` (`main` after #112). Docs-only merges after it (#113, #114) touch no file this wave touches. Check F1 to F5 first; stop if any is false. |
| Owner gate | **D127 is open.** This directive is built and dry-run with D127-A (the TPM's recommendation). Send it only once the owner has answered D127-A. Any other answer changes `check_fragment_versions`, two tests and the S3 spec line, so the patches are cut again. |
| Supersedes | The draft `Meep-Directive-ORC_2026-12-06_1146-CT` (answered D90-A, D91-B). Its F1 to F3 findings from the TPM's design-traceability review are resolved here (see "Review findings"). |
| Not in this directive | Writing to disk (`.partial`, flush, rename), verifying every entry's size and SHA-256 after the write, `last_successful_backup_at` and `backup_made` (7b: T084, T091, T092). The READ-ME template and renderer; 7a takes the read-me as a string (7b, T089; D88-A, D104-A). Restore, including checking every entry against its recorded SHA-256 before anything is read (7c, T097). Rescue backups and `unverified-history/` (7e). The published copy under `docs/format/` (7f). The last-backup-time half of T144 (7b and 7c). |
| Standard | STD-02 |

**Owner confirmation (2026-12-06, and earlier):**
- **D90-A:** the ports supply what the manifest needs. `BackupFragment` gains `fragment_version()` and `record_count(data)`, so a count can be checked again from data read back (7b) or restored (7c). `Snapshot` gains `account_id()` and `log_head()`, read in the same snapshot as the data (FR-041).
- **D91-B:** a backup file that is damaged or incomplete shows a new message, `restore-backup-damaged`: "This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup." The error is `BackupDamaged`, code `E-BACKUP-DAMAGED`.
- **D127 (open; built with A):** a fragment whose version has a greater minor of the same major is read, ignoring what this version does not know: the format's own rule (FR-039). CHK042 decides only the greater major (refused) and the older version (read).
- **D87-A:** the tests back up two synthetic fragments in `meep-core::testing`; the names fragment joins when spec 001 lands.
- **D88-A, D104-A:** the READ-ME text is approved in 7b; 7a takes the read-me as an input string and writes it unchanged.
- **Earlier, unchanged:** FOUND-01, FOUND-02, FOUND-05, FOUND-07, FOUND-10, FR-016, FR-027, FR-036, FR-039, FR-041, CHK042, PLAN-21, ERR-01, R10, and the approved `restore-version-too-new` text, used unchanged.

**Settled by the orchestrator (technical, reversible before 1.0 ships):**
- **Direction.** `meep-backup` depends only on `meep-core`. The store reaches it later through the `Snapshot` port (7b, T092), so the crates form no cycle. The accept block checks it.
- **The public functions.**
  - `build_archive(snapshot, fragments, readme) -> Result<Vec<u8>, Error>` assembles the zip in memory from one snapshot.
  - `read_manifest(bytes) -> Result<Manifest, Error>` reads `manifest.json` at the format level: it reads `format_version` from the raw JSON first, refuses a greater major with `BackupTooNew` before parsing the rest (a newer manifest need not parse as this one), then parses the members (unknown members ignored) and checks each one reads as this version writes it, or returns `BackupDamaged`.
  - `check_fragment_versions(&manifest, fragments) -> Result<(), Error>` is the one place that judges a fragment's version against the fragment this Meep registered under the same ID (CHK042, D127-A): a greater major is `BackupTooNew`; an older version or a greater minor is read; a fragment this Meep does not know is left for the restore to report by name (7c, T094).
  - `read_archive_manifest(archive) -> Result<Manifest, Error>` opens the zip and reads its `manifest.json` (at most 16 MiB) with `read_manifest`. An archive that does not open, or has no manifest, is `BackupDamaged`.
- **Where damage is detected (review finding F3).** 7a detects a missing, unreadable or malformed manifest (tested, one case per way, all `BackupDamaged`). Checking every entry against its recorded size and SHA-256 needs the entries themselves: it is the writer's verification after the write (7b, T084, T091) and the restore's first step before anything is read (7c, T097). Both return `BackupDamaged` there. 7a writes the `files` list those checks read, and its test recomputes every size and SHA-256 from the zip.
- **Entries and order.** `READ-ME-FIRST.txt`, `manifest.json`, `data/store.json`, `data/<fragment_id>.json` by fragment ID, `schema/manifest.schema.json`, `schema/store.schema.json`, `schema/<fragment_id>.schema.json` by fragment ID. Every entry is deflated, none encrypted (FOUND-02), no archive comment, and every entry's time is `as_of` in UTC (zip keeps even seconds).
- **Fragment IDs.** `^[a-z][a-z0-9-]*$`, unique, and not `store` or `manifest` (they would collide with the envelope's own entries). Anything else is a programmer error.
- **`data/store.json` and its schema.** It holds `account_id` and `format_version`. The contract listed no schema for it, but FR-036 says the data carries one, so 7a adds `schema/store.schema.json` and the contract's layout lists it.
- **Manifest members.** As in the contract, plus `change_log_head: {seq, hash}` for T157 and FOUND-10 (named after the store's table, D66-A). The member is optional in the type: an owner backup always writes it, and an owner-backup manifest without it is `BackupDamaged`; a rescue-backup manifest may leave it out, because its old history is not verified (7e, D131, still with the owner; if D131 comes back B, a head marked unverified still fits the optional member). `kind` is `owner-backup` or `rescue-backup`; 7a writes only `owner-backup`. `files` lists every entry except `manifest.json` itself, in archive order, with the SHA-256 of the content (not of the compressed bytes). Hashes are 64 lowercase hex characters, the form `ChainHash::to_hex` uses.
- **Version type.** `FormatVersion { major, minor }` in `meep-core::fragment`, written `"major.minor"`, shared by the format and the fragments. Parsing takes exactly two decimal numbers without leading zeros, each at most 65535; `"1"`, `"1.0.0"`, `"01.0"`, `"-1.0"`, `"+1.0"` and `"1.x"` are refused. `can_read(other)` is the one rule: `other.major <= self.major`.
- **Schemas.** `manifest.schema.json` and `store.schema.json` are derived with schemars, with `SchemaSettings::draft2020_12()` set explicitly, because schemars' own docs say its default may change. Fragment schemas are what each fragment's `schema()` returns.
- **Errors.** Three new variants: `BackupTooNew` (`E-BACKUP-TOO-NEW`, shows the approved `restore-version-too-new`), `BackupDamaged` (`E-BACKUP-DAMAGED`, shows `restore-backup-damaged`, D91-B) and `BackupBuildRefused` (`E-BACKUP-BUILD-REFUSED`, a programmer error shown with `internal-error`: a duplicate, reserved or malformed fragment ID, data a fragment's own count cannot read, or a snapshot with no change log).
- **The fake (D87-A).**
  - `FakeSnapshot` gains `account_id()` and `log_head()`. The fake log stores no hashes, so the head is computed by chaining the log from `ChainHash::GENESIS` with the real `ChainedEntry::seal`. An empty log has no head; a real store never has an empty log, so `build_archive` refuses it.
  - `SampleFragment::notes()` (`sample-notes`, addresses under `Alpha.Meep.Sample.Notes`) and `SampleFragment::tasks()` (`sample-tasks`, under `Alpha.Meep.Sample.Tasks`), with `with_version(v)` for the version tests. Each exports its records as `{"records": [...]}`, sorted by address and then ID, with a hand-written draft 2020-12 schema, so `meep-core` gains no schemars dependency. `validate` and `apply` are implemented for 7c's use; 7a's tests use `export`, `schema`, `fragment_version` and `record_count`. Synthetic content only.
- **The lock.** The manifest types derive `Serialize`, `Deserialize` and `JsonSchema`, so `meep-backup` needs `serde` with `derive` as a direct dependency. serde is already in the lock, so the only lock change is one line, `"serde",` in `meep-backup`'s dependency list (checked in the accept block). `meep-backup`'s tests need `meep-core` with `testing` as a dev-dependency, a manifest-only change.
- **Tests first with stubs.** S1 adds every test, the core changes (`fragment.rs`, `errors.rs`, `messages.rs`, `testing.rs`), the manifest change and `meep-backup` stubs: `build_archive` builds nothing, `read_manifest` only parses the JSON, `check_fragment_versions` checks nothing and `read_archive_manifest` reads nothing. The catalogue text and the diagnostic-code rows are not in S1, so the catalogue and registry tests fail for the right reason. S2 replaces the stubs and adds the text and the rows.

**Review findings resolved (TPM design-traceability review of draft 1146-CT):**
- **F1 (version-check ownership).** `read_manifest(bytes)` judges the format version only; `check_fragment_versions(&manifest, fragments)` is the one function that judges fragment versions. Tests cover the refusal of a newer-major fragment (`a_newer_major_fragment_is_refused`, which also shows `read_manifest` alone accepts that manifest), the read of a newer-minor fragment (`a_newer_minor_fragment_is_read`), an older fragment version, and an unknown fragment.
- **A5 cross-wave fix (TPM, on this directive's first text).** `change_log_head` is `Option<Head>` in the manifest type, required for `owner-backup` and allowed absent for `rescue-backup` (7e, D131), so 7e needs no change to the manifest type. Two tests: `an_owner_backup_without_a_head_is_damaged` and `a_rescue_backup_manifest_may_have_no_head` (the parser already accepts `kind = rescue-backup`). The contract's row says so.
- **F2 (attribution).** The newer-fragment-minor rule is not attributed to D90-A. It is owner question D127, built with its recommendation A, confined to `check_fragment_versions` (and the contract's `features` row), and recorded in the spec as "(owner, D127-A)" only once answered.
- **F3 (`BackupDamaged` untested; checksum path unplaced).** `each_damaged_manifest_is_refused_the_same_way` (14 cases) and `an_archive_without_a_readable_manifest_is_damaged` test it; `backup_failures_map_to_their_messages` maps it to `restore-backup-damaged`. The per-entry checksum check is placed in 7b (T084, T091) and 7c (T097), above.

**PL-61 walk (decisions and FRs that name what 7a touches):**

| Item | What it requires | Where 7a meets it |
|---|---|---|
| FR-016 | An open, documented format, readable without Meep | JSON and JSON Schema in a zip; no Meep-only encoding |
| FR-036, FOUND-05 items 1 and 4 | One zip with READ-ME, data and schema; a format version | The entry list and `format_version`; `archive.rs` |
| FR-039, CHK042, D127 | A greater major refused, nothing guessed; a greater minor read, unknowns ignored; a version per fragment | `read_manifest`, `check_fragment_versions`; `version.rs` |
| FR-041, FOUND-06 | One consistent snapshot | Data, head, account ID and `as_of` all come from one `Snapshot`; `the_export_reads_one_snapshot` |
| FR-043 | Verify every entry after writing | Not here: 7b (T084, T091). 7a writes the `files` list it checks |
| FR-044, CHK041 | Last-backup time rules | Not here: the second half of T144 is 7b and 7c; T144 stays open with a note |
| FOUND-10 | The head (seq and full hash) in the manifest | `change_log_head`, always written in an owner backup and required when read; checked against the chain `ChainedEntry::seal` computes |
| FOUND-01 | Spec 002 owns the envelope; features own their fragments | The D90-A members are envelope-side; fragment data stays an opaque `Value` |
| FOUND-02 | Backups are not encrypted | No zip encryption; `no_entry_is_encrypted` |
| FOUND-07 | Test-only code stays out of release builds | The synthetic fragments sit behind `meep-core`'s `testing` feature, which `meep-backup` uses only as a dev-dependency; CI's release-features check runs |
| FR-027 | No network | jsonschema has its default features off (no HTTP or file resolving) |
| ERR-01, R10 | Typed errors; `Display` is the code; no wording in code | Three variants with registry rows; `foundation_code_does_not_repeat_catalog_wording` already scans `meep-backup/src` |
| ERR-01 item 1 | No panics in product code | No `unwrap`, `expect` or `panic!` in `meep-backup/src`; clippy denies them; the accept block checks |
| PLAN-21 | zip, schemars, a SHA-256 per entry | As settled; the lock resolves zip 9.9.0 under `^9.8.0` |

**PL-63** (state with an obligation across a crash, close or reopen): 7a holds no durable state; the archive is bytes in memory. Nothing carries over. 7b inherits the question for `.partial` files.

**PL-64** (reading more widens what can fail): `read_manifest` reads every member, and every way one can fail lands on `BackupDamaged`, never a panic, `internal-error` or `StoreFailed`. The test has one case each: not UTF-8; not JSON; `format_version` missing, malformed or not text; a member of the wrong type; an unknown `kind`; `as_of` not RFC 3339; `account_id` not an ID; a head hash that is too short; an owner backup with no head (its own test); a file hash in capitals; a negative count; a count too large; a malformed fragment version. A manifest larger than 16 MiB is cut at the limit and does not parse.

**L6 (owner-facing strings against Confirmed texts):**
- `restore-version-too-new`: used unchanged; a test pins its approved text.
- `restore-backup-damaged`: the D91-B text exactly, pinned by a test. It says nothing was changed, which holds: reading a manifest writes nothing. It says "Try another backup", which is right for both a damaged file and an incomplete one. It names no cause and does not blame the owner.
- No READ-ME wording here (D88-A, D104-A). The synthetic fragments' read-me lines are test-only and never reach an owner.

**Standards alignment:**

| Element | Standard and term | Disposition | Reason |
|---|---|---|---|
| Archive container | ZIP, PKWARE APPNOTE.TXT 6.3.10; deflate, RFC 1951 | Adopt | PLAN-21; every operating system opens it without Meep (FR-016) |
| Data | JSON, RFC 8259 and ECMA-404 | Adopt | Open and documented |
| Schemas | JSON Schema draft 2020-12 | Adopt | schemars' dialect, set explicitly; jsonschema validates it |
| Time | RFC 3339, UTC | Adopt | The contract |
| Checksums | SHA-256, FIPS 180-4, lowercase hex | Adopt | PLAN-21 |
| Version | `major.minor`: the compatibility rule of Semantic Versioning 2.0.0 without the patch number | Adapt | FR-039 needs only major and minor; a patch level means nothing for a data format |
| Assembly | Builder (Gang of Four) | Adopt | research.md names the Builder for the archive |
| Fragments | Strategy (Gang of Four); ports and adapters | Adopt | research.md |
| Test doubles | xUnit fakes | Adopt | D87-A |
| Error names | ERR-01; NAMING.md section 2 (`E-<AREA>-<CONDITION>`) | Adopt | House standard |

**File list (from the prototype):**

| File | Change | Lines (+/-) |
|---|---|---|
| `crates/meep-core/src/fragment.rs` | `FormatVersion`, `LogHead`; the D90-A members | +72 / -1 |
| `crates/meep-core/src/errors.rs` | `BackupTooNew`, `BackupDamaged`, `BackupBuildRefused` | +26 / -4 |
| `crates/meep-core/src/messages.rs` | `RestoreBackupDamaged` | +1 |
| `crates/meep-core/src/testing.rs` | `FakeSnapshot::account_id`, `log_head`; `SampleFragment` | +184 / -3 |
| `crates/meep-core/tests/errors.rs`, `messages.rs` | the new variants and their messages; the catalogue count 39 and the D91-B text | +52 / -1 |
| `crates/meep-backup/Cargo.toml`, `Cargo.lock` | `serde` with `derive`; dev-dependency `meep-core` with `testing`; one lock line | +4 |
| `crates/meep-backup/src/lib.rs`, `manifest.rs`, `fragment.rs`, `archive.rs` | the manifest, the collection and the archive | +376 |
| `crates/meep-backup/tests/archive.rs`, `version.rs`, `support/mod.rs` | 10 + 12 tests and their setup | +523 |
| `crates/meep-web/locales/en/foundation.ftl` | the D91-B line | +1 |
| `specs/002-foundation/contracts/` (four files) | the archive layout, `change_log_head` (required in an owner backup), the hash form and version rules; the D90-A members; three codes; the message row | +18 / -4 |
| `specs/002-foundation/spec.md`, `tasks.md` | D90-A, D91-B and D127-A recorded; T082, T087, T088 and T157 ticked; T144 noted | +12 / -4 |
| `docs/directives/` | this file | new |

1,269 lines added and 17 removed in 22 files, without this file; 575 of them are tests. That is over the draft's estimate of 850, mostly in tests: 22 backup tests where the draft sketched 17, the damaged-manifest table with 14 cases, and the shared setup.

**How to apply the steps.** Each code step is one patch.
1. Save the patch text (between the fences of four backticks; the fences are not part of it) byte for byte to a file outside the repository.
2. Run `git apply --check <file>` from the repository root.
3. If it passes, run `git apply <file>`. If `--check` fails, stop and report the step number; do not edit by hand.

## Standing rules

- Apply the patches byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- Change no file the steps don't name. `Cargo.lock` changes by exactly one line, and `crates/meep-backup/Cargo.toml` by exactly three; every other manifest stays unchanged. If `cargo` wants to change the lock in any other way, stop and report.
- `meep-backup` never depends on `meep-storage`.
- No `unwrap`, `expect` or `panic!` in `crates/meep-backup/src`.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. `origin/main` contains 6c: `docs/directives/Meep-Directive-ORC_2026-12-05_2348-CT.md` exists, `crates/meep-core/src/messages.rs` has the line `    StoreDamagedReadonlyInterim => "store-damaged-readonly-interim",` once, and `crates/meep-core/tests/messages.rs` has `assert_eq!(MessageId::ALL.len(), 38);` once.
- F2. `crates/meep-backup/src/lib.rs` is exactly the two lines `//! Owner backup and restore (spec 002).` and `#![forbid(unsafe_code)]`, and `crates/meep-backup/tests` does not exist.
- F3. `crates/meep-core/src/fragment.rs` has no `FormatVersion` and no `fn log_head`, and `crates/meep-core/src/errors.rs` has no `BackupTooNew`.
- F4. In `specs/002-foundation/tasks.md`, each of these line starts occurs once: `- [ ] T082 [P] [US5]`, `- [ ] T087 [P] [US5]`, `- [ ] T088 [US5]`, `- [ ] T144 [P]`, `- [ ] T157 `.
- F5. `specs/002-foundation/spec.md` has the line `### Session 2026-12-06` once and the text `(owner, D89-A)` once, and in `Cargo.lock` the dependency list of `meep-backup` has no `"serde",` line.

---

## S0. Record

- **S0.1** Create branch `feat/002-backup-manifest` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-06_1502-CT.md`.

## S1. Tests first (T082, T087, T157; the T144 fragment half; D90-A, D91-B, D127-A)

- **S1.1** Apply this patch. It adds:
  - `crates/meep-backup/tests/archive.rs`, `version.rs` and `support/mod.rs`, and the new cases in `crates/meep-core/tests/errors.rs` and `messages.rs`;
  - in `meep-core`: `FormatVersion`, `LogHead` and the D90-A port members; the three error variants and their message mapping; the message ID `RestoreBackupDamaged`; `FakeSnapshot::account_id` and `log_head`; and `SampleFragment`;
  - `serde` and the `meep-core` dev-dependency in `crates/meep-backup/Cargo.toml`, and the one `Cargo.lock` line;
  - stubs in `crates/meep-backup/src/lib.rs` and `manifest.rs`: the manifest types, and functions that build nothing, only parse, check nothing and read nothing.

  The catalogue text and the diagnostic-code rows are not added yet.

````diff
diff --git a/Cargo.lock b/Cargo.lock
index 0f3f458..299f54c 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -1736,6 +1736,7 @@ dependencies = [
  "jsonschema",
  "meep-core",
  "schemars",
+ "serde",
  "serde_json",
  "sha2",
  "time",
diff --git a/crates/meep-backup/Cargo.toml b/crates/meep-backup/Cargo.toml
index b9e7d03..722cdf9 100644
--- a/crates/meep-backup/Cargo.toml
+++ b/crates/meep-backup/Cargo.toml
@@ -11,6 +11,7 @@ workspace = true
 
 [dependencies]
 meep-core = { path = "../meep-core", version = "0.0.0" }
+serde = { version = "1", features = ["derive"] }
 zip = { version = "9.8.0", default-features = false, features = ["deflate"] }
 schemars = "1.2.3"
 serde_json = "1"
@@ -18,4 +19,6 @@ sha2 = "0.11.1"
 time = "0.3"
 
 [dev-dependencies]
+# The synthetic fragments and the fake snapshot; a dev-only edge, so a release build never sees them (FOUND-07).
+meep-core = { path = "../meep-core", version = "0.0.0", features = ["testing"] }
 jsonschema = { version = "0.63.2", default-features = false }
diff --git a/crates/meep-backup/src/lib.rs b/crates/meep-backup/src/lib.rs
index 95bbc59..124beee 100644
--- a/crates/meep-backup/src/lib.rs
+++ b/crates/meep-backup/src/lib.rs
@@ -1,2 +1,22 @@
 //! Owner backup and restore (spec 002).
+//!
+//! Wave 7a builds the archive in memory and reads its manifest (contracts/backup-archive-format.md;
+//! FR-016, FR-036, FR-039, FR-041, FOUND-05, FOUND-10). It depends only on `meep-core`: the store
+//! reaches it through the `Snapshot` port, and each feature through `BackupFragment` (FOUND-01).
 #![forbid(unsafe_code)]
+
+pub mod manifest;
+
+pub use manifest::{FORMAT_VERSION, check_fragment_versions, read_archive_manifest, read_manifest};
+
+use meep_core::errors::Error;
+use meep_core::fragment::{BackupFragment, Snapshot};
+
+/// Stub until S2: builds nothing.
+pub fn build_archive(
+    _snapshot: &dyn Snapshot,
+    _fragments: &[&dyn BackupFragment],
+    _readme: &str,
+) -> Result<Vec<u8>, Error> {
+    Err(Error::BackupBuildRefused)
+}
diff --git a/crates/meep-backup/src/manifest.rs b/crates/meep-backup/src/manifest.rs
new file mode 100644
index 0000000..0c6d762
--- /dev/null
+++ b/crates/meep-backup/src/manifest.rs
@@ -0,0 +1,96 @@
+//! `manifest.json`: its members, its schema and the rules for reading it (contracts/
+//! backup-archive-format.md; FR-039, CHK042, FOUND-10). A greater major version, of the format or
+//! of a fragment, is refused and nothing is guessed; a greater minor is read and members it does
+//! not know are ignored (owner decision D127-A for fragments). A manifest that does not read is
+//! damaged (owner decision D91-B).
+
+use meep_core::errors::Error;
+use meep_core::fragment::{BackupFragment, FormatVersion};
+use schemars::JsonSchema;
+use schemars::generate::SchemaSettings;
+use serde::{Deserialize, Serialize};
+use serde_json::Value;
+
+/// The archive format this version of Meep writes and reads.
+pub const FORMAT_VERSION: FormatVersion = FormatVersion::new(1, 0);
+
+/// The archive's manifest. The structs do not deny unknown members, so a newer minor version
+/// reads (FR-039).
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
+pub struct Manifest {
+    /// `major.minor`, for example `"1.0"`.
+    #[schemars(pattern(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$"))]
+    pub format_version: String,
+    /// The moment of the snapshot, RFC 3339 in UTC.
+    pub as_of: String,
+    pub kind: Kind,
+    /// The account ID a restore adopts (R9, FR-032).
+    pub account_id: String,
+    /// The change-log head at `as_of` (FOUND-10). Required in an owner backup; absent in a rescue
+    /// backup, whose old history is not verified (7e, D131).
+    #[serde(default, skip_serializing_if = "Option::is_none")]
+    pub change_log_head: Option<Head>,
+    pub features: Vec<Feature>,
+    /// Every other entry of the archive, in archive order.
+    pub files: Vec<FileEntry>,
+}
+
+#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
+#[serde(rename_all = "kebab-case")]
+pub enum Kind {
+    OwnerBackup,
+    RescueBackup,
+}
+
+/// The last change-log entry: its `seq` and full hash, 64 lowercase hex characters.
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
+pub struct Head {
+    pub seq: u64,
+    #[schemars(pattern(r"^[0-9a-f]{64}$"))]
+    pub hash: String,
+}
+
+/// One feature's fragment: its version and how many records its data holds (CHK042).
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
+pub struct Feature {
+    pub fragment_id: String,
+    #[schemars(pattern(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$"))]
+    pub fragment_version: String,
+    pub record_count: u64,
+}
+
+/// One entry of the archive: its path, its size in bytes and the SHA-256 of its content.
+#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
+pub struct FileEntry {
+    pub path: String,
+    pub size: u64,
+    #[schemars(pattern(r"^[0-9a-f]{64}$"))]
+    pub sha256: String,
+}
+
+/// The JSON Schema of `manifest.json`, draft 2020-12, set explicitly because schemars may change
+/// its default (FR-036).
+pub fn manifest_schema() -> Value {
+    SchemaSettings::draft2020_12()
+        .into_generator()
+        .into_root_schema_for::<Manifest>()
+        .to_value()
+}
+
+/// Stub until S2: parses the JSON only; no version or member checks.
+pub fn read_manifest(bytes: &[u8]) -> Result<Manifest, Error> {
+    serde_json::from_slice(bytes).map_err(|_| Error::BackupDamaged)
+}
+
+/// Stub until S2: checks nothing.
+pub fn check_fragment_versions(
+    _manifest: &Manifest,
+    _fragments: &[&dyn BackupFragment],
+) -> Result<(), Error> {
+    Ok(())
+}
+
+/// Stub until S2: reads nothing.
+pub fn read_archive_manifest(_archive: &[u8]) -> Result<Manifest, Error> {
+    Err(Error::BackupDamaged)
+}
diff --git a/crates/meep-backup/tests/archive.rs b/crates/meep-backup/tests/archive.rs
new file mode 100644
index 0000000..30a37d1
--- /dev/null
+++ b/crates/meep-backup/tests/archive.rs
@@ -0,0 +1,230 @@
+//! The owner backup archive (spec 002 T082, T157; FR-016, FR-036, FR-041, FOUND-02, FOUND-05,
+//! FOUND-10, PLAN-21): one zip holding the read-me, the manifest, the data and a schema for each
+//! data file, all read from one snapshot. Synthetic fragments only (owner decision D87-A).
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_backup::build_archive;
+use meep_core::change_log::{ChainHash, ChainedEntry};
+use meep_core::clock::to_rfc3339;
+use meep_core::errors::Error;
+use meep_core::fragment::{BackupFragment, FormatVersion, Problem, Snapshot};
+use meep_core::ports::{ChangeLog, RecordStore};
+use meep_core::testing::{FakeStore, SampleFragment};
+use serde_json::{Value, json};
+use sha2::{Digest, Sha256};
+use std::io::Cursor;
+use support::{NOTES, README, entries, fragments, json, save, store, taken_at};
+
+fn archive(store: &FakeStore) -> Vec<u8> {
+    let (notes, tasks) = fragments();
+    // Given out of order on purpose: the archive sorts fragments by ID.
+    build_archive(&store.snapshot(), &[&tasks, &notes], README).unwrap()
+}
+
+fn names(archive: &[u8]) -> Vec<String> {
+    entries(archive).into_iter().map(|(n, _)| n).collect()
+}
+
+#[test]
+fn the_archive_is_one_zip_with_the_readme_manifest_data_and_schemas() {
+    let (store, _) = store(3);
+    let archive = archive(&store);
+    assert_eq!(
+        names(&archive),
+        [
+            "READ-ME-FIRST.txt",
+            "manifest.json",
+            "data/store.json",
+            "data/sample-notes.json",
+            "data/sample-tasks.json",
+            "schema/manifest.schema.json",
+            "schema/store.schema.json",
+            "schema/sample-notes.schema.json",
+            "schema/sample-tasks.schema.json",
+        ]
+    );
+    assert_eq!(entries(&archive)[0].1, README.as_bytes());
+}
+
+#[test]
+fn every_data_file_validates_against_its_schema() {
+    let (store, _) = store(3);
+    let archive = archive(&store);
+    let pairs = [
+        ("manifest.json", "schema/manifest.schema.json"),
+        ("data/store.json", "schema/store.schema.json"),
+        ("data/sample-notes.json", "schema/sample-notes.schema.json"),
+        ("data/sample-tasks.json", "schema/sample-tasks.schema.json"),
+    ];
+    for (data, schema) in pairs {
+        let schema = json(&archive, schema);
+        assert_eq!(
+            schema["$schema"], "https://json-schema.org/draft/2020-12/schema",
+            "{data}"
+        );
+        let validator = jsonschema::draft202012::new(&schema).unwrap();
+        assert!(validator.is_valid(&json(&archive, data)), "{data}");
+    }
+}
+
+#[test]
+fn the_manifest_lists_every_other_entry_with_its_size_and_sha256() {
+    let (store, _) = store(3);
+    let archive = archive(&store);
+    let listed: Vec<Value> = json(&archive, "manifest.json")["files"]
+        .as_array()
+        .unwrap()
+        .clone();
+    let recomputed: Vec<Value> = entries(&archive)
+        .into_iter()
+        .filter(|(name, _)| name != "manifest.json")
+        .map(|(name, bytes)| {
+            let sha256: String = Sha256::digest(&bytes)
+                .iter()
+                .map(|b| format!("{b:02x}"))
+                .collect();
+            json!({ "path": name, "size": bytes.len(), "sha256": sha256 })
+        })
+        .collect();
+    assert_eq!(listed, recomputed);
+}
+
+#[test]
+fn the_manifest_carries_the_format_version_as_of_kind_and_account_id() {
+    let (store, _) = store(3);
+    let manifest = json(&archive(&store), "manifest.json");
+    assert_eq!(manifest["format_version"], "1.0");
+    assert_eq!(manifest["as_of"], to_rfc3339(taken_at()).unwrap());
+    assert_eq!(manifest["kind"], "owner-backup");
+    assert_eq!(manifest["account_id"], store.account_id().to_string());
+    let data = json(&archive(&store), "data/store.json");
+    assert_eq!(data["account_id"], store.account_id().to_string());
+    assert_eq!(data["format_version"], "1.0");
+}
+
+#[test]
+fn each_fragment_is_listed_with_its_version_and_record_count() {
+    let (store, _) = store(3);
+    let notes = SampleFragment::notes();
+    let tasks = SampleFragment::tasks().with_version(FormatVersion::new(1, 2));
+    let archive = build_archive(&store.snapshot(), &[&notes, &tasks], README).unwrap();
+    assert_eq!(
+        json(&archive, "manifest.json")["features"],
+        json!([
+            { "fragment_id": "sample-notes", "fragment_version": "1.0", "record_count": 3 },
+            { "fragment_id": "sample-tasks", "fragment_version": "1.2", "record_count": 0 },
+        ])
+    );
+}
+
+/// T157, FOUND-10: the head is the last entry's seq and full hash, as the chain computes it.
+#[test]
+fn the_manifest_records_the_change_log_head() {
+    let (store, _) = store(3);
+    let mut prev = ChainHash::GENESIS;
+    let mut last = 0;
+    for entry in store.read_log(0..u64::MAX) {
+        last = entry.seq;
+        prev = ChainedEntry::seal(entry, prev).unwrap().hash();
+    }
+    let head = &json(&archive(&store), "manifest.json")["change_log_head"];
+    assert_eq!(head["seq"], last);
+    assert_eq!(head["hash"], prev.to_hex());
+    assert_eq!(prev.to_hex().len(), 64);
+}
+
+/// FR-041, FOUND-06: a change saved after the snapshot is not in the archive.
+#[test]
+fn the_export_reads_one_snapshot() {
+    let (store, clock) = store(3);
+    let snapshot = store.snapshot();
+    let head_before = snapshot.log_head().unwrap();
+    clock.set(taken_at() + time::Duration::minutes(5));
+    save(&store, NOTES, "synthetic note saved later");
+    let (notes, tasks) = fragments();
+    let archive = build_archive(&snapshot, &[&notes, &tasks], README).unwrap();
+    let manifest = json(&archive, "manifest.json");
+    assert_eq!(manifest["as_of"], to_rfc3339(taken_at()).unwrap());
+    assert_eq!(manifest["features"][0]["record_count"], 3);
+    assert_eq!(manifest["change_log_head"]["seq"], head_before.seq);
+    let data = json(&archive, "data/sample-notes.json").to_string();
+    assert!(!data.contains("saved later"));
+}
+
+/// FOUND-02: the backup is not encrypted; every entry is deflated and the archive has no comment.
+#[test]
+fn no_entry_is_encrypted() {
+    let (store, _) = store(3);
+    let archive = archive(&store);
+    let mut zip = zip::ZipArchive::new(Cursor::new(archive.as_slice())).unwrap();
+    assert!(zip.comment().is_empty());
+    for i in 0..zip.len() {
+        let entry = zip.by_index(i).unwrap();
+        assert!(!entry.encrypted());
+        assert_eq!(entry.compression(), zip::CompressionMethod::Deflated);
+    }
+}
+
+/// A fragment with any ID, for the ID rules. It exports no records.
+struct Named(&'static str);
+
+impl BackupFragment for Named {
+    fn fragment_id(&self) -> &str {
+        self.0
+    }
+    fn fragment_version(&self) -> FormatVersion {
+        FormatVersion::new(1, 0)
+    }
+    fn record_count(&self, data: &Value) -> Option<u64> {
+        data["records"].as_array().map(|r| r.len() as u64)
+    }
+    fn export(&self, _: &dyn Snapshot) -> Result<Value, Error> {
+        Ok(json!({ "records": [] }))
+    }
+    fn schema(&self) -> Value {
+        json!({ "$schema": "https://json-schema.org/draft/2020-12/schema" })
+    }
+    fn readme_section(&self) -> String {
+        String::new()
+    }
+    fn validate(&self, _: &Value) -> Vec<Problem> {
+        Vec::new()
+    }
+    fn apply(&self, _: &Value, _: &dyn RecordStore) -> Result<(), Error> {
+        Ok(())
+    }
+}
+
+#[test]
+fn a_duplicate_or_malformed_fragment_id_is_refused() {
+    let (store, _) = store(1);
+    let snapshot = store.snapshot();
+    let notes = SampleFragment::notes();
+    assert_eq!(
+        build_archive(&snapshot, &[&notes, &SampleFragment::notes()], README),
+        Err(Error::BackupBuildRefused)
+    );
+    for id in ["", "Bad", "1st", "a_b", "a.b", "store", "manifest"] {
+        assert_eq!(
+            build_archive(&snapshot, &[&Named(id)], README),
+            Err(Error::BackupBuildRefused),
+            "{id:?}"
+        );
+    }
+    assert!(build_archive(&snapshot, &[&Named("ok-2")], README).is_ok());
+}
+
+/// A real store always has its first log entry; a snapshot with no head cannot be backed up.
+#[test]
+fn a_snapshot_with_no_change_log_is_refused() {
+    let (store, _) = store(0);
+    let (notes, tasks) = fragments();
+    assert_eq!(
+        build_archive(&store.snapshot(), &[&notes, &tasks], README),
+        Err(Error::BackupBuildRefused)
+    );
+}
diff --git a/crates/meep-backup/tests/support/mod.rs b/crates/meep-backup/tests/support/mod.rs
new file mode 100644
index 0000000..6f677fd
--- /dev/null
+++ b/crates/meep-backup/tests/support/mod.rs
@@ -0,0 +1,74 @@
+//! Shared setup for the backup tests: a fake store with the two synthetic fragments' addresses
+//! registered (owner decision D87-A), and a reader for the archive's entries. Synthetic values only.
+
+#![allow(dead_code)]
+
+use meep_core::address::Address;
+use meep_core::clock::FixedClock;
+use meep_core::ports::{ChangeLog, Provenance, RecordStore};
+use meep_core::testing::{FakeStore, SampleFragment};
+use std::io::{Cursor, Read};
+use std::sync::Arc;
+use time::OffsetDateTime;
+
+pub const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
+pub const TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";
+pub const README: &str = "Synthetic read-me for the backup tests.\n";
+
+/// 2026-11-22 08:00:00 UTC, when the fixtures' snapshots are taken.
+pub fn taken_at() -> OffsetDateTime {
+    OffsetDateTime::from_unix_timestamp(1_795_334_400).expect("time")
+}
+
+/// A fake store at `taken_at()` with both sample addresses registered and `notes` synthetic notes.
+pub fn store(notes: usize) -> (FakeStore, Arc<FixedClock>) {
+    let clock = Arc::new(FixedClock::new(taken_at()));
+    let store = FakeStore::new(clock.clone());
+    for address in [NOTES, TASKS] {
+        store
+            .register_address(Address::parse(address).expect("address"))
+            .expect("register");
+    }
+    for i in 0..notes {
+        save(&store, NOTES, &format!("synthetic note {i}"));
+    }
+    (store, clock)
+}
+
+pub fn save(store: &FakeStore, address: &str, text: &str) {
+    store
+        .save(
+            address,
+            text.as_bytes().to_vec(),
+            Provenance::Entered,
+            vec![],
+        )
+        .expect("save");
+}
+
+pub fn fragments() -> (SampleFragment, SampleFragment) {
+    (SampleFragment::notes(), SampleFragment::tasks())
+}
+
+/// Every entry of the archive, in archive order: its name and its content.
+pub fn entries(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
+    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).expect("zip");
+    (0..zip.len())
+        .map(|i| {
+            let mut entry = zip.by_index(i).expect("entry");
+            let name = entry.name().expect("name").to_string();
+            let mut bytes = Vec::new();
+            entry.read_to_end(&mut bytes).expect("read");
+            (name, bytes)
+        })
+        .collect()
+}
+
+/// One entry's content, parsed as JSON.
+pub fn json(archive: &[u8], name: &str) -> serde_json::Value {
+    let (_, bytes) = entries(archive)
+        .into_iter()
+        .find(|(n, _)| n == name)
+        .expect(name);
+    serde_json::from_slice(&bytes).expect("json")
+}
diff --git a/crates/meep-backup/tests/version.rs b/crates/meep-backup/tests/version.rs
new file mode 100644
index 0000000..7a488f7
--- /dev/null
+++ b/crates/meep-backup/tests/version.rs
@@ -0,0 +1,219 @@
+//! Reading a manifest (spec 002 T087, T144 per-fragment versions; FR-039, CHK042, FOUND-05, owner
+//! decisions D91-B and D127-A): a greater major version, of the format or of a fragment, is refused
+//! and nothing is guessed; a greater minor is read and unknown members are ignored; a manifest that
+//! does not read is damaged, never a panic or an internal error.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+mod support;
+
+use meep_backup::{build_archive, check_fragment_versions, read_archive_manifest, read_manifest};
+use meep_core::errors::Error;
+use meep_core::fragment::{BackupFragment, FormatVersion};
+use meep_core::messages::MessageId;
+use meep_core::testing::SampleFragment;
+use serde_json::{Value, json};
+use std::io::{Cursor, Write};
+use support::{README, json, store};
+
+/// A manifest as Meep writes it, with `notes` declaring `version`.
+fn manifest_with(version: FormatVersion) -> Value {
+    let (store, _) = store(2);
+    let notes = SampleFragment::notes().with_version(version);
+    let tasks = SampleFragment::tasks();
+    let archive = build_archive(&store.snapshot(), &[&notes, &tasks], README).unwrap();
+    json(&archive, "manifest.json")
+}
+
+fn manifest() -> Value {
+    manifest_with(FormatVersion::new(1, 0))
+}
+
+/// Read `manifest` as a restore will: the format first, then each fragment's version against
+/// `notes`, the only fragment this reader registers.
+fn read(manifest: &Value, notes: &SampleFragment) -> Result<(), Error> {
+    let fragments: [&dyn BackupFragment; 1] = [notes];
+    let read = read_manifest(manifest.to_string().as_bytes())?;
+    check_fragment_versions(&read, &fragments)
+}
+
+#[test]
+fn the_manifest_carries_the_format_version() {
+    let (store, _) = store(2);
+    let notes = SampleFragment::notes();
+    let archive = build_archive(&store.snapshot(), &[&notes], README).unwrap();
+    let manifest = read_archive_manifest(&archive).unwrap();
+    assert_eq!(manifest.format_version, "1.0");
+    assert_eq!(meep_backup::FORMAT_VERSION, FormatVersion::new(1, 0));
+}
+
+#[test]
+fn a_newer_major_format_is_refused_with_restore_version_too_new() {
+    let mut newer = manifest();
+    newer["format_version"] = json!("2.0");
+    assert_eq!(
+        read(&newer, &SampleFragment::notes()),
+        Err(Error::BackupTooNew)
+    );
+    assert_eq!(
+        Error::BackupTooNew.message().map(|m| m.id),
+        Some(MessageId::RestoreVersionTooNew)
+    );
+    // Nothing is guessed: a newer major that does not parse as 1.0 is still too new, not damaged.
+    let other = json!({ "format_version": "2.0", "files": "laid out another way" });
+    assert_eq!(
+        read(&other, &SampleFragment::notes()),
+        Err(Error::BackupTooNew)
+    );
+}
+
+#[test]
+fn a_newer_minor_format_is_read_and_unknown_members_are_ignored() {
+    let mut newer = manifest();
+    newer["format_version"] = json!("1.7");
+    newer["added_in_1_7"] = json!({ "anything": [1, 2, 3] });
+    newer["features"][0]["added_in_1_7"] = json!(true);
+    newer["files"][0]["added_in_1_7"] = json!("x");
+    let read = read_manifest(newer.to_string().as_bytes()).unwrap();
+    assert_eq!(read.format_version, "1.7");
+    assert_eq!(read.features.len(), 2);
+}
+
+/// The format reads; only the fragment's own version is too new (CHK042), and
+/// `check_fragment_versions` is the one place that judges it.
+#[test]
+fn a_newer_major_fragment_is_refused() {
+    let written = manifest_with(FormatVersion::new(2, 0));
+    let read_alone = read_manifest(written.to_string().as_bytes()).unwrap();
+    assert_eq!(read_alone.features[0].fragment_version, "2.0");
+    assert_eq!(
+        read(&written, &SampleFragment::notes()),
+        Err(Error::BackupTooNew)
+    );
+}
+
+#[test]
+fn an_older_fragment_version_is_read() {
+    let written = manifest_with(FormatVersion::new(1, 0));
+    let reader = SampleFragment::notes().with_version(FormatVersion::new(2, 0));
+    assert_eq!(read(&written, &reader), Ok(()));
+}
+
+/// CHK042 is silent on a newer fragment minor; owner decision D127-A applies the format's own
+/// rule (FR-039): it is read.
+#[test]
+fn a_newer_minor_fragment_is_read() {
+    let written = manifest_with(FormatVersion::new(1, 3));
+    assert_eq!(read(&written, &SampleFragment::notes()), Ok(()));
+}
+
+/// A fragment no registered feature matches is read here and reported by name at restore (T094).
+#[test]
+fn a_fragment_this_meep_does_not_know_is_left_for_the_restore() {
+    let written = manifest_with(FormatVersion::new(9, 0));
+    let read = read_manifest(written.to_string().as_bytes()).unwrap();
+    assert_eq!(check_fragment_versions(&read, &[]), Ok(()));
+}
+
+#[test]
+fn format_versions_parse_strictly() {
+    for good in ["0.1", "1.0", "10.20", "65535.0"] {
+        let v = FormatVersion::parse(good).unwrap();
+        assert_eq!(v.to_string(), good);
+    }
+    for bad in [
+        "", "1", "1.", ".1", "1.0.0", "01.0", "1.00", "-1.0", "+1.0", "1.x", " 1.0", "65536.0",
+    ] {
+        assert_eq!(FormatVersion::parse(bad), None, "{bad:?}");
+    }
+}
+
+/// PL-64: every way a manifest can fail to read lands on the one damaged outcome (D91-B).
+#[test]
+fn each_damaged_manifest_is_refused_the_same_way() {
+    let good = manifest();
+    let mut cases: Vec<(&str, Vec<u8>)> = vec![
+        ("not UTF-8", vec![0xff, 0xfe, b'{']),
+        ("not JSON", b"{ not json".to_vec()),
+    ];
+    let mut edit = |label, change: &dyn Fn(&mut Value)| {
+        let mut m = good.clone();
+        change(&mut m);
+        cases.push((label, m.to_string().into_bytes()));
+    };
+    edit("format_version missing", &|m| {
+        m.as_object_mut().unwrap().remove("format_version");
+    });
+    edit("format_version malformed", &|m| {
+        m["format_version"] = json!("1")
+    });
+    edit("format_version not text", &|m| {
+        m["format_version"] = json!(1.0)
+    });
+    edit("a member of the wrong type", &|m| m["files"] = json!("x"));
+    edit("kind unknown", &|m| m["kind"] = json!("partial-backup"));
+    edit("as_of not RFC 3339", &|m| m["as_of"] = json!("22 Nov 2026"));
+    edit("account_id not an ID", &|m| m["account_id"] = json!("abc"));
+    edit("head hash too short", &|m| {
+        m["change_log_head"]["hash"] = json!("ab".repeat(31) + "a")
+    });
+    edit("file hash in capitals", &|m| {
+        let upper = m["files"][0]["sha256"].as_str().unwrap().to_uppercase();
+        m["files"][0]["sha256"] = json!(upper);
+    });
+    edit("negative count", &|m| {
+        m["features"][0]["record_count"] = json!(-1)
+    });
+    edit("count too large", &|m| {
+        m["features"][0]["record_count"] = json!(1e30)
+    });
+    edit("fragment version malformed", &|m| {
+        m["features"][0]["fragment_version"] = json!("v1")
+    });
+    for (label, bytes) in cases {
+        assert_eq!(read_manifest(&bytes), Err(Error::BackupDamaged), "{label}");
+    }
+    assert_eq!(
+        Error::BackupDamaged.message().map(|m| m.id),
+        Some(MessageId::RestoreBackupDamaged)
+    );
+}
+
+/// FOUND-10: an owner backup always records the change-log head; one without it is damaged.
+#[test]
+fn an_owner_backup_without_a_head_is_damaged() {
+    let mut headless = manifest();
+    headless.as_object_mut().unwrap().remove("change_log_head");
+    assert_eq!(
+        read_manifest(headless.to_string().as_bytes()),
+        Err(Error::BackupDamaged)
+    );
+}
+
+/// A rescue backup's old history is not verified, so its manifest may carry no head (7e, D131).
+#[test]
+fn a_rescue_backup_manifest_may_have_no_head() {
+    let mut rescue = manifest();
+    rescue["kind"] = json!("rescue-backup");
+    rescue.as_object_mut().unwrap().remove("change_log_head");
+    let read = read_manifest(rescue.to_string().as_bytes()).unwrap();
+    assert_eq!(read.change_log_head, None);
+}
+
+#[test]
+fn an_archive_without_a_readable_manifest_is_damaged() {
+    assert_eq!(
+        read_archive_manifest(b"not a zip at all"),
+        Err(Error::BackupDamaged)
+    );
+    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
+    zip.start_file(
+        "READ-ME-FIRST.txt",
+        zip::write::SimpleFileOptions::default(),
+    )
+    .unwrap();
+    zip.write_all(README.as_bytes()).unwrap();
+    let without = zip.finish().unwrap().into_inner();
+    assert_eq!(read_archive_manifest(&without), Err(Error::BackupDamaged));
+}
diff --git a/crates/meep-core/src/errors.rs b/crates/meep-core/src/errors.rs
index 41445d5..b6be02f 100644
--- a/crates/meep-core/src/errors.rs
+++ b/crates/meep-core/src/errors.rs
@@ -77,6 +77,16 @@ pub enum Error {
     /// The store or its key-slot file was made by a newer version of Meep, so it is not opened and
     /// nothing in it is changed (T051, owner decision D24).
     StoreTooNew,
+    /// The backup, or one of its fragments, was made by a newer version of Meep (a greater major
+    /// version), so nothing is read from it and nothing is guessed (FR-039, CHK042).
+    BackupTooNew,
+    /// The backup file is damaged or incomplete: its manifest is missing or does not read as this
+    /// version writes it (owner decision D91-B).
+    BackupDamaged,
+    /// A backup could not be assembled because a fragment or the snapshot broke the archive's rules
+    /// (a duplicate or malformed fragment ID, data its own count cannot read, an empty change log).
+    /// A programmer error, shown with `internal-error`.
+    BackupBuildRefused,
 }
 
 impl fmt::Display for Error {
@@ -89,7 +99,7 @@ impl std::error::Error for Error {}
 
 impl Error {
     /// The owner-facing message for this failure. Programmer errors (`KindExists`, `UnknownKind`,
-    /// `DetailRefused`, `StoreExists`) share the generic `internal-error` message and carry the
+    /// `DetailRefused`, `StoreExists`, `BackupBuildRefused`) share the generic `internal-error` message and carry the
     /// diagnostic code.
     /// Always `Some` today; the `Option` leaves room for a failure that is never shown.
     pub fn message(&self) -> Option<OwnerMessage> {
@@ -121,11 +131,14 @@ impl Error {
                 (MessageId::StoreUnreadable, Vec::new())
             }
             Error::StoreTooNew => (MessageId::StoreVersionTooNew, Vec::new()),
+            Error::BackupTooNew => (MessageId::RestoreVersionTooNew, Vec::new()),
+            Error::BackupDamaged => (MessageId::RestoreBackupDamaged, Vec::new()),
             Error::KindExists
             | Error::UnknownKind
             | Error::DetailRefused { .. }
             | Error::StoreExists
-            | Error::TestBuildRefused => (
+            | Error::TestBuildRefused
+            | Error::BackupBuildRefused => (
                 MessageId::InternalError,
                 vec![("code", self.diagnostic_code().to_string())],
             ),
@@ -165,6 +178,9 @@ impl Error {
             Error::StoreOpenFailed { .. } => "E-STORE-OPEN-FAILED",
             Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",
             Error::StoreTooNew => "E-STORE-TOO-NEW",
+            Error::BackupTooNew => "E-BACKUP-TOO-NEW",
+            Error::BackupDamaged => "E-BACKUP-DAMAGED",
+            Error::BackupBuildRefused => "E-BACKUP-BUILD-REFUSED",
         }
     }
 
@@ -187,7 +203,10 @@ impl Error {
             | Error::StoreExists
             | Error::StoreOpenFailed { .. }
             | Error::TestBuildRefused
-            | Error::StoreTooNew => None,
+            | Error::StoreTooNew
+            | Error::BackupTooNew
+            | Error::BackupDamaged
+            | Error::BackupBuildRefused => None,
         }
     }
 
@@ -210,7 +229,10 @@ impl Error {
             | Error::StoreMissing
             | Error::StoreExists
             | Error::TestBuildRefused
-            | Error::StoreTooNew => Cause::None,
+            | Error::StoreTooNew
+            | Error::BackupTooNew
+            | Error::BackupDamaged
+            | Error::BackupBuildRefused => Cause::None,
         }
     }
 }
diff --git a/crates/meep-core/src/fragment.rs b/crates/meep-core/src/fragment.rs
index 49b8098..c8eb2ff 100644
--- a/crates/meep-core/src/fragment.rs
+++ b/crates/meep-core/src/fragment.rs
@@ -2,12 +2,68 @@
 //! FR-041, FOUND-05). The foundation collects fragments; the features supply their own data,
 //! schema and part of the read-me.
 
+use crate::change_log::ChainHash;
 use crate::errors::Error;
-use crate::ids::RecordId;
+use crate::ids::{AccountId, RecordId};
 use crate::ports::{Envelope, Record, RecordStore};
 use serde_json::Value;
+use std::fmt;
 use time::OffsetDateTime;
 
+/// A `major.minor` version, of the backup format or of one fragment (FR-039, CHK042). A reader
+/// refuses a greater major and reads a greater minor, ignoring what it does not know. Written as
+/// `"major.minor"`; there is no patch number, which would mean nothing for a data format.
+#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
+pub struct FormatVersion {
+    pub major: u16,
+    pub minor: u16,
+}
+
+impl FormatVersion {
+    pub const fn new(major: u16, minor: u16) -> FormatVersion {
+        FormatVersion { major, minor }
+    }
+
+    /// Exactly two dot-separated decimal numbers, each `0` or starting with `1` to `9`, each at most
+    /// `u16::MAX`. Anything else (`"1"`, `"1.0.0"`, `"01.0"`, `"-1.0"`, `"1.x"`) is `None`.
+    pub fn parse(text: &str) -> Option<FormatVersion> {
+        let (major, minor) = text.split_once('.')?;
+        Some(FormatVersion {
+            major: number(major)?,
+            minor: number(minor)?,
+        })
+    }
+
+    /// Whether a reader of `self` may read data written as `other`: the same major, or an older
+    /// one (FR-039, CHK042).
+    pub fn can_read(self, other: FormatVersion) -> bool {
+        other.major <= self.major
+    }
+}
+
+fn number(part: &str) -> Option<u16> {
+    let digits_only = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
+    let no_leading_zero = part == "0" || !part.starts_with('0');
+    if digits_only && no_leading_zero {
+        part.parse().ok()
+    } else {
+        None
+    }
+}
+
+impl fmt::Display for FormatVersion {
+    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
+        write!(f, "{}.{}", self.major, self.minor)
+    }
+}
+
+/// The change-log head at the snapshot's moment: the last entry's `seq` and full hash (FOUND-10).
+#[derive(Debug, Clone, Copy, PartialEq, Eq)]
+pub struct LogHead {
+    pub seq: u64,
+    pub hash: ChainHash,
+}
+
 /// One consistent, read-only view of the store taken at a single moment (FR-041).
 pub trait Snapshot {
     /// The moment the snapshot shows; changes after it are not in the backup (FR-042).
@@ -16,6 +72,13 @@ pub trait Snapshot {
     fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope>;
 
     fn read(&self, id: RecordId) -> Result<Record, Error>;
+
+    /// The account ID a restore adopts (R9, FR-032), read in the same snapshot.
+    fn account_id(&self) -> AccountId;
+
+    /// The change-log head in the same snapshot (FOUND-10); `None` only when the log is empty,
+    /// which a real store never is.
+    fn log_head(&self) -> Option<LogHead>;
 }
 
 /// A problem found in imported data. The restore refusal lists every problem (FR-017). A problem
@@ -33,6 +96,14 @@ pub trait BackupFragment {
     /// Stable id, for example `names`.
     fn fragment_id(&self) -> &str;
 
+    /// The version of this fragment's data, kept in the manifest (CHK042).
+    fn fragment_version(&self) -> FormatVersion;
+
+    /// How many records `data` holds, counted the feature's way, so the count can be checked
+    /// again from data read back (FR-043) or restored (FR-017); `None` when `data` is not in this
+    /// fragment's shape.
+    fn record_count(&self, data: &Value) -> Option<u64>;
+
     /// The feature's data, read from one snapshot.
     fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error>;
 
diff --git a/crates/meep-core/src/messages.rs b/crates/meep-core/src/messages.rs
index 3405fad..6277eb1 100644
--- a/crates/meep-core/src/messages.rs
+++ b/crates/meep-core/src/messages.rs
@@ -43,6 +43,7 @@ messages! {
     RestoreNeedsReplaceEverything => "restore-needs-replace-everything",
     RestoreRefused => "restore-refused",
     RestoreVersionTooNew => "restore-version-too-new",
+    RestoreBackupDamaged => "restore-backup-damaged",
     RestoreRescueWarning => "restore-rescue-warning",
     RestoreNewRecoveryKey => "restore-new-recovery-key",
     AddressInvalidSegments => "address-invalid-segments",
diff --git a/crates/meep-core/src/testing.rs b/crates/meep-core/src/testing.rs
index c99b2e3..a432b15 100644
--- a/crates/meep-core/src/testing.rs
+++ b/crates/meep-core/src/testing.rs
@@ -9,16 +9,17 @@
 
 use crate::address::Address;
 use crate::alias::Alias;
-use crate::change_log::Registry;
-use crate::clock::Clock;
+use crate::change_log::{ChainHash, ChainedEntry, Registry};
+use crate::clock::{Clock, to_rfc3339};
 use crate::detail::{DetailKey, DetailValue};
 use crate::errors::Error;
-use crate::fragment::Snapshot;
+use crate::fragment::{BackupFragment, FormatVersion, LogHead, Problem, Snapshot};
 use crate::ids::{AccountId, RecordId};
 use crate::ports::{
     Actor, ApplyError, Change, ChangeLog, Envelope, Event, EventKind, FoundationLog, KeyCustody,
     LogEntryView, Outcome, Provenance, Record, RecordStore,
 };
+use serde_json::{Value, json};
 use sha2::{Digest, Sha256};
 use std::collections::BTreeMap;
 use std::ops::Range;
@@ -445,4 +446,184 @@ impl Snapshot for FakeSnapshot {
             content: stored.content.clone(),
         })
     }
+
+    fn account_id(&self) -> AccountId {
+        self.state.account_id
+    }
+
+    /// The fake log has no stored hashes, so its head is computed here: the log chained from the
+    /// genesis hash with the real `ChainedEntry::seal` (FOUND-10).
+    fn log_head(&self) -> Option<LogHead> {
+        let mut prev = ChainHash::GENESIS;
+        let mut head = None;
+        for entry in &self.state.log {
+            let seq = entry.seq;
+            let sealed = ChainedEntry::seal(entry.clone(), prev).ok()?;
+            prev = sealed.hash();
+            head = Some(LogHead { seq, hash: prev });
+        }
+        head
+    }
+}
+
+/// A synthetic backup fragment (spec 002 T082, owner decision D87-A): plain-text records under one
+/// address prefix, exported as `{"records": [...]}`. Two of them stand in for features until
+/// spec 001's names fragment lands. Synthetic content only; never in a release build (FOUND-07).
+pub struct SampleFragment {
+    id: &'static str,
+    prefix: &'static str,
+    version: FormatVersion,
+}
+
+impl SampleFragment {
+    /// `sample-notes`, over the addresses under `Alpha.Meep.Sample.Notes`.
+    pub fn notes() -> SampleFragment {
+        SampleFragment {
+            id: "sample-notes",
+            prefix: "Alpha.Meep.Sample.Notes",
+            version: FormatVersion::new(1, 0),
+        }
+    }
+
+    /// `sample-tasks`, over the addresses under `Alpha.Meep.Sample.Tasks`.
+    pub fn tasks() -> SampleFragment {
+        SampleFragment {
+            id: "sample-tasks",
+            prefix: "Alpha.Meep.Sample.Tasks",
+            version: FormatVersion::new(1, 0),
+        }
+    }
+
+    /// The same fragment declaring another version of its data (CHK042).
+    pub fn with_version(self, version: FormatVersion) -> SampleFragment {
+        SampleFragment { version, ..self }
+    }
+
+    /// The address prefix this fragment exports.
+    pub fn prefix(&self) -> &'static str {
+        self.prefix
+    }
+}
+
+fn sample_record(snapshot: &dyn Snapshot, envelope: &Envelope) -> Result<Value, Error> {
+    let record = snapshot.read(envelope.id)?;
+    let text =
+        String::from_utf8(record.content).map_err(|_| Error::Unreadable { id: envelope.id })?;
+    let time = |t| to_rfc3339(t).map_err(|_| Error::BackupBuildRefused);
+    Ok(json!({
+        "id": envelope.id.to_string(),
+        "address": envelope.address.as_str(),
+        "provenance": envelope.provenance.as_str(),
+        "created_at": time(envelope.created_at)?,
+        "updated_at": time(envelope.updated_at)?,
+        "text": text,
+    }))
+}
+
+impl BackupFragment for SampleFragment {
+    fn fragment_id(&self) -> &str {
+        self.id
+    }
+
+    fn fragment_version(&self) -> FormatVersion {
+        self.version
+    }
+
+    fn record_count(&self, data: &Value) -> Option<u64> {
+        let records = data.get("records")?.as_array()?;
+        u64::try_from(records.len()).ok()
+    }
+
+    /// The records under this fragment's prefix, sorted by address and then ID.
+    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
+        let mut envelopes = snapshot.list(Some(self.prefix));
+        envelopes.sort_by(|a, b| (a.address.as_str(), a.id).cmp(&(b.address.as_str(), b.id)));
+        let records = envelopes
+            .iter()
+            .map(|e| sample_record(snapshot, e))
+            .collect::<Result<Vec<Value>, Error>>()?;
+        Ok(json!({ "records": records }))
+    }
+
+    fn schema(&self) -> Value {
+        json!({
+            "$schema": "https://json-schema.org/draft/2020-12/schema",
+            "type": "object",
+            "required": ["records"],
+            "properties": {
+                "records": {
+                    "type": "array",
+                    "items": {
+                        "type": "object",
+                        "required": ["id", "address", "provenance", "created_at", "updated_at", "text"],
+                        "properties": {
+                            "id": { "type": "string" },
+                            "address": { "type": "string" },
+                            "provenance": { "enum": ["entered", "imported", "restored"] },
+                            "created_at": { "type": "string" },
+                            "updated_at": { "type": "string" },
+                            "text": { "type": "string" }
+                        }
+                    }
+                }
+            }
+        })
+    }
+
+    fn readme_section(&self) -> String {
+        format!(
+            "{}: synthetic test records, one plain-text item each.",
+            self.id
+        )
+    }
+
+    /// `SAMPLE-01`: a record is not an object with a text; `SAMPLE-02`: its address is not under
+    /// this fragment's prefix.
+    fn validate(&self, data: &Value) -> Vec<Problem> {
+        let Some(records) = data.get("records").and_then(Value::as_array) else {
+            return vec![problem("SAMPLE-01", "records".to_string())];
+        };
+        let mut problems = Vec::new();
+        for (i, record) in records.iter().enumerate() {
+            if record.get("text").and_then(Value::as_str).is_none() {
+                problems.push(problem("SAMPLE-01", format!("records[{i}].text")));
+            }
+            let address = record.get("address").and_then(Value::as_str);
+            let inside = address
+                .and_then(|a| Address::parse(a).ok())
+                .is_some_and(|a| a.has_prefix(self.prefix));
+            if !inside {
+                problems.push(problem("SAMPLE-02", format!("records[{i}].address")));
+            }
+        }
+        problems
+    }
+
+    /// Saves each record again, as restored (validated data only).
+    fn apply(&self, data: &Value, store: &dyn RecordStore) -> Result<(), Error> {
+        let records = data
+            .get("records")
+            .and_then(Value::as_array)
+            .ok_or(Error::BackupDamaged)?;
+        for record in records {
+            let field = |name| record.get(name).and_then(Value::as_str);
+            let (Some(address), Some(text)) = (field("address"), field("text")) else {
+                return Err(Error::BackupDamaged);
+            };
+            store.save(
+                address,
+                text.as_bytes().to_vec(),
+                Provenance::Restored,
+                vec![],
+            )?;
+        }
+        Ok(())
+    }
+}
+
+fn problem(rule_id: &str, location: String) -> Problem {
+    Problem {
+        rule_id: rule_id.to_string(),
+        location,
+    }
 }
diff --git a/crates/meep-core/tests/errors.rs b/crates/meep-core/tests/errors.rs
index f5e64dc..4b136f5 100644
--- a/crates/meep-core/tests/errors.rs
+++ b/crates/meep-core/tests/errors.rs
@@ -37,6 +37,9 @@ fn ordinal(e: &Error) -> usize {
         Error::StoreOpenFailed { .. } => 14,
         Error::TestBuildRefused => 15,
         Error::StoreTooNew => 16,
+        Error::BackupTooNew => 17,
+        Error::BackupDamaged => 18,
+        Error::BackupBuildRefused => 19,
     }
 }
 
@@ -88,6 +91,9 @@ fn expected_code(e: &Error) -> &'static str {
         Error::StoreOpenFailed { .. } => "E-STORE-OPEN-FAILED",
         Error::TestBuildRefused => "E-BUILD-TEST-FEATURES",
         Error::StoreTooNew => "E-STORE-TOO-NEW",
+        Error::BackupTooNew => "E-BACKUP-TOO-NEW",
+        Error::BackupDamaged => "E-BACKUP-DAMAGED",
+        Error::BackupBuildRefused => "E-BACKUP-BUILD-REFUSED",
     }
 }
 
@@ -125,6 +131,9 @@ fn every_error() -> Vec<Error> {
         Error::StoreOpenFailed { cause: Cause::None },
         Error::TestBuildRefused,
         Error::StoreTooNew,
+        Error::BackupTooNew,
+        Error::BackupDamaged,
+        Error::BackupBuildRefused,
     ]
 }
 
@@ -178,6 +187,33 @@ fn store_open_failures_map_to_their_messages() {
     assert_eq!(Error::StoreTooNew.cause(), Cause::None);
 }
 
+/// FR-039 and owner decision D91-B (002:T087, T088): a backup that is too new and one that is
+/// damaged each have their own message; a backup Meep cannot assemble is a programmer error.
+#[test]
+fn backup_failures_map_to_their_messages() {
+    assert_eq!(
+        id_of(&Error::BackupTooNew),
+        Some(MessageId::RestoreVersionTooNew)
+    );
+    assert_eq!(
+        id_of(&Error::BackupDamaged),
+        Some(MessageId::RestoreBackupDamaged)
+    );
+    let refused = Error::BackupBuildRefused.message().unwrap();
+    assert_eq!(refused.id, MessageId::InternalError);
+    assert_eq!(
+        refused.args,
+        vec![("code", "E-BACKUP-BUILD-REFUSED".to_string())]
+    );
+    for e in [
+        Error::BackupTooNew,
+        Error::BackupDamaged,
+        Error::BackupBuildRefused,
+    ] {
+        assert_eq!(e.cause(), Cause::None);
+    }
+}
+
 #[test]
 fn a_broken_chain_names_the_first_broken_entry() {
     let m = Error::ChainBroken { first_seq: 17 }.message().unwrap();
diff --git a/crates/meep-core/tests/messages.rs b/crates/meep-core/tests/messages.rs
index 4145217..96f2bf7 100644
--- a/crates/meep-core/tests/messages.rs
+++ b/crates/meep-core/tests/messages.rs
@@ -47,7 +47,7 @@ fn message_ids_are_lowercase_hyphenated_and_unique() {
         );
         assert!(seen.insert(id), "duplicate {id}");
     }
-    assert_eq!(MessageId::ALL.len(), 38);
+    assert_eq!(MessageId::ALL.len(), 39);
 }
 
 #[test]
@@ -188,3 +188,18 @@ fn the_owner_approved_recovery_key_not_valid_text_is_exact() {
         "That doesn't look like a recovery key. A recovery key is 13 groups of 7 digits. Check it and try again."
     );
 }
+
+/// Owner-approved wording (D91-B, 2026-12-06; T087, T088) and the approved text it sits beside.
+/// Exact; do not reword.
+#[test]
+fn the_owner_approved_backup_damaged_text_is_exact() {
+    let c = catalog();
+    assert_eq!(
+        c["restore-backup-damaged"],
+        "This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup."
+    );
+    assert_eq!(
+        c["restore-version-too-new"],
+        "This backup was made by a newer version of Meep and cannot be read by this one. Nothing was changed. Update Meep and try again."
+    );
+}
````

- **S1.2** Commit S0.1 and S1.1 as one commit with the subject `Backup: manifest and archive tests first (002:T082, T087, T157; D90-A, D91-B)`. No trailers.
- **S1.3** First side. Use `cargo test --no-fail-fast` so every target runs. Report each result line.
  - `-p meep-backup --test archive`: 1 passed, 9 failed. Only `a_snapshot_with_no_change_log_is_refused` passes, because the stub refuses every build; each other test fails where it calls `build_archive`.
  - `-p meep-backup --test version`: 2 passed, 10 failed. `format_versions_parse_strictly` passes (the type is real), and `an_archive_without_a_readable_manifest_is_damaged` passes (the stub reads nothing). Each other test fails where it builds an archive, or where the parse-only stub accepts a manifest it must refuse.
  - `-p meep-core --test errors`: 13 passed, 1 failed (`the_code_registry_lists_every_code`): the three codes are not in `diagnostic-codes.md` yet.
  - `-p meep-core --test messages`: 9 passed, 2 failed (`the_catalog_has_exactly_the_ids_in_the_code`, `the_owner_approved_backup_damaged_text_is_exact`): the catalogue has no `restore-backup-damaged` text yet.
  - `-p meep-web --test i18n`: 0 passed, 2 failed (`every_foundation_message_renders_as_its_catalog_text`, `rendered_text_is_exact_and_values_are_isolated`), for the same reason.

## S2. The manifest and the archive (T088, T157; T087 and the T144 fragment half; D90-A, D91-B, D127-A)

- **S2.1** Apply this patch. It replaces the stubs with `manifest.rs` (`read_manifest`, `check_fragment_versions`, `read_archive_manifest`, the schema), adds `fragment.rs` (collecting the fragments) and `archive.rs` (`build_archive`), adds the D91-B line to `foundation.ftl` and its row to `contracts/owner-messages.md`, and registers the three codes in `contracts/diagnostic-codes.md`.

````diff
diff --git a/crates/meep-backup/src/archive.rs b/crates/meep-backup/src/archive.rs
new file mode 100644
index 0000000..a079353
--- /dev/null
+++ b/crates/meep-backup/src/archive.rs
@@ -0,0 +1,139 @@
+//! Assembling the owner backup archive in memory (T088; FR-016, FR-036, FR-041, FOUND-02,
+//! FOUND-05, FOUND-10, PLAN-21): one zip, entries in a fixed order, deflate, no encryption, no
+//! archive comment, every entry dated `as_of`. Writing it to disk is wave 7b's (FR-043).
+
+use crate::fragment::{collect, json_bytes};
+use crate::manifest::{FORMAT_VERSION, Feature, FileEntry, Head, Kind, Manifest};
+use meep_core::clock::to_rfc3339;
+use meep_core::errors::Error;
+use meep_core::fragment::{BackupFragment, Snapshot};
+use schemars::JsonSchema;
+use schemars::generate::SchemaSettings;
+use serde::Serialize;
+use sha2::{Digest, Sha256};
+use std::io::{Cursor, Write};
+use time::UtcOffset;
+use zip::write::SimpleFileOptions;
+use zip::{CompressionMethod, DateTime, ZipWriter};
+
+/// `data/store.json`: the store-level data a restore needs.
+#[derive(Serialize, JsonSchema)]
+struct StoreData {
+    /// The account ID a restore adopts (R9, FR-032).
+    account_id: String,
+    /// The archive format, `major.minor`.
+    format_version: String,
+}
+
+/// Build the archive for `snapshot` with every fragment and the read-me text, all read from the
+/// one snapshot (FR-041). Entry order: `READ-ME-FIRST.txt`, `manifest.json`, `data/store.json`,
+/// `data/<fragment_id>.json` by fragment ID, `schema/manifest.schema.json`,
+/// `schema/store.schema.json`, `schema/<fragment_id>.schema.json` by fragment ID.
+pub fn build_archive(
+    snapshot: &dyn Snapshot,
+    fragments: &[&dyn BackupFragment],
+    readme: &str,
+) -> Result<Vec<u8>, Error> {
+    let head = snapshot.log_head().ok_or(Error::BackupBuildRefused)?;
+    let as_of = snapshot.as_of().to_offset(UtcOffset::UTC);
+    let account_id = snapshot.account_id().to_string();
+    let collected = collect(snapshot, fragments)?;
+
+    let store = StoreData {
+        account_id: account_id.clone(),
+        format_version: FORMAT_VERSION.to_string(),
+    };
+    let mut entries: Vec<(String, Vec<u8>)> = vec![
+        ("READ-ME-FIRST.txt".to_string(), readme.as_bytes().to_vec()),
+        ("data/store.json".to_string(), json_bytes(&store)?),
+    ];
+    for fragment in &collected {
+        entries.push((format!("data/{}.json", fragment.id), fragment.data.clone()));
+    }
+    entries.push((
+        "schema/manifest.schema.json".to_string(),
+        json_bytes(&crate::manifest::manifest_schema())?,
+    ));
+    entries.push((
+        "schema/store.schema.json".to_string(),
+        json_bytes(&schema_of::<StoreData>())?,
+    ));
+    for fragment in &collected {
+        entries.push((
+            format!("schema/{}.schema.json", fragment.id),
+            fragment.schema.clone(),
+        ));
+    }
+
+    let manifest = Manifest {
+        format_version: FORMAT_VERSION.to_string(),
+        as_of: to_rfc3339(as_of).map_err(|_| Error::BackupBuildRefused)?,
+        kind: Kind::OwnerBackup,
+        account_id,
+        change_log_head: Some(Head {
+            seq: head.seq,
+            hash: head.hash.to_hex(),
+        }),
+        features: collected
+            .iter()
+            .map(|f| Feature {
+                fragment_id: f.id.clone(),
+                fragment_version: f.version.to_string(),
+                record_count: f.record_count,
+            })
+            .collect(),
+        files: entries
+            .iter()
+            .map(|(path, bytes)| file_entry(path, bytes))
+            .collect(),
+    };
+    entries.insert(1, ("manifest.json".to_string(), json_bytes(&manifest)?));
+
+    let options = SimpleFileOptions::default()
+        .compression_method(CompressionMethod::Deflated)
+        .last_modified_time(zip_time(as_of)?);
+    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
+    for (path, bytes) in &entries {
+        zip.start_file(path.as_str(), options)
+            .map_err(|_| Error::BackupBuildRefused)?;
+        zip.write_all(bytes)
+            .map_err(|_| Error::BackupBuildRefused)?;
+    }
+    let cursor = zip.finish().map_err(|_| Error::BackupBuildRefused)?;
+    Ok(cursor.into_inner())
+}
+
+fn schema_of<T: JsonSchema>() -> serde_json::Value {
+    SchemaSettings::draft2020_12()
+        .into_generator()
+        .into_root_schema_for::<T>()
+        .to_value()
+}
+
+/// An entry's path, size and the SHA-256 of its content (not of its compressed bytes), as
+/// 64 lowercase hex characters, the form `ChainHash::to_hex` uses.
+fn file_entry(path: &str, bytes: &[u8]) -> FileEntry {
+    let sha256 = Sha256::digest(bytes)
+        .iter()
+        .map(|b| format!("{b:02x}"))
+        .collect();
+    FileEntry {
+        path: path.to_string(),
+        size: bytes.len() as u64,
+        sha256,
+    }
+}
+
+/// The zip date and time of `as_of`, in UTC. Zip keeps even seconds only, from 1980 to 2107.
+fn zip_time(as_of: time::OffsetDateTime) -> Result<DateTime, Error> {
+    let year = u16::try_from(as_of.year()).map_err(|_| Error::BackupBuildRefused)?;
+    DateTime::from_date_and_time(
+        year,
+        u8::from(as_of.month()),
+        as_of.day(),
+        as_of.hour(),
+        as_of.minute(),
+        as_of.second(),
+    )
+    .map_err(|_| Error::BackupBuildRefused)
+}
diff --git a/crates/meep-backup/src/fragment.rs b/crates/meep-backup/src/fragment.rs
new file mode 100644
index 0000000..a24a6bd
--- /dev/null
+++ b/crates/meep-backup/src/fragment.rs
@@ -0,0 +1,63 @@
+//! Collecting every fragment from one snapshot (T088; FR-036, FR-041, FOUND-01): its data, its
+//! schema, its version and its record count, in fragment-ID order.
+
+use meep_core::errors::Error;
+use meep_core::fragment::{BackupFragment, FormatVersion, Snapshot};
+use std::collections::BTreeMap;
+
+/// Fragment IDs that would collide with the envelope's own entries (`data/store.json`,
+/// `schema/manifest.schema.json`).
+const RESERVED: [&str; 2] = ["store", "manifest"];
+
+/// One fragment as it goes into the archive.
+pub(crate) struct Collected {
+    pub(crate) id: String,
+    pub(crate) version: FormatVersion,
+    pub(crate) record_count: u64,
+    pub(crate) data: Vec<u8>,
+    pub(crate) schema: Vec<u8>,
+}
+
+/// Export every fragment from `snapshot`. A duplicate, reserved or malformed ID, or data the
+/// fragment's own count cannot read, is a programmer error (`BackupBuildRefused`).
+pub(crate) fn collect(
+    snapshot: &dyn Snapshot,
+    fragments: &[&dyn BackupFragment],
+) -> Result<Vec<Collected>, Error> {
+    let mut by_id = BTreeMap::new();
+    for fragment in fragments {
+        let id = fragment.fragment_id();
+        if !valid_id(id) || by_id.insert(id, *fragment).is_some() {
+            return Err(Error::BackupBuildRefused);
+        }
+    }
+    by_id
+        .into_iter()
+        .map(|(id, fragment)| {
+            let data = fragment.export(snapshot)?;
+            let record_count = fragment
+                .record_count(&data)
+                .ok_or(Error::BackupBuildRefused)?;
+            Ok(Collected {
+                id: id.to_string(),
+                version: fragment.fragment_version(),
+                record_count,
+                data: json_bytes(&data)?,
+                schema: json_bytes(&fragment.schema())?,
+            })
+        })
+        .collect()
+}
+
+/// `^[a-z][a-z0-9-]*$`, and not an envelope entry's name.
+fn valid_id(id: &str) -> bool {
+    let mut chars = id.chars();
+    let first = chars.next().is_some_and(|c| c.is_ascii_lowercase());
+    first
+        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
+        && !RESERVED.contains(&id)
+}
+
+pub(crate) fn json_bytes(value: &impl serde::Serialize) -> Result<Vec<u8>, Error> {
+    serde_json::to_vec_pretty(value).map_err(|_| Error::BackupBuildRefused)
+}
diff --git a/crates/meep-backup/src/lib.rs b/crates/meep-backup/src/lib.rs
index 124beee..728d259 100644
--- a/crates/meep-backup/src/lib.rs
+++ b/crates/meep-backup/src/lib.rs
@@ -5,18 +5,9 @@
 //! reaches it through the `Snapshot` port, and each feature through `BackupFragment` (FOUND-01).
 #![forbid(unsafe_code)]
 
+mod archive;
+mod fragment;
 pub mod manifest;
 
+pub use archive::build_archive;
 pub use manifest::{FORMAT_VERSION, check_fragment_versions, read_archive_manifest, read_manifest};
-
-use meep_core::errors::Error;
-use meep_core::fragment::{BackupFragment, Snapshot};
-
-/// Stub until S2: builds nothing.
-pub fn build_archive(
-    _snapshot: &dyn Snapshot,
-    _fragments: &[&dyn BackupFragment],
-    _readme: &str,
-) -> Result<Vec<u8>, Error> {
-    Err(Error::BackupBuildRefused)
-}
diff --git a/crates/meep-backup/src/manifest.rs b/crates/meep-backup/src/manifest.rs
index 0c6d762..9e5d05a 100644
--- a/crates/meep-backup/src/manifest.rs
+++ b/crates/meep-backup/src/manifest.rs
@@ -4,16 +4,23 @@
 //! not know are ignored (owner decision D127-A for fragments). A manifest that does not read is
 //! damaged (owner decision D91-B).
 
+use meep_core::change_log::ChainHash;
+use meep_core::clock::parse_rfc3339;
 use meep_core::errors::Error;
 use meep_core::fragment::{BackupFragment, FormatVersion};
+use meep_core::ids::AccountId;
 use schemars::JsonSchema;
 use schemars::generate::SchemaSettings;
 use serde::{Deserialize, Serialize};
 use serde_json::Value;
+use std::io::{Cursor, Read};
 
 /// The archive format this version of Meep writes and reads.
 pub const FORMAT_VERSION: FormatVersion = FormatVersion::new(1, 0);
 
+/// The largest `manifest.json` read, so a hostile archive cannot exhaust memory (PL-64).
+const MANIFEST_LIMIT: u64 = 16 * 1024 * 1024;
+
 /// The archive's manifest. The structs do not deny unknown members, so a newer minor version
 /// reads (FR-039).
 #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
@@ -77,20 +84,80 @@ pub fn manifest_schema() -> Value {
         .to_value()
 }
 
-/// Stub until S2: parses the JSON only; no version or member checks.
+/// Read and check a manifest at the format level (FR-039). The version is read before anything
+/// else, because a manifest of a newer major need not parse as this one: `BackupTooNew` for a
+/// greater major format version, `BackupDamaged` for anything that does not read as this version
+/// writes it (owner decision D91-B). Fragment versions are `check_fragment_versions`'.
 pub fn read_manifest(bytes: &[u8]) -> Result<Manifest, Error> {
-    serde_json::from_slice(bytes).map_err(|_| Error::BackupDamaged)
+    let raw: Value = serde_json::from_slice(bytes).map_err(|_| Error::BackupDamaged)?;
+    let version = raw
+        .get("format_version")
+        .and_then(Value::as_str)
+        .and_then(FormatVersion::parse)
+        .ok_or(Error::BackupDamaged)?;
+    if !FORMAT_VERSION.can_read(version) {
+        return Err(Error::BackupTooNew);
+    }
+    let manifest: Manifest = serde_json::from_value(raw).map_err(|_| Error::BackupDamaged)?;
+    check_members(&manifest)?;
+    Ok(manifest)
 }
 
-/// Stub until S2: checks nothing.
+/// Check each listed fragment's version against the fragment this Meep registered under the same
+/// ID (CHK042, T144): a greater major is `BackupTooNew`, and an older version or a greater minor
+/// of the same major is read (owner decision D127-A: the format's own rule, FR-039). A fragment
+/// this Meep does not know is left for the restore to report by name (7c, T094).
 pub fn check_fragment_versions(
-    _manifest: &Manifest,
-    _fragments: &[&dyn BackupFragment],
+    manifest: &Manifest,
+    fragments: &[&dyn BackupFragment],
 ) -> Result<(), Error> {
+    for feature in &manifest.features {
+        let written =
+            FormatVersion::parse(&feature.fragment_version).ok_or(Error::BackupDamaged)?;
+        let too_new = fragments.iter().any(|f| {
+            f.fragment_id() == feature.fragment_id && !f.fragment_version().can_read(written)
+        });
+        if too_new {
+            return Err(Error::BackupTooNew);
+        }
+    }
     Ok(())
 }
 
-/// Stub until S2: reads nothing.
-pub fn read_archive_manifest(_archive: &[u8]) -> Result<Manifest, Error> {
-    Err(Error::BackupDamaged)
+/// The manifest of a whole archive, read with `read_manifest`. An archive that does not open as a
+/// zip, or has no `manifest.json`, is damaged. Checking every entry against its recorded size and
+/// SHA-256 is the writer's verification (7b, T084) and the restore's first step (7c, T097).
+pub fn read_archive_manifest(archive: &[u8]) -> Result<Manifest, Error> {
+    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|_| Error::BackupDamaged)?;
+    let entry = zip
+        .by_name("manifest.json")
+        .map_err(|_| Error::BackupDamaged)?;
+    let mut bytes = Vec::new();
+    entry
+        .take(MANIFEST_LIMIT)
+        .read_to_end(&mut bytes)
+        .map_err(|_| Error::BackupDamaged)?;
+    read_manifest(&bytes)
+}
+
+fn check_members(manifest: &Manifest) -> Result<(), Error> {
+    let hex = |text: &str| ChainHash::from_hex(text).is_some();
+    let head = match (&manifest.kind, &manifest.change_log_head) {
+        (_, Some(head)) => hex(&head.hash),
+        (Kind::OwnerBackup, None) => false,
+        (Kind::RescueBackup, None) => true,
+    };
+    let readable = parse_rfc3339(&manifest.as_of).is_ok()
+        && manifest.account_id.parse::<AccountId>().is_ok()
+        && head
+        && manifest.files.iter().all(|f| hex(&f.sha256))
+        && manifest
+            .features
+            .iter()
+            .all(|f| FormatVersion::parse(&f.fragment_version).is_some());
+    if readable {
+        Ok(())
+    } else {
+        Err(Error::BackupDamaged)
+    }
 }
diff --git a/crates/meep-web/locales/en/foundation.ftl b/crates/meep-web/locales/en/foundation.ftl
index 6730b2d..2c80fc7 100644
--- a/crates/meep-web/locales/en/foundation.ftl
+++ b/crates/meep-web/locales/en/foundation.ftl
@@ -21,6 +21,7 @@ last-successful-backup-none = You have not made a backup yet.
 restore-needs-replace-everything = This store already holds data. Restoring will replace everything in it. Choose "Replace everything" to continue.
 restore-refused = This backup cannot be restored, and nothing was changed. These problems were found: { $problems }
 restore-version-too-new = This backup was made by a newer version of Meep and cannot be read by this one. Nothing was changed. Update Meep and try again.
+restore-backup-damaged = This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup.
 restore-rescue-warning = This is a rescue backup from a damaged store. It does not include: { $unreadable }. The old history is kept only as an unverified archive.
 restore-new-recovery-key = Your data was restored into a new store. The recovery key you had before does not open this new store. Your new recovery key is shown below, once. Keep it somewhere safe.
 address-invalid-segments = That address must have exactly five parts separated by dots.
diff --git a/specs/002-foundation/contracts/diagnostic-codes.md b/specs/002-foundation/contracts/diagnostic-codes.md
index b72b1da..9661f9a 100644
--- a/specs/002-foundation/contracts/diagnostic-codes.md
+++ b/specs/002-foundation/contracts/diagnostic-codes.md
@@ -31,5 +31,8 @@ The registry of every diagnostic code the foundation can produce (ERR-01, NAMING
 | `E-STORE-OPEN-FAILED` | `StoreOpenFailed` | Creating or opening the store failed for another reason (permission, disk I/O, locked); carries a content-free `Cause` | `store-unreadable` |
 | `E-BUILD-TEST-FEATURES` | `TestBuildRefused` | A test-only cargo feature is compiled in (meep-storage `plaintext-test-store`, `in-memory-key-store` or `failpoints`; meep-core `testing` or `failpoints`) and the build is a release build or runs without `MEEP_ALLOW_TEST_FEATURES=1`, so no store is created or opened (FOUND-07 item 3, D13) | `internal-error` |
 | `E-STORE-TOO-NEW` | `StoreTooNew` | The store's `format_version`, or its `store.keys` layout, is newer than this Meep opens, so it is not opened and nothing in it is changed (T051, D24) | `store-version-too-new` |
+| `E-BACKUP-TOO-NEW` | `BackupTooNew` | A backup's format, or one of its fragments, has a greater major version than this Meep reads, so nothing is read from it and nothing is guessed (FR-039, CHK042) | `restore-version-too-new` |
+| `E-BACKUP-DAMAGED` | `BackupDamaged` | A backup file is damaged or incomplete: no readable manifest, or a manifest member that does not read as this version writes it (D91-B) | `restore-backup-damaged` |
+| `E-BACKUP-BUILD-REFUSED` | `BackupBuildRefused` | A backup could not be assembled: a duplicate, reserved or malformed fragment ID, data a fragment's own count cannot read, or a snapshot with no change log (programmer error) | `internal-error` |
 
 Not an `Error` variant: `E-PANIC` is the fixed code the panic hook writes (ERR-01 item 1), followed by a repository path and line, or `<dep>` for a panic outside the repository.
diff --git a/specs/002-foundation/contracts/owner-messages.md b/specs/002-foundation/contracts/owner-messages.md
index 2fce356..4f438b8 100644
--- a/specs/002-foundation/contracts/owner-messages.md
+++ b/specs/002-foundation/contracts/owner-messages.md
@@ -24,6 +24,7 @@ Every message the foundation shows or returns, with its Fluent message ID (R10,
 | `restore-needs-replace-everything` | Restoring into a store that holds data (FR-017) | "This store already holds data. Restoring will replace everything in it. Choose \"Replace everything\" to continue." |
 | `restore-refused` | Any problem found in a backup (FR-017) | "This backup cannot be restored, and nothing was changed. These problems were found: {problems}" |
 | `restore-version-too-new` | Newer incompatible format version (FR-039) | "This backup was made by a newer version of Meep and cannot be read by this one. Nothing was changed. Update Meep and try again." |
+| `restore-backup-damaged` | A backup file that is damaged or incomplete (owner decision D91-B) | "This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup." |
 | `restore-rescue-warning` | Importing a rescue backup (FR-030) | "This is a rescue backup from a damaged store. It does not include: {unreadable}. The old history is kept only as an unverified archive." |
 | `restore-new-recovery-key` | After a restore into a new store (FR-032) | "Your data was restored into a new store. The recovery key you had before does not open this new store. Your new recovery key is shown below, once. Keep it somewhere safe." |
 | `address-invalid-segments` | Address does not have five segments (FR-008) | "That address must have exactly five parts separated by dots." |
````

- **S2.2** Commit S2.1 as one commit with the subject `Backup: the manifest and the archive, built in memory from one snapshot (002:T088, T157; D90-A, D91-B, D127-A)`. No trailers.
- **S2.3** Second side: the commands of S1.3 now pass with no failures: `archive` 10, `version` 12, `errors` 14, `messages` 11, `i18n` 2.

## S3. Contracts, spec and tasks (D90-A, D91-B and D127-A recorded; T082, T087, T088 and T157 ticked; T144 noted)

- **S3.1** Apply this patch. It amends `contracts/backup-archive-format.md` (the layout lists `schema/store.schema.json`; the manifest has `change_log_head`; the version, hash and entry-order rules) and `contracts/ports.md` (the D90-A members), adds three Clarifications to the `### Session 2026-12-06` of `spec.md`, ticks T082, T087, T088 and T157 with notes, and adds a note to T144, which stays open.

````diff
diff --git a/specs/002-foundation/contracts/backup-archive-format.md b/specs/002-foundation/contracts/backup-archive-format.md
index 4d8e153..5e08b4c 100644
--- a/specs/002-foundation/contracts/backup-archive-format.md
+++ b/specs/002-foundation/contracts/backup-archive-format.md
@@ -15,6 +15,7 @@ meep-backup-20261119T223000Z.zip
 │   └── <fragment_id>.json       one file per feature (for example names.json)
 ├── schema/
 │   ├── manifest.schema.json     machine-readable schema of manifest.json
+│   ├── store.schema.json        machine-readable schema of data/store.json
 │   └── <fragment_id>.schema.json  machine-readable schema of that feature's data
 └── unverified-history/          rescue backups only
     └── change-log.json          the old change log, clearly unverified (FR-031)
@@ -24,14 +25,19 @@ meep-backup-20261119T223000Z.zip
 
 | Member | Meaning |
 |---|---|
-| `format_version` | `"1.0"`: major.minor. A reader refuses a **greater major** version with the plain message "version-too-new" and never guesses; a greater minor with the same major is read, ignoring members it does not know (FR-039) |
+| `format_version` | `"1.0"`: major.minor, two decimal numbers without leading zeros. A reader refuses a **greater major** version with the plain message "version-too-new" and never guesses; a greater minor with the same major is read, ignoring members it does not know (FR-039) |
 | `as_of` | UTC time the backup's snapshot was taken, RFC 3339 (FR-041) |
 | `kind` | `"owner-backup"` or `"rescue-backup"` |
 | `account_id` | The account ID a restore adopts (R9, FR-032) |
-| `features` | List of `{fragment_id, fragment_version, record_count}` |
-| `files` | For every other entry: its path, size and SHA-256 |
+| `change_log_head` | `{seq, hash}`: the last change-log entry at `as_of`, its number and full hash (FOUND-10); required in an owner backup; absent in a rescue backup (7e, D131) |
+| `features` | List of `{fragment_id, fragment_version, record_count}`, sorted by `fragment_id`. A fragment version follows the same rule as `format_version`: a reader refuses a greater major and reads an older version or a greater minor (CHK042, owner decision D127-A) |
+| `files` | For every entry except `manifest.json` itself, in archive order: its path, size in bytes and the SHA-256 of its content |
 | `rescue` | Only for a rescue backup: what could not be read, as a list of `{record_id?, address?, reason}`, and the warning text that must be shown on import (FR-030) |
 
+Every hash, here and in `change_log_head`, is 64 lowercase hexadecimal characters. A manifest that is missing, is not JSON, or has a member that does not read as this version writes it is damaged, and the owner sees `restore-backup-damaged` (owner decision D91-B).
+
+Entry order: `READ-ME-FIRST.txt`, `manifest.json`, `data/store.json`, then `data/<fragment_id>.json` by fragment ID, then `schema/manifest.schema.json`, `schema/store.schema.json`, then `schema/<fragment_id>.schema.json` by fragment ID. Every entry is deflated, none is encrypted (FOUND-02), and every entry's time is `as_of`. The schemas are JSON Schema draft 2020-12. `data/store.json` holds `account_id` and `format_version`.
+
 ## READ-ME-FIRST.txt
 
 Rendered from `crates/meep-backup/templates/READ-ME-FIRST.txt` with placeholders for the format version, the as-of time, the feature sections and (for rescue backups) the unread-items list and the unverified-history explanation. It must say, in plain language and with no jargon:
diff --git a/specs/002-foundation/contracts/ports.md b/specs/002-foundation/contracts/ports.md
index fe0182c..6da762a 100644
--- a/specs/002-foundation/contracts/ports.md
+++ b/specs/002-foundation/contracts/ports.md
@@ -44,13 +44,17 @@ Features never receive a record key, the store key or the recovery key. There is
 
 | Member | Behavior |
 |---|---|
-| `fragment_id()` | Stable id, for example `names` |
+| `fragment_id()` | Stable id, for example `names`: lowercase letters, digits and hyphens, starting with a letter; `store` and `manifest` are reserved |
+| `fragment_version()` | The `major.minor` version of the fragment's data, kept in the manifest (CHK042; owner decision D90-A) |
+| `record_count(data)` | How many records `data` holds, counted the feature's way, so the count can be checked again from data read back or restored; none when `data` is not in the fragment's shape (owner decision D90-A) |
 | `export(snapshot)` | Returns the feature's data for the owner backup, read from one consistent snapshot (FR-041) |
 | `schema()` | Returns the machine-readable schema of that data (FR-036) |
 | `readme_section()` | Returns the feature's part of READ-ME-FIRST.txt, including how its fields map to standard formats where relevant (FR-037) |
 | `validate(data)` | Checks imported data against the feature's own rules and returns every problem found (FR-017) |
 | `apply(data)` | Writes validated data through `RecordStore` during a restore |
 
+The foundation's `Snapshot`, which `export` reads, is one consistent read of the store (FR-041): `as_of()`, `list(prefix)` and `read(id)`, plus `account_id()` and `log_head()` (the last change-log entry's `seq` and hash, FOUND-10), all from the same moment (owner decision D90-A).
+
 ## Test doubles
 
 `meep-core` provides in-memory fakes of the three ports behind a `testing` cargo feature so other crates and features can be tested before the real store lands (BUILD-01). The fakes follow the same rules above.
diff --git a/specs/002-foundation/spec.md b/specs/002-foundation/spec.md
index 2ab1fe3..258a599 100644
--- a/specs/002-foundation/spec.md
+++ b/specs/002-foundation/spec.md
@@ -44,6 +44,9 @@
 - Q: FR-029 says a damaged store is not modified in any way. A read-only connection leaves the store file and its pending write-ahead file unchanged, but SQLite rewrites its index of that file, `store.db-shm`, in place. Does "not modified" cover that index? → A: No. `store.db-shm` holds no data and SQLite rebuilds it from the log; it may change but keeps its length. The store file, its write-ahead file and the key files stay byte-identical (owner, D77-A).
 - Q: When the recovery key opens a store that fails the start-up check, does Meep still store a fresh normal key in the key slots (FR-004)? → A: No. FR-029 takes precedence: the key slots in `store.keys` stay as they were, no fresh key is stored, and the owner is asked for the recovery key again next time (owner, D78-A).
 - Q: What does the owner see when the recovery key opens a store that fails the start-up check and no fresh key is stored (D78-A)? → A: The approved `store-recovered-key-not-stored` text, unchanged, together with the damaged-store warning; no new message ID (owner, D89-A).
+- Q: The backup manifest lists each fragment's version and record count, the account ID and the change-log head (FR-039, FOUND-10). Where do they come from? → A: The ports supply them: `BackupFragment` has `fragment_version()` and `record_count(data)`, and `Snapshot` has `account_id()` and `log_head()`, read from the same snapshot as the data (owner, D90-A).
+- Q: What does the owner see when a backup file is damaged or incomplete? → A: A new message, `restore-backup-damaged`: "This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup." (owner, D91-B).
+- Q: CHK042 refuses a fragment with a greater major version and reads an older one. What about a greater minor of the same major? → A: It is read, ignoring what this version does not know: the same rule as the format version (FR-039) (owner, D127-A).
 
 ## User Scenarios & Testing *(mandatory)*
 
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 6edc629..84689be 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -208,13 +208,16 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 
 **Independent Test**: save records from two features, make an owner backup, restore it into an empty store, and confirm every record matches; then try a non-empty store, a damaged backup and a damaged store (quickstart scenarios 12 to 18, 21 to 24, 26). Parts 5a to 5d can be built in order inside this phase.
 
-- [ ] T082 [P] [US5] Write failing tests in `crates/meep-backup/tests/archive.rs` (5a, backup): the archive is one zip containing `READ-ME-FIRST.txt`, `manifest.json` (format version, as-of, kind, account ID, features with counts, SHA-256 of every other entry), `data/<fragment>.json` and `schema/<fragment>.schema.json` plus `schema/manifest.schema.json`; data validates against its schema (FR-016, FR-036, PLAN-21)
+- [x] T082 [P] [US5] Write failing tests in `crates/meep-backup/tests/archive.rs` (5a, backup): the archive is one zip containing `READ-ME-FIRST.txt`, `manifest.json` (format version, as-of, kind, account ID, features with counts, SHA-256 of every other entry), `data/<fragment>.json` and `schema/<fragment>.schema.json` plus `schema/manifest.schema.json`; data validates against its schema (FR-016, FR-036, PLAN-21)
+  - **Note 2026-12-06 (owner, D87-A, D90-A):** done in `crates/meep-backup/tests/archive.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`) with two synthetic fragments, `SampleFragment::notes()` and `tasks()` in `meep-core::testing` (D87-A): the entries and their order, each data file and the manifest valid against its draft 2020-12 schema, every other entry listed with its size and SHA-256, the format version, as-of, kind and account ID, each fragment's version and record count, one snapshot, no encryption, and the fragment-ID rules. The store-level data has its own schema, `schema/store.schema.json` (FR-036). Manifest damage is in `version.rs`.
 - [ ] T083 [P] [US5] Write failing tests in `crates/meep-backup/tests/readme.rs`: the rendered read-me contains every required topic (what Meep is, what each part holds, how fields map to the standard name formats from each feature's section, how to restore, that the file is not encrypted, the as-of moment, the format version), is plain text with no jargon list violations, and a rescue backup's read-me also lists what could not be read and explains the unverified history archive (FR-037, FR-038, FOUND-02, FOUND-05)
 - [ ] T084 [P] [US5] Write failing tests in `crates/meep-backup/tests/write_verify.rs`: a backup is written under a `.partial` name, verified (archive readable, every file's SHA-256 matches, every record present, read-me present), flushed and renamed; a failure at any step leaves no file with a final name and returns `backup-failed`; `data-model.md store_header.last_successful_backup_at` is written only after the rename (FR-043, FR-044, SC-015, FOUND-06)
 - [ ] T085 [P] [US5] Write failing tests in `crates/meep-storage/tests/backup_snapshot.rs`: saves made while a backup runs are not delayed and are not in the backup, which shows the store as of its start; after the backup, the "changes after <time>" information is available exactly when a later change exists; a multi-record change is either wholly in or wholly out (FR-018, FR-041, FR-042, SC-016)
 - [ ] T086 [P] [US5] Write failing crash tests in `crates/meep-storage/tests/crash/backup.rs`: terminating the process at every failpoint during a backup, and injecting disk-full and permission-denied errors while writing it, leaves either a verified backup or no backup-named file, and saves made during the backup survive (SC-015, FR-043)
-- [ ] T087 [P] [US5] Write failing tests in `crates/meep-backup/tests/version.rs`: the manifest carries the format version; a newer major version is refused with `restore-version-too-new` and nothing is guessed; a newer minor version with the same major is read and unknown members are ignored (FR-039, FOUND-05)
-- [ ] T088 [US5] Implement the fragment collection and the manifest in `crates/meep-backup/src/manifest.rs` and `fragment.rs` over the `BackupFragment` trait: export within one read snapshot, schema per fragment (`schemars`), counts and checksums (FR-016, FR-036, FOUND-01, PLAN-21) **[UNBLOCKS 001]**
+- [x] T087 [P] [US5] Write failing tests in `crates/meep-backup/tests/version.rs`: the manifest carries the format version; a newer major version is refused with `restore-version-too-new` and nothing is guessed; a newer minor version with the same major is read and unknown members are ignored (FR-039, FOUND-05)
+  - **Note 2026-12-06 (owner, D91-B, D127-A):** done in `crates/meep-backup/tests/version.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`): `read_manifest` refuses a greater major format with `BackupTooNew` before parsing the rest, reads a greater minor ignoring unknown members, and gives `BackupDamaged` (`restore-backup-damaged`, D91-B) for every manifest that does not read; `check_fragment_versions` applies the same rule per fragment (CHK042, D127-A).
+- [x] T088 [US5] Implement the fragment collection and the manifest in `crates/meep-backup/src/manifest.rs` and `fragment.rs` over the `BackupFragment` trait: export within one read snapshot, schema per fragment (`schemars`), counts and checksums (FR-016, FR-036, FOUND-01, PLAN-21) **[UNBLOCKS 001]**
+  - **Note 2026-12-06 (owner, D90-A):** done in `crates/meep-backup/src/fragment.rs`, `manifest.rs` and `archive.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`): `build_archive(snapshot, fragments, readme)` assembles the zip in memory from one snapshot; the ports gained `BackupFragment::fragment_version`, `record_count` and `Snapshot::account_id`, `log_head` (D90-A). `meep-backup` depends only on `meep-core`. Writing to disk is T091 (7b).
 - [ ] T089 [US5] Create the READ-ME template `crates/meep-backup/templates/READ-ME-FIRST.txt` and the renderer `crates/meep-backup/src/readme.rs` that fill placeholders and insert each feature's section, including the rescue-only sections (what could not be read, the unverified history archive); the fixed text equals `docs/format/READ-ME-FIRST.txt` (FR-037, FR-038, FR-040, PLAN-22)
 - [ ] T090 [US5] **[OWNER QUESTION]** Ask the owner to review the exact text of `crates/meep-backup/templates/READ-ME-FIRST.txt` (plain language, no jargon, what each part holds, how to restore, that the file is not encrypted) before it is treated as final (FR-037, FOUND-05, research.md open item 5)
 - [ ] T091 [US5] Implement the backup writer in `crates/meep-backup/src/writer.rs` and `verify.rs`: temporary name, full verification, flush, rename, then record data-model.md store_header.last_successful_backup_at and append `backup_made`; the `backup-not-encrypted-warning` and `backup-made` messages are produced here (FR-023, FR-043, FR-044, PLAN-21, FOUND-06)
@@ -289,6 +292,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [ ] T142 [P] Write failing tests then implement in `crates/meep-backup/src/rescue.rs`: the read-only mode offers viewing and the rescue backup only; a log-only failure keeps the store read-only until a rescue restore; no rescue backup is created when one with an identical content hash exists; repeated damaged starts have no limit (FR-028, FR-030, CHK023, CHK024, CHK026, CHK032)
 - [ ] T143 [P] Write failing tests then implement in `crates/meep-storage/src/restore.rs` (it destroys keys, so it lives with storage, T097 and T105): "empty" means no records and no log entries other than the first; the problem list shows up to 100 grouped by feature with a count of the rest; "Replace everything" requires the NAMES-07 confirmation (typed confirmation, an explicit irreversible-loss warning, an offer to back up first) and leaves nothing recoverable (FR-017, CHK033, CHK034, CHK035)
 - [ ] T144 [P] Write failing tests then implement in `crates/meep-backup/src/manifest.rs`: a per-fragment format version, a newer major refused and an older read; the last-successful-backup time ignores restores and backups made elsewhere and reads "none" until the first new backup (FR-039, FR-044, CHK041, CHK042)
+  - **Note 2026-12-06 (owner, D127-A):** the per-fragment version half is done in `crates/meep-backup/src/manifest.rs` (`check_fragment_versions`) and `tests/version.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`): a greater major is refused, an older version and a greater minor are read. The last-successful-backup half (FR-044, CHK041) is open: it lands with the writer (7b) and restore (7c).
 - [ ] T145 [P] Write failing tests then implement in `crates/meep-storage/src/lock.rs` and the start-up path: a running program means any program that opened the store through the lock; a refusal is also written to standard error and the process exits non-zero (FR-024, FR-035, CHK044, CHK045)
   - **Note 2026-11-30 (orchestrator, reversible):** lock part done: `crates/meep-storage/tests/startup_lock.rs` shows a start refused with `store-already-open` while another program holds the store through the lock, changing nothing, not even that program's unfinished first run (CHK044, D26). The standard-error line and the non-zero exit wait on owner decisions D30 and D31.
   - **Note 2026-11-30 (orchestrator, reversible):** standard-error part built as tested functions (owner decisions D30-A, D31-A, D34-A): `crates/meep-web/tests/refusal.rs` shows each refusal written as one line of its owner text with exit code 1, and `crates/meep-web/tests/store_dir.rs` shows the D32 store folder. T145 stays open until T161 has `main` call them, because until then no process exits on a refusal.
@@ -309,7 +313,8 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [ ] T154 Backup import refuses records whose address is not registered; the record is listed as not imported with its diagnostic code. (FOUND-13)
 - [ ] T155 Entries with well-formed but unknown kinds, keys or notice codes are kept unchanged and reported once as written by a newer Meep: diagnostic code E-HISTORY-NEWER, owner message ID history-from-newer-version (approved wording: "Some history was written by a newer version of Meep. It is kept unchanged. Update Meep to see it."). E-HISTORY-UNVERIFIED stays reserved for integrity failures.
 - [ ] T156 When meep-web first adds hyper or axum: add cargo-deny bans.features entries denying hyper's client feature and hyper-util's client features; verify the syntax against the installed cargo-deny version.
-- [ ] T157 Each owner backup records the change-log head (seq and full hash) in its manifest (FOUND-10).
+- [x] T157 Each owner backup records the change-log head (seq and full hash) in its manifest (FOUND-10).
+  - **Note 2026-12-06 (orchestrator, reversible):** done in `crates/meep-backup/src/archive.rs` and `tests/archive.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`): the manifest's `change_log_head` holds the last entry's `seq` and full hash from the same snapshot, checked against the chain computed with `ChainedEntry::seal`.
 - [ ] T158 The History view shows the current change-log head seq and the first 12 hex characters of its hash (FOUND-10).
 - [ ] T159 Restoring a backup compares its recorded head with the live store's head and, before the owner confirms, says how many entries back or ahead the restore goes (FOUND-10).
 - [ ] T160 LOG-01 item 9: fixtures seed unique canary strings; a test fails if any canary appears in the History log, the Diagnostic log or the boot log output.
````

- **S3.2** Commit S3.1 as one commit with the subject `Docs: backup manifest contracts, spec and tasks (002:T082, T087, T088, T144, T157; D90-A, D91-B, D127-A)`. No trailers.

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
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "Cargo.lock crates/meep-backup/Cargo.toml crates/meep-backup/src/archive.rs crates/meep-backup/src/fragment.rs crates/meep-backup/src/lib.rs crates/meep-backup/src/manifest.rs crates/meep-backup/tests/archive.rs crates/meep-backup/tests/support/mod.rs crates/meep-backup/tests/version.rs crates/meep-core/src/errors.rs crates/meep-core/src/fragment.rs crates/meep-core/src/messages.rs crates/meep-core/src/testing.rs crates/meep-core/tests/errors.rs crates/meep-core/tests/messages.rs crates/meep-web/locales/en/foundation.ftl docs/directives/Meep-Directive-ORC_2026-12-06_1502-CT.md specs/002-foundation/contracts/backup-archive-format.md specs/002-foundation/contracts/diagnostic-codes.md specs/002-foundation/contracts/owner-messages.md specs/002-foundation/contracts/ports.md specs/002-foundation/spec.md specs/002-foundation/tasks.md " ]
if [ "$(git diff origin/main...HEAD -- Cargo.lock | grep -E '^[+-][^+-]' | tr -d ' ')" != '+"serde",' ]; then echo 'Cargo.lock changed beyond the serde line'; exit 1; fi
if [ "$(git diff origin/main...HEAD -- '*Cargo.toml' | grep -E '^[+-][^+-]' | tr -d ' ')" != "$(printf '%s\n' '+serde={version="1",features=["derive"]}' '+#Thesyntheticfragmentsandthefakesnapshot;adev-onlyedge,soareleasebuildneverseesthem(FOUND-07).' '+meep-core={path="../meep-core",version="0.0.0",features=["testing"]}')" ]; then echo 'a manifest changed beyond the three meep-backup lines'; exit 1; fi
if grep -n 'meep-storage' crates/meep-backup/Cargo.toml; then echo 'meep-backup depends on storage'; exit 1; fi
if grep -rnE '\.unwrap\(\)|\.expect\(|panic!\(' crates/meep-backup/src; then echo 'a panic path in product code'; exit 1; fi
if grep -qF 'SchemaSettings::draft2020_12()' crates/meep-backup/src/manifest.rs; then :; else echo 'schema dialect not explicit'; exit 1; fi
if [ "$(grep -rhoF 'fragment_version().can_read' crates/meep-backup/src | wc -l)" = 1 ]; then :; else echo 'the fragment version rule is not in one place'; exit 1; fi
if grep -qxF 'restore-backup-damaged = This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup.' crates/meep-web/locales/en/foundation.ftl; then :; else echo 'D91-B text changed'; exit 1; fi
for code in E-BACKUP-TOO-NEW E-BACKUP-DAMAGED E-BACKUP-BUILD-REFUSED; do if grep -qF "\`$code\`" specs/002-foundation/contracts/diagnostic-codes.md; then :; else echo "$code not registered"; exit 1; fi; done
if grep -qF '│   ├── store.schema.json        machine-readable schema of data/store.json' specs/002-foundation/contracts/backup-archive-format.md && grep -qF '| `change_log_head` | `{seq, hash}`: the last change-log entry at `as_of`, its number and full hash (FOUND-10); required in an owner backup; absent in a rescue backup (7e, D131) |' specs/002-foundation/contracts/backup-archive-format.md; then :; else echo 'the contract lines 7b depends on are missing'; exit 1; fi
if grep -qF '(owner, D90-A)' specs/002-foundation/spec.md && grep -qF '(owner, D91-B)' specs/002-foundation/spec.md && grep -qF '(owner, D127-A)' specs/002-foundation/spec.md; then :; else echo 'D90-A, D91-B or D127-A not recorded'; exit 1; fi
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 371 --workspace
run 22 -p meep-backup
run 169 -p meep-storage --features plaintext-test-store
run 190 -p meep-storage --features in-memory-key-store
run 157 -p meep-storage --features failpoints
scenarios 19
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; echo 'the runs left files in the tree'; exit 1; fi
echo ACCEPT-OK
```

The runs must print `passed=371` (workspace), `passed=22` (`meep-backup`), `passed=169`, `passed=190` and `passed=157` (the three `meep-storage` feature runs), each with `failed=0`, and `19 scenarios (19 passed)`. On the base (`318d371`) the workspace run is 347 and the three feature runs are the same; this wave adds 24 tests, all in the workspace run: 10 in `archive.rs`, 12 in `version.rs`, 1 in `errors.rs` (`backup_failures_map_to_their_messages`) and 1 in `messages.rs` (`the_owner_approved_backup_damaged_text_is_exact`). `check-release-features.sh` and `check-forbid-unsafe.sh` need `jq`; run them too where it is installed (CI has it). Clippy may print the existing `unused dependency` manifest warnings; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists:
   - the first-side and second-side lines;
   - the accept-block output;
   - the owner decisions this directive cites (D87-A, D88-A, D90-A, D91-B, D104-A, D127-A);
   - the tasks ticked, and T144 left open with its note;
   - these two lines, as written:
     - "The archive is built in memory from one snapshot and depends only on `meep-core`; writing it to disk and checking every entry against its SHA-256 come with the writer (7b, T084, T091) and the restore (7c, T097)."
     - "A damaged or unreadable manifest gives `restore-backup-damaged` (D91-B); a greater major version of the format or of a fragment gives `restore-version-too-new`; a greater minor is read (FR-039, D127-A)."
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, the `ai-security-review` gate's summary line from the job log, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.

## Open question for the owner

| ID | Question | Options | Recommendation |
|---|---|---|---|
| **D127** | CHK042 says a fragment with a greater major version is refused and an older one is read. It does not say what happens to a fragment with a greater minor version of the same major (for example a backup whose names fragment says `1.3`, read by a Meep that knows names `1.0`). | **A:** Read it, ignoring members this version does not know: the same rule as the format version (FR-039). **B:** Refuse it with `restore-version-too-new`, so only a fragment version this Meep knows exactly is read. **C:** Read it, but tell the owner that some newer details may be left out (a new message to approve). | **A.** It is the rule the owner already confirmed for the format itself (FR-039), so one rule covers both, and a minor version is by definition a compatible addition. B would refuse backups that this Meep can read, after every small feature addition. C adds a warning the owner cannot act on and a new text to approve. With A the rule lives in one function, `check_fragment_versions`, and the contract's `features` row. |

To accept: `D127-A`, or name another option.

**Notes for later waves (not 7a work):**
- 7b must check, before its start, the two contract lines its approved READ-ME text depends on (TPM condition on D104): the layout line ``│   ├── store.schema.json        machine-readable schema of data/store.json`` and the manifest row starting ``| `change_log_head` |`` (which now also says the head is required in an owner backup and absent in a rescue backup, 7e, D131). The S4 block here checks both exist.
- `docs/format/fragments/README.md` says names adds its fragment "under `names/`", while the contract says `data/names.json`. 7f reconciles the published copy.
- Spec 001's real names fragment will probably want schemars-derived schemas, which adds schemars to `meep-core` in spec 001's wave. Not a 7a change.
