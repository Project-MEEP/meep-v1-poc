# Meep-Directive-ORC_7c2a (DRAFT, not issued)

**Status: DRAFT for the TPM's review.** This is a design-level directive. The byte-exact patches, the exact test counts and the final break expressions are fixed on the prototype, as for earlier waves; the code shapes below are exact enough that the breaks can be written against them now. Open questions (section Q) must be answered before the prototype. Nothing here is gated on D153: its texts are Confirmed (register D153, "D153yes").

| Field | Value |
|---|---|
| Targets | New branch `feat/002-restore-port` from `origin/main`. Wave 7c2a of spec 002 (Story 5): the `RestoreSink` port (D154 a), `BackupFragment::apply(data, &dyn RestoreSink)`, `Snapshot::log_hash_at` (R5) with its fake and storage implementation, and T159 (the history comparison). Build criteria N1 (validate `data/store.json`), N3 (a fragment id `store` reads as unknown) and R6 (one buffer, one check, one parse). Design: `Meep-WDP-7c_2026-12-08_2350-CT`: Revision 1 B1 (D154) and item 12; Revision 2 R5 and item 15 (the split); "Carried forward from #139" N1 and N3; the data-loss table rows DL20, DL21, DL32, DL33 and R6 |
| Expected base | `origin/main` with #143 merged (it adds `BackupFragment::record_ids`, which every fragment below keeps). Whether #141 is merged first changes only the message count (Q10). Check F1 to F5 first |
| Owner gate | D153 (Confirmed: four texts), D154 a (Confirmed). 7c2a needs no other owner decision |
| Not in this directive | `RecordStore::restore_records` and the storage `RestoreSink` (7c2b, P5); `restore_prepare`, `restore_commit`, the plan, recovery and T095 (7c2b); N11's archive hash and head pinning (7c2b, DL22); the safety copy (D160, D161 S2; 7c2b); the "Replace everything" outcome text (`restore-replaced`, amended under D160, 7c2b); rescue backups (7e); `FakeStore` genesis (N2, its own item before 7c2b) |
| Standard | STD-02 |

