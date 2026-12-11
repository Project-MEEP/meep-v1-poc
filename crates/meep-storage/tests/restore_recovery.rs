//! Start recovery of an interrupted restore, the rows 7c2b3 builds (spec 002 T095; directive 7c2b
//! section 4 "Start recovery", sections 5 and 10: C2 to C5, Z7; WDP-7c Revision 4 Y2 to Y4, Z3; D157 b;
//! #164, #202). Each folder is one a restore leaves, made on the persistence model with real slot files
//! (`support::recovery_kit`), and the start's restore part (`at_start_with`) runs on it as every start
//! runs it. Synthetic values only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/model_fs.rs"]
mod model_fs;
#[path = "support/model_keys.rs"]
mod model_keys;
#[path = "support/recovery_kit.rs"]
mod recovery_kit;
#[path = "support/restore_kit.rs"]
mod restore_kit;

use meep_core::errors::{Cause, Error, RestoreKeyFor};
use meep_core::ids::StoreId;
use meep_core::messages::MessageId;
use meep_storage::restore::at_start::{KeptCopy, Proceed, at_start_with};
use meep_storage::restore::record::{Phase, RecordRead, encode, file_name, read_highest};
use meep_storage::startup::Recovery;
use model_fs::ModelFs;
use model_keys::ModelKeys;
use recovery_kit::{Made, STAMP, folder, made, root};
use restore_kit::{OTHER, THIS};
use std::io;

fn stores() -> (Made, Made) {
    (
        made(b"synthetic old store.db"),
        made(b"synthetic new store.db"),
    )
}

/// A rollback that left nothing of the restore.
fn rolled_back() -> Proceed {
    Proceed::RolledBack {
        beside_record: false,
    }
}

/// A roll forward that left nothing but the kit's safety copy, verified.
fn rolled_forward() -> Proceed {
    Proceed::RolledForward {
        copy: KeptCopy {
            folder: ["safety/", STAMP].concat(),
            verified: true,
        },
        beside_record: false,
    }
}

/// What the start left of the store folder: its two files.
fn live(fs: &ModelFs) -> (Vec<u8>, Vec<u8>) {
    let tree = fs.tree();
    (tree["store.db"].clone(), tree["store.keys"].clone())
}

/// D157 b, I32, DL23 (break C2: another computer's record taken down the key path): a restore record
/// below Done written on another computer, not adopted, is refused at every phase, and the start
/// touches no file and no keychain entry.
#[test]
fn a_record_from_another_computer_is_refused_at_every_phase() {
    let (old, new) = stores();
    for phase in [
        Phase::Prepared,
        Phase::Staged,
        Phase::Swapping,
        Phase::Committed,
        Phase::RollingBack,
    ] {
        let fs = folder(phase, OTHER, &old, &new);
        let before = fs.tree();
        let keys = ModelKeys::new(None, Some(THIS), &[old.id, new.id]);
        assert_eq!(
            at_start_with(&fs, root(), &keys, Recovery::NotGiven),
            Err(Error::RestoreOtherComputer),
            "{phase:?}"
        );
        assert_eq!(fs.tree(), before, "{phase:?}: nothing changed");
        assert!(keys.calls().is_empty(), "{phase:?}: no keychain call");
    }
}

