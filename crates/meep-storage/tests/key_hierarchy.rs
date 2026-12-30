//! The key hierarchy (spec 002 T043; FR-005, PLAN-15, data-model.md "Key hierarchy").
//! Expected values were computed outside Rust with an HKDF-SHA-256 written from RFC 5869 and
//! checked against its test case 1, so they do not depend on the `hkdf` crate under test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use meep_core::ids::StoreId;
use meep_storage::keys::{
    DB_KEY_LABEL, DIAGNOSTIC_LOG_LABEL, DataKey, RECORD_WRAP_LABEL, RECOVERY_WRAP_LABEL, Subkey,
    recovery_wrap_key,
};
use zeroize::{ZeroizeOnDrop, Zeroizing};

/// Synthetic inputs only: bytes 0 to 31 for the data key, 32 to 63 for the recovery key.
fn data_key() -> DataKey {
    DataKey::from_bytes(std::array::from_fn(|i| i as u8))
}

fn recovery_bits() -> Zeroizing<[u8; 32]> {
    Zeroizing::new(std::array::from_fn(|i| (i + 32) as u8))
}

fn store_id() -> StoreId {
    "0b8f1c6e-3a2d-4e5f-9a7b-1c2d3e4f5a6b".parse().unwrap()
}

fn subkey(hex: &str) -> Subkey {
    let bytes = data_encoding::HEXLOWER.decode(hex.as_bytes()).unwrap();
    Subkey::from_bytes(bytes.try_into().unwrap())
}

#[test]
fn the_labels_are_the_ones_the_data_model_fixes() {
    assert_eq!(DB_KEY_LABEL, b"meep/db-key/v1");
    assert_eq!(RECORD_WRAP_LABEL, b"meep/record-wrap/v1");
    assert_eq!(RECOVERY_WRAP_LABEL, b"meep/recovery-wrap/v1");
    assert_eq!(DIAGNOSTIC_LOG_LABEL, b"meep/diagnostic-log/v1");
}

#[test]
fn known_answers_for_each_subkey() {
    let key = data_key();
    let db = subkey("8136b9f0b357cc731c8e1424e94db4f8f90272e96116dfbe89424b0b4f121518");
    let wrap = subkey("b1d62f55f349003b126c4b994f3acfd0dcfa37619adb17f1da82476ae82870a0");
    let diagnostic = subkey("51119d5e9bac1f40f77a6b056c938c795dff93aac2b27b71f8e104261ee9bb64");
    let recovery = subkey("1aab62905905d8727db8982c167e1cc7a414d8d370d0a6006b5051afa7f48137");
    assert!(key.db_subkey().unwrap().ct_eq(&db));
    assert!(key.record_wrap_subkey().unwrap().ct_eq(&wrap));
    assert!(key.diagnostic_subkey().unwrap().ct_eq(&diagnostic));
    assert!(
        recovery_wrap_key(&recovery_bits(), &store_id())
            .unwrap()
            .ct_eq(&recovery)
    );
}

#[test]
fn the_labels_give_distinct_keys() {
    let key = data_key();
    let db = key.db_subkey().unwrap();
    let wrap = key.record_wrap_subkey().unwrap();
    // The same input bytes as the data key, so only the label and the salt differ.
    let same_bits = Zeroizing::new(std::array::from_fn(|i| i as u8));
    let recovery = recovery_wrap_key(&same_bits, &store_id()).unwrap();
    assert!(!db.ct_eq(&wrap));
    assert!(!db.ct_eq(&recovery));
    assert!(!wrap.ct_eq(&recovery));
    let diagnostic = key.diagnostic_subkey().unwrap();
    for other in [&db, &wrap, &recovery] {
        assert!(
            !diagnostic.ct_eq(other),
            "the Diagnostic log has a key of its own"
        );
    }
}

#[test]
fn derivation_is_deterministic_and_depends_on_its_inputs() {
    let key = data_key();
    assert!(key.db_subkey().unwrap().ct_eq(&key.db_subkey().unwrap()));
    assert!(
        key.record_wrap_subkey()
            .unwrap()
            .ct_eq(&key.record_wrap_subkey().unwrap())
    );
    let other = DataKey::from_bytes([7; 32]);
    assert!(!key.db_subkey().unwrap().ct_eq(&other.db_subkey().unwrap()));

    let first = recovery_wrap_key(&recovery_bits(), &store_id()).unwrap();
    let again = recovery_wrap_key(&recovery_bits(), &store_id()).unwrap();
    let other_store = recovery_wrap_key(&recovery_bits(), &StoreId::new()).unwrap();
    assert!(first.ct_eq(&again));
    assert!(
        !first.ct_eq(&other_store),
        "the store id salts the recovery wrap"
    );
}

#[test]
fn secrets_are_wiped_on_drop() {
    fn wiped_on_drop<T: ZeroizeOnDrop>() {}
    wiped_on_drop::<DataKey>();
    wiped_on_drop::<Subkey>();
}

#[test]
fn debug_never_shows_key_bytes() {
    let key = data_key();
    let shown = [
        format!("{key:?}"),
        format!("{:?}", key.db_subkey().unwrap()),
        format!("{:?}", key.record_wrap_subkey().unwrap()),
        format!("{:?}", key.db_key().unwrap()),
    ];
    assert_eq!(shown[0], "DataKey(<redacted>)");
    assert_eq!(shown[1], "Subkey(<redacted>)");
    assert_eq!(shown[2], "Subkey(<redacted>)");
    assert_eq!(shown[3], "DbKey(<redacted>)");
    for text in &shown {
        assert!(!text.contains("8136b9"), "{text}");
        assert!(!text.contains("[0, 1, 2"), "{text}");
    }
}
