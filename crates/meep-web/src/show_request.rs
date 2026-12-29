//! Single-instance activation. The request has no contents. Removing it
//! publishes a completed launch file or withdraws the request, exactly once.
use crate::launch::{Current, TokenEnd};
use crate::launch_file::{KeptLaunchFile, is_launch_file_name, write_answer};
use crate::launch_page::page_for;
use meep_storage::lock::StoreLock;
use std::{
    collections::HashMap,
    fs, io,
    net::SocketAddrV4,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(super) struct Request {
    path: PathBuf,
    answer: String,
}

fn plain(path: &Path) -> io::Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Ok(false);
        }
    }
    Ok(meta.is_file())
}

fn requests(folder: &Path) -> impl Iterator<Item = Request> + use<> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let digits = name
                .to_str()?
                .strip_prefix("meep-show-")?
                .strip_suffix(".request")?;
            let answer = format!("meep-launch-{digits}.html");
            let path = entry.path();
            (is_launch_file_name(&answer) && plain(&path).ok()?).then_some(Request { path, answer })
        })
}

impl Request {
    fn claim(&self) -> io::Result<()> {
        // A pending deletion may temporarily deny even a metadata lookup.
        // Never treat contention as proof of a completed answer.
        const SHARING_VIOLATION: i32 = 32;
        let until = Instant::now() + Duration::from_millis(10);
        loop {
            let result = self.claim_once();
            let transient = result.as_ref().is_err_and(|e| {
                matches!(
                    e.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::WouldBlock
                ) || (cfg!(windows) && e.raw_os_error() == Some(SHARING_VIOLATION))
            });
            if !transient || Instant::now() >= until {
                return result;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn claim_once(&self) -> io::Result<()> {
        let _claim = claim_handle(&self.path)?;
        fs::remove_file(&self.path)
    }
}

// The request itself is the lock. Neither side writes or reads its contents.
// Windows can report two successful deletes before the last handle closes.
// Deny competing writers from open through close, still permitting deletion.
fn claim_handle(path: &Path) -> io::Result<fs::File> {
    if !plain(path)? {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut options = fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const SHARE_DELETE: u32 = 4;
        options.share_mode(SHARE_DELETE);
    }
    let file = options.write(true).open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => Err(io::ErrorKind::WouldBlock.into()),
        Err(fs::TryLockError::Error(error)) => Err(error),
    }
}

pub(super) struct Running {
    folder: PathBuf,
    address: SocketAddrV4,
    current: Current,
    retry: HashMap<PathBuf, Instant>,
    pending: bool,
}

impl Running {
    pub(super) fn signed_in(folder: PathBuf, address: SocketAddrV4, current: Current) -> Self {
        let mut running = Self {
            folder,
            address,
            current,
            retry: HashMap::new(),
            pending: false,
        };
        running.clear();
        running
    }
    fn clear(&mut self) {
        for request in requests(&self.folder) {
            if let Err(error) = request.claim()
                && error.kind() != io::ErrorKind::NotFound
            {
                self.defer(request.path);
            }
        }
    }
    fn defer(&mut self, path: PathBuf) {
        self.retry
            .insert(path, Instant::now() + Duration::from_secs(60));
    }
    pub(super) fn retire(&self) {
        self.current.get().retire();
    }

    pub(super) fn finished(&mut self) -> bool {
        if !self.pending {
            return true;
        }
        match self.current.get().end_if_due() {
            TokenEnd::NotYet { .. } => false,
            TokenEnd::Exchanged => {
                self.pending = false;
                self.clear();
                true
            }
            TokenEnd::NoExchange => {
                self.pending = false;
                true
            }
        }
    }

    pub(super) fn answer(&mut self, lock: &StoreLock) -> Option<KeptLaunchFile> {
        let now = Instant::now();
        self.retry.retain(|_, until| now < *until);
        let request = requests(&self.folder).find(|r| !self.retry.contains_key(&r.path))?;
        self.answer_one(lock, request)
    }
    fn answer_one(&mut self, lock: &StoreLock, request: Request) -> Option<KeptLaunchFile> {
        let pass = self.current.renew().ok()??;
        let page = page_for(pass, self.address);
        let written = write_answer(lock, &self.folder, request.answer.clone(), page.as_bytes());
        let Ok(written) = written else {
            self.retire();
            self.defer(request.path);
            return None;
        };
        if let Err(error) = request.claim() {
            self.retire();
            let _ = written.file.remove();
            // A withdrawal is a normal race. Only an unremovable request
            // needs a delay before another attempt.
            if error.kind() != io::ErrorKind::NotFound {
                self.defer(request.path);
            }
            return None;
        }
        self.pending = true;
        Some(written.file.keep())
    }
}

impl Request {
    pub(super) fn ask(dir: &Path) -> Result<Self, crate::start_failure::StartFailure> {
        use crate::start_failure::StartFailure;
        let failed = || StartFailure::FolderRefused(dir.to_owned());
        let answer = crate::launch_file::launch_file_name(&crate::random::Secret::generate()?);
        let name = answer
            .replace("meep-launch-", "meep-show-")
            .replace(".html", ".request");
        let path = dir.join(name);
        if dir.join(&answer).try_exists().map_err(|_| failed())? {
            return Err(failed());
        }
        let file = meep_durable::create_owner_only(&path).map_err(|_| failed())?;
        if !crate::launch_file::file_is_owner_only(&file).unwrap_or(false) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(failed());
        }
        Ok(Self { path, answer })
    }
    pub(super) fn answered(&self) -> bool {
        matches!(plain(&self.path),Err(e) if e.kind()==io::ErrorKind::NotFound)
    }
    // Reconcile the last poll and withdrawal by the result of removal,
    // never by the presence of a possibly partial launch file alone.
    pub(super) fn finish(&self) -> io::Result<Option<PathBuf>> {
        match self.claim() {
            Ok(()) => return Err(io::ErrorKind::TimedOut.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let path = self.path.with_file_name(&self.answer);
        match plain(&path) {
            Ok(true) => Ok(Some(path)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }
    pub(super) fn withdraw(&self) {
        let _ = self.claim();
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    fn folder() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        #[cfg(not(target_os = "macos"))]
        crate::launch_folders::guard(&root.path().join("launch")).unwrap();
        #[cfg(target_os = "macos")]
        fs::create_dir(root.path().join("launch")).unwrap();
        root
    }
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn only_own_complete_answer_or_silent_clear() {
        let root = folder();
        let dir = root.path().join("launch");
        let first = Request::ask(&dir).unwrap();
        let other = Request::ask(&dir).unwrap();
        assert!(first.path != other.path && first.answer != other.answer);
        assert_eq!(fs::metadata(&first.path).unwrap().len(), 0);
        fs::write(dir.join(&first.answer), b"complete").unwrap();
        assert!(!first.answered());
        first.claim().unwrap();
        assert!(first.answered());
        assert!(
            first
                .finish()
                .unwrap()
                .is_some_and(|p| p == dir.join(&first.answer))
        );
        other.claim().unwrap();
        assert!(other.finish().unwrap().is_none());
    }
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn timeout_withdraws_even_if_a_file_is_being_written() {
        let root = folder();
        let ask = Request::ask(&root.path().join("launch")).unwrap();
        fs::write(ask.path.with_file_name(&ask.answer), b"partial").unwrap();
        assert!(ask.finish().is_err());
        assert!(!ask.path.exists());
        assert!(ask.claim().is_err());
    }

    #[cfg(not(target_os = "macos"))]
    fn locked(root: &Path) -> StoreLock {
        let meep_storage::lock::LockOutcome::Acquired(lock) = meep_storage::lock::acquire(root)
        else {
            panic!()
        };
        lock
    }
    #[cfg(not(target_os = "macos"))]
    fn running(root: &Path) -> Running {
        let (exchange, _) = crate::launch::Exchange::begin().unwrap();
        exchange.retire();
        Running::signed_in(
            root.join("launch"),
            "127.0.0.1:12345".parse().unwrap(),
            Current::first(exchange.into()),
        )
    }
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn withdrawal_during_the_answer_leaves_no_pass_or_delay() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let request = Request::ask(&meep.folder).unwrap();
        let file = meep.folder.join(&request.answer);
        request.withdraw();
        assert!(meep.answer_one(&lock, request).is_none());
        assert_eq!(meep.current.get().end_if_due(), TokenEnd::NoExchange);
        assert!(!file.exists());
        let _next = Request::ask(&meep.folder).unwrap();
        let answer = meep.answer(&lock).unwrap();
        meep.retire();
        answer.remove(&lock).unwrap();
    }
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn a_failed_write_keeps_the_request_and_retires_the_exchange() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let request = Request::ask(&meep.folder).unwrap();
        fs::create_dir(meep.folder.join(&request.answer)).unwrap();
        assert!(meep.answer(&lock).is_none());
        assert_eq!(meep.current.get().end_if_due(), TokenEnd::NoExchange);
        assert!(request.path.exists());
    }
    #[cfg(feature = "testing")]
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn a_later_timeout_leaves_the_next_request_for_a_fresh_launch() {
        use std::sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        };
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let clock = Arc::new(AtomicU64::new(0));
        let seconds = clock.clone();
        let zero = Instant::now();
        let (exchange, _) = crate::launch::testing::begin_with_clock(move || {
            zero + Duration::from_secs(seconds.load(Ordering::SeqCst))
        })
        .unwrap();
        meep.current = Current::first(exchange.into());
        meep.pending = true;
        let request = Request::ask(&meep.folder).unwrap();
        clock.store(59, Ordering::SeqCst);
        assert!(!meep.finished());
        clock.store(60, Ordering::SeqCst);
        assert!(meep.finished());
        assert!(request.path.exists());
        let file = meep.answer(&lock).unwrap();
        assert!(request.answered());
        meep.retire();
        assert_eq!(meep.current.get().end_if_due(), TokenEnd::NoExchange);
        file.remove(&lock).unwrap();
    }
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn a_directory_named_like_a_request_is_ignored() {
        let root = folder();
        let dir = root.path().join("launch");
        let request = Request::ask(&dir).unwrap();
        request.withdraw();
        fs::create_dir(&request.path).unwrap();
        assert!(requests(&dir).next().is_none());
    }
    #[cfg(unix)]
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn a_link_named_like_a_request_is_ignored() {
        let root = folder();
        let dir = root.path().join("launch");
        let request = Request::ask(&dir).unwrap();
        request.withdraw();
        let target = dir.join("other");
        fs::write(&target, []).unwrap();
        std::os::unix::fs::symlink(target, &request.path).unwrap();
        assert!(requests(&dir).next().is_none());
    }

    fn empty_request(dir: &Path) -> Request {
        let path = dir.join("empty.request");
        fs::File::create_new(&path).unwrap();
        Request {
            path,
            answer: String::new(),
        }
    }

    #[test]
    fn process_exit_releases_the_request() {
        const CHILD: &str = "MEEP_TEST_REQUEST_LOCK_CHILD";
        if std::env::var_os(CHILD).is_some() {
            let _held = claim_handle(Path::new("empty.request")).unwrap();
            // End the test process without running the guard's destructor.
            std::process::exit(37);
        }
        let root = tempfile::tempdir().unwrap();
        let ask = empty_request(root.path());
        let held = claim_handle(&ask.path).unwrap();
        assert!(ask.claim().is_err());
        assert!(ask.path.exists());
        drop(held);
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .current_dir(root.path())
            .args([
                "--exact",
                "show_request::tests::process_exit_releases_the_request",
            ])
            .env(CHILD, "1")
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert_eq!(status.code(), Some(37));
                break;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("request holder did not exit");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        ask.claim().unwrap();
        assert!(!ask.path.exists());
    }

    #[test]
    fn exactly_one_removal_wins_on_this_filesystem() {
        use std::{sync::Barrier, thread};
        let root = folder();
        let dir = root.path().join("launch");
        for _ in 0..128 {
            let ask = empty_request(&dir);
            let ready = Barrier::new(2);
            thread::scope(|scope| {
                let other = scope.spawn(|| {
                    ready.wait();
                    ask.claim()
                });
                ready.wait();
                let here = ask.claim();
                let there = other.join().unwrap();
                assert_ne!(here.is_ok(), there.is_ok());
                assert_eq!(
                    here.err().or_else(|| there.err()).unwrap().kind(),
                    io::ErrorKind::NotFound
                );
            });
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn one_failed_request_does_not_delay_another() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let broken = Request::ask(&meep.folder).unwrap();
        fs::create_dir(meep.folder.join(&broken.answer)).unwrap();
        assert!(meep.answer(&lock).is_none());
        let next = Request::ask(&meep.folder).unwrap();
        let file = meep.answer(&lock).expect("independent request");
        assert!(next.answered() && !broken.answered());
        meep.retire();
        file.remove(&lock).unwrap();
    }
}
