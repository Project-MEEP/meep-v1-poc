# FOUND-17: Rescue backup from a failing drive

- **ID:** FOUND-17
- **Status:** Proposed; deferred by the owner until after V1 (2027-01-01)
- **Date:** 2027-01-01
- **Owner:** Owner. Asked for on 2027-01-01: "Yes, as the next piece (Recommended)", described as "The rescue backup follows with its own design, based on how recovery tools treat failing drives, and its own tests."
- **Owner's answers, 2027-01-01:** way B is not built before V1 ("After version 1": "Until then a failing drive can be viewed, but not saved elsewhere."). Question 1 and 2, the encrypted copy: "Keep it, USB sticks too": Meep says where it is and that it can be deleted. Question 3, a folder on the failing drive: "Warn, but allow it": "Someone without a stick can still try. It may cost the rest of the data." So a folder on the same drive gets a warning, and `E-RESCUE-SAME-DRIVE` is a warning code
- **Amends, if confirmed:** PLAN-20 and FR-045 (where a working copy is, and when it goes), for this case only
- **Refs:** DMG-02, DMG-04, FOUND-03, FOUND-16, FR-028 to FR-031, FR-045, T104, T105, RESCUE-01 to RESCUE-06, #219

Claims are marked **fact** (read in the source named), **estimate** or **hypothesis**. Nothing here was built or run.

## Context

A damaged store is copied whole, and the rescue backup is made from that copy. When the drive returns an error for part of the files there is no whole copy, so the start shows the original read-only and offers no rescue (DMG-02). The records that still read can be seen, and not saved elsewhere.

## Recommendation

**Way B: image first, then the recovery that exists.** Copy every page that reads to another drive, once, with the store closed. Mark the pages that do not read. Then run today's inspection, session and rescue writer over that image, unchanged in what they accept. The new part is the reader; the recovery, the file and the restore are built.

## 1. The pattern, and what of it fits

| Recovery tools do | Source | Here |
|---|---|---|
| Copy to another medium, then repair the copy. Never repair on a drive with read errors: "you will probably lose even more data" | ddrescue manual, 3 | Adopt. After the image, nothing reads the original |
| Good parts first, in large blocks; skip ahead after an error, further each time; go back later | ddrescue, 4; `--skip-size` | Adopt: 64 KiB blocks; the skip starts at 64 KiB and doubles up to 1 percent of the file |
| Then the failed blocks, one sector at a time, in two phases (trim, scrape) | ddrescue, 4 | Adapt: one **page** at a time, in one phase. A page with one missing byte fails its check, so less than a page is worth nothing, and a block is only 16 pages |
| Retry passes, direction reversed; none by default | ddrescue, `--retry-passes` | Adapt: one. Few pages, and one can hide many records (below) |
| A map file, so that a run can go on later | ddrescue, 8 | Adapt: in memory only. A run is minutes, not days (estimate); a second run starts anew |
| Never fill a gap in silence; mark it | ddrescue, fill mode | Adopt, with a fixed text that is not zeros (below) |
| Salvage rows from a damaged database: `.recover`, the recovery API | SQLite, recovery.html | Deviate, see way C |
| Online backup API | SQLite, `sqlite3_backup_step` | Not usable: a read error is fatal to the whole copy |

**Order of reading**, most valuable first: page 1 of the data file; the write-ahead log from front to back; the rest of the data file forwards; the skipped parts backwards; the failed blocks page by page; one retry. A page is asked for at most three times.

### What one lost page does in an encrypted store

Facts, from the pinned SQLCipher 4.21.0 source and its design page:

- Each 4,096-byte page has its own random start value and its own HMAC-SHA-512. One lost page breaks no other page's check.
- A failed check is a permanent error for that connection. Meep already opens a fresh one after each failure.
- SQLCipher accepts an **all-zero** page as good when auto-vacuum is on. Meep's record store does not turn it on. The mark is still never zeros, so nothing depends on that.

But a page is not always one record:

