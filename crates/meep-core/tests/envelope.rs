//! The record envelope (spec 002 T060, and T055's rules for the envelope itself; FR-006, FR-007,
//! R9). data-model.md records.id, records.address, records.provenance, records.authority,
//! records.created_at, records.updated_at. That every saved record carries it, with the store's
//! one account ID, is `crates/meep-storage/tests/envelope.rs`, with the record store (T055, T062).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::address::Address;
use meep_core::envelope::{AUTHORITY, Envelope, Provenance};
use meep_core::ids::{AccountId, RecordId};
use proptest::prelude::*;
use time::OffsetDateTime;

/// The synthetic fixture addresses (tests/fixtures/records.json).
const ADDRESSES: [&str; 2] = [
    "Alpha.Meep.Personal.Identity.Names",
    "Alpha.Meep.Personal.Notes.Sample",
];

/// The provenance texts data-model.md allows, in its order.
const STORED: [&str; 3] = ["entered", "imported", "restored"];

/// The last second of the year 9999, the latest time `time` represents by default.
const LATEST: i64 = 253_402_300_799;

fn envelope(provenance: Provenance, address: &str, created: i64, changed: i64) -> Envelope {
    Envelope {
        id: RecordId::new(),
        account_id: AccountId::new(),
        address: Address::parse(address).unwrap(),
        provenance,
        created_at: OffsetDateTime::from_unix_timestamp(created).unwrap(),
        updated_at: OffsetDateTime::from_unix_timestamp(changed).unwrap(),
    }
}

/// `records.authority` holds this text on every record (FR-006).
#[test]
fn the_authority_text_is_none() {
    assert_eq!(AUTHORITY, "none");
}

/// The provenance texts are exactly data-model.md's set, and each reads back as itself.
#[test]
fn provenance_text_is_the_data_model_set() {
    let texts: Vec<&str> = Provenance::ALL.iter().map(|p| p.as_str()).collect();
    assert_eq!(texts, STORED);
    for provenance in Provenance::ALL {
        assert_eq!(
            Provenance::from_stored(provenance.as_str()),
            Some(provenance)
        );
    }
}

/// Features keep using the ports path; it names the same types.
#[test]
fn the_ports_envelope_is_this_envelope() {
    let envelope: meep_core::ports::Envelope = envelope(Provenance::Entered, ADDRESSES[0], 0, 0);
    let provenance: meep_core::ports::Provenance = envelope.provenance;
    assert_eq!(provenance, Provenance::Entered);
}

/// The display label "Alpha" is never an account ID, and each new account ID is random (FR-007).
#[test]
fn the_label_alpha_is_not_an_account_id() {
    assert!("Alpha".parse::<AccountId>().is_err());
    assert_ne!(AccountId::new(), AccountId::new());
}

proptest! {
    /// Whatever its other fields, an envelope says Meep claims no authority over the record,
    /// and its provenance stores as one of the three words (FR-006).
    #[test]
    fn every_envelope_claims_no_authority(
        p in 0..Provenance::ALL.len(),
        a in 0..ADDRESSES.len(),
        created in 0..=LATEST,
        changed in 0..=LATEST,
    ) {
        let envelope = envelope(Provenance::ALL[p], ADDRESSES[a], created, changed);
        prop_assert_eq!(envelope.authority(), "none");
        prop_assert_eq!(envelope.provenance.as_str(), STORED[p]);
    }

    /// Only the three words are a provenance; any other text is not.
    #[test]
    fn only_the_three_words_are_a_provenance(text in "\\PC{0,12}") {
        prop_assert_eq!(
            Provenance::from_stored(&text).is_some(),
            STORED.contains(&text.as_str())
        );
    }

    /// The match is exact: the store writes only the lower-case words.
    #[test]
    fn a_changed_case_is_not_a_provenance(p in 0..STORED.len(), first in any::<bool>()) {
        let word = STORED[p];
        let changed = if first {
            let mut chars = word.chars();
            let head = chars.next().unwrap().to_ascii_uppercase();
            std::iter::once(head).chain(chars).collect::<String>()
        } else {
            word.to_ascii_uppercase()
        };
        prop_assert_eq!(Provenance::from_stored(&changed), None);
    }
}
