# Contract: Owner backup archive (format version 1.0)

FR-016 to FR-019, FR-036 to FR-044, FOUND-02, FOUND-03, FOUND-05, FOUND-06, PLAN-21, PLAN-22, PLAN-23.

## Layout

An owner backup is **one zip archive**. The file name is `meep-backup-<as-of UTC, compact>.zip` (for example `meep-backup-20261119T223000Z.zip`); a rescue backup uses `meep-rescue-backup-<as-of UTC, compact>.zip`. When that name, or its `.partial` name, is taken in the folder, the rescue backup takes the first free one of `...Z-2.zip`, `...Z-3.zip` and on.

```text
meep-backup-20261119T223000Z.zip
├── READ-ME-FIRST.txt            plain text, plain language, complete on its own (FR-037)
├── manifest.json                format version, as-of time, features, counts, SHA-256 of every other entry
├── data/
│   ├── store.json               the store-level data: account ID, format info
│   └── <fragment_id>.json       one file per feature (for example names.json)
├── schema/
│   ├── manifest.schema.json     machine-readable schema of manifest.json
│   ├── store.schema.json        machine-readable schema of data/store.json
│   └── <fragment_id>.schema.json  machine-readable schema of that feature's data
└── unverified-history/          rescue backups, and owner backups of a store that keeps old history
    └── change-log.json          old change logs, clearly unverified (FR-031)
```

## manifest.json

| Member | Meaning |
|---|---|
| `format_version` | `"1.0"`: major.minor, two decimal numbers without leading zeros. A reader refuses a **greater major** version with the plain message "version-too-new" and never guesses; a greater minor with the same major is read without the members it does not know, and the preview of a restore says that they will be left out (FR-039) |
| `as_of` | UTC time the backup's snapshot was taken, RFC 3339 (FR-041) |
| `kind` | `"owner-backup"` or `"rescue-backup"` |
| `account_id` | The account ID a restore adopts (R9, FR-032) |
| `change_log_head` | `{seq, hash}`: the last change-log entry at `as_of`, its number and full hash (FOUND-10); required in an owner backup; absent in a rescue backup (7e, D131) |
| `features` | List of `{fragment_id, fragment_version, record_count}`, sorted by `fragment_id`. A fragment version follows the same rule as `format_version`: a reader refuses a greater major and reads an older version or a greater minor (CHK042, owner decision D127-A) |
| `files` | For every entry except `manifest.json` itself, in archive order: its path, size in bytes and the SHA-256 of its content |
| `rescue` | Required in a rescue backup and only there (FR-030): `{record_count, unread, record_warnings, warning}`, see "The rescue section" |

Every hash, here and in `change_log_head`, is 64 lowercase hexadecimal characters. A manifest that is missing, is not JSON, or has a member that does not read as this version writes it is damaged, and the owner sees `restore-backup-damaged` (owner decision D91-B).

Entry order: `READ-ME-FIRST.txt`, `manifest.json`, `data/store.json`, then `data/<fragment_id>.json` by fragment ID, then `schema/manifest.schema.json`, `schema/store.schema.json`, then `schema/<fragment_id>.schema.json` by fragment ID, then, in a rescue backup and in an owner backup of a store that keeps old history, `unverified-history/change-log.json`. Every entry is deflated, none is encrypted (FOUND-02), and every entry's time is `as_of`. The schemas are JSON Schema draft 2020-12. `data/store.json` holds `account_id` and `format_version`.

### The rescue section (T105)

A rescue backup without this section, one that names a `change_log_head`, an owner backup with this section, and a `record_count` that is not the sum of the features' counts are all damaged.

| Member | Meaning |
|---|---|
| `record_count` | How many records the backup holds |
| `left_out` | Everything that is not in it or could not be checked, one item a reason: `{reason, count?, records?}`. Empty only when Meep knows of nothing. The reasons are below; a reader keeps one it does not know from a newer minor version, so a new reason raises that version |
| `record_warnings` | `{count, records}`: records in the backup that break a rule their feature checks now, each `{record_id, rule_id}`; the records are kept as they were stored (FR-053) |
| `warning` | `{message_id, unreadable}`: the owner message an import must repeat, `restore-rescue-warning`, and what fills its `unreadable`. The wording itself is the catalog's alone (R10) |