/// I33, Y2 to Y4, Z3 (break C3: the adopted record not acted on in the same start): with no computer
/// id, a start cannot tell the restore is this computer's, so it asks for the recovery key of the store
/// the phase names, changing nothing. The right key adopts the record (this computer's id written into
/// it first, then into the keychain) and the same start rolls back (the old key) or forward (the new).
#[test]
fn no_id_takes_the_key_path_and_the_right_key_adopts() {
    let (old, new) = stores();
    for (phase, which) in [
        (Phase::Swapping, RestoreKeyFor::Old),
        (Phase::Committed, RestoreKeyFor::New),
    ] {
        let fs = folder(phase, OTHER, &old, &new);
        let before = fs.tree();
        let keys = ModelKeys::new(None, None, &[old.id, new.id]);
        assert_eq!(
            at_start_with(&fs, root(), &keys, Recovery::NotGiven),
            Err(Error::RestoreCannotTell { which: Some(which) }),
            "{phase:?}"
        );
        assert_eq!(fs.tree(), before, "{phase:?}: asking changes nothing");
        // The owner has no key: Meep says it cannot tell, and still changes nothing.
        assert_eq!(
            at_start_with(&fs, root(), &keys, Recovery::Lost),
            Err(Error::RestoreCannotTell { which: None }),
            "{phase:?}"
        );
        assert_eq!(fs.tree(), before, "{phase:?}: no key changes nothing");
        let key = match which {
            RestoreKeyFor::Old => &old.recovery,
            RestoreKeyFor::New => &new.recovery,
        };
        let outcome = at_start_with(&fs, root(), &keys, Recovery::Key(key));
        let id = keys
            .computer()
            .expect("the keychain now holds this computer's id");
        match which {
            RestoreKeyFor::Old => {
                assert_eq!(outcome, Ok(rolled_back()), "{phase:?}");
                assert_eq!(live(&fs), (old.db.clone(), old.keys.clone()));
            }
            RestoreKeyFor::New => {
                assert_eq!(outcome, Ok(rolled_forward()), "{phase:?}");
                assert_eq!(live(&fs), (new.db.clone(), new.keys.clone()));
                let tree = fs.tree();
                let copy = ["safety/", STAMP, "/"].concat();
                assert_eq!(tree[&[&copy, "store.db"].concat()], old.db);
                assert_eq!(tree[&[&copy, "store.keys"].concat()], old.keys);
            }
        }
        assert_eq!(read_highest(&fs, root()).unwrap(), RecordRead::None);
        // The adopted record was written before it was acted on, with this computer's id (Z3).
        let adopted = fs
            .written()
            .into_iter()
            .filter(|(name, _)| name.starts_with("store.restore."))
            .map(|(_, bytes)| String::from_utf8(bytes).unwrap())
            .find(|text| text.contains("\"adopted_by_recovery_key\":true"))
            .expect("an adopted generation");
        let hex: String = id.as_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert!(
            adopted.contains(&hex),
            "{phase:?}: the adopted record names this computer"
        );
    }
}

/// I33, M10 (break C4: the record adopted before the key is checked): a wrong recovery key, of a
/// store or of the other side of the restore, changes no file and no keychain entry.
#[test]
fn a_wrong_key_changes_nothing() {
    let (old, new) = stores();
    let stranger = made(b"synthetic stranger store.db");
    for phase in [Phase::Swapping, Phase::Committed] {
        for wrong in [&stranger.recovery, &new.recovery, &old.recovery] {
            let right = match phase {
                Phase::Committed => &new.recovery,
                _ => &old.recovery,
            };
            if wrong.ct_eq(right) {
                continue;
            }
            let fs = folder(phase, OTHER, &old, &new);
            let before = fs.tree();
            let keys = ModelKeys::new(None, None, &[old.id, new.id]);
            assert_eq!(
                at_start_with(&fs, root(), &keys, Recovery::Key(wrong)),
                Err(Error::StoreKeyRejected),
                "{phase:?}"
            );
            assert_eq!(fs.tree(), before, "{phase:?}: nothing changed");
            assert!(keys.calls().is_empty(), "{phase:?}: no keychain call");
            assert_eq!(keys.computer(), None, "{phase:?}: no computer id made");
        }
    }
}

/// I40, M11, D165 (break C5: the computer id not kept after adoption): after the key path adopts a
/// restore, the next start needs no key, even when the restore could not finish in that start (here an
/// F-step fails, so the store opens read-only and the record stays).
#[test]
fn the_key_path_never_asks_twice() {
    let (old, new) = stores();
    let fs = folder(Phase::Committed, OTHER, &old, &new);
    // A file where the safety folder must go: F-s1 cannot make it, so the roll forward stops there.
    fs.put("safety", b"synthetic file in the way");
    let keys = ModelKeys::new(None, None, &[old.id, new.id]);
    assert_eq!(
        at_start_with(&fs, root(), &keys, Recovery::Key(&new.recovery)),
        Ok(Proceed::FinishPending)
    );
    assert_eq!(
        at_start_with(&fs, root(), &keys, Recovery::NotGiven),
        Ok(Proceed::FinishPending),
        "the second start does not ask again"
    );
}