**Stop-if facts:**
- F1. `crates/meep-core/src/fragment.rs` declares `fn record_ids` (#143 merged) and no `RestoreSink`.
- F2. `BackupFragment::apply` takes `store: &dyn RecordStore`.
- F3. `Snapshot` has no `log_hash_at`.
- F4. `crates/meep-backup/src/restore_check.rs` has `pub struct Preview` with exactly `checked` and `needs_replace_everything`.
- F5. No product source outside `restore_check.rs` and `verify.rs` calls `check_backup(` or `restore_preview(` (R8 guard, `tests/r8_guard.rs`); this directive keeps it so.

## Standing rules
- Tests first: the S1 commit holds only the tests and this file, and every S1 test fails or fails to compile against the base for the reason named.
- Apply the patches byte for byte. No trailers, no attribution, no local paths or account names in commits or PR text (COMMIT-ID, D2-A).
- Every fail-side break below is run by `breaks.sh` from `breaks/7c2a.breaks`, not claimed (L10).
- No silent skip (D152, L12): a record a fragment cannot turn into a `RestoredRecord` is an error, never skipped.
- Every bug, finding or debt found while building goes into `docs/known-issues.md` in this PR.

## S0. Record
- **S0.1** The S1 commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_<date>_<time>-CT.md`.

## S1. Tests first

Synthetic values only. Each test names its break; the break list is in section B.

### S1.1 `crates/meep-core/tests/restore_sink.rs` (new; `--features testing`)
| Test | Proves | Break |
|---|---|---|
| `sample_apply_keeps_ids_times_and_provenance` | DL20, D154 a: a `FakeStore` with an `Entered` record, an `Imported` record and a record updated once after a clock step (so `updated_at != created_at`) is exported by `SampleFragment::notes()`, applied into a `FakeRestoreSink`, and each `RestoredRecord` equals its envelope (id, address, provenance, both times) and content | A1, A2, A3 |
| `a_sample_record_that_does_not_read_is_damage_on_apply` | D152 (no silent skip): one record missing `created_at` makes `apply` return `Err(BackupDamaged)`, and the sink holds no record from that call | A4 |
| `the_fake_sink_refuses_a_record_id_twice` | the second `restore` of one id is `Err(BackupDamaged)` (Q7) and the sink still holds one record | A5 |
| `sample_validate_names_each_bad_field` | one record each with: an id that is not a record id (`SAMPLE-03`), an unknown provenance (`SAMPLE-04`), a time that is not RFC 3339 (`SAMPLE-05`, once per field), an id repeated in the fragment (`SAMPLE-06`); each problem at its `records[i].<field>` location, and a good record has none (rule IDs per Q7) | A6, A7, A8, A9 |

### S1.2 `crates/meep-core/tests/snapshot_fake.rs` (existing)
| Test | Proves | Break |
|---|---|---|
| `the_fake_log_hash_at_is_the_chain_at_that_seq` | R5: for a fake with 3 saves, `log_hash_at(head.seq) == head.hash`; `log_hash_at(0)` is the hash of the first entry sealed from genesis and differs from the head's; `log_hash_at(head.seq + 1)` is `None` | R1 |

### S1.3 `crates/meep-storage/tests/snapshot.rs` (existing; both key-store features)
| Test | Proves | Break |
|---|---|---|
| `log_hash_at_reads_each_entry_in_the_snapshot` | R5: for every seq from 0 to the snapshot's head, `log_hash_at(seq)` equals that entry's stored hash, read through `verify_store`'s entries; `head.seq + 1` is `None`; a save made after the snapshot was taken is not visible through it (`log_hash_at(head.seq + 1)` stays `None`) | R2 |

### S1.4 `crates/meep-backup/tests/restore_check.rs` (existing)
| Test | Proves | Break |
|---|---|---|
| `the_preview_of_an_empty_store_makes_no_comparison` | R5: `History::Empty` for `support::store(0)`, and `history.message()` is `None` | H1 |
| `the_preview_of_the_same_history_says_so` | D153: a backup of the live store, nothing saved since, gives `History::Same` and `restore-same-history` (Q6) | H2 |
| `the_preview_counts_how_far_back_a_backup_goes` | D153, FOUND-10: two saves after the backup give `History::Back(2)` and `restore-goes-back` with `count` 2 | H3 |
| `another_account_cannot_be_compared` | item 12: the manifest's and `store.json`'s `account_id` rewritten to another valid id (consistently, so N1 passes) gives `CannotCompare` and `restore-cannot-compare` | H4 |
| `another_history_at_that_seq_cannot_be_compared` | item 12: the manifest's `change_log_head.hash` rewritten to another valid hash gives `CannotCompare` | H5 |
| `a_backup_ahead_of_the_live_store_cannot_be_compared` | item 12: the manifest's head seq set to the live head + 1 gives `CannotCompare` (pinned; it rests on `log_hash_at` returning `None` past the head, whose breaks are R1 and R2) | (R1, R2) |
| `a_manifest_fragment_named_store_is_reported_unknown` | N3: a manifest listing a feature `store` (version `1.0`, count 0) is refused with one `RESTORE-FRAGMENT-UNKNOWN` problem at `store`, and `data/store.json` is not read as its data | N3 |
| `store_data_that_does_not_read_is_refused` (one test per clause, see S2.6) | N1, DL21 | N1a to N1e |
| `the_preview_keeps_the_checked_result` | R6, DL32 (scope per Q3) | R6 |

The existing `the_preview_says_whether_replace_everything_is_needed` gains asserts on `history` and stays otherwise unchanged.

### S1.5 Counts
- `crates/meep-core/tests/messages.rs`: `MessageId::ALL.len()` goes from the base's count to base + 3 (Q10).
- Every changed existing test is listed in the PR body with why (the `apply` signature only; no assertion is weakened).

## S2. Implementation

### S2.1 `crates/meep-core/src/fragment.rs`: the port
```rust
/// One record as a backup holds it, handed to a restore (owner decision D154 a): its id, times and
/// provenance are kept as exported, never regenerated, so a restore reproduces it exactly (SC-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredRecord {
    pub id: RecordId,
    pub address: Address,
    pub provenance: Provenance,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub content: Vec<u8>,
}

