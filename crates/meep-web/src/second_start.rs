//! How a start waits for the store (spec 002 FR-024, FOUND-04, PLAN-19, T145; SEC-08, "How a second
//! start waits"). A Meep that nobody signed in to stops by itself after its 60 seconds, so a start that
//! meets one waits for it and then opens.
//!
//! Only the store's lock decides who holds the store. The launch file of the other Meep is a sign that
//! the lock will probably come free, and it can be wrong in two ways that the owner accepted: the start
//! refuses too early when the release of the lock is held up, and too late when a used launch file could
//! not be removed.
//!
//! With a held lock the second start asks for a fresh launch in the private folder.
//! A completed answer or a sign-in clearing the request ends the wait.
//! The owner sees nothing of a short wait. A longer one is said once, because the person who opened Meep
//! would otherwise take it for a start that did not work (owner, 2026-12-28).

use crate::launch_file::has_waiting_launch;
use meep_storage::startup::{self, FolderOutcome, LockedFolder, Refusal};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

/// How long a start tries while nothing says that the other Meep will stop.
const LIMIT_WITHOUT_SIGN: Duration = Duration::from_secs(2);

/// How long a start tries at most, from its first look: the token's 60 seconds, and 10 for the other
/// Meep to close. Nothing extends it.
const LIMIT: Duration = Duration::from_secs(70);

/// How long a start waits before it says so. Longer than `LIMIT_WITHOUT_SIGN`, so a start that finds
/// Meep in use says only that.
const SAY_AFTER: Duration = Duration::from_secs(3);

/// The pause between two tries.
const PAUSE: Duration = Duration::from_millis(100);

/// What the wait looks at, so that a test can bring its own time.
trait World {
    fn try_lock(&mut self) -> Result<FolderOutcome, Refusal>;
    fn has_sign(&mut self) -> bool;
    fn say_waiting(&mut self);
    fn now(&self) -> Instant;
    fn pause(&mut self, length: Duration);
}

struct ThisComputer<'a, F: FnMut()> {
    store: &'a Path,
    launch_folder: &'a Path,
    say_waiting: F,
}

impl<F: FnMut()> World for ThisComputer<'_, F> {
    fn try_lock(&mut self) -> Result<FolderOutcome, Refusal> {
        startup::try_lock(self.store)
    }

    fn has_sign(&mut self) -> bool {
        has_waiting_launch(self.launch_folder, SystemTime::now())
    }

    fn say_waiting(&mut self) {
        (self.say_waiting)();
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn pause(&mut self, length: Duration) {
        thread::sleep(length);
    }
}

/// Takes the lock of the store in the folder `store`, waiting for a Meep that nobody has signed in to.
/// It blocks its thread for at most 70 seconds and a try. `say_waiting` runs at most once, on this
/// thread and between two tries, when the wait takes longer than 3 seconds.
///
/// # Errors
/// `AlreadyOpen` when the store stays held, or at once when Meep cannot tell whether it is held.
#[cfg(test)]
fn wait_for_store(
    store: &Path,
    launch_folder: &Path,
    say_waiting: impl FnMut(),
) -> Result<LockedFolder, Refusal> {
    wait(&mut ThisComputer {
        store,
        launch_folder,
        say_waiting,
    })
}

/// Called with the folder guards held. A request is made only on a
/// definite Held, never on CannotTell or when this start got the lock.
pub(crate) fn start_or_show(
    store: &Path,
    launch_folder: &Path,
    say_waiting: impl FnMut(),
    open: impl FnOnce(&Path) -> Result<(), crate::opener::OpenerError>,
) -> Result<Option<LockedFolder>, crate::start_failure::StartFailure> {
    let mut computer = ThisComputer {
        store,
        launch_folder,
        say_waiting,
    };
    wait_and_show(&mut computer, launch_folder, open)
}

