# Meep-Directive-ORC_7c2b, item 1: R7, the staged store re-exported and compared (DRAFT, not issued)

**Status: issued for 7c2b2.** This is the first item of the 7c2b directive. The rest of 7c2b (prepare, commit, recovery, identity, T095, the safety copy) is not yet drafted. This item is written so that the rest can be drafted around it. Section D names the parts that depend on 7c2b's prepare skeleton, and section I names the minimal interface R7 needs from prepare. The byte-exact patches, test counts and final break expressions are fixed on the prototype, as in earlier waves.

| Field | Value |
|---|---|
| Targets | The 7c2b branch (named with the rest of 7c2b), from `origin/main` after 7c2a, N2 and the streaming item. Build criterion R7 (WDP-7c, XDL11 row; carried here from 7c2a's Q3 answer by Executive Coordination's design review): **at P5, before Staged, re-export the staged store and compare it record by record (id, times, provenance, content hash) and by count with the backup; refuse on any difference.** Also FR-018 and SC-004 ("re-exporting gives an equal backup"), which WDP-7c's first design checked "in tests, not on every restore" (WDP-7c line 69). R7 moves that check onto every restore. DL20 (fidelity) |
| Expected base | `origin/main` with 7c2a merged: `RestoreSink`, `RestoredRecord`, `FakeRestoreSink`, `BackupFragment::apply(data, &dyn RestoreSink)`, `BackupFragment::record_ids` (#143). With N2 merged, so `FakeStore` has its genesis entry |
| Owner gate | D154 a (Confirmed). The new error's text joins the D167 batch as **Proposed**; the interim is that Proposed text, as for STORE-01 to STORE-06 |
| Not in this item | `restore_prepare` itself, the plan and its phases, commit, recovery, the T095 table except the one row in S2.6, the safety copy (D160, D161 S2), and N11's pinning. XDL11's second half, "unknown members of a known fragment become a named problem", is not R7: see Q3 |
| Standard | STD-02 |

**Stop-if facts:**
- F1. `crates/meep-core/src/fragment.rs` declares `RestoreSink`, `RestoredRecord` and `fn record_ids`. `apply` takes `sink: &dyn RestoreSink`.
- F2. `crates/meep-core/src/testing.rs` has `FakeRestoreSink`. `FakeStore`'s log starts with `store_created` (N2).
- F3. No `restore_compare` module exists in `crates/meep-backup/src`, and `Error` has no `RestoreMismatch`.
- F4. For the D-parts only: `restore_prepare` exists, with a P5 step that applies every known fragment into the storage `RestoreSink` in one transaction and then verifies the staged store.

## Standing rules
- Tests first. The S1 commit holds only the tests and this file. Every S1 test fails, or fails to compile, against the base, for the reason named.
- No trailers, no attribution, and no local paths or account names in commits or PR text (COMMIT-ID, D2-A).
- Every fail-side break below is run by `breaks.sh` from `breaks/7c2b.breaks`, not claimed (L10).
- No silent skip (D152, L12). A record the staged store holds and the backup does not, or the reverse, counts as a difference. It is never ignored.
- Every bug, finding or debt found while building goes into `docs/known-issues.md` in this PR.

## The design in one paragraph
Three views of the same records are compared, each keyed by record id. Each record is reduced to a **print**: its address, provenance, `created_at`, `updated_at` and the SHA-256 of its content.
- **A (expected)** is what the backup's own data handed to the restore. At P5, the storage sink is wrapped in a `PrintingSink`. Every record a fragment's `apply` passes through is printed as it goes, so A costs no second parse of the backup (R6).
- **C (stored)** is what the staged store actually holds: `list(None)` and `read`, through a snapshot of the staged store.
- **B (re-exported)** is that staged store re-exported by every known fragment, then applied into a collecting `PrintingSink`: FR-018's "re-exporting gives an equal backup", per record.

The restore continues only if A, B and C hold exactly the same ids with equal prints, every staged record carries the backup's account id, and the staged snapshot left nothing out. Otherwise it is refused with `Error::RestoreMismatch { count }`, where `count` is the number of differing ids. P5's in-call rollback then removes everything the restore made, so the live store and its keychain entry are untouched (I20, M10).

Why three views rather than one:
- A against C catches a sink or storage write bug, for example a time stored at a different precision, a provenance overwritten, or a record dropped or added.
- A against B catches an export or apply asymmetry, for example a fragment that exports a record it cannot read back, or that drops one.
- C alone catches a record in the staged store that no fragment exports.

## S1. Tests first

Synthetic values only. Each test names its break; the break list is in section B.

### S1.1 `crates/meep-backup/tests/restore_compare.rs` (new; pure, needs no prepare)
The fixture: a `FakeStore` with three sample notes and one task, backed up through `build_archive` and read back. Its fragments' data is applied through `PrintingSink::wrapping(&staged)` into a second, empty `FakeStore` (`staged`), which is the staged store in these tests (see Q1, the fake as a sink). `compare_staged(&staged.snapshot(), &fragments, &prints, account)` is then called.

To make a difference, a test wraps `staged` in a **tampering sink**, placed *inside* the `PrintingSink`. A is then printed from the untampered record, which mirrors a real sink bug: `PrintingSink::wrapping(&Tamper::<kind>(&staged))`.

| Test | Proves | Break |
|---|---|---|
| `an_exact_restore_compares_equal` | R7: A, B and C agree. `compare_staged` is `Ok`, and A, B and C each hold 4 prints | (control) |
| `a_changed_updated_time_refuses` | R7, DL20: the tamper sink moves one record's `updated_at` by 1 second. `Err(RestoreMismatch { count: 1 })` | V1 |
| `a_changed_created_time_refuses` | the same with `created_at` | V2 |
| `a_changed_provenance_refuses` | the tamper sink writes `Provenance::Restored` for an `Entered` record. `count: 1` (D154 a: provenance is kept as exported) | V3 |
| `a_changed_content_refuses` | the tamper sink appends one byte to one record's content. `count: 1` | V4 |
| `a_changed_address_refuses` | the tamper sink moves one note to another registered note address. `count: 1` | V5 |
| `a_record_the_sink_dropped_refuses` | the tamper sink returns `Ok` without storing one record. `count: 1`, missing from B and C | V6 |
| `a_record_only_the_staged_store_holds_refuses` | after apply, `staged` gains one record at `Alpha.Meep.Sample.Other.Item`, which no fragment exports, so only C sees it. `count: 1` | V7 |
| `an_export_that_drops_a_record_refuses` | a wrapper fragment whose `export` omits its first record, while `apply` and `record_ids` agree with what it exported. A and C hold the record and B does not. `count: 1` | V8 |
| `a_staged_record_of_another_account_refuses` | the staged snapshot reports one envelope with another `account_id`. `count: 1` | V9 |
| `a_staged_store_that_left_a_record_out_refuses` | the staged snapshot has `set_left_out(1)`. `count: 1` (D152: a left-out record is damage) | V10 |
| `the_printing_sink_refuses_an_id_twice` | a second `restore` of one id is `Err(BackupDamaged)`; A keeps one print; the inner sink saw one record | V11 |
| `the_printing_sink_prints_only_what_the_inner_sink_accepted` | an inner sink that refuses a record (`Err(StoreFailed)`): the error is returned and A has no print for it | V12 |
| `two_differences_in_one_record_count_once` | the tamper sink changes both times of one record. `count: 1`: count is per id, not per field | V13 |

### S1.2 Prepare-dependent tests (**D: written with 7c2b's prepare skeleton**)
| Test | Proves | Break |
|---|---|---|
| `a_mismatch_at_p5_refuses_and_changes_nothing` | R7 with I20 and M10: with the test-only tamper seam (Q2) on, `restore_prepare` returns `Err(RestoreMismatch { .. })`. `dir`'s listing and hashes equal those before the call, the keychain fake's call log shows the new entry set then deleted and the live one untouched, and no plan, `restore.staging/` or `.tmp` remains | P1 |
| `the_comparison_runs_before_staged_is_recorded` | R7 "before Staged": with the tamper seam on, the plan's phase history never contains `Staged` (read through the plan-write failpoint log) | P2 |
| T095 row `restore.staged.compared` (S2.6) | a kill just after the comparison, before Staged, rolls back on the next start (phase Prepared). The old store opens, and the I-invariants of the "old store" set hold | P3 |

### S1.3 Counts
- `crates/meep-core/tests/errors.rs`: one more `Error` variant (`RestoreMismatch`). Its ordinal is the base's count, and it gets a sample in `every_error()`. If TEST-01's self-checking table has landed, no hand number is needed (known-issues TEST-01).
- `crates/meep-core/tests/messages.rs`: `MessageId::ALL.len()` is the base's count + 1.

## S2. Implementation

### S2.1 `crates/meep-core/src/errors.rs`
```rust
    /// A restore's staged store, read back and re-exported, did not equal the backup it came from
    /// (WDP-7c R7; FR-018, SC-004, DL20). `count` is how many record ids differ. The restore is
    /// refused before anything is swapped, so the live store is unchanged.
    RestoreMismatch { count: u64 },
```
- code `E-RESTORE-MISMATCH`; message `MessageId::RestoreMismatch`, with no arguments (the count goes to the diagnostic log only, `Detail::RecordCount`, content-free).
- `diagnostic-codes.md` gets its row.

### S2.2 `crates/meep-core/src/messages.rs`, `crates/meep-web/locales/en/foundation.ftl`
- `restore-mismatch` (**Proposed**; joins D167 as a new B-item): "Meep checked your restored data against the backup before using it, and they did not match, so nothing was restored. Your current data is unchanged. Please report this: it is a fault in Meep."

### S2.3 `crates/meep-backup/src/restore_compare.rs` (new; `pub mod restore_compare;` in `lib.rs`)
```rust
//! Build criterion R7 (WDP-7c, XDL11; FR-018, SC-004, DL20): before a restore reaches Staged, its staged
//! store is read back and re-exported, and both are compared with what the backup handed the restore,
//! record by record and by count. Any difference refuses the restore.

use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, RestoreSink, RestoredRecord, Snapshot};
use meep_core::ids::{AccountId, RecordId};
use meep_core::ports::Record;
use meep_core::envelope::Provenance;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::BTreeMap;
use time::OffsetDateTime;

/// One record reduced to what a restore must keep (D154 a): its address, provenance, both times and a
/// hash of its content. Two prints are equal exactly when the records are equal for SC-004.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPrint {
    address: String,
    provenance: Provenance,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
    content: [u8; 32],
}

/// The prints of a set of records, by id.
pub type Prints = BTreeMap<RecordId, RecordPrint>;

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn print_restored(r: &RestoredRecord) -> RecordPrint {
    RecordPrint {
        address: r.address.as_str().to_string(),
        provenance: r.provenance,
        created_at: r.created_at,
        updated_at: r.updated_at,
        content: sha256(&r.content),
    }
}

fn print_stored(r: &Record) -> RecordPrint {
    RecordPrint {
        address: r.envelope.address.as_str().to_string(),
        provenance: r.envelope.provenance,
        created_at: r.envelope.created_at,
        updated_at: r.envelope.updated_at,
        content: sha256(&r.content),
    }
}

/// A sink that prints every record it passes on (view A), or only collects prints (view B). A record
/// is printed only after the inner sink accepted it, and an id given twice is `BackupDamaged`.
pub struct PrintingSink<'a> {
    inner: Option<&'a dyn RestoreSink>,
    prints: RefCell<Prints>,
}

impl<'a> PrintingSink<'a> {
    /// Prints each record, then hands it to `inner` (prepare's P5, view A).
    pub fn wrapping(inner: &'a dyn RestoreSink) -> PrintingSink<'a> { /* inner: Some */ }
    /// Prints only (view B).
    pub fn collecting() -> PrintingSink<'static> { /* inner: None */ }
    pub fn into_prints(self) -> Prints { self.prints.into_inner() }
}

impl RestoreSink for PrintingSink<'_> {
    fn restore(&self, record: RestoredRecord) -> Result<(), Error> {
        if self.prints.borrow().contains_key(&record.id) {
            return Err(Error::BackupDamaged);
        }
        let (id, print) = (record.id, print_restored(&record));
        if let Some(inner) = self.inner {
            inner.restore(record)?;
        }
        self.prints.borrow_mut().insert(id, print);
        Ok(())
    }
}

/// R7: compare the staged store (`staged`, a snapshot of it after P5's transaction and verify) with
/// `expected` (view A, from the `PrintingSink` that wrapped P5's sink). `account` is the backup's.
/// `Ok` only when the stored records (C) and the re-exported ones (B) are exactly `expected`, every
/// stored record is `account`'s, and nothing was left out. Otherwise `RestoreMismatch` with the number
/// of record ids that differ. A read or export error is returned as it is: the restore is refused either way.
pub fn compare_staged(
    staged: &dyn Snapshot,
    fragments: &[&dyn BackupFragment],
    expected: &Prints,
    account: AccountId,
) -> Result<(), Error> {
    let mut differ = staged.left_out();
    let mut stored = Prints::new();
    for envelope in staged.list(None) {
        if envelope.account_id != account {
            differ += 1;
        }
        let record = staged.read(envelope.id)?;
        stored.insert(envelope.id, print_stored(&record));
    }
    differ += differing(expected, &stored);
    let reexported = PrintingSink::collecting();
    for fragment in fragments {
        let data = fragment.export(staged)?;
        fragment.apply(&data, &reexported)?;
    }
    differ += differing(expected, &reexported.into_prints());
    if differ != 0 {
        return Err(Error::RestoreMismatch { count: differ });
    }
    Ok(())
}

/// How many ids are in one map and not the other, or in both with unequal prints.
fn differing(a: &Prints, b: &Prints) -> u64 {
    let missing = a.keys().filter(|id| !b.contains_key(id)).count();
    let extra = b.keys().filter(|id| !a.contains_key(id)).count();
    let changed = a.iter().filter(|(id, p)| b.get(id).is_some_and(|q| q != *p)).count();
    (missing + extra + changed) as u64
}
```
Notes:
- `differ` sums the A/C and A/B differences, so an id that differs in both views counts twice. **Q4** decides whether `count` should be the number of distinct differing ids, in which case it becomes the size of the union of the per-view sets. The test values in S1.1 assume distinct ids (Q4 default). Fix the code to that on the prototype.
- The arithmetic uses `checked_add` to `BackupBuildRefused` on overflow, as in `fragment.rs` (shown unchecked here for clarity).
- `RecordPrint` holds no content, only its hash, so view B never holds two copies of the data. Each fragment's re-export `Value` is dropped after its `apply` (memory: Q5).
- Nothing logs record content, ids or addresses (SEC-05, `check-logging.sh`).

### S2.4 `crates/meep-core/src/testing.rs` (**Q1**)
- `FakeStore` implements `RestoreSink`. It inserts the record with its given id, times and provenance, and appends no log entry (D154 a), refusing an existing id with `BackupDamaged`. This is the fake of 7c2b's storage sink, and S1.1 needs it. If Q1 decides otherwise, S1.1 uses a fake snapshot built from a `FakeRestoreSink`'s records instead.

### S2.5 Prepare's P5 (**D: written into 7c2b's prepare skeleton**)
P5 becomes:
1. `let printing = PrintingSink::wrapping(&staging_sink);`
2. For each known fragment, `fragment.apply(&checked.data_of(fragment), &printing)?`, all in the `restore_records` transaction (D154 a), then the `restored_from_backup` entry.
3. Verify (`verify_store`).
4. **R7:** `restore_compare::compare_staged(&staged.snapshot()?, &fragments, &printing.into_prints(), checked.store.account_id)?`.
5. Failpoint `restore.staged.compared`.
6. Close and checkpoint the staged store (`restore.staged.closed`; the I38 `-wal`/`-shm` check).
7. Only then is phase Staged recorded.

Any `Err` from steps 1 to 6 goes through prepare's in-call rollback.

### S2.6 T095 (**D**)
One new row: a kill at `restore.staged.compared` gives the old store (phase Prepared, roll back). The expected outcome is the "P3 to C2" set (I1 to I7, I13, I19, I21).

### S2.7 Docs
- `specs/002-foundation/contracts/backup-archive-format.md`, the restore steps: after the staged store is written and verified, it is read back and re-exported, and compared with the backup per record (id, address, provenance, both times, content hash) and by count. Any difference refuses with `E-RESTORE-MISMATCH` before anything is swapped (R7).
- `specs/002-foundation/contracts/diagnostic-codes.md`: the `E-RESTORE-MISMATCH` row.
- `specs/002-foundation/contracts/owner-messages.md`: `restore-mismatch`, Proposed.
- `specs/002-foundation/tasks.md`: T093 and T097 notes. FR-018's equality is now checked on every restore, not only in tests (R7, XDL11).
- `docs/known-issues.md`: XDL11's fidelity half is closed by this item; its unknown-members half stays open (Q3).

## I. The minimal interface R7 needs from 7c2b's prepare
1. **Sink wrapping at P5:** prepare passes fragments a `&dyn RestoreSink` that it can wrap. The storage sink is a value prepare owns for the transaction's length.
2. **A snapshot of the staged store** after P5's transaction and verify, and before close: `&dyn Snapshot` over the staged `Records` (the existing `Records::snapshot`).
3. **The known fragments:** the same `&[&dyn BackupFragment]` the preview checked.
4. **The backup's account id:** from the checked `store.json` (7c2a N1, `StoreData::account_id`).
5. **In-call rollback** for any `Err` before Staged is recorded (R3 / Revision 2's rule; already designed).
6. **A test-only tamper seam** (Q2) so that S1.2 can force a mismatch through the real prepare.

Nothing else in prepare's shape is constrained by R7.

## B. Fail-side breaks (`breaks/7c2b.breaks`; expressions final on the prototype)
```
V1 | -p meep-backup --test restore_compare | a_changed_updated_time_refuses | crates/meep-backup/src/restore_compare.rs | s/updated_at: r\.(envelope\.)?updated_at,/updated_at: OffsetDateTime::UNIX_EPOCH,/g
V2 | -p meep-backup --test restore_compare | a_changed_created_time_refuses | crates/meep-backup/src/restore_compare.rs | s/created_at: r\.(envelope\.)?created_at,/created_at: OffsetDateTime::UNIX_EPOCH,/g
V3 | -p meep-backup --test restore_compare | a_changed_provenance_refuses | crates/meep-backup/src/restore_compare.rs | s/provenance: r\.(envelope\.)?provenance,/provenance: Provenance::Entered,/g
V4 | -p meep-backup --test restore_compare | a_changed_content_refuses | crates/meep-backup/src/restore_compare.rs | s/content: sha256\(&r\.content\),/content: [0; 32],/g
V5 | -p meep-backup --test restore_compare | a_changed_address_refuses | crates/meep-backup/src/restore_compare.rs | s/address: r\.(envelope\.)?address\.as_str\(\)\.to_string\(\),/address: String::new(),/g
V6 | -p meep-backup --test restore_compare | a_record_the_sink_dropped_refuses | crates/meep-backup/src/restore_compare.rs | s/let missing = a\.keys\(\)\.filter\(\|id\| !b\.contains_key\(id\)\)\.count\(\);/let missing = 0;/
V7 | -p meep-backup --test restore_compare | a_record_only_the_staged_store_holds_refuses | crates/meep-backup/src/restore_compare.rs | s/    differ \+= differing\(expected, &stored\);\n//
V8 | -p meep-backup --test restore_compare | an_export_that_drops_a_record_refuses | crates/meep-backup/src/restore_compare.rs | s/    differ \+= differing\(expected, &reexported\.into_prints\(\)\);\n//
V9 | -p meep-backup --test restore_compare | a_staged_record_of_another_account_refuses | crates/meep-backup/src/restore_compare.rs | s/if envelope\.account_id != account \{/if false {/
V10 | -p meep-backup --test restore_compare | a_staged_store_that_left_a_record_out_refuses | crates/meep-backup/src/restore_compare.rs | s/let mut differ = staged\.left_out\(\);/let mut differ = 0;/
V11 | -p meep-backup --test restore_compare | the_printing_sink_refuses_an_id_twice | crates/meep-backup/src/restore_compare.rs | s/        if self\.prints\.borrow\(\)\.contains_key\(&record\.id\) \{/        if false {/
V12 | -p meep-backup --test restore_compare | the_printing_sink_prints_only_what_the_inner_sink_accepted | crates/meep-backup/src/restore_compare.rs | s/            inner\.restore\(record\)\?;/            let _ = inner.restore(record);/
V13 | -p meep-backup --test restore_compare | two_differences_in_one_record_count_once | crates/meep-backup/src/restore_compare.rs | (written on the prototype against Q4's per-id union; the break counts per field)
P1 | (D) | a_mismatch_at_p5_refuses_and_changes_nothing | restore_prepare's file | the compare_staged call removed from P5
P2 | (D) | the_comparison_runs_before_staged_is_recorded | restore_prepare's file | the Staged record written before the compare_staged call
P3 | (D) | T095 row restore.staged.compared | restore_prepare's file | the rollback skipped for phase Prepared at that failpoint
```
- V1 to V5 replace a field in **both** print functions (`/g`), so the views agree on the broken field and the difference goes unseen. That is exactly the missed-check failure.
- V6 also needs the per-view union of Q4, whatever its shape. The test fails while either view still counts the missing id, so the prototype may need V6 to remove the missing term from the union function instead.

## S3. Accept when
The 7c2a script shape, with this item's file list and counts fixed on the prototype, plus:
```bash
bash tools/orc/breaks.sh breaks/7c2b.breaks <tree>   # V1 to V13 (and P1 to P3 once prepare exists): every break caught
bash tools/orc/breaks.sh breaks/nss.breaks <tree>    # still 9 of 9
bash tools/orc/breaks.sh breaks/7c2a.breaks <tree>   # still every break caught
```

## S4. Finish
This item ships inside the 7c2b PR, not alone (Q6). Its tests, breaks and the known-issues row are listed in that PR's body. No attribution, and no local paths.

## D. What depends on 7c2b's prepare skeleton
- S1.2 (P1 to P3), S2.5, S2.6 and interface items 1, 2, 5 and 6 are written with prepare.
- S1.1, S2.1 to S2.4 and S2.7 do not depend on it, and can be built and tested first.

## Q. Open questions (answer before the prototype)
1. **The fake as a sink.** Should `FakeStore` implement `RestoreSink` (S2.4), as the fake of 7c2b's storage sink? Or should the pure tests build a staged snapshot from a `FakeRestoreSink`'s records? The first serves the rest of 7c2b's fake-level tests too. Recommendation: `FakeStore: RestoreSink`.
2. **The tamper seam for S1.2.** A test-only way to make prepare's real path produce a mismatch. Options:
   - (a) a failpoint `restore.sink.tamper` under the existing `failpoints` feature, which alters one field in the storage sink;
   - (b) a `#[cfg(feature = "testing")]` hook that lets the caller wrap the storage sink.
   Recommendation: (a). It reuses the guarded test-feature path (FOUND-07, `test_features::check`), and needs no new public API.
3. **XDL11's second half.** "Unknown members of a known fragment become a named problem" is not something R7 can see, because prints compare what the fragment read, not what it ignored. Where should it land?
   - (a) in each fragment's `validate`, as a generic rule, for example `SAMPLE-07` for the sample, with the contract text requiring it of every fragment;
   - (b) in the archive check, comparing each fragment's data against its own declared schema.
   Recommendation: (a), in 7c2a's `SampleFragment::validate` or a small item next to it, with the same warning-not-refusal treatment as STORE-06 (EXE's review of 7c2a Q1(d)). Needs EXE's call.
4. **What `count` counts.** The number of distinct differing ids across all views (recommended: it matches "how many records differ"), or the sum per view. The S1.1 values assume distinct ids.
5. **Memory.** View B holds one fragment's re-export `Value` at a time, which is up to the D159 data limit of 1 GiB, on top of the backup buffer that R6 keeps. Does the streaming item (AR-01's end) also cover R7's re-export, so that each record is exported and printed one at a time? Or is the per-fragment peak accepted under AR-01 until the names fragment exists? Recommendation: the streaming design states R7's peak explicitly, and accepts it until a fragment can export incrementally.
6. **Ship it alone?** Shipping S2.1 to S2.4 as their own small PR before 7c2b would let the pure part merge early. But `compare_staged` would then have no product caller, and the R8 guard does not cover it. Recommendation: keep it in 7c2b, as the WDP's "build criteria R1 to R8 go into 7c2b's directive" says.
7. **Time precision.** Prints compare `OffsetDateTime` exactly. If the storage layer stores times at a coarser precision than export writes them, every restore would refuse. Confirm on the prototype that storage round-trips the exported precision exactly (it should: the backup was exported from a store). Otherwise record the precision as a design fact and compare at it.
8. **Label clash.** WDP-7c has two "R7"s: Revision 2's R7 (a stray `restore.old/` blocks later restores, `E-RESTORE-LEFTOVERS`) and the XDL11 build criterion R7 (this item). Propose renaming this one **XR7** (or "R7-fidelity") in the 7c2b directive and the register, so breaks and PR text stay unambiguous.

