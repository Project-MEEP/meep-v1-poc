//! A restore asks the address registry about every record before anything is written, and lists each
//! record it refuses with the diagnostic code, beside every other problem (spec 002 T154, T094, T097;
//! FOUND-13, FR-017; owner answer 2026-12-31: a backup with a record of a kind this Meep does not know is
//! "Refuse and list each"). Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_backup::build_archive;
use meep_backup::restore_check::{
    Checked, LOCATION_LIMIT, PROBLEM_LIMIT, ProblemReport, check_backup, restore_preview,
};
use meep_core::address::Address;
use meep_core::errors::{AddressReason, Error};
use meep_core::fragment::{BackupFragment, FormatVersion, Problem, RestoreSink, Snapshot};
use meep_core::ports::ChangeLog;
use meep_core::testing::{FakeStore, SampleFragment};
use serde_json::Value;
use std::io::Cursor;

const OTHER: &str = "Alpha.Meep.Sample.Notes.Other";
const SECOND: &str = "Alpha.Meep.Sample.Notes.Second";
const CODE: &str = "E-ADDRESS-UNREGISTERED";

/// The tasks fragment with one problem of its own rule, as a feature's own check would find, or whose `apply`
/// fails on data that passed `validate`.
struct Wrapped {
    inner: SampleFragment,
    own_problem: bool,
    apply_fails: bool,
}

impl BackupFragment for Wrapped {
    fn fragment_id(&self) -> &str {
        self.inner.fragment_id()
    }
    fn fragment_version(&self) -> FormatVersion {
        self.inner.fragment_version()
    }
    fn record_count(&self, data: &Value) -> Option<u64> {
        self.inner.record_count(data)
    }
    fn record_ids(&self, data: &Value) -> Option<Vec<meep_core::ids::RecordId>> {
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
        if !self.own_problem {
            return self.inner.validate(data);
        }
        vec![Problem {
            rule_id: "SAMPLE-09".to_string(),
            location: "records[0]".to_string(),
        }]
    }
    fn unknown_members(&self, data: &Value) -> Vec<Problem> {
        self.inner.unknown_members(data)
    }
    fn apply(&self, data: &Value, sink: &dyn RestoreSink) -> Result<(), Error> {
        self.inner.apply(data, sink)?;
        if self.apply_fails {
            return Err(Error::BackupDamaged);
        }
        Ok(())
    }
}

/// A store that knows `extra` besides the sample addresses, with a note at each of them.
fn store_with(extra: &[&str]) -> FakeStore {
    let (store, _) = support::store(1);
    for address in extra {
        store
            .register_address(Address::parse(address).unwrap())
            .unwrap();
        support::save(&store, address, "synthetic canary text");
    }
    store
}

fn archive_of(store: &FakeStore, fragments: &[&dyn BackupFragment]) -> Vec<u8> {
    build_archive(&store.snapshot(), fragments, support::README).unwrap()
}

fn refused(report: Result<Checked, Error>) -> ProblemReport {
    match report {
        Ok(Checked::Refused(report)) => report,
        other => panic!("the restore must be refused: {other:?}"),
    }
}

fn unregistered(address: &str) -> Problem {
    Problem {
        rule_id: CODE.to_string(),
        location: address.to_string(),
    }
}

/// T154, T094 (break: the check stops at the first, or skips a fragment): two records at unknown addresses
/// and one that breaks a feature's own rule are all listed, each with its code, in manifest order.
#[test]
fn every_unknown_address_and_every_rule_problem_is_listed() {
    let store = store_with(&[OTHER, SECOND]);
    let notes = SampleFragment::notes();
    let tasks = Wrapped {
        inner: SampleFragment::tasks(),
        own_problem: true,
        apply_fails: false,
    };
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive_of(&store, &fragments);
    let report = refused(check_backup(
        &mut Cursor::new(bytes),
        &fragments,
        &support::registry(),
    ));
    assert_eq!(
        report.groups,
        vec![
            (
                "sample-notes".to_string(),
                vec![unregistered(OTHER), unregistered(SECOND)]
            ),
            (
                "sample-tasks".to_string(),
                vec![Problem {
                    rule_id: "SAMPLE-09".to_string(),
                    location: "records[0]".to_string(),
                }]
            ),
        ]
    );
    assert_eq!(report.more, 0);
    assert_eq!(report.total(), 3);
}

/// The code listed is the one the diagnostic-codes contract names for a refused address.
#[test]
fn the_code_is_the_refusals_own() {
    let refusal = Error::AddressInvalid {
        reason: AddressReason::Unregistered,
    };
    assert_eq!(refusal.diagnostic_code(), CODE);
}

/// T154 (break: the registry asked of the preview never): the preview refuses too, and pins nothing, so
/// prepare has nothing to start from.
#[test]
fn the_preview_refuses_and_pins_nothing() {
    let store = store_with(&[OTHER]);
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive_of(&store, &fragments);
    let preview = restore_preview(
        &store.snapshot(),
        &mut Cursor::new(bytes),
        &fragments,
        &support::registry(),
    )
    .unwrap();
    let report = refused(Ok(preview.checked.clone()));
    assert_eq!(report.groups[0].1, vec![unregistered(OTHER)]);
    assert!(preview.pin.is_none());
    assert!(preview.history.is_none());
}