fn wait_and_show(
    computer: &mut impl World,
    launch_folder: &Path,
    open: impl FnOnce(&Path) -> Result<(), crate::opener::OpenerError>,
) -> Result<Option<LockedFolder>, crate::start_failure::StartFailure> {
    use crate::{show_request::Request, start_failure::StartFailure};
    let mut request = None;
    let mut guards = None;
    let outcome = wait_with(computer, || {
        let ask = request.get_or_insert_with(|| {
            guards = Some(
                crate::launch_folders::guard(launch_folder)
                    .map_err(|_| StartFailure::FolderRefused(launch_folder.to_owned()))?,
            );
            Request::ask(launch_folder)
        });
        match ask {
            Err(_) => true,
            Ok(request) => request.as_ref().is_some_and(Request::answered),
        }
    });
    let Some(ask) = request.transpose()?.flatten() else {
        return outcome?.map(Some).ok_or(Refusal::AlreadyOpen.into());
    };
    match outcome {
        Ok(Some(folder)) => {
            ask.withdraw();
            Ok(Some(folder))
        }
        Ok(None) => {
            if let Some(path) = ask.finish().map_err(|_| Refusal::AlreadyOpen)?
                && let Err(error) = open(&path)
                && let Some(reason) = StartFailure::of_opener(error, launch_folder)
            {
                return Err(reason);
            }
            Ok(None)
        }
        Err(error) => {
            ask.withdraw();
            Err(error.into())
        }
    }
}

#[cfg(test)]
fn wait(world: &mut impl World) -> Result<LockedFolder, Refusal> {
    wait_with(world, || false)?.ok_or(Refusal::AlreadyOpen)
}

/// The time is looked at before each try, and again after each look for a sign, before the sign may end
/// the 2 seconds. So a pause that took longer than asked, as on a computer that slept, gives no try after
/// the limit, and a look that ends at the limit or later changes nothing, whatever it saw. Exactly at the
/// limit there is one last try.
/// None means to settle the request, including one answered at the limit.
fn wait_with(
    world: &mut impl World,
    mut answered: impl FnMut() -> bool,
) -> Result<Option<LockedFolder>, Refusal> {
    let first_look = world.now();
    let mut without_sign_since = Some(first_look);
    let mut has_said = false;
    loop {
        if time_left(first_look, without_sign_since, world.now()).is_none() {
            return Ok(None);
        }
        match world.try_lock()? {
            FolderOutcome::Locked(folder) => return Ok(Some(folder)),
            FolderOutcome::CannotTell(_) => return Err(Refusal::AlreadyOpen),
            FolderOutcome::Held => {
                if answered() {
                    return Ok(None);
                }
            }
        }
        let now = world.now();
        if time_left(first_look, without_sign_since, now).is_none_or(|left| left.is_zero()) {
            return Ok(None);
        }
        let has_sign = world.has_sign();
        let now = world.now();
        match time_left(first_look, without_sign_since, now) {
            // The sign came too late. Still settle the outstanding
            // request exactly as after a long pause, without another try.
            None => return Ok(None),
            Some(Duration::ZERO) => continue,
            Some(_) => {}
        }
        without_sign_since = if has_sign {
            None
        } else {
            without_sign_since.or(Some(now))
        };
        // Only beside a sign: the message may take seconds, which the 2 seconds do not have.
        if has_sign && !has_said && now.saturating_duration_since(first_look) >= SAY_AFTER {
            has_said = true;
            world.say_waiting();
        }
        let left = time_left(first_look, without_sign_since, now).unwrap_or_default();
        world.pause(left.min(PAUSE));
    }
}