/// Where a fragment's `apply` puts restored records (D154 a). The foundation's implementation writes
/// them into the staged store in one transaction (7c2b); a fragment never calls `RecordStore::save`
/// during a restore. A record id given twice is refused (`BackupDamaged`).
pub trait RestoreSink {
    fn restore(&self, record: RestoredRecord) -> Result<(), Error>;
}
```
- `BackupFragment::apply` becomes `fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error>;` with its doc: validated data only; every record goes to `sink`; a record that does not read is `Err(BackupDamaged)`, never skipped (D152).
- `Snapshot` gains, after `log_head`:
```rust
    /// The hash of the change-log entry at `seq`, as of this snapshot; `None` when the log has no
    /// entry there (FOUND-10, T159; WDP-7c R5).
    fn log_hash_at(&self, seq: u64) -> Option<ChainHash>;
```
  (signature per R5; see Q4.)

### S2.2 `crates/meep-core/src/testing.rs`
- `FakeSnapshot::log_hash_at`:
```rust
    fn log_hash_at(&self, seq: u64) -> Option<ChainHash> {
        let mut prev = ChainHash::GENESIS;
        for entry in &self.state.log {
            prev = ChainedEntry::seal(entry.clone(), prev).ok()?.hash();
            if entry.seq == seq {
                return Some(prev);
            }
        }
        None
    }
```
- `pub struct FakeRestoreSink { records: RefCell<Vec<RestoredRecord>> }` with `new()`, `records() -> Vec<RestoredRecord>`, and:
```rust
impl RestoreSink for FakeRestoreSink {
    fn restore(&self, record: RestoredRecord) -> Result<(), Error> {
        let mut records = self.records.borrow_mut();
        if records.iter().any(|r| r.id == record.id) {
            return Err(Error::BackupDamaged);
        }
        records.push(record);
        Ok(())
    }
}
```
- `SampleFragment::apply`:
```rust
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        let records = data
            .get("records")
            .and_then(Value::as_array)
            .ok_or(Error::BackupDamaged)?;
        for record in records {
            sink.restore(restored_record(record).ok_or(Error::BackupDamaged)?)?;
        }
        Ok(())
    }
```
  with the free function:
```rust
/// One exported sample record as the backup holds it; `None` when any field does not read.
fn restored_record(record: &Value) -> Option<RestoredRecord> {
    let field = |name| record.get(name).and_then(Value::as_str);
    let time = |name| field(name).and_then(|t| parse_rfc3339(t).ok());
    Some(RestoredRecord {
        id: field("id")?.parse().ok()?,
        address: Address::parse(field("address")?).ok()?,
        provenance: Provenance::from_stored(field("provenance")?)?,
        created_at: time("created_at")?,
        updated_at: time("updated_at")?,
        content: field("text")?.as_bytes().to_vec(),
    })
}
```
  Note: a partial apply may have put earlier records into the sink before the failing one; the foundation's sink is one transaction (7c2b), so nothing partial commits. The fake keeps them; `a_sample_record_that_does_not_read_is_damage_on_apply` puts the bad record first so the sink is empty (state this in the test's doc).
- `SampleFragment::validate` gains, per record, in this order after `SAMPLE-02` (rule IDs per Q7):
```rust
            if field(record, "id").and_then(|t| t.parse::<RecordId>().ok()).is_none() {
                problems.push(problem("SAMPLE-03", format!("records[{i}].id")));
            }
            if field(record, "provenance").and_then(Provenance::from_stored).is_none() {
                problems.push(problem("SAMPLE-04", format!("records[{i}].provenance")));
            }
            for name in ["created_at", "updated_at"] {
                if field(record, name).and_then(|t| parse_rfc3339(t).ok()).is_none() {
                    problems.push(problem("SAMPLE-05", format!("records[{i}].{name}")));
                }
            }
            if let Some(id) = field(record, "id")
                && !seen.insert(id)
            {
                problems.push(problem("SAMPLE-06", format!("records[{i}].id")));
            }
