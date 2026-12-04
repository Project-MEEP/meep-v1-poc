//! Per-record keys and record content encryption (spec 002 T056, the parts that need no record
//! store; FR-009, PLAN-15, D44, D45). data-model.md records.content_ct, records.content_nonce,
//! record_keys.record_id, record_keys.wrapped_key, record_keys.wrap_nonce. That the record store
//! keeps these in one transaction with the record and its log entry is tested with T062.
//!
//! The layout tests open what the module wrote with the cipher directly and associated data built
//! here, so the D44 and D45 layouts are pinned independently of the module's own helpers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
use meep_core::address::Address;
use meep_core::errors::Error;
use meep_core::ids::RecordId;
use meep_storage::keys::{DataKey, Subkey};
use meep_storage::records::{
    CONTENT_AAD_LABEL, NONCE_LEN, RECORD_KEY_AAD_LABEL, RecordKey, SealedContent, TAG_LEN,
    WRAPPED_KEY_LEN, WrappedRecordKey, open_content, seal_content, unwrap_key, wrap_key,
};

/// Synthetic inputs only. The test keys are drawn at random once per run, so no key is written in
/// the source (CodeQL `rust/hard-coded-cryptographic-value`).
const CONTENT: &[u8] = b"Synthetic record content, used only by these tests.";
static TEST_KEYS: std::sync::OnceLock<([u8; 32], [u8; 32])> = std::sync::OnceLock::new();

/// The record key's bytes, the same for the whole run.
fn key_bytes() -> [u8; 32] {
    TEST_KEYS.get_or_init(|| (rand::random(), rand::random())).0
}

/// The record-wrap subkey's bytes, the same for the whole run.
fn subkey_bytes() -> [u8; 32] {
    TEST_KEYS.get_or_init(|| (rand::random(), rand::random())).1
}

fn wrap_subkey() -> Subkey {
    DataKey::from_bytes(std::array::from_fn(|i| i as u8))
        .record_wrap_subkey()
        .unwrap()
}

fn record_id() -> RecordId {
    "6f1d2c3b-4a59-4e68-8f7a-0b1c2d3e4f50".parse().unwrap()
}

fn other_id() -> RecordId {
    "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d".parse().unwrap()
}

fn address() -> Address {
    Address::parse("Alpha.Meep.Personal.Identity.Names").unwrap()
}

fn unreadable(id: RecordId) -> Error {
    Error::Unreadable { id }
}

/// Open `body || tag` directly with the cipher.
fn open_directly(key: &[u8; 32], nonce: [u8; NONCE_LEN], aad: &[u8], sealed: &[u8]) -> Vec<u8> {
    let cipher = XChaCha20Poly1305::new_from_slice(key).unwrap();
    let (body, tag) = sealed.split_at(sealed.len() - TAG_LEN);
    let mut buffer = body.to_vec();
    cipher
        .decrypt_inout_detached(
            &XNonce::from(nonce),
            aad,
            buffer.as_mut_slice().into(),
            &Tag::try_from(tag).unwrap(),
        )
        .expect("opens with the expected key and associated data");
    buffer
}

#[test]
fn the_labels_and_sizes_are_the_chosen_ones() {
    assert_eq!(RECORD_KEY_AAD_LABEL, b"meep/record-key/v1");
    assert_eq!(CONTENT_AAD_LABEL, b"meep/record-content/v1");
    assert_eq!(NONCE_LEN, 24);
    assert_eq!(TAG_LEN, 16);
    assert_eq!(WRAPPED_KEY_LEN, 48);
}

/// D44: the wrapped key opens under the subkey with `meep/record-key/v1` and the 16 raw bytes of
/// the record id as associated data, and holds the record key.
#[test]
fn a_wrapped_key_is_bound_to_its_record_id() {
    let subkey = Subkey::from_bytes(subkey_bytes());
    let wrapped = wrap_key(&subkey, &record_id(), &RecordKey::from_bytes(key_bytes())).unwrap();
    let aad = [RECORD_KEY_AAD_LABEL, record_id().as_uuid().as_bytes()].concat();
    let opened = open_directly(
        &subkey_bytes(),
        wrapped.wrap_nonce,
        &aad,
        &wrapped.wrapped_key,
    );
    assert_eq!(opened, key_bytes());
}

/// D44, D45: content opens under the record key with `meep/record-content/v1`, the 16 raw bytes of
/// the record id and the address as written as associated data. The ciphertext is the content's
/// length plus the tag, and the content does not appear in it.
#[test]
fn content_is_sealed_with_the_records_own_key_bound_to_id_and_address() {
    let key = RecordKey::from_bytes(key_bytes());
    let sealed = seal_content(&key, &record_id(), &address(), CONTENT).unwrap();
    assert_eq!(sealed.content_ct.len(), CONTENT.len() + TAG_LEN);
    assert!(
        !sealed
            .content_ct
            .windows(9)
            .any(|w| CONTENT.windows(9).any(|c| c == w)),
        "no run of 9 content bytes appears in the ciphertext"
    );
    let aad = [
        CONTENT_AAD_LABEL,
        record_id().as_uuid().as_bytes(),
        address().as_str().as_bytes(),
    ]
    .concat();
    let opened = open_directly(&key_bytes(), sealed.content_nonce, &aad, &sealed.content_ct);
    assert_eq!(opened, CONTENT);
}

