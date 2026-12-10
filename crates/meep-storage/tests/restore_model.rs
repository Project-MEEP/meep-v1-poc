//! The generated model check of a whole restore (spec 002 T095; WDP-7c Revision 5 section 5, V10, V11;
//! Revision 6 M13, M14; directive 7c2b sections 5 and 8, 7c2b3; addendum 7c2b3 section 3: M6 split into
//! M6a and M6b (D190), V10 strict (D189)). The product's own code runs over the persistence model and
//! the model keychain, with doubles only for prepare's database work (one opaque, flushed operation,
//! V10), the import, and the safety copy's verify (SQLite's, proven on real files by
//! `restore_safety.rs`). Each store's `store.keys` is a real slot file (`support::recovery_kit`).
//!
//! Three flows: a full restore (prepare, then commit), a prepare cancelled after Staged, and a prepare
//! refused by R7's comparison. For every flow, a crash after every step; every disk and keychain a power
//! loss may then leave (V10 strict: a finished keychain call is as losable as one in flight); a start on
//! each; and, for every state whose start acts, a second crash after every step of that recovery, every
//! state that leaves, and a final start. Every final state is checked against M1 to M15 (each assertion
//! names its invariant):
//! - M1: never a mix; a record at Committed or later ends with the new store, below it with the old;
//! - M2 and M6a: the old store's keychain entry is never lost (live, or kept for its safety copy), nor an
//!   earlier safety copy's; the new store opens with its entry or the recovery key the owner confirmed;
//! - M3: one store in the store folder, no restore folder holding store files;
//! - M4: every start in this computer's keychain opens (no refusal without a named remedy);
//! - M5: after recovery, a new restore's prepare reaches Staged;
//! - M6b: after a start with no crash, no keychain entry but the kept stores';
//! - M7: a decoy beside the store (`store.db.bak`) is never touched;
//! - M8: after a rollback the old files are byte-identical;
//! - M10: another computer's start refuses and changes nothing, files or keychain;
//! - M12: a second start changes nothing;
//! - M13: when the new store is live, the safety copy holds the old files, byte-identical;
//! - M14: an earlier safety copy is never touched;
//! - M15: the verify finds only the store's two files in `restore.old/` and changes nothing.
//!
//! Needs the test-only `failpoints` feature, so it runs where the `unit` job already runs
//! `cargo test -p meep-storage --features failpoints` (addendum Q5). Synthetic values only.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/model_fs.rs"]
mod model_fs;
#[path = "support/model_keys.rs"]
mod model_keys;
#[path = "support/recovery_kit.rs"]
mod recovery_kit;
#[path = "support/restore_kit.rs"]
mod restore_kit;

use meep_core::errors::{Cause, Error};
use meep_core::fragment::{FormatVersion, RestoreSink, RestoredRecord, Snapshot};
use meep_core::ids::{AccountId, StoreId};
use meep_core::restore::{
    Imported, PreviewPin, REPLACE_EVERYTHING, ReplaceConfirmation, RestoreImport, StoreData,
};
use meep_storage::keychain::KeyStore;
use meep_storage::restore::at_start::{Proceed, at_start};
use meep_storage::restore::commit::{CommitPorts, commit_staged};
use meep_storage::restore::fs::RestoreFs;
use meep_storage::restore::prepare::{NewKeys, Ports, PrepareStore, prepare_staged};
use meep_storage::restore::record::{Phase, RecordRead, read_highest};
use meep_storage::restore::rollback;
use meep_storage::restore::safety::SafetyVerify;
use meep_storage::restore::space::FreeSpace;
use meep_storage::slots;
use model_fs::ModelFs;
use model_keys::ModelKeys;
use recovery_kit::{Made, made, root};
use restore_kit::{OTHER, THIS};
use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

/// The new safety copy's name in these runs (Q7).
const STAMP: &str = "20261209T101112Z";
/// An earlier restore's safety copy, there before this restore (M14).
const EARLIER: &str = "safety/20200101T000000Z";
/// A file beside the store that no restore step names (M7, I21).
const DECOY: &str = "store.db.bak";
const DECOY_BYTES: &[u8] = b"synthetic decoy beside the store";
const NEW_DB: &[u8] = b"synthetic new store.db";

