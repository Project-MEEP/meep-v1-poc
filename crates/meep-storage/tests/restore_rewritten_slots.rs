//! The recovery key and a committed restore whose `store.keys` was rewritten since (spec 002 T095; WDP-7c Y4
//! as amended by #227, the desk's ruling of 2026-12-10). A start that cannot finish tidying up after a
//! restore still opens the new store; with the recovery key it rewraps the keychain slot (FR-004), so the
//! file no longer has the hash the restore recorded. When a later start cannot reach the keychain, the same
//! recovery key must still open the store, and nothing less than that: the file names the new store, the key
//! opens it, and the key inside opens the restored store, whose checks pass, before anything is written.
//! Real files and the product's own start; the restore's record and folders are made directly, as a restore
//! leaves them. Synthetic values only.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/model_fs.rs"]
mod model_fs;
#[path = "support/recovery_kit.rs"]
mod recovery_kit;
mod support;

use meep_core::errors::{Error, RestoreKeyFor};
use meep_core::ids::StoreId;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::keychain::{ComputerId, KeyStore, KeychainKey};
use meep_storage::keys::DataKey;
use meep_storage::recovery::RecoveryKey;
use meep_storage::restore::record::{Phase, encode, file_name};
use meep_storage::slots::{self, SLOTS_FILE};
use meep_storage::startup::{Recovery, Refusal, Started, recovery_prompt};
use recovery_kit::Made;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use support::startup_kit::*;
use support::{alone, clock};

const COMPUTER: ComputerId = ComputerId::from_bytes([7; 16]);

/// A folder whose committed restore could not be tidied up, opened once since with the recovery key.
struct Unfinished {
    folder: tempfile::TempDir,
    keys: Keys,
    id: StoreId,
    old: Made,
    recovery: RecoveryKey,
}

impl Unfinished {
    fn dir(&self) -> &Path {
        self.folder.path()
    }

    fn slot_file(&self) -> PathBuf {
        self.dir().join(SLOTS_FILE)
    }

    /// A start that cannot reach the keychain, with `key` typed.
    fn start_with(&self, key: &RecoveryKey) -> Result<Started, Refusal> {
        self.keys.refuse_get.set(true);
        alone(|| start(self.dir(), &self.keys, Recovery::Key(key)))
    }

    /// The start with `key` is refused with `error`, and every file, and the keychain, is as it was.
    fn refuses(&self, key: &RecoveryKey, error: Error, case: &str) {
        let (files, sets) = (tree(self.dir()), self.keys.sets.get());
        assert_eq!(
            self.start_with(key).err(),
            Some(Refusal::Failed(error)),
            "{case}"
        );
        assert!(tree(self.dir()) == files, "{case}: a file changed");
        assert_eq!(self.keys.sets.get(), sets, "{case}: the keychain changed");
    }
}

/// Every file under `dir`, by path.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(tree(&path));
        } else {
            let bytes = std::fs::read(&path).unwrap();
            out.insert(path, bytes);
        }
    }
    out
}

/// The folder a restore in `phase` leaves around the live store `id`, with something where the safety folder
/// must go, so its tidying cannot finish.
fn interrupted(phase: Phase) -> Unfinished {
    let folder = tempfile::tempdir().unwrap();
    let dir = folder.path();
    let keys = Keys::new();
    keys.set_computer_id(&COMPUTER).unwrap();
    let id = made_store(dir, &keys);
    let old = recovery_kit::made(b"synthetic old store.db");
    let new = Made {
        id,
        db: std::fs::read(dir.join("store.db")).unwrap(),
        keys: std::fs::read(dir.join(SLOTS_FILE)).unwrap(),
        recovery: RecoveryKey::from_bytes(RECOVERY_KEY),
    };
    let record = recovery_kit::record(3, phase, COMPUTER, &old, &new);
    std::fs::write(dir.join(file_name(3)), encode(&record).unwrap()).unwrap();
    let aside = dir.join("restore.old");
    std::fs::create_dir(&aside).unwrap();
    std::fs::write(aside.join("store.db"), &old.db).unwrap();
    std::fs::write(aside.join(SLOTS_FILE), &old.keys).unwrap();
    std::fs::write(dir.join("safety"), b"synthetic file in the way").unwrap();
    Unfinished {
        keys,
        id,
        old,
        recovery: new.recovery,
        folder,
    }
}

