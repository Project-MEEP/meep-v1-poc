//! FOUND-16, #262. A retained ciphertext pair, distinct from a restore safety
//! copy and the disposable working copy. The pending log gets its final name
//! only once both files have been verified. Never sweep incomplete evidence.
use crate::{
    lock::StoreLock,
    restore::fs::{RestoreFs, StdFs},
    store::{STORE_FILE as DB, STORE_WAL_FILE as WAL},
};
use meep_durable::{NoLinks, create_owner_only, private_folder, rename_no_replace_with, sync_dir};
use rand::{TryRng, rngs::SysRng};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests;

pub(crate) const ROOT: &str = meep_core::errors::CopyFolder::Wal.name();

pub(crate) enum Evidence {
    None,
    Partial,
    Pair,
}

fn regular(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 0)
}

pub(crate) fn evidence(dir: &Path) -> io::Result<Evidence> {
    let root = dir.join(ROOT);
    match root.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Evidence::None),
        Ok(m) if m.is_dir() => {}
        _ => return Ok(Evidence::Partial),
    }
    let mut found = Evidence::None;
    for child in fs::read_dir(root)? {
        let path = child?.path();
        if path.symlink_metadata()?.is_dir() && regular(&path.join(DB)) && regular(&path.join(WAL))
        {
            return Ok(Evidence::Pair);
        }
        found = Evidence::Partial;
    }
    Ok(found)
}
const WRITING: &str = "store.db-wal.partial";

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Root,
    Reserved,
    DbWritten,
    DbSynced,
    WalWritten,
    WalSynced,
    Verified,
    Linked,
    Published,
}

pub(crate) fn keep_if_needed(dir: &Path, lock: &StoreLock) -> io::Result<Option<PathBuf>> {
    use crate::restore::space::{FreeSpace, StoreVolume};
    with_space(dir, lock, |folder| StoreVolume.free_bytes(folder))
}

fn with_space(
    dir: &Path,
    lock: &StoreLock,
    free: impl FnOnce(&Path) -> io::Result<u64>,
) -> io::Result<Option<PathBuf>> {
    if !super::suspect(dir)? {
        return Ok(None);
    }
    #[cfg(test)]
    crate::startup::lock_test::observe(crate::startup::lock_test::Point::Reuse);
    if let Some(existing) = identical(dir)? {
        return Ok(Some(existing));
    }
    let total = dir
        .join(DB)
        .symlink_metadata()?
        .len()
        .checked_add(dir.join(WAL).symlink_metadata()?.len())
        .ok_or(io::ErrorKind::StorageFull)?;
    #[cfg(test)]
    crate::startup::lock_test::observe(crate::startup::lock_test::Point::Space);
    let available = free(dir)?;
    if available.saturating_sub(crate::restore::space::D168_MARGIN.bytes(available)) < total {
        return Err(io::ErrorKind::StorageFull.into());
    }
    let mut nonce = [0; 16];
    SysRng
        .try_fill_bytes(&mut nonce)
        .map_err(|_| io::ErrorKind::Other)?;
    let id = ["pending-", &data_encoding::HEXLOWER.encode(&nonce)].concat();
    retain(dir, lock, &id, |_step, _| {
        #[cfg(test)]
        crate::startup::lock_test::observe(crate::startup::lock_test::Point::Archive(
            _step as usize,
        ));
        Ok(())
    })
    .map(Some)
}

// Fresh proof on each attempt. Never rely on a directory name or a cached digest.
fn identical(dir: &Path) -> io::Result<Option<PathBuf>> {
    let root = dir.join(ROOT);
    match root.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_dir() => {}
        _ => return Err(io::ErrorKind::InvalidData.into()),
    }
    let _parent = private(&root)?;
    let db = fingerprint(&dir.join(DB))?;
    let wal = fingerprint(&dir.join(WAL))?;
    for child in fs::read_dir(&root)? {
        let Ok(child) = child else { continue };
        let path = child.path();
        let name = child.file_name();
        let Some(name) = name.to_str() else { continue };
        let id = name.strip_prefix("pending-").unwrap_or(name);
        if !valid(id) || !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            continue;
        }
        if !matches_pair(dir, &path, db, wal).unwrap_or(false) {
            continue;
        }
        if fingerprint(&dir.join(DB))? != db || fingerprint(&dir.join(WAL))? != wal {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let pending = root.join(["pending-", id].concat());
        if pending != path && move_folder(&path, &pending).is_err() {
            continue;
        }
        sync_dir(&root)?;
        return Ok(Some(pending));
    }
    Ok(None)
}

