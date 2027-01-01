//! A restore refuses a backup that holds a record at an address no feature registered, listing every such
//! record before anything is written, and a restored store says that no backup was made yet (spec 002
//! T154, T094, T097, T144; FOUND-13, FR-017, FR-044; owner answer 2026-12-31: "Refuse and list each").
//! Each store is made by using the product (`support::prepare_kit`). Synthetic values only.
//!
//! Needs the test-only `failpoints` feature. Every test takes one lock.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// A refusal hands back the opened store (W4), so its `Err` is large by design.
#![allow(clippy::result_large_err)]

#[path = "support/prepare_kit.rs"]
mod kit;

use kit::{Kit, Plenty};
use meep_backup::last_backup_message;
use meep_backup::restore_check::{Checked, restore_preview};
use meep_backup::restore_import::StreamingImport;
use meep_core::address::Address;
use meep_core::change_log::Registry;
use meep_core::clock::Clock;
use meep_core::errors::{AddressReason, Error};
use meep_core::fragment::{BackupFragment, Problem};
use meep_core::messages::MessageId;
use meep_core::ports::{BackupLedger, Provenance};
use meep_storage::records::Records;
use meep_storage::restore::{restore_commit, restore_prepare};
use std::io::Cursor;
use std::sync::{Mutex, MutexGuard, PoisonError};

const OTHER: &str = "Alpha.Meep.Sample.Notes.Other";
const SECOND: &str = "Alpha.Meep.Sample.Notes.Second";
const CODE: &str = "E-ADDRESS-UNREGISTERED";

/// One test at a time in this binary.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A backup, made by the product's builder, of a store that knows two more addresses than the live store
/// does and holds a note at each; and the live store, which holds data of its own.
fn unknown_addresses() -> (Kit, Records, Vec<u8>) {
    let source = Kit::new();
    let there = source.records();
    kit::seed(&there, &source.clock);
    for address in [OTHER, SECOND] {
        there
            .register_address(Address::parse(address).unwrap())
            .unwrap();
        kit::save(
            &there,
            address,
            "synthetic canary text",
            Provenance::Entered,
        );
    }
    let bytes = kit::backup(&there);
    let live = Kit::new();
    let records = live.records();
    kit::seed(&records, &live.clock);
    drop(records);
    let records = live.records();
    (live, records, bytes)
}

/// What the store that made the backup knows: the sample addresses and the two more.
fn source_registry() -> Registry {
    let mut registry = kit::registry();
    for address in [OTHER, SECOND] {
        registry
            .register_address(&Address::parse(address).unwrap())
            .unwrap();
    }
    registry
}

fn unregistered(address: &str) -> Problem {
    Problem {
        rule_id: CODE.to_string(),
        location: address.to_string(),
    }
}

/// T154, T094 (break: the preview never asks the registry): the preview of the live store lists both
/// records, each with its code and its address, and pins nothing, so a restore cannot start from it.
#[test]
fn the_preview_lists_every_record_at_an_unknown_address() {
    let _serial = serial();
    let (_live, records, bytes) = unknown_addresses();
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let registry = records.registry_copy().unwrap();
    let preview = records
        .read_live(|live| restore_preview(live, &mut Cursor::new(bytes), &fragments, &registry))
        .unwrap();
    let Checked::Refused(report) = &preview.checked else {
        panic!("the restore must be refused");
    };
    assert_eq!(
        report.groups,
        vec![(
            "sample-notes".to_string(),
            vec![unregistered(OTHER), unregistered(SECOND)]
        )]
    );
    assert_eq!(report.more, 0);
    let shown = format!("{:?}", report.message());
    assert!(!shown.contains("canary"), "{shown}");
    assert!(preview.pin.is_none());
}

