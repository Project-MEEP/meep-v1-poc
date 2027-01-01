//! Helpers for the restore's prepare tests (spec 002 T093, T097; directive 7c2b, 7c2b2). Each kit is a
//! store made by using the product: `startup::start` creates it in a temporary folder, with a keychain
//! kept in one file (`FileKeyStore`, test-only), and its records are saved through the record store. A
//! backup of it is made by the product's own builder and previewed by the product's own preview. Only
//! the free-space probe and the logging around the keychain are test doubles. Needs the test-only
//! `failpoints` feature (meep-backup and the sample fragments). Synthetic values only.
#![allow(dead_code)]

use meep_backup::build_archive;
use meep_backup::restore_check::{Preview, restore_preview};
use meep_core::address::Address;
use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
use meep_core::errors::{Cause, Error};
use meep_core::fragment::BackupFragment;
use meep_core::ids::{RecordId, StoreId};
use meep_core::ports::{Provenance, Record, RecordStore};
use meep_core::restore::{PreviewPin, ReplaceConfirmation};
use meep_core::testing::SampleFragment;
use meep_storage::keychain::{ComputerId, FileKeyStore, KeyStore, KeychainKey, StoreIds};
use meep_storage::keys::DataKey;
use meep_storage::records::{Access, Records};
use meep_storage::recovery::RecoveryKey;
use meep_storage::restore::space::FreeSpace;
use meep_storage::slots;
use meep_storage::startup::{self, OpenStore, Recovery, Started};
use meep_storage::store::Store;
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
pub const TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";
pub const README: &str = "Synthetic read-me for the restore tests.\n";
/// A time with nanoseconds, so a restore that kept less precision would show (R7 Q7).
pub const AT: &str = "2026-12-09T10:11:12.123456789Z";

pub fn clock() -> Arc<FixedClock> {
    Arc::new(FixedClock::new(parse_rfc3339(AT).expect("AT is RFC 3339")))
}

/// The keychain in a file, with every call logged by name and store id, and calls that can be told
/// to fail as an unreachable or refusing keychain does.
pub struct LogKeys {
    inner: FileKeyStore,
    pub calls: RefCell<Vec<String>>,
    /// `computer_id` answers "none".
    pub hide_computer_id: Cell<bool>,
    /// `set` fails.
    pub refuse_set: Cell<bool>,
    pub refuse_get: Cell<bool>,
    /// `delete` fails.
    pub refuse_delete: Cell<bool>,
    /// `delete` of these ids fails; the others succeed.
    pub refuse_delete_of: RefCell<std::collections::BTreeSet<StoreId>>,
}

impl LogKeys {
    pub fn at(path: &Path) -> LogKeys {
        LogKeys {
            inner: FileKeyStore::at(path),
            calls: RefCell::new(Vec::new()),
            hide_computer_id: Cell::new(false),
            refuse_set: Cell::new(false),
            refuse_get: Cell::new(false),
            refuse_delete: Cell::new(false),
            refuse_delete_of: RefCell::new(std::collections::BTreeSet::new()),
        }
    }

    /// The store ids the keychain holds an entry for.
    pub fn store_ids(&self) -> Vec<StoreId> {
        self.inner.store_ids().expect("keychain file")
    }

    pub fn take_calls(&self) -> Vec<String> {
        self.calls.take()
    }

    fn log(&self, call: &str, id: &StoreId) {
        self.calls.borrow_mut().push(format!("{call} {id}"));
    }
}

impl KeyStore for LogKeys {
    fn get(&self, store_id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        self.log("get", store_id);
        if self.refuse_get.get() {
            return Err(Error::StoreOpenFailed { cause: Cause::None });
        }
        self.inner.get(store_id)
    }

    fn set(&self, store_id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
        self.log("set", store_id);
        if self.refuse_set.get() {
            return Err(Error::StoreOpenFailed { cause: Cause::None });
        }
        self.inner.set(store_id, key)
    }

    fn delete(&self, store_id: &StoreId) -> Result<(), Error> {
        self.log("delete", store_id);
        if self.refuse_delete.get() || self.refuse_delete_of.borrow().contains(store_id) {
            return Err(Error::StoreOpenFailed { cause: Cause::None });
        }
        self.inner.delete(store_id)
    }

    fn computer_id(&self) -> Result<Option<ComputerId>, Error> {
        if self.hide_computer_id.get() {
            return Ok(None);
        }
        self.inner.computer_id()
    }

    fn set_computer_id(&self, id: &ComputerId) -> Result<(), Error> {
        self.inner.set_computer_id(id)
    }

    fn store_ids(&self) -> StoreIds {
        KeyStore::store_ids(&self.inner)
    }
}

/// A volume with far more room than any test needs (D168).
pub struct Plenty;

impl FreeSpace for Plenty {
    fn free_bytes(&self, _: &Path) -> io::Result<u64> {
        Ok(1 << 40)
    }
}

/// A volume whose free space is read from a list, one value per call: P1's, then P6's (D168).
pub struct Scripted(pub RefCell<VecDeque<u64>>);

