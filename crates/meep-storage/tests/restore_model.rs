//! The generated model check of a whole restore (spec 002 T095; WDP-7c Revision 5 section 5, V10, V11;
//! Revision 6 M13, M14; directive 7c2b sections 5 and 8, 7c2b3; addendum 7c2b3 section 3: M6 split into
//! M6a and M6b (D190), V10 strict (D189)). The product's own code runs over the persistence model and
//! the model keychain, with doubles only for prepare's database work (one opaque, flushed operation,
//! V10), the import, and the safety copy's verify (SQLite's, proven on real files by
//! `restore_safety.rs`). Each store's `store.keys` is a real slot file (`support::recovery_kit`).
//!
//! Four flows: a full restore (prepare, then commit), the same over a damaged live store with a log still
//! pending (owner decision D197), a prepare cancelled after Staged, and a prepare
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
//! - M6b: after a start with no crash, no keychain entry a restore made or replaced but the kept stores';
//!   another Meep folder's entry, there from the start, is never deleted (D198), and both store ids are in
//!   `restored-keys/` whenever the new entry exists;
//! - M7: a decoy beside the store (`store.db.bak`) is never touched;
//! - M8: after a rollback the old files are byte-identical, a damaged store's log included;
//! - M10: another computer's start refuses and changes nothing, files or keychain;
//! - M12: a second start changes nothing;
//! - M13: when the new store is live, the safety copy holds the old files, byte-identical, the log
//!   included, and a copy that did not verify has its mark; at no crash point does an old log stand beside
//!   the new store;
//! - M14: an earlier safety copy, here one without a Diagnostic log, is never touched;
//! - M15: the verify finds only the store's two files in `restore.old/` and changes nothing;
//! - the earlier store's Diagnostic log (the owner, 2026-12-30) is at every point beside its store or in the
//!   safety copy, whole, and after a rollback beside its store only. A start here cannot open it (the model
//!   has no database), so it leaves the log where a crash did; `diagnostic_restore.rs` and the kill rows
//!   finish the move on real files.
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
    Imported, LiveAccount, LiveHead, OldHistorySink, PreviewPin, REPLACE_EVERYTHING,
    ReplaceConfirmation, RestoreImport, RestoredFrom, StoreData,
};
use meep_core::testing::FakeOldHistory;
use meep_storage::keychain::KeyStore;
use meep_storage::restore::at_start::{Proceed, at_start};
use meep_storage::restore::commit::{CleanupStep, CommitPorts, Committed, commit_staged};
use meep_storage::restore::fs::RestoreFs;
use meep_storage::restore::prepare::{Fill, NewKeys, Ports, PrepareStore, Undo, prepare_staged};
use meep_storage::restore::record::{Phase, RecordRead, RestoreRecord, file_name, read_highest};
use meep_storage::restore::rollback;
use meep_storage::restore::safety::SafetyVerify;
use meep_storage::restore::space::FreeSpace;
use meep_storage::slots;
use model_fs::ModelFs;
use model_keys::ModelKeys;
use recovery_kit::{Made, made, root};
use restore_kit::{OTHER, THIS};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;
use time::OffsetDateTime;

/// The new safety copy's name in these runs (Q7).
const STAMP: &str = "20261209T101112Z";
/// An earlier restore's safety copy, there before this restore (M14).
const EARLIER: &str = "safety/20200101T000000Z";
/// A file beside the store that no restore step names (M7, I21).
const DECOY: &str = "store.db.bak";
const DECOY_BYTES: &[u8] = b"synthetic decoy beside the store";
const NEW_DB: &[u8] = b"synthetic new store.db";
/// A damaged live store's pending write-ahead log (D197).
const OLD_LOG: &[u8] = b"synthetic old store.db-wal";
const DIAGNOSTIC: &str = meep_storage::diagnostic::DIAGNOSTIC_FILE;
/// The live store's Diagnostic log.
const OLD_DIAGNOSTIC: &[u8] = b"synthetic old diagnostic.db";

