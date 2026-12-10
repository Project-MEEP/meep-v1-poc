//! D165 (Confirmed), the restore's half: the new recovery key, shown once (D155 a), must be typed back
//! before commit (directive 7c2b, 7c2b2; EXE's reading Q4). A mismatch names the first group that
//! differs (WCAG 2.2 SC 3.3.8, D170 B8); a key pasted with its separators is accepted; and a
//! confirmation belongs to one prepared restore only (Q6). Each restore is prepared on the product's own
//! stack (`support::prepare_kit`). Needs the test-only `failpoints` feature. Synthetic values only.
#![cfg(feature = "failpoints")]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/prepare_kit.rs"]
mod kit;

use kit::{Kit, Plenty};
use meep_backup::restore_import::StreamingImport;
use meep_core::errors::Error;
use meep_core::fragment::BackupFragment;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::restore::confirm::KeyMismatch;
use meep_storage::restore::{Prepared, restore_prepare};
use std::io::Cursor;

/// A restore prepared into a kit's store, from a backup of another store.
fn prepared(kit: &Kit) -> Prepared<'_> {
    let source = Kit::new();
    let records = source.records();
    kit::seed(&records, &source.clock);
    let bytes = kit::backup(&records);
    drop(records);
    let records = kit.records();
    let pin = kit::pin(&records, &bytes);
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut source = Cursor::new(bytes);
    let mut import = StreamingImport::new(&mut source, &fragments);
    restore_prepare(
        records,
        &kit.keys,
        &mut import,
        &pin,
        kit::replace(),
        kit.clock.clone(),
        &Plenty,
    )
    .expect("prepared")
}

/// The key as shown: 13 groups of 7 digits separated by spaces.
fn shown(prepared: &Prepared<'_>) -> String {
    prepared.recovery_key().printed().to_string()
}

/// `shown` with the digit at `index` (counting digits only) changed.
fn with_digit_changed(shown: &str, index: usize) -> String {
    let mut seen = 0;
    shown
        .chars()
        .map(|c| {
            if !c.is_ascii_digit() {
                return c;
            }
            seen += 1;
            if seen - 1 == index {
                if c == '0' { '1' } else { '0' }
            } else {
                c
            }
        })
        .collect()
}

/// D165 set (break K1: any text accepted): the key as shown is confirmed; one digit off, nothing, or
/// another key is not.
#[test]
fn the_key_must_be_typed_back_before_commit() {
    let kit = Kit::new();
    let prepared = prepared(&kit);
    let key = shown(&prepared);
    assert!(prepared.confirm_recovery_key(&key).is_ok());
    assert!(
        prepared
            .confirm_recovery_key(&with_digit_changed(&key, 40))
            .is_err()
    );
    assert!(prepared.confirm_recovery_key("").is_err());
    let other = meep_storage::recovery::RecoveryKey::generate().printed();
    assert!(prepared.confirm_recovery_key(&other).is_err());
}

/// D165, WCAG 2.2 SC 3.3.8, D170 B8 (break K2: the group not the first that differs): a mismatch names
/// the first group that differs, counted from 1 as printed, and its message names it too; a key cut
/// short differs at the group where it stops.
#[test]
fn a_mismatch_names_the_first_differing_group() {
    let kit = Kit::new();
    let prepared = prepared(&kit);
    let key = shown(&prepared);
    // Digits 28 to 34 are the fifth group's.
    let fifth = with_digit_changed(&with_digit_changed(&key, 30), 80);
    assert_eq!(
        prepared.confirm_recovery_key(&fifth),
        Err(KeyMismatch { group: 5 })
    );
    assert_eq!(
        KeyMismatch { group: 5 }.message(),
        OwnerMessage {
            id: MessageId::RecoveryKeyMismatchGroup,
            args: vec![("group", "5".to_string())],
        }
    );
    let groups: Vec<&str> = key.split(' ').collect();
    assert_eq!(groups.len(), 13);
    let cut = groups[..12].join(" ");
    assert_eq!(
        prepared.confirm_recovery_key(&cut),
        Err(KeyMismatch { group: 13 })
    );
    let first_wrong = with_digit_changed(&key, 0);
    assert_eq!(
        prepared.confirm_recovery_key(&first_wrong),
        Err(KeyMismatch { group: 1 })
    );
}

/// D165, WCAG 2.2 SC 3.3.8 (break K3: hyphens, as a pasted key holds them, refused): a key pasted with
/// hyphens, extra spaces or line breaks, or typed with no separator at all, is confirmed.
#[test]
fn a_pasted_key_with_spaces_and_dashes_is_accepted() {
    let kit = Kit::new();
    let prepared = prepared(&kit);
    let key = shown(&prepared);
    let groups: Vec<&str> = key.split(' ').collect();
    for typed in [
        groups.join("-"),
        groups.join(" - "),
        format!("  {}\n", groups.join("  ")),
        groups.join(""),
        groups.join("\t"),
    ] {
        assert!(prepared.confirm_recovery_key(&typed).is_ok(), "{typed:?}");
    }
}

/// D165, Q6 (break K4: any confirmation accepted): a confirmation made for one prepared restore is
/// refused by another with `RestoreKeyNotConfirmed`, and accepted by its own.
#[test]
fn a_confirmation_for_another_prepare_is_refused() {
    let (first_kit, second_kit) = (Kit::new(), Kit::new());
    let first = prepared(&first_kit);
    let second = prepared(&second_kit);
    let confirmed = first.confirm_recovery_key(&shown(&first)).unwrap();
    assert_eq!(first.check_confirmed(&confirmed), Ok(()));
    assert_eq!(
        second.check_confirmed(&confirmed),
        Err(Error::RestoreKeyNotConfirmed)
    );
    let own = second.confirm_recovery_key(&shown(&second)).unwrap();
    assert_eq!(second.check_confirmed(&own), Ok(()));
    assert_eq!(
        first.check_confirmed(&own),
        Err(Error::RestoreKeyNotConfirmed)
    );
}