| Reason in `left_out` | Meaning |
|---|---|
| `unreadable` | These records do not decrypt or fail their integrity checks: `count`, and `records` as `{record_id, address?}`. The address says the feature; it is absent when the row does not say it |
| `missing` | The history, which verified, says records should exist whose rows are gone: `count` alone, because nothing names them |
| `missing-not-checked` | The history or the data file is damaged, so nothing can say whether records are missing |
| `damaged-part` | Part of the data file failed its checks, so records may be lost that nothing names |
| `history-part` | Part of the old history could not be read (`read_to_end` is `false`) |
| `history-too-large` | The old history is over the size limit, or has an entry or import over the limit for one, so the archive holds none of it (`too_large` is `true`) |

A `count` is always the true total. The two lists of records name as many as fit in 4 MiB each, so the manifest stays inside the reader's limit; a list shorter than its `count` was cut. None of it holds anything of a record's content.

`schema/manifest.schema.json` in a rescue backup requires this section. The one in an owner backup does not mention it.

### `unverified-history/change-log.json` (FR-031)

`{verified, too_large, read_to_end, imports, entries, earlier_archive}`. `verified` is always `false`. The file is always there in a rescue backup. When the history does not fit the size limits beside the records, the records come first: `too_large` is `true` and both lists are empty. `read_to_end` is `false` when part of the history could not be read. Both speak only of this reading, never of an earlier one. `entries` is the store's own change log and `earlier_archive` the rows of its `unverified_log_archive`, each in stored order. An entry has data-model.md's members: `seq`, `ts`, `record_id`, `kind`, `details`, `stored_prev_hash`, `stored_hash`.

- Every value is as found: gaps, duplicates and details that do not read are kept. A stored value that is no text, number or null is `{"hex": "..."}`. An infinite number, which JSON lacks, is `{"real": "inf"}` or `{"real": "-inf"}`; a real number that is none is null, because SQLite gives it as null. When a table has a column Meep does not know, only one of `actor` and `outcome`, or a row id twice, the rest is given and `read_to_end` is `false`.
- `imports` are the rows of `unverified_log_import`, oldest first, without their `id` and with `held`: `source_as_of`, `imported_at`, `read_to_end`, `too_large`, `entry_count`, each of which may be null (unknown), and `held`, how many of that import's entries this file holds. `earlier_archive` has them in the same order, so `held` marks where one import ends. `held` is less than `entry_count` when entries were lost since, and 0 when this history was too large; the imports stay then. An import whose row was lost, or contradicts its entries, is given as one of which only `held` is known, and `read_to_end` is `false`. A lost row that no entry names is missed by its number, because the numbers have no gap: lost rows side by side are given as one unknown import with a `held` of 0, so that a restored store still tells of them, and `read_to_end` is `false`. Rows lost at the end are missed by the number of imports that the restore wrote in its change-log entry (`import_count`; **Confirmed**, owner, 2026-12-31). A damaged store whose entry does not read says no such number, so a rescue from it can miss them. `imports` is required and stands before both lists, because it says which import each entry belongs to and the file is read once; a file without it, or with it later, is damaged.
- `record_id` is what the source has. The change log names a record by its alias (FR-048), so in `entries` it is the alias.
- `entries` also have `actor` and `outcome`, which the change log stores.
- `earlier_archive` entries also have their own `source_as_of` and `imported_at`, and `actor` and `outcome` when that archive kept them: both or neither, never a made-up value. For `entries` the source's moment is the manifest's `as_of`; it is not repeated here, so that two rescue backups of the same damage hold the same file (CHK024).