/// The real case: the keychain lost the new store's entry, and the start with the recovery key rewrote the
/// slots while the tidying was stuck.
fn unfinished() -> Unfinished {
    let case = interrupted(Phase::Committed);
    let before = std::fs::read(case.slot_file()).unwrap();
    case.keys.delete(&case.id).unwrap();
    let first = alone(|| start(case.dir(), &case.keys, Recovery::Key(&case.recovery))).unwrap();
    assert!(matches!(
        first,
        Started::Recovered {
            keychain_key_stored: true,
            ..
        }
    ));
    drop(first);
    assert!(std::fs::read(case.slot_file()).unwrap() != before);
    case
}

/// A slot file for the store `id` with `data_key` inside, opened by `recovery`.
fn slot_file(id: &StoreId, data_key: [u8; 32], recovery: &RecoveryKey) -> Vec<u8> {
    let folder = tempfile::tempdir().unwrap();
    slots::create(
        folder.path(),
        id,
        &DataKey::from_bytes(data_key),
        &KeychainKey::from_bytes([0x21; 32]),
        recovery,
        &clock(),
    )
    .unwrap();
    std::fs::read(folder.path().join(SLOTS_FILE)).unwrap()
}

fn opens(started: &Result<Started, Refusal>) -> bool {
    matches!(started, Ok(Started::Recovered { .. }))
}

/// #227 (break RW1: no slot file but the recorded one): the right recovery key opens the store with the
/// tidying still stuck, and again once it can finish.
#[test]
fn the_right_key_opens_the_store_after_its_slots_were_rewritten() {
    let case = unfinished();
    assert!(opens(&case.start_with(&case.recovery)), "still stuck");
    std::fs::remove_file(case.dir().join("safety")).unwrap();
    assert!(opens(&case.start_with(&case.recovery)), "can finish");
    assert!(!case.dir().join("restore.old").exists(), "finished");
}

/// FR-056, T162 (break: the ID of the store in the folder, whichever key is asked for): the prompt of an interrupted
/// restore lists the ID of the key that it asks for, and none when it cannot tell which that is.
#[test]
fn the_prompt_of_an_interrupted_restore_lists_the_key_it_asks_for() {
    for phase in [Phase::Swapping, Phase::RollingBack, Phase::Committed] {
        let case = interrupted(phase);
        let asked = if phase == Phase::Committed {
            &case.recovery
        } else {
            &case.old.recovery
        };
        let expected = OwnerMessage {
            id: MessageId::RecoveryKeyId,
            args: vec![("key_id", asked.key_id().to_string())],
        };
        let listed = recovery_prompt(case.dir(), Vec::new());
        assert_eq!(listed, Ok(vec![expected]), "{phase:?}");
        std::fs::write(case.dir().join(file_name(3)), b"not a record").unwrap();
        assert_eq!(recovery_prompt(case.dir(), Vec::new()), Ok(Vec::new()));
    }
}

/// A key that does not open the file is asked for again, and never called wrong: with the file changed,
/// Meep cannot tell (break RW2: called wrong). The right key still opens the store afterwards.
#[test]
fn another_key_is_asked_for_again_and_changes_nothing() {
    let case = unfinished();
    let ask_again = || Error::RestoreCannotTell {
        which: Some(RestoreKeyFor::New),
    };
    case.refuses(&RecoveryKey::generate(), ask_again(), "a stranger's key");
    case.refuses(&case.old.recovery, ask_again(), "the earlier store's key");
    assert!(opens(&case.start_with(&case.recovery)));
}

/// Owner, 2027-01-01: "Don't log typing slips". A typed key that is asked for again says nothing on standard error;
/// the same restore with no key typed says its code there. Standard error belongs to a whole process, so the starts run
/// in one of their own. (Break: the typed key's refusal is noted.)
#[test]
fn a_key_that_is_asked_for_again_leaves_no_line() {
    let mut again = std::process::Command::new(std::env::current_exe().unwrap());
    again.args([
        "starts_with_and_without_a_typed_key",
        "--exact",
        "--ignored",
    ]);
    let child = alone(|| again.output()).unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{said}");
    assert!(said.contains("1 passed"), "the child ran no test: {said}");
    let errors = String::from_utf8_lossy(&child.stderr);
    assert_eq!(
        errors.lines().collect::<Vec<_>>(),
        ["E-RESTORE-CANNOT-TELL"]
    );
}

