# Contract: Logging

LOG-01, FR-046 to FR-050, PLAN-28. Two logs, both content-free.

## History log

The change log of contracts/change-log-entry.md. Fixed fields: `ts`, `kind`, `record_alias`, `actor`, `outcome`, registered `details`, and the chain links. It is the owner-facing record and the transaction tail used for debugging. Notification-tray dismissals are appended as kind `notice_dismissed` with details `notice_id` (an enum, never text) (UI-02, UI-03).

## Diagnostic log

Levelled (`error`, `warn`, `info`, `debug`), size-capped with rotation (oldest entries dropped first), kept on this computer only, never sent anywhere (FR-027). It is stored at the same protection level as the record store: encrypted under a subkey of the store key (PLAN-28). Before the store is unlocked, diagnostics go to the **boot log**: a plaintext file that holds only a fixed error code and a timestamp per line (no paths, no user names, no free text; the code type is a closed enum), size-capped (oldest lines dropped first). After unlock its entries are moved into the encrypted Diagnostic log and the boot log is cleared. If the store never unlocks, the boot log stays, and it is the only place a start-up failure is recorded (LOG-01 item 3).

### As built (T133)

The file is made with the first entry. A writer gets no error back and waits for nothing. An entry that cannot be written is counted (`DiagnosticLog::lost`), and the next one that can be written is preceded by `E-LOG-ENTRIES-LOST` (Proposed).

The documents leave these points open. The code takes the reading that keeps the least; each is **Proposed** until the owner answers:

- **A store open for viewing only:** no Diagnostic log is made or written beside it, its entries count as lost, and its boot log waits.
- **After a restore:** the restored store has a new data key, so the earlier log cannot be read any more. It is replaced, not kept, and the gap is marked.
- **A refused start:** nothing writes the boot log yet. Item 3 of LOG-01 asks for a line, and a refused start is tested to change no file in the folder. Until the owner says which gives way, no file changes.
- **A panic:** LOG-01 item 3 allows a code and a time only, ERR-01 item 1 adds the source location. The panic hook is not connected to the boot log until that is settled.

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

Both counts refer to the value after NFC normalization. For names, trim and collapse spaces after NFC and before counting (spec 001 FR-004). The flag reports only whether NFC changed the text. The closed set of script classes is `Latin`, `Arabic`, `Cyrillic`, `Han`, `Common`, `Mixed` and `Other`.

Never: credentials, keys, the recovery key, tokens, record content, free text.

## Interface rules (FR-049)

- The only way to write a log entry is the foundation's logging functions; their parameters are the types above. There is no `&str` or `String` parameter for data, so content cannot be passed and an input cannot inject a log line.
- CI check `check-logging.sh` fails on `println!`, `eprintln!`, `dbg!` and direct use of `tracing` or `log` macros outside the logging module.
- The owner-only debug view resolves an alias to its value at display time by reading the record; a deleted record resolves to nothing. Exported debug text contains aliases only.

## Canary tests (FR-050)

Test fixtures seed unique canary strings into names, addresses and credentials; the test run scans the History log, the Diagnostic log, panic output and standard output and error, and fails if any canary appears.
