# Contract: Logging

LOG-01, FR-046 to FR-050, PLAN-28. Two logs, both content-free.

## History log

The change log of contracts/change-log-entry.md. Fixed fields: `ts`, `kind`, `record_alias`, `actor`, `outcome`, registered `details`, and the chain links. It is the owner-facing record and the transaction tail used for debugging. Notification-tray dismissals are appended as kind `notice_dismissed` with details `notice_id` (an enum, never text) (UI-02, UI-03).

## Diagnostic log

Levelled (`error`, `warn`, `info`, `debug`), size-capped with rotation (oldest entries dropped first), kept on this computer only, never sent anywhere (FR-027). It is stored at the same protection level as the record store: encrypted under a subkey of the store key (PLAN-28). Before the store is unlocked, diagnostics go to the **boot log**: a plaintext file that holds only a fixed error code and a timestamp per line, and for a panic its place in Meep's own code (no paths of the computer, no user names, no free text; the code type is a closed enum), size-capped (oldest lines dropped first). After unlock its entries are moved into the encrypted Diagnostic log and the boot log is cleared. If the store never unlocks, the boot log stays, and it is the only place a start-up failure is recorded (LOG-01 item 3).

### As built (T133)

The file is made with the first entry. A writer gets no error back. It never waits for SQLite's lock on the file, such as when another program holds it, and after a failure the log is not tried again until a pause is over (1 second, doubling to 60). It does wait for another thread of Meep that is using the log, and for the disk. At a start Meep reads the whole log once and moves the boot log into it before the store can be used, so a start waits for both. An entry that cannot be written is counted (`DiagnosticLog::lost`), and `E-LOG-ENTRIES-LOST` (Proposed) stands in the log where entries are missing: before the next entry that can be written, or as the log closes. When not even that can be written, the code goes to standard error.

A log that is damaged, on any page, is found at the next start (every page is read once), or earlier by a step that needs the page. Meep then deletes it and starts a new one, which holds `E-LOG-ENTRIES-LOST` from its first moment. A log that is there but empty, or gone while its write-ahead log is still there, counts as damaged. So does one where something other than a plain file, such as a named pipe or a link, has the name of the log or of a file that SQLite keeps beside it (write-ahead log, shared memory, rollback journal): Meep never opens or follows it, because that could hold up a start for ever, and removes only the name. A folder under one of these names, or on Windows a link to a folder (a junction too), stays, and so does the log beside it, whatever stands under the other names: entries are counted as lost, and the log is tried again after the pause. Meep finishes every new log under another name first, so a stop while it makes one leaves neither, and the next start claims no loss.

A boot log of which some part does not read (a line cut short, other text, an empty file, or anything past 256 KiB) gives the same code: in the Diagnostic log at the unlock or, when a line is added before that, in the boot log itself, from where it moves on. A boot log that cannot be read at all (a folder has its name, or it may not be opened) stays as it is, and the start goes on. Nobody knows then what it holds, so the Diagnostic log gets the same code, once for each opened store: before the next entry or as the store closes. While such a boot log stays, every start adds that one row, and in a full log each takes the place of about one of the oldest.

**A refused start** may write one line to the boot log: the rule is the owner's (2026-12-30) and stands in contracts/ports.md, start-up. How it is read here is in the list below.

**The size limit** (5 MiB, never under 512 KiB) holds for the log and the files SQLite keeps beside it together. SQLite folds the write-ahead log into the log by itself, but cannot while another connection reads, and does not say so. So before an entry goes in, a write-ahead log over 160 KiB is folded in first, without waiting; when that fails, the entry is refused as at any other failure: counted as lost, with the gap marked once the log can be written again. Moving a full boot log in can pass the limit, by less than 512 KiB, until the move is over or, while another connection reads the log, until the first entry after that has ended. Lowering the limit can pass the new one in the same way while another connection reads.

What can go missing with nothing said: the newest entries in a power loss, because an ordinary entry is not flushed; a gap or a count that a kill of Meep or a power loss takes before it is written; a log file deleted whole; entries in the log's write-ahead file from a damaged place on, which SQLite leaves out; the mark of a gap, when only the write-ahead file of a log was left and Meep stops just as the new log took its place; boot lines cut off exactly at the end of a line; and a boot line that one thread writes, a panic's too, in the moment in which another writes the boot log or moves it.

The documents left these points open. The owner answered them on 2026-12-30; how the code does it (the limits, the order of the steps, and what happens to a log that cannot go along) is the code's own reading:

- **A store open for viewing only** keeps a Diagnostic log and takes over its boot log, as any other store does. The log is a file beside the store; no file of the store changes (FR-029).
- **After a restore** the earlier store's log is kept in the safety copy, as `diagnostic.db` beside that store's files, and goes when that copy goes. It stays beside the store until the restore has committed, so a restore that is undone leaves the log where it was. Then, before the restored store opens, Meep moves it, in the restore itself or at the next start that finishes it (`restore::commit::roll_forward`). It moves only a plain file of a log's size (at most 40 MiB; no link, no pipe) that the earlier store's own key opens, that is sound on every page, and that has none of the files beside it that SQLite may keep there (write-ahead log, shared memory, rollback journal). The restored store then begins with no log, and nothing is marked missing. A log that cannot go along never holds the restore up. That is one that is damaged, of an older layout, open in another program, no plain file or not movable; one whose safety folder cannot be made yet, or already holds another file of that name, which is kept; and one whose key cannot be had, because the earlier store's keychain entry is gone or cannot be read. Such a log stays, and the first start of the restored store, whose data key is another one, deletes it and starts a new log that marks the gap. When only the flush of the move, or the removal of the old name, kept failing, the log is in the safety copy too, and the gap is marked all the same. Deleting is all Meep does then: what the disk still holds of that file can be read by whoever has the safety copy's `store.keys` and that store's keychain entry or recovery key. A safety copy without a log is no error: the store had none, the log could not go along, or an earlier version of Meep made the copy.
- **Which refusals get a line** in the boot log. Decided: the refused starts that leave no line today are to leave one too. **Not built yet:** today only those leave one that have a registered code, once Meep holds the store's lock. A start that cannot reach the keychain, asks for the recovery key, or gets a wrong one or none has no code and leaves no line; one exception asks for the key with a code, an interrupted restore that cannot be told finished or not (`E-RESTORE-CANNOT-TELL`), and as that restore is unfinished it leaves no line either. Once the lock is held, a code that gets no line goes to standard error. A start that finds another Meep running, or cannot take the lock, writes nothing anywhere.
- **A panic** gives the time, the code, and where in Meep's own code it happened: the file name and the line, never a path of the computer and never the panic's message (ERR-01 item 1; it adds the place to what LOG-01 item 3 lets a boot-log line hold). As built (`meep_storage::crash_line`), the place is the file's name in the repository and the line, such as `crates/meep-core/src/clock.rs:40`, or `<dep>` when the panic started in a dependency or the standard library, whose files have a path of a computer. One panic leaves at most one line, `<time> E-PANIC <place>`, in the boot log, also while the store is open (ERR-01 item 1 names the boot log): the thread that panicked may hold the Diagnostic log's lock. So such a line stands in plain text until the next start moves it, place included, into the Diagnostic log. It is written only while this Meep holds the store's lock. Without the lock, when the boot log cannot be written, or when the clock is before 1970 or after 9999, the code and the place go to standard error, without a time (**Proposed**: the other last words there are a code alone). Nothing else goes there: the hook takes the place of the default one, which prints the message. In a release build the program ends as soon as the hook returns, so a second thread that panics meanwhile waits up to a second (**Proposed**) for the first one's line. The first thread's end can still take the second one's line, which is then nowhere. That second limits only the wait for the other thread: a disk or a standard error that does not answer can hold a panic up for longer. The program sets the hook before anything else; it does not open a store yet.
- **A number** (settled by the owner, 2026-12-30): an entry may say how many times its event happened (`count`); FR-047 and FR-049 say so.

Two points are still open. The code takes the smallest reading, which is **Proposed** until the owner answers:

- **What counts as unfinished** for a refused start: the store folder lists `store.creating`, `restore.old`, `restore.staging`, or any name that begins with `store.restore.`. When the folder cannot be listed, it cannot be told. A first run that failed and took back all it made is not unfinished, so its line stays.
- **A panic beside unfinished work** (a first run or a restore, as above) is treated as a refused start is: no line in the boot log, and the code and the place go to standard error. That holds also for an open store with a finished restore's record or a stray restore folder beside it, which can stay for good.

## What an entry may contain

| Member | Type |
|---|---|
| `level` | enum |
| `event` | enum of registered diagnostic events |
| `cause` | Content-free `Cause` from the error, including `Cause::None` when absent (ERR-01 item 3) |
| `detail_key` | `DetailKey` from a refused detail, absent for all other errors (ERR-01 item 4) |
| `field` | `FieldRef`, a closed enum of schema paths such as `name.part[i].family`, each feature adding its own variants |
| `record_alias` | alias type |
| `rule` | `RuleId`, a stable ID such as `NAMEVAL-03`, shared by the spec, the Fluent message, the log and the tests |
| `shape` | Grapheme count, byte count, script class and NFC-changed flag, and nothing else about a value (FR-047) |
| `count` | How many times the event happened, a number, absent for a single event (owner, 2026-12-30; see "As built") |
| `place` | `Place`, only for a panic: a file of the repository and a line, or `<dep>` (owner, 2026-12-30; see "As built") |

Both counts refer to the value after NFC normalization. For names, trim and collapse spaces after NFC and before counting (spec 001 FR-004). The flag reports only whether NFC changed the text. The closed set of script classes is `Latin`, `Arabic`, `Cyrillic`, `Han`, `Common`, `Mixed` and `Other`.

Never: credentials, keys, the recovery key, tokens, record content, free text.

## Interface rules (FR-049)

- The only way to write a log entry is the foundation's logging functions; their parameters are the types above. There is no `&str` or `String` parameter for data, so content cannot be passed and an input cannot inject a log line.
- CI check `check-logging.sh` fails on `println!`, `eprintln!`, `dbg!` and direct use of `tracing` or `log` macros outside the logging module.
- The owner-only debug view resolves an alias to its value at display time by reading the record; a deleted record resolves to nothing. Exported debug text contains aliases only.

## Canary tests (FR-050)

Test fixtures seed unique canary strings into names, addresses and credentials; the test run scans the History log, the Diagnostic log, panic output and standard output and error, and fails if any canary appears.
