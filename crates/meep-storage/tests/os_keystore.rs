//! `OsKeyStore` against the operating system's keychain (002:T046; FR-005, PLAN-15, FOUND-07,
//! FOUND-12). It runs the same `KeyStore` rules as the in-memory double, plus what only the real
//! keychain can show. It replaces the T035 spike.
//!
//! The keychain tests are ignored by default, because the Linux runner has no keychain service;
//! `linux_secret_service.rs` runs the same rules there, against a service of its own.
//! The Windows and macOS CI jobs run them with
//! `cargo test -p meep-storage --test os_keystore -- --ignored --test-threads=1`.
//! They use the synthetic service name `meep-test-T046` and random store ids, and delete every
//! entry they make, even when an assertion fails.

mod key_store_rules;

use key_store_rules::*;
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_storage::keychain::{KEYCHAIN_SERVICE, KeyStore, OsKeyStore, keychain_opened};

/// A synthetic service name. No real store uses it.
const SERVICE: &str = "meep-test-T046";

fn os() -> OsKeyStore {
    OsKeyStore::for_service(SERVICE)
}

/// Random store ids whose entries are deleted when dropped, so a failed assertion leaves nothing
/// behind in the keychain.
struct Ids(Vec<StoreId>);

impl Ids {
    fn new(n: usize) -> Ids {
        Ids((0..n).map(|_| StoreId::new()).collect())
    }
}

impl Drop for Ids {
    fn drop(&mut self) {
        for id in &self.0 {
            let _ = os().delete(id);
            if keychain_opened()
                && let Ok(entry) = keyring_core::Entry::new(SERVICE, &id.to_string())
            {
                let _ = entry.delete_credential();
            }
        }
    }
}

// PLAN-15: the real entries are named under the service `meep` (data-model.md store_header.store_id
// names the entry). Not ignored: it touches no keychain.
#[test]
fn the_real_service_name_is_meep() {
    assert_eq!(KEYCHAIN_SERVICE, "meep");
}

// FR-005, PLAN-15: a key that is set can be read back.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn a_key_that_is_set_is_read_back() {
    let ids = Ids::new(1);
    round_trip(&os(), &ids.0[0]);
}

// PLAN-15: an entry that was never set reads as absent, not as an error.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn an_entry_never_set_reads_as_none() {
    let ids = Ids::new(1);
    never_set_is_none(&os(), &ids.0[0]);
}

// FOUND-12: setting a new wrapping key replaces the old one.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn set_replaces_the_key_held_for_a_store() {
    let ids = Ids::new(1);
    set_replaces(&os(), &ids.0[0]);
}

// FR-015, PLAN-16: a deleted entry reads as absent.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn a_deleted_entry_reads_as_none() {
    let ids = Ids::new(1);
    delete_removes(&os(), &ids.0[0]);
}

// PLAN-16: deleting an entry that is not there succeeds, so a retried delete is safe.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn deleting_a_missing_entry_succeeds() {
    let ids = Ids::new(1);
    delete_missing_is_ok(&os(), &ids.0[0]);
}

// data-model.md store_header.store_id: each store has its own entry.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn entries_for_different_stores_are_separate() {
    let ids = Ids::new(2);
    entries_are_separate(&os(), &ids.0[0], &ids.0[1]);
}

// FOUND-12, FR-004, ERR-01: an entry that does not hold exactly 32 bytes is refused as a key that does
// not open the store, never returned as a key, never read as an unreachable keychain and never a panic.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn an_entry_of_the_wrong_length_is_refused() {
    let ids = Ids::new(1);
    assert!(keychain_opened());
    let entry = keyring_core::Entry::new(SERVICE, &ids.0[0].to_string()).expect("create the entry");
    entry.set_secret(&[0x5a; 16]).expect("store 16 bytes");
    assert!(matches!(os().get(&ids.0[0]), Err(Error::StoreKeyRejected)));
}

