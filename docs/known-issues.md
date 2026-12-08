# Known issues: bugs, data-loss risks and technical debt

Everything known to be wrong or owed in MEEP, in one place, so nothing is left behind unrecorded. MEEP is the patient's source of truth, so data-loss and silent-skip risks are listed first.

**Rule:** a bug, a data-loss or silent-skip path, a failing check or a piece of technical debt is added here in the same change that finds it. It is closed here in the same change that fixes it, naming the fixing pull request and the spec or decision it serves. A closed row stays, so the history is kept. Severity: Critical (loss with no warning), High (loss with a warning, no usable copy, or a wrong owner-facing answer), Medium, Low. Each row cites its decision (D-number), spec task or review finding.

Seeded 2026-12-08 from the independent data-loss review (XDL), the WDP-7c data-loss table (DL), the clean-code review of main at d5c71d6 (F), and the decision register. The team keeps it current from here.

## Data loss and silent skips

| ID | What can go wrong | Severity | Status | Where it is handled |
|---|---|---|---|---|
| XDL8 | A first-run marker brought back by a copy, restore or sync makes start-up delete a live store. | Critical | Open, fix in review | #141 |
| XDL1 / DL27 | A record that no fragment owns is left out of a backup, and the backup still looks whole. | Critical | Open, fix in progress | No-silent-skip PR |
| XDL3 / DL6 | A key row lost to damage counts as a deliberate destroy: the record is skipped, and the owner is told "deleted". | Critical | Open, fix in progress | D152 B; no-silent-skip PR; owner text in the D153 batch |
| XDL2 / DL26 | `StoreSnapshot::list` returns an empty list when its store can't be reached, so a backup could be empty yet look whole. | High | Closed: unreachable by construction. The store is `None` only inside `Drop::drop`, which has exclusive access, so no caller can reach `list` then. No code change; the port's signature changes with D152 C | Verified by the TPM in the code (WDP-7c DL26) |
| XDL7 | A key-slot rewrap ignores a failed folder flush for the recovery method, so a power loss can bring back the old slot while the owner holds only the new key. | High (latent) | Open, fix in progress | No-silent-skip PR |
| DL28 | Decoding `store.keys` accepts duplicate-method slots, and a rewrap would drop both. | Medium (latent) | Open, fix in progress | No-silent-skip PR |
| DL35 | A store's log with no entries and no head verifies as sound, so a history erased outside Meep goes unnoticed (a real store always has `store_created`). | High | Open, fix in progress | No-silent-skip PR |
| DL36 | A record row removed outside Meep (it needs the store's key) or by a Meep bug, while the log still lists it, is not detected: health checks pages and the hash chain only. | Medium | Open, decision needed (a start-up consistency check, one pass over the log) | — |
| DL31 | Restoring the wrong, an older or a damaged backup destroys the current data for good (the design shredded the old store, and T143 said "leaves nothing recoverable"). | Critical (design) | Open, decided: an automatic safety copy, the old store kept encrypted until the owner removes it (D160, D161 S2; M13, M14) | 7c2b |
| DL32 | The archive could be checked on one read and imported from another (a sync service or a swapped drive between the two). | High (design) | Open, build criterion R6: one buffer, one check, one parse | 7c2a, 7c2b |
| XDL12 | "Replace everything" over a store with unreadable rows had no copy. | Medium (design) | Closed by decision: D161 S2 keeps the old store exactly, unreadable rows included | 7c2b |
| N1 | `data/store.json` and `schema/*` are hashed but never parsed or validated before restore reads them. | High (design) | Open, 7c2a build criterion | 7c2a |
| N2 | The test fake's log has no genesis entry, so one saved record sits at seq 0, a state the real store cannot reach. | Low | Open | A small item before 7c2b |
| N3 | A manifest naming a fragment `store` is harmless (reported as unknown), but no test pins it. | Low | Open | With N1, in 7c2a |
| XDL11 | Restore never compares the restored store with the backup, so a restore bug could commit changed or missing records. | Critical (design) | Open, build criterion R7 | 7c2b |
| XDL6 / XDL14 | Nothing confirms the owner saved the recovery key, at first run or after a restore. | High | Open, decided | D165 |
| XDL4 | The caller drops diagnostic codes, so `E-BACKUP-FLUSH-UNCONFIRMED` never reaches the owner after a pulled drive. | High | Open | With DL29 |
| XDL9 | Past the D159 limits, every backup fails with a generic error, so the owner silently stops getting backups. | High (future) | Open, owner decision on warning thresholds | — |
| XDL10 | An unavailable keychain is treated as a missing key, which can lead the owner to conclude both keys are lost. | Medium | Open, needs owner text | — |
| XDL5 | The backup read-back can come from the OS cache, so a failing drive passes the check. | Medium | Hypothesis | 7d design item |
| XDL13 | On a shared drive, another person's backup can be restored over the owner's own. | Medium | Hypothesis, owner decision pending | — |
| XDL15 | Another computer's in-progress partial file in a shared folder can be swept, so that backup fails. Nothing is lost. | Low | Open | — |
| DL25 | The live store folder inside a sync service isn't detected. | High | Open, decided: detect and warn | D163 |
| DL29 | Unreadable rows and log entries are counted but never shown to the owner. | Medium | Open, needs owner text | T133 |
| DL34 | Full disk or removed drive mid-restore: designed, not yet proven. | High (design) | Open | 7c2b breaks |
| AR-01 | Archive entries up to 1 GiB, and 2 GiB in total, are held in memory. An accepted risk, with streaming as the follow-up. | Medium | Accepted (D159, D164); expires when streaming lands | Streaming item before 7c2b; R8 guard |

## Technical debt

From the clean-code and maintainability review of main at d5c71d6 plus proto/durable (2026-12-08). One independent review; each row names its finding.

| ID | Debt | Severity | Status |
|---|---|---|---|
| F1 | `StoreFailed { cause: None }` covers at least 10 different conditions, all shown as "Your change could not be saved", including on read paths. Typed, content-free causes; read damage gets its own error. | High | Open, alongside 7c |
| F33, F34 | The meep-durable `probe` feature wasn't in the release-build guard, and its tests were silently skipped. | — | Closed in #140 |
| F35 | Two owners for no-replace renames, with two FAT behaviours. | Medium | Closed in #140: one `rename_no_replace` in meep-durable, which the writer publishes through; FAT policy D158 (a) |
| F7, F25 | Owner-only file creation and remove-if-present had several owners; a stale comment said Windows cannot flush a folder. | Low | Closed in #140 |
| F10-F12 | Archive entry names, file-system helpers and sha256 hex each have several owners. Extract `layout.rs` before restore reads archives. | Medium | Open, before 7c reads archives |
| F2-F4, F13 | Log encoding and rusqlite error mapping each have two owners that already disagree. | Medium | Open |
| F5 | XChaCha20 key wrapping is written twice. | Medium | Open |
| F6, F8 | Store file names and message mapping have several owners. | Medium | Open |
| F14-F18 | Module cycles in meep-storage; `records.rs` (1233 lines, 7 responsibilities) and `startup.rs` (554 lines) need splitting; flag and output arguments. | Medium | Open, after 7c merges |
| F20 | Under failpoints, storage depends sideways on backup and the test fakes. | Medium | Open |
| F27 | The Records set-up is repeated in 15+ test files. | Medium | Open |
| Low | 22 low findings (F9, F11-F13, F19, F21-F26, F28-F32, F36-F42): stale docs, parameter counts, wall-clock test assertions, a swallowed slot error at first-run cleanup, a double keychain read, a 25-variant error enum, and similar. | Low | Open |