/// The time to the earlier of the two limits; zero exactly at it, `None` after it.
fn time_left(
    first_look: Instant,
    without_sign_since: Option<Instant>,
    now: Instant,
) -> Option<Duration> {
    let end = first_look + LIMIT;
    let end = without_sign_since.map_or(end, |since| end.min(since + LIMIT_WITHOUT_SIGN));
    end.checked_duration_since(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use meep_core::errors::{Cause, Error};
    use std::ops::Range;

    /// What a start meets, in milliseconds after its first look. Time passes only in its
    /// pauses and in a slow look.
    struct Other {
        /// When a launch file that counts as a sign is there.
        sign: Vec<Range<u64>>,
        /// From when on the lock is free.
        free_from: u64,
        /// Meep cannot tell whether the lock is held.
        cannot_tell: bool,
        begin: Instant,
        passed: Duration,
        folder: tempfile::TempDir,
        /// A pause that ends after the first time does not end before the second: the clock jumps.
        jump: Option<(u64, u64)>,
        /// The first look for a sign that begins at the first time or later ends at the second. It sees
        /// what is there at its end.
        slow_look: Option<(u64, u64)>,
        /// When the start said that it waits.
        said: Vec<u64>,
    }

    const NEVER: u64 = u64::MAX;

    fn seconds(count: u64) -> u64 {
        count * 1000
    }

    /// A launch file that counts as a sign from the one time to just before the other.
    fn there(from: u64, to: u64) -> Range<u64> {
        from..to
    }

    fn other(sign: &[Range<u64>], free_from: u64) -> Other {
        Other {
            sign: sign.to_vec(),
            free_from,
            cannot_tell: false,
            begin: Instant::now(),
            passed: Duration::ZERO,
            folder: tempfile::tempdir().unwrap(),
            jump: None,
            slow_look: None,
            said: Vec::new(),
        }
    }

    impl Other {
        fn at(&self) -> u64 {
            u64::try_from(self.passed.as_millis()).unwrap()
        }

        /// Whether the start opened, and when it ended.
        fn meets_a_start(mut self) -> (bool, u64) {
            self.meets_one()
        }

        fn meets_one(&mut self) -> (bool, u64) {
            let opened = match wait(self) {
                Ok(_lock) => true,
                Err(Refusal::AlreadyOpen) => false,
                Err(other) => panic!("another refusal: {other:?}"),
            };
            (opened, self.at())
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn an_unwritable_request_preserves_the_original_wait() {
        let root = tempfile::tempdir().unwrap();
        let launch = root.path().join("launch");
        for (available, end) in [(seconds(60), seconds(60)), (NEVER, seconds(70))] {
            let mut world = other(&[there(0, NEVER)], available);
            meep_durable::probe::fail_creations_in(&launch);
            let result = wait_and_show(&mut world, &launch, |_| panic!("no answer"));
            assert_eq!(std::fs::read_dir(&launch).unwrap().count(), 0);
            assert_eq!(world.at(), end);
            assert_eq!(world.said, [3000]);
            if available == NEVER {
                assert!(matches!(
                    result,
                    Err(crate::start_failure::StartFailure::Refused(
                        Refusal::AlreadyOpen
                    ))
                ));
            } else {
                assert!(matches!(result, Ok(Some(_))));
            }
        }
    }

    impl World for Other {
        fn try_lock(&mut self) -> Result<FolderOutcome, Refusal> {
            Ok(if self.cannot_tell {
                FolderOutcome::CannotTell(Cause::None)
            } else if self.at() >= self.free_from {
                startup::try_lock(self.folder.path())?
            } else {
                FolderOutcome::Held
            })
        }

        fn has_sign(&mut self) -> bool {
            let begins = self.at();
            if let Some((_, to)) = self.slow_look.take_if(|(from, _)| *from <= begins) {
                self.passed = Duration::from_millis(to);
            }
            let at = self.at();
            self.sign.iter().any(|there| there.contains(&at))
        }

        fn say_waiting(&mut self) {
            self.said.push(self.at());
        }

        fn now(&self) -> Instant {
            self.begin + self.passed
        }

        fn pause(&mut self, length: Duration) {
            assert!(length <= PAUSE, "the tries come at short intervals");
            self.passed += length;
            let at = self.at();
            if let Some((_, to)) = self.jump.take_if(|(from, _)| *from <= at) {
                self.passed = Duration::from_millis(to);
            }
            assert!(self.at() < seconds(100), "the wait ends");
        }
    }

    #[test]
    fn a_free_store_opens_at_once() {
        assert_eq!(other(&[], 0).meets_a_start(), (true, 0));
    }

    /// The token ends at 60 and closing takes until 63; the file is there until then.
    #[test]
    fn second_start_opens_when_the_first_closes_late() {
        let first = other(&[there(0, seconds(63))], seconds(63));
        assert_eq!(first.meets_a_start(), (true, seconds(63)));
    }

    /// The file is left and the lock is free.
    #[test]
    fn second_start_opens_when_the_first_has_died() {
        let first = other(&[there(0, seconds(70))], 0);
        assert_eq!(first.meets_a_start(), (true, 0));
    }

    /// The file is gone at 63, and the process ends before it releases the lock itself.
    #[test]
    fn second_start_opens_when_the_first_dies_after_removing_its_file() {
        let first = other(&[there(0, seconds(63))], seconds(64));
        assert_eq!(first.meets_a_start(), (true, seconds(64)));
    }

    /// Accepted: the file is gone at 63 and the lock is held for more than 2 seconds after that.
    #[test]
    fn second_start_refuses_when_the_release_is_held_up() {
        let first = other(&[there(0, seconds(63))], seconds(66));
        assert_eq!(first.meets_a_start(), (false, seconds(65)));
        assert_eq!(other(&[], 0).meets_a_start(), (true, 0), "the next start");
    }

    /// The file goes with the sign-in at 20 and the lock stays.
    #[test]
    fn uncleared_request_times_out_when_the_sign_disappears() {
        let first = other(&[there(0, seconds(20))], NEVER);
        assert_eq!(first.meets_a_start(), (false, seconds(22)));
    }

    #[test]
    fn second_start_refuses_when_no_launch_file_is_written_yet() {
        assert_eq!(
            other(&[], NEVER).meets_a_start(),
            (false, seconds(2)),
            "none comes"
        );
        // One that appears within the 2 seconds ends them.
        let first = other(&[there(1_900, seconds(61))], seconds(61));
        assert_eq!(first.meets_a_start(), (true, seconds(61)));
    }

    /// Accepted: a file that could not be removed counts until it is 70 seconds old, here for another 30.
    /// An older one does not count, which is the case without a file above.
    #[test]
    fn second_start_refuses_when_the_file_could_not_be_removed_after_an_exchange() {
        let first = other(&[there(0, seconds(30))], NEVER);
        assert_eq!(first.meets_a_start(), (false, seconds(32)));
    }

    #[test]
    fn second_start_refuses_when_the_limit_is_reached() {
        let first = other(&[there(0, NEVER)], NEVER);
        assert_eq!(first.meets_a_start(), (false, seconds(70)), "a sign stays");
        // A new file appears during the wait, and the last one stops counting shortly before the end.
        let first = other(
            &[there(0, seconds(30)), there(seconds(31), seconds(69))],
            NEVER,
        );
        assert_eq!(first.meets_a_start(), (false, seconds(70)));
        // The very last try still opens.
        let first = other(&[there(0, NEVER)], seconds(70));
        assert_eq!(first.meets_a_start(), (true, seconds(70)));
    }

    /// Exactly at a limit there is one last try, and a file that shows up only then is too late.
    #[test]
    fn exactly_at_a_limit_there_is_one_last_try() {
        assert_eq!(other(&[], 2_000).meets_a_start(), (true, 2_000));
        assert_eq!(other(&[], 2_001).meets_a_start(), (false, 2_000));
        let too_late = other(&[there(2_000, NEVER)], 3_000);
        assert_eq!(too_late.meets_a_start(), (false, 2_000));
        let in_time = other(&[there(1_900, NEVER)], 3_000);
        assert_eq!(in_time.meets_a_start(), (true, 3_000));
        let long = other(&[there(0, NEVER)], seconds(70));
        assert_eq!(long.meets_a_start(), (true, seconds(70)));
    }

    /// A pause that takes far longer than asked, as on a computer that slept. After a limit there is no
    /// try, though the lock is free by then; within the limits the start goes on as if nothing were.
    #[test]
    fn after_a_clock_jump_past_a_limit_there_is_no_try() {
        let jumps = |sign: &[Range<u64>], free_from, from, to| {
            let jump = Some((from, to));
            Other {
                jump,
                ..other(sign, free_from)
            }
            .meets_a_start()
        };
        let sign = [there(0, NEVER)];
        assert_eq!(jumps(&sign, 71_000, 69_000, 72_000), (false, 72_000));
        assert_eq!(jumps(&sign, 71_000, 69_000, 70_001), (false, 70_001));
        assert_eq!(jumps(&sign, 69_500, 69_000, 70_000), (true, 70_000));
        assert_eq!(jumps(&sign, 40_000, 10_000, 60_000), (true, 60_000));
        assert_eq!(jumps(&[], 1_500, 1_000, 2_001), (false, 2_001));
        // A file that shows up during the jump does not end the 2 seconds after the fact.
        let late_sign = [there(2_000, NEVER)];
        assert_eq!(jumps(&late_sign, 5_000, 1_000, 2_500), (false, 2_500));
    }

    /// How a start ends, and when it said that it waits, when one look for a sign takes `from` to `to`.
    fn with_a_slow_look(
        sign: Range<u64>,
        free_from: u64,
        (from, to): (u64, u64),
    ) -> ((bool, u64), Vec<u64>) {
        let mut first = Other {
            slow_look: Some((from, to)),
            ..other(&[sign], free_from)
        };
        (first.meets_one(), first.said)
    }

    #[test]
    fn a_slow_last_look_still_settles_the_request() {
        let mut world = other(&[], NEVER);
        world.slow_look = Some((1900, 2200));
        assert!(matches!(wait_with(&mut world, || false), Ok(None)));
        assert_eq!(world.at(), 2200);
        assert!(world.said.is_empty());
    }

    /// The look begins at 1.9 seconds and ends at 2.2, and the file it sees came after the 2 seconds. In
    /// time, the same look counts.
    #[test]
    fn a_sign_seen_by_a_look_that_ends_after_the_2_seconds_is_too_late() {
        let late = with_a_slow_look(there(2_100, NEVER), 5_000, (1_900, 2_200));
        assert_eq!(late, ((false, 2_200), vec![]));
        let in_time = with_a_slow_look(there(1_950, NEVER), 2_900, (1_900, 1_999));
        assert_eq!(in_time, ((true, 2_999), vec![]));
    }

    /// The look begins when the wait would be said, and ends after the 70 seconds.
    #[test]
    fn nothing_is_said_after_a_look_that_ends_after_the_70_seconds() {
        let late = with_a_slow_look(there(0, NEVER), NEVER, (3_000, 70_200));
        assert_eq!(late, ((false, 70_200), vec![]));
        let in_time = with_a_slow_look(there(0, NEVER), NEVER, (3_000, 69_000));
        assert_eq!(in_time, ((false, 70_000), vec![69_000]));
    }

    /// Its sign is too late, as for a file that shows up at the limit, and the one last try is still made.
    #[test]
    fn a_look_that_ends_exactly_at_a_limit_leaves_only_the_last_try() {
        let at_2_seconds = |free_from| {
            let look = (1_900, 2_000);
            with_a_slow_look(there(1_950, NEVER), free_from, look)
        };
        assert_eq!(at_2_seconds(2_001), ((false, 2_000), vec![]));
        assert_eq!(at_2_seconds(2_000), ((true, 2_000), vec![]));
        let at_70_seconds = |free_from| {
            let look = (3_000, 70_000);
            with_a_slow_look(there(0, NEVER), free_from, look)
        };
        assert_eq!(at_70_seconds(70_001), ((false, 70_000), vec![]));
        assert_eq!(at_70_seconds(70_000), ((true, 70_000), vec![]));
    }

    /// Once, and only in a wait that goes on: not in the 2 seconds of a Meep in use.
    #[test]
    fn a_long_wait_is_said_once_after_3_seconds() {
        let mut long = other(&[there(0, seconds(60))], seconds(60));
        assert_eq!(long.meets_one(), (true, seconds(60)));
        assert_eq!(long.said, [seconds(3)]);
        let mut short = other(&[there(0, seconds(60))], 2_900);
        assert_eq!(short.meets_one(), (true, 2_900));
        // The file goes just before the 3 seconds: the lock is about to come free, so nothing is said.
        let mut closing = other(&[there(0, 2_950)], 3_100);
        assert_eq!(closing.meets_one(), (true, 3_100));
        assert!(closing.said.is_empty());
        let mut in_use = other(&[], NEVER);
        assert_eq!(in_use.meets_one(), (false, seconds(2)));
        assert!(short.said.is_empty() && in_use.said.is_empty());
    }

    /// A Meep that has closed looks at the lock for a moment (`start_failure::tell`).
    #[test]
    fn third_start_opens_when_it_meets_the_short_try() {
        assert_eq!(other(&[], 1).meets_a_start(), (true, 100));
    }

    /// FOUND-04 item 3: no wait when Meep cannot tell, whatever file is there.
    #[test]
    fn a_start_that_cannot_tell_refuses_at_once() {
        let first = Other {
            cannot_tell: true,
            ..other(&[there(0, NEVER)], NEVER)
        };
        assert_eq!(first.meets_a_start(), (false, 0));
    }

    /// A refusal of the try itself is not "already open", and it ends the wait.
    #[test]
    fn another_refusal_ends_the_wait() {
        struct Broken;
        impl World for Broken {
            fn try_lock(&mut self) -> Result<FolderOutcome, Refusal> {
                Err(Refusal::Failed(Error::TestBuildRefused))
            }
            fn has_sign(&mut self) -> bool {
                true
            }
            fn say_waiting(&mut self) {
                panic!("it waits");
            }
            fn now(&self) -> Instant {
                Instant::now()
            }
            fn pause(&mut self, _length: Duration) {
                panic!("it waits");
            }
        }
        let refusal = wait(&mut Broken).err();
        assert_eq!(refusal, Some(Refusal::Failed(Error::TestBuildRefused)));
    }

    /// On this computer, with a folder that is not there and with a file in its place: as with no file.
    #[test]
    fn second_start_refuses_when_the_folder_cannot_be_listed() {
        let root = tempfile::tempdir().unwrap();
        let (store, nowhere) = (root.path().join("store"), root.path().join("nowhere"));
        let first = wait_for_store(&store, &nowhere, || {}).unwrap();
        for launch_folder in [nowhere, store.join("store.lock")] {
            let began = Instant::now();
            let refusal = wait_for_store(&store, &launch_folder, || {}).err();
            assert_eq!(refusal, Some(Refusal::AlreadyOpen));
            let took = began.elapsed();
            assert!((LIMIT_WITHOUT_SIGN..LIMIT / 2).contains(&took), "{took:?}");
        }
        drop(first);
    }

    /// Not supported: it reads as a file that could not be removed, until it is too old, as here. The
    /// start leaves it alone, and it does not keep a free store closed.
    #[test]
    fn second_start_refuses_when_the_launch_file_is_of_another_store() {
        let root = tempfile::tempdir().unwrap();
        let (store, launch_folder) = (root.path().join("store"), root.path().join("launch"));
        std::fs::create_dir(&launch_folder).unwrap();
        let others = launch_folder.join(format!("meep-launch-{}.html", "0".repeat(64)));
        std::fs::write(&others, b"another store's").unwrap();
        let first = wait_for_store(&store, &launch_folder, || {}).unwrap();
        let file = std::fs::File::options().write(true).open(&others).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(71))
            .unwrap();
        drop(file);
        let refusal = wait_for_store(&store, &launch_folder, || {}).err();
        assert_eq!(refusal, Some(Refusal::AlreadyOpen));
        assert_eq!(std::fs::read(&others).unwrap(), b"another store's");
        drop(first);
        assert!(wait_for_store(&store, &launch_folder, || {}).is_ok());
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
#[allow(clippy::unwrap_used)]
mod activation {
    use super::*;
    use meep_storage::lock::{self, LockOutcome};
    use std::{fs, path::PathBuf};
    fn request(folder: &Path) -> PathBuf {
        let end = Instant::now() + Duration::from_secs(4);
        loop {
            if let Some(p) = fs::read_dir(folder)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|s| s == "request"))
            {
                return p;
            }
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    fn held_lock_opens_exact_answer_once_or_silently_accepts_clear() {
        let root = tempfile::tempdir().unwrap();
        let store = root.path();
        let folder = store.join("launch");
        let _guards = crate::launch_folders::guard(&folder).unwrap();
        let LockOutcome::Acquired(_lock) = lock::acquire(store) else {
            panic!()
        };
        for (clear, fails) in [(true, false), (false, false), (false, true)] {
            thread::scope(|scope| {
                let reply = scope.spawn(|| {
                    let path = request(&folder);
                    assert_eq!(fs::metadata(&path).unwrap().len(), 0);
                    let name = path
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .replace("meep-show-", "meep-launch-")
                        .replace(".request", ".html");
                    let file = folder.join(name);
                    if !clear {
                        fs::write(&file, b"complete").unwrap();
                    }
                    fs::remove_file(path).unwrap();
                    file
                });
                let mut seen = None;
                let result = start_or_show(
                    store,
                    &folder,
                    || panic!(),
                    |path| {
                        assert!(seen.replace(path.to_owned()).is_none());
                        if fails {
                            Err(crate::opener::OpenerError::Failed)
                        } else {
                            Ok(())
                        }
                    },
                );
                if fails {
                    assert!(matches!(
                        result,
                        Err(crate::start_failure::StartFailure::NoBrowser)
                    ));
                } else {
                    assert!(matches!(result, Ok(None)));
                }
                let file = reply.join().unwrap();
                assert!(seen == (!clear).then_some(file));
            });
        }
    }

    #[test]
    fn a_lock_released_mid_wait_wins_and_the_request_goes() {
        let root = tempfile::tempdir().unwrap();
        let store = root.path();
        let folder = store.join("launch");
        let _guards = crate::launch_folders::guard(&folder).unwrap();
        let LockOutcome::Acquired(held) = lock::acquire(store) else {
            panic!()
        };
        thread::scope(|scope| {
            let folder_ref = &folder;
            let first = scope.spawn(move || {
                let path = request(folder_ref);
                drop(held);
                path
            });
            let lock = start_or_show(store, &folder, || panic!(), |_| panic!()).unwrap();
            assert!(lock.is_some());
            assert!(!first.join().unwrap().exists());
        });
    }
}
