//! Single-instance activation. The request has no contents. Removing it
//! publishes a completed launch file or withdraws the request, exactly once.
use crate::launch::{Current, TokenEnd};
use crate::launch_file::{KeptLaunchFile, LaunchFileError, is_launch_file_name, write_answer};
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
    fn busy(error: &io::Error) -> bool {
        const SHARING_VIOLATION: i32 = 32;
        error.kind() == io::ErrorKind::WouldBlock
            || (cfg!(windows) && error.raw_os_error() == Some(SHARING_VIOLATION))
    }

    fn claim(&self) -> io::Result<()> {
        // A pending deletion may temporarily deny even a metadata lookup.
        // Never treat contention as proof of a completed answer.
        let until = Instant::now() + Duration::from_millis(10);
        loop {
            let result = self.claim_once();
            let transient = result
                .as_ref()
                .is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied || Self::busy(e));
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
    #[cfg(all(test, feature = "testing", any(windows, target_os = "linux")))]
    pub(super) fn with_pending_launch(mut self) -> Self {
        self.pending = true;
        self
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
        self.answer_at(lock, Instant::now())
    }
    fn answer_at(&mut self, lock: &StoreLock, now: Instant) -> Option<KeptLaunchFile> {
        // Prefer a fresh request to one still held by another program.
        let request = requests(&self.folder)
            .filter(|r| self.retry.get(&r.path).is_none_or(|until| *until <= now))
            .min_by_key(|r| self.retry.get(&r.path).copied());
        // An eligible retry is still older than a fresh request. Two busy
        // files must not take turns looking fresh and starve a third.
        self.retry.retain(|path, _| match plain(path) {
            Ok(valid) => valid,
            Err(e) => e.kind() != io::ErrorKind::NotFound,
        });
        self.answer_one(lock, request?)
    }
    fn answer_one(&mut self, lock: &StoreLock, request: Request) -> Option<KeptLaunchFile> {
        let pass = self.current.renew().ok()??;
        let page = page_for(pass, self.address);
        match write_answer(lock, &self.folder, request.answer.clone(), page.as_bytes()) {
            Ok(written) => self.publish(request, written.file),
            Err(error) => self.not_written(request, error),
        }
    }
    /// The request is tried again later. A file that is still there goes to the caller, which removes
    /// it on a later poll: its name is the request's, so the next try would find it in its way.
    fn not_written(
        &mut self,
        request: Request,
        error: LaunchFileError<'_>,
    ) -> Option<KeptLaunchFile> {
        self.retire();
        self.defer(request.path);
        error.leftover()
    }
    fn publish(
        &mut self,
        request: Request,
        file: crate::launch_file::LaunchFile<'_>,
    ) -> Option<KeptLaunchFile> {
        if let Err(error) = request.claim() {
            self.retire();
            // A sharing conflict can clear by the next poll. A withdrawal
            // leaves no request. Only persistent failures need the long delay.
            if Request::busy(&error) {
                self.retry.insert(request.path, Instant::now());
            } else if error.kind() != io::ErrorKind::NotFound {
                self.defer(request.path);
            }
            // No token is pending. The caller retries cleanup on the next
            // poll (finished is true), or at close if that happens first.
            return file.remove().err().map(|_| file.keep());
        }
        self.pending = true;
        Some(file.keep())
    }
}

