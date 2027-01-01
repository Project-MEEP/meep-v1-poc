//! Whether a store that a restore makes, and that keeps old history, can have an ordinary backup (spec 002 T105;
//! owner, 2026-12-31). The entries of that backup are worked out from the one being restored and judged by the
//! writer's own rule, so the preview can tell it before anything is replaced.

use crate::fragment::json_size;
use crate::history_check::LONGEST_MOMENT;
use crate::layout;
use crate::manifest::{FORMAT_VERSION, FileEntry, Head, Kind, Manifest, manifest_schema};
use crate::readme::render_owner_with_old_history;
use crate::size::SizeLimits;
use meep_core::errors::Error;
use meep_core::fragment::BackupFragment;

/// As long as `time_text::read_me` gets.
const LONGEST_AS_OF: &str = "30 September 2026, 08:30 (UTC-06:00); 14:30 UTC";

/// Whether the next owner backup of the store that `restored` restores to is over `limits`, with `history` bytes of
/// old history.
pub(crate) fn is_too_large(
    restored: &Manifest,
    history: u64,
    fragments: &[&dyn BackupFragment],
    limits: &SizeLimits,
) -> Result<bool, Error> {
    let entries = entry_sizes(restored, history, fragments)?;
    let sizes: Vec<(&str, u64)> = entries
        .iter()
        .map(|(path, size)| (path.as_str(), *size))
        .collect();
    Ok(limits.judge_entries(&sizes).is_err())
}

/// The path and size of every entry of that backup, the manifest too. Each size is never less than it is then, and
/// more only by digits, by the length of a moment's text, or by the read-me's paragraph on old history when none has
/// entries. The records are taken as they are now; a feature that `restored` does not list yet is not counted.
pub(crate) fn entry_sizes(
    restored: &Manifest,
    history: u64,
    fragments: &[&dyn BackupFragment],
) -> Result<Vec<(String, u64)>, Error> {
    let readme = readme_size(fragments)?;
    let schema = json_size(&manifest_schema()).bytes;
    // A rescue backup has a read-me and a manifest schema of its own.
    let later = |file: &FileEntry| FileEntry {
        size: match file.path.as_str() {
            layout::README => readme,
            layout::MANIFEST_SCHEMA => schema,
            layout::HISTORY => history,
            _ => file.size,
        },
        ..file.clone()
    };
    let manifest = Manifest {
        format_version: FORMAT_VERSION.to_string(),
        as_of: LONGEST_MOMENT.to_string(),
        kind: Kind::OwnerBackup,
        account_id: restored.account_id.clone(),
        change_log_head: Some(Head {
            seq: u64::MAX,
            hash: layout::sha256_hex(b""),
        }),
        features: restored.features.clone(),
        files: restored.files.iter().map(later).collect(),
        rescue: None,
    };
    // The manifest does not list itself.
    let mut entries = vec![(layout::MANIFEST.to_string(), json_size(&manifest).bytes)];
    entries.extend(manifest.files.into_iter().map(|f| (f.path, f.size)));
    Ok(entries)
}

fn readme_size(fragments: &[&dyn BackupFragment]) -> Result<u64, Error> {
    let sections: Vec<String> = fragments.iter().map(|f| f.readme_section()).collect();
    let version = FORMAT_VERSION.to_string();
    let readme = render_owner_with_old_history(&version, LONGEST_AS_OF, &sections)?;
    Ok(u64::try_from(readme.len()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    // ERR-01: tests may unwrap and expect.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::LONGEST_AS_OF;
    use crate::time_text;
    use meep_core::clock::parse_rfc3339;
    use time::UtcOffset;

    #[test]
    fn no_moment_in_a_read_me_is_longer() {
        let offset = UtcOffset::from_hms(-6, 0, 0).unwrap();
        let length = |month: u8| {
            let moment = parse_rfc3339(&format!("2026-{month:02}-28T14:30:00Z")).unwrap();
            time_text::read_me(moment, offset).len()
        };
        assert_eq!((1..=12).map(length).max(), Some(LONGEST_AS_OF.len()));
    }
}
