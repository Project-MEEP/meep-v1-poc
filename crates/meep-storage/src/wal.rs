//! FOUND-16, #262. Inspect only, never replay. SQLite file format section 4:
//! https://sqlite.org/fileformat2.html#walformat . A valid prefix may itself
//! end in a perfectly consistent older store. This is not a proof of origin.
//! No key, connection or shared-memory index is needed.
use crate::store::STORE_WAL_FILE;
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

#[cfg(test)]
mod tests;

// Owner decision 2026-12-29. A torn commit can also be an interrupted write.
const WARN_ON_TORN_COMMIT: bool = true;

// The Unix VFS resolves a file symlink before appending "-wal". Check
// before routing (even a dangling link is evidence), then again before
// writable open. Never feed an alias pair to the ordinary copy path.
#[cfg(unix)]
pub(super) fn checked_link(dir: &Path) -> io::Result<bool> {
    let db = dir.join(crate::store::STORE_FILE);
    match db.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => {}
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    }
    let mut target = db.canonicalize()?.into_os_string();
    target.push("-wal");
    if suspect_file(Path::new(&target))? {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(true)
}

pub(super) fn suspect(dir: &Path) -> io::Result<bool> {
    #[cfg(unix)]
    if checked_link(dir)? {
        return Ok(false);
    }
    suspect_file(&dir.join(STORE_WAL_FILE))
}

fn suspect_file(path: &Path) -> io::Result<bool> {
    let size = match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
        Ok(meta) if meta.is_file() => meta.len(),
        Ok(_) => return Err(io::ErrorKind::InvalidData.into()),
    };
    stable_read(fs::File::open(path)?, size)
}

fn stable_read(mut file: fs::File, size: u64) -> io::Result<bool> {
    let result = inspect(&mut file, size)?;
    if file.metadata()?.len() != size {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(result)
}

fn inspect(file: &mut impl Read, size: u64) -> io::Result<bool> {
    // An interrupted header alone cannot contain a commit.
    if size <= 32 {
        return Ok(false);
    }
    let mut header = [0; 32];
    file.read_exact(&mut header)?;
    let mut sum = match word(&header) {
        0x377f0682 => Checksum::new(u32::from_le_bytes),
        0x377f0683 => Checksum::new(u32::from_be_bytes),
        _ => return Ok(true),
    };
    let page = word(&header[8..]);
    sum.feed(&header[..24]);
    if word(&header[4..]) != 3_007_000
        || !(512..=65536).contains(&page)
        || !page.is_power_of_two()
        || !sum.matches(&header[24..])
    {
        return Ok(true);
    }
    let mut frame = vec![0; 24 + page as usize];
    let mut remaining = size - 32;
    let mut readable = true;
    while remaining != 0 {
        let n = remaining.min(frame.len() as u64) as usize;
        file.read_exact(&mut frame[..n])?;
        remaining -= n as u64;
        if n < 8 {
            break;
        }
        let commit = word(&frame[4..]) != 0;
        if n < frame.len() {
            return Ok(WARN_ON_TORN_COMMIT
                && commit
                && (n < 16 || !older_generation(&header, &frame)));
        }
        if readable {
            sum.feed(&frame[..8]);
            sum.feed(&frame[24..]);
            readable =
                word(&frame) != 0 && frame[8..16] == header[16..24] && sum.matches(&frame[16..]);
        }
        // Once SQLite stops, only look for evidence of a commit. Never
        // resume accepting frames after the break, even with matching salts.
        if !readable && commit && !older_generation(&header, &frame) {
            return Ok(true);
        }
    }
    Ok(false)
}

// A reset increments salt-1 and randomizes salt-2. Older frames can remain
// for several resets. A single damaged salt word is not evidence of reuse.
fn older_generation(header: &[u8], frame: &[u8]) -> bool {
    let age = word(&header[16..]).wrapping_sub(word(&frame[8..]));
    (1..=i32::MAX as u32).contains(&age) && header[20..24] != frame[12..16]
}

// All stored fields are big-endian. Only checksum inputs use the magic's order.
fn word(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

struct Checksum {
    decode: fn([u8; 4]) -> u32,
    a: u32,
    b: u32,
}

impl Checksum {
    fn new(decode: fn([u8; 4]) -> u32) -> Self {
        Self { decode, a: 0, b: 0 }
    }

    fn feed(&mut self, bytes: &[u8]) {
        for &[a, b, c, d, e, f, g, h] in bytes.as_chunks::<8>().0 {
            self.a = self
                .a
                .wrapping_add((self.decode)([a, b, c, d]))
                .wrapping_add(self.b);
            self.b = self
                .b
                .wrapping_add((self.decode)([e, f, g, h]))
                .wrapping_add(self.a);
        }
    }

    fn matches(&self, bytes: &[u8]) -> bool {
        self.a == word(bytes) && self.b == word(&bytes[4..])
    }
}

pub(crate) mod archive;
