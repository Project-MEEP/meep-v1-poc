//! The restore's part of every start (WDP-7c Revision 5 section 3; directive 7c2b section 2): after
//! the test-feature guard and the lock, and before the first-run marker and the store files are
//! looked at, start-up reads the highest record, observes the folder, reads this computer's id and
//! asks `route`. It runs on the file-system port, so the model check runs it too.
//!
//! In 7c2b1 the no-record and refusal rows are built: a refusal changes nothing in the folder or the
//! keychain (M10, I32). The acting rows (`RollBack`, `RollForward`, `FinishDone`) and the key path
//! (`AskRecoveryKey`) refuse with `RestoreInconsistent` until 7c2b2 and 7c2b3 build them; no shipped
//! code writes a record, so they are not reachable outside tests.
//!
//! The computer id (Y1, Z2, Z10): read before routing; made only after routing, only with no record,
//! only when the keychain answered and held none, and only when the start goes on. Making it is
//! best effort and silent: a keychain that will not store it never blocks a start.

use super::fs::RestoreFs;
use super::observe::observe;
use super::record::{self, RecordRead};
use super::route::{Action, ComputerIdRead, KeychainState, route};
use crate::keychain::{ComputerId, KeyStore};
use meep_core::errors::{Error, RestoreFolder};
use std::path::Path;

/// How the start goes on after the restore's part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proceed {
    /// Nothing of a restore is in the folder.
    Normally,
    /// The store opens, but another computer's Done record stays beside it (D3). Start-up then
    /// never makes a new store (N2).
    BesideRecord,
    /// The store opens, but a stray restore folder stays beside it (Rev 3 R7). Start-up then never
    /// makes a new store, and names the folder so the owner can be offered its removal (N2; item 5).
    BesideStrayFolder(RestoreFolder),
}

/// The restore's part of a start in the store folder `dir`. `Err` is a refusal that changed nothing.
pub fn at_start(
    fs: &dyn RestoreFs,
    dir: &Path,
    key_store: &dyn KeyStore,
) -> Result<Proceed, Error> {
    let record = record::read_highest(fs, dir)?;
    let observed = observe(fs, dir, &record)?;
    let (computer, keychain) = match key_store.computer_id() {
        Ok(Some(id)) => (ComputerIdRead::Found(id), KeychainState::Available),
        Ok(None) => (ComputerIdRead::Missing, KeychainState::Available),
        Err(_) => (ComputerIdRead::Missing, KeychainState::Unavailable),
    };
    let action = route(&record, &observed, computer, keychain);
    // D2: older generations go only after an acting route, never on a refusal (M10).
    if action.acts()
        && let RecordRead::Valid(r) = &record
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
    match action {
        Action::OpenNormally => {
            make_id();
            Ok(if matches!(record, RecordRead::None) {
                Proceed::Normally
            } else {
                Proceed::BesideRecord
            })
        }
        Action::LeaveStrayFolder { folder } => {
            make_id();
            Ok(Proceed::BesideStrayFolder(folder))
        }
        Action::RefuseOldStranded { folder } => Err(Error::RestoreOldStranded { folder }),
        Action::RefuseRecordUnreadable => Err(Error::RestoreRecordUnreadable),
        Action::RefuseTooNew => Err(Error::RestoreTooNew),
        Action::RefuseOtherComputer => Err(Error::RestoreOtherComputer),
        Action::RefuseInconsistent => Err(Error::RestoreInconsistent),
        // 7c2b2 and 7c2b3.
        Action::AskRecoveryKey(_) | Action::RollBack | Action::RollForward | Action::FinishDone => {
            Err(Error::RestoreInconsistent)
        }
    }
}