/// #227, the key path's part of Z7 (Y4): a committed restore whose store
/// folder holds another store's slot file is refused with any key, and nothing changes.
#[test]
fn the_key_path_of_a_committed_restore_refuses_another_stores_slots() {
    let (old, new) = stores();
    let fs = folder(Phase::Committed, THIS, &old, &new);
    fs.put("store.keys", &old.keys);
    let before = fs.tree();
    let keys = ModelKeys::new(None, None, &[old.id, new.id]);
    for key in [&old.recovery, &new.recovery] {
        assert_eq!(
            at_start_with(&fs, root(), &keys, Recovery::Key(key)),
            Err(Error::RestoreInconsistent)
        );
        assert_eq!(fs.tree(), before, "nothing changed");
    }
}

/// Z7, V9 (Z7-DEFER, #202; break Z7: the store id not checked): a Committed record is rolled forward
/// only when the store folder holds the new store by its `store_id`; otherwise the start refuses and
/// changes nothing.
#[test]
fn roll_forward_checks_the_store_id_first() {
    let (old, new) = stores();
    let fs = folder(Phase::Committed, THIS, &old, &new);
    // The old store's slot file where the new one's should be.
    let wrong = ModelFs::new(root());
    for (name, bytes) in fs.tree() {
        if name.ends_with('/') {
            wrong.put_dir(name.trim_end_matches('/'));
        } else if name == "store.keys" {
            wrong.put(&name, &old.keys);
        } else {
            wrong.put(&name, &bytes);
        }
    }
    let before = wrong.tree();
    let keys = ModelKeys::new(None, Some(THIS), &[old.id, new.id]);
    assert_eq!(
        at_start_with(&wrong, root(), &keys, Recovery::NotGiven),
        Err(Error::RestoreInconsistent)
    );
    assert_eq!(wrong.tree(), before, "nothing changed");
    // The same folder with the new store's slot file rolls forward.
    assert_eq!(
        at_start_with(&fs, root(), &keys, Recovery::NotGiven),
        Ok(rolled_forward())
    );
}

/// Addendum 2 section D item 1 (breaks SR1, SR2: an outcome with keychain work left reported as
/// `BesideRecord`): a start that finishes a rollback or a roll forward says so even when a keychain
/// delete fails and a Done record stays to retry it. It still makes no new store beside that record and
/// sweeps nothing. The next start, which only retries the delete, is silent; once the delete works, the
/// record goes.
#[test]
fn a_recovery_with_keychain_work_left_still_says_what_it_did() {
    let (old, new) = stores();
    let (carried, orphan) = (StoreId::new(), StoreId::new());
    for phase in [Phase::Swapping, Phase::Committed] {
        let fs = folder(phase, THIS, &old, &new);
        let mut r = recovery_kit::record(4, phase, THIS, &old, &new);
        // An earlier restore's entry, carried by this record (V2).
        r.keychain_pending = vec![carried];
        fs.put(&file_name(4), &encode(&r).unwrap());
        recovery_kit::list_restored_keys(&fs, &[old.id, new.id, carried, orphan]);
        let keys = ModelKeys::new(None, Some(THIS), &[old.id, new.id, carried, orphan]);
        keys.refuse_delete_of.borrow_mut().insert(carried);
        let first = at_start_with(&fs, root(), &keys, Recovery::NotGiven).unwrap();
        match (&first, phase) {
            (
                Proceed::RolledBack {
                    beside_record: true,
                },
                Phase::Swapping,
            ) => {}
            (
                Proceed::RolledForward {
                    copy,
                    beside_record: true,
                },
                Phase::Committed,
            ) => assert_eq!(copy.folder, ["safety/", STAMP].concat()),
            _ => panic!("{phase:?}: {first:?}"),
        }
        assert!(first.beside_record());
        let RecordRead::Valid(done) = read_highest(&fs, root()).unwrap() else {
            panic!("{phase:?}: the Done record stays");
        };
        assert_eq!(done.phase, Phase::Done);
        assert_eq!(done.keychain_pending, vec![carried]);
        assert!(
            keys.entries().contains(&orphan),
            "{phase:?}: no sweep beside a record"
        );
        let again = at_start_with(&fs, root(), &keys, Recovery::NotGiven);
        assert_eq!(again, Ok(Proceed::BesideRecord), "{phase:?}: silent");
        keys.refuse_delete_of.borrow_mut().clear();
        let last = at_start_with(&fs, root(), &keys, Recovery::NotGiven);
        assert_eq!(last, Ok(Proceed::Normally), "{phase:?}");
        assert_eq!(read_highest(&fs, root()).unwrap(), RecordRead::None);
        assert!(!keys.entries().contains(&carried), "{phase:?}");
    }
}

