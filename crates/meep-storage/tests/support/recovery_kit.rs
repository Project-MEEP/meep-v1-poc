//! Folders a restore can leave, on the persistence model, with real slot files (7c2b3: start recovery,
//! the key path and M6b's sweep). Each store's `store.keys` is made by the product's own `slots::create`
//! in a temporary folder and read back, so its store id reads and its recovery key opens it; each
//! `store.db` is synthetic bytes (no store is opened here). The folders are created directly, as a
//! test fixture, in the shape the restore's own steps leave. Synthetic values only.
#![allow(dead_code)]

use super::model_fs::ModelFs;
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::ids::StoreId;
use meep_storage::keychain::{ComputerId, KeychainKey};
use meep_storage::keys::DataKey;
use meep_storage::recovery::RecoveryKey;
use meep_storage::restore::record::{Hashes, Phase, RestoreRecord, SafetyCopy, encode, file_name};
use meep_storage::slots;
use sha2::{Digest, Sha256};
use std::path::Path;

/// One store: its id, its two files' bytes and its recovery key.
pub struct Made {
    pub id: StoreId,
    pub db: Vec<u8>,
    pub keys: Vec<u8>,
    pub recovery: RecoveryKey,
}

impl Made {
    pub fn hashes(&self) -> Hashes {
        Hashes {
            db: Sha256::digest(&self.db).into(),
            keys: Sha256::digest(&self.keys).into(),
            log: None,
        }
    }
}

/// A store with real slots, whose `store.db` is the synthetic `db`.
pub fn made(db: &[u8]) -> Made {
    let tmp = tempfile::tempdir().expect("temporary folder");
    let id = StoreId::new();
    let recovery = RecoveryKey::generate();
    let clock = FixedClock::new(parse_rfc3339("2026-12-09T10:11:12Z").expect("time"));
    slots::create(
        tmp.path(),
        &id,
        &DataKey::from_bytes(rand::random()),
        &KeychainKey::from_bytes(rand::random()),
        &recovery,
        &clock,
    )
    .expect("slots");
    let keys = std::fs::read(tmp.path().join("store.keys")).expect("store.keys");
    Made {
        id,
        db: db.to_vec(),
        keys,
        recovery,
    }
}

/// The store folder's root in the model.
pub fn root() -> &'static Path {
    Path::new("store")
}

/// A safety copy's folder name, as Q7 names it.
pub const STAMP: &str = "20261209T101112Z";

/// The record of a restore from `old` to `new` in `phase`, written on `computer`.
pub fn record(
    generation: u64,
    phase: Phase,
    computer: ComputerId,
    old: &Made,
    new: &Made,
) -> RestoreRecord {
    RestoreRecord {
        generation,
        phase,
        old_store_id: old.id,
        new_store_id: new.id,
        old_files: old.hashes(),
        staged_files: (phase != Phase::Prepared).then(|| new.hashes()),
        computer_id: computer,
        adopted_by_recovery_key: false,
        keychain_pending: Vec::new(),
        safety: (phase == Phase::Committed || phase == Phase::Done).then(|| SafetyCopy {
            folder: ["safety/", STAMP].concat(),
            old_store_id: old.id,
            hashes: old.hashes(),
            verified: true,
        }),
    }
}

/// The folder a restore in `phase` leaves with its record at generation 3: before Swapping the old
/// store in place and the new one staged; from Swapping on the old store aside in `restore.old/` and
/// the new one in place.
pub fn folder(phase: Phase, computer: ComputerId, old: &Made, new: &Made) -> ModelFs {
    let fs = ModelFs::new(root());
    let r = record(3, phase, computer, old, new);
    fs.put(&file_name(3), &encode(&r).expect("record"));
    match phase {
        Phase::Prepared | Phase::Staged => {
            fs.put("store.db", &old.db);
            fs.put("store.keys", &old.keys);
            fs.put_dir("restore.staging");
            fs.put("restore.staging/store.db", &new.db);
            fs.put("restore.staging/store.keys", &new.keys);
        }
        _ => {
            fs.put("store.db", &new.db);
            fs.put("store.keys", &new.keys);
            fs.put_dir("restore.old");
            fs.put("restore.old/store.db", &old.db);
            fs.put("restore.old/store.keys", &old.keys);
        }
    }
    fs
}

/// Name `ids` in `restored-keys/`, as the restores that made or replaced their keychain entries did
/// (D198). Created directly.
pub fn list_restored_keys(fs: &ModelFs, ids: &[StoreId]) {
    fs.put_dir("restored-keys");
    for id in ids {
        fs.put(&["restored-keys/", &id.to_string()].concat(), b"");
    }
}

/// A settled folder: the live store, and one earlier safety copy, with no record.
pub fn settled(live: &Made, copy: &Made) -> ModelFs {
    let fs = ModelFs::new(root());
    fs.put("store.db", &live.db);
    fs.put("store.keys", &live.keys);
    fs.put_dir("safety");
    fs.put_dir("safety/20200101T000000Z");
    fs.put("safety/20200101T000000Z/store.db", &copy.db);
    fs.put("safety/20200101T000000Z/store.keys", &copy.keys);
    fs
}
