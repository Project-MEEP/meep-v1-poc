//! The store snapshot on a real store (spec 002 T092; FR-041, FOUND-10; WDP-7b, 7b2a addendum and
//! revision 1). One moment for the head and `as_of`; never blocks a save, even while it opens;
//! stays the same under concurrent saves and deletes; reads as the record store reads; counts
//! what it cannot read once (D51-C, D54-A); folds in a delete it held up when it closes (D101-A).
//! Test 6 (the snapshot's connection cannot write) is a unit test in `src/snapshot.rs`. Synthetic
//! values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
use meep_core::errors::{Cause, Error};
use meep_core::fragment::Snapshot;
use meep_core::ports::{Change, Envelope, KeyCustody, Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use rusqlite::params;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};

const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";
const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";
const LATER: &str = "2026-12-07T16:00:00Z";

struct Fixture {
    records: Records,
    clock: Arc<FixedClock>,
    data_key: [u8; 32],
}

fn fixture(dir: &Path) -> Fixture {
    let clock = Arc::new(support::clock());
    let bytes: [u8; 32] = rand::random();
    let data_key = DataKey::from_bytes(bytes);
    let store = Store::create(dir, &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock.clone() as Arc<dyn Clock>,
        Access::ReadWrite,
    )
    .unwrap()
    .with_snapshot_source(dir, data_key.db_key().unwrap());
    records
        .register_address(Address::parse(NOTES).unwrap())
        .unwrap();
    Fixture {
        records,
        clock,
        data_key: bytes,
    }
}

/// Save a record, then damage its authority so it is not what the store writes (D51-C).
fn plant_unreadable(f: &Fixture, dir: &Path) -> Envelope {
    let bad = save(&f.records, CONTENT);
    support::keyed(dir, &f.data_key)
        .execute(
            "UPDATE records SET authority = 'full' WHERE id = ?1",
            params![bad.id.to_string()],
        )
        .unwrap();
    bad
}

fn wal_len(dir: &Path) -> u64 {
    std::fs::metadata(dir.join(support::WAL_FILE)).map_or(0, |m| m.len())
}

fn save(records: &Records, content: &[u8]) -> Envelope {
    records
        .save(NOTES, content.to_vec(), Provenance::Entered, vec![])
        .unwrap()
}

/// 7b2a test 1: `as_of` and the head are one moment. A save after the snapshot is not in its
/// list, its head is still the head before that save, and its `as_of` is the clock's time when
/// it was taken.
#[test]
fn as_of_and_the_head_are_fixed_together() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let before = save(&f.records, CONTENT);
    let taken_at = f.clock.now();
    let head_before = f.records.read_log(0..u64::MAX).last().unwrap().seq;

    let snapshot = f.records.snapshot().unwrap();
    f.clock.set(parse_rfc3339(LATER).unwrap());
    let after = save(&f.records, b"Saved after the snapshot.");

    assert_eq!(snapshot.as_of(), taken_at);
    assert_eq!(snapshot.list(None), std::slice::from_ref(&before));
    assert_eq!(snapshot.log_head().unwrap().seq, head_before);
    assert_eq!(snapshot.read(after.id), Err(Error::NotFound));
    drop(snapshot);

    let next = f.records.snapshot().unwrap();
    assert!(next.log_head().unwrap().seq > head_before);
    assert_eq!(next.as_of(), parse_rfc3339(LATER).unwrap());
    assert_eq!(next.list(None).len(), 2);
}

/// 7b2a test 1, the hash: the head's hash is the newest entry's stored hash at that moment.
#[test]
fn the_head_carries_the_newest_entry_hash() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    save(&f.records, CONTENT);
    let conn = support::keyed(dir.path(), &f.data_key);
    let (seq, hash): (i64, String) = conn
        .query_row(
            "SELECT seq, hash FROM change_log ORDER BY seq DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let snapshot = f.records.snapshot().unwrap();
    let head = snapshot.log_head().unwrap();
    assert_eq!(head.seq, u64::try_from(seq).unwrap());
    assert_eq!(head.hash.to_hex(), hash);
}

