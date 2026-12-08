# Meep-Directive-ORC_2026-12-07_1739-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-backup-readme` from `origin/main`. Wave 7b2b1 of spec 002 (Story 5): READ-ME-FIRST.txt for an owner backup (T083 owner half, T089 owner part, T090). Design: `Meep-WDP-7b_2026-12-07_1200-CT`, the 7b2b addendum and its Revision 1 (item 9 splits the read-me out; Executive Coordination accepted it at design level) |
| Expected base | `origin/main` at `45d6811` or later. Check F1 to F4 first |
| Owner gate | "7b go" (owner, 2026-12-07, relayed by Executive Coordination). D88-A, D99-A, D100-A, D104-A (2026-12-06) |
| Not in this directive | The writer (7b2b2, after D146 and D147), the crash tests and the remaining snapshot cases (7b2c), the rescue fill of the template (7e), the CI comparison of the template with the published copy (7f) |
| Standard | STD-02 |

**Prepared by:** the session holding the ORC and TPM roles (owner, 2026-12-06). A5 is self-checked; the dry run is its evidence.

**What it builds:**
- `crates/meep-backup/templates/READ-ME-FIRST.txt` and `docs/format/READ-ME-FIRST.txt`: the D104-A text, byte for byte (the block in `Meep-Directive-ORC_2026-12-06_1150-CT`, "Proposed READ-ME-FIRST.txt"). It is ASCII with LF line endings and 74 lines, SHA-256 `f6935bc5cee6d29e8bd24e898feda45fc228046c723e33277dd40f9da1c33bcd`. It replaces the T010 skeleton.
- `meep_backup::readme::{TEMPLATE, render_owner, render}`:
  - fills `{{format_version}}`, `{{as_of}}` (the D99-A text) and `{{feature_sections}}` (in fragment-ID order, separated by a blank line), each exactly once;
  - drops the `{{#rescue}}` block whole;
  - refuses an unknown or unfilled placeholder, or one inside a feature's section, with `BackupBuildRefused`.
- Spec 002 gets `### Session 2026-12-07` with D104-A and D100-A. The archive contract's placeholder sentence is corrected. T090 is ticked. T083 and T089 get notes, and their boxes stay open for 7e.

**Stop-if facts (TPM condition on D104):**
- F1. `specs/002-foundation/contracts/backup-archive-format.md` lists `schema/store.schema.json` in the archive layout.
- F2. The same contract's manifest table has `change_log_head`.
- F3. `docs/format/READ-ME-FIRST.txt` still contains `{{what_meep_is}}` (the skeleton).
- F4. `crates/meep-backup/src/` has no `readme.rs`, and `crates/meep-backup/templates/` does not exist.

## Standing rules

- Apply the patches byte for byte with `git apply`. No trailers. No local paths or account names in commits or PR text.
- `Cargo.lock` does not change.
- T086 stays open; 7b2c closes it.

## S0. Record

- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-07_1739-CT.md`.

## S1. Tests first

- **S1.1** Apply:

````diff
diff --git a/crates/meep-backup/tests/readme.rs b/crates/meep-backup/tests/readme.rs
new file mode 100644
index 0000000..de1f544
--- /dev/null
+++ b/crates/meep-backup/tests/readme.rs
@@ -0,0 +1,159 @@
+//! READ-ME-FIRST.txt for an owner backup (spec 002 T083 owner half, T089, T090; FR-037, FR-040,
+//! FOUND-05; owner decisions D99-A, D100-A, D104-A). The template is the owner-approved text byte
+//! for byte, equal to the published copy, and the renderer fills it without guessing. Synthetic
+//! values only.
+
+// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
+#![allow(clippy::unwrap_used, clippy::expect_used)]
+
+use meep_backup::readme::{TEMPLATE, render, render_owner};
+use meep_core::errors::Error;
+use sha2::{Digest, Sha256};
+
+/// SHA-256 of the READ-ME text the owner approved as written (D104-A), as proposed in directive
+/// `Meep-Directive-ORC_2026-12-06_1150-CT`.
+const APPROVED_SHA256: &str = "f6935bc5cee6d29e8bd24e898feda45fc228046c723e33277dd40f9da1c33bcd";
+
+/// The plain-language check (D100-A): words the fixed text may not use. Placeholders are exempt,
+/// because each feature owns its own section.
+const JARGON: &[&str] = &[
+    "sqlcipher",
+    "sqlite",
+    "wal",
+    "write-ahead",
+    "hash",
+    "chain",
+    "envelope",
+    "fragment",
+    "payload",
+    "serialize",
+    "utf-8",
+    "rfc",
+    "api",
+    "endpoint",
+    "seq",
+    "byte",
+    "plaintext",
+    "ciphertext",
+];
+
+const AS_OF: &str = "6 December 2026, 08:30 (UTC-06:00); 14:30 UTC";
+
+fn sections() -> Vec<String> {
+    vec![
+        "alpha: synthetic test records, one plain-text item each.".to_string(),
+        "beta: synthetic test records, one plain-text item each.".to_string(),
+    ]
+}
+
+fn owner() -> String {
+    render_owner("1.0", AS_OF, &sections()).unwrap()
+}
+
+/// T089, FR-040: the compiled-in template is the published copy, byte for byte.
+#[test]
+fn the_template_equals_the_published_copy_byte_for_byte() {
+    let published = std::fs::read(concat!(
+        env!("CARGO_MANIFEST_DIR"),
+        "/../../docs/format/READ-ME-FIRST.txt"
+    ))
+    .unwrap();
+    assert_eq!(TEMPLATE.as_bytes(), published.as_slice());
+}
+
+/// T090, D104-A: the template is the text the owner approved, unchanged.
+#[test]
+fn the_template_equals_the_owner_approved_text() {
+    let digest = Sha256::digest(TEMPLATE.as_bytes());
+    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
+    assert_eq!(hex, APPROVED_SHA256);
+}
+
+/// T083, FR-037: every required topic, as the six section headings, in order.
+#[test]
+fn the_rendered_readme_covers_every_required_topic_in_order() {
+    let text = owner();
+    let headings = [
+        "1. What Meep is",
+        "2. What is in this file",
+        "3. How your information maps to the standard formats",
+        "4. How to put this backup back into Meep",
+        "5. This file is not encrypted",
+        "6. Which version and which moment this backup covers",
+    ];
+    let mut from = 0;
+    for heading in headings {
+        let at = text[from..]
+            .find(&format!("\n{heading}\n"))
+            .unwrap_or_else(|| panic!("missing or out of order: {heading}"));
+        from += at + heading.len();
+    }
+}
+
+/// D99-A: the format version and the as-of moment are filled in.
+#[test]
+fn the_format_version_and_as_of_are_filled_in() {
+    let text = owner();
+    assert!(text.contains("\nFormat version: 1.0\n"));
+    assert!(text.contains(&format!("\nCovers changes up to: {AS_OF}\n")));
+}
+
+/// Each fragment's section appears once, in the order given (fragment-ID order), a blank line
+/// apart.
+#[test]
+fn each_fragment_section_appears_once_in_order() {
+    let text = owner();
+    let [a, b] = [&sections()[0], &sections()[1]];
+    assert_eq!(text.matches(a.as_str()).count(), 1);
+    assert_eq!(text.matches(b.as_str()).count(), 1);
+    assert!(text.contains(&format!("{a}\n\n{b}")));
+}
+
+/// No placeholder is left, and an owner backup has no rescue section (7e fills it).
+#[test]
+fn no_placeholder_is_left_and_there_is_no_rescue_section() {
+    let text = owner();
+    assert!(!text.contains("{{"));
+    assert!(!text.contains("}}"));
+    assert!(!text.contains("7. What could not be read"));
+    assert!(text.ends_with("Changes you made after that moment are not in this backup.\n"));
+}
+
+/// An unknown placeholder, a missing one, a missing rescue block, or a placeholder inside a
+/// feature's own section is a programmer error, never guessed.
+#[test]
+fn an_unknown_or_unfilled_placeholder_is_refused() {
+    let refused = Err(Error::BackupBuildRefused);
+    let unknown = TEMPLATE.replacen("Format version:", "{{owner_name}} Format version:", 1);
+    assert_eq!(render(&unknown, "1.0", AS_OF, &sections()), refused);
+    let missing = TEMPLATE.replacen("{{as_of}}", "", 1);
+    assert_eq!(render(&missing, "1.0", AS_OF, &sections()), refused);
+    let twice = TEMPLATE.replacen("{{as_of}}", "{{as_of}} {{as_of}}", 1);
+    assert_eq!(render(&twice, "1.0", AS_OF, &sections()), refused);
+    let no_rescue = TEMPLATE.replacen("{{#rescue}}", "", 1);
+    assert_eq!(render(&no_rescue, "1.0", AS_OF, &sections()), refused);
+    let planted = vec!["alpha: {{as_of}}".to_string()];
+    assert_eq!(render_owner("1.0", AS_OF, &planted), refused);
+}
+
+/// D100-A: the fixed text uses no word from the jargon list (whole words, any case).
+#[test]
+fn the_fixed_text_uses_no_word_from_the_jargon_list() {
+    let fixed = TEMPLATE.to_lowercase();
+    let words: Vec<&str> = fixed
+        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
+        .filter(|w| !w.is_empty())
+        .collect();
+    for word in JARGON {
+        assert!(!words.contains(word), "jargon in the fixed text: {word}");
+    }
+}
+
+/// The fixed text is ASCII with LF line endings and no byte-order mark.
+#[test]
+fn the_text_is_ascii_with_lf_line_endings() {
+    assert!(TEMPLATE.is_ascii());
+    assert!(!TEMPLATE.contains('\r'));
+    assert!(!TEMPLATE.starts_with('\u{feff}'));
+    assert!(TEMPLATE.ends_with('\n'));
+}
````

- **S1.2** Commit S0.1 and S1.1 with the subject `Backup: read-me tests first (002:T083, T089, T090; D100-A, D104-A)`.
- **S1.3** First side: `cargo test -p meep-backup --test readme` does not compile. The only error is the missing module: `unresolved import meep_backup::readme` (E0432).

## S2. The template and the renderer

- **S2.1** Apply:

````diff
diff --git a/crates/meep-backup/src/lib.rs b/crates/meep-backup/src/lib.rs
index fd15c9e..b20f6e2 100644
--- a/crates/meep-backup/src/lib.rs
+++ b/crates/meep-backup/src/lib.rs
@@ -10,6 +10,7 @@ mod archive;
 mod fragment;
 mod ledger;
 pub mod manifest;
+pub mod readme;
 pub mod time_text;
 
 pub use archive::build_archive;
diff --git a/crates/meep-backup/src/readme.rs b/crates/meep-backup/src/readme.rs
new file mode 100644
index 0000000..acb5c90
--- /dev/null
+++ b/crates/meep-backup/src/readme.rs
@@ -0,0 +1,63 @@
+//! READ-ME-FIRST.txt for an owner backup (spec 002 T089; FR-037, FR-040, FOUND-05; owner decisions
+//! D88-A, D104-A). The fixed text is the owner-approved template, compiled in from
+//! `templates/READ-ME-FIRST.txt`, which is byte for byte `docs/format/READ-ME-FIRST.txt` (FR-040;
+//! 7f adds the CI comparison). The renderer fills three placeholders and drops the rescue block,
+//! which only a rescue backup fills (7e). Nothing is guessed: a placeholder left unfilled, or one
+//! the renderer does not know, is a programmer error (`BackupBuildRefused`).
+
+use meep_core::errors::Error;
+
+/// The owner-approved fixed text (D104-A): ASCII, LF line endings, no byte-order mark.
+pub const TEMPLATE: &str = include_str!("../templates/READ-ME-FIRST.txt");
+
+const FEATURE_SECTIONS: &str = "{{feature_sections}}";
+const FORMAT_VERSION: &str = "{{format_version}}";
+const AS_OF: &str = "{{as_of}}";
+const RESCUE_START: &str = "{{#rescue}}";
+const RESCUE_END: &str = "{{/rescue}}\n";
+
+/// The read-me for an owner backup: `format_version` (`major.minor`), `as_of` written as D99-A
+/// decides (`time_text::read_me`), and each fragment's section, already in fragment-ID order,
+/// separated by a blank line. The rescue block is left out whole.
+pub fn render_owner(
+    format_version: &str,
+    as_of: &str,
+    sections: &[String],
+) -> Result<String, Error> {
+    render(TEMPLATE, format_version, as_of, sections)
+}
+
+/// `render_owner` over any template, so the refusals can be tested on a planted template.
+pub fn render(
+    template: &str,
+    format_version: &str,
+    as_of: &str,
+    sections: &[String],
+) -> Result<String, Error> {
+    let refused = || Error::BackupBuildRefused;
+    let start = template.find(RESCUE_START).ok_or_else(refused)?;
+    let end = template[start..].find(RESCUE_END).ok_or_else(refused)? + start + RESCUE_END.len();
+    let mut text = format!("{}{}", &template[..start], &template[end..]);
+    for (placeholder, value) in [(FORMAT_VERSION, format_version), (AS_OF, as_of)] {
+        text = fill_once(&text, placeholder, value)?;
+    }
+    // Every placeholder but the feature sections is filled now; anything else in braces is a
+    // placeholder this renderer does not know.
+    if text.replacen(FEATURE_SECTIONS, "", 1).contains("{{") {
+        return Err(refused());
+    }
+    let joined = sections.join("\n\n");
+    // A feature's own section must not carry a placeholder either.
+    if joined.contains("{{") {
+        return Err(refused());
+    }
+    fill_once(&text, FEATURE_SECTIONS, &joined)
+}
+
+/// `text` with `placeholder` replaced by `value`, which must occur exactly once.
+fn fill_once(text: &str, placeholder: &str, value: &str) -> Result<String, Error> {
+    if text.matches(placeholder).count() != 1 {
+        return Err(Error::BackupBuildRefused);
+    }
+    Ok(text.replacen(placeholder, value, 1))
+}
diff --git a/crates/meep-backup/templates/READ-ME-FIRST.txt b/crates/meep-backup/templates/READ-ME-FIRST.txt
new file mode 100644
index 0000000..cee6160
--- /dev/null
+++ b/crates/meep-backup/templates/READ-ME-FIRST.txt
@@ -0,0 +1,74 @@
+READ ME FIRST: your Meep backup
+
+1. What Meep is
+Meep is a free program that keeps your own records on your own computer. It
+is meant to take some of the paperwork of care off patients, families and
+caregivers. Meep is not a doctor, a pharmacy, a legal authority or an
+official medical record, and it does not vouch for anything you keep in it.
+
+This file is a backup of everything Meep held on one computer at one moment.
+You can read it without Meep, and you can put it back into Meep.
+
+2. What is in this file
+This file is a zip file. Most computers can open it: double-click it, or use
+any program that opens zip files. Inside are these parts:
+
+- READ-ME-FIRST.txt: this explanation.
+- manifest.json: a list of every other part, with its size and a fingerprint
+  (a SHA-256 checksum) that changes if the part is changed. It also gives the
+  format version, the moment this backup covers, how many records each kind of
+  information holds, and a fingerprint of your history at that moment.
+- data/store.json: facts about your Meep data as a whole, such as its account
+  ID, a code that identifies your data.
+- data/: one more file for each kind of information Meep keeps, for example
+  data/names.json.
+- schema/: files that describe the layout of manifest.json and of each data
+  file, so that other programs can read your data correctly.
+
+The files in data/ are plain text in JSON, a common format that many programs
+can read. You can open them in any text editor.
+
+3. How your information maps to the standard formats
+Each kind of information has its own part below. It says what each field
+means and which standard format it follows, where there is one.
+
+{{feature_sections}}
+
+4. How to put this backup back into Meep
+Install Meep, open it, choose to restore a backup, and pick this file. You do
+not need to unzip it first.
+
+If Meep already holds data, it warns you and asks you to choose "Replace
+everything" before it goes on. Restoring replaces everything Meep holds, and
+this cannot be undone, so Meep offers to make a backup of it first.
+
+Meep checks the whole backup before it changes anything. If the file is
+damaged, Meep says so. If the information in it breaks one of Meep's rules,
+Meep lists the problems, up to 100, with a count of any more. Either way,
+nothing is changed. If Meep says this backup was made by a newer version of
+Meep, update Meep and try again.
+
+After a restore, Meep gives you a new recovery key and shows it once. The
+recovery key you had before does not open the restored data. Keep the new one
+somewhere safe.
+
+5. This file is not encrypted
+Anyone who has this file can read everything in it. Keep it somewhere safe.
+
+6. Which version and which moment this backup covers
+Format version: {{format_version}}
+Covers changes up to: {{as_of}}
+Changes you made after that moment are not in this backup.
+{{#rescue}}
+
+7. What could not be read
+This is a rescue backup, made from data that was damaged. It holds everything
+that could still be read. These could not be read and are not in it:
+
+{{unread_items}}
+
+Your old history could not be confirmed, because the data was damaged, so it
+is kept only as an unverified archive, in the file
+unverified-history/change-log.json. You can look at it, but Meep cannot vouch
+for it. When you restore this backup, Meep starts a new history.
+{{/rescue}}
diff --git a/docs/format/READ-ME-FIRST.txt b/docs/format/READ-ME-FIRST.txt
index b3a5589..cee6160 100644
--- a/docs/format/READ-ME-FIRST.txt
+++ b/docs/format/READ-ME-FIRST.txt
@@ -1,28 +1,74 @@
 READ ME FIRST: your Meep backup
 
-[Draft skeleton, spec 002 T010. The exact wording is for the owner to review before the first release; the writer renders it and the format-docs check compares it with this file (FR-037, FR-040).]
-
 1. What Meep is
-{{what_meep_is}}
+Meep is a free program that keeps your own records on your own computer. It
+is meant to take some of the paperwork of care off patients, families and
+caregivers. Meep is not a doctor, a pharmacy, a legal authority or an
+official medical record, and it does not vouch for anything you keep in it.
+
+This file is a backup of everything Meep held on one computer at one moment.
+You can read it without Meep, and you can put it back into Meep.
 
 2. What is in this file
-{{archive_contents}}
+This file is a zip file. Most computers can open it: double-click it, or use
+any program that opens zip files. Inside are these parts:
+
+- READ-ME-FIRST.txt: this explanation.
+- manifest.json: a list of every other part, with its size and a fingerprint
+  (a SHA-256 checksum) that changes if the part is changed. It also gives the
+  format version, the moment this backup covers, how many records each kind of
+  information holds, and a fingerprint of your history at that moment.
+- data/store.json: facts about your Meep data as a whole, such as its account
+  ID, a code that identifies your data.
+- data/: one more file for each kind of information Meep keeps, for example
+  data/names.json.
+- schema/: files that describe the layout of manifest.json and of each data
+  file, so that other programs can read your data correctly.
+
+The files in data/ are plain text in JSON, a common format that many programs
+can read. You can open them in any text editor.
 
 3. How your information maps to the standard formats
+Each kind of information has its own part below. It says what each field
+means and which standard format it follows, where there is one.
+
 {{feature_sections}}
 
 4. How to put this backup back into Meep
-{{restore_steps}}
+Install Meep, open it, choose to restore a backup, and pick this file. You do
+not need to unzip it first.
+
+If Meep already holds data, it warns you and asks you to choose "Replace
+everything" before it goes on. Restoring replaces everything Meep holds, and
+this cannot be undone, so Meep offers to make a backup of it first.
+
+Meep checks the whole backup before it changes anything. If the file is
+damaged, Meep says so. If the information in it breaks one of Meep's rules,
+Meep lists the problems, up to 100, with a count of any more. Either way,
+nothing is changed. If Meep says this backup was made by a newer version of
+Meep, update Meep and try again.
+
+After a restore, Meep gives you a new recovery key and shows it once. The
+recovery key you had before does not open the restored data. Keep the new one
+somewhere safe.
 
 5. This file is not encrypted
-Anyone who has this file can read everything in it. Keep it somewhere private.
+Anyone who has this file can read everything in it. Keep it somewhere safe.
 
 6. Which version and which moment this backup covers
 Format version: {{format_version}}
 Covers changes up to: {{as_of}}
 Changes you made after that moment are not in this backup.
 {{#rescue}}
+
 7. What could not be read
+This is a rescue backup, made from data that was damaged. It holds everything
+that could still be read. These could not be read and are not in it:
+
 {{unread_items}}
-Your old history is kept only as an unverified archive, because it could not be checked: {{unverified_history_explanation}}
+
+Your old history could not be confirmed, because the data was damaged, so it
+is kept only as an unverified archive, in the file
+unverified-history/change-log.json. You can look at it, but Meep cannot vouch
+for it. When you restore this backup, Meep starts a new history.
 {{/rescue}}
diff --git a/specs/002-foundation/contracts/backup-archive-format.md b/specs/002-foundation/contracts/backup-archive-format.md
index 5e08b4c..cff8769 100644
--- a/specs/002-foundation/contracts/backup-archive-format.md
+++ b/specs/002-foundation/contracts/backup-archive-format.md
@@ -40,7 +40,7 @@ Entry order: `READ-ME-FIRST.txt`, `manifest.json`, `data/store.json`, then `data
 
 ## READ-ME-FIRST.txt
 