/// The stores of every run: the live (old) one, an earlier safety copy, and the template of the new
/// store's slot file, whose store id each run's prepare chooses.
struct Fixture {
    old: Made,
    earlier: Made,
    template: Made,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| Fixture {
        old: made(b"synthetic old store.db"),
        earlier: made(b"synthetic earlier copy store.db"),
        template: made(NEW_DB),
    })
}

/// A slot file naming `id`: the template's, with its store id replaced (the model opens no store, so
/// only the id it names matters: Z7, M6b).
fn new_keys(id: &StoreId) -> Vec<u8> {
    let template = String::from_utf8(fixture().template.keys.clone()).unwrap();
    template
        .replace(&fixture().template.id.to_string(), &id.to_string())
        .into_bytes()
}

fn io_failed(e: &io::Error) -> Error {
    Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    }
}

/// Prepare's database work: the staged store is two files, written and flushed as one operation (V10).
struct ModelStore<'a> {
    fs: &'a ModelFs,
    mismatch: bool,
}

impl PrepareStore for ModelStore<'_> {
    fn live_is_empty(&self) -> Result<bool, Error> {
        Ok(false)
    }
    fn live_head_seq(&self) -> Result<Option<u64>, Error> {
        Ok(Some(7))
    }
    fn live_store_id(&self) -> Result<StoreId, Error> {
        Ok(fixture().old.id)
    }
    fn close_live(&mut self) -> Result<(), Error> {
        Ok(())
    }
    fn create_staged(
        &mut self,
        folder: &Path,
        id: StoreId,
        _: AccountId,
        _: &NewKeys,
    ) -> Result<(), Error> {
        self.fs
            .write_new(&folder.join("store.db"), NEW_DB)
            .and_then(|()| {
                self.fs
                    .write_new(&folder.join("store.keys"), &new_keys(&id))
            })
            .and_then(|()| self.fs.flush_dir(folder))
            .map_err(|e| io_failed(&e))
    }
    fn fill_staged(
        &mut self,
        fill: &mut dyn FnMut(&dyn RestoreSink) -> Result<(), Error>,
    ) -> Result<(), Error> {
        fill(&Nothing)
    }
    fn verify_staged(&mut self) -> Result<(), Error> {
        Ok(())
    }
    fn compare_staged(&mut self, _: &dyn RestoreImport) -> Result<(), Error> {
        if self.mismatch {
            return Err(Error::RestoreMismatch { count: 1 });
        }
        Ok(())
    }
    fn close_staged(&mut self) -> Result<(), Error> {
        Ok(())
    }
    fn discard_staged(&mut self) {}
}

struct Nothing;

impl RestoreSink for Nothing {
    fn restore(&self, _: RestoredRecord) -> Result<(), Error> {
        Ok(())
    }
}

struct ModelImport(PreviewPin);

impl RestoreImport for ModelImport {
    fn import(&mut self, _: &dyn RestoreSink) -> Result<Imported, Error> {
        Ok(Imported {
            archive_sha256: self.0.archive_sha256,
            store: StoreData {
                account_id: self.0.account_id,
                format_version: FormatVersion::new(1, 0),
            },
            warnings: Vec::new(),
        })
    }
    fn compare(&self, _: &dyn Snapshot) -> Result<(), Error> {
        Ok(())
    }
}

struct Room;

impl FreeSpace for Room {
    fn free_bytes(&self, _: &Path) -> io::Result<u64> {
        Ok(1 << 40)
    }
}

/// The verify's double (M13, M15): the copy must hold exactly the store's two files, the old ones,
/// and the keychain must hold the old store's entry; nothing is written.
struct ModelVerify<'a>(&'a ModelFs);

impl SafetyVerify for ModelVerify<'_> {
    fn verify(&self, folder: &Path, old: &StoreId, keys: &dyn KeyStore) -> Result<(), Error> {
        let steps = self.0.steps();
        let names = self.0.list(folder).map_err(|e| io_failed(&e))?;
        assert_eq!(
            names,
            vec!["store.db".to_string(), "store.keys".to_string()],
            "M15: only the store's two files in the copy"
        );
        let opens = keys.get(old)?.is_some()
            && self.0.read(&folder.join("store.db")).ok() == Some(fixture().old.db.clone());
        assert_eq!(self.0.steps(), steps, "M15: the verify writes nothing");
        if opens {
            Ok(())
        } else {
            Err(Error::RestoreNoSafetyCopy)
        }
    }
}