/// R5, T159 (break: the hash read at or after `seq`, not at it): for every entry in the snapshot,
/// `log_hash_at(seq)` is that entry's stored hash, read on a raw connection whose log `verify_store`
/// checks first. One past the head is no entry, and stays none after a save made once the snapshot
/// was taken, because the snapshot reads in its own transaction.
#[test]
fn log_hash_at_reads_each_entry_in_the_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    save(&f.records, CONTENT);
    save(&f.records, b"A second synthetic record.");
    let conn = support::keyed(dir.path(), &f.data_key);
    let stored: Vec<(u64, String)> = conn
        .prepare("SELECT seq, hash FROM change_log ORDER BY seq")
        .unwrap()
        .query_map([], |r| {
            Ok((u64::try_from(r.get::<_, i64>(0)?).unwrap(), r.get(1)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        meep_storage::log_store::verify_store(&conn),
        Ok(u64::try_from(stored.len()).unwrap())
    );

    let snapshot = f.records.snapshot().unwrap();
    let head = snapshot.log_head().unwrap();
    assert_eq!(head.seq + 1, u64::try_from(stored.len()).unwrap());
    for (seq, text) in &stored {
        let hash = meep_core::change_log::ChainHash::from_hex(text).unwrap();
        assert_eq!(snapshot.log_hash_at(*seq), Ok(Some(hash)), "seq {seq}");
    }
    assert_eq!(snapshot.log_hash_at(head.seq + 1), Ok(None));
    save(&f.records, b"Saved after the snapshot.");
    assert_eq!(log_seq(&f.records), head.seq + 1);
    assert_eq!(snapshot.log_hash_at(head.seq + 1), Ok(None));
}

/// 7b2a test 2: a save while a snapshot is open commits at once (FR-041, never blocked), and
/// the record store sees it.
#[test]
fn a_save_during_an_open_snapshot_is_not_blocked() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let snapshot = f.records.snapshot().unwrap();
    let saved = save(&f.records, CONTENT);
    assert_eq!(f.records.list(None), std::slice::from_ref(&saved));
    assert_eq!(f.records.read(saved.id).unwrap().content, CONTENT);
    assert!(snapshot.list(None).is_empty());
}

/// 7b2a test 3: the snapshot decrypts the same content the record store gives.
#[test]
fn read_gives_the_same_record_as_the_record_store() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let saved = save(&f.records, CONTENT);
    let snapshot = f.records.snapshot().unwrap();
    assert_eq!(snapshot.read(saved.id), f.records.read(saved.id));
    assert_eq!(snapshot.read(saved.id).unwrap().content, CONTENT);
}

/// 7b2a test 4: the account ID is the store header's.
#[test]
fn account_id_is_the_header_account_id() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let saved = save(&f.records, CONTENT);
    let snapshot = f.records.snapshot().unwrap();
    assert_eq!(snapshot.account_id(), saved.account_id);
    let conn = support::keyed(dir.path(), &f.data_key);
    let header: String = conn
        .query_row("SELECT account_id FROM store_header", [], |r| r.get(0))
        .unwrap();
    assert_eq!(snapshot.account_id().to_string(), header);
}

/// 7b2a test 5 (revision 1 item 6): a row the snapshot cannot read is left out of its list and
/// counted once, when it is taken, so the count is the same on every call whatever the prefix;
/// reading it is `Unreadable`.
#[test]
fn an_unreadable_row_is_left_out_and_counted_once() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let good = save(&f.records, CONTENT);
    let bad = plant_unreadable(&f, dir.path());
    let snapshot = f.records.snapshot().unwrap();
    assert_eq!(snapshot.left_out(), 1);
    assert_eq!(snapshot.list(None), [good]);
    assert_eq!(snapshot.list(Some("Alpha.Meep")).len(), 1);
    assert!(snapshot.list(Some("Beta")).is_empty());
    assert_eq!(snapshot.left_out(), 1);
    assert_eq!(snapshot.read(bad.id), Err(Error::Unreadable { id: bad.id }));
}

/// Revision 1 item 7: the shared read functions are behaviour-neutral. The record store and the
/// snapshot list, read and leave out the same on one store, a damaged row included.
#[test]
fn the_snapshot_reads_as_the_record_store_reads() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let a = save(&f.records, CONTENT);
    let b = save(&f.records, b"A second synthetic record.");
    let bad = plant_unreadable(&f, dir.path());
    let snapshot = f.records.snapshot().unwrap();
    let before = f.records.left_out();
    assert_eq!(snapshot.list(None), f.records.list(None));
    assert_eq!(f.records.left_out() - before, snapshot.left_out());
    for id in [a.id, b.id, bad.id] {
        assert_eq!(snapshot.read(id), f.records.read(id));
    }
}