**In an owner backup** (**Confirmed**, owner, 2026-12-31: later ordinary backups carry the old history along) the file is there exactly when the store keeps old history (store version 2). It is written whole: `entries` is empty, because an owner backup does not hold the store's own change log, `too_large` is `false`, and `read_to_end` is `true` unless an import is lost. A row of `unverified_log_import` that is gone or contradicts its entries, as after an edit outside Meep, does not stop the backup: every entry goes along, that import is one of which only `held` is known, `read_to_end` is `false`, and the owner is told `backup-old-history-unknown` (**Confirmed**, the same day: "Back up and say so"). A lost import that has no entries left marks no part of the backup, so this message is not shown for it. The owner is told `backup-old-history-missing` instead, because entries may have gone with it, up to the whole old history. Meep cannot tell a lost import that never had entries, as of a history that was too large, from one that lost them, so the message is shown for both (settled by the PO, 2026-12-31). The file and the outcome say it too (`CarriedHistory::import_lost`, `unknown_without_entries`). Entries that are gone while their import is still there leave `held` below `entry_count`, and `read_to_end` stays `true`. The outcome counts them (`entries_missing`), and the owner is told `backup-old-history-missing`, beside the other message when both are true (**Confirmed**, the same day). A history that makes the backup too large refuses it (`E-BACKUP-TOO-LARGE`, with a text of its own when the records alone would fit) and is never left out in silence (Confirmed, the same day). One that does not read at all fails it (`E-BACKUP-FAILED`; **Proposed**). A check takes any other such file, and another file under `unverified-history/`, for damage. A member or a file that a newer minor version added is `BackupTooNew`, as in a rescue backup (**Confirmed**, owner, 2026-12-31). When the file holds entries, `READ-ME-FIRST.txt` has one paragraph more, after the list of parts (**Confirmed**, the same day, word for word): "This backup also holds old history from a damaged store, in unverified-history/change-log.json. Meep could not verify it. It is kept only as a record."

Its size limit is that of a data file. One entry, or one import, has a limit too, because a restore stores it as one row, and SQLite holds no row over 1,000,000,000 bytes: its values together may take 999,999,000 bytes in the store (`OLD_ROW_LIMIT`). A text counts as UTF-8, `{"hex": "..."}` as the bytes it stands for, a number as 8, and a time that a restore adds as 30. A file with a larger one is damaged, so a rescue gives up a history that has one, as it does one over the size limit; an import that is itself over the limit is then given as one of which nothing is known. A reader checks it as its own kind of entry. A restore of a rescue backup, or of an owner backup that carries this file, makes a store of version 2 and keeps the history there (T105). Any other entry under `unverified-history/` is `BackupTooNew` when a newer minor version wrote the backup, and damage otherwise.

### Checking a rescue backup (T105)

The one archive check also decides whether a rescue backup agrees with itself, before anything is written. The writer's own verification runs the same rules. A file that breaks one is damaged (D91-B) and refused whole:

- **Records:** no record id is held twice, in one feature or across two.
- **Reasons:** each stands once. `unreadable` and `missing` have a count of 1 or more, the others none; only `unreadable` names records. `missing` and `missing-not-checked` exclude each other.
- **Lists:** a list is never longer than its count, and empty only when the count is 0. An unreadable record is named once and is not in the backup; a warning is about a record that is.
- **History:** the file has exactly the members above, each once (`imports` before the two lists), and `verified` is `false`. The `held` of its imports add up to the length of `earlier_archive`; none is more than its `entry_count`; and an import that was too large has `read_to_end` `false` and an `entry_count` of 0. `history-part` stands in the section exactly when `read_to_end` is `false` and `too_large` is not `true`; `history-too-large` exactly when `too_large` is `true`, and then both lists are empty. A whole number outside -9223372036854775808 to 9223372036854775807 is one no store can hold, so it is damage, found before anything can round it. Otherwise what an entry says is never judged: gaps, repeated numbers and odd values are as found.
- **Entries:** only those of the layout above, for the features the manifest lists.
- **Warning:** `message_id` is `restore-rescue-warning`.

The preview's `rescue` then says what the backup holds and what it does not. The phrase in the warning is made again from the checked reasons; the manifest's `unreadable` text is never shown, and a difference between the two is no damage, because the wording may change. A reason that a newer minor version added is kept, and told with a phrase of its own (**Confirmed**, owner, 2026-12-31: "something this version of Meep does not know about"). An entry, or a member of `manifest.json`, that such a version added is no damage either, in either kind of backup: the preview says that it will not be restored (`restore-unknown-parts`; **Confirmed**, owner, 2026-12-31). A member of the history file, or another file under `unverified-history/`, that such a version added is `BackupTooNew` (**Confirmed**, owner, 2026-12-31): a restore would lose it, and the old history is kept as found (FR-031) or not restored. In a file of this version each of these is damage.

An entry whose name is in the ZIP twice makes the backup damaged, whatever both hold.

A member that stands twice in one object of `manifest.json` or of a data file is not refused: the last one counts, for an owner backup too. Only the history file refuses it.

### When a rescue backup already exists (CHK024)