fn pin() -> PreviewPin {
    PreviewPin {
        archive_sha256: [0x5e; 32],
        head_seq: Some(7),
        account_id: AccountId::new(),
        known_data_bytes: 4096,
    }
}

/// The store folder before the restore: the live store, an earlier safety copy, and a decoy.
fn start_folder() -> ModelFs {
    let f = fixture();
    let fs = ModelFs::new(root());
    fs.put("store.db", &f.old.db);
    fs.put("store.keys", &f.old.keys);
    fs.put(DECOY, DECOY_BYTES);
    fs.put_dir("safety");
    fs.put_dir(EARLIER);
    fs.put(&[EARLIER, "/store.db"].concat(), &f.earlier.db);
    fs.put(&[EARLIER, "/store.keys"].concat(), &f.earlier.keys);
    fs
}

/// The keychain before the restore: the live store's entry and the earlier copy's.
fn start_entries() -> Vec<StoreId> {
    vec![fixture().old.id, fixture().earlier.id]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Full,
    Cancel,
    Refused,
}

/// Run `flow` over `fs` and `keys` until it ends or the model crashes.
fn run(flow: Flow, fs: &ModelFs, keys: &ModelKeys<'_>) {
    let ports = Ports {
        fs,
        keys,
        space: &Room,
    };
    let mut store = ModelStore {
        fs,
        mismatch: flow == Flow::Refused,
    };
    let pin = pin();
    let mut import = ModelImport(pin);
    let confirm = ReplaceConfirmation::Typed(REPLACE_EVERYTHING.to_string());
    let Ok(staged) = prepare_staged(&ports, &mut store, &mut import, root(), &pin, &confirm) else {
        return;
    };
    match flow {
        Flow::Full => {
            let verify = ModelVerify(fs);
            let ports = CommitPorts {
                fs,
                keys,
                verify: &verify,
            };
            let _ = commit_staged(&ports, root(), &staged.record, STAMP);
        }
        Flow::Cancel => {
            let _ = rollback::undo(fs, root(), keys, &staged.record);
        }
        Flow::Refused => {}
    }
}

/// The store a recovery must end with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expect {
    Old,
    New,
    Either,
}

/// M1: what the durable record says the outcome must be.
fn expect(flow: Flow, fs: &ModelFs) -> Expect {
    if flow != Flow::Full {
        return Expect::Old;
    }
    match read_highest(fs, root()).unwrap() {
        RecordRead::Valid(r) => match r.phase {
            Phase::Committed => Expect::New,
            Phase::Done if r.safety.is_some() => Expect::New,
            _ => Expect::Old,
        },
        _ => Expect::Either,
    }
}

fn copy_path(name: &str) -> String {
    ["safety/", STAMP, "/", name].concat()
}

/// M1, M2, M3, M6a, M7, M8, M13, M14 on a settled folder; `entries` is the keychain after the start.
/// Whether the new store is live.
fn settled(fs: &ModelFs, entries: &BTreeSet<StoreId>, expect: Expect, case: &str) -> bool {
    let f = fixture();
    let tree = fs.tree();
    assert_eq!(
        tree.get(DECOY).map(Vec::as_slice),
        Some(DECOY_BYTES),
        "M7: {case}"
    );
    assert_eq!(
        tree.get(&[EARLIER, "/store.db"].concat()),
        Some(&f.earlier.db),
        "M14: {case}"
    );
    assert_eq!(
        tree.get(&[EARLIER, "/store.keys"].concat()),
        Some(&f.earlier.keys),
        "M14: {case}"
    );
    for folder in ["restore.old/", "restore.staging/"] {
        for name in ["store.db", "store.keys"] {
            assert!(
                !tree.contains_key(&[folder, name].concat()),
                "M3: {case}: {folder}{name} left"
            );
        }
    }
    let (Some(db), Some(keys)) = (tree.get("store.db"), tree.get("store.keys")) else {
        panic!("M3: {case}: no store in the folder: {:?}", tree.keys());
    };
    let is_old = *db == f.old.db && *keys == f.old.keys;
    let is_new = db.as_slice() == NEW_DB && *keys != f.old.keys;
    assert!(is_old || is_new, "M1: {case}: a mix");
    match expect {
        Expect::Old => assert!(is_old, "M1, M8: {case}: the old store, byte-identical"),
        Expect::New => assert!(
            is_new,
            "M1: {case}: a committed restore ends with the new store"
        ),
        Expect::Either => {}
    }
    if is_new {
        assert_eq!(
            tree.get(&copy_path("store.db")),
            Some(&f.old.db),
            "M13: {case}"
        );
        assert_eq!(
            tree.get(&copy_path("store.keys")),
            Some(&f.old.keys),
            "M13: {case}"
        );
    } else {
        assert!(
            !tree.contains_key(&copy_path("store.db")),
            "M8: {case}: a copy made by a rollback"
        );
    }
    assert!(
        entries.contains(&f.old.id),
        "M2, M6a: {case}: the old store's entry is gone"
    );
    assert!(
        entries.contains(&f.earlier.id),
        "M6a: {case}: the earlier copy's entry is gone"
    );
    if let RecordRead::Valid(r) = read_highest(fs, root()).unwrap() {
        assert_eq!(
            r.phase,
            Phase::Done,
            "M12: {case}: a record left below Done"
        );
    }
    is_new
}

