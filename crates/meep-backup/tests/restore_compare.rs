//! Build criterion R7 (WDP-7c, XDL11; FR-018, SC-004, DL20): a restore's staged store, read back and
//! re-exported, is compared record by record and by count with what the backup handed the restore, and
//! any difference refuses it with the number of record ids that differ (directive 7c2b-R7, S1.1).
//!
//! The fixture: a fake store with three sample notes and one task, made by using it, exported by the two
//! sample fragments as a backup holds them. That data is applied through a `PrintingSink` into a second,
//! empty fake store of the backup's account (the staged store's fake, R7 Q1). A difference is made by a
//! tampering sink placed inside the printing sink, so view A is printed from the untampered record, as a
//! real sink bug would leave it. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_backup::restore_compare::{PrintingSink, Prints, compare_staged};
use meep_core::address::Address;
use meep_core::clock::FixedClock;
use meep_core::envelope::Provenance;
use meep_core::errors::{Cause, Error};
use meep_core::fragment::{
    BackupFragment, FormatVersion, Problem, RestoreSink, RestoredRecord, Snapshot,
};
use meep_core::ids::{AccountId, RecordId};
use meep_core::ports::{ChangeLog, RecordStore};
use meep_core::testing::{FakeRestoreSink, FakeStore, SampleFragment};
use serde_json::Value;
use std::cell::Cell;
use std::sync::Arc;
use time::Duration;

/// An address under the notes prefix that is not the fixture's, for a moved record.
const OTHER_NOTE: &str = "Alpha.Meep.Sample.Notes.Moved";
/// An address no fragment exports.
const OTHER: &str = "Alpha.Meep.Sample.Other.Item";

struct Fixture {
    account: AccountId,
    notes: SampleFragment,
    tasks: SampleFragment,
    /// Each fragment's data as the backup holds it.
    data: Vec<Value>,
    clock: Arc<FixedClock>,
}

/// Three notes and one task, made by using the fake store, and their exported data.
fn fixture() -> Fixture {
    let (source, clock) = support::store(3);
    support::save(&source, support::TASKS, "synthetic task");
    let (notes, tasks) = support::fragments();
    let snapshot = source.snapshot();
    let data = vec![
        notes.export(&snapshot).unwrap(),
        tasks.export(&snapshot).unwrap(),
    ];
    Fixture {
        account: source.account_id(),
        notes,
        tasks,
        data,
        clock,
    }
}

impl Fixture {
    fn fragments(&self) -> [&dyn BackupFragment; 2] {
        [&self.notes, &self.tasks]
    }

    /// An empty staged store of the backup's account, with the sample addresses and `OTHER` registered.
    fn staged(&self) -> FakeStore {
        let staged = FakeStore::with_account(self.clock.clone(), self.account);
        for address in [support::NOTES, support::TASKS, OTHER, OTHER_NOTE] {
            staged
                .register_address(Address::parse(address).unwrap())
                .unwrap();
        }
        staged
    }

    /// Apply the backup's data through a printing sink wrapping `sink`: view A.
    fn apply(&self, sink: &dyn RestoreSink) -> Prints {
        let printing = PrintingSink::wrapping(sink);
        for (fragment, data) in self.fragments().iter().zip(&self.data) {
            fragment.apply(data, &printing).unwrap();
        }
        printing.into_prints()
    }

    /// Compare `staged` with `expected`, through the sample fragments.
    fn compare(&self, staged: &dyn Snapshot, expected: &Prints) -> Result<(), Error> {
        compare_staged(staged, &self.fragments(), expected, self.account)
    }
}

/// What a tampering sink changes, once, in the first note it is given.
#[derive(Clone, Copy)]
enum Change {
    UpdatedTime,
    CreatedTime,
    Provenance,
    Content,
    Address,
    Dropped,
    BothTimes,
}

/// A sink bug: the first note is stored changed (or not at all); everything else as given.
struct Tamper<'a> {
    inner: &'a FakeStore,
    change: Change,
    done: Cell<bool>,
}

