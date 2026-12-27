//! `OsKeyStore` on Linux, against a Secret Service (PLAN-15, FR-005, FOUND-12, D27-A). A Linux CI
//! runner has no password store, so each test brings its own: `fake_secret_service`, on a message
//! bus of its own. Nothing here is ignored by default except the steps below, and nothing reaches
//! the password store of the person who runs it.
//!
//! The platform store connects once per process, to the bus `DBUS_SESSION_BUS_ADDRESS` names. So
//! what Meep does runs in a process of its own (`mod step`, this same test program started again
//! with that variable set), and the test itself looks at what the password store then holds.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod fake_secret_service;
mod key_store_rules;

use fake_secret_service::{Bus, FakeSecretService, Item, Person};
use meep_core::ids::StoreId;
use meep_storage::keychain::COMPUTER_ID_ENTRY;
use std::collections::BTreeMap;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A synthetic service name. No real store uses it.
const SERVICE: &str = "meep-test-T046";
/// Tells a step which store's entry to use. Only `run` sets it, so a step started by hand stops
/// before it touches a password store.
const STORE_ID: &str = "MEEP_TEST_SECRET_SERVICE_STORE_ID";
/// The longest a step may take before it counts as hanging.
const STEP_LIMIT: Duration = Duration::from_secs(60);

