//! The record alias in the store (spec 002 T128, the parts that need the record store; FR-048,
//! LOG-01 item 5, R8, D41 to D43). data-model.md records.alias: kept in `records.alias`, in the
//! alias shape, random even for identical content, unique among records, and never one a log
//! entry has named, so a deleted record's alias is never given to another (D43-A). That it
//! resolves to nothing after delete is Phase 5 (T064, T069). Synthetic values only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use meep_core::alias::Alias;
use meep_core::clock::parse_rfc3339;
use meep_core::ports::{Actor, EventKind, Outcome};
use meep_storage::log_store::{self, NewEntry};
use meep_storage::records;
use rusqlite::Connection;

/// An empty change log and `records` table on an in-memory database.
fn tables() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    let tx = conn.transaction().unwrap();
    log_store::create(&tx).unwrap();
    records::create(&tx).unwrap();
    tx.commit().unwrap();
    conn
}

fn named_in_log(conn: &mut Connection, alias: &Alias) {
    let tx = conn.transaction().unwrap();
    log_store::append(
        &tx,
        NewEntry {
            ts: parse_rfc3339(support::CREATED_AT).unwrap(),
            record_alias: Some(alias.as_str().to_string()),
            actor: Actor::Owner,
            outcome: Outcome::Ok,
            kind: EventKind::new("record_deleted"),
            details: Vec::new(),
        },
    )
    .unwrap();
    tx.commit().unwrap();
}

#[test]
fn an_alias_named_by_the_log_or_held_by_a_record_is_taken() {
    let mut conn = tables();
    let logged = Alias::new();
    let held = Alias::new();
    let free = Alias::new();
    assert!(!records::alias_taken(&conn, &logged).unwrap());
    named_in_log(&mut conn, &logged);
    conn.execute(
        "INSERT INTO records (id, alias, address, provenance, authority, created_at, updated_at,
            content_ct, content_nonce) VALUES ('synthetic-id', ?1, 'Alpha.Meep.Personal.Notes.Sample',
            'entered', 'none', ?2, ?2, x'00', x'00')",
        (held.as_str(), support::CREATED_AT),
    )
    .unwrap();
    assert!(records::alias_taken(&conn, &logged).unwrap());
    assert!(records::alias_taken(&conn, &held).unwrap());
    assert_eq!(
        records::alias_taken(&conn, &free).unwrap(),
        free == logged || free == held
    );
}

#[test]
fn records_alias_is_unique() {
    let conn = tables();
    let alias = Alias::new();
    let insert = "INSERT INTO records (id, alias, address, provenance, authority, created_at,
        updated_at, content_ct, content_nonce) VALUES (?1, ?2, 'Alpha.Meep.Personal.Notes.Sample',
        'entered', 'none', ?3, ?3, x'00', x'00')";
    conn.execute(insert, ("synthetic-1", alias.as_str(), support::CREATED_AT))
        .unwrap();
    assert!(
        conn.execute(insert, ("synthetic-2", alias.as_str(), support::CREATED_AT))
            .is_err()
    );
}

/// Saved records, read through a second connection to the plaintext test store.
#[cfg(feature = "plaintext-test-store")]
mod saved {
    use meep_core::address::Address;
    use meep_core::alias::Alias;
    use meep_core::ports::{Provenance, RecordStore};
    use meep_storage::keys::DataKey;
    use meep_storage::records::{Access, Records};
    use meep_storage::store::Store;
    use rusqlite::Connection;
    use std::collections::BTreeSet;
    use std::sync::Arc;

    const NOTES: &str = "Alpha.Meep.Personal.Notes.Sample";

    #[test]
    fn every_saved_record_gets_its_own_alias_in_the_alias_shape() {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(super::support::clock());
        let store = Store::create_plaintext(dir.path(), clock.as_ref()).unwrap();
        let data_key = DataKey::from_bytes(rand::random());
        let records = Records::new(
            store,
            data_key.record_wrap_subkey().unwrap(),
            clock,
            Access::ReadWrite,
        )
        .unwrap();
        records
            .register_address(Address::parse(NOTES).unwrap())
            .unwrap();
        // Identical content every time: the alias is never derived from it.
        let ids: Vec<String> = (0..20)
            .map(|_| {
                records
                    .save(NOTES, b"same".to_vec(), Provenance::Entered, vec![])
                    .unwrap()
                    .id
                    .to_string()
            })
            .collect();
        let conn = Connection::open(dir.path().join(super::support::STORE_FILE)).unwrap();
        let mut aliases = BTreeSet::new();
        for id in &ids {
            let alias: String = conn
                .query_row("SELECT alias FROM records WHERE id = ?1", [id], |r| {
                    r.get(0)
                })
                .unwrap();
            assert!(Alias::from_stored(&alias).is_some(), "{alias}");
            assert!(!alias.contains(id.as_str()));
            aliases.insert(alias);
        }
        assert_eq!(aliases.len(), ids.len());
    }
}