/// The stores of every run: the live (old) one, an earlier safety copy, and the template of the new
/// store's slot file, whose store id each run's prepare chooses; and the store id of another Meep folder
/// on this computer, whose entry is in the same keychain (D198).
struct Fixture {
    old: Made,
    earlier: Made,
    template: Made,
    elsewhere: StoreId,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| Fixture {
        old: made(b"synthetic old store.db"),
        earlier: made(b"synthetic earlier copy store.db"),
        template: made(NEW_DB),
        elsewhere: StoreId::new(),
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
    /// The live store failed its start-up check, and its snapshot cannot be taken (D197).
    damaged: bool,
}

impl PrepareStore for ModelStore<'_> {
    fn live_account(&self) -> Result<LiveAccount, Error> {
        Ok(LiveAccount::Of(account()))
    }
    fn live_head(&self, _: Option<u64>) -> Result<LiveHead, Error> {
        Ok(head(self.damaged))
    }
    fn live_failed_check(&self) -> bool {
        self.damaged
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
        _: RestoredFrom,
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
    fn fill_staged(&mut self, _: RestoredFrom, fill: &mut Fill<'_>) -> Result<(), Error> {
        let at = OffsetDateTime::UNIX_EPOCH;
        fill(&Nothing, &FakeOldHistory::at(at))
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
    fn import(&mut self, _: &dyn RestoreSink, _: &dyn OldHistorySink) -> Result<Imported, Error> {
        Ok(Imported {
            archive_sha256: self.0.archive_sha256,
            store: StoreData {
                account_id: self.0.account_id,
                format_version: FormatVersion::new(1, 0),
            },
            warnings: Vec::new(),
            rescue: None,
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
    fn verify(&self, folder: &Path, old: &StoreId, keys: &dyn KeyStore) -> bool {
        let steps = self.0.steps();
        assert_eq!(
            self.0.list(folder).ok(),
            Some(vec!["store.db".to_string(), "store.keys".to_string()]),
            "M15: only the store's two files in the copy"
        );
        let opens = keys.get(old).is_ok_and(|key| key.is_some())
            && self.0.read(&folder.join("store.db")).ok() == Some(fixture().old.db.clone());
        assert_eq!(self.0.steps(), steps, "M15: the verify writes nothing");
        opens
    }

    fn log_is_whole(
        &self,
        dir: &Path,
        slots_in: &Path,
        old: &StoreId,
        keys: &dyn KeyStore,
    ) -> bool {
        let read = |folder: &Path, name: &str| self.0.read(&folder.join(name)).ok();
        keys.get(old).is_ok_and(|key| key.is_some())
            && read(slots_in, "store.keys").as_ref() == Some(&fixture().old.keys)
            && read(dir, DIAGNOSTIC).as_deref() == Some(OLD_DIAGNOSTIC)
    }
}

/// The live store's head, as the preview and prepare read it.
fn head(damaged: bool) -> LiveHead {
    if damaged {
        LiveHead::Unreadable
    } else {
        LiveHead::At(Some(7))
    }
}

/// The one account of every run: the backup is the live store's own, and its header names it even when it
/// is damaged.
fn account() -> AccountId {
    static ACCOUNT: OnceLock<AccountId> = OnceLock::new();
    *ACCOUNT.get_or_init(AccountId::new)
}

fn pin(damaged: bool) -> PreviewPin {
    PreviewPin {
        archive_sha256: [0x5e; 32],
        head_seq: head(damaged),
        compared_at: Some(5),
        live_account: LiveAccount::Of(account()),
        account_id: account(),
        known_data_bytes: 4096,
        restored_from: RestoredFrom::OwnerBackup,
    }
}

/// The store folder before the restore: the live store, with its pending log when it is `damaged`, and its
/// Diagnostic log, an earlier safety copy, and a decoy.
fn start_folder(damaged: bool) -> ModelFs {
    let f = fixture();
    let fs = ModelFs::new(root());
    fs.put("store.db", &f.old.db);
    fs.put("store.keys", &f.old.keys);
    if damaged {
        fs.put("store.db-wal", OLD_LOG);
    }
    fs.put(DIAGNOSTIC, OLD_DIAGNOSTIC);
    fs.put(DECOY, DECOY_BYTES);
    fs.put_dir("safety");
    fs.put_dir(EARLIER);
    fs.put(&[EARLIER, "/store.db"].concat(), &f.earlier.db);
    fs.put(&[EARLIER, "/store.keys"].concat(), &f.earlier.keys);
    fs
}

/// The keychain before the restore: the live store's entry, the earlier copy's, and another folder's.
fn start_entries() -> Vec<StoreId> {
    let f = fixture();
    vec![f.old.id, f.earlier.id, f.elsewhere]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Full,
    /// A full restore over a damaged live store with a pending log (D197).
    FullOverDamaged,
    Cancel,
    Refused,
}

impl Flow {
    const ALL: [Flow; 4] = [
        Flow::Full,
        Flow::FullOverDamaged,
        Flow::Cancel,
        Flow::Refused,
    ];

    fn damaged(self) -> bool {
        self == Flow::FullOverDamaged
    }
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
        damaged: flow.damaged(),
    };
    let pin = pin(flow.damaged());
    let mut import = ModelImport(pin);
    let confirm = ReplaceConfirmation::Typed(REPLACE_EVERYTHING.to_string());
    let Ok(staged) = prepare_staged(&ports, &mut store, &mut import, root(), &pin, &confirm) else {
        return;
    };
    match flow {
        Flow::Full | Flow::FullOverDamaged => {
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
    if matches!(flow, Flow::Cancel | Flow::Refused) {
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

/// The earlier store's Diagnostic log is beside its store or in the safety copy, or, in the middle of its
/// move, both; whole wherever it is; and never in a folder of the restore's own.
fn the_diagnostic_log_is_kept(tree: &BTreeMap<String, Vec<u8>>, case: &str) {
    let places = [DIAGNOSTIC.to_string(), copy_path(DIAGNOSTIC)];
    let found: Vec<&String> = tree.keys().filter(|n| n.ends_with(DIAGNOSTIC)).collect();
    assert!(!found.is_empty(), "{case}: the Diagnostic log is lost");
    for name in found {
        assert!(places.contains(name), "{case}: {name}");
        assert_eq!(tree[name], OLD_DIAGNOSTIC, "{case}: {name}");
    }
}

/// M13 and D198, on every disk a crash may leave, before any start: an old log never stands beside the new
/// store, and both stores are in `restored-keys/` whenever an entry the restore made exists.
fn holds_at_every_crash_point(fs: &ModelFs, entries: &BTreeSet<StoreId>, case: &str) {
    let tree = fs.tree();
    the_diagnostic_log_is_kept(&tree, case);
    if tree.get("store.db").map(Vec::as_slice) == Some(NEW_DB) {
        assert!(
            !tree.contains_key("store.db-wal"),
            "M13: {case}: an old log beside the new store"
        );
    }
    let listed = |id: &StoreId| tree.contains_key(&["restored-keys/", &id.to_string()].concat());
    let before = start_entries();
    for id in entries.iter().filter(|id| !before.contains(id)) {
        assert!(listed(id), "D198: {case}: an entry made before its id");
        assert!(listed(&fixture().old.id), "D198: {case}: the old id");
    }
}

/// The log of a damaged live store, where it belongs and nowhere else: beside the old store after a
/// rollback, in the safety copy after a roll forward (M8, M13, D197), with the copy's mark.
fn log_is_with_its_store(
    tree: &BTreeMap<String, Vec<u8>>,
    is_new: bool,
    damaged: bool,
    case: &str,
) {
    let log = damaged.then_some(OLD_LOG);
    let at = |name: &str| tree.get(name).map(Vec::as_slice);
    let mark = at(&copy_path("did-not-verify"));
    if is_new {
        assert_eq!(
            at("store.db-wal"),
            None,
            "M13: {case}: beside the new store"
        );
        assert_eq!(at(&copy_path("store.db-wal")), log, "M13: {case}");
        assert_eq!(mark.is_some(), damaged, "M13: {case}: the mark");
        assert!(
            mark.is_none_or(<[u8]>::is_empty),
            "{case}: the mark is empty"
        );
    } else {
        assert_eq!(at("store.db-wal"), log, "M8: {case}");
        assert_eq!(mark, None, "M8: {case}: a mark made by a rollback");
    }
    assert_eq!(at("restore.old/store.db-wal"), None, "M3: {case}");
}

/// M1, M2, M3, M6a, M7, M8, M13, M14 on a settled folder; `entries` is the keychain after the start.
/// Whether the new store is live.
fn settled(
    fs: &ModelFs,
    entries: &BTreeSet<StoreId>,
    expect: Expect,
    damaged: bool,
    case: &str,
) -> bool {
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
    log_is_with_its_store(&tree, is_new, damaged, case);
    the_diagnostic_log_is_kept(&tree, case);
    if is_old {
        assert!(tree.contains_key(DIAGNOSTIC), "{case}: beside its store");
        assert!(!tree.contains_key(&copy_path(DIAGNOSTIC)), "{case}");
    }
    assert!(
        entries.contains(&f.elsewhere),
        "D198: {case}: another folder's entry is gone"
    );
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
    damaged: bool,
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
                | Proceed::RolledBack { .. }
                | Proceed::RolledForward { .. }
                | Proceed::BesideRecord)
        ),
        "M4: {case}: {first:?}"
    );
    // D197: the owner is told whether the copy verified; a damaged store with a log never does.
    if let Ok(Proceed::RolledForward { copy, .. }) = &first {
        assert_eq!(copy.verified, !damaged, "M13: {case}");
        assert_eq!(copy.folder, ["safety/", STAMP].concat(), "{case}");
    }
    let after = keys.entries();
    let is_new = settled(fs, &after, expect, damaged, case);
    // M6b: a start with no crash leaves no entry but the kept stores', and another folder's.
    if read_highest(fs, root()).unwrap() == RecordRead::None {
        let live = if is_new { new_id(fs) } else { f.old.id };
        let kept = BTreeSet::from([live, f.old.id, f.earlier.id, f.elsewhere]);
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
        let damaged = damaged && !is_new;
        let mut store = ModelStore {
            fs: &again,
            mismatch: false,
            damaged,
        };
        let pin = pin(damaged);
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
    let fs = start_folder(flow.damaged());
    let keys = ModelKeys::new(Some(&fs), Some(THIS), &start_entries());
    run(flow, &fs, &keys);
    fs.steps()
}

/// A second crash inside the recovery of `state` (the keychain holding `entries`): after every step of
/// that start, every state it may leave, then the final start.
fn second_crash(
    state: &ModelFs,
    entries: &[StoreId],
    expect: Expect,
    damaged: bool,
    case: &str,
) -> usize {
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
                let case = [case, " / second crash after ", &n.to_string()].concat();
                holds_at_every_crash_point(&again, &left, &case);
                final_start(&again, &left, expect, damaged, false, &case);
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

/// T095, DL19, DL23, DL31, DL34; M1 to M15 (breaks MC1 to MC16, M14): every crash point of a full
/// restore, of one over a damaged live store with a pending log (D197), a cancelled one and a refused one,
/// every state a power loss may leave, a second crash inside each recovery, and the final start, with
/// another Meep folder's entry in the keychain throughout (D198).
#[test]
fn model_check_full_restore_cancel_and_refused_prepare() {
    let started = Instant::now();
    let mut runs = 0usize;
    for flow in Flow::ALL {
        let damaged = flow.damaged();
        let total = steps(flow);
        assert!(total > 20, "{flow:?}: {total} steps");
        for n in 0..=total {
            let fs = start_folder(damaged);
            let keys = ModelKeys::new(Some(&fs), Some(THIS), &start_entries());
            fs.crash_after(n);
            run(flow, &fs, &keys);
            for state in fs.crash_states() {
                for entries in keys.crash_states() {
                    let list: Vec<StoreId> = entries.iter().copied().collect();
                    let case = [&format!("{flow:?}"), " crash after ", &n.to_string()].concat();
                    let expect = expect(flow, &state);
                    holds_at_every_crash_point(&state, &entries, &case);
                    refused_elsewhere(&state, &list, &case);
                    let acts =
                        matches!(read_highest(&state, root()).unwrap(), RecordRead::Valid(_));
                    if acts {
                        runs += second_crash(&state, &list, expect, damaged, &case);
                    }
                    final_start(&state.clone(), &entries, expect, damaged, true, &case);
                    runs += 1;
                }
            }
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    println!("model check: {runs} final starts in {seconds:.1} s");
    assert!(runs > 1000, "{runs} runs");
    assert!(runs <= MOST_DISKS, "{runs} runs");
}

/// A restore with no crash moves the Diagnostic log: it is in the safety copy and nowhere else, whatever
/// state the data is in.
#[test]
fn a_finished_restore_has_moved_the_diagnostic_log() {
    for flow in [Flow::Full, Flow::FullOverDamaged] {
        let fs = start_folder(flow.damaged());
        let keys = ModelKeys::new(Some(&fs), Some(THIS), &start_entries());
        run(flow, &fs, &keys);
        let tree = fs.tree();
        the_diagnostic_log_is_kept(&tree, "no crash");
        assert!(!tree.contains_key(DIAGNOSTIC), "{flow:?}");
    }
}

/// MC4, Z1, M2 (break MC4: the guard for kept stores' entries removed): a Done record that names the
/// live store's id, or the old store's (a tampered or synced-back record), never has that entry
/// deleted; only the other ids it lists go.
#[test]
fn a_done_record_naming_a_kept_store_never_deletes_its_entry() {
    let f = fixture();
    let fs = start_folder(false);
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

/// The record of a restore prepared over `fs`, ready to commit.
fn staged(fs: &ModelFs, keys: &ModelKeys<'_>, damaged: bool) -> RestoreRecord {
    let ports = Ports {
        fs,
        keys,
        space: &Room,
    };
    let mut store = ModelStore {
        fs,
        mismatch: false,
        damaged,
    };
    let pin = pin(damaged);
    let mut import = ModelImport(pin);
    let confirm = ReplaceConfirmation::Typed(REPLACE_EVERYTHING.to_string());
    prepare_staged(&ports, &mut store, &mut import, root(), &pin, &confirm)
        .unwrap()
        .record
}

/// Steps of a commit in which nothing fails.
fn commit_steps(damaged: bool) -> usize {
    let fs = start_folder(damaged);
    let keys = ModelKeys::new(None, Some(THIS), &start_entries());
    let staged = staged(&fs, &keys, damaged);
    fs.crash_after(usize::MAX);
    let verify = ModelVerify(&fs);
    let ports = CommitPorts {
        fs: &fs,
        keys: &keys,
        verify: &verify,
    };
    let told = commit_staged(&ports, root(), &staged, STAMP);
    assert!(matches!(told, Ok(Committed::Done(_))), "{told:?}");
    fs.steps()
}

/// The most disks one test looks at. The loops end by counted steps; this ends a test whose count went wrong,
/// before it can fill the computer's memory.
const MOST_DISKS: usize = 1_000_000;

/// Count one more disk looked at.
fn one_more(disks: &mut usize) {
    *disks += 1;
    assert!(*disks <= MOST_DISKS, "more than {MOST_DISKS} disks");
}

/// Steps of the start that finds `fs`, when nothing stops it.
fn start_steps(fs: &ModelFs, entries: &[StoreId]) -> usize {
    let probe = fs.clone();
    probe.crash_after(usize::MAX);
    let _ = at_start(&probe, root(), &ModelKeys::new(None, Some(THIS), entries));
    probe.steps()
}

/// How the steps of a commit fail in `what_the_owner_is_told_agrees_with_every_later_start`.
#[derive(Debug, Clone, Copy)]
enum Failing {
    /// One step fails; the drive then works again.
    Once,
    /// Every step from there on fails.
    FromThenOn,
}

/// #228, D199 (breaks TL1: a committed restore undone; TL2: an unread record called unfinished; TL3: the
/// record not made durable before the restore goes on): a commit whose step fails tells the owner something
/// that every later start bears out. For a failure at every step, once and from then on; with the record
/// readable, or not while the commit runs; and with the next start on the folder as it is, on any disk a
/// power loss leaves, or on any disk left by a power loss at any point of a first next start (break RB2):
/// - finished, or undone in the call or still to undo: that store is the one the next start opens;
/// - a record that could not be made durable or could not be read: either store, and the text says neither;
/// - the files called contradicted: never, since nothing here changes a file behind Meep's back.
#[test]
fn what_the_owner_is_told_agrees_with_every_later_start() {
    let f = fixture();
    let (mut either, mut disks) = (0, 0);
    for damaged in [false, true] {
        let total = commit_steps(damaged);
        for failing in [Failing::Once, Failing::FromThenOn] {
            for unread in [None, Some(Phase::Swapping), Some(Phase::Committed)] {
                // Every step of a commit, and one more, where nothing fails.
                for step in 0..=total {
                    let fs = start_folder(damaged);
                    let keys = ModelKeys::new(None, Some(THIS), &start_entries());
                    let staged = staged(&fs, &keys, damaged);
                    let name = unread.map(|phase| {
                        let later = if phase == Phase::Swapping { 1 } else { 2 };
                        file_name(staged.generation + later)
                    });
                    fs.set_unreadable(name.as_deref());
                    match failing {
                        Failing::Once => fs.fail_once_at(step, io::ErrorKind::StorageFull),
                        Failing::FromThenOn => fs.crash_after(step),
                    }
                    let verify = ModelVerify(&fs);
                    let ports = CommitPorts {
                        fs: &fs,
                        keys: &keys,
                        verify: &verify,
                    };
                    let told = commit_staged(&ports, root(), &staged, STAMP);
                    fs.crash_after(usize::MAX);
                    fs.set_unreadable(None);
                    let case = format!(
                        "damaged {damaged}, {failing:?}, {unread:?} unread, step {step}: {told:?}"
                    );
                    let expect = match &told {
                        Ok(Committed::CleanupPending {
                            step: CleanupStep::Record,
                            ..
                        }) => Expect::Either,
                        Ok(_) => Expect::New,
                        Err(failed) => match failed.undo {
                            Undo::Finished | Undo::Unfinished => Expect::Old,
                            Undo::Unknown => Expect::Either,
                            Undo::Contradicted => panic!("{case}"),
                        },
                    };
                    either += usize::from(expect == Expect::Either);
                    let entries: Vec<StoreId> = keys.entries().into_iter().collect();
                    let mut check = |folder: &ModelFs| {
                        one_more(&mut disks);
                        let keys = ModelKeys::new(None, Some(THIS), &entries);
                        let next = at_start(folder, root(), &keys);
                        assert!(next.is_ok(), "{case}: {next:?}");
                        the_diagnostic_log_is_kept(&folder.tree(), &case);
                        let live = &folder.tree()["store.db"];
                        let is = if live == NEW_DB {
                            Expect::New
                        } else {
                            Expect::Old
                        };
                        assert!(is == Expect::New || *live == f.old.db, "{case}");
                        assert!(expect == Expect::Either || is == expect, "{case}: {is:?}");
                        let copy = folder.tree().contains_key(&copy_path("store.db"));
                        assert!(is == Expect::Old || copy, "{case}: no safety copy");
                    };
                    fs.crash_states().iter().for_each(&mut check);
                    for cut in 0..=start_steps(&fs, &entries) {
                        let again = fs.clone();
                        let keys = ModelKeys::new(None, Some(THIS), &entries);
                        again.crash_after(cut);
                        let _ = at_start(&again, root(), &keys);
                        again.crash_states().iter().for_each(&mut check);
                    }
                    check(&fs);
                    if step == total {
                        assert!(matches!(told, Ok(Committed::Done(_))), "{case}");
                    }
                }
            }
        }
    }
    println!("model check: {disks} disks after a failed commit");
    assert!(either > 0, "the cases where Meep cannot tell are reached");
}

/// The independent review of #215, F2 (break CD1: a move into place counted though its folder did not flush):
/// one step of a commit fails, and the power goes at any later step. Every disk that leaves opens at the next
/// start: the Committed record is never there without the files it relies on.
#[test]
fn a_failed_step_and_then_a_power_loss_leave_a_store_that_opens() {
    let mut disks = 0;
    for step in 0..commit_steps(false) {
        for lost_at in step.. {
            let fs = start_folder(false);
            let keys = ModelKeys::new(None, Some(THIS), &start_entries());
            let staged = staged(&fs, &keys, false);
            fs.fail_once_at(step, io::ErrorKind::Other);
            fs.crash_after(lost_at);
            let verify = ModelVerify(&fs);
            let ports = CommitPorts {
                fs: &fs,
                keys: &keys,
                verify: &verify,
            };
            let _ = commit_staged(&ports, root(), &staged, STAMP);
            let entries: Vec<StoreId> = keys.entries().into_iter().collect();
            for disk in fs.crash_states() {
                one_more(&mut disks);
                let keys = ModelKeys::new(None, Some(THIS), &entries);
                let next = at_start(&disk, root(), &keys);
                assert!(
                    next.is_ok(),
                    "step {step}, power lost at {lost_at}: {next:?}"
                );
            }
            // `fs` is new each time, so this says that this commit ended before `lost_at`.
            if !fs.crashed() {
                break;
            }
        }
    }
    println!("model check: {disks} disks after a failed step and a power loss");
}