impl<'a> Tamper<'a> {
    fn new(inner: &'a FakeStore, change: Change) -> Tamper<'a> {
        Tamper {
            inner,
            change,
            done: Cell::new(false),
        }
    }
}

impl RestoreSink for Tamper<'_> {
    fn restore(&self, mut record: RestoredRecord) -> Result<(), Error> {
        let note = record.address.as_str() == support::NOTES;
        if !note || self.done.replace(true) {
            return self.inner.restore(record);
        }
        match self.change {
            Change::UpdatedTime => record.updated_at += Duration::SECOND,
            Change::CreatedTime => record.created_at -= Duration::SECOND,
            Change::Provenance => record.provenance = Provenance::Restored,
            Change::Content => record.content.push(b'!'),
            Change::Address => record.address = Address::parse(OTHER_NOTE).unwrap(),
            Change::Dropped => return Ok(()),
            Change::BothTimes => {
                record.created_at -= Duration::SECOND;
                record.updated_at += Duration::SECOND;
            }
        }
        self.inner.restore(record)
    }
}

/// The count of ids that differ when the first note is stored with `change`.
fn tampered(change: Change) -> Result<(), Error> {
    let fx = fixture();
    let staged = fx.staged();
    let expected = fx.apply(&Tamper::new(&staged, change));
    assert_eq!(
        expected.len(),
        4,
        "view A is printed from the backup's records"
    );
    fx.compare(&staged.snapshot(), &expected)
}

/// R7 (control): an exact restore compares equal; A holds all four records, and so does the store.
#[test]
fn an_exact_restore_compares_equal() {
    let fx = fixture();
    let staged = fx.staged();
    let expected = fx.apply(&staged);
    assert_eq!(expected.len(), 4);
    assert_eq!(staged.list(None).len(), 4);
    assert_eq!(fx.compare(&staged.snapshot(), &expected), Ok(()));
}

