//! Free space for a restore (owner decision D168, Confirmed; Executive Coordination's design review of
//! 7c2b, Q8). Safety copies are never deleted automatically (D160), so a full disk is the risk. Moving the
//! old store into its safety folder is a rename on the same volume and needs no space; the staged store
//! does. So a restore checks, touching nothing, that the free space is at least the staged store's size
//! plus a safe margin: at P1 with the estimate (the known fragments' data size from the preview's pass),
//! and again at P6 with the staged store's actual size, before Staged is recorded.
//!
//! The pending log check uses the same port and margin (#262, FOUND-16).
//! The restore caller still supplies its own meter (SPACE-01).

use meep_core::errors::{Cause, Error};
use std::io;
use std::path::Path;

/// Where a restore reads the free space of the volume that holds the store folder.
pub trait FreeSpace {
    /// The bytes free for this user on the volume holding `dir`.
    fn free_bytes(&self, dir: &Path) -> io::Result<u64>;
}

/// Read the caller's available bytes on the volume of an existing folder.
pub struct StoreVolume;
impl FreeSpace for StoreVolume {
    fn free_bytes(&self, dir: &Path) -> io::Result<u64> {
        fs4::available_space(dir)
    }
}

/// D168's margin, as a rule: the larger of a floor and a share of the volume's free space before the
/// restore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Margin {
    pub floor_bytes: u64,
    pub percent_of_free_before: u64,
}

/// D168 (Confirmed): free space must be at least the staged store's size plus the larger of 512 MiB and
/// 10% of the volume's free space before the restore. One named constant, so an answer changes one line.
pub const D168_MARGIN: Margin = Margin {
    floor_bytes: 512 * 1024 * 1024,
    percent_of_free_before: 10,
};

impl Margin {
    /// The margin for a volume with `free_before` bytes free before the restore.
    pub fn bytes(&self, free_before: u64) -> u64 {
        let share = u128::from(free_before) * u128::from(self.percent_of_free_before) / 100;
        self.floor_bytes
            .max(u64::try_from(share).unwrap_or(u64::MAX))
    }
}

/// The free space on the volume holding `dir`; a probe that fails refuses, never passes (PL-56).
pub(crate) fn free(space: &dyn FreeSpace, dir: &Path) -> Result<u64, Error> {
    space.free_bytes(dir).map_err(|e| Error::StoreFailed {
        cause: Cause::Io(e.kind()),
    })
}

/// D168's rule: what is available to the staged store (the free space, plus what the staged store
/// already holds) must be at least the staged store's size plus `margin`. `RestoreNoSpace` names the
/// shortfall.
pub(crate) fn ensure(
    free: u64,
    held_by_staging: u64,
    staged: u64,
    margin: u64,
) -> Result<(), Error> {
    let available = free.saturating_add(held_by_staging);
    let needed = staged.saturating_add(margin);
    if available < needed {
        return Err(Error::RestoreNoSpace {
            needed: needed - available,
        });
    }
    Ok(())
}

#[cfg(test)]
mod volume_tests {
    use super::*;

    #[test]
    fn real_store_folder_has_available_bytes() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        assert!(StoreVolume.free_bytes(folder.path())? > 0);
        Ok(())
    }

    // Windows can resolve the enclosing volume even without the final component.
    // A successful reading alone cannot establish that a store folder exists.
    #[test]
    fn missing_folder_depends_on_platform() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let missing = folder.path().join("missing");
        let answer = StoreVolume.free_bytes(&missing);
        #[cfg(windows)]
        assert!(answer? > 0);
        #[cfg(unix)]
        assert!(answer.is_err());
        assert!(!missing.exists());
        Ok(())
    }
}
