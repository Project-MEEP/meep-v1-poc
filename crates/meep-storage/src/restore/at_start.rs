//! The restore's part of every start (WDP-7c Revision 5 section 3; directive 7c2b section 2): after
//! the test-feature guard and the lock, and before the first-run marker and the store files are
//! looked at, start-up reads the highest record, observes the folder, reads this computer's id and
//! asks `route`. It runs on the file-system port, so the model check runs it too.
//!
//! In 7c2b1 the no-record and refusal rows are built: a refusal changes nothing in the folder or the
//! keychain (M10, I32); `startup` may then add a line to the boot log, never beside a restore's traces. 7c2b2 builds the rows prepare's half can leave. 7c2b3 builds the rest:
//! - `RollBack` of any phase below Committed, the swap included (`rollback::undo`);
//! - `RollForward` of a Committed record, checked first against the new store's id in `store.keys`
//!   (Z7), then F-s1 to F-s3 and Done (`commit::roll_forward`); when an F-step fails the store opens
//!   read-only and the next start finishes (Z5, DL34 (ii));
//! - the key path (`AskRecoveryKey`, Y2 to Y4, Z3): with no recovery key it asks for the one the phase
//!   names (`RestoreCannotTell`), changing nothing; a key is checked against the slot copy the record's
//!   hash identifies, or a committed restore's rewritten one (Y4, #227); a wrong key changes nothing
//!   (M10); the right one adopts the record (written first, with this computer's id), then the keychain
//!   gets the id, then the rollback or roll forward runs in the same start, and the same key opens the
//!   store, so the owner is never asked twice (I40, M11);
//! - M6b's sweep (`sweep`) once nothing of a restore is left.
//!
//! A start whose rollback fails says so (`RestoreRecoveryFailed`, #164), never `save-failed`. One whose
//! rollback or roll forward finished says that too, even when keychain work is left and a Done record
//! stays (addendum 2 section D): the later starts that only retry that work are silent.
//!
//! The computer id (Y1, Z2, Z10): read before routing; made only after routing, only with no record,
//! only when the keychain answered and held none, and only when the start goes on. Making it is
//! best effort and silent: a keychain that will not store it never blocks a start.

use super::commit::{self, CommitPorts};
use super::fs::RestoreFs;
use super::observe::{KEYS_FILE, folder_path, observe};
use super::record::{self, NotRead, RecordRead, RestoreRecord};
use super::rollback::{self, Undone};
use super::route::{Action, ComputerIdRead, KeychainState, Which, route};
use super::safety::SqliteSafety;
use super::{safety, sweep};
use crate::keychain::{ComputerId, KeyStore};
use crate::recovery::RecoveryKey;
use crate::slots;
use crate::startup::Recovery;
use meep_core::errors::{Cause, Error, RestoreFolder, RestoreKeyFor};
use std::path::Path;

/// The safety copy a roll forward left: its folder, and whether it verified (D197).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptCopy {
    pub folder: String,
    pub verified: bool,
}

/// How the start goes on after the restore's part. `beside_record` on an outcome says a Done record with
/// keychain work left stays beside the store, as `BesideRecord` does when nothing else happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proceed {
    /// Nothing of a restore is in the folder.
    Normally,
    /// The store opens, but a Done record stays beside it: another computer's (D3), or one with
    /// keychain work left (N6). Start-up then never makes a new store (N2).
    BesideRecord,
    /// The store opens, but a stray restore folder stays beside it (Rev 3 R7). Start-up then never
    /// makes a new store, and names the folder so the owner can be offered its removal (N2; item 5).
    BesideStrayFolder(RestoreFolder),
    /// An interrupted restore was rolled back: the earlier store opens (`restore-undone-at-start`).
    RolledBack { beside_record: bool },
    /// An interrupted restore past its commit point was finished: the new store opens
    /// (`restore-finished-at-start`, or `restore-finished-at-start-unverified`).
    RolledForward { copy: KeptCopy, beside_record: bool },
    /// A restore past its commit point could not be finished (an F-step failed): the new store opens
    /// read-only, and the next start finishes (Z5, W2; `restore-finished-read-only`).
    FinishPending,
}

impl Proceed {
    /// Whether a Done record stays beside the store, so this start must never make a new store (N2) and
    /// must not sweep.
    pub fn beside_record(&self) -> bool {
        matches!(
            self,
            Proceed::BesideRecord
                | Proceed::RolledBack {
                    beside_record: true
                }
                | Proceed::RolledForward {
                    beside_record: true,
                    ..
                }
        )
    }