#[test]
fn a_record_key_round_trips_through_its_wrap() {
    let key = RecordKey::generate();
    let wrapped = wrap_key(&wrap_subkey(), &record_id(), &key).unwrap();
    let back = unwrap_key(&wrap_subkey(), &record_id(), &wrapped).unwrap();
    assert!(back.ct_eq(&key));
}

/// Moving a wrapped key to another record, using another store's subkey, or changing any byte
/// makes it unreadable.
#[test]
fn a_moved_or_changed_wrapped_key_is_unreadable() {
    let wrapped = wrap_key(&wrap_subkey(), &record_id(), &RecordKey::generate()).unwrap();
    assert_eq!(
        unwrap_key(&wrap_subkey(), &other_id(), &wrapped).unwrap_err(),
        unreadable(other_id())
    );
    let other_store = DataKey::from_bytes([1u8; 32]).record_wrap_subkey().unwrap();
    assert_eq!(
        unwrap_key(&other_store, &record_id(), &wrapped).unwrap_err(),
        unreadable(record_id())
    );
    for i in 0..WRAPPED_KEY_LEN {
        let mut changed = wrapped.clone();
        changed.wrapped_key[i] ^= 0x01;
        assert_eq!(
            unwrap_key(&wrap_subkey(), &record_id(), &changed).unwrap_err(),
            unreadable(record_id()),
            "byte {i}"
        );
    }
    let mut changed = wrapped.clone();
    changed.wrap_nonce[0] ^= 0x01;
    assert_eq!(
        unwrap_key(&wrap_subkey(), &record_id(), &changed).unwrap_err(),
        unreadable(record_id())
    );
}

#[test]
fn content_round_trips() {
    let key = RecordKey::generate();
    for content in [CONTENT, b"".as_slice()] {
        let sealed = seal_content(&key, &record_id(), &address(), content).unwrap();
        let opened = open_content(&key, &record_id(), &address(), &sealed).unwrap();
        assert_eq!(opened, content);
    }
}

/// Moving the ciphertext to another record id or address, even one that differs only in case,
/// opening it with another record's key, or changing any byte makes it unreadable (FR-009).
#[test]
fn moved_or_changed_content_is_unreadable() {
    let key = RecordKey::generate();
    let sealed = seal_content(&key, &record_id(), &address(), CONTENT).unwrap();
    assert_eq!(
        open_content(&key, &other_id(), &address(), &sealed).unwrap_err(),
        unreadable(other_id())
    );
    for moved in [
        "Alpha.Meep.Personal.Identity.Other",
        "alpha.meep.personal.identity.names",
    ] {
        let moved = Address::parse(moved).unwrap();
        assert_eq!(
            open_content(&key, &record_id(), &moved, &sealed).unwrap_err(),
            unreadable(record_id()),
            "{}",
            moved.as_str()
        );
    }
    assert_eq!(
        open_content(&RecordKey::generate(), &record_id(), &address(), &sealed).unwrap_err(),
        unreadable(record_id())
    );
    for i in 0..sealed.content_ct.len() {
        let mut changed = sealed.clone();
        changed.content_ct[i] ^= 0x01;
        assert_eq!(
            open_content(&key, &record_id(), &address(), &changed).unwrap_err(),
            unreadable(record_id()),
            "byte {i}"
        );
    }
    let mut changed = sealed.clone();
    changed.content_nonce[0] ^= 0x01;
    assert_eq!(
        open_content(&key, &record_id(), &address(), &changed).unwrap_err(),
        unreadable(record_id())
    );
    let short = SealedContent {
        content_ct: vec![0u8; TAG_LEN - 1],
        content_nonce: sealed.content_nonce,
    };
    assert_eq!(
        open_content(&key, &record_id(), &address(), &short).unwrap_err(),
        unreadable(record_id())
    );
}

/// Each record has a different key, and each seal and each wrap draws a fresh nonce.
#[test]
fn keys_and_nonces_are_fresh() {
    let keys: Vec<RecordKey> = (0..200).map(|_| RecordKey::generate()).collect();
    for (i, a) in keys.iter().enumerate() {
        for b in &keys[i + 1..] {
            assert!(!a.ct_eq(b), "two records got the same key");
        }
    }
    let key = RecordKey::from_bytes(key_bytes());
    let first = seal_content(&key, &record_id(), &address(), CONTENT).unwrap();
    let second = seal_content(&key, &record_id(), &address(), CONTENT).unwrap();
    assert_ne!(first.content_nonce, second.content_nonce);
    assert_ne!(first.content_ct, second.content_ct);
    let one: WrappedRecordKey = wrap_key(&wrap_subkey(), &record_id(), &key).unwrap();
    let two = wrap_key(&wrap_subkey(), &record_id(), &key).unwrap();
    assert_ne!(one.wrap_nonce, two.wrap_nonce);
    assert_ne!(one.wrapped_key, two.wrapped_key);
}

/// A record key never shows its bytes.
#[test]
fn a_record_key_is_redacted() {
    assert_eq!(
        format!("{:?}", RecordKey::from_bytes(key_bytes())),
        "RecordKey(<redacted>)"
    );
}