/// FR-017 (break: a value put into the list): the listing holds the address and the code, never what a
/// record holds, in its groups and in the owner's message.
#[test]
fn the_listing_never_holds_a_records_value() {
    let store = store_with(&[OTHER, SECOND]);
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive_of(&store, &fragments);
    let report = refused(check_backup(
        &mut Cursor::new(bytes),
        &fragments,
        &support::registry(),
    ));
    let shown = format!("{report:?} {:?}", report.message());
    assert!(!shown.contains("canary"), "{shown}");
    assert!(shown.contains(CODE));
    assert!(shown.contains(OTHER));
}

/// T154, FR-017 (break: the limit not applied to addresses): a backup of very many records at unknown
/// addresses lists `PROBLEM_LIMIT` and counts the rest, and every one is counted.
#[test]
fn a_hostile_backup_is_listed_up_to_the_limit_and_counted() {
    let store = store_with(&[OTHER]);
    let many = PROBLEM_LIMIT * 3;
    for i in 1..many {
        support::save(&store, OTHER, &format!("synthetic canary {i}"));
    }
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive_of(&store, &fragments);
    let report = refused(check_backup(
        &mut Cursor::new(bytes),
        &fragments,
        &support::registry(),
    ));
    let listed: usize = report.groups.iter().map(|(_, p)| p.len()).sum();
    assert_eq!(listed, PROBLEM_LIMIT);
    assert_eq!(report.total(), u64::try_from(many).unwrap());
    assert!(
        report.message().args[0]
            .1
            .ends_with(&format!("; +{}", many - PROBLEM_LIMIT))
    );
}

/// T154 (break: a known address refused): a good backup, every address registered, is ready, as before.
#[test]
fn a_good_backup_is_ready() {
    let store = store_with(&[OTHER]);
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive_of(&store, &fragments);
    let mut known = support::registry();
    known
        .register_address(&Address::parse(OTHER).unwrap())
        .unwrap();
    assert_eq!(
        check_backup(&mut Cursor::new(bytes), &fragments, &known),
        Ok(Checked::Ready)
    );
}

/// FOUND-13 (break: the registry compared with case): an address differing only in letter case is known.
#[test]
fn the_address_is_compared_ignoring_letter_case() {
    let store = store_with(&[OTHER]);
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive_of(&store, &fragments);
    let mut known = support::registry();
    known
        .register_address(&Address::parse(&OTHER.to_ascii_uppercase()).unwrap())
        .unwrap();
    assert_eq!(
        check_backup(&mut Cursor::new(bytes), &fragments, &known),
        Ok(Checked::Ready)
    );
}

/// T154 (break: the error of `apply` dropped): data that passed `validate` and whose `apply` fails is that
/// error, never a backup that reads as ready or as refused for other reasons.
#[test]
fn an_apply_that_fails_on_valid_data_is_its_error() {
    let store = store_with(&[OTHER]);
    let notes = Wrapped {
        inner: SampleFragment::notes(),
        own_problem: false,
        apply_fails: true,
    };
    let tasks = SampleFragment::tasks();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive_of(&store, &fragments);
    assert_eq!(
        check_backup(&mut Cursor::new(bytes), &fragments, &support::registry()),
        Err(Error::BackupDamaged)
    );
}

/// FR-017 (break: the address put whole into the list): an address has no length limit of its own, so a very
/// long one is listed as a bounded beginning, marked as cut, in the group and in the owner's message.
#[test]
fn a_very_long_address_is_cut_in_the_listing() {
    let long = format!("Alpha.Meep.Sample.Notes.{}", "a".repeat(10_000));
    let store = store_with(&[&long]);
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive_of(&store, &fragments);
    let report = refused(check_backup(
        &mut Cursor::new(bytes),
        &fragments,
        &support::registry(),
    ));
    let listed = &report.groups[0].1[0];
    assert_eq!(listed.rule_id, CODE);
    assert!(listed.location.starts_with("Alpha.Meep.Sample.Notes.aaa"));
    assert!(listed.location.ends_with("..."), "{}", listed.location);
    assert_eq!(listed.location.chars().count(), LOCATION_LIMIT + 3);
    let message = report.message().args[0].1.clone();
    assert!(message.len() < 1000, "{}", message.len());
}

/// A short address is listed whole, not marked as cut.
#[test]
fn a_short_address_is_listed_whole() {
    let store = store_with(&[OTHER]);
    let (notes, tasks) = support::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let bytes = archive_of(&store, &fragments);
    let report = refused(check_backup(
        &mut Cursor::new(bytes),
        &fragments,
        &support::registry(),
    ));
    assert_eq!(report.groups[0].1, vec![unregistered(OTHER)]);
}