No rescue backup is made when the target folder holds one that verifies and has the same content hash: the SHA-256 of its manifest without `as_of` and without the entry for `READ-ME-FIRST.txt`, which prints it. The manifest holds the SHA-256 of every other part. Only regular files count: symbolic links and Windows reparse points are excluded, hard links can count. That, and what the file holds, is decided from one open file that must still have the name afterwards. Only the target folder is searched (known issue RESCUE-05).

A rescue backup tells its time and counts only after the finished file was read back under its final name and its manifest was equal to the one just built. Any other file there, and one that could not be read back, stays, and the rescue did not finish (`E-BACKUP-UNCONFIRMED`); when it is known that none is left, it is `E-BACKUP-FAILED`. What another program, such as a folder synchroniser, can still do in that folder (known issue RESCUE-06):

- What it changes after the last check is not seen, and a change to bytes that were read already may go unnoticed.
- After a failed write, flush or naming, after a successful naming and, for an ordinary backup, after a failed check, the partial file is removed by its name, so a file that was put there in that moment goes with it. This clean-up is best effort, and a failed flush of the folder can leave both names.
- Where the folder has no hard links (D158), the final name is checked and then taken by a rename, so a file that gets that name in between is replaced; so is one whose name could not be checked.
- A file put at the partial name between the check and the naming gets the final name. The rescue then refuses, unless the file verifies with the expected manifest, and the file stays there. An ordinary backup does not read its file back after the naming, so it does not notice.
- When the partial or the finished file cannot be read back, for example because a scanner holds it, or it cannot be told what has its name, the rescue refuses although the file may be good. It stays, not encrypted, and the owner message is `backup-unconfirmed` (step 4 below). "Not found" counts as gone only while the folder itself is there. A drive that was removed and leaves an empty folder in its place, as on Linux, is then taken for a file that is gone. The next rescue recognizes it only if it can then verify it and the content still matches.
- Two rescues into one folder at the same time can both write the same content; the search holds only for one after the other.
- On Windows, a file that is a reparse point does not count as already there, so Meep may try to make another. A finished rescue file that became a reparse point but no link still counts when it was read back whole with the size and SHA-256 of the bytes that Meep wrote (**Confirmed**, owner, 2026-12-31) and its attributes, before and after that read, do not say that content is elsewhere. Otherwise a reparse point on the finished rescue file, or on the partial file of a rescue, prevents verification (`E-BACKUP-UNCONFIRMED`, unless it is a link). An ordinary backup whose partial file is a reparse point fails and removes that file. A folder synchroniser such as OneDrive may make the files it has synced reparse points, so in a synced folder each rescue may make a new file.

### Checking `data/store.json` (WDP-7c N1, DL21)

A restore reads `data/store.json` only after checking it against Meep's own store data, not against the archive's `schema/store.schema.json`, which is input, never the authority. A failure is a named problem in the restore's problem list, under `store`, before the fragments' problems; it refuses the restore whole and nothing is written (FR-017). An archive that is unreadable, or whose `data/store.json` is listed but missing or does not match its size and SHA-256, stays `restore-backup-damaged` (D91-B). The writer's own verification runs the same checks, and any problem or warning fails it, so Meep never writes a backup it would refuse.