```
  (`field` is a small helper `fn field<'a>(record: &'a Value, name: &str) -> Option<&'a str>`; `seen` a `BTreeSet<&str>` before the loop.) The schema's `provenance` enum is unchanged.

### S2.3 Test fragments
`Named` (archive.rs), `Strict` (restore_check.rs) and `Twice` (write_verify.rs) change `apply` to the new signature, delegating or returning `Ok(())`. No other change.

### S2.4 `crates/meep-storage/src/snapshot.rs`
```rust
/// The hash of one change-log entry, in the snapshot's own read transaction (R5).
const SELECT_HASH_AT: &str = "SELECT hash FROM change_log WHERE seq = ?1";
```
and in `impl Snapshot for StoreSnapshot`:
```rust
    fn log_hash_at(&self, seq: u64) -> Option<ChainHash> {
        let seq = i64::try_from(seq).ok()?;
        let hash: Option<String> =
            sql::query_row_optional(self.store().ok()?.conn(), SELECT_HASH_AT, [seq], |r| r.get(0))
                .ok()?;
        ChainHash::from_hex(&hash?)
    }
```
Use the crate's existing optional-row helper in `sql.rs` (if none exists, `query_row` with `QueryReturnedNoRows` mapped to `None`; the prototype fixes the exact call). It reads on the snapshot's connection, so a later save is not seen. Nothing logs.

### S2.5 `crates/meep-backup/src/restore_check.rs`: T159
```rust
/// How a backup's history compares with the live store's, shown before the owner confirms (FOUND-10,
/// T159; owner decision D153).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum History {
    /// The live store is empty, so nothing would be lost: no comparison is shown.
    Empty,
    /// The backup holds the live store's history up to its head.
    Same,
    /// The live store has this many entries after the backup's head.
    Back(u64),
    /// A different account, a different entry at the backup's head, or a backup head past the live one.
    CannotCompare,
}

/// Compare `manifest`'s recorded head with the live store (WDP-7c R5, item 12).
pub fn history(snapshot: &dyn Snapshot, manifest: &Manifest) -> History {
    if store_is_empty(snapshot) {
        return History::Empty;
    }
    let (Some(backup), Some(live)) = (&manifest.change_log_head, snapshot.log_head()) else {
        return History::CannotCompare;
    };
    let same_account = manifest.account_id == snapshot.account_id().to_string();
    let same_entry =
        snapshot.log_hash_at(backup.seq).map(|h| h.to_hex()) == Some(backup.hash.clone());
    if !same_account || !same_entry {
        return History::CannotCompare;
    }
    match live.seq.saturating_sub(backup.seq) {
        0 => History::Same,
        n => History::Back(n),
    }
}
```
- `History::message(&self) -> Option<OwnerMessage>`: `Empty` → `None`; `Same` → `restore-same-history`; `Back(n)` → `restore-goes-back` with `count = n`; `CannotCompare` → `restore-cannot-compare`.
- `Preview` gains `pub history: History`. `restore_preview` computes it from the manifest of the same check (S2.7), never by reading the archive again. Whether it is computed when the check refuses: Q2.
- The doc line "The history comparison (FOUND-10, T159) comes with wave 7c2a" is removed.

### S2.6 `crates/meep-backup/src/verify.rs`: N1
`check_archive_within` keeps `data/store.json` from its one pass (it is already in `kept`) and reads it into:
```rust
/// `data/store.json`, read and checked (WDP-7c N1, DL21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreData {
    pub account_id: AccountId,
    pub format_version: FormatVersion,
}
```
`Checked` gains `pub(crate) store: StoreData`. The clauses, one test and one break each:
| Clause | Test | Break |
|---|---|---|
| N1a `data/store.json` is listed and present | `store_data_missing_is_refused` | N1a |
| N1b it reads as a JSON object holding `account_id` and `format_version` as strings (other members: N1f) | `store_data_that_is_not_the_store_shape_is_refused` | N1b |
| N1c `account_id` is a valid account id | `store_data_with_a_malformed_account_id_is_refused` | N1c |
| N1d `account_id` equals the manifest's (Q1) | `store_data_naming_another_account_is_refused` | N1d |
| N1e `format_version` parses and equals the manifest's (Q1) | `store_data_with_another_format_is_refused` | N1e |
| N1f any other member (from a newer minor) is **never ignored silently** (EXE review, D152, XDL11): it is a named **warning** in the preview, `STORE-nn` naming the members ("this backup holds information this version of Meep can't restore: <member names>"). It does not refuse: `checked` stays `Ready`, and the restore needs the typed confirmation, so a newer backup can still be restored deliberately. `Preview` gains `warnings: Vec<Problem>` (empty when there are none) | `store_data_with_unknown_members_is_a_named_warning` (asserts `Ready`, one warning, the member names in its location, in sorted order) | N1f |
A failure of N1a to N1e is a named problem in the restore's list (`STORE-01` to `STORE-05`, Q1 answered); N1f is the warning `STORE-06`. The manifest keeps FR-039's tolerance of unknown members: it is metadata about the archive, not owner data. The six STORE texts join the D167 batch; until the owner answers, they ship as Proposed interim texts. The writer's own `verify_bytes` also runs these clauses, so a writer bug that wrote a bad `store.json` fails its own verify.