## Estimate
About 330 lines:
- `restore_compare.rs`: about 120.
- The fake sink: about 25.
- The error and message: about 15.
- Tests: about 170.

Plus about 30 lines of docs. The prepare-dependent parts (S2.5, S2.6, S1.2) add about 60 more inside 7c2b.

## Q answered (TPM, 2026-12-08; for Executive Coordination's review)
1. Yes: `FakeStore` implements `RestoreSink`, as the port's test double (ports.md, Test doubles).
2. Yes: the tamper seam is a failpoint under the existing `failpoints` feature, behind the FOUND-07 test-feature guard.
3. **For EXE:** unknown members of a known fragment. This draft recommends each fragment's `validate` reporting them as a named **warning** that needs the typed confirmation. That is the same rule EXE set for `store.json` in 7c2a (N1f), and it closes XDL11's second half. It adds a duty to the fragment contract (ports.md), so spec 001's names fragment inherits it.
4. Yes: `count` is the number of distinct differing ids. The S2 code is corrected to match, with a test that one id differing in two fields counts once.
5. Yes: the re-export's peak moves into the streaming design (`Meep-WDP-streaming_DRAFT.md`) as one more measured term.
6. Yes: R7 ships inside 7c2b, because it needs prepare. This item is 7c2b's first section, not a separate PR.
7. Yes: a test that stored times keep the exported precision (RFC 3339 round trip), so the compare cannot fail on truncation alone.
8. The label is ambiguous: Revision 3 also uses R7, for a stray `restore.old/`. This item is named **"R7 (XDL11)"** everywhere. A new XR7 label is not added, because the data-loss row already names it.

## EXE design review folded in (2026-12-08)
OK. Q3 is accepted. Unknown members of a known fragment are a named **warning** from each fragment's `validate`, which needs the typed confirmation, the same rule as N1f. The fragment contract gains this duty in `specs/002-foundation/contracts/ports.md` (`validate(data)` row), so spec 001's names fragment inherits it. The sample fragment implements it (`SAMPLE-07`), with a test, `sample_validate_warns_on_unknown_members`, and a break, V14, that drops the warning.