/// Revision 1 item 1, load check: saves on another thread complete while snapshots are opened
/// and closed. The discriminating proof is the unit test
/// `a_save_completes_while_the_snapshot_open_is_in_progress` in `src/snapshot.rs`.
#[test]
fn saves_complete_while_snapshots_are_opened() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    std::thread::scope(|s| {
        s.spawn(|| {
            for _ in 0..20 {
                let snapshot = f.records.snapshot().unwrap();
                assert_eq!(snapshot.left_out(), 0);
            }
        });
        for _ in 0..20 {
            save(&f.records, CONTENT);
        }
    });
    assert_eq!(f.records.list(None).len(), 20);
}

/// Revision 1 items 2 and 8 (test 7; review S2): while another thread saves and deletes, the
/// snapshot's ids, head and contents stay what they were when it was taken. The reader checks
/// once before the writer starts (a barrier) and keeps checking until the writer is done, so it
/// checks more than once. The writer marks itself done on drop, so a panicking writer fails the
/// test instead of leaving the reader spinning.
#[test]
fn the_snapshot_holds_still_under_concurrent_saves_and_deletes() {
    struct DoneOnDrop<'a>(&'a AtomicBool);
    impl Drop for DoneOnDrop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let kept = save(&f.records, CONTENT);
    let snapshot = f.records.snapshot().unwrap();
    let ids: Vec<_> = snapshot.list(None).iter().map(|e| e.id).collect();
    let head = snapshot.log_head();
    let first = snapshot.read(kept.id).unwrap();
    let start = Barrier::new(2);
    let done = AtomicBool::new(false);
    let check = || {
        let now: Vec<_> = snapshot.list(None).iter().map(|e| e.id).collect();
        assert_eq!(now, ids);
        assert_eq!(snapshot.log_head(), head);
        assert_eq!(snapshot.read(kept.id).unwrap(), first);
    };
    let mut checks = 0;
    std::thread::scope(|s| {
        s.spawn(|| {
            let _done = DoneOnDrop(&done);
            start.wait();
            for _ in 0..20 {
                let extra = save(&f.records, b"Churn.");
                f.records.delete(extra.id, vec![]).unwrap();
            }
            f.records.delete(kept.id, vec![]).unwrap();
        });
        check();
        checks += 1;
        start.wait();
        loop {
            let finished = done.load(Ordering::SeqCst);
            check();
            checks += 1;
            if finished {
                break;
            }
        }
    });
    assert!(checks > 1);
    assert_eq!(f.records.read(kept.id), Err(Error::NotFound));
    assert!(f.records.snapshot().unwrap().log_head().unwrap().seq > head.unwrap().seq);
    assert_eq!(snapshot.read(kept.id).unwrap(), first);
}

/// Review N2: a log head that does not name the last row is refused as every write refuses it,
/// with `ChainBroken` (D66-A).
#[test]
fn a_head_that_does_not_name_the_last_row_is_chain_broken() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    save(&f.records, CONTENT);
    support::keyed(dir.path(), &f.data_key)
        .execute_batch("UPDATE change_log_head SET seq = seq - 1 WHERE id = 1")
        .unwrap();
    assert!(matches!(
        f.records.snapshot(),
        Err(Error::ChainBroken { .. })
    ));
}

/// Revision 1 item 8 (test 8): a record deleted after the snapshot is still listed and still reads
/// in it.
#[test]
fn a_record_deleted_after_the_snapshot_is_still_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let saved = save(&f.records, CONTENT);
    let snapshot = f.records.snapshot().unwrap();
    f.records.delete(saved.id, vec![]).unwrap();
    assert_eq!(f.records.read(saved.id), Err(Error::NotFound));
    assert_eq!(snapshot.list(None), std::slice::from_ref(&saved));
    assert_eq!(snapshot.read(saved.id).unwrap().content, CONTENT);
}