### S2.7 R6: one buffer, one check, one parse
`restore_preview` calls the archive check once and builds `checked`, `history` and (per Q3) the kept result from that one call. `check_backup` stays for the writer-style callers and tests. No function in this wave re-reads or re-parses the archive bytes after the check. Scope of what 7c2a exposes for 7c2b's `restore_prepare`: **Q3**.

### S2.8 Messages
- `crates/meep-core/src/messages.rs`: `RestoreGoesBack => "restore-goes-back"`, `RestoreSameHistory => "restore-same-history"` (Q6), `RestoreCannotCompare => "restore-cannot-compare"`.
- `crates/meep-web/locales/en/foundation.ftl` and `specs/002-foundation/contracts/owner-messages.md`, Confirmed texts (D153):
  - `restore-goes-back`: "This backup is { $count } changes older than your current data. Restoring it loses those changes."
  - `restore-same-history`: "This backup holds the same history as your current data."
  - `restore-cannot-compare`: "This backup is from a different history than your current data, so Meep cannot say how much would change."
- `restore-goes-ahead` is not added (item 12 replaced it with "cannot compare").

### S2.9 Docs
- `specs/002-foundation/contracts/ports.md`: the `apply(data)` row becomes `apply(data, sink)` ("writes validated data through `RestoreSink`; a record that does not read is `BackupDamaged`, never skipped (D152, D154 a)"); a new `RestoreSink` section (the struct and the one method, the duplicate-id rule, "the storage sink is 7c2b"); the `Snapshot` paragraph gains `log_hash_at(seq)`; the `Preview` and `History` contract where `restore_preview` is described.
- `specs/002-foundation/contracts/backup-archive-format.md`: `data/store.json`'s checks (N1) and how a failure reads (per Q1).
- `specs/002-foundation/spec.md`: a Clarification for D154 a (a restore keeps ids, times and provenance through a restore-only port), as WDP-7c Revision 1 B1 requires.
- `specs/001-identity-names/tasks.md` T085: "apply through `RecordStore`" becomes "apply through `RestoreSink` (D154 a)".
- `specs/002-foundation/tasks.md`: T159 checked off with a note (directive name; D153; `History`; `log_hash_at`); a T097 note that the `RestoreSink` port landed and the storage sink is 7c2b.
- `docs/known-issues.md`: close DL20's port half and DL21; add anything found.
- Diagnostic codes: none new, unless Q1 is answered with a named error.