// Owner decision D21-A (PLAN-15, FR-005): on Windows the key is written with `Local`
// persistence, so it never roams to the owner's logon sessions on other computers.
#[cfg(windows)]
#[test]
#[ignore = "touches the Windows Credential Manager; run in the Windows CI job"]
fn windows_writes_the_key_with_local_persistence() {
    let ids = Ids::new(1);
    os().set(&ids.0[0], &key(0x51)).expect("store the key");
    assert!(keychain_opened());
    let entry = keyring_core::Entry::new(SERVICE, &ids.0[0].to_string()).expect("open the entry");
    let attributes = entry.get_attributes().expect("read the attributes");
    assert_eq!(attributes["persistence"], "Local");
}

/// A second synthetic service, whose entries the listing of `SERVICE` must never include.
const OTHER_SERVICE: &str = "meep-test-T046-other";

/// Removes the computer id's entry under `SERVICE` and one entry under `OTHER_SERVICE` when dropped.
struct Extra(StoreId);

impl Drop for Extra {
    fn drop(&mut self) {
        if keychain_opened() {
            for (service, user) in [
                (
                    SERVICE,
                    meep_storage::keychain::COMPUTER_ID_ENTRY.to_string(),
                ),
                (OTHER_SERVICE, self.0.to_string()),
            ] {
                if let Ok(entry) = keyring_core::Entry::new(service, &user) {
                    let _ = entry.delete_credential();
                }
            }
        }
    }
}

// 7c2b3, M6b, D190 (break KL1: the service not matched): `store_ids` lists, through keyring-core's
// store `search`, the store entries under this service only: never the computer id's entry
// (`meep-computer-id`), never another service's entry.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn store_ids_lists_this_services_store_entries_only() {
    use meep_storage::keychain::{ComputerId, StoreIds};
    let ids = Ids::new(2);
    let other = Extra(StoreId::new());
    for id in &ids.0 {
        os().set(id, &key(0x52)).expect("store the key");
    }
    os().set_computer_id(&ComputerId::generate())
        .expect("store the computer id");
    OsKeyStore::for_service(OTHER_SERVICE)
        .set(&other.0, &key(0x53))
        .expect("store under the other service");
    let StoreIds::Listed(listed) = os().store_ids() else {
        panic!("this platform's store lists its entries");
    };
    for id in &ids.0 {
        assert!(listed.contains(id), "{listed:?}");
    }
    assert!(!listed.contains(&other.0), "another service's entry");
    assert_eq!(listed.len(), 2, "{listed:?}");
}

/// Removes the computer id's entry under `SERVICE` when it is made and when it is dropped, so a stale
/// entry of an earlier run cannot decide a result and a failed assertion leaves nothing behind.
struct ComputerIdEntry;

impl ComputerIdEntry {
    fn remove() {
        if keychain_opened()
            && let Ok(entry) =
                keyring_core::Entry::new(SERVICE, meep_storage::keychain::COMPUTER_ID_ENTRY)
        {
            let _ = entry.delete_credential();
        }
    }

    fn new() -> ComputerIdEntry {
        // Opens the keychain, so the removal below can reach it.
        let _ = os().computer_id();
        ComputerIdEntry::remove();
        ComputerIdEntry
    }
}

impl Drop for ComputerIdEntry {
    fn drop(&mut self) {
        ComputerIdEntry::remove();
    }
}

// WDP-7c N16, D157 b (known issue KEY-01): a computer id that is set is read back equal. The Linux
// twin is `linux_secret_service.rs`, `every_rule`.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn a_computer_id_that_is_set_is_read_back_equal() {
    use meep_storage::keychain::ComputerId;
    let _entry = ComputerIdEntry::new();
    let id = ComputerId::generate();
    os().set_computer_id(&id).expect("store the computer id");
    assert_eq!(os().computer_id().expect("read the computer id"), Some(id));
}

// WDP-7c N16 (KEY-01): a computer id that was never set reads as absent, not as an error.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn a_computer_id_never_set_reads_as_none() {
    let _entry = ComputerIdEntry::new();
    assert_eq!(os().computer_id().expect("read the computer id"), None);
}