type Fingerprint = (u64, [u8; 32]);

fn matches_pair(dir: &Path, path: &Path, db: Fingerprint, wal: Fingerprint) -> io::Result<bool> {
    let _guard = private(path)?;
    for (file, expected) in [(DB, db), (WAL, wal)] {
        let copy = path.join(file);
        if fingerprint(&copy)? != expected || !independent(&dir.join(file), &copy)? {
            return Ok(false);
        }
    }
    if !super::suspect(path)? {
        return Ok(false);
    }
    sync_dir(path)?;
    Ok(true)
}

#[cfg(unix)]
fn independent(live: &Path, copy: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let a = live.metadata()?;
    let b = copy.metadata()?;
    Ok((a.dev(), a.ino()) != (b.dev(), b.ino()))
}

#[cfg(windows)]
fn independent(live: &Path, copy: &Path) -> io::Result<bool> {
    use std::os::windows::fs::OpenOptionsExt;
    // An exclusive handle also denies a read through a second hard link.
    // A sharing conflict with a scanner likewise rules out reuse this time.
    let _held = fs::File::options().read(true).share_mode(0).open(copy)?;
    fs::File::open(live).map(|_| true)
}

#[cfg(not(any(unix, windows)))]
fn independent(_: &Path, _: &Path) -> io::Result<bool> {
    Ok(false)
}

fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit())
}

fn private(path: &Path) -> io::Result<meep_durable::JudgedFolder> {
    private_folder(path).map_err(|e| match e {
        meep_durable::PrivateFolderError::Io(cause) => cause,
        _ => io::ErrorKind::PermissionDenied.into(),
    })
}

// Caller has the store lock. A collision is a refusal, never an invitation
// to use a previously created directory. No name is derived from user data.
fn retain(
    dir: &Path,
    _lock: &StoreLock,
    id: &str,
    at: impl Fn(Step, &Path) -> io::Result<()>,
) -> io::Result<PathBuf> {
    let db = fingerprint(&dir.join(DB))?;
    let wal = fingerprint(&dir.join(WAL))?;
    let root = dir.join(ROOT);
    let _parent = private(&root)?;
    sync_dir(dir)?;
    at(Step::Root, &root)?;
    let path = root.join(id);
    let builder = &mut fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&path)?;
    let mut attempt = Attempt {
        dir: &path,
        created: Vec::new(),
    };
    let _guard = private(&path)?;
    sync_dir(&root)?;
    at(Step::Reserved, &path)?;
    for (name, target, written, synced) in [
        (DB, DB, Step::DbWritten, Step::DbSynced),
        (WAL, WRITING, Step::WalWritten, Step::WalSynced),
    ] {
        let mut source = fs::File::open(dir.join(name))?;
        let mut copy = create_owner_only(&path.join(target))?;
        attempt.created.push(target);
        io::copy(&mut source, &mut copy)?;
        at(written, &path)?;
        copy.sync_all()?;
        at(synced, &path)?;
    }
    sync_dir(&path)?;
    for (name, target, expected) in [(DB, DB, db), (WAL, WRITING, wal)] {
        if fingerprint(&path.join(target))? != expected || fingerprint(&dir.join(name))? != expected
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    if !super::suspect_file(&path.join(WRITING))? {
        return Err(io::ErrorKind::InvalidData.into());
    }
    at(Step::Verified, &path)?;
    let mut linked = Ok(());
    let moved = rename_no_replace_with(
        &path.join(WRITING),
        &path.join(WAL),
        NoLinks::Refuse,
        || {
            attempt.created.clear();
            linked = at(Step::Linked, &path);
        },
    )?;
    linked?;
    if !moved.flushed || moved.source_kept {
        return Err(io::ErrorKind::Other.into());
    }
    at(Step::Published, &path)?;
    drop(attempt);
    Ok(path)
}

