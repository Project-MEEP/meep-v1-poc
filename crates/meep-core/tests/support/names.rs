//! Spec 001 T009, T012. Synthetic fixtures and the foundation's own ports.
use meep_core::{address::Address, clock::FixedClock, ports::ChangeLog, testing::FakeStore};
use std::sync::Arc;
use time::macros::datetime;

pub const ADDRESS: &str = "Alpha.Meep.Personal.Identity.Names";

pub fn store() -> FakeStore {
    let store = FakeStore::new(Arc::new(FixedClock::new(datetime!(2026-11-22 08:00 UTC))));
    store
        .register_address(Address::parse(ADDRESS).unwrap())
        .unwrap();
    store
}

pub fn names() -> [serde_json::Value; 5] {
    serde_json::from_str(include_str!("../../../../tests/fixtures/names.json")).unwrap()
}