/// T097 (break: a restore that goes on past an address the live store does not know): prepare, handed a pin
/// that a preview made with a registry that knew them gave, still refuses with the refusal's code, and the store folder
/// is byte for byte what it was, with nothing of the restore left and the keychain unchanged.
#[test]
fn prepare_refuses_and_the_store_is_byte_for_byte_the_same() {
    let _serial = serial();
    let (kit, records, bytes) = unknown_addresses();
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let known = source_registry();
    let pin = records
        .read_live(|live| {
            restore_preview(live, &mut Cursor::new(bytes.clone()), &fragments, &known)
        })
        .unwrap()
        .pin
        .expect("a preview that knows the addresses is ready");
    let live = kit::all(&records);
    let before = kit.listing();
    let mut source = Cursor::new(bytes);
    let mut import = StreamingImport::new(&mut source, &fragments);
    let refusal = restore_prepare(
        records,
        &kit.keys,
        &mut import,
        &pin,
        kit::replace_twice(&pin),
        kit.clock.clone(),
        &Plenty,
    )
    .expect_err("the restore is refused");
    assert_eq!(
        refusal.reason,
        Error::AddressInvalid {
            reason: AddressReason::Unregistered
        }
    );
    let open = refusal.reopened.expect("reopened").expect("opens again");
    let records = kit.records_of(open);
    assert_eq!(kit::all(&records), live, "the live store is unchanged");
    drop(records);
    assert_eq!(kit.listing_but_restored_keys(), before);
    assert!(kit.restore_names().is_empty(), "{:?}", kit.restore_names());
    assert_eq!(kit.keys.store_ids(), vec![kit.store_id()]);
}

/// T144, FR-044 (break: the backup's own ledger time carried over): a store that was restored says that no
/// backup was made yet, whatever the store it replaced and the backup it came from had recorded; the next
/// backup is the first.
#[test]
fn a_restored_store_says_no_backup_yet() {
    let _serial = serial();
    let kit = Kit::new();
    let records = kit.records();
    kit::seed(&records, &kit.clock);
    records.record_backup(kit.clock.now(), 4).unwrap();
    let before = last_backup_message(&records, kit.clock.as_ref()).unwrap();
    assert_eq!(before.id, MessageId::LastSuccessfulBackup);
    let bytes = kit::backup(&records);
    drop(records);
    let records = kit.records();
    let pin = kit::pin(&records, &bytes);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(bytes);
    let mut import = StreamingImport::new(&mut source, &fragments);
    let prepared = restore_prepare(
        records,
        &kit.keys,
        &mut import,
        &pin,
        kit::replace(),
        kit.clock.clone(),
        &Plenty,
    )
    .expect("prepared");
    let shown = prepared.recovery_key().printed();
    let confirmed = prepared
        .confirm_recovery_key(&shown)
        .expect("the key as shown");
    let restored = restore_commit(prepared, confirmed).expect("restored");
    let records = kit.records_of(restored.open.expect("the new store opens"));
    assert_eq!(records.last_successful_backup().unwrap(), None);
    let after = last_backup_message(&records, kit.clock.as_ref()).unwrap();
    assert_eq!(after.id, MessageId::LastSuccessfulBackupNone);
}

/// T154 (break: a known address refused): a good backup restores as before.
#[test]
fn a_good_backup_restores_as_before() {
    let _serial = serial();
    let kit = Kit::new();
    let records = kit.records();
    kit::seed(&records, &kit.clock);
    let expected = kit::all(&records);
    let bytes = kit::backup(&records);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let registry = records.registry_copy().unwrap();
    let preview = records
        .read_live(|live| {
            restore_preview(live, &mut Cursor::new(bytes.clone()), &fragments, &registry)
        })
        .unwrap();
    assert_eq!(preview.checked, Checked::Ready);
    let pin = preview.pin.expect("a ready backup");
    let mut source = Cursor::new(bytes);
    let mut import = StreamingImport::new(&mut source, &fragments);
    let prepared = restore_prepare(
        records,
        &kit.keys,
        &mut import,
        &pin,
        kit::replace(),
        kit.clock.clone(),
        &Plenty,
    )
    .expect("prepared");
    let shown = prepared.recovery_key().printed();
    let confirmed = prepared
        .confirm_recovery_key(&shown)
        .expect("the key as shown");
    let restored = restore_commit(prepared, confirmed).expect("restored");
    let records = kit.records_of(restored.open.expect("the new store opens"));
    assert_eq!(kit::all(&records), expected);
}