/// Revision 1 item 3 (D101-A, FR-010): a delete while a snapshot holds the log open cannot fold
/// the log in, so the checkpoint is owed; closing the snapshot retries it and the log is emptied.
#[test]
fn a_delete_during_a_snapshot_is_folded_in_when_the_snapshot_closes() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let saved = save(&f.records, CONTENT);
    let failed = f.records.checkpoints_failed();
    let snapshot = f.records.snapshot().unwrap();
    f.records.delete(saved.id, vec![]).unwrap();
    assert_eq!(
        f.records.checkpoints_failed(),
        failed + 1,
        "the open snapshot held it up"
    );
    assert!(wal_len(dir.path()) > 0);
    drop(snapshot);
    assert_eq!(
        f.records.checkpoints_failed(),
        failed + 1,
        "the retry on close succeeded"
    );
    assert_eq!(
        wal_len(dir.path()),
        0,
        "the log was folded in and truncated"
    );
}

/// A record store made without a snapshot source refuses to take one.
#[test]
fn a_record_store_without_a_source_refuses_a_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(support::clock());
    let data_key = DataKey::from_bytes(rand::random());
    let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
    let records = Records::new(
        store,
        data_key.record_wrap_subkey().unwrap(),
        clock as Arc<dyn Clock>,
        Access::ReadWrite,
    )
    .unwrap();
    assert!(matches!(
        records.snapshot(),
        Err(Error::StoreFailed { cause: Cause::None })
    ));
}

/// D152 B (owner: "A silent skip hides data loss and that is NOT ok"; break: `list_in` lists
/// keyless rows again): a record whose key alone was destroyed (D55-A) is damage. It is left out and
/// counted, so a backup refuses with it in the count (D145-C), and never reported as a destroyed key
/// to be skipped. It still reads as `Unreadable`, as `ports.md` and `delete.rs` say. This replaces
/// D147's skip on purpose.
#[test]
fn a_destroyed_key_is_damage_not_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let kept = save(&f.records, CONTENT);
    let destroyed = save(&f.records, CONTENT);
    f.records.destroy_record_key(destroyed.id).unwrap();
    let snapshot = f.records.snapshot().unwrap();
    assert!(snapshot.key_destroyed().is_empty());
    assert_eq!(snapshot.left_out(), 1);
    assert_eq!(snapshot.list(None).len(), 1);
    assert_eq!(
        snapshot.read(destroyed.id),
        Err(Error::Unreadable { id: destroyed.id })
    );
    assert_eq!(snapshot.read(kept.id).unwrap().content, CONTENT);
}

/// D147, break K2: a key row that is there but damaged (cut to 47 bytes) is not "destroyed". The
/// record is unreadable, so the backup still refuses it (D145-C).
#[test]
fn a_damaged_key_is_not_reported_as_destroyed() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let damaged = save(&f.records, CONTENT);
    support::keyed(dir.path(), &f.data_key)
        .execute(
            "UPDATE record_keys SET wrapped_key = substr(wrapped_key, 1, 47) WHERE record_id = ?1",
            params![damaged.id.to_string()],
        )
        .unwrap();
    let snapshot = f.records.snapshot().unwrap();
    assert!(snapshot.key_destroyed().is_empty());
    assert_eq!(
        snapshot.read(damaged.id),
        Err(Error::Unreadable { id: damaged.id })
    );
}

/// One row of the classification table: how a saved record is damaged, and what the snapshot and
/// the writer must then say about it.
struct Case {
    name: &'static str,
    damage: &'static [&'static str],
    left_out: u64,
    listed: usize,
    key_destroyed: usize,
    refusal_count: u64,
}

const MALFORMED_ID: &str = "UPDATE records SET id = 'not-a-record-id' WHERE id = ?1";
const MALFORMED_KEY_ID: &str =
    "UPDATE record_keys SET record_id = 'not-a-record-id' WHERE record_id = ?1";
const BAD_ENVELOPE: &str = "UPDATE records SET authority = 'full' WHERE id = ?1";
const MISSING_KEY: &str = "DELETE FROM record_keys WHERE record_id = ?1";
const DAMAGED_KEY: &str =
    "UPDATE record_keys SET wrapped_key = substr(wrapped_key, 1, 47) WHERE record_id = ?1";