## S3. Accept when
The 7b2c-style script, with the file list and counts fixed on the prototype:
```bash
set -euo pipefail
# expected file list (fixed on the prototype):
#  crates/meep-backup/src/{restore_check.rs,verify.rs}
#  crates/meep-backup/tests/{archive.rs,restore_check.rs,write_verify.rs}
#  crates/meep-core/src/{fragment.rs,messages.rs,testing.rs}
#  crates/meep-core/tests/{messages.rs,restore_sink.rs,snapshot_fake.rs}
#  crates/meep-storage/src/snapshot.rs  crates/meep-storage/tests/snapshot.rs
#  crates/meep-web/locales/en/foundation.ftl
#  docs/directives/<this file>  docs/known-issues.md
#  specs/001-identity-names/tasks.md
#  specs/002-foundation/{spec.md,tasks.md}
#  specs/002-foundation/contracts/{ports.md,owner-messages.md,backup-archive-format.md}
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run <n> --workspace
run <n> -p meep-backup
run <n> -p meep-backup --features failpoints
run <n> -p meep-core --features testing
run <n> -p meep-storage --features plaintext-test-store
run <n> -p meep-storage --features in-memory-key-store
run <n> -p meep-storage --features failpoints
# acceptance: 35 scenarios (35 passed)
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
bash .github/scripts/check-unsound-offset.sh
bash tools/orc/breaks.sh breaks/7c2a.breaks <tree>   # BREAKS-OK: every break caught
bash tools/orc/breaks.sh breaks/nss.breaks <tree>    # still 9 of 9 (N8, the R8 guard, unchanged)
echo ACCEPT-OK
```

## B. Fail-side breaks (`breaks/7c2a.breaks`; expressions final on the prototype)
```
A1 | -p meep-core --features testing --test restore_sink | sample_apply_keeps_ids_times_and_provenance | crates/meep-core/src/testing.rs | s/provenance: Provenance::from_stored\(field\("provenance"\)\?\)\?,/provenance: Provenance::Restored,/
A2 | -p meep-core --features testing --test restore_sink | sample_apply_keeps_ids_times_and_provenance | crates/meep-core/src/testing.rs | s/updated_at: time\("updated_at"\)\?,/updated_at: time("created_at")?,/
A3 | -p meep-core --features testing --test restore_sink | sample_apply_keeps_ids_times_and_provenance | crates/meep-core/src/testing.rs | s/id: field\("id"\)\?\.parse\(\)\.ok\(\)\?,/id: RecordId::new(),/
A4 | -p meep-core --features testing --test restore_sink | a_sample_record_that_does_not_read_is_damage_on_apply | crates/meep-core/src/testing.rs | s/            sink\.restore\(restored_record\(record\)\.ok_or\(Error::BackupDamaged\)\?\)\?;/            if let Some(r) = restored_record(record) { sink.restore(r)?; }/
A5 | -p meep-core --features testing --test restore_sink | the_fake_sink_refuses_a_record_id_twice | crates/meep-core/src/testing.rs | s/if records\.iter\(\)\.any\(\|r\| r\.id == record\.id\) \{/if false {/
A6 | -p meep-core --features testing --test restore_sink | sample_validate_names_each_bad_field | crates/meep-core/src/testing.rs | s/problems\.push\(problem\("SAMPLE-03"/drop(problem("SAMPLE-03"/
A7 | -p meep-core --features testing --test restore_sink | sample_validate_names_each_bad_field | crates/meep-core/src/testing.rs | s/problems\.push\(problem\("SAMPLE-04"/drop(problem("SAMPLE-04"/
A8 | -p meep-core --features testing --test restore_sink | sample_validate_names_each_bad_field | crates/meep-core/src/testing.rs | s/problems\.push\(problem\("SAMPLE-05"/drop(problem("SAMPLE-05"/
A9 | -p meep-core --features testing --test restore_sink | sample_validate_names_each_bad_field | crates/meep-core/src/testing.rs | s/problems\.push\(problem\("SAMPLE-06"/drop(problem("SAMPLE-06"/
R1 | -p meep-core --features testing --test snapshot_fake | the_fake_log_hash_at_is_the_chain_at_that_seq | crates/meep-core/src/testing.rs | s/            if entry\.seq == seq \{\n                return Some\(prev\);\n            \}\n        \}\n        None/        }\n        Some(prev)/
R2 | -p meep-storage --features in-memory-key-store --test snapshot | log_hash_at_reads_each_entry_in_the_snapshot | crates/meep-storage/src/snapshot.rs | s/SELECT hash FROM change_log WHERE seq = \?1/SELECT hash FROM change_log WHERE seq >= ?1 ORDER BY seq DESC LIMIT 1/
H1 | -p meep-backup --test restore_check | the_preview_of_an_empty_store_makes_no_comparison | crates/meep-backup/src/restore_check.rs | s/    if store_is_empty\(snapshot\) \{\n        return History::Empty;\n    \}\n//
H2 | -p meep-backup --test restore_check | the_preview_of_the_same_history_says_so | crates/meep-backup/src/restore_check.rs | s/        0 => History::Same,\n//
H3 | -p meep-backup --test restore_check | the_preview_counts_how_far_back_a_backup_goes | crates/meep-backup/src/restore_check.rs | s/        n => History::Back\(n\),/        n => History::Back(n - 1),/
H4 | -p meep-backup --test restore_check | another_account_cannot_be_compared | crates/meep-backup/src/restore_check.rs | s/    if !same_account \|\| !same_entry \{/    if !same_entry {/
H5 | -p meep-backup --test restore_check | another_history_at_that_seq_cannot_be_compared | crates/meep-backup/src/restore_check.rs | s/    if !same_account \|\| !same_entry \{/    if !same_account {/
N3 | -p meep-backup --test restore_check | a_manifest_fragment_named_store_is_reported_unknown | crates/meep-backup/src/verify.rs | s/            entries\.push\(Entry::Unknown\(feature\.fragment_id\.clone\(\)\)\);/            if feature.fragment_id != STORE_DATA { entries.push(Entry::Unknown(feature.fragment_id.clone())); }/
```
N1a to N1f and R6 are written on the prototype, now that Q1 and Q3 are answered. N1f's break deletes the warning push, so unknown members are dropped silently. H6's case (`a_backup_ahead…`) is covered by R1 and R2. The message texts are pinned by the existing i18n test (`crates/meep-web/tests/i18n.rs`), which fails for a missing or empty text.