#[test]
#[ignore = "run by a_key_that_is_asked_for_again_leaves_no_line"]
fn starts_with_and_without_a_typed_key() {
    let case = unfinished();
    let cannot_tell = Some(Refusal::Failed(Error::RestoreCannotTell {
        which: Some(RestoreKeyFor::New),
    }));
    let typed = case.start_with(&RecoveryKey::generate()).err();
    assert_eq!(typed, cannot_tell);
    let not_asked_yet = start(case.dir(), &case.keys, Recovery::NotGiven).err();
    assert_eq!(not_asked_yet, cannot_tell);
}

/// Another store's slot file is refused with every key, its own included (break RW3: the store id not
/// checked before the key is asked for again).
#[test]
fn another_stores_slot_file_is_refused() {
    let case = unfinished();
    std::fs::write(case.slot_file(), &case.old.keys).unwrap();
    case.refuses(
        &case.old.recovery,
        Error::RestoreInconsistent,
        "its own key",
    );
    case.refuses(&case.recovery, Error::RestoreInconsistent, "the right key");
}

/// A damaged slot file is refused (break RW4: the file's own key called unknown): cut short, or with the
/// wrapped key changed while it still names the typed key.
#[test]
fn a_damaged_slot_file_is_refused() {
    let case = unfinished();
    let whole = std::fs::read_to_string(case.slot_file()).unwrap();
    std::fs::write(case.slot_file(), &whole[..whole.len() / 2]).unwrap();
    case.refuses(&case.recovery, Error::RestoreInconsistent, "cut short");

    let field = "\"wrapped_data_key\": \"";
    let damaged: Vec<String> = whole
        .split(field)
        .enumerate()
        .map(|(i, part)| match (i, part.chars().next()) {
            (0, _) | (_, None) => part.to_string(),
            (_, Some(first)) => {
                let other = if first == '0' { '1' } else { '0' };
                [other.to_string(), part.chars().skip(1).collect()].concat()
            }
        })
        .collect();
    assert!(damaged.len() > 2, "both slots are damaged");
    std::fs::write(case.slot_file(), damaged.join(field)).unwrap();
    case.refuses(&case.recovery, Error::RestoreInconsistent, "a changed wrap");
}

/// An earlier slot file of the same store, which the same recovery key opens (break RW5: the store not
/// opened with the key inside): refused when another data key is inside. With the same data key inside it
/// is this store's own key, and it opens the store (Y4's note: harmless while a store has one recovery key
/// for life).
#[test]
fn an_earlier_slot_file_passes_only_with_this_stores_key_inside() {
    let case = unfinished();
    let other = slot_file(&case.id, [0x99; 32], &case.recovery);
    std::fs::write(case.slot_file(), other).unwrap();
    case.refuses(&case.recovery, Error::RestoreInconsistent, "another key");
    let same = slot_file(&case.id, DATA_KEY, &case.recovery);
    std::fs::write(case.slot_file(), same).unwrap();
    assert!(opens(&case.start_with(&case.recovery)));
}

/// The restored store must pass its checks (break RW6: opened, not checked): a page that does not read is
/// refused before anything is written.
#[test]
fn a_restored_store_that_fails_its_checks_is_refused() {
    let case = unfinished();
    let db = case.dir().join("store.db");
    let mut bytes = std::fs::read(&db).unwrap();
    let last = bytes.len() - 100;
    bytes[last] ^= 0xFF;
    std::fs::write(&db, bytes).unwrap();
    case.refuses(&case.recovery, Error::RestoreInconsistent, "a damaged page");
}

/// Only a committed restore: one being undone keeps the hash rule (the earlier store's slots, rewritten,
/// are refused with its own right key).
#[test]
fn a_restore_being_undone_keeps_the_hash_rule() {
    for phase in [Phase::Swapping, Phase::RollingBack] {
        let case = interrupted(phase);
        let rewritten = slot_file(&case.old.id, [0x42; 32], &case.old.recovery);
        std::fs::write(case.dir().join("restore.old").join(SLOTS_FILE), rewritten).unwrap();
        case.refuses(&case.old.recovery, Error::RestoreInconsistent, "undone");
    }
}