/// D147, D51-C; Codex P2 and the root-cause review on #134 (break: classify destroyed keys by a
/// separate query over all rows, and "bad envelope + missing key" fails). One classification:
/// every row is listed or left out, never both; `key_destroyed` is a subset of the listed rows;
/// and the count the writer refuses with (`left_out` plus listed, not-destroyed records whose read
/// fails) names each damaged record once.
#[test]
fn every_corruption_is_classified_once() {
    let cases = [
        Case {
            name: "clean",
            damage: &[],
            left_out: 0,
            listed: 1,
            key_destroyed: 0,
            refusal_count: 0,
        },
        Case {
            name: "malformed id",
            damage: &[MALFORMED_KEY_ID, MALFORMED_ID],
            left_out: 1,
            listed: 0,
            key_destroyed: 0,
            refusal_count: 1,
        },
        Case {
            name: "bad envelope",
            damage: &[BAD_ENVELOPE],
            left_out: 1,
            listed: 0,
            key_destroyed: 0,
            refusal_count: 1,
        },
        // D152 B: a missing key row is damage, left out and counted, no longer a skipped "destroyed"
        // key (D147).
        Case {
            name: "missing key row",
            damage: &[MISSING_KEY],
            left_out: 1,
            listed: 0,
            key_destroyed: 0,
            refusal_count: 1,
        },
        Case {
            name: "damaged key",
            damage: &[DAMAGED_KEY],
            left_out: 0,
            listed: 1,
            key_destroyed: 0,
            refusal_count: 1,
        },
        Case {
            name: "malformed id + missing key (Codex P2)",
            damage: &[MISSING_KEY, MALFORMED_ID],
            left_out: 1,
            listed: 0,
            key_destroyed: 0,
            refusal_count: 1,
        },
        Case {
            name: "bad envelope + missing key",
            damage: &[BAD_ENVELOPE, MISSING_KEY],
            left_out: 1,
            listed: 0,
            key_destroyed: 0,
            refusal_count: 1,
        },
        Case {
            name: "bad envelope + damaged key",
            damage: &[BAD_ENVELOPE, DAMAGED_KEY],
            left_out: 1,
            listed: 0,
            key_destroyed: 0,
            refusal_count: 1,
        },
    ];
    for case in cases {
        let dir = tempfile::tempdir().unwrap();
        let f = fixture(dir.path());
        let saved = save(&f.records, CONTENT);
        let conn = support::keyed(dir.path(), &f.data_key);
        // The damage stands for an edit outside Meep, which no foreign key stops.
        conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
        for statement in case.damage {
            conn.execute(statement, params![saved.id.to_string()])
                .unwrap();
        }
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM records", [], |r| r.get(0))
            .unwrap();
        let snapshot = f.records.snapshot().unwrap();
        let listed = snapshot.list(None);
        let destroyed = snapshot.key_destroyed();
        let failing = listed
            .iter()
            .filter(|e| !destroyed.contains(&e.id) && snapshot.read(e.id).is_err())
            .count() as u64;
        let name = case.name;
        assert_eq!(snapshot.left_out(), case.left_out, "{name}: left_out");
        assert_eq!(listed.len(), case.listed, "{name}: listed");
        assert_eq!(destroyed.len(), case.key_destroyed, "{name}: key_destroyed");
        assert_eq!(
            snapshot.left_out() + failing,
            case.refusal_count,
            "{name}: refusal count"
        );
        // The invariant: listed and left out partition the rows; destroyed keys are listed.
        assert_eq!(
            listed.len() as u64 + snapshot.left_out(),
            rows as u64,
            "{name}: partition"
        );
        assert!(
            destroyed
                .iter()
                .all(|id| listed.iter().any(|e| e.id == *id)),
            "{name}: subset"
        );
    }
}

/// Per record: each change's seq and the content after it (`None` once deleted).
type History = std::collections::BTreeMap<meep_core::ids::RecordId, Vec<(u64, Option<Vec<u8>>)>>;

/// The newest change-log seq.
fn log_seq(records: &Records) -> u64 {
    records.read_log(0..u64::MAX).last().unwrap().seq
}