/// M10, MC7: on another computer, a start finds the record and refuses, changing nothing.
fn refused_elsewhere(fs: &ModelFs, entries: &[StoreId], case: &str) {
    let RecordRead::Valid(r) = read_highest(fs, root()).unwrap() else {
        return;
    };
    if r.phase == Phase::Done {
        return;
    }
    let other = fs.clone();
    let before = other.tree();
    let keys = ModelKeys::new(None, Some(OTHER), entries);
    assert_eq!(
        at_start(&other, root(), &keys),
        Err(Error::RestoreOtherComputer),
        "M10: {case}"
    );
    assert_eq!(other.tree(), before, "M10: {case}: files changed");
    assert!(keys.calls().is_empty(), "M10: {case}: keychain changed");
}

/// The final start on `fs` with `entries`, and every check after it: M4, the settled checks, M12,
/// M6b and (with `liveness`) M5.
fn final_start(
    fs: &ModelFs,
    entries: &BTreeSet<StoreId>,
    expect: Expect,
    liveness: bool,
    case: &str,
) {
    let f = fixture();
    let list: Vec<StoreId> = entries.iter().copied().collect();
    let keys = ModelKeys::new(None, Some(THIS), &list);
    let first = at_start(fs, root(), &keys);
    assert!(
        matches!(
            first,
            Ok(Proceed::Normally
                | Proceed::RolledBack
                | Proceed::RolledForward
                | Proceed::BesideRecord)
        ),
        "M4: {case}: {first:?}"
    );
    let after = keys.entries();
    let is_new = settled(fs, &after, expect, case);
    // M6b: a start with no crash leaves no entry but the kept stores'.
    if read_highest(fs, root()).unwrap() == RecordRead::None {
        let live = if is_new { new_id(fs) } else { f.old.id };
        let kept: BTreeSet<StoreId> = [live, f.old.id, f.earlier.id].into_iter().collect();
        assert!(after.is_subset(&kept), "M6b: {case}: {after:?}");
    }
    // M12.
    let tree = fs.tree();
    let second = at_start(fs, root(), &keys);
    assert!(
        matches!(second, Ok(Proceed::Normally | Proceed::BesideRecord)),
        "M12: {case}: {second:?}"
    );
    assert_eq!(
        fs.tree(),
        tree,
        "M12: {case}: a second start changed the folder"
    );
    // M5: a new restore's prepare goes ahead.
    if liveness {
        let again = fs.clone();
        let keys = ModelKeys::new(Some(&again), Some(THIS), &list);
        let ports = Ports {
            fs: &again,
            keys: &keys,
            space: &Room,
        };
        let mut store = ModelStore {
            fs: &again,
            mismatch: false,
        };
        let pin = pin();
        let staged = prepare_staged(
            &ports,
            &mut store,
            &mut ModelImport(pin),
            root(),
            &pin,
            &ReplaceConfirmation::Typed(REPLACE_EVERYTHING.to_string()),
        );
        assert!(staged.is_ok(), "M5: {case}: {:?}", staged.err());
    }
}

