//! Spike for 002:T035 (PLAN-15, FR-005): `keyring` 4.2.0 with its default `v1` feature reaches the
//! operating system's credential store and can store, read and delete a synthetic secret.
//!
//! Every test here is ignored by default, so CI never touches a keychain. Run them by hand with
//! `cargo test -p meep-storage --test keyring_spike -- --ignored --test-threads=1`.
//! T046 (`os_keystore.rs`) replaces this file and deletes it.

/// A synthetic service name. No real store uses it.
const SERVICE: &str = "meep-spike-T035";
/// A synthetic store id (the real entry is named by store_header.store_id).
const USER: &str = "00000000-0000-4000-8000-000000000035";
/// A synthetic 32-byte secret, the size of the keychain slot's wrapping key (FOUND-12).
const SECRET: [u8; 32] = [0x5a; 32];

/// Deletes the spike's entry when dropped, so a failed assertion still leaves nothing behind.
struct Cleanup;

impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Ok(entry) = keyring::Entry::new(SERVICE, USER) {
            let _ = entry.delete_credential();
        }
    }
}

#[test]
#[ignore = "touches the operating system's credential store; run by hand (T035)"]
fn the_default_store_stores_reads_and_deletes_a_synthetic_secret() {
    let _cleanup = Cleanup;
    assert!(
        keyring::Entry::store_status().is_ok(),
        "the platform credential store is unavailable"
    );
    let entry = keyring::Entry::new(SERVICE, USER).expect("create the entry");
    entry.set_secret(&SECRET).expect("store the secret");
    assert_eq!(entry.get_secret().expect("read the secret"), SECRET);
    entry.delete_credential().expect("delete the secret");
    assert!(matches!(entry.get_secret(), Err(keyring::Error::NoEntry)));
}

#[cfg(windows)]
#[test]
#[ignore = "touches the Windows Credential Manager; run by hand (T035)"]
fn windows_writes_enterprise_persistence_unless_told_local() {
    let _cleanup = Cleanup;
    assert!(keyring::Entry::store_status().is_ok());

    // The default the `v1` entry writes.
    let plain = keyring::Entry::new(SERVICE, USER).expect("create the entry");
    plain.set_secret(&SECRET).expect("store the secret");
    let persistence =
        plain.inner.get_attributes().expect("read the attributes")["persistence"].clone();
    assert_eq!(persistence, "Enterprise");
    plain.delete_credential().expect("delete the secret");

    // The same entry written with local-only persistence through keyring-core.
    let modifiers = std::collections::HashMap::from([("persistence", "Local")]);
    let local = keyring_core::Entry::new_with_modifiers(SERVICE, USER, &modifiers)
        .expect("create the local entry");
    local.set_secret(&SECRET).expect("store the secret");
    assert_eq!(local.get_secret().expect("read the secret"), SECRET);
    let persistence = local.get_attributes().expect("read the attributes")["persistence"].clone();
    assert_eq!(persistence, "Local");
    local.delete_credential().expect("delete the secret");
    assert!(matches!(
        local.get_secret(),
        Err(keyring_core::Error::NoEntry)
    ));
}