impl Scripted {
    pub fn new(values: &[u64]) -> Scripted {
        Scripted(RefCell::new(values.iter().copied().collect()))
    }
}

impl FreeSpace for Scripted {
    fn free_bytes(&self, _: &Path) -> io::Result<u64> {
        self.0
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| io::Error::other("no more free-space readings"))
    }
}

/// A store made by using the product in a temporary folder, and its keychain.
pub struct Kit {
    _tmp: tempfile::TempDir,
    pub dir: PathBuf,
    pub keys: LogKeys,
    pub clock: Arc<FixedClock>,
}

impl Kit {
    /// A new, empty store: the first start creates it, and makes this computer's id.
    pub fn new() -> Kit {
        let tmp = tempfile::tempdir().expect("temporary folder");
        let dir = tmp.path().join("store");
        let keys = LogKeys::at(&tmp.path().join("keychain.json"));
        let kit = Kit {
            dir,
            keys,
            clock: clock(),
            _tmp: tmp,
        };
        drop(kit.records());
        kit
    }

    /// `new`, made under the data key `bytes` so a test can reach inside the store: laid out directly as a
    /// first run leaves it (as `startup_kit::made_store`), then started once, which makes this computer's id.
    pub fn with_data_key(bytes: [u8; 32]) -> Kit {
        let tmp = tempfile::tempdir().expect("temporary folder");
        let dir = tmp.path().join("store");
        std::fs::create_dir(&dir).expect("store folder");
        let keys = LogKeys::at(&tmp.path().join("keychain.json"));
        let clock = clock();
        let data_key = DataKey::from_bytes(bytes);
        let store = Store::create(&dir, &data_key.db_key().expect("db key"), clock.as_ref());
        let id = store.expect("store").header().expect("header").store_id;
        let keychain: [u8; 32] = rand::random();
        slots::create(
            &dir,
            &id,
            &data_key,
            &KeychainKey::from_bytes(keychain),
            &RecoveryKey::generate(),
            clock.as_ref(),
        )
        .expect("slots");
        keys.set(&id, &KeychainKey::from_bytes(keychain))
            .expect("keychain entry");
        let kit = Kit {
            dir,
            keys,
            clock,
            _tmp: tmp,
        };
        drop(kit.records());
        kit
    }

    /// Start the store and take its record store, with the sample addresses registered.
    pub fn records(&self) -> Records {
        let open = match startup::start(
            &self.dir,
            &self.keys,
            Recovery::NotGiven,
            self.clock.as_ref(),
        ) {
            Ok(Started::Created { mut setup }) => {
                let printed = setup.show_once().expect("first display").printed();
                setup.confirm_first_run(&printed).expect("confirmed")
            }
            Ok(Started::Opened(open)) => open,
            Ok(Started::Recovered { .. }) => panic!("the keychain opens a kit's store"),
            Err(refusal) => panic!("start refused: {refusal:?}"),
        };
        self.records_of(open)
    }

    /// The record store of a store `open`ed again (after a refused or cancelled restore).
    pub fn records_of(&self, open: OpenStore) -> Records {
        let records = open.into_records(self.clock.clone()).expect("record store");
        register(&records);
        records
    }

    /// Every file in the store folder, with its SHA-256: what "nothing changed" compares. The lock and the
    /// database's own side files are left out: SQLite makes and removes them as the store opens and
    /// closes, and they are never evidence (WDP-7c V6).
    pub fn listing(&self) -> BTreeMap<String, [u8; 32]> {
        let mut out = BTreeMap::new();
        walk(&self.dir, "", &mut out);
        for name in ["store.lock", "store.db-wal", "store.db-shm"] {
            out.remove(name);
        }
        out
    }

    /// `listing`, with the one thing a rolled-back restore may leave taken out: `restored-keys/`, holding
    /// only empty files named by a store id (D198). Anything else in it fails here.
    pub fn listing_but_restored_keys(&self) -> BTreeMap<String, [u8; 32]> {
        let empty: [u8; 32] = Sha256::digest(b"").into();
        let mut out = self.listing();
        out.retain(|name, hash| match name.strip_prefix("restored-keys/") {
            None => true,
            Some("") => false,
            Some(id) => {
                assert!(id.parse::<StoreId>().is_ok(), "not a store id: {name}");
                assert_eq!(*hash, empty, "not empty: {name}");
                false
            }
        });
        out
    }

    /// The store ids `restored-keys/` names (D198).
    pub fn restored_keys(&self) -> Vec<StoreId> {
        let Ok(entries) = std::fs::read_dir(self.dir.join("restored-keys")) else {
            return Vec::new();
        };
        let mut ids: Vec<StoreId> = entries
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .map(|name| name.parse().expect("a store id"))
            .collect();
        ids.sort();
        ids
    }

    /// The restore's own names in the store folder: a record generation, its temporary file, or a
    /// restore folder.
    pub fn restore_names(&self) -> Vec<String> {
        self.listing()
            .into_keys()
            .filter(|n| n.starts_with("store.restore.") || n.starts_with("restore."))
            .collect()
    }

    /// The live store's id.
    pub fn store_id(&self) -> StoreId {
        slots::read(&self.dir).expect("slot file").store_id
    }
}