/// The live store's id, from its slot file in the model.
fn new_id(fs: &ModelFs) -> StoreId {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("store.keys"),
        fs.read(&root().join("store.keys")).unwrap(),
    )
    .unwrap();
    slots::read(tmp.path()).unwrap().store_id
}

/// Steps a run of `flow` makes with no crash.
fn steps(flow: Flow) -> usize {
    let fs = start_folder();
    let keys = ModelKeys::new(Some(&fs), Some(THIS), &start_entries());
    run(flow, &fs, &keys);
    fs.steps()
}

/// A second crash inside the recovery of `state` (the keychain holding `entries`): after every step of
/// that start, every state it may leave, then the final start.
fn second_crash(state: &ModelFs, entries: &[StoreId], expect: Expect, case: &str) -> usize {
    let probe = state.clone();
    let keys = ModelKeys::new(Some(&probe), Some(THIS), entries);
    let _ = at_start(&probe, root(), &keys);
    let total = probe.steps();
    let mut checked = 0;
    for n in 0..total {
        let fs = state.clone();
        let keys = ModelKeys::new(Some(&fs), Some(THIS), entries);
        fs.crash_after(n);
        let _ = at_start(&fs, root(), &keys);
        for again in fs.crash_states() {
            for left in keys.crash_states() {
                let expect = match expect {
                    Expect::Either => expect_after(&again),
                    other => other,
                };
                final_start(
                    &again,
                    &left,
                    expect,
                    false,
                    &[case, " / second crash after ", &n.to_string()].concat(),
                );
                checked += 1;
            }
        }
    }
    checked
}

/// After a first recovery step, a durable record still decides; with none, either store.
fn expect_after(fs: &ModelFs) -> Expect {
    expect(Flow::Full, fs)
}

/// T095, DL19, DL23, DL31, DL34; M1 to M15 (breaks MC1 to MC10 as amended, M14): every crash point of
/// a full restore, a cancelled one and a refused one, every state a power loss may leave, a second
/// crash inside each recovery, and the final start.
#[test]
fn model_check_full_restore_cancel_and_refused_prepare() {
    let started = Instant::now();
    let mut runs = 0usize;
    for flow in [Flow::Full, Flow::Cancel, Flow::Refused] {
        let total = steps(flow);
        assert!(total > 20, "{flow:?}: {total} steps");
        for n in 0..=total {
            let fs = start_folder();
            let keys = ModelKeys::new(Some(&fs), Some(THIS), &start_entries());
            fs.crash_after(n);
            run(flow, &fs, &keys);
            for state in fs.crash_states() {
                for entries in keys.crash_states() {
                    let list: Vec<StoreId> = entries.iter().copied().collect();
                    let case = [&format!("{flow:?}"), " crash after ", &n.to_string()].concat();
                    let expect = expect(flow, &state);
                    refused_elsewhere(&state, &list, &case);
                    let acts =
                        matches!(read_highest(&state, root()).unwrap(), RecordRead::Valid(_));
                    if acts {
                        runs += second_crash(&state, &list, expect, &case);
                    }
                    final_start(&state.clone(), &entries, expect, true, &case);
                    runs += 1;
                }
            }
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    println!("model check: {runs} final starts in {seconds:.1} s");
    assert!(runs > 1000, "{runs} runs");
}

/// MC4, Z1, M2 (break MC4: the guard for kept stores' entries removed): a Done record that names the
/// live store's id, or the old store's (a tampered or synced-back record), never has that entry
/// deleted; only the other ids it lists go.
#[test]
fn a_done_record_naming_a_kept_store_never_deletes_its_entry() {
    let f = fixture();
    let fs = start_folder();
    let gone = StoreId::new();
    let mut done = recovery_kit::record(3, Phase::Done, THIS, &f.old, &f.template);
    done.old_store_id = StoreId::new();
    done.keychain_pending = vec![f.old.id, gone];
    fs.put(
        &meep_storage::restore::record::file_name(3),
        &meep_storage::restore::record::encode(&done).unwrap(),
    );
    let keys = ModelKeys::new(None, Some(THIS), &[f.old.id, f.earlier.id, gone]);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert!(
        keys.entries().contains(&f.old.id),
        "M2: the live store's entry"
    );
    assert!(!keys.entries().contains(&gone));
}