-Rendered from `crates/meep-backup/templates/READ-ME-FIRST.txt` with placeholders for the format version, the as-of time, the feature sections and (for rescue backups) the unread-items list and the unverified-history explanation. It must say, in plain language and with no jargon:
+Rendered from `crates/meep-backup/templates/READ-ME-FIRST.txt` with placeholders for the format version, the as-of time, the feature sections and (for rescue backups) the unread-items list; the explanation of the unverified history is fixed text (owner, D104-A). It must say, in plain language and with no jargon:
 
 1. What Meep is.
 2. What each part of the archive holds.
diff --git a/specs/002-foundation/spec.md b/specs/002-foundation/spec.md
index 258a599..148f417 100644
--- a/specs/002-foundation/spec.md
+++ b/specs/002-foundation/spec.md
@@ -48,6 +48,11 @@
 - Q: What does the owner see when a backup file is damaged or incomplete? → A: A new message, `restore-backup-damaged`: "This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup." (owner, D91-B).
 - Q: CHK042 refuses a fragment with a greater major version and reads an older one. What about a greater minor of the same major? → A: It is read, ignoring what this version does not know: the same rule as the format version (FR-039) (owner, D127-A).
 
+### Session 2026-12-07
+
+- Q: What is the exact text of READ-ME-FIRST.txt (T090, D88-A)? → A: The text proposed in directive `Meep-Directive-ORC_2026-12-06_1150-CT`, approved as written, its rescue section included. The template `crates/meep-backup/templates/READ-ME-FIRST.txt` and the published `docs/format/READ-ME-FIRST.txt` are that text byte for byte, and a test pins its SHA-256. The rescue section's explanation of the unverified history is fixed text, so its only placeholder is the unread-items list (owner, D104-A).
+- Q: T083 asks for "no jargon list violations", but the project has no jargon list. What is checked? → A: A fixed list, approved with the text, that the read-me's fixed text may not use: SQLCipher, SQLite, WAL, write-ahead, hash, chain, envelope, fragment, payload, serialize, UTF-8, RFC, API, endpoint, seq, byte, plaintext, ciphertext. Placeholders are exempt, because each feature owns its own section (owner, D100-A).
+
 ## User Scenarios & Testing *(mandatory)*
 
 ### User Story 1 - My information is kept in an encrypted store only I can open (Priority: P1)