## S4. Finish
Push, then open a **draft** PR titled `Restore: the RestoreSink port, log_hash_at and the history comparison (002:T159, T097 part; D153, D154-a; WDP-7c N1, N3, R6)`. The body lists: each test and its break; every existing test changed for the `apply` signature; the three Confirmed texts; the known-issues rows closed or added. No attribution, no local paths. Wait for CI. Don't mark it ready or merge.

## Q. Open questions (answer before the prototype)
1. **N1's refusal and scope.** (a) Is a `store.json` that fails N1 `BackupDamaged` (D91-B's rule for the manifest, extended), or a named problem in the restore's list (N1 says "a refusal naming the problem")? (b) "A schema check": against Meep's own `StoreData` shape, or against the archive's own `schema/store.schema.json`? (c) Must `store.json`'s `account_id` and `format_version` equal the manifest's (N1d, N1e)? (d) Unknown extra members in `store.json` from a newer minor: ignored (FR-039) or a named problem (XDL11's rule for fragments)?
2. **History when the check refuses.** Compute and carry `history` even when `checked` is `Refused`, or only when `Ready` (then `History` needs a `NotChecked` case, or `history: Option<History>`)?
3. **R6 in 7c2a.** `restore_prepare` is 7c2b, but WDP-7c line 569 calls its "same in-memory bytes" signature 7c2a's. What does 7c2a deliver: (a) only the one-check structure inside `restore_preview` (S2.7), with the type that carries the check's result to prepare designed in 7c2b; or (b) a public owned `CheckedBackup` (manifest, `StoreData`, the known fragments' parsed data, and the archive's SHA-256) returned in `Preview`, so 7c2b consumes it? (b) overlaps N11, which the data-loss table puts in 7c2b (DL22).
4. **`log_hash_at`'s signature.** R5 says `Option<ChainHash>`, so a read failure reads as "no entry", and the preview then says "cannot compare". Under D152 (no silent skip), should it be `Result<Option<ChainHash>, Error>`, with a read failure refusing the preview?
5. **Trusting the stored hash.** `log_hash_at` returns the stored hash at that seq. The live chain is verified at open and on every write's head check, but not row by row at preview. Is that enough for "same history", or should the comparison verify the chain up to `backup.seq` (the cost of a full `verify_store` per preview)?
6. **The id of the "same history" text.** D153 confirmed the text but not its id. Proposed: `restore-same-history`.
7. **Sample rules and the sink's refusal.** New rule IDs `SAMPLE-03` to `SAMPLE-06` (a bad id, provenance, time, or an id repeated within the fragment). And a record id given twice to a sink (across fragments) is `BackupDamaged`: or a new named error?
8. **Split confirmation.** WDP-7c item 15 puts the port in 7c2a, and its line 269 puts `restore_records` in 7c2 (now 7c2b). This draft builds the trait, `RestoredRecord`, `FakeRestoreSink` and the sample's `apply` only; the storage sink is 7c2b. Confirm.
9. **Rescue backups.** A manifest with no `change_log_head` (a rescue backup, 7e) reads `CannotCompare` here. Confirm, or leave it to 7e.
10. **Counts depend on merge order.** On `main` today `MessageId::ALL.len()` is 41; #141 makes it 42. This wave adds 3, so 44 or 45. The S3 counts are fixed on the prototype against the actual base.
11. **N2 interaction.** `FakeStore` has no genesis entry (N2), so the fake's first save is seq 0. `Same` and `Back(n)` tests on the fake are still correct (both sides use the fake's numbering), but if N2 lands first, these tests' expected values do not change. Confirm N2 stays its own item before 7c2b.


