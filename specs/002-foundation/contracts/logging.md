# Contract: Logging

LOG-01, FR-046 to FR-050, PLAN-28. Two logs, both content-free.

## History log

The change log of contracts/change-log-entry.md. Fixed fields: `ts`, `kind`, `record_alias`, `actor`, `outcome`, registered `details`, and the chain links. It is the owner-facing record and the transaction tail used for debugging. Notification-tray dismissals are appended as kind `notice_dismissed` with details `notice_id` (an enum, never text) (UI-02, UI-03).

## Diagnostic log

Levelled (`error`, `warn`, `info`, `debug`), size-capped with rotation (oldest entries dropped first), kept on this computer only, never sent anywhere (FR-027). It is stored at the same protection level as the record store: encrypted under a subkey of the store key (PLAN-28). Before the store is unlocked, diagnostics go to the **boot log**: a plaintext file that holds only a fixed error code and a timestamp per line (no paths, no user names, no free text; the code type is a closed enum), size-capped (oldest lines dropped first). After unlock its entries are moved into the encrypted Diagnostic log and the boot log is cleared. If the store never unlocks, the boot log stays, and it is the only place a start-up failure is recorded (LOG-01 item 3).

### As built (T133)

The file is made with the first entry. A writer gets no error back. It never waits for SQLite's lock on the file, such as when another program holds it, and after a failure the log is not tried again until a pause is over (1 second, doubling to 60). It does wait for another thread of Meep that is using the log, and for the disk. At a start Meep reads the whole log once and moves the boot log into it before the store can be used, so a start waits for both. An entry that cannot be written is counted (`DiagnosticLog::lost`), and `E-LOG-ENTRIES-LOST` (Proposed) stands in the log where entries are missing: before the next entry that can be written, or as the log closes. When not even that can be written, the code goes to standard error.

A log that is damaged, on any page, is found at the next start (every page is read once), or earlier by a step that needs the page. Meep then deletes it and starts a new one, which holds `E-LOG-ENTRIES-LOST` from its first moment. A log that is there but empty, or gone while its write-ahead log is still there, counts as damaged. Meep finishes every new log under another name first, so a stop while it makes one leaves neither, and the next start claims no loss.

A boot log of which some part does not read (a line cut short, other text, an empty file, or anything past 256 KiB) gives the same code: in the Diagnostic log at the unlock or, when a line is added before that, in the boot log itself, from where it moves on.

**A refused start** may write one line to the boot log: the rule is the owner's (2026-12-30) and stands in contracts/ports.md, start-up. How it is read here is in the list below.

What can go missing with nothing said: the newest entries in a power loss, because an ordinary entry is not flushed; a gap or a count that a kill of Meep or a power loss takes before it is written; a log file deleted whole; entries in the log's write-ahead file from a damaged place on, which SQLite leaves out; the mark of a gap, when only the write-ahead file of a log was left and Meep stops just as the new log took its place; and boot lines cut off exactly at the end of a line.

The documents leave these points open. The code takes the smallest reading; each is **Proposed** until the owner answers:

- **A store open for viewing only** keeps a Diagnostic log and takes over its boot log, as any other store does. The log is a file beside the store; no file of the store changes (FR-029).
- **After a restore:** Meep deletes the earlier store's log at the first start of the restored store, whose data key is another one, and the new log marks the gap. The earlier log does not go into the safety copy. Deleting is all Meep does: the earlier log's key can still be derived from the earlier store's data key, which the safety copy's `store.keys` gives to whoever has that store's keychain entry or its recovery key. So a copy of the log made outside Meep, or what the disk still holds of the deleted file, can be read with them.
- **Which refusals get a line:** those that have a registered code, once Meep holds the store's lock. A start that finds another Meep running, cannot reach the keychain, asks for the recovery key, or gets a wrong one or none has no code and leaves no line. A code that gets no line goes to standard error.
- **What counts as unfinished** for a refused start: the store folder lists `store.creating`, `restore.old`, `restore.staging`, or any name that begins with `store.restore.`. When the folder cannot be listed, it cannot be told. A first run that failed and took back all it made is not unfinished, so its line stays.
- **A panic** is to give the code and the time only (LOG-01 item 3), without the source location of ERR-01 item 1. The panic hook is not connected to the boot log yet.
- **A number:** an entry can say how many times its event happened (`count`). LOG-01's clarification of 2026-11-22 allows numbers; FR-047 and FR-049 do not name this one. Proposed wording, for the owner to confirm:
  - FR-047, a sentence after the list of value facts: "An entry may also say how many times its event happened."
  - FR-049: "The logging interface MUST accept only field references, record aliases, rule IDs, value-fact types, counts of events and enumerations as data, never free text, ..." (the rest unchanged).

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
| `count` | How many times the event happened, a number, absent for a single event (**Proposed**, see "As built") |

Both counts refer to the value after NFC normalization. For names, trim and collapse spaces after NFC and before counting (spec 001 FR-004). The flag reports only whether NFC changed the text. The closed set of script classes is `Latin`, `Arabic`, `Cyrillic`, `Han`, `Common`, `Mixed` and `Other`.

Never: credentials, keys, the recovery key, tokens, record content, free text.

## Interface rules (FR-049)

- The only way to write a log entry is the foundation's logging functions; their parameters are the types above. There is no `&str` or `String` parameter for data, so content cannot be passed and an input cannot inject a log line.
- CI check `check-logging.sh` fails on `println!`, `eprintln!`, `dbg!` and direct use of `tracing` or `log` macros outside the logging module.
- The owner-only debug view resolves an alias to its value at display time by reading the record; a deleted record resolves to nothing. Exported debug text contains aliases only.

## Canary tests (FR-050)

Test fixtures seed unique canary strings into names, addresses and credentials; the test run scans the History log, the Diagnostic log, panic output and standard output and error, and fails if any canary appears.
