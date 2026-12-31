//! The boot log (spec 002 T133; LOG-01 item 3, FR-046): what goes wrong before the store is
//! unlocked, in plain text, because there is no key yet. One line per entry, a UTC time in whole
//! seconds and a registered code, and nothing else: no path, no user name, no free text. Only the line
//! of a panic has one thing more, its place in Meep's own code (`crash_line`; ERR-01 item 1).
//!
//! Every write puts a whole new file in place, made only of lines that read as such, so a line cut
//! short, or text someone else put in the file, is gone with the next write. A line with
//! `E-LOG-ENTRIES-LOST` then says so, and moves into the Diagnostic log like any other. It is
//! written only under the store's lock: a second start, which is refused, leaves no trace here.

use crate::diagnostic::stamp;
use crate::lock::StoreLock;
use meep_core::clock::parse_rfc3339;
use meep_core::log::{self, DiagnosticCode, Entry, Place};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use time::OffsetDateTime;

/// The boot log's file name in the store folder.
pub const BOOT_FILE: &str = "boot.log";
/// The next boot log, until it takes the name.
const STAGED: &str = "boot.log.new";

/// The most bytes the boot log takes: more than a thousand failed starts. A constant, because a
/// setting of the owner's is in the store, which is still closed.
pub const BOOT_CAP_BYTES: usize = 64 * 1024;

/// A file this Meep wrote is never longer; the rest of a longer one is not read.
const MOST_READ: u64 = 4 * BOOT_CAP_BYTES as u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BootLine {
    /// As the file has it, which is as `stamp` writes it.
    pub at: String,
    pub code: DiagnosticCode,
    /// Only with the code of a panic.
    pub place: Option<Place>,
}

impl BootLine {
    fn parse(line: &str) -> Option<BootLine> {
        let (at, rest) = line.split_once(' ')?;
        let (code, place) = match rest.split_once(' ') {
            Some((code, place)) => (code, Some(Place::find(place)?)),
            None => (rest, None),
        };
        let line = BootLine {
            at: stamp(parse_rfc3339(at).ok()?)?,
            code: DiagnosticCode::find(code)?,
            place,
        };
        let as_written =
            line.at == at && (line.place.is_none() || line.code == DiagnosticCode::PANIC);
        as_written.then_some(line)
    }

    fn bytes(&self) -> Vec<u8> {
        let (space, place) = match &self.place {
            Some(place) => (" ", place.as_str()),
            None => ("", ""),
        };
        [&self.at, " ", self.code.as_str(), space, place, "\n"]
            .concat()
            .into_bytes()
    }

    /// The entry of the Diagnostic log that this line becomes.
    pub(crate) fn entry(&self) -> Entry {
        match &self.place {
            Some(place) => log::write_panic(|entry| entry, place.clone()),
            None => log::write_code(|entry| entry, self.code),
        }
    }
}

/// The lines that read, oldest first, and what did not.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct BootLines {
    pub lines: Vec<BootLine>,
    /// One for each such line, one for a file that is empty and one for what is past `MOST_READ`.
    pub left_out: u64,
}

pub struct BootLog {
    dir: PathBuf,
}

impl BootLog {
    pub fn in_folder(dir: &Path) -> BootLog {
        BootLog {
            dir: dir.to_path_buf(),
        }
    }

    /// Add one line, dropping the oldest ones over the cap, after a line that says so when some of
    /// what was there does not read. `_lock` shows the store is this program's.
    ///
    /// # Errors
    /// The file could not be read or written; what it held is still there.
    pub fn append(
        &self,
        _lock: &StoreLock,
        at: OffsetDateTime,
        code: DiagnosticCode,
    ) -> io::Result<()> {
        self.append_line(at, code, None)
    }

    /// As `append`, the line of a panic at `place`. The panic hook has no `StoreLock` to show:
    /// `crash_line` knows the folder only while this program holds the lock of it.
    pub(crate) fn append_panic(&self, at: OffsetDateTime, place: Place) -> io::Result<()> {
        self.append_line(at, DiagnosticCode::PANIC, Some(place))
    }

    fn append_line(
        &self,
        at: OffsetDateTime,
        code: DiagnosticCode,
        place: Option<Place>,
    ) -> io::Result<()> {
        let at = stamp(at).ok_or(io::ErrorKind::InvalidInput)?;
        let BootLines {
            mut lines,
            left_out,
        } = self.read()?;
        if left_out > 0 {
            // Beside the new line, so that the cap does not drop it first.
            lines.push(BootLine {
                at: at.clone(),
                code: DiagnosticCode::LOG_ENTRIES_LOST,
                place: None,
            });
        }
        lines.push(BootLine { at, code, place });
        let mut kept: Vec<Vec<u8>> = Vec::new();
        let mut bytes = 0;
        for line in lines.iter().rev().map(BootLine::bytes) {
            bytes += line.len();
            if bytes > BOOT_CAP_BYTES {
                break;
            }
            kept.push(line);
        }
        kept.reverse();
        self.write_whole(&kept.concat())
    }

    fn write_whole(&self, content: &[u8]) -> io::Result<()> {
        let staged = self.dir.join(STAGED);
        meep_durable::remove_if_present(&staged)?;
        let mut file = meep_durable::create_owner_only(&staged)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        meep_core::failpoint!("boot.staged")?;
        std::fs::rename(&staged, self.dir.join(BOOT_FILE))?;
        meep_durable::sync_dir(&self.dir)
    }

    /// What the boot log holds; no file holds nothing.
    pub(crate) fn read(&self) -> io::Result<BootLines> {
        let path = self.dir.join(BOOT_FILE);
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(BootLines::default()),
            Ok(found) if found.is_file() => {}
            Ok(_) => return Err(io::ErrorKind::InvalidData.into()),
            Err(e) => return Err(e),
        }
        let mut content = Vec::new();
        std::fs::File::open(path)?
            .take(MOST_READ + 1)
            .read_to_end(&mut content)?;
        let mut found = BootLines::default();
        // Meep never leaves an empty file, only none, so an empty one was cut.
        if content.is_empty() {
            found.left_out += 1;
        }
        if content.len() as u64 > MOST_READ {
            content.pop();
            found.left_out += 1;
        }
        for line in String::from_utf8_lossy(&content).split_inclusive('\n') {
            // Without its end a line was cut, and may read as another code than the one written.
            match line.strip_suffix('\n').and_then(BootLine::parse) {
                Some(line) => found.lines.push(line),
                None => found.left_out += 1,
            }
        }
        Ok(found)
    }

    /// Remove the file, durably. No file is an empty boot log.
    pub(crate) fn clear(&self) -> io::Result<()> {
        meep_durable::remove_if_present(&self.dir.join(STAGED))?;
        let path = self.dir.join(BOOT_FILE);
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => meep_durable::remove_durably(&self.dir, &path),
        }
    }
}