impl Request {
    // Failure to create the optional request leaves the ordinary lock wait
    // in force. The folder, randomness and file mode must still be judged.
    pub(super) fn ask(dir: &Path) -> Result<Option<Self>, crate::start_failure::StartFailure> {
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
        let Ok(file) = meep_durable::create_owner_only(&path) else {
            return Ok(None);
        };
        if !crate::launch_file::file_is_owner_only(&file).unwrap_or(false) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(failed());
        }
        Ok(Some(Self { path, answer }))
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
    #[cfg(not(target_os = "macos"))]
    fn ask(dir: &Path) -> Request {
        Request::ask(dir).unwrap().expect("request created")
    }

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
        let first = ask(&dir);
        let other = ask(&dir);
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
        let ask = ask(&root.path().join("launch"));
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
        let request = ask(&meep.folder);
        let file = meep.folder.join(&request.answer);
        request.withdraw();
        assert!(meep.answer_one(&lock, request).is_none());
        assert_eq!(meep.current.get().end_if_due(), TokenEnd::NoExchange);
        assert!(!file.exists());
        let _next = ask(&meep.folder);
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
        let request = ask(&meep.folder);
        fs::create_dir(meep.folder.join(&request.answer)).unwrap();
        assert!(meep.answer(&lock).is_none());
        assert_eq!(meep.current.get().end_if_due(), TokenEnd::NoExchange);
        assert!(request.path.exists());
    }
    /// The write failed and so did the removal: the file goes to the caller, and once it is removed the
    /// same request is answered.
    #[test]
    #[cfg(not(target_os = "macos"))]
    fn a_file_left_by_a_failed_write_is_handed_over_and_does_not_block_the_retry() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let request = ask(&meep.folder);
        let left = meep.folder.join(&request.answer);
        fs::write(&left, b"partial").unwrap();
        let error = crate::launch_file::LaunchFile::failed_and_left(&meep.folder, &request.answer);

        let kept = meep
            .not_written(request, error)
            .expect("the file is handed over");
        assert!(meep.finished());
        kept.remove(&lock).unwrap();
        assert!(!left.exists());

        let later = Instant::now() + Duration::from_secs(61);
        let answer = meep.answer_at(&lock, later).expect("the retry is answered");
        meep.retire();
        answer.remove(&lock).unwrap();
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
        let request = ask(&meep.folder);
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
        let request = ask(&dir);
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
        let request = ask(&dir);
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
                let loser = here.err().or_else(|| there.err()).unwrap();
                assert!(loser.kind() == io::ErrorKind::NotFound || Request::busy(&loser));
            });
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn one_failed_request_does_not_delay_another() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let broken = ask(&meep.folder);
        fs::create_dir(meep.folder.join(&broken.answer)).unwrap();
        assert!(meep.answer(&lock).is_none());
        let next = ask(&meep.folder);
        let file = meep.answer(&lock).expect("independent request");
        assert!(next.answered() && !broken.answered());
        meep.retire();
        file.remove(&lock).unwrap();
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_short_hold_allows_the_very_next_look() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let request = ask(&meep.folder);
        let hold = claim_handle(&request.path).unwrap();
        assert!(meep.answer(&lock).is_none());
        assert!(!request.answered());
        drop(hold);
        let file = meep.answer(&lock).expect("next look");
        assert!(request.answered());
        meep.retire();
        file.remove(&lock).unwrap();
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_withdrawn_answer_keeps_its_cleanup_handle_on_failure() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let request = ask(&meep.folder);
        let pass = meep.current.renew().unwrap().unwrap();
        let page = page_for(pass, meep.address);
        let written =
            write_answer(&lock, &meep.folder, request.answer.clone(), page.as_bytes()).unwrap();
        request.withdraw();
        let path = written.file.path().to_owned();
        #[cfg(windows)]
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&path)
                .unwrap()
        };
        #[cfg(not(windows))]
        meep_durable::probe::fail_next_sync(&meep.folder);
        let retry = meep
            .publish(request, written.file)
            .expect("keep failed removal for retry");
        assert!(meep.finished());
        assert_eq!(meep.current.get().end_if_due(), TokenEnd::NoExchange);
        #[cfg(windows)]
        {
            assert!(path.exists());
            drop(held);
        }
        retry.remove(&lock).unwrap();
        assert!(!path.exists());
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_deferred_request_is_tried_again_after_one_minute() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let request = ask(&meep.folder);
        let before = Instant::now();
        meep.defer(request.path.clone());
        let after = Instant::now();
        assert!(
            meep.answer_at(&lock, before + Duration::from_secs(59))
                .is_none()
        );
        let file = meep
            .answer_at(&lock, after + Duration::from_secs(60))
            .expect("one minute");
        assert!(request.answered());
        meep.retire();
        file.remove(&lock).unwrap();
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn two_busy_requests_keep_their_turn_marks_until_they_leave() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let first = ask(&meep.folder);
        let one = claim_handle(&first.path).unwrap();
        assert!(meep.answer(&lock).is_none());
        let second = ask(&meep.folder);
        let two = claim_handle(&second.path).unwrap();
        assert!(meep.answer(&lock).is_none());
        assert!(meep.retry.contains_key(&first.path));
        assert!(meep.retry.contains_key(&second.path));

        let third = ask(&meep.folder);
        let file = meep.answer(&lock).expect("fresh request goes first");
        assert!(third.answered());
        meep.retire();
        file.remove(&lock).unwrap();
        drop((one, two));
        first.claim().unwrap();
        second.claim().unwrap();
        assert!(meep.finished());
        assert!(meep.answer(&lock).is_none());
        assert!(meep.retry.is_empty());
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_busy_request_cannot_monopolize_every_poll() {
        let root = folder();
        let lock = locked(root.path());
        let mut meep = running(root.path());
        let _first = ask(&meep.folder);
        let _second = ask(&meep.folder);
        let busy = requests(&meep.folder).next().unwrap();
        let _held = claim_handle(&busy.path).unwrap();
        assert!(meep.answer_one(&lock, busy).is_none());
        let file = meep.answer(&lock).expect("other request");
        meep.retire();
        file.remove(&lock).unwrap();
    }
}