/// T085 (FR-041, FR-042), by seq only (WDP-7b 7b2c Revision 1, item 6): replaying every change
/// whose seq is at or before the snapshot's head gives exactly what the snapshot lists and reads.
/// No clock value is used: `backwards` steps the clock back between operations, and the result is
/// the same.
fn the_snapshot_is_the_log_replayed_to_its_head(backwards: bool) {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    // Per record: its history as (seq of the change, content after it, or None once deleted).
    let mut history: History = std::collections::BTreeMap::new();
    let step = |f: &Fixture| {
        if backwards {
            let earlier = f.clock.now() - time::Duration::hours(1);
            f.clock.set(earlier);
        }
    };
    // A record saved and deleted before the snapshot is not in it (review N4).
    let gone = save(&f.records, b"gone");
    history
        .entry(gone.id)
        .or_default()
        .push((log_seq(&f.records), Some(b"gone".to_vec())));
    f.records.delete(gone.id, vec![]).unwrap();
    history
        .entry(gone.id)
        .or_default()
        .push((log_seq(&f.records), None));
    step(&f);
    let a = save(&f.records, b"a1");
    history
        .entry(a.id)
        .or_default()
        .push((log_seq(&f.records), Some(b"a1".to_vec())));
    step(&f);
    let b = save(&f.records, b"b1");
    history
        .entry(b.id)
        .or_default()
        .push((log_seq(&f.records), Some(b"b1".to_vec())));
    step(&f);
    let a2 = f
        .records
        .update(a.id, a.updated_at, b"a2".to_vec(), vec![])
        .unwrap();
    history
        .entry(a.id)
        .or_default()
        .push((log_seq(&f.records), Some(b"a2".to_vec())));

    let snapshot = f.records.snapshot().unwrap();
    let head = snapshot.log_head().unwrap().seq;
    assert_eq!(head, log_seq(&f.records));

    step(&f);
    let c = save(&f.records, b"c1");
    history
        .entry(c.id)
        .or_default()
        .push((log_seq(&f.records), Some(b"c1".to_vec())));
    step(&f);
    f.records
        .update(a.id, a2.updated_at, b"a3".to_vec(), vec![])
        .unwrap();
    history
        .entry(a.id)
        .or_default()
        .push((log_seq(&f.records), Some(b"a3".to_vec())));
    step(&f);
    f.records.delete(b.id, vec![]).unwrap();
    history
        .entry(b.id)
        .or_default()
        .push((log_seq(&f.records), None));

    // The expected view: each record's last change at or before the head.
    let mut expected = std::collections::BTreeMap::new();
    for (id, changes) in &history {
        if let Some((_, Some(content))) = changes.iter().rfind(|(seq, _)| *seq <= head) {
            expected.insert(*id, content.clone());
        }
    }
    let listed: std::collections::BTreeMap<_, _> = snapshot
        .list(None)
        .iter()
        .map(|e| (e.id, snapshot.read(e.id).unwrap().content))
        .collect();
    assert_eq!(listed, expected, "backwards clock: {backwards}");
    assert_eq!(snapshot.log_head().unwrap().seq, head);
}

#[test]
fn the_snapshot_is_the_log_replayed_to_its_head_by_seq() {
    the_snapshot_is_the_log_replayed_to_its_head(false);
}

#[test]
fn the_snapshot_is_the_log_replayed_to_its_head_with_the_clock_stepped_back() {
    the_snapshot_is_the_log_replayed_to_its_head(true);
}

fn batch(f: &Fixture, texts: &[&str]) -> Vec<Envelope> {
    f.records
        .apply(
            texts
                .iter()
                .map(|t| Change::Save {
                    address: NOTES.to_string(),
                    content: t.as_bytes().to_vec(),
                    provenance: Provenance::Entered,
                    events: vec![],
                })
                .collect(),
        )
        .unwrap()
}

/// T085, FR-018 (Revision 1, item 7): a batch committed before the snapshot is wholly in it, and
/// one committed while it is open is wholly out of it, with the snapshot's head unchanged. This
/// proves the commit boundary; WAL gives the mid-batch guarantee. Break: a snapshot read outside
/// its pinned transaction makes "wholly out" fail.
#[test]
fn a_batch_is_wholly_in_or_wholly_out_of_a_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let f = fixture(dir.path());
    let before = batch(&f, &["one", "two", "three"]);
    let snapshot = f.records.snapshot().unwrap();
    let head = snapshot.log_head();
    let during = batch(&f, &["four", "five", "six"]);
    let listed: Vec<_> = snapshot.list(None).iter().map(|e| e.id).collect();
    for e in &before {
        assert!(
            listed.contains(&e.id),
            "a batch before the snapshot is wholly in"
        );
    }
    for e in &during {
        assert!(
            !listed.contains(&e.id),
            "a batch during the snapshot is wholly out"
        );
        assert_eq!(snapshot.read(e.id), Err(Error::NotFound));
    }
    assert_eq!(
        snapshot.log_head(),
        head,
        "a later commit does not move the head"
    );
}
