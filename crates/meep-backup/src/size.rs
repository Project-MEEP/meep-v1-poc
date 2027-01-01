//! The size a backup may have, checked before anything is written (issue #177 variant a; owner
//! decision 2026-12-29, "warn now, raise later"; CWE-400, owner decisions D159 and D168).
//!
//! The reader refuses a data part over `Limits::D159.data` and a whole over `Limits::D159.total`,
//! counted uncompressed. The writer applies the same two numbers first, so a backup the reader
//! would refuse is never made, and says when one is half way there.

use crate::entry::Limits;
use crate::layout;

/// The two limits that decide a backup's size: the largest data part, and the whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeLimits {
    /// Each `data/*.json` entry, in bytes.
    pub data: u64,
    /// Every entry together, in bytes.
    pub total: u64,
}

impl SizeLimits {
    /// The real limits: the reader's own, so the two cannot drift apart.
    pub(crate) const REAL: SizeLimits = SizeLimits {
        data: Limits::D159.data,
        total: Limits::D159.total,
    };
}

/// What the size check found for a backup that fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fullness {
    /// Under half of both limits.
    Roomy,
    /// From half of a limit on: how full the closest limit is, in whole percent, 50 to 99.
    NearlyFull { percent: u8 },
}

/// Why a backup does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TooLarge;

impl SizeLimits {
    /// Judge a backup by all its entries, the manifest too: each one's path and its size, uncompressed, as the reader
    /// counts them. An entry that is no data part has the reader's own limit for it.
    pub(crate) fn judge_entries(&self, entries: &[(&str, u64)]) -> Result<Fullness, TooLarge> {
        let small_one_over = entries.iter().any(|(path, size)| {
            !layout::has_data_limit(path) && *size > Limits::D159.for_path(path)
        });
        if small_one_over {
            return Err(TooLarge);
        }
        let parts = entries
            .iter()
            .filter(|(path, _)| layout::has_data_limit(path));
        let part = parts.map(|(_, size)| *size).max().unwrap_or(0);
        let whole = entries
            .iter()
            .fold(0u64, |sum, (_, size)| sum.saturating_add(*size));
        self.judge(part, whole)
    }

    /// Judge a backup whose largest data part is `part` bytes and whose entries together are
    /// `whole` bytes. Exactly at a limit fits; one byte over does not.
    fn judge(&self, part: u64, whole: u64) -> Result<Fullness, TooLarge> {
        if part > self.data || whole > self.total {
            return Err(TooLarge);
        }
        let percent = percent_of(part, self.data).max(percent_of(whole, self.total));
        // A backup that was written is not "100 percent": that would read as refused.
        Ok(if percent >= 50 {
            Fullness::NearlyFull {
                percent: percent.min(99),
            }
        } else {
            Fullness::Roomy
        })
    }
}

/// `used` as whole percent of `limit`, rounded down.
fn percent_of(used: u64, limit: u64) -> u8 {
    if limit == 0 {
        return 100;
    }
    let percent = u128::from(used) * 100 / u128::from(limit);
    u8::try_from(percent.min(100)).unwrap_or(100)
}

#[cfg(test)]
mod tests {
    use super::{Fullness, SizeLimits, TooLarge};
    use crate::entry::Limits;

    const MIB: u64 = 1024 * 1024;
    const LIMITS: SizeLimits = SizeLimits {
        data: 100,
        total: 200,
    };

    /// The one test that names the real limits: 1 GiB for a part, 2 GiB for the whole, the reader's.
    #[test]
    fn the_real_limits_are_the_readers_limits() {
        assert_eq!(SizeLimits::REAL.data, 1024 * MIB);
        assert_eq!(SizeLimits::REAL.total, 2048 * MIB);
        assert_eq!(SizeLimits::REAL.data, Limits::D159.data);
        assert_eq!(SizeLimits::REAL.total, Limits::D159.total);
        // What a damaged store's old history may take is the same limit, asked where it is read.
        assert_eq!(meep_core::rescue::OLD_HISTORY_LIMIT, Limits::D159.data);
    }

    #[test]
    fn at_a_limit_fits_and_one_over_does_not() {
        assert!(LIMITS.judge(100, 10).is_ok());
        assert_eq!(LIMITS.judge(101, 10), Err(TooLarge));
        assert!(LIMITS.judge(10, 200).is_ok());
        assert_eq!(LIMITS.judge(10, 201), Err(TooLarge));
    }

    #[test]
    fn the_warning_starts_at_half_of_either_limit() {
        assert_eq!(LIMITS.judge(49, 99), Ok(Fullness::Roomy));
        assert_eq!(
            LIMITS.judge(50, 0),
            Ok(Fullness::NearlyFull { percent: 50 })
        );
        assert_eq!(
            LIMITS.judge(0, 100),
            Ok(Fullness::NearlyFull { percent: 50 })
        );
    }

    #[test]
    fn the_closest_limit_decides_rounded_down_and_never_100() {
        assert_eq!(
            LIMITS.judge(60, 100),
            Ok(Fullness::NearlyFull { percent: 60 })
        );
        assert_eq!(
            LIMITS.judge(10, 150),
            Ok(Fullness::NearlyFull { percent: 75 })
        );
        assert_eq!(
            LIMITS.judge(67, 0),
            Ok(Fullness::NearlyFull { percent: 67 })
        );
        let odd = SizeLimits { data: 3, total: 3 };
        assert_eq!(odd.judge(2, 0), Ok(Fullness::NearlyFull { percent: 66 }));
        assert_eq!(
            LIMITS.judge(100, 200),
            Ok(Fullness::NearlyFull { percent: 99 })
        );
        assert_eq!(
            LIMITS.judge(99, 0),
            Ok(Fullness::NearlyFull { percent: 99 })
        );
    }
}