    /// Whether nothing of a restore is left in the store folder, so M6b may sweep.
    fn nothing_left(&self) -> bool {
        match self {
            Proceed::Normally | Proceed::RolledBack { .. } | Proceed::RolledForward { .. } => {
                !self.beside_record()
            }
            Proceed::BesideRecord | Proceed::BesideStrayFolder(_) | Proceed::FinishPending => false,
        }
    }
}

/// The restore's part of a start in the store folder `dir`. `Err` is a refusal that changed nothing,
/// or a rollback that could not finish (`RestoreRecoveryFailed`).
pub fn at_start(
    fs: &dyn RestoreFs,
    dir: &Path,
    key_store: &dyn KeyStore,
) -> Result<Proceed, Error> {
    at_start_with(fs, dir, key_store, Recovery::NotGiven)
}

/// `at_start`, with the owner's answer to the recovery-key prompt for the key path (Y2 to Y4): not
/// asked yet, the key typed, or no key ("cannot tell", with nothing changed).
pub fn at_start_with(
    fs: &dyn RestoreFs,
    dir: &Path,
    key_store: &dyn KeyStore,
    recovery: Recovery<'_>,
) -> Result<Proceed, Error> {
    let record = read_at_start(fs, dir)?;
    let outcome = act_on(&record, fs, dir, key_store, recovery);
    if matches!(record, RecordRead::None) {
        outcome
    } else {
        outcome.map_err(failed_at_start)
    }
}

/// Shared by ordinary startup and inspection, which never acts on a record. A folder that cannot be listed
/// is named as such: nobody can tell whether a restore stopped there (LIST-01). A record the drive does not
/// read is still a restore's, and its failure is named as such too.
pub(crate) fn read_at_start(fs: &dyn RestoreFs, dir: &Path) -> Result<RecordRead, Error> {
    record::find_highest(fs, dir).map_err(|e| match e {
        NotRead::Folder(e) => Error::StoreFolderUnreadable {
            cause: Cause::Io(e.kind()),
        },
        NotRead::Record(e) => Error::RestoreRecoveryFailed {
            cause: Cause::Io(e.kind()),
        },
    })
}

/// The start's part for the `record` it found: look, route (V5), act, and sweep when nothing is left.
fn act_on(
    record: &RecordRead,
    fs: &dyn RestoreFs,
    dir: &Path,
    key_store: &dyn KeyStore,
    recovery: Recovery<'_>,
) -> Result<Proceed, Error> {
    let observed = observe(fs, dir, record)?;
    let (computer, keychain) = match key_store.computer_id() {
        Ok(Some(id)) => (ComputerIdRead::Found(id), KeychainState::Available),
        Ok(None) => (ComputerIdRead::Missing, KeychainState::Available),
        Err(_) => (ComputerIdRead::Missing, KeychainState::Unavailable),
    };
    let action = route(record, &observed, computer, keychain);
    // D2: older generations go only after an acting route, never on a refusal (M10).
    if action.acts()
        && let RecordRead::Valid(r) = record
    {
        record::remove_below(fs, dir, r.generation)?;
    }
    let make_id = || {
        let none_yet = computer == ComputerIdRead::Missing && keychain == KeychainState::Available;
        if matches!(record, RecordRead::None) && none_yet {
            // Z10: best effort and silent.
            let _ = key_store.set_computer_id(&ComputerId::generate());
        }
    };
    let proceed = match action {
        Action::OpenNormally => {
            make_id();
            if matches!(record, RecordRead::None) {
                Proceed::Normally
            } else {
                Proceed::BesideRecord
            }
        }
        Action::LeaveStrayFolder { folder } => {
            make_id();
            Proceed::BesideStrayFolder(folder)
        }
        Action::RefuseOldStranded { folder } => return Err(Error::RestoreOldStranded { folder }),
        Action::RefuseRecordUnreadable => return Err(Error::RestoreRecordUnreadable),
        Action::RefuseTooNew => return Err(Error::RestoreTooNew),
        Action::RefuseOtherComputer => return Err(Error::RestoreOtherComputer),
        Action::RefuseInconsistent => return Err(Error::RestoreInconsistent),
        Action::RollBack => roll_back(fs, dir, key_store, valid(record)?)?,
        Action::RollForward => roll_forward(fs, dir, key_store, valid(record)?)?,
        Action::FinishDone => match rollback::finish_done(fs, dir, key_store, valid(record)?)? {
            Undone::Clean => Proceed::Normally,
            Undone::KeychainPending { .. } => Proceed::BesideRecord,
        },
        Action::AskRecoveryKey(which) => {
            let key = match recovery {
                Recovery::Key(key) => key,
                Recovery::NotGiven => {
                    return Err(Error::RestoreCannotTell {
                        which: Some(key_for(which)),
                    });
                }
                Recovery::Lost => return Err(Error::RestoreCannotTell { which: None }),
            };
            adopt(
                fs,
                dir,
                key_store,
                valid(record)?,
                computer,
                keychain,
                which,
                key,
            )?
        }
    };
    if proceed.nothing_left() {
        // M6b (D190): best effort and silent; it deletes nothing unless it can tell.
        let _ = sweep::sweep(fs, dir, key_store);
    }
    Ok(proceed)
}