// Only exclusive creates made in this attempt. Publication disarms cleanup
// even if a later flush or unlink fails. A crash never enters Drop.
struct Attempt<'a> {
    dir: &'a Path,
    created: Vec<&'static str>,
}
impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        if !self.dir.symlink_metadata().is_ok_and(|m| m.is_dir())
            || !matches!(self.dir.join(WAL).symlink_metadata(),Err(e) if e.kind()==io::ErrorKind::NotFound)
        {
            return;
        }
        for name in &self.created {
            let _ = fs::remove_file(self.dir.join(name));
        }
        let _ = fs::remove_dir(self.dir);
    }
}

fn fingerprint(path: &Path) -> io::Result<Fingerprint> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((meta.len(), StdFs.sha256(path)?))
}

// Only directories published by retain can carry a warning. Tie a reminder
// to this database across checkpoints by its SQLCipher file salt (first 16
// bytes). This is a correlation hint only. It never authorizes use of data.
pub(crate) fn pending(dir: &Path) -> Pending {
    let mut paths = Vec::new();
    let mut skipped = false;
    let looked = collect_pending(dir, &mut paths, &mut skipped);
    Pending {
        paths,
        skipped: skipped || looked.is_err(),
    }
}

pub(crate) struct Pending {
    pub paths: Vec<PathBuf>,
    /// A copy could not be checked. The caller logs it, once per scan.
    pub skipped: bool,
}

fn collect_pending(dir: &Path, paths: &mut Vec<PathBuf>, skipped: &mut bool) -> io::Result<()> {
    let root = dir.join(ROOT);
    match root.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Ok(m) if m.is_dir() => {}
        _ => return Err(io::ErrorKind::InvalidData.into()),
    }
    let live = salt(&dir.join(DB))?;
    for item in fs::read_dir(root)? {
        let Ok(child) = item else {
            *skipped = true;
            continue;
        };
        let name = child.file_name();
        let Some(id) = name.to_str().and_then(|s| s.strip_prefix("pending-")) else {
            continue;
        };
        if !valid(id) {
            continue;
        }
        let path = child.path();
        match reminder_salt(&path) {
            Ok(value) if value == live => paths.push(path),
            Ok(_) => {}
            Err(_) => *skipped = true,
        }
    }
    Ok(())
}

fn reminder_salt(path: &Path) -> io::Result<[u8; 16]> {
    if !path.symlink_metadata()?.is_dir() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let db = path.join(DB);
    let meta = db.symlink_metadata()?;
    if !meta.is_file() || meta.len() < crate::store::MIN_STORE_FILE_BYTES || !super::suspect(path)?
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    salt(&db)
}

fn salt(path: &Path) -> io::Result<[u8; 16]> {
    use std::io::Read;
    let mut bytes = [0; 16];
    fs::File::open(path)?.read_exact(&mut bytes)?;
    Ok(bytes)
}

// The caller holds this store's lock. No caller-supplied name, no deletion.
// Each successful rename acknowledges just one copy, even if a later one fails.
pub(crate) fn acknowledge(dir: &Path, paths: &mut Vec<PathBuf>) -> io::Result<()> {
    let root = dir.join(ROOT);
    while let Some(path) = paths.last() {
        let id = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("pending-"))
            .ok_or(io::ErrorKind::InvalidInput)?;
        let to = root.join(id);
        if !root.symlink_metadata()?.is_dir() || !path.symlink_metadata()?.is_dir() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        move_folder(path, &to)?;
        paths.pop();
        sync_dir(&root)?;
    }
    Ok(())
}

fn move_folder(path: &Path, to: &Path) -> io::Result<()> {
    match to.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => fs::rename(path, to),
        Err(e) => Err(e),
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
    }
}