diff --git a/specs/002-foundation/tasks.md b/specs/002-foundation/tasks.md
index 2b2da1c..3b4766b 100644
--- a/specs/002-foundation/tasks.md
+++ b/specs/002-foundation/tasks.md
@@ -213,6 +213,7 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [x] T082 [P] [US5] Write failing tests in `crates/meep-backup/tests/archive.rs` (5a, backup): the archive is one zip containing `READ-ME-FIRST.txt`, `manifest.json` (format version, as-of, kind, account ID, features with counts, SHA-256 of every other entry), `data/<fragment>.json` and `schema/<fragment>.schema.json` plus `schema/manifest.schema.json`; data validates against its schema (FR-016, FR-036, PLAN-21)
   - **Note 2026-12-06 (owner, D87-A, D90-A):** done in `crates/meep-backup/tests/archive.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`) with two synthetic fragments, `SampleFragment::notes()` and `tasks()` in `meep-core::testing` (D87-A): the entries and their order, each data file and the manifest valid against its draft 2020-12 schema, every other entry listed with its size and SHA-256, the format version, as-of, kind and account ID, each fragment's version and record count, one snapshot, no encryption, and the fragment-ID rules. The store-level data has its own schema, `schema/store.schema.json` (FR-036). Manifest damage is in `version.rs`.
 - [ ] T083 [P] [US5] Write failing tests in `crates/meep-backup/tests/readme.rs`: the rendered read-me contains every required topic (what Meep is, what each part holds, how fields map to the standard name formats from each feature's section, how to restore, that the file is not encrypted, the as-of moment, the format version), is plain text with no jargon list violations, and a rescue backup's read-me also lists what could not be read and explains the unverified history archive (FR-037, FR-038, FOUND-02, FOUND-05)
+  - **Note 2026-12-07 (orchestrator, reversible):** owner-backup half done in 7b2b1 (WDP-7b, 7b2b Revision 1, item 9): `crates/meep-backup/tests/readme.rs` checks the six topics in order, the format version and as-of moment, each feature's section once in fragment-ID order, no placeholder left, no rescue section, the D100-A jargon list, and ASCII with LF line endings. The rescue half (what could not be read) is 7e, so the box stays open.
 - [ ] T084 [P] [US5] Write failing tests in `crates/meep-backup/tests/write_verify.rs`: a backup is written under a `.partial` name, verified (archive readable, every file's SHA-256 matches, every record present, read-me present), flushed and renamed; a failure at any step leaves no file with a final name and returns `backup-failed`; `data-model.md store_header.last_successful_backup_at` is written only after the rename (FR-043, FR-044, SC-015, FOUND-06)
 - [ ] T085 [P] [US5] Write failing tests in `crates/meep-storage/tests/backup_snapshot.rs`: saves made while a backup runs are not delayed and are not in the backup, which shows the store as of its start; after the backup, the "changes after <time>" information is available exactly when a later change exists; a multi-record change is either wholly in or wholly out (FR-018, FR-041, FR-042, SC-016)
 - [ ] T086 [P] [US5] Write failing crash tests in `crates/meep-storage/tests/crash/backup.rs`: terminating the process at every failpoint during a backup, and injecting disk-full and permission-denied errors while writing it, leaves either a verified backup or no backup-named file, and saves made during the backup survive (SC-015, FR-043)
@@ -221,7 +222,9 @@ Cargo workspace from plan.md: `crates/meep-core/`, `crates/meep-storage/`, `crat
 - [x] T088 [US5] Implement the fragment collection and the manifest in `crates/meep-backup/src/manifest.rs` and `fragment.rs` over the `BackupFragment` trait: export within one read snapshot, schema per fragment (`schemars`), counts and checksums (FR-016, FR-036, FOUND-01, PLAN-21) **[UNBLOCKS 001]**
   - **Note 2026-12-06 (owner, D90-A):** done in `crates/meep-backup/src/fragment.rs`, `manifest.rs` and `archive.rs` (directive `Meep-Directive-ORC_2026-12-06_1502-CT`): `build_archive(snapshot, fragments, readme)` assembles the zip in memory from one snapshot; the ports gained `BackupFragment::fragment_version`, `record_count` and `Snapshot::account_id`, `log_head` (D90-A). `meep-backup` depends only on `meep-core`. Writing to disk is T091 (7b).
 - [ ] T089 [US5] Create the READ-ME template `crates/meep-backup/templates/READ-ME-FIRST.txt` and the renderer `crates/meep-backup/src/readme.rs` that fill placeholders and insert each feature's section, including the rescue-only sections (what could not be read, the unverified history archive); the fixed text equals `docs/format/READ-ME-FIRST.txt` (FR-037, FR-038, FR-040, PLAN-22)
-- [ ] T090 [US5] **[OWNER QUESTION]** Ask the owner to review the exact text of `crates/meep-backup/templates/READ-ME-FIRST.txt` (plain language, no jargon, what each part holds, how to restore, that the file is not encrypted) before it is treated as final (FR-037, FOUND-05, research.md open item 5)
+  - **Note 2026-12-07 (orchestrator, reversible):** owner-backup part done in 7b2b1: the D104-A template, the published copy (byte for byte; 7f adds the CI comparison, FR-040), and `meep_backup::readme::render_owner`, which fills the format version, the D99-A as-of text and the feature sections and drops the rescue block whole. Filling the rescue block is 7e, so the box stays open (as F10 did for T089).
+- [x] T090 [US5] **[OWNER QUESTION]** Ask the owner to review the exact text of `crates/meep-backup/templates/READ-ME-FIRST.txt` (plain language, no jargon, what each part holds, how to restore, that the file is not encrypted) before it is treated as final (FR-037, FOUND-05, research.md open item 5)
+  - **Note 2026-12-07 (owner, D104-A):** the owner approved the text as written, its rescue section included; the template and the published copy are that text, and `the_template_equals_the_owner_approved_text` pins its SHA-256.
 - [ ] T091 [US5] Implement the backup writer in `crates/meep-backup/src/writer.rs` and `verify.rs`: temporary name, full verification, flush, rename, then record data-model.md store_header.last_successful_backup_at and append `backup_made`; the `backup-not-encrypted-warning` and `backup-made` messages are produced here (FR-023, FR-043, FR-044, PLAN-21, FOUND-06)
 - [x] T092 [US5] Implement the as-of snapshot in `crates/meep-storage/src/records.rs` (one read transaction for the whole export) and the post-backup check that returns the time for `backup-changes-after` when a change is newer than as-of (FR-018, FR-041, FR-042, FOUND-06)
   - **Note 2026-12-07 (orchestrator, reversible):** 7b2a (WDP-7b addendum): the snapshot is `Records::snapshot` and `StoreSnapshot` in `crates/meep-storage/src/snapshot.rs`, on its own read-only connection opened with no lock held, its moment fixed under the write mutex, closing with an owed-checkpoint retry (D101-A); reads share the record store's `list_in` and `read_in`. The port gained `Snapshot::left_out`, counted once per snapshot (D51-C, D54-A; its meaning for a backup is D145), and the fake `FakeSnapshot::set_left_out`. Executive Coordination's review (revision 1, 12 items) is folded in. The post-backup check is `BackupLedger::changed_after` (7b1, D97-A); the writer (T091) calls both in 7b2b.
````

- **S2.2** Commit with the subject `Backup: READ-ME-FIRST.txt, the approved text and its renderer (002:T089, T090; D99-A, D100-A, D104-A)`.
- **S2.3** Second side: `readme` 9 passed.

## S3. Accept when

```bash
set -euo pipefail
count() { grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'; }
run() { local want="$1"; shift; local out; out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; count "$out" "$want"; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-backup/src/lib.rs crates/meep-backup/src/readme.rs crates/meep-backup/templates/READ-ME-FIRST.txt crates/meep-backup/tests/readme.rs docs/directives/Meep-Directive-ORC_2026-12-07_1739-CT.md docs/format/READ-ME-FIRST.txt specs/002-foundation/contracts/backup-archive-format.md specs/002-foundation/spec.md specs/002-foundation/tasks.md " ]
cmp crates/meep-backup/templates/READ-ME-FIRST.txt docs/format/READ-ME-FIRST.txt
[ "$(sha256sum docs/format/READ-ME-FIRST.txt | cut -d' ' -f1)" = "f6935bc5cee6d29e8bd24e898feda45fc228046c723e33277dd40f9da1c33bcd" ]
if grep -qE '[{][{](what_meep_is|archive_contents|restore_steps|unverified_history_explanation)[}][}]' docs/format/READ-ME-FIRST.txt; then exit 1; fi
grep -q '(owner, D104-A)' specs/002-foundation/spec.md
grep -q '(owner, D100-A)' specs/002-foundation/spec.md
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 429 --workspace
run 41 -p meep-backup
run 160 -p meep-core --features testing
run 193 -p meep-storage --features plaintext-test-store
run 219 -p meep-storage --features in-memory-key-store
run 182 -p meep-storage --features failpoints
out="$(mktemp)"; MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-acceptance --test acceptance > "$out" 2>&1 || { tail -40 "$out"; exit 1; }; grep -x "35 scenarios (35 passed)" "$out"
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
if [ -n "$(git status --porcelain)" ]; then git status --porcelain; exit 1; fi
echo ACCEPT-OK
```

**Fail-side breaks (checked on the prototype, one at a time):**
- B7: change one word of the template. Two tests fail: the published-copy comparison and the SHA-256 pin.
- B8, isolated: add "hash" to both copies and update the pin. Only the jargon test fails.

## S4. Finish

Push, then open a draft PR titled `Backup: READ-ME-FIRST.txt, the approved text and its renderer (002:T083, T089, T090; D99-A, D100-A, D104-A)`. The body lists both sides, the accept output, the breaks, and what stays open: the rescue fill (7e), the CI comparison (7f), the writer (7b2b2), and T086 (7b2c). Wait for CI. Don't mark it ready or merge.
