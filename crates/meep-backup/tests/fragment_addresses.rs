//! A fragment names every address it writes, and no two fragments name the same one (T154, FOUND-13): an owner
//! backup that a restore would refuse is refused when it is made, and a rescue backup, the owner's only copy,
//! is still written. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/rescue_source.rs"]
mod rescue_source;
mod support;

use meep_backup::{RescueOutcome, build_archive, write_rescue};
use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, FormatVersion, Problem, RestoreSink, Snapshot};
use meep_core::ids::RecordId;
use meep_core::log::DiagnosticCode;
use meep_core::testing::SampleFragment;
use rescue_source::Damaged;
use serde_json::Value;

/// A sample fragment under another id, naming `names` as its addresses.
struct Naming {
    inner: SampleFragment,
    id: &'static str,
    names: Vec<Address>,
}

impl BackupFragment for Naming {
    fn fragment_id(&self) -> &str {
        self.id
    }
    fn fragment_version(&self) -> FormatVersion {
        self.inner.fragment_version()
    }
    fn addresses(&self) -> Vec<Address> {
        self.names.clone()
    }
    fn record_count(&self, data: &Value) -> Option<u64> {
        self.inner.record_count(data)
    }
    fn record_ids(&self, data: &Value) -> Option<Vec<RecordId>> {
        self.inner.record_ids(data)
    }
    fn export(&self, snapshot: &dyn Snapshot) -> Result<Value, Error> {
        self.inner.export(snapshot)
    }
    fn schema(&self) -> Value {
        self.inner.schema()
    }
    fn readme_section(&self) -> String {
        self.inner.readme_section()
    }
    fn validate(&self, data: &Value) -> Vec<Problem> {
        self.inner.validate(data)
    }
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        self.inner.unknown_members(data)
    }
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        self.inner.apply(data, sink)
    }
}

fn address(text: &str) -> Address {
    Address::parse(text).unwrap()
}

fn notes_naming(names: Vec<Address>) -> Naming {
    Naming {
        inner: SampleFragment::notes(),
        id: "sample-notes",
        names,
    }
}

/// T154 (break: the address check left out of the collect): an owner backup holding a record at an address
/// no fragment names is refused when it is made, so it is never a backup that no restore would take.
#[test]
fn an_owner_backup_with_a_record_at_an_unnamed_address_is_refused() {
    let (store, _) = support::store(2);
    let notes = notes_naming(Vec::new());
    let tasks = SampleFragment::tasks();
    assert_eq!(
        build_archive(&store.snapshot(), &[&notes, &tasks], support::README),
        Err(Error::BackupBuildRefused)
    );
}

/// A fragment that names its address builds as before, whatever the case it names it in.
#[test]
fn a_named_address_builds_in_any_case() {
    let (store, _) = support::store(2);
    let notes = notes_naming(vec![address("ALPHA.meep.sample.notes.ITEM")]);
    let tasks = SampleFragment::tasks();
    assert!(build_archive(&store.snapshot(), &[&notes, &tasks], support::README).is_ok());
}

/// T154 (break: two fragments naming one address allowed): a restore registers every address once, so a list
/// of fragments that names one twice is refused when the backup is made, after the records are counted.
#[test]
fn two_fragments_naming_the_same_address_are_refused() {
    let (store, _) = support::store(1);
    let notes = notes_naming(vec![address(support::NOTES)]);
    let twin = Naming {
        inner: SampleFragment::tasks(),
        id: "sample-twin",
        names: vec![address("alpha.meep.sample.notes.item")],
    };
    assert_eq!(
        build_archive(&store.snapshot(), &[&notes, &twin], support::README),
        Err(Error::BackupBuildRefused)
    );
}

/// FR-030 (break: the address check applied to a rescue backup): a rescue backup keeps a record at an address no
/// fragment names. It is the owner's only copy, and a Meep that names the address can read it; refusing it
/// would lose every record. A restore of it is refused today and lists the record.
#[test]
fn a_rescue_backup_still_keeps_a_record_at_an_unnamed_address() {
    let dir = tempfile::tempdir().unwrap();
    let source = Damaged::with_notes(2);
    let notes = notes_naming(Vec::new());
    let tasks = SampleFragment::tasks();
    let made = write_rescue(&source, &[&notes, &tasks], &source.clock, dir.path()).unwrap();
    let RescueOutcome::Made(outcome) = made else {
        panic!("{made:?}");
    };
    assert_eq!(
        outcome.diagnostics,
        [DiagnosticCode::BACKUP_ADDRESS_UNNAMED]
    );
}

/// A rescue backup whose records are all at named addresses carries no such code.
#[test]
fn a_rescue_backup_at_named_addresses_carries_no_code() {
    let dir = tempfile::tempdir().unwrap();
    let source = Damaged::with_notes(2);
    let (notes, tasks) = support::fragments();
    let made = write_rescue(&source, &[&notes, &tasks], &source.clock, dir.path()).unwrap();
    let RescueOutcome::Made(outcome) = made else {
        panic!("{made:?}");
    };
    assert!(outcome.diagnostics.is_empty(), "{:?}", outcome.diagnostics);
}

/// T154 (break: the code worked out from the source's listing): a record at an unnamed address that the rescue
/// leaves out as unreadable is not in the file, so the file carries no code for it.
#[test]
fn an_unnamed_record_left_out_as_unreadable_gives_no_code() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = Damaged::with_notes(2);
    for id in source.ids() {
        source.inner.set_unreadable(id);
    }
    let notes = notes_naming(Vec::new());
    let tasks = SampleFragment::tasks();
    let made = write_rescue(&source, &[&notes, &tasks], &source.clock, dir.path()).unwrap();
    let RescueOutcome::Made(outcome) = made else {
        panic!("{made:?}");
    };
    assert!(outcome.diagnostics.is_empty(), "{:?}", outcome.diagnostics);
}
