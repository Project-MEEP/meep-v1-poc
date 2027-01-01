//! T096, FR-032, SC-011, R9, FOUND-03. See data-model.md store_header.account_id
//! and key_slots.wrapped_data_key. Synthetic stores with separate test keychains.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/prepare_kit.rs"]
mod kit;

use kit::{LogKeys, Plenty};
use meep_backup::restore_import::StreamingImport;
use meep_core::clock::FixedClock;
use meep_core::fragment::BackupFragment;
use meep_core::messages::MessageId;
use meep_storage::keychain::KeyStore;
use meep_storage::keys::Subkey;
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::restore::{restore_commit, restore_prepare};
use meep_storage::slots;
use meep_storage::startup::{self, Recovery, Refusal, Started};
use meep_storage::store::StoreHeader;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

fn create(
    dir: &Path,
    keys: &LogKeys,
    clock: &Arc<FixedClock>,
) -> (StoreHeader, Records, RecoveryKey) {
    let Started::Created { mut setup } =
        startup::start(dir, keys, Recovery::NotGiven, clock.as_ref()).unwrap()
    else {
        panic!("expected first run")
    };
    let printed = setup.show_once().unwrap().printed();
    let open = setup.confirm_first_run(&printed).unwrap();
    let recovery_key = RecoveryKey::parse(&printed).unwrap();
    let header = open.store().header().unwrap();
    let records = open.into_records(clock.clone()).unwrap();
    kit::register(&records);
    (header, records, recovery_key)
}

// Compare the database subkeys derived from the unwrapped data keys. Different
// slot ciphertext alone would not prove that a fresh data key was generated.
fn database_key(dir: &Path, recovery: &RecoveryKey) -> Subkey {
    slots::unwrap_with_recovery(dir, recovery)
        .unwrap()
        .db_subkey()
        .unwrap()
}

#[test]
fn committed_restore_adopts_account_and_does_not_reissue_fresh_keys_on_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    let source_keys = LogKeys::at(&tmp.path().join("source.json"));
    let clock = kit::clock();
    let (origin, records, source_key) = create(&source, &source_keys, &clock);
    kit::seed(&records, &clock);
    let mut archive = Cursor::new(kit::backup(&records));
    drop(records);
    let source_db = database_key(&source, &source_key);

    let dir = tmp.path().join("destination");
    let keys = LogKeys::at(&tmp.path().join("destination.json"));
    let (previous, records, old_key) = create(&dir, &keys, &clock);
    kit::seed(&records, &clock);
    let old_db = database_key(&dir, &old_key);
    let old_wrap = keys.get(&previous.store_id).unwrap().unwrap();
    let pin = kit::pin(&records, archive.get_ref());
    assert!(pin.account_id == origin.account_id);
    assert!(pin.account_id != previous.account_id);

    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let mut import = StreamingImport::new(&mut archive, &fragments);
    let prepared = restore_prepare(
        records,
        &keys,
        &mut import,
        &pin,
        kit::replace_twice(&pin),
        clock.clone(),
        &Plenty,
    )
    .expect("prepare replacement");

    // D155 a, D165. Type back the key from the prepared phase, which
    // commit consumes. Display count within that phase is a UI concern.
    let shown = prepared.recovery_key().printed();
    let new_key = RecoveryKey::parse(&shown).unwrap();
    assert!(!new_key.ct_eq(&source_key) && !new_key.ct_eq(&old_key));
    assert!(prepared.confirm_recovery_key(&old_key.printed()).is_err());
    let confirmed = prepared.confirm_recovery_key(&shown).unwrap();
    drop(shown);
    let restored = restore_commit(prepared, confirmed).expect("commit replacement");
    assert!(restored.cleanup_pending.is_none());
    assert!(restored.message().id == MessageId::RestoreReplaced);
    // Exhaustive by design. Adding any field, including a recovery key,
    // must fail compilation until the result has been checked again.
    let meep_storage::restore::Restored {
        open,
        safety_folder,
        verified: _,
        cleanup_pending: _,
        rescue: _,
    } = restored;
    let open = open.expect("restored store opens");
    let header = open.store().header().unwrap();
    assert!(header.account_id == pin.account_id);
    assert!(header.store_id != origin.store_id && header.store_id != previous.store_id);
    drop(open);

    let new_db = database_key(&dir, &new_key);
    assert!(!new_db.ct_eq(&source_db) && !new_db.ct_eq(&old_db));
    let new_wrap = keys.get(&header.store_id).unwrap().unwrap();
    assert!(!new_wrap.ct_eq(&old_wrap));
    assert!(!new_wrap.ct_eq(&source_keys.get(&origin.store_id).unwrap().unwrap()));
    assert!(database_key(&dir.join(safety_folder), &old_key).ct_eq(&old_db));

    // A normal restart must not give out the key a second time.
    let restarted = startup::start(&dir, &keys, Recovery::NotGiven, clock.as_ref()).unwrap();
    assert!(restarted.message().is_none());
    assert!(matches!(restarted, Started::Opened(_)));
    drop(restarted);

    // SC-011. Without a keychain entry, a silent unlock cannot mask a wrong key.
    let elsewhere = LogKeys::at(&tmp.path().join("elsewhere.json"));
    for prior in [&source_key, &old_key] {
        assert!(matches!(
            startup::start(&dir, &elsewhere, Recovery::Key(prior), clock.as_ref()),
            Err(Refusal::WrongKey)
        ));
    }
    let recovered =
        startup::start(&dir, &elsewhere, Recovery::Key(&new_key), clock.as_ref()).unwrap();
    let Started::Recovered { open, .. } = recovered else {
        panic!("expected recovery")
    };
    assert!(open.store().header().unwrap().store_id == header.store_id);
    assert!(open.warnings().is_empty());
}