| Lost | Effect |
|---|---|
| A page of records | Those records, listed as unreadable or told as a damaged part |
| A free page | Nothing, yet it is told as a damaged part: the wording is careful, not wrong |
| A page that leads to others (inner page, or a table's first page) | Every record behind it. Today's walk from both ends and by index gets back some. In a small store the first page of the table can hide all of them |
| Page 1 | Everything. It holds the salt from which the checking key is made, and the list of tables. `store.keys` has no copy of the salt |
| A piece of the write-ahead log | That change **and every later one**: the log's checksum runs through all frames, and SQLite stops at the first that fails |

The last row matters most. After a cut log every record that reads is genuine, but it **may be an older version, and a record deleted in the lost part may be back.** The rescue must say so. The log is normally small, about 4 MB (SQLite folds it in from 1,000 pages on), and gone after a clean close, so this needs a hard stop as well as a failing drive.

### What the systems return

| System | Fact | Consequence |
|---|---|---|
| Windows | `ERROR_CRC` (23), `ERROR_SECTOR_NOT_FOUND` (27), `ERROR_READ_FAULT` (30), `ERROR_IO_DEVICE` (1117), `ERROR_DISK_OPERATION_FAILED` (1127) are the documented read errors. Microsoft ties `STATUS_DEVICE_DATA_ERROR` and `STATUS_DISK_OPERATION_FAILED` to bad blocks | Rust gives 23 no kind of its own, so the raw code is judged, not `ErrorKind` |
| Linux, macOS | `EIO` | The same; a read can also give fewer bytes before the bad page, and goes on from there (hypothesis) |
| SQLite over the original | Windows: `SQLITE_IOERR_READ`. Unix: `EIO` becomes `SQLITE_CORRUPT` | Two meanings for one fault: a reason not to let SQLite read the failing drive |

Only these codes mark a page as lost. Any other (drive gone, not ready, access denied, unknown) **ends the run** and no rescue is made from it: a pulled cable must never make a smaller rescue. This is today's rule, "only positive evidence of damage", at the level of the drive.

## 2. What exists and is reused

| Needed | Reused as it is |
|---|---|
| Reading records, walking damaged tables | `inspect_with_key`, `Session` (`damaged/`) |
| What can be rescued, old history | `DamagedSnapshot`, `old_history` |
| Writing, checking, naming the file | `meep_backup::write_rescue` |
| Import, its warning, preview | the restore of a rescue backup (T105) |
| Free space | `FreeSpace`, `D168_MARGIN` |
| Private folder, exclusive files | `meep_durable::private_folder`, `create_owner_only` |
| One Meep at a time | the store's lock, held throughout |

New, each with the closest existing one:

| New | Closest | Why not that |
|---|---|---|
| Image folder on another drive, `meep-rescue-image-<time>Z` | `.meep-damaged`, the working copy | It is in the store folder, so on the failing drive, and the next start removes it |
| `LostPages`: two counts and where the log is cut, in memory | `cipher_integrity_check` on the image | It finds the lost pages of the data file and nothing of the log. The list of lost pages itself is **not** kept: that check gives it again |
| Reason `newest-changes-not-read` in the manifest's `left_out` | `damaged-part` | That says records may be missing. This says records in the file may be old, or deleted since. Owner text exists in part: `wal-copy-kept`, "Some of your newest changes may be missing, because the file that held them could not be read to the end." |
| `Offered::RescueFromFailingDrive` | `Offered::RescueBackup` | That one needs no folder before it reads and takes seconds |
| Codes (names proposed): `E-RESCUE-PAGES-NOT-READ` with a count, `E-RESCUE-DRIVE-STOPPED`, `E-RESCUE-SAME-DRIVE` (a warning code) | `E-RECORD-UNREADABLE`, `E-WORK-COPY-FAILED`, none | Counts records, not pages; its advice is to close other programs; no such warning exists (the owner chose a warning, not a refusal, for a folder on the failing drive) |

The contract says that a new reason raises the archive's minor version. An archive with the new reason is 1.1; every other stays 1.0. A Meep that knows only 1.0 reads it and says "something this version of Meep does not know about" (built).

## 3. The flow for the person

1. The start finds damage and a read error. It shows the original read-only, as the owner decided, and now offers the rescue.
2. The person chooses a folder. Before anything is read: another volume, not a network folder, enough space for the image and the file.
3. Meep closes its own view of the original, then reads. It shows pages read, pages that failed, and the time since the last page that read. No forecast: ddrescue calls its own "imprecise".
4. **Stop** takes effect between two reads. The person then chooses: make the rescue from what was read, or drop it. Pages never tried count as lost, and a log not read to its end counts as cut.
5. Meep inspects the image, writes the rescue file beside it, reads it back, and says what is missing. The view goes on over the image, so the failing drive gets its rest.

**How long.** Healthy parts: a 100 MB store in a few seconds (estimate). Each page that does not read costs up to three failed reads. A Windows disk request typically times out after 60 seconds, and Microsoft describes eight retries after a time-out (in an article for Windows Server): about nine minutes for one read at the very worst. A drive that reports the bad sector itself answers sooner; how soon is not known. So: no time limit of Meep's own, progress that is honest, and Stop. Meep cannot break off a read that the system is waiting for.

### Situations that need words

No sentences are proposed here. Each needs its own after the design is confirmed.

| Situation | Cause | Industry pattern | The reader's action |
|---|---|---|---|
| Rescue offered | The drive returned a read error | Disk Utility (macOS): back up, replace the disk, do not repair | Choose a folder on another drive, now |
| Folder on the failing drive: warning | The folder is on the store's volume | ddrescue: never write to the source; here the owner chose "Warn, but allow it" | Connect another drive, or go on and accept the risk |
| Folder refused: network | SQLite's log mode does not work there | Name the limit, offer what works | Choose a local drive, copy the file later |
| Not enough space | Image and file do not fit | Say how much is missing | Free space or another drive |
| Reading, slow | Each failed read waits for the drive | ddrescue: time since the last good read | Wait, or stop |
| Stopped by the person | Their choice | Keep what was read | Use it, or drop it |
| Drive gone during the run | Cable, power, or the drive gave up | Stop, do not count it as lost pages | Reconnect, start again |
| Rescue made, parts missing | Pages did not read | Say what is missing, by count | Keep earlier backups; replace the drive |
| Newest changes not read | The log is cut | Tell loss and staleness apart | Check recent changes and deletions after the restore |
| No record reads | Page 1, or a first page, is lost | Point to the last backup, then to a recovery service | Restore the latest backup; do not run a disk repair first |
| Image kept | The rescue is incomplete (question 2) | ddrescue keeps its image | Keep or delete the folder |

## 4. Safety

- **The failing drive.** The data file, its log and the key file are opened for reading only, by standard-library reads. SQLite does not open the original during or after the run, so not even its shared index is rewritten there. The rescue's own log lines are written after the finished file has been read back. **Not covered:** a start already writes its lock, boot log and Diagnostic log into the store folder. That is older than this piece.
- **Locks.** On Unix, closing any handle of a file drops SQLite's locks on it for the whole process (SQLite, howtocorrupt 2.2). So the view is closed before the first raw read.
- **Proof.** "Same hash before and after" (SC-012) cannot be shown for a file that does not read. Instead: the files are never opened for writing, their lengths and change times are compared, every page carries its own check, and every record its own.
- **Keys.** The start has unlocked the key and holds it in memory; nothing new is stored. The image is encrypted. `store.keys` goes beside it only if the image is kept (question 2), with its keys wrapped as always.
- **Not an ordinary backup.** Built: its own kind, name and read-me; the ordinary writer refuses a damaged source; no history head.
- **Restore.** Built: the same checks, the warning with what is missing, and the old store kept. New: the reason for a cut log appears there too.
- **Log.** Codes and counts only: pages read, pages lost, log cut or not, how it ended. No page numbers, paths or record names.
- **A rescue never gets smaller by a mistake.** A read error on the image, on the good drive, stays a machine error and ends the run, as today.

## 5. Tests

SQLite tests read errors with a rigged file layer (testing.html). Meep needs none: SQLite never reads the failing file, and such a layer would need `unsafe` or a new package. The fault goes in at our own reader.

- **Port `PageSource`:** read at a position, and length. The product uses the file; tests use `BadSectors`: real bytes, a list of bad ranges, the raw error code of the system, "good on the third try", "gone after N reads", short reads, and a record of every read. Pure code, so it runs on Windows, Linux and macOS in the ordinary test run.
- **A start to a finished rescue:** the same source behind the test-only feature `failpoints`, as `write_rescue_within` is. Today's point `damaged.read` can count reads, not places, and carries no raw code.
- **Real read errors:** Linux has `dm-dust`, a block device that returns `EIO` for chosen blocks. One manual or separate job with a small loop device. Whether the hosted runners allow it is not checked. Windows and macOS have no equal that we know of: there, the raw codes are tested, not a drive.

| Rule | Planted fault that must fail |
|---|---|
| Every good page is in the image, byte for byte | Skip not gone back to |
| At most three reads for a page; good parts first | Retry without end; sequential reading |
| A lost page fails its check, never reads as empty | Zeros instead of the mark |
| Each kind of page in section 1, lost in turn: what is missing is told | The reason dropped |
| Log cut in the middle: older record, deleted record back, both told | The cut not told |
| Drive gone: no file, and no lost pages told | Unknown code counted as lost |
| No file of the store's volume is opened for writing | Image in the store folder |
| Stop at every step; a hard stop at every step | A half image taken for whole |
| Made, restored into an empty store, warning repeated | Shown as complete |

## 6. Ways, cost, slices

Lines are product plus tests. All numbers are estimates; the basis is #301, about 1,000 lines in about a day.

| Way | What | Lines | Days | For and against |
|---|---|---|---|---|
| A | No image: today's session reads the original | 250 + 350 | 1.5 | Smallest. But six walks and two or more reads of each record over the bad places, a read error would have to count as damage, and SQLite's index is rewritten on the failing drive. Against the pattern |
| **B** | **Image first, then the existing recovery** | **760 + 1,340** | **4.5** | One pass over the drive, testable on all three systems. Needs another drive. Loses what is behind a lost inner page |
| C | B, and rows read from single pages without the tree | 1,700 + 2,300 | 9 to 10 | Also gets back records behind a lost inner page. SQLite's own code for it needs extra C sources and a build flag that our build does not set; it can also bring deleted content back and change values, by its own page. Later, if ever, and only through Meep's own check of each record |

| Slice | One pull request | Lines | Days | Revert |
|---|---|---|---|---|
| 1 | The reader: order, skip, retry, codes, mark. No caller in the product | 220 + 330 | 1 | Alone |
| 2 | The reason for a cut log: manifest 1.1, read-me, phrase, preview. Never set yet | 90 + 200 | 0.5 | Alone |
| 3 | The image on another drive, the folder checks, and the session over it | 280 + 420 | 1.5 | After 4 |
| 4 | The run: offered, progress, stop, codes, messages. This turns it on below the pages | 170 + 260 | 1 | Alone; the view stays as it is today |
| 5 | Real bad blocks on Linux, and a run sheet | 0 + 130 | 0.5 | Alone |

Slice 2 needs its phrase from the owner. The page itself is spec 010 (T030).

**How we will know it works:** of the records whose pages all read, 100 percent are in the rescue; of the parts that did not read, 100 percent are told. Both from the tests in section 5.

**Stays out:** way C; a store that does not open at all (DMG-01), so also a lost page 1; a copy of the salt in `store.keys`; going on with a stopped run, and joining two runs; unbuffered reads; imaging the whole drive; telling that two partitions are one drive (on Windows a fifth system call under VZ-03); network folders; macOS until its folder check exists (DMG-03); the logs in the store folder.

**Weak side:** the person needs a second drive at a bad moment, and a small store whose one table root is lost gives nothing. An earlier backup stays the real protection, and the texts must say so.

## 7. Standards alignment

| Element | Standard and term | Disposition | Reason |
|---|---|---|---|
| Image before recovery, source read-only | GNU ddrescue 1.30, "Using ddrescue safely" | Adopt | |
| Good parts first, skipping | ddrescue, copying phase | Adopt | |
| Trimming and scraping | ddrescue, phases 2 and 4 | Adapt | The unit is the page, whose check covers all of it |
| Retry passes | ddrescue, default 0 | Adapt | One: few pages, high value each |
| Map file | ddrescue, mapfile | Adapt | In memory; runs are short, and a stored map is one more thing on disk |
| Marking bad areas | ddrescue, fill mode | Adopt | Never zeros |
| Row salvage | SQLite recovery API | Deviate | May alter values and bring back deleted content (against FR-030 and R8); extra C code. Revisit with way C |
| Copying a database | SQLite online backup API | Deviate | One read error ends it |
| Page check | SQLCipher, per-page HMAC-SHA-512 | Adopt | It proves each page of the image |
| Archive with a new reason | Semantic versioning, minor; backup-archive-format.md | Adopt | |
| Fault injection | SQLite "I/O Error Testing" | Adapt | At our reader, not in SQLite's file layer: no `unsafe` |
| Emulated bad sectors | Linux device mapper, `dm-dust` | Adopt | A real `EIO` without broken hardware |
| Advice to the person | macOS Disk Utility: back up, then replace | Adopt | |

## Questions for the owner (answered 2027-01-01)

1. **Answered: "Keep it, USB sticks too".** May the encrypted copy be made in the folder you choose, even on a USB stick where no folder can be private? Recommended: yes; the rescue file beside it is not encrypted anyway. Importance high. Urgency: before slice 3. Risk low. Consequence of no: no rescue onto FAT or exFAT sticks.
2. **Answered: "Keep it, USB sticks too" (Meep says where it is and that it can be deleted).** If a rescue is incomplete, keep the encrypted copy and its locked key file? Recommended: yes, and say where. Importance medium. Urgency: before slice 3. Risk: an encrypted copy stays until you delete it. Consequence of no: if the drive dies, no better recovery is ever possible.
3. **Answered: "Warn, but allow it" ("Someone without a stick can still try. It may cost the rest of the data.").** Asked: refuse a folder on the failing drive, with no way around it? Recommended was yes; each write can cost data that still reads. Importance high. Urgency: before slice 3. Risk: a second partition of the same drive is not noticed. Consequence: people with one drive need a stick.

## Sources

- GNU ddrescue manual 1.30: https://www.gnu.org/software/ddrescue/manual/ddrescue_manual.html
- SQLite: https://www.sqlite.org/recovery.html, https://www.sqlite.org/c3ref/backup_finish.html, https://www.sqlite.org/fileformat2.html, https://www.sqlite.org/wal.html, https://www.sqlite.org/howtocorrupt.html, https://www.sqlite.org/testing.html
- SQLCipher: https://www.zetetic.net/sqlcipher/design/, and the source in the pinned `sqlcipher-src` 421.0.0: `sqlcipher_page_cipher`, `sqlite3Codec`, `sqlcipher_codec_ctx_init_kdf_salt`, `unixRead`, `winRead`, `walDecodeFrame`, `walIndexRecover`
- Microsoft: https://learn.microsoft.com/windows/win32/debug/system-error-codes--0-499-, https://learn.microsoft.com/windows/win32/debug/system-error-codes--1000-1299-, https://learn.microsoft.com/windows-hardware/drivers/debugger/bug-check-0x7a--kernel-data-inpage-error, https://learn.microsoft.com/windows-hardware/drivers/storage/registry-entries-for-storport-miniport-drivers, https://learn.microsoft.com/troubleshoot/windows-server/backup-and-storage/disk-event-id-154
- Rust 1.100 standard library, `library/std/src/sys/io/error/`
- Linux kernel, dm-dust: https://docs.kernel.org/admin-guide/device-mapper/dm-dust.html
- macOS Disk Utility: https://support.apple.com/guide/disk-utility/repair-a-storage-device-dskutl1040/mac
