//! `OsKeyStore` against the operating system's keychain (002:T046; FR-005, PLAN-15, FOUND-07,
//! FOUND-12). It runs the same `KeyStore` rules as the in-memory double, plus what only the real
//! keychain can show. It replaces the T035 spike.
//!
//! The keychain tests are ignored by default, because the Linux runner has no keychain service.
//! The Windows and macOS CI jobs run them with
//! `cargo test -p meep-storage --test os_keystore -- --ignored --test-threads=1`.
//! They use the synthetic service name `meep-test-T046` and random store ids, and delete every
//! entry they make, even when an assertion fails.

mod key_store_rules;

use key_store_rules::*;
use meep_core::ids::StoreId;
use meep_storage::keychain::{KEYCHAIN_SERVICE, KeyStore, OsKeyStore};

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
            if keyring::Entry::store_status().is_ok()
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

// FOUND-12, ERR-01: an entry that does not hold exactly 32 bytes is refused with an error, never
// returned as a key and never a panic.
#[test]
#[ignore = "touches the operating system's keychain; run in the Windows and macOS CI jobs"]
fn an_entry_of_the_wrong_length_is_refused() {
    let ids = Ids::new(1);
    assert!(keyring::Entry::store_status().is_ok());
    let entry = keyring_core::Entry::new(SERVICE, &ids.0[0].to_string()).expect("create the entry");
    entry.set_secret(&[0x5a; 16]).expect("store 16 bytes");
    assert!(os().get(&ids.0[0]).is_err());
}

// Owner decision D21-A (PLAN-15, FR-005): on Windows the key is written with `Local`
// persistence, so it never roams to the owner's logon sessions on other computers.
#[cfg(windows)]
#[test]
#[ignore = "touches the Windows Credential Manager; run in the Windows CI job"]
fn windows_writes_the_key_with_local_persistence() {
    let ids = Ids::new(1);
    os().set(&ids.0[0], &key(0x51)).expect("store the key");
    assert!(keyring::Entry::store_status().is_ok());
    let entry = keyring_core::Entry::new(SERVICE, &ids.0[0].to_string()).expect("open the entry");
    let attributes = entry.get_attributes().expect("read the attributes");
    assert_eq!(attributes["persistence"], "Local");
}
