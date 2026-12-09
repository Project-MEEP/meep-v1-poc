# Known issues: bugs, data-loss risks and technical debt

Everything known to be wrong or owed in MEEP, in one place, so nothing is left behind unrecorded. MEEP is the patient's source of truth, so data-loss and silent-skip risks are listed first.

**Rule:** a bug, a data-loss or silent-skip path, a failing check or a piece of technical debt is added here in the same change that finds it. It is closed here in the same change that fixes it, naming the fixing pull request and the spec or decision it serves. A closed row stays, so the history is kept. Severity: Critical (loss with no warning), High (loss with a warning, no usable copy, or a wrong owner-facing answer), Medium, Low. Each row cites its decision (D-number), spec task or review finding.

Seeded 2026-12-08 from the independent data-loss review (XDL), the WDP-7c data-loss table (DL), the clean-code review of main at d5c71d6 (F), and the decision register. The team keeps it current from here.

## Data loss and silent skips

| ID | What can go wrong | Severity | Status | Where it is handled |
|---|---|---|---|---|
| XDL8 | A first-run marker brought back by a copy, restore or sync makes start-up delete a live store. | Critical | Open, fix in review | #141 |
| XDL1 / DL27 | A record that no fragment owns is left out of a backup, and the backup still looks whole. | Critical | Closed in #143: every listed record must be claimed exactly once by id (`BackupFragment::record_ids`), so a missing record and a duplicate cannot cancel; refused with `E-BACKUP-RECORDS-UNCLAIMED` | #143 (D152, D162) |
| XDL3 / DL6 | A key row lost to damage counts as a deliberate destroy: the record is skipped, and the owner is told "deleted". | Critical | Skip closed in #143: a lost key row is damage, counted and refused, never skipped (D152 B). Still open: the owner is told "deleted"; D167 D1 (confirmed) maps it to "unreadable", build pending | #143; D167 D1 |
| XDL2 / DL26 | `StoreSnapshot::list` returns an empty list when its store can't be reached, so a backup could be empty yet look whole. | High | Closed: unreachable by construction. The store is `None` only inside `Drop::drop`, which has exclusive access, so no caller can reach `list` then. No code change; the port's signature changes with D152 C | Verified by the TPM in the code (WDP-7c DL26) |
| XDL7 | A key-slot rewrap ignores a failed folder flush for the recovery method, so a power loss can bring back the old slot while the owner holds only the new key. | High (latent) | Closed in #143: a failed folder flush after a recovery rewrap is an error | #143 |
| DL28 | Decoding `store.keys` accepts duplicate-method slots, and a rewrap would drop both. | Medium (latent) | Closed in #143: a slot file with two slots of one method does not open | #143 |
| DL35 | A store's log with no entries and no head verifies as sound, so a history erased outside Meep goes unnoticed (a real store always has `store_created`). | High | Closed in #143: an empty or erased log fails verification | #143 |
| DL36 | A record row removed outside Meep (it needs the store's key) or by a Meep bug, while the log still lists it, is not detected: health checks pages and the hash chain only. | Medium | Open, decision needed (a start-up consistency check, one pass over the log) | — |
| DL31 | Restoring the wrong, an older or a damaged backup destroys the current data for good (the design shredded the old store, and T143 said "leaves nothing recoverable"). | Critical (design) | Open, decided: an automatic safety copy, the old store kept encrypted until the owner removes it (D160, D161 S2; M13, M14) | 7c2b |
| DL32 | The archive could be checked on one read and imported from another (a sync service or a swapped drive between the two). | High (design) | Open, build criterion R6: one buffer, one check, one parse | 7c2a, 7c2b |
| XDL12 | "Replace everything" over a store with unreadable rows had no copy. | Medium (design) | Closed by decision: D161 S2 keeps the old store exactly, unreadable rows included | 7c2b |
| N1 | `data/store.json` and `schema/*` are hashed but never parsed or validated before restore reads them. | High (design) | Open, 7c2a build criterion | 7c2a |
| N2 | The test fake's log has no genesis entry, so one saved record sits at seq 0, a state the real store cannot reach. | Low | Fix in review: the fake store starts with the genesis entry | #149 |
| N2-EMPTY | `store_is_empty` reads a missing log head as empty, the unsafe direction: an "empty" store skips the history comparison and the "Replace everything" warning. Unreachable from a real store only because of DL35 (EXE review 2026-12-08). | High (latent) | Fix in review: a missing head reads as not empty | #149 |
| N3 | A manifest naming a fragment `store` is harmless (reported as unknown), but no test pins it. | Low | Open | With N1, in 7c2a |
| XDL11 | Restore never compares the restored store with the backup, so a restore bug could commit changed or missing records. | Critical (design) | Open, designed: build criterion R7 (XDL11), re-export the staged store and compare per record and by count before Staged (`E-RESTORE-MISMATCH`). Unknown members of a known fragment, and of `store.json`, are a named warning, never ignored | 7c2a (N1f), 7c2b |
| XDL6 / XDL14 | Nothing confirms the owner saved the recovery key, at first run or after a restore. | High | Open, decided: the key is typed back once when set (D165); for a restore, before commit, so an unconfirmed key never reaches a committed store | D165; 7c2b2 |
| XDL4 | The caller drops diagnostic codes, so `E-BACKUP-FLUSH-UNCONFIRMED` never reaches the owner after a pulled drive. | High | Open | With DL29 |
| XDL9 | Past the D159 limits, every backup fails with a generic error, so the owner silently stops getting backups. | High (future) | Open, owner decision on warning thresholds | — |
| XDL10 | An unavailable keychain is treated as a missing key, which can lead the owner to conclude both keys are lost. | Medium | Open, decided: its own outcome and text (D167 C2 b), build pending | D167 |
| XDL5 | The backup read-back can come from the OS cache, so a failing drive passes the check. | Medium | Hypothesis | 7d design item |
| XDL13 | On a shared drive, another person's backup can be restored over the owner's own. | Medium | Open, decided: a named "another account" warning plus a second typed "Replace everything", and an account tag in backup file names (D167 C1 b) | D167; 7c2a, 7c2b |
| XDL15 | Another computer's in-progress partial file in a shared folder can be swept, so that backup fails. Nothing is lost. | Low | Open | — |
| DL25 | The live store folder inside a sync service isn't detected. | High | Open, decided: detect and warn | D163 |
| DL29 | Unreadable rows and log entries are counted but never shown to the owner. | Medium | Open, decided: a health banner now, the owner-visible code list with T133 (D167 C3) | D167; T133 |
| DL34 | Full disk or removed drive mid-restore: designed, not yet proven. | High (design) | Open, designed. With streaming, a read error mid-restore rolls back in the call before Staged, with nothing half-staged; a free-space pre-flight refuses a restore that would leave less than the D168 margin | Streaming item (S14); 7c2b2 (`E-RESTORE-NO-SPACE`) |
| AR-01 | Archive entries up to 1 GiB, and 2 GiB in total, are held in memory. An accepted risk, with streaming as the follow-up. | Medium | Accepted (D159, D164). The reviewed streaming design bounds the peak to about 20 MiB plus one parsed fragment and retires the R8 guard; AR-01 is then amended to that residual, with the D168 limits | Streaming item before 7c2b; R8 guard |

## Technical debt

From the clean-code and maintainability review of main at d5c71d6 plus proto/durable (2026-12-08). One independent review; each row names its finding.

| ID | Debt | Severity | Status |
|---|---|---|---|
| F1 | `StoreFailed { cause: None }` covers at least 10 different conditions, all shown as "Your change could not be saved", including on read paths. Typed, content-free causes; read damage gets its own error. | High | Scheduled (D176 step 2): rides along with 7c; closed by the 7c PR that types the causes |
| F33, F34 | The meep-durable `probe` feature wasn't in the release-build guard, and its tests were silently skipped. | — | Closed in #140 |
| F35 | Two owners for no-replace renames, with two FAT behaviours. | Medium | Closed in #140: one `rename_no_replace` in meep-durable, which the writer publishes through; FAT policy D158 (a) |
| F7, F25 | Owner-only file creation and remove-if-present had several owners; a stale comment said Windows cannot flush a folder. | Low | Closed in #140 |
| F10-F12 | Archive entry names, file-system helpers and sha256 hex each have several owners. Extract `layout.rs` before restore reads archives. | Medium | Scheduled (D176 step 1, next): `layout.rs`, moving #139's reader onto it with no behaviour change, before restore's write half; closed by that PR |
| F2-F4, F13 | Log encoding and rusqlite error mapping each have two owners that already disagree. | Medium | Scheduled (D176 step 3), after 7c; closed by its PR |
| F5 | XChaCha20 key wrapping is written twice. | Medium | Open |
| F6, F8 | Store file names and message mapping have several owners. | Medium | Open |
| F14-F18 | Module cycles in meep-storage; `records.rs` (1233 lines, 7 responsibilities) and `startup.rs` (554 lines) need splitting; flag and output arguments. | Medium | Scheduled (D176 step 4), after 7c merges; closed by the split PRs |
| F20 | Under failpoints, storage depends sideways on backup and the test fakes. | Medium | Open |
| F27 | The Records set-up is repeated in 15+ test files. | Medium | Open |
| Low | 22 low findings (F9, F11-F13, F19, F21-F26, F28-F32, F36-F42): stale docs, parameter counts, wall-clock test assertions, a swallowed slot error at first-run cleanup, a double keychain read, a 25-variant error enum, and similar. | Low | Open |
| TOOL-01 | Several worktrees sharing one `CARGO_TARGET_DIR` can serve another worktree's stale build of a workspace crate. Mitigated: the break runner touches every source first; ad hoc runs must too. | Low | Open, mitigated |
| TEST-01 | `crates/meep-core/tests/errors.rs` numbers `Error` variants by hand; #141 and #143 both took 22 with no textual conflict (found by a rehearsal merge). The table must check itself (unique, dense ordinals, naming both clashing variants) or drop the hand numbers. | Medium | Closed by the TEST-01 pull request: `the_ordinal_table_is_unique_and_dense` fails on a shared or skipped ordinal and names both variants |
| BUILD-01 | The backup writer's `build_archive` assembles the archive in memory. Its input is the store's own data, so the peak is bounded by the store's size. | Low | Open, a later streaming-writer item |
| SAFETY-01 | Safety copies (D160) are never deleted automatically, so they accumulate. Guard: the restore pre-flight refuses below the D168 free-space margin. | Medium | Open; removal UI in 7c2c |
| DUR-01 | meep-durable has no durable removal of an empty folder, which restore's leftover-folder action needs (7c2b1 item 5); without it that action would call `std` directly. | Low | Open, fix in review (#146) |
| TOOL-03 | A code change could orphan a fail-side break (its edit no longer applies, or its test no longer catches it) with nothing noticing: durable.breaks D8 and D15 stopped applying after #143 and were found only while building #146. | Medium | Closed in the process tooling: the merge queue now runs every break list a PR could affect against its head, and any break not applied, not caught or not compiling stops the merge; D8 and D15 were repaired |
