# 7c2b2 build addendum (TPM, 2026-12-09)

**Status: issued for 7c2b2.**

Plan item 7c2b2 (APPROVED_PLAN 5157cf4): "Prepare P1-P6, R7 (XDL11), D165 type-back, D168 margin". Design: the issued 7c2b directive (`docs/directives/Meep-Directive-ORC_2026-12-09_0632-CT.md` on meep-v1-poc main), sections 0, 3, 5 (7c2b2 rows), 6, 7, 9, 10, 11, 12, the EXE review (Q1, Q4, Q6, Q8) and the 7c2b1 rulings; plus the R7 (XDL11) item, `design/drafts/Meep-Directive-ORC_7c2b-R7_DRAFT.md`, with its Q answers and EXE review. This addendum records only what changed since those were written. It changes no design decision.

## Base
`origin/main` at `fb4cf9e` (7c2b1 merged, #157).

## Stop-if facts, restated for this base
| Fact | State at fb4cf9e |
|---|---|
| F1 meep-durable `sync_dir`, `remove_durably`, `rename_no_replace`, `rename_no_replace_with` | Present |
| F2 `RestoreSink`, `RestoredRecord`, `FakeRestoreSink`, `record_ids`; `FakeStore` log starts `store_created` | Present |
| F3 the streaming check | **Renamed.** No `check_archive_from`. The stream is `source::ArchiveSource` (pub) with `Watched`, and `verify::FragmentVisitor` (pub(crate)) driven by `verify::check_archive` / `check_archive_within` (pub(crate)); `restore_check::restore_preview` and `Preview::file_sha256`. `StreamingImport` implements the new `RestoreImport` port over these, inside meep-backup. `STREAMING` and `r8_guard.rs` are gone (`the_r8_guard_is_retired`) |
| F4 `Store::open_read_only` leaves `store.db` byte-identical | 7c2b3's concern (safety-copy verify); not needed here |
| F5 no `restore/` module | **Superseded by 7c2b1**: `meep-storage/src/restore/` holds fs, record, observe, route, at_start, leftover. Prepare goes in `restore/prepare.rs` (or `mod.rs` as the directive says), using 7c2b1's `RestoreFs`, record generations and `route()` |
| R7 F3: no `restore_compare`, no `RestoreMismatch` | Holds |
| `sample_validate_warns_on_unknown_members` (SAMPLE-07, V14) | Not on main: built here |

## Owner texts: all Confirmed, none Proposed
Every text 7c2b2 shows is Confirmed: D167 (batch at d8a1f7e: `E-RESTORE-PATH-TOO-LONG`, `E-RESTORE-NO-COMPUTER-ID`, `E-RESTORE-NO-HARD-LINKS`, `restore-key-not-used`, `restore-new-recovery-key` as A2) and D170 (batch 2 at 70a8ea5: `E-RESTORE-LEFTOVERS`, `E-RESTORE-BACKUP-CHANGED`, `restore-store-busy`, `recovery-key-confirm`, `recovery-key-mismatch-group`, `E-RESTORE-NO-SPACE`, `restore-mismatch` / `E-RESTORE-MISMATCH`, and `E-RESTORE-KEY-NOT-CONFIRMED` as Q6 says). Use each word for word from the batch file, pin each with the exact-text test, and mark each Confirmed (D167 or D170) in owner-messages.md and diagnostic-codes.md. Where the directive or the R7 draft says "Proposed", read "Confirmed". A text not in either batch is a stop: report it, do not invent one.

## Numbering after 7c2b1
- `Error` variants: ordinals continue at **34** (`BackupUnreadable` 24, 7c2b1's nine 25 to 33). Append; never renumber.
- Message IDs: the catalog holds 55; each new ID raises the count test with a comment naming its decision.

## D168 margin
One named constant: free space must be at least the staged store's estimate plus `max(512 MiB, 10% of the volume's free space before the restore)` (D168, Confirmed). Checked at P1 (estimate: the archive's known-data size) and again at P6 (actual staged size). Breaks D1 and D2 (EXE review Q8). The free-space probe is a port with a test double.

## Carried from the 7c2b1 rulings
- Ruling 6: P2 reads the computer id back; none refuses `E-RESTORE-NO-COMPUTER-ID` before anything is written.
- Ruling 17: the persistence model gains keychain loss and reordering and injected failures (disk full, failed flush) for the prepare half; crash points up to Staged.
- Known issues to update in the PR: STANDIN-01 (narrow it: prepare's rollback is built; roll-forward and the key path stay stand-ins until 7c2b3), STRAY-01 (P1 now refuses with `E-RESTORE-LEFTOVERS`), SRC-02 (`E-RESTORE-BACKUP-CHANGED` built: closed), DL34 (the staging rollback built), plus anything the build finds.

## Reachability
Prepare is reachable only from tests until 7c2b3 adds commit; no shell button. State it in the PR body (directive section 0).

## Breaks
Pending list `breaks/pending/<pr>-7c2b2.breaks` in CaaS, from the prototype's final expressions: P1 to P9, S13, S14, K1 to K4, D1, D2, the R7 item's R7-V1 to R7-V14 and R7-P1 to R7-P3. A double quote in an expression is `\x22` (TOOL-02). Every live list must still pass at the head.