fn valid(record: &RecordRead) -> Result<&RestoreRecord, Error> {
    match record {
        RecordRead::Valid(r) => Ok(r),
        _ => Err(Error::RestoreInconsistent),
    }
}

pub(crate) fn key_for(which: Which) -> RestoreKeyFor {
    match which {
        Which::Old => RestoreKeyFor::Old,
        Which::New => RestoreKeyFor::New,
    }
}

/// #164, D199: whatever fails at a start that finds a restore's record names the restore
/// (`restore-recovery-failed`), never `save-failed` or `restore-no-hard-links`: their "nothing was changed"
/// is untrue once a restore has moved files. The cause goes to the diagnostic log only.
pub(crate) fn failed_at_start(e: Error) -> Error {
    match e {
        Error::StoreFailed { cause } | Error::StoreOpenFailed { cause } => {
            Error::RestoreRecoveryFailed { cause }
        }
        Error::RestoreNoHardLinks => Error::RestoreRecoveryFailed { cause: Cause::None },
        other => other,
    }
}

/// Route row RollBack: any phase below Committed, the swap included (M8).
fn roll_back(
    fs: &dyn RestoreFs,
    dir: &Path,
    key_store: &dyn KeyStore,
    r: &RestoreRecord,
) -> Result<Proceed, Error> {
    match rollback::undo(fs, dir, key_store, r)? {
        Undone::Clean => Ok(Proceed::RolledBack {
            beside_record: false,
        }),
        Undone::KeychainPending { .. } => Ok(Proceed::RolledBack {
            beside_record: true,
        }),
    }
}

/// Route row RollForward (Z7, V9): the store in the folder must be the new one by its `store_id`, then
/// F-s1 to F-s3 and Done by presence and fixed name, then the Done record's keychain work. A failed
/// F-step opens the new store read-only (Z5); a folder that contradicts the record refuses.
fn roll_forward(
    fs: &dyn RestoreFs,
    dir: &Path,
    key_store: &dyn KeyStore,
    r: &RestoreRecord,
) -> Result<Proceed, Error> {
    let live = slots::store_id_in(&read_slots(fs, &dir.join(KEYS_FILE))?);
    if live != Some(r.new_store_id) {
        return Err(Error::RestoreInconsistent);
    }
    // DL34 (ii), Z5: an F-step that fails opens the new store read-only (`restore-finished-read-only`);
    // only a folder that contradicts the record refuses.
    let ports = CommitPorts {
        fs,
        keys: key_store,
        verify: &SqliteSafety,
    };
    match commit::roll_forward(&ports, dir, r) {
        Ok(done) => {
            let clean = matches!(
                rollback::finish_done(fs, dir, key_store, &done),
                Ok(Undone::Clean)
            );
            let copy = done.safety.ok_or(Error::RestoreInconsistent)?;
            Ok(Proceed::RolledForward {
                copy: KeptCopy {
                    folder: copy.folder,
                    verified: copy.verified,
                },
                beside_record: !clean,
            })
        }
        Err((_, Error::RestoreInconsistent)) => Err(Error::RestoreInconsistent),
        Err(_) => Ok(Proceed::FinishPending),
    }
}