## Q answered (TPM, 2026-12-08; for Executive Coordination's design review)
Each answer follows the existing decision it cites. None changes owner-facing policy, except the STORE rule texts in 1a, which join the D153 batch.
1. **N1:**
   - (a) A named problem in the restore's problem list, with rule IDs `STORE-01` and up. FR-017 lists every problem, and N1 says "a refusal naming the problem". `BackupDamaged` stays for an unreadable archive.
   - (b) Check against Meep's own `StoreData` shape. The archive's schema is input, never the authority.
   - (c) Yes. An `account_id` or `format_version` that differs from the manifest's is a named problem.
   - (d) **Changed in EXE's design review:** unknown members are never ignored silently. A newer minor could carry owner data in `store.json`, and dropping it on restore unannounced is the D152 anti-pattern (XDL11). It becomes the named warning `STORE-06` (N1f): not a refusal, and it needs the typed confirmation. The manifest keeps FR-039's tolerance.
2. `history: Option<History>`, computed only when the check is `Ready`. A refused backup is never compared.
3. (a) The one-check structure inside `restore_preview` only. The carrier type to prepare is designed in 7c2b, with N11 and DL22, so this wave makes no type 7c2b would reshape. **Carried to 7c2b's directive explicitly (EXE review):** R7, re-export the staged store and compare per record and by count before Staged.
4. `Result<Option<ChainHash>, Error>`. A read failure refuses the preview with its error (D152: no silent skip). It is never read as "no entry".
5. Trust the stored hash. The chain is verified at open and checked at every write's head, and since DL35's fix in #143 an erased or empty log no longer verifies. A full `verify_store` per preview is cost with no new evidence. The PR cites DL35 as the reason this is safe.
6. `restore-same-history`.
7. Use `SAMPLE-03` to `SAMPLE-06`. A record id given twice to a sink, across fragments, is `BackupDamaged`, the archive-integrity class (D91-B). It gets no new error.
8. Confirmed: the storage sink is 7c2b.
9. Confirmed: a rescue backup reads as `CannotCompare` here. 7e may refine this.
10. The counts are fixed on the prototype against the actual base. #143 and then #141 merge first (D166).
11. N2 stays its own item, before 7c2b.

## Estimate
About 450 lines of code and tests (port and fake about 120; sample apply and validate about 60; storage `log_hash_at` about 20; `History` and the preview about 60; N1 about 60; tests about 300 of which about 130 are existing-test signature changes and new rows), plus about 80 lines of docs. WDP-7c's 250 covered the port and `log_hash_at` only; T159 and N1 moved in later.

## Amendment (EXE streaming review, 2026-12-08)
`restore_preview` takes an `ArchiveSource` (a file path with its length, or a test double) instead of a byte slice, so its signature changes once, not again in the streaming item. In 7c2a the source is read whole inside the check (the in-memory path stays until streaming lands, and R8 still guards it); the streaming item replaces only the reading inside. Every test that passes bytes builds an in-memory `ArchiveSource`.