/// The registry of a store that knows the two sample addresses, for a preview that has no record store.
pub fn registry() -> meep_core::change_log::Registry {
    let mut registry = meep_core::change_log::Registry::new();
    for address in [NOTES, TASKS] {
        registry
            .register_address(&Address::parse(address).expect("address"))
            .expect("register");
    }
    registry
}

/// Register the sample addresses on `records`.
pub fn register(records: &Records) {
    for address in [NOTES, TASKS] {
        records
            .register_address(Address::parse(address).expect("address"))
            .expect("register");
    }
}

/// Files in the store folder that are listed by name only.
const UNREAD: [&str; 3] = ["store.lock", "store.db-wal", "store.db-shm"];

fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, [u8; 32]>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let entry = entry.expect("entry");
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type().expect("type");
        if kind.is_dir() {
            out.insert(format!("{name}/"), [0; 32]);
            walk(&entry.path(), &format!("{name}/"), out);
        } else if UNREAD.contains(&name.as_str()) || !(kind.is_file() || kind.is_symlink()) {
            // The lock is held open by the running Meep (Windows refuses a read), and SQLite's side
            // files change as it pleases; only their names are listed. So is a named pipe's: reading
            // one waits for ever.
            out.insert(name, [0; 32]);
        } else {
            let bytes = std::fs::read(entry.path()).expect("read");
            out.insert(name, Sha256::digest(&bytes).into());
        }
    }
}

/// The two sample fragments.
pub fn fragments() -> (SampleFragment, SampleFragment) {
    (SampleFragment::notes(), SampleFragment::tasks())
}

/// Save a synthetic note or task.
pub fn save(records: &Records, address: &str, text: &str, provenance: Provenance) -> RecordId {
    records
        .save(address, text.as_bytes().to_vec(), provenance, Vec::new())
        .expect("save")
        .id
}

/// Three notes and one task, one of them imported and one updated later, so ids, both times and
/// provenance all vary.
pub fn seed(records: &Records, clock: &FixedClock) {
    save(records, NOTES, "synthetic note one", Provenance::Entered);
    save(records, NOTES, "synthetic note two", Provenance::Imported);
    let id = save(records, NOTES, "synthetic note three", Provenance::Entered);
    clock.set(clock.now() + time::Duration::milliseconds(1500));
    let before = records.read(id).expect("read").envelope.updated_at;
    records
        .update(
            id,
            before,
            b"synthetic note three, changed".to_vec(),
            Vec::new(),
        )
        .expect("update");
    save(records, TASKS, "synthetic task", Provenance::Entered);
}

/// A backup of `records` as it is now, made by the product's own builder.
pub fn backup(records: &Records) -> Vec<u8> {
    let (notes, tasks) = fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    build_archive(&records.snapshot().expect("snapshot"), &fragments, README).expect("archive")
}

/// The preview of restoring `bytes` into `records`, by the product's own preview. A live store whose
/// snapshot cannot be taken is passed as that, as the shell passes it (D197).
pub fn preview(records: &Records, bytes: &[u8]) -> Preview {
    let (notes, tasks) = fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let source = &mut std::io::Cursor::new(bytes.to_vec());
    let registry = records.registry_copy().expect("registry");
    records
        .read_live(|live| restore_preview(live, source, &fragments, &registry))
        .expect("preview")
}

/// The preview's pin; the backup must be ready.
pub fn pin(records: &Records, bytes: &[u8]) -> PreviewPin {
    preview(records, bytes).pin.expect("a ready backup")
}

pub fn replace() -> ReplaceConfirmation {
    ReplaceConfirmation::Typed(meep_core::restore::REPLACE_EVERYTHING.to_string())
}

/// "Replace everything" typed twice on the preview `pin` pins, as a backup of another account needs (D167
/// C1 b).
pub fn replace_twice(pin: &PreviewPin) -> ReplaceConfirmation {
    let words = meep_core::restore::REPLACE_EVERYTHING;
    ReplaceConfirmation::typed_twice(words, words, pin).expect("the exact words, twice")
}

/// Every record a store holds, read, in id order.
pub fn all(records: &Records) -> Vec<Record> {
    let mut out: Vec<Record> = records
        .list(None)
        .iter()
        .map(|e| records.read(e.id).expect("read"))
        .collect();
    out.sort_by_key(|r| r.envelope.id);
    out
}

/// The staged store in `<dir>/restore.staging/`, opened read-only with the key its keychain entry
/// holds: a reader of what prepare built, as a later open would read it.
pub fn staged(dir: &Path, keys: &dyn KeyStore, clock: Arc<dyn Clock>) -> Records {
    let folder = dir.join("restore.staging");
    let data_key = slots::unwrap_with_keychain(&folder, keys)
        .expect("staged slots")
        .expect("the staged store's keychain entry");
    let store = Store::open_read_only(&folder, &data_key.db_key().expect("db key"))
        .expect("the staged store opens");
    Records::new(
        store,
        data_key.record_wrap_subkey().expect("subkey"),
        clock,
        Access::ReadOnly,
    )
    .expect("record store")
}