/// Y4: the typed key is checked against the slot copy the record's hash identifies, for the store the
/// phase names. One case has no such copy and is still this restore's (#227): committed, with the new
/// store's slots rewritten since by a start that could not finish (`check_rewritten_slots`). Reads only.
fn check_key(
    fs: &dyn RestoreFs,
    dir: &Path,
    r: &RestoreRecord,
    which: Which,
    key: &RecoveryKey,
) -> Result<(), Error> {
    let in_dir = dir.join(KEYS_FILE);
    let (path, store_id) = match which {
        Which::Old => {
            let aside = folder_path(dir, RestoreFolder::Old).join(KEYS_FILE);
            let path = if commit::hash_of(fs, &in_dir)? == Some(r.old_files.keys) {
                in_dir
            } else if commit::hash_of(fs, &aside)? == Some(r.old_files.keys) {
                aside
            } else {
                return Err(Error::RestoreInconsistent);
            };
            (path, r.old_store_id)
        }
        Which::New => {
            let staged = r.staged_files.ok_or(Error::RestoreInconsistent)?;
            if commit::hash_of(fs, &in_dir)? != Some(staged.keys) {
                return check_rewritten_slots(&read_slots(fs, &in_dir)?, dir, r, key);
            }
            (in_dir, r.new_store_id)
        }
    };
    if slots::recovery_opens(&read_slots(fs, &path)?, &store_id, key)? {
        Ok(())
    } else {
        Err(Error::StoreKeyRejected)
    }
}

fn read_slots(fs: &dyn RestoreFs, path: &Path) -> Result<Vec<u8>, Error> {
    fs.read(path).map_err(|e| Error::StoreOpenFailed {
        cause: Cause::Io(e.kind()),
    })
}

/// Y4 as amended by #227: the new store's slot file, whose hash is no longer the recorded one. A start with
/// the recovery key rewraps the keychain slot (FR-004) even when the restore's tidying could not finish. In
/// place of the hash, all of this is proven before anything is written: the file names the new store, the
/// typed key opens it, and the key inside opens the restored store, whose checks pass. A key that does not
/// open it is asked for again, never called wrong: with the file changed, Meep cannot tell a wrong key from
/// a damaged file, except where the file names the typed key's own ID and still does not open.
///
/// An earlier slot file of the same store with the same data key inside passes. That is harmless while a
/// store has one recovery key for life; review this before anything changes a store's recovery key.
fn check_rewritten_slots(
    bytes: &[u8],
    dir: &Path,
    r: &RestoreRecord,
    key: &RecoveryKey,
) -> Result<(), Error> {
    if slots::store_id_in(bytes) != Some(r.new_store_id) {
        return Err(Error::RestoreInconsistent);
    }
    let data_key = match slots::recovery_unwraps(bytes, &r.new_store_id, key) {
        Ok(data_key) => data_key,
        Err(Error::StoreKeyRejected) if !slots::names_recovery_key(bytes, key) => {
            return Err(Error::RestoreCannotTell {
                which: Some(RestoreKeyFor::New),
            });
        }
        Err(_) => return Err(Error::RestoreInconsistent),
    };
    if safety::store_opens_and_passes(dir, &r.new_store_id, &data_key)? {
        Ok(())
    } else {
        Err(Error::RestoreInconsistent)
    }
}

/// The key path (Y2 to Y4, Z3, R4: evidence was proven before it is reached): the typed recovery key
/// is checked against the slot copy of the store the phase names (`check_key`). A wrong key
/// changes nothing (M10). The right one adopts the record, written first with this computer's id, then the
/// id goes to the keychain, then the rollback or roll forward runs.
#[allow(clippy::too_many_arguments)]
fn adopt(
    fs: &dyn RestoreFs,
    dir: &Path,
    key_store: &dyn KeyStore,
    r: &RestoreRecord,
    computer: ComputerIdRead,
    keychain: KeychainState,
    which: Which,
    key: &RecoveryKey,
) -> Result<Proceed, Error> {
    check_key(fs, dir, r, which, key)?;
    let id = match computer {
        ComputerIdRead::Found(id) => id,
        ComputerIdRead::Missing => ComputerId::generate(),
    };
    let adopted = RestoreRecord {
        generation: r
            .generation
            .checked_add(1)
            .ok_or(Error::RestoreInconsistent)?,
        computer_id: id,
        adopted_by_recovery_key: true,
        ..r.clone()
    };
    record::write_next(fs, dir, &adopted)?;
    crate::shred::failpoint("restore.record.adopted")?;
    if computer == ComputerIdRead::Missing && keychain == KeychainState::Available {
        let _ = key_store.set_computer_id(&id);
    }
    match which {
        Which::Old => roll_back(fs, dir, key_store, &adopted),
        Which::New => roll_forward(fs, dir, key_store, &adopted),
    }
}
