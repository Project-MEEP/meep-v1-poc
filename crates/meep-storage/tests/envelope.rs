//! Every saved record carries the whole envelope (spec 002 T055, the saved-record part; FR-006,
//! FR-007, R9). data-model.md records.id, records.address, records.provenance, records.authority,
//! records.created_at, records.updated_at: whatever is saved, every record the store lists and
//! reads back has an id, the store's one account ID, its address as written, its provenance,
//! `authority` equal to `none` and both timestamps. The envelope's own rules are
//! `crates/meep-core/tests/envelope.rs`. Synthetic values only; keys are random (PL-57).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::address::Address;
use meep_core::clock::{Clock, FixedClock};
use meep_core::ports::{Provenance, RecordStore};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::store::Store;
use proptest::prelude::*;
use std::sync::Arc;

/// The synthetic fixture addresses (tests/fixtures/records.json), in the case they are written.
const ADDRESSES: [&str; 2] = [
    "Alpha.Meep.Personal.Identity.Names",
    "Alpha.Meep.Personal.Notes.Sample",
];

proptest! {
    // Each case makes a store; a few cases cover the shapes without slowing the suite.
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn every_saved_record_carries_the_whole_envelope(
        saves in prop::collection::vec(
            (0..ADDRESSES.len(), 0..Provenance::ALL.len(), prop::collection::vec(any::<u8>(), 0..64)),
            1..8,
        )
    ) {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(support::clock());
        let data_key = DataKey::from_bytes(rand::random());
        let store = Store::create(dir.path(), &data_key.db_key().unwrap(), clock.as_ref()).unwrap();
        let account_id = store.header().unwrap().account_id;
        let records = Records::new(
            store,
            data_key.record_wrap_subkey().unwrap(),
            clock.clone() as Arc<dyn Clock>,
            Access::ReadWrite,
        )
        .unwrap();
        for address in ADDRESSES {
            records.register_address(Address::parse(address).unwrap()).unwrap();
        }
        let mut saved = Vec::new();
        for (address, provenance, content) in &saves {
            let provenance = Provenance::ALL[*provenance];
            let envelope = records
                .save(ADDRESSES[*address], content.clone(), provenance, vec![])
                .unwrap();
            saved.push((envelope, ADDRESSES[*address], provenance, content.clone()));
        }
        let listed = records.list(None);
        prop_assert_eq!(listed.len(), saves.len());
        for (envelope, address, provenance, content) in saved {
            let read = records.read(envelope.id).unwrap();
            prop_assert_eq!(&read.envelope, &envelope);
            prop_assert_eq!(read.content, content);
            prop_assert!(listed.contains(&envelope));
            prop_assert_eq!(envelope.account_id, account_id);
            prop_assert_eq!(envelope.address.as_str(), address);
            prop_assert_eq!(envelope.provenance, provenance);
            prop_assert_eq!(envelope.authority(), "none");
            prop_assert_eq!(envelope.created_at, FixedClock::now(&clock));
            prop_assert_eq!(envelope.updated_at, envelope.created_at);
        }
    }
}