/// #226 (breaks FL1: the safety copy's folder not flushed before the other name goes; RB1: older record
/// generations removed before the newest one's name is flushed): a start that finishes or undoes a restore
/// stops at any step, by a failed step or a kill, with no power loss; the next start runs over the names it
/// left. After a power loss at any point of that next start, no file of the earlier store is lost, and one
/// more start opens a whole store: never a refusal, and never the new store without its safety copy.
#[test]
fn a_move_cut_short_never_costs_the_earlier_store_a_file() {
    let (old, new) = stores();
    let keys = || ModelKeys::new(None, Some(THIS), &[old.id, new.id]);
    let start = |fs: &ModelFs| at_start_with(fs, root(), &keys(), Recovery::NotGiven);
    let copy = ["safety/", STAMP, "/store.db"].concat();
    let mut wrong = std::collections::BTreeSet::new();
    for phase in [Phase::Swapping, Phase::Committed, Phase::RollingBack] {
        let whole = folder(phase, THIS, &old, &new);
        start(&whole).unwrap();
        let steps = whole.steps();
        for (stopped_at, killed) in (0..steps).flat_map(|s| [(s, false), (s, true)]) {
            for lost_at in 0..=steps + 2 {
                let fs = folder(phase, THIS, &old, &new);
                if killed {
                    fs.crash_after(stopped_at);
                } else {
                    fs.fail_once_at(stopped_at, io::ErrorKind::Other);
                }
                let _ = start(&fs);
                fs.crash_after(lost_at);
                let _ = start(&fs);
                for disk in fs.crash_states() {
                    let tree = disk.tree();
                    for (name, bytes) in [("store.db", &old.db), ("store.keys", &old.keys)] {
                        if !tree.iter().any(|(n, b)| n.ends_with(name) && b == bytes) {
                            wrong
                                .insert(format!("{phase:?}, stopped at {stopped_at}: {name} lost"));
                        }
                    }
                    let next = start(&disk);
                    let tree = disk.tree();
                    let is_old = tree.get("store.db") == Some(&old.db);
                    let is_new = tree.get("store.db") == Some(&new.db);
                    let whole = is_old || (is_new && tree.get(&copy) == Some(&old.db));
                    if next.is_err() || !whole {
                        wrong.insert(format!(
                            "{phase:?}, stopped at {stopped_at}: then {next:?}, whole {whole}"
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// #164 (break T164: the failure reported as a store failure): a start whose rollback cannot finish
/// (a full disk) names the restore, never `save-failed`, keeps the failure's kind for the diagnostic
/// log only, and leaves the record for the next start, which finishes.
#[test]
fn a_rollback_that_fails_at_start_says_so_not_save_failed() {
    let (old, new) = stores();
    let fs = folder(Phase::Swapping, THIS, &old, &new);
    let keys = ModelKeys::new(None, Some(THIS), &[old.id, new.id]);
    fs.fail_once_at(0, io::ErrorKind::StorageFull);
    let refused = at_start_with(&fs, root(), &keys, Recovery::NotGiven).unwrap_err();
    assert_eq!(
        refused,
        Error::RestoreRecoveryFailed {
            cause: Cause::Io(io::ErrorKind::StorageFull)
        }
    );
    let message = refused.message().unwrap();
    assert_eq!(message.id, MessageId::RestoreRecoveryFailed);
    assert!(matches!(
        read_highest(&fs, root()).unwrap(),
        RecordRead::Valid(_)
    ));
    assert_eq!(
        at_start_with(&fs, root(), &keys, Recovery::NotGiven),
        Ok(rolled_back())
    );
    assert_eq!(live(&fs), (old.db.clone(), old.keys.clone()));
}

/// #164, D199 (break T164b: a failure beside a restore's record named as the store's): whatever step fails at
/// a start that finds an interrupted or unfinished restore, the owner is told about the restore, never
/// `save-failed` or `restore-no-hard-links`, whose "nothing was changed" is untrue once a restore has
/// moved files. Once the fault is gone, the next start finishes.
#[test]
fn a_failure_beside_a_restores_record_never_says_nothing_was_changed() {
    let (old, new) = stores();
    let names_the_restore = |refused: Error, case: &str| {
        assert!(
            matches!(refused, Error::RestoreRecoveryFailed { .. }),
            "{case}: {refused:?}"
        );
    };
    // The drive cannot read a file the start must identify.
    let fs = folder(Phase::Swapping, THIS, &old, &new);
    let keys = ModelKeys::new(None, Some(THIS), &[old.id, new.id]);
    fs.set_unreadable(Some("restore.old/store.db"));
    let refused = at_start_with(&fs, root(), &keys, Recovery::NotGiven).unwrap_err();
    names_the_restore(refused, "reading");
    fs.set_unreadable(None);
    let next = at_start_with(&fs, root(), &keys, Recovery::NotGiven);
    assert_eq!(next, Ok(rolled_back()));
    // The record adopted on the key path cannot be written: a full disk, or a volume without hard links.
    for kind in [io::ErrorKind::StorageFull, io::ErrorKind::Unsupported] {
        let fs = folder(Phase::Swapping, OTHER, &old, &new);
        let keys = ModelKeys::new(None, None, &[old.id, new.id]);
        fs.fail_once_at(0, kind);
        let refused = at_start_with(&fs, root(), &keys, Recovery::Key(&old.recovery)).unwrap_err();
        names_the_restore(refused, "adopting");
        let next = at_start_with(&fs, root(), &keys, Recovery::Key(&old.recovery));
        assert_eq!(next, Ok(rolled_back()), "{kind:?}");
    }
}

/// The independent review of #215, F4 and F9 (breaks UR1, UR2: a failed read told as an unread data file, or
/// as files that do not match): the drive does not read the restore's record, or the slot file a roll forward
/// looks at. The owner is told about the restore, never that the data file was not changed, nor to restore a
/// backup; nothing is changed; and once the drive reads again, the start finishes.
#[test]
fn a_restores_file_that_does_not_read_is_told_as_the_restores() {
    let (old, new) = stores();
    for (phase, file, then) in [
        (Phase::Swapping, "store.restore.3", rolled_back()),
        (Phase::Committed, "store.restore.3", rolled_forward()),
        (Phase::Committed, "store.keys", rolled_forward()),
    ] {
        let fs = folder(phase, THIS, &old, &new);
        let keys = ModelKeys::new(None, Some(THIS), &[old.id, new.id]);
        let before = fs.tree();
        fs.set_unreadable(Some(file));
        let refused = at_start_with(&fs, root(), &keys, Recovery::NotGiven).unwrap_err();
        assert!(
            matches!(refused, Error::RestoreRecoveryFailed { .. }),
            "{phase:?}, {file}: {refused:?}"
        );
        fs.set_unreadable(None);
        assert_eq!(fs.tree(), before);
        let next = at_start_with(&fs, root(), &keys, Recovery::NotGiven);
        assert_eq!(next, Ok(then), "{phase:?}, {file}");
    }
}