| Rule | Check | Kind | Location | Text (**Confirmed (D170)**: the owner's text batch 2, items A1 to A6, A6 option (a)) |
|---|---|---|---|---|
| `STOREVAL-01` | `data/store.json` is listed in the manifest | Problem | `data/store.json` | "This backup is missing its store information." |
| `STOREVAL-02` | It is a JSON object holding `account_id` and `format_version` as text | Problem | `data/store.json` | "This backup's store information is not in the form Meep expects." |
| `STOREVAL-03` | `account_id` is an account ID | Problem | `account_id` | "This backup's account ID is not valid." |
| `STOREVAL-04` | `account_id` is the manifest's | Problem | `account_id` | "This backup's store information names a different account than the rest of the backup." |
| `STOREVAL-05` | `format_version` reads and is the manifest's | Problem | `format_version` | "This backup's store information names a different format than the rest of the backup." |
| `STOREVAL-06` | No other member: members this Meep does not know, which a newer version may have written, are never ignored silently (D152, XDL11) | **Warning**: the restore is not refused and still needs the typed confirmation | the member names, sorted, separated by ", " | "This backup holds information this version of Meep can't restore: { $members }. If you continue, that information is left out. To keep it, update Meep first." |

In `STOREVAL-06`'s text, `{ $members }` is its location: the member names, never their values.

The manifest keeps FR-039's tolerance of members it does not know: it describes the archive, not the owner's data. The id `store` is the store data's, never a fragment's: a manifest that lists a fragment `store` has it reported as unknown (`RESTORE-FRAGMENT-UNKNOWN`, WDP-7c N3), and `data/store.json` is never read as a fragment's data.

## READ-ME-FIRST.txt

Rendered from `crates/meep-backup/templates/READ-ME-FIRST.txt` with placeholders for the format version, the as-of time, the feature sections and (for rescue backups) the unread-items list; the explanation of the unverified history in a rescue backup, and the paragraph on it in an owner backup that carries it, are fixed text (owner, D104-A and 2026-12-31). It must say, in plain language and with no jargon:

1. What Meep is.
2. What each part of the archive holds.
3. How the fields map to the standard name formats (each feature supplies its own section through `BackupFragment::readme_section`).
4. How to restore the backup into Meep.
5. That the file is **not encrypted**: anyone who has it can read everything in it (FOUND-02).
6. The format version and the as-of moment, and that later changes are not in it (FOUND-06).
7. For a rescue backup: what could not be read and why the old history is kept only as an unverified archive (FOUND-03, FR-038).

The same full description is published at `docs/format/` (see PLAN-22); a check on every change confirms the template's fixed text equals the published copy (FR-040).

## Writing a backup (FR-043)

1. Take one consistent snapshot (a read transaction on the store) and record `as_of`.
2. Write every entry into `meep-backup-<...>.zip.partial` in the target folder.
3. Re-open the partial file and verify: the archive is readable, `manifest.json` parses, every file listed exists with the recorded SHA-256, every record counted is present, and `READ-ME-FIRST.txt` is present and non-empty.
4. Rename to the final name; the file was flushed to disk before step 3. No file with a final name exists unless step 3 passed. After a failure in steps 2 to 4 Meep looks at what is left, for either kind of backup. Only when it is known that no file of this backup is in the folder, under its partial or its final name, the owner message is `backup-failed`, which says that no backup file was made. Otherwise it is `backup-unconfirmed`: the partial file could not be removed, a rescue left what it found, the final name has a file after a failed naming, or it cannot be told. After a failed naming any file at the final name counts, whatever it holds: a network drive can name the file and still report a failure, even that the name is taken, and a file that does not match may be this backup, damaged. A final name that was taken before anything was written is `backup-failed`: nothing was created. **Confirmed** (owner): the sentence for a rescue whose file could not be read back (2026-12-30), and for either kind of backup whenever a file of it may still be there (2026-12-31). On a failure before the final name, Meep tries to remove the partial file that this call created. Only a rescue backup whose step 3 fails, or finds another content than was written, leaves it, because it may be another program's and a rescue deletes nothing it finds. An ordinary backup removes it then too: its next one into that folder would remove that name anyway (D103-A). When it cannot be removed, it stays, not encrypted (known issue BACKUP-01).
5. Only after the rename, record `last_successful_backup_at` and append `backup_made` to the log.

Changes saved during steps 1 to 4 are written to the store normally and are not held up (FR-041); after the rename, if any change is newer than `as_of`, the owner is told which time the backup reflects (FR-042).

## Reading a supplied archive (D159, D168; the streaming design)

A restore, and the writer's own verification, read the archive from its file as a stream, never whole:

1. **Before anything is read:** the file is at most D159's 2 GiB total plus D168's 64 MiB archive overhead. Longer is damaged.
2. **Before the central directory is read:** the last 22 bytes are the ZIP end record in the shape Meep writes: no comment, one disk, at most D168's 4,096 entries, and a central directory that ends where the record starts and begins with a directory header. This pins the ZIP reader to that record, so nothing is allocated on a larger count. No end record, a count that disagrees or is over the limit, or no directory header is damage. A whole end record of another shape (a comment, another disk, a directory that does not end at the record) is a ZIP another program saved again, refused as not the original (owner decision D185).
3. **The plan:** the manifest is read (at most 16 MiB) and every check that needs only the manifest and the directory is made: each listed entry is there once, nothing is unlisted, the sizes fit, the read-me is listed, each fragment is listed once and owns its data file. Unlisted entries that are all empty folder entries (a name ending in "/"), which Meep never writes, are a ZIP another program saved again (D185); any other unlisted entry is damage.
4. **One read, in file order:** every entry is read once, in the directory's order, which must be file order. Each goes through a reader that stops one byte past its declared size and hashes and counts what passes. A known fragment's data is parsed from that reader to the end of its input; its size and SHA-256 are compared with the manifest's before anything parsed from it is used, and its record count after. The old history is the one exception: it can be as large as 1 GiB and would have to be held whole for that, so a restore writes each import and entry as it is read, in the one transaction that also keeps the records. When the size or the SHA-256 is then another, or anything after it is wrong, that transaction is dropped and nothing of it is kept. Then it is handed on (validated by the preview, applied to staging by prepare) and dropped. Everything else is read into nothing. The manifest is read again in its place and must give the same bytes.
5. **The end:** the rest of the file is read, so the SHA-256 of the whole file, taken in file order during that one read, is recorded (WDP-7c R6 as restated). A file longer or shorter than its stated length is damaged. A directory that lists the entries in another order than the file holds them is a ZIP another program saved again (D185).

If the file itself fails while it is read, for example because its drive was unplugged, the restore is refused with `restore-backup-unreadable` (`E-RESTORE-BACKUP-UNREADABLE`, D170 B3 a), whatever was read so far, and nothing read is kept. A backup another program saved again (steps 2 and 5) is refused with the same outcome, whose text tells the owner to restore the original file Meep wrote (D185).

## Restoring (FR-017, FR-029 to FR-032)

1. Read `manifest.json`; refuse a newer major version (FR-039).
2. Check the store: restore into an empty store, or require the owner to choose "Replace everything" (FR-017). Before the owner confirms, say how the backup's history compares with the live store's: the same history, how many changes back, or that it cannot be compared; an empty store shows no comparison (FOUND-10, T159; D153).
3. Validate **everything first** without writing: each fragment through `BackupFragment::validate`, every address through the shared checker and, once the fragment passes its own rules, through the registry of the store restored into (`restore_preview` and `check_backup` take it; a record at an unregistered address is a problem with `E-ADDRESS-UNREGISTERED`, listed by its address cut to 120 characters; a fragment that breaks its own rules has its unknown addresses listed only after those are mended), every limit; collect every problem.
4. If any problem exists, refuse the whole restore and list every problem; nothing is written (FR-017).
5. Otherwise apply all fragments in one transaction, adopt the backup's `account_id`, create a new store key and a **new recovery key** shown once, and tell the owner plainly that the old recovery key does not open the new store (FR-032).
6. A rescue backup repeats its warning and unread-items list on import, restores only the readable records, keeps `unverified-history/change-log.json` in `unverified_log_archive` and `unverified_log_import`, and starts a fresh chain whose first normal entry is `restored_from_rescue_backup` (FR-030, FR-031).

### Prepare: one pass, then the staged store compared (7c2b2; directive 7c2b section 3)

Steps 3 to 5 run as one pass over the file, into a staged store beside the live one (`restore.staging/`), never into the live store:

- The pass is the preview's check again, read from the file once and in file order: each known fragment's data is checked against its own rules and applied to the staged store as it is read, in one transaction, and the whole file's SHA-256 is taken in that same read. Only when that SHA-256 is the one the confirmed preview took is the transaction kept; otherwise the restore is refused with `restore-backup-changed` (R6 as restated, DL22, DL32). A file that fails while it is read is refused with `restore-backup-unreadable`, and the transaction keeps nothing (DL34).
- Each record keeps its id, address, provenance and both times, to the nanosecond, as the backup holds them (D154 a). The staged store's history starts new: `store_created`, then one `restored_from_backup` (I9).
- After the transaction, and before anything else is recorded, the staged store is read back and re-exported by every known fragment, and compared with what the backup handed the restore, record by record (id, address, provenance, both times, content hash) and by count. Any difference refuses the restore with `restore-mismatch`, before anything is swapped (R7, XDL11; FR-018, SC-004). The old history is compared the same way: every row of both tables, in order, against what the backup gave. A difference there counts as one.
- Members of a fragment's data this Meep does not read are a named warning in the preview, never dropped (XDL11; `unknown_members`).
- The restore needs free space for the staged store plus a margin, the larger of 512 MiB and 10% of the free space before the restore (D168); it checks before it starts and again with the staged store's real size. Below it, the restore is refused with `restore-no-space`, naming how much to free.