/// R7, DL20 (break V1: `updated_at` left out of both prints): a record stored one second later refuses.
#[test]
fn a_changed_updated_time_refuses() {
    assert_eq!(
        tampered(Change::UpdatedTime),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

/// R7, DL20 (break V2: `created_at` left out of both prints).
#[test]
fn a_changed_created_time_refuses() {
    assert_eq!(
        tampered(Change::CreatedTime),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

/// D154 a (break V3: provenance left out of both prints): provenance is kept as exported.
#[test]
fn a_changed_provenance_refuses() {
    assert_eq!(
        tampered(Change::Provenance),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

/// R7 (break V4: the content hash left out of both prints): one byte more refuses.
#[test]
fn a_changed_content_refuses() {
    assert_eq!(
        tampered(Change::Content),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

/// R7 (break V5: the address left out of both prints): a note moved to another note address refuses.
#[test]
fn a_changed_address_refuses() {
    assert_eq!(
        tampered(Change::Address),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

/// R7, D152 (break V6: a record missing from a view not counted): a record the sink accepted but did
/// not store is missing from the store and the re-export.
#[test]
fn a_record_the_sink_dropped_refuses() {
    assert_eq!(
        tampered(Change::Dropped),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

/// R7 (break V7: the stored view not compared): a record the staged store holds that no fragment
/// exports is seen only in the stored view.
#[test]
fn a_record_only_the_staged_store_holds_refuses() {
    let fx = fixture();
    let staged = fx.staged();
    let expected = fx.apply(&staged);
    support::save(&staged, OTHER, "synthetic stray");
    assert_eq!(
        fx.compare(&staged.snapshot(), &expected),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

/// A sample fragment whose export leaves out its first record, while its count and ids agree with what
/// it exported: an export asymmetry only the re-exported view shows.
struct DropsFirst(SampleFragment);

impl BackupFragment for DropsFirst {
    fn fragment_id(&self) -> &str {
        self.0.fragment_id()
    }
    fn fragment_version(&self) -> FormatVersion {
        self.0.fragment_version()
    }
    fn addresses(&self) -> Vec<meep_core::address::Address> {
        self.0.addresses()
    }
    fn record_count(&self, data: &Value) -> Option<u64> {
        self.0.record_count(data)
    }
    fn record_ids(&self, data: &Value) -> Option<Vec<RecordId>> {
        self.0.record_ids(data)
    }
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
        let mut data = self.0.export(snapshot)?;
        data["records"].as_array_mut().unwrap().remove(0);
        Ok(data)
    }
    fn schema(&self) -> Value {
        self.0.schema()
    }
    fn readme_section(&self) -> String {
        self.0.readme_section()
    }
    fn validate(&self, data: &Value) -> Vec<Problem> {
        self.0.validate(data)
    }
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        self.0.unknown_members(data)
    }
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        self.0.apply(data, sink)
    }
}

/// R7, FR-018 (break V8: the re-exported view not compared): an export that drops a record.
#[test]
fn an_export_that_drops_a_record_refuses() {
    let fx = fixture();
    let staged = fx.staged();
    let expected = fx.apply(&staged);
    let notes = DropsFirst(SampleFragment::notes());
    let fragments: [&dyn BackupFragment; 2] = [&notes, &fx.tasks];
    assert_eq!(
        compare_staged(&staged.snapshot(), &fragments, &expected, fx.account),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

/// R9, FR-032 (break V9: the account not checked): a staged record of another account refuses.
#[test]
fn a_staged_record_of_another_account_refuses() {
    let fx = fixture();
    let staged = fx.staged();
    let expected = fx.apply(&staged);
    let mut snapshot = staged.snapshot();
    let id = *expected.keys().next().unwrap();
    snapshot.set_account_of(id, AccountId::new());
    assert_eq!(
        fx.compare(&snapshot, &expected),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

/// D152 (break V10: the snapshot's left-out rows not counted): a staged row that does not read is
/// damage, never a silent skip.
#[test]
fn a_staged_store_that_left_a_record_out_refuses() {
    let fx = fixture();
    let staged = fx.staged();
    let expected = fx.apply(&staged);
    let mut snapshot = staged.snapshot();
    snapshot.set_left_out(1);
    assert_eq!(
        fx.compare(&snapshot, &expected),
        Err(Error::RestoreMismatch { count: 1 })
    );
}

fn note(id: RecordId) -> RestoredRecord {
    RestoredRecord {
        id,
        address: Address::parse(support::NOTES).unwrap(),
        provenance: Provenance::Entered,
        created_at: support::taken_at(),
        updated_at: support::taken_at(),
        content: b"synthetic note".to_vec(),
    }
}

/// An inner sink that takes every record, a repeated id included, and counts them: the printing sink's
/// own refusal is the only one there is.
#[derive(Default)]
struct TakesAll {
    taken: Cell<usize>,
}

impl RestoreSink for TakesAll {
    fn restore(&self, _: RestoredRecord) -> Result<(), Error> {
        self.taken.set(self.taken.get() + 1);
        Ok(())
    }
}

/// D154 a (break V11: a repeated id let through): the printing sink refuses an id it has printed, even
/// over an inner sink that would take it; A keeps one print, and the inner sink saw the record once.
#[test]
fn the_printing_sink_refuses_an_id_twice() {
    let inner = TakesAll::default();
    let printing = PrintingSink::wrapping(&inner);
    let id = RecordId::new();
    assert_eq!(printing.restore(note(id)), Ok(()));
    assert_eq!(printing.restore(note(id)), Err(Error::BackupDamaged));
    assert_eq!(inner.taken.get(), 1);
    assert_eq!(printing.into_prints().len(), 1);

    // With a sink that refuses a repeat itself, as the staged store's does, the result is the same.
    let fake = FakeRestoreSink::new();
    let printing = PrintingSink::wrapping(&fake);
    assert_eq!(printing.restore(note(id)), Ok(()));
    assert_eq!(printing.restore(note(id)), Err(Error::BackupDamaged));
    assert_eq!(fake.records().len(), 1);
}

/// A sink that refuses every record, as a failing write does.
struct Refuses;

impl RestoreSink for Refuses {
    fn restore(&self, _: RestoredRecord) -> Result<(), Error> {
        Err(Error::StoreFailed { cause: Cause::None })
    }
}

/// R7 (break V12: the inner sink's refusal ignored): a record is printed only once the inner sink
/// accepted it, and its refusal is returned.
#[test]
fn the_printing_sink_prints_only_what_the_inner_sink_accepted() {
    let printing = PrintingSink::wrapping(&Refuses);
    assert_eq!(
        printing.restore(note(RecordId::new())),
        Err(Error::StoreFailed { cause: Cause::None })
    );
    assert!(printing.into_prints().is_empty());
}

/// R7 Q4 (break V13: differences counted per view, not per id): one record wrong in both times, seen in
/// the stored and the re-exported view, counts once.
#[test]
fn two_differences_in_one_record_count_once() {
    assert_eq!(
        tampered(Change::BothTimes),
        Err(Error::RestoreMismatch { count: 1 })
    );
}