/// Run one of the steps below in a process of its own, against the bus at `address`.
fn run(step: &str, address: &str, id: &StoreId) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", &format!("step::{step}")])
        .env("DBUS_SESSION_BUS_ADDRESS", address)
        .env(STORE_ID, id.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > STEP_LIMIT {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    // "1 passed": a step whose name matches nothing also ends without an error.
    assert!(
        output.status.success() && text.contains("1 passed"),
        "step {step}: {}\n{text}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

/// An item exactly as Meep has stored it since T048, through keyring 4.2.0 with
/// zbus-secret-service-keyring-store 1.0.1: in the default collection, found by the attributes
/// `service` and `username` alone, holding the raw bytes. Permanent: a store's key is lost to its
/// owner if a later version looks for anything else.
fn stored(user: &str, secret: &[u8]) -> Item {
    Item {
        label: format!("keyring:{user}@{SERVICE}"),
        attributes: BTreeMap::from([
            ("service".to_string(), SERVICE.to_string()),
            ("username".to_string(), user.to_string()),
        ]),
        content_type: "application/octet-stream".to_string(),
        secret: secret.to_vec(),
    }
}

// FR-005, PLAN-15, FOUND-12: the rules every key store holds, and the computer id's, hold here too.
#[test]
fn every_key_store_rule_holds_over_the_secret_service() {
    let store = FakeSecretService::unlocked();
    run("every_rule", &store.bus.address, &StoreId::new());
}

// PLAN-15: a key is written in the one stored form, so any version can find it.
#[test]
fn a_key_is_written_in_the_stored_form() {
    let store = FakeSecretService::unlocked();
    let id = StoreId::new();
    run("write_0x31", &store.bus.address, &id);
    assert_eq!(store.items(), [stored(&id.to_string(), &[0x31; 32])]);
}

// PLAN-15, FR-005: a key an earlier version stored is found, read, listed, replaced in place and
// deleted.
#[test]
fn a_key_an_earlier_version_stored_is_still_this_stores_key() {
    let store = FakeSecretService::unlocked();
    let id = StoreId::new();
    store.seed(stored(&id.to_string(), &[0x31; 32]));
    let path = store.paths();

    run("read_0x31", &store.bus.address, &id);
    run("listed", &store.bus.address, &id);
    run("write_0x32", &store.bus.address, &id);
    assert_eq!(store.items(), [stored(&id.to_string(), &[0x32; 32])]);
    assert_eq!(store.paths(), path, "replaced in place, not stored twice");

    run("delete", &store.bus.address, &id);
    assert_eq!(store.items(), []);
}

// D27-A, ERR-01: without a session bus the keychain cannot be asked. That is an error, never "no
// key", so nothing makes a new key over one that is there.
#[test]
fn no_message_bus_is_an_error_never_a_missing_key() {
    let dir = tempfile::tempdir().unwrap();
    let address = format!("unix:path={}", dir.path().join("absent").display());
    run("nothing_can_be_asked", &address, &StoreId::new());
}

// D27-A, ERR-01: the same with a bus that has no password store on it.
#[test]
fn no_password_store_is_an_error_never_a_missing_key() {
    let bus = Bus::start();
    run("nothing_can_be_asked", &bus.address, &StoreId::new());
}

// D27-A, ERR-01: the same with a locked store that the person does not unlock; what it holds stays
// as it is.
#[test]
fn a_store_left_locked_is_an_error_never_a_missing_key() {
    let store = FakeSecretService::locked(Person::Dismisses);
    let id = StoreId::new();
    store.seed(stored(&id.to_string(), &[0x31; 32]));
    store.seed(stored(COMPUTER_ID_ENTRY, &[0x07; 16]));
    let before = store.items();

    run("nothing_can_be_asked", &store.bus.address, &id);
    assert!(store.prompts() > 0, "the person was asked");
    assert_eq!(store.items(), before);
}

// FR-005: a locked store that the person unlocks gives the key.
#[test]
fn a_store_the_person_unlocks_gives_the_key() {
    let store = FakeSecretService::locked(Person::Unlocks);
    let id = StoreId::new();
    store.seed(stored(&id.to_string(), &[0x31; 32]));
    run("read_0x31", &store.bus.address, &id);
    assert_eq!(store.prompts(), 1);
}

/// What Meep does, each in a process that `run` starts.
mod step {
    use super::key_store_rules::*;
    use super::{SERVICE, STORE_ID};
    use meep_core::errors::{Cause, Error};
    use meep_core::ids::StoreId;
    use meep_storage::keychain::{ComputerId, KeyStore, OsKeyStore, StoreIds};

    /// The key store and the store id `run` gave.
    fn given() -> (OsKeyStore, StoreId) {
        let id = std::env::var(STORE_ID).expect("a step is started by its test, never by hand");
        (OsKeyStore::for_service(SERVICE), id.parse().unwrap())
    }

    #[test]
    #[ignore = "a step of the tests above, which start it with a password store of their own"]
    fn every_rule() {
        let (os, _) = given();
        round_trip(&os, &StoreId::new());
        never_set_is_none(&os, &StoreId::new());
        set_replaces(&os, &StoreId::new());
        delete_removes(&os, &StoreId::new());
        delete_missing_is_ok(&os, &StoreId::new());
        entries_are_separate(&os, &StoreId::new(), &StoreId::new());

        assert_eq!(os.computer_id().unwrap(), None);
        let computer = ComputerId::generate();
        os.set_computer_id(&computer).unwrap();
        assert_eq!(os.computer_id().unwrap(), Some(computer));
        let other = StoreId::new();
        OsKeyStore::for_service("meep-test-T046-other")
            .set(&other, &key(0x53))
            .unwrap();
        let StoreIds::Listed(listed) = os.store_ids() else {
            panic!("the Secret Service lists its items");
        };
        // One left by each of `round_trip`, `set_replaces` and `entries_are_separate`.
        assert_eq!(listed.len(), 3, "{listed:?}");
        assert!(!listed.contains(&other), "another service's entry");
    }

    #[test]
    #[ignore = "a step of the tests above, which start it with a password store of their own"]
    fn write_0x31() {
        let (os, id) = given();
        os.set(&id, &key(0x31)).unwrap();
    }

    #[test]
    #[ignore = "a step of the tests above, which start it with a password store of their own"]
    fn write_0x32() {
        let (os, id) = given();
        os.set(&id, &key(0x32)).unwrap();
    }

    #[test]
    #[ignore = "a step of the tests above, which start it with a password store of their own"]
    fn read_0x31() {
        let (os, id) = given();
        let held = os.get(&id).unwrap().expect("the key is there");
        assert!(held.ct_eq(&key(0x31)));
    }

    #[test]
    #[ignore = "a step of the tests above, which start it with a password store of their own"]
    fn listed() {
        let (os, id) = given();
        assert_eq!(os.store_ids(), StoreIds::Listed(vec![id]));
    }

    #[test]
    #[ignore = "a step of the tests above, which start it with a password store of their own"]
    fn delete() {
        let (os, id) = given();
        os.delete(&id).unwrap();
        assert!(os.get(&id).unwrap().is_none());
    }

    #[test]
    #[ignore = "a step of the tests above, which start it with a password store of their own"]
    fn nothing_can_be_asked() {
        let (os, id) = given();
        let failed = Error::StoreOpenFailed { cause: Cause::None };
        assert_eq!(os.get(&id).unwrap_err(), failed);
        assert_eq!(os.set(&id, &key(0x32)).unwrap_err(), failed);
        assert_eq!(os.set(&StoreId::new(), &key(0x32)).unwrap_err(), failed);
        assert_eq!(os.delete(&id).unwrap_err(), failed);
        assert_eq!(os.computer_id().unwrap_err(), failed);
        let computer = ComputerId::generate();
        assert_eq!(os.set_computer_id(&computer).unwrap_err(), failed);
        assert_eq!(os.store_ids(), StoreIds::CannotTell);
    }
}
