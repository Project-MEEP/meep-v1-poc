//! The one owner of the store in a running Meep (spec 002 T161; FR-002, FR-024, SEC-08): each step is done once
//! however many ask for it, and the folder stays locked until the holder is closed.
#![cfg(feature = "in-memory-key-store")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use meep_core::errors::{Cause, Error, RestoreKeyFor};
use meep_core::ids::StoreId;
use meep_core::messages::MessageId;
use meep_storage::holder::{DiscardError, Stage, StoreHolder};
use meep_storage::keychain::{InMemoryKeyStore, KeyStore, KeychainKey};
use meep_storage::recovery::RecoveryKey;
use meep_storage::slots::SLOTS_FILE;
use meep_storage::startup::{
    self, CREATING_FILE, ConfirmationError, FolderOutcome, Recovery, Refusal,
};
use std::io::ErrorKind;
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;
use support::startup_kit::{assert_released, is_closed, is_held};

/// What the next read of the keychain does. Every later one answers as usual.
#[derive(Default)]
enum NextRead {
    #[default]
    Answers,
    Fails,
    Panics,
    /// Says that it has begun, then waits for the word to go on.
    Waits(Sender<()>, Receiver<()>),
}

/// A keychain that several threads can share.
#[derive(Default)]
struct SharedKeys {
    inner: Mutex<InMemoryKeyStore>,
    next_read: Mutex<NextRead>,
}

impl SharedKeys {
    fn next_read(&self, next: NextRead) {
        *self.next_read.lock().unwrap() = next;
    }

    fn forget_all(&self) {
        *self.inner.lock().unwrap() = InMemoryKeyStore::new();
    }
}

impl KeyStore for SharedKeys {
    fn get(&self, id: &StoreId) -> Result<Option<KeychainKey>, Error> {
        let next = mem::take(&mut *self.next_read.lock().unwrap());
        match next {
            NextRead::Answers => {}
            NextRead::Fails => return Err(Error::StoreOpenFailed { cause: Cause::None }),
            NextRead::Panics => panic!("a made-up fault in the middle of a step"),
            NextRead::Waits(begun, go_on) => {
                begun.send(()).unwrap();
                go_on.recv().unwrap();
            }
        }
        self.inner.lock().unwrap().get(id)
    }

    fn set(&self, id: &StoreId, key: &KeychainKey) -> Result<(), Error> {
        self.inner.lock().unwrap().set(id, key)
    }

    fn delete(&self, id: &StoreId) -> Result<(), Error> {
        self.inner.lock().unwrap().delete(id)
    }
}

/// A store folder and the keychain beside it.
struct Place {
    dir: tempfile::TempDir,
    keys: Arc<SharedKeys>,
}

impl Place {
    fn new() -> Place {
        Place {
            dir: tempfile::tempdir().unwrap(),
            keys: Arc::default(),
        }
    }

    fn dir(&self) -> &Path {
        self.dir.path()
    }

    fn holder(&self) -> Arc<StoreHolder> {
        let FolderOutcome::Locked(folder) = startup::try_lock(self.dir()).unwrap() else {
            panic!("the lock is free");
        };
        let keys: Arc<SharedKeys> = Arc::clone(&self.keys);
        Arc::new(StoreHolder::start(folder, keys, Arc::new(support::clock())))
    }

    /// A finished setup, closed and released.
    fn with_store() -> Place {
        let place = Place::new();
        let holder = place.holder();
        holder.confirm(&shown(&holder)).unwrap();
        close(&place, &holder);
        place
    }
}

/// The new key as the first page shows it.
fn shown(holder: &StoreHolder) -> String {
    let printed = holder.show_key(|key| key.printed().to_string());
    printed.expect("the first display")
}

fn close(place: &Place, holder: &StoreHolder) {
    let lock = holder.close().expect("the lock");
    assert!(is_closed(place.dir()));
    assert!(is_held(place.dir()), "until the lock is dropped");
    drop(lock);
    assert_released(place.dir());
}

fn is_not_pending(confirmed: &Result<(), ConfirmationError>) -> bool {
    matches!(confirmed, Err(ConfirmationError::NotPending))
}

/// FR-002, FR-024 (breaks: a mismatch loses the setup; the state after the match is not put back; the store
/// closes after its lock; the lock is given away twice).
#[test]
fn a_setup_becomes_the_open_store_and_closes_once() {
    let place = Place::new();
    let holder = place.holder();
    assert_eq!(holder.stage(), Stage::Setup { key_shown: false });
    assert!(is_not_pending(&holder.confirm("")), "no key was shown yet");
    let key = shown(&holder);
    let mismatch = holder.confirm(&"0".repeat(key.len()));
    assert!(matches!(mismatch, Err(ConfirmationError::Mismatch(_))));
    assert_eq!(holder.stage(), Stage::Setup { key_shown: true });

    holder.confirm(&key).unwrap();
    assert_eq!(holder.stage(), Stage::Open);
    assert!(is_held(place.dir()));
    assert_eq!(holder.with_lock(|_| ()), Some(()));

    close(&place, &holder);
    assert_eq!(holder.stage(), Stage::Closed);
    assert!(holder.close().is_none());
    assert_eq!(holder.with_lock(|_| ()), None);
}

/// What `ask` gives each of several threads that ask at the same time.
fn all_at_once<T: Send + 'static>(
    holder: &Arc<StoreHolder>,
    ask: impl Fn(&StoreHolder) -> T + Clone + Send + 'static,
) -> Vec<T> {
    const THREADS: usize = 8;
    let together = Arc::new(Barrier::new(THREADS));
    let asking: Vec<_> = (0..THREADS)
        .map(|_| {
            let (holder, together, ask) = (Arc::clone(holder), Arc::clone(&together), ask.clone());
            thread::spawn(move || {
                together.wait();
                ask(&holder)
            })
        })
        .collect();
    asking.into_iter().map(|one| one.join().unwrap()).collect()
}

/// FR-002 (break: a second tab, a reload or a second click is served as the first was).
#[test]
fn of_several_requests_at_once_one_gets_the_key_and_one_finishes() {
    let place = Place::new();
    let holder = place.holder();
    let keys = all_at_once(&holder, |holder| {
        holder.show_key(|key| key.printed().to_string())
    });
    let keys: Vec<String> = keys.into_iter().flatten().collect();
    assert_eq!(keys.len(), 1, "the key is shown once");

    let typed = keys[0].clone();
    let confirmed = all_at_once(&holder, move |holder| holder.confirm(&typed));
    let refused = confirmed.iter().filter(|one| is_not_pending(one)).count();
    assert_eq!(refused, confirmed.len() - 1);
    assert_eq!(confirmed.iter().filter(|one| one.is_ok()).count(), 1);
    assert_eq!(holder.stage(), Stage::Open);
    close(&place, &holder);
}

/// FR-002, FR-024, FIRST-01 (breaks: the lock goes with the setup that failed; a stale tab discards the setup
/// that the owner has confirmed): the next try goes on in the same folder.
#[test]
fn after_a_commit_that_failed_the_folder_stays_locked_and_a_retry_opens_it() {
    let place = Place::new();
    let holder = place.holder();
    let key = shown(&holder);
    meep_durable::probe::fail_next_sync(place.dir());
    let Err(ConfirmationError::Failed(error)) = holder.confirm(&key) else {
        panic!("the flush fails");
    };
    assert_eq!(holder.stage(), Stage::Refused(Refusal::Failed(error)));
    assert!(is_closed(place.dir()));
    assert!(is_held(place.dir()));
    assert_eq!(holder.discard(), Err(DiscardError::NotRefused));
    assert_eq!(holder.retry(Recovery::NotGiven), Stage::Open);
    close(&place, &holder);
}

/// The setup of `holder`, whose key has matched while its marker stays. The probe fails the flush after the removal;
/// written back, the marker stands as if the removal itself had failed.
fn matched_with_its_marker(place: &Place, holder: &StoreHolder) {
    let key = shown(holder);
    meep_durable::probe::fail_next_sync(place.dir());
    let confirmed = holder.confirm(&key);
    assert!(matches!(confirmed, Err(ConfirmationError::Failed(_))));
    std::fs::write(place.dir().join(CREATING_FILE), "").unwrap();
}

fn unproven() -> Stage {
    Stage::Refused(Refusal::Failed(Error::StoreFirstRunUnproven))
}

/// FIRST-01, FR-002 (break: a stale tab discards the confirmed setup, still empty, once the keychain answers again):
/// the commit of the match fails and the marker stays, and a retry that cannot ask the keychain calls it unproven.
#[test]
fn a_setup_whose_key_has_matched_is_never_discarded() {
    let place = Place::new();
    let holder = place.holder();
    matched_with_its_marker(&place, &holder);
    place.keys.next_read(NextRead::Fails);
    let refused = holder.retry(Recovery::NotGiven);
    assert_eq!(refused, unproven(), "the keychain gives no answer");
    assert_eq!(holder.discard(), Err(DiscardError::Confirmed));
    assert_eq!(holder.retry(Recovery::NotGiven), Stage::Open);
    close(&place, &holder);
}

/// The same after Meep has ended and started again (break: only the holder that saw the match knows of it).
#[test]
fn a_setup_whose_key_has_matched_is_not_discarded_after_a_restart() {
    let place = Place::new();
    let holder = place.holder();
    matched_with_its_marker(&place, &holder);
    close(&place, &holder);

    place.keys.next_read(NextRead::Fails);
    let holder = place.holder();
    assert_eq!(holder.stage(), unproven(), "the keychain gives no answer");
    let refused = DiscardError::Failed(Error::StoreFirstRunUnproven);
    assert_eq!(holder.discard(), Err(refused));
    assert_eq!(holder.retry(Recovery::NotGiven), Stage::Open);
    close(&place, &holder);
}

/// FIRST-01 (break: the match of one setup keeps another from being discarded, so the owner has no way on): a setup
/// made again is another one, and if it dies too, nobody has confirmed it.
#[test]
fn the_match_of_one_setup_does_not_keep_another() {
    let place = Place::new();
    let holder = place.holder();
    matched_with_its_marker(&place, &holder);

    let other = Place::new();
    let second = other.holder();
    close(&other, &second);
    for name in ["store.db", SLOTS_FILE] {
        std::fs::copy(other.dir().join(name), place.dir().join(name)).unwrap();
    }
    let refused = holder.retry(Recovery::NotGiven);
    assert_eq!(refused, unproven(), "its key is not on this computer");
    assert_eq!(holder.discard(), Ok(()));
    let again = holder.retry(Recovery::NotGiven);
    assert_eq!(again, Stage::Setup { key_shown: false });
    close(&place, &holder);
}

/// FR-004, FIRST-01 (breaks: a refused retry releases the folder; a store that was only refused for now can be
/// discarded; a retry of a second tab starts an open store again).
#[test]
fn a_retry_goes_on_only_from_a_refused_start() {
    let place = Place::with_store();
    place.keys.next_read(NextRead::Fails);
    let holder = place.holder();
    let refused = Stage::Refused(Refusal::KeychainUnreachable);
    assert_eq!(holder.stage(), refused);
    place.keys.next_read(NextRead::Fails);
    assert_eq!(holder.retry(Recovery::NotGiven), refused);
    assert!(is_held(place.dir()));
    assert_eq!(holder.discard(), Err(DiscardError::NotRefused));
    assert_eq!(holder.retry(Recovery::NotGiven), Stage::Open);
    place.keys.next_read(NextRead::Panics);
    assert_eq!(
        holder.retry(Recovery::NotGiven),
        Stage::Open,
        "nothing is read"
    );
    close(&place, &holder);
}

/// A start that asks for the recovery key, because this computer has lost its own, and that recovery key.
fn asked_for_the_recovery_key() -> (Place, Arc<StoreHolder>, RecoveryKey) {
    let place = Place::new();
    let holder = place.holder();
    let key = shown(&holder);
    holder.confirm(&key).unwrap();
    assert!(holder.recovery_key_ids().is_empty(), "no key is asked for");
    close(&place, &holder);
    place.keys.forget_all();
    let holder = place.holder();
    assert_eq!(holder.stage(), Stage::Refused(Refusal::NeedsRecoveryKey));
    (place, holder, RecoveryKey::parse(&key).unwrap())
}

/// FR-004, FR-056, T162 (breaks: a wrong key or "lost" ends the way back in, or the ID of the key is listed only the
/// first time; the key that turns up needs a restart of Meep).
#[test]
fn a_recovery_key_that_turns_up_still_opens_the_store() {
    let (place, holder, key) = asked_for_the_recovery_key();
    let id = key.key_id().to_string();
    let lists_the_id = || {
        let listed = holder.recovery_key_ids();
        listed.len() == 1
            && listed[0].id == MessageId::RecoveryKeyId
            && listed[0].args == [("key_id", id.clone())]
    };
    assert!(lists_the_id());
    let wrong = RecoveryKey::from_bytes([0x18; 32]);
    for (answer, refusal) in [
        (Recovery::Key(&wrong), Refusal::WrongKey),
        (Recovery::Lost, Refusal::LostBothKeys),
        (Recovery::Key(&wrong), Refusal::WrongKey),
    ] {
        assert_eq!(holder.retry(answer), Stage::Refused(refusal));
        assert!(lists_the_id());
        assert!(is_held(place.dir()));
    }
    assert_eq!(holder.retry(Recovery::Key(&key)), Stage::Open);
    assert!(holder.recovery_key_ids().is_empty());
    let told: Vec<_> = holder.notices().iter().map(|one| one.id).collect();
    assert_eq!(told, [MessageId::StoreRecoveredNewKey]);
    close(&place, &holder);
    let next = place.holder();
    assert_eq!(next.stage(), Stage::Open, "with the fresh key");
    close(&place, &next);
}

/// T162, FR-004 (break: a store whose files have gone while its key was asked for, as with a folder moved away, is
/// replaced by a new, empty one).
#[test]
fn an_answer_about_the_recovery_key_never_makes_a_new_store() {
    let (place, holder, key) = asked_for_the_recovery_key();
    for name in ["store.db", SLOTS_FILE] {
        std::fs::remove_file(place.dir().join(name)).unwrap();
    }
    assert!(holder.recovery_key_ids().is_empty(), "nothing to read");
    let gone = Stage::Refused(Refusal::Failed(Error::StoreMissing));
    for answer in [Recovery::Key(&key), Recovery::Lost] {
        assert_eq!(holder.retry(answer), gone);
        for name in ["store.db", SLOTS_FILE, CREATING_FILE] {
            assert!(!place.dir().join(name).exists(), "{name}");
        }
    }
    close(&place, &holder);
}

/// T162 (breaks: a page asks for the key where it cannot help, or does not ask where the message says to type it).
#[test]
fn the_recovery_key_is_asked_for_only_where_it_can_help() {
    let for_a_restore = |which| Refusal::Failed(Error::RestoreCannotTell { which });
    for refusal in [
        Refusal::NeedsRecoveryKey,
        Refusal::KeychainUnreachable,
        Refusal::LostBothKeys,
        Refusal::WrongKey,
        for_a_restore(Some(RestoreKeyFor::Old)),
        for_a_restore(Some(RestoreKeyFor::New)),
        for_a_restore(None),
    ] {
        assert!(refusal.asks_for_recovery_key(), "{refusal:?}");
    }
    for refusal in [
        Refusal::AlreadyOpen,
        Refusal::Failed(Error::StoreTooNew),
        Refusal::Failed(Error::StoreMissing),
        Refusal::Failed(Error::StoreFirstRunUnproven),
    ] {
        assert!(!refusal.asks_for_recovery_key(), "{refusal:?}");
    }
}

/// T162 (breaks: a passing read error ends the question for the key; a damaged store, or one that has gone, keeps it).
#[test]
fn only_a_read_error_may_pass() {
    let failed = |cause| Refusal::Failed(Error::StoreOpenFailed { cause });
    for cause in [
        Cause::Io(ErrorKind::PermissionDenied),
        // SQLITE_BUSY, SQLITE_IOERR_READ and SQLITE_CANTOPEN.
        Cause::Sqlite(5),
        Cause::Sqlite(266),
        Cause::Sqlite(14),
    ] {
        assert!(failed(cause).may_pass(), "{cause:?}");
    }
    // SQLITE_CORRUPT and SQLITE_NOTADB.
    for cause in [
        Cause::None,
        Cause::Io(ErrorKind::NotFound),
        Cause::Sqlite(11),
        Cause::Sqlite(26),
    ] {
        assert!(!failed(cause).may_pass(), "{cause:?}");
    }
    assert!(!Refusal::Failed(Error::StoreMissing).may_pass());
    assert!(!Refusal::WrongKey.may_pass());
}

/// FR-024, ERR-01 (breaks: the start that panics takes the only lock with it; a later request goes on with what
/// it left).
#[test]
fn after_a_panic_in_a_step_the_folder_stays_locked_and_nothing_goes_on() {
    let place = Place::with_store();
    place.keys.next_read(NextRead::Fails);
    let holder = place.holder();
    place.keys.next_read(NextRead::Panics);
    let retried = catch_unwind(AssertUnwindSafe(|| holder.retry(Recovery::NotGiven)));
    assert!(retried.is_err());

    let broken = Error::StoreFailed { cause: Cause::None };
    let broken = Stage::Refused(Refusal::Failed(broken));
    assert!(is_held(place.dir()));
    assert_eq!(holder.stage(), broken);
    assert_eq!(holder.retry(Recovery::NotGiven), broken);
    assert_eq!(holder.discard(), Err(DiscardError::NotRefused));
    assert!(is_not_pending(&holder.confirm("")));
    assert!(holder.close().is_none(), "it is not called closed");
    assert!(is_held(place.dir()));
    drop(holder);
    assert_released(place.dir());
}

/// The same while the key is shown: the page's own fault neither releases the setup nor shows the key again.
#[test]
fn a_panic_while_the_key_is_shown_releases_nothing() {
    let place = Place::new();
    let holder = place.holder();
    let show = || holder.show_key::<()>(|_| panic!("a made-up fault in a page"));
    assert!(catch_unwind(AssertUnwindSafe(show)).is_err());
    assert!(is_held(place.dir()));
    assert!(holder.show_key(|_| ()).is_none());
    drop(holder);
    assert_released(place.dir());
}

/// FIRST-01 (breaks: the discard releases the folder; it touches a setup that no start refused).
#[test]
fn a_refused_setup_is_discarded_under_the_same_lock() {
    let place = Place::new();
    let holder = place.holder();
    assert_eq!(holder.discard(), Err(DiscardError::NotRefused));
    assert!(place.dir().join(CREATING_FILE).exists());
    close(&place, &holder);
    place.keys.forget_all();

    let holder = place.holder();
    let unproven = Refusal::Failed(Error::StoreFirstRunUnproven);
    assert_eq!(holder.stage(), Stage::Refused(unproven));
    assert_eq!(holder.discard(), Ok(()));
    assert!(is_held(place.dir()));
    assert_eq!(
        holder.discard(),
        Err(DiscardError::Failed(Error::NotFound)),
        "a second click deletes nothing"
    );
    let again = holder.retry(Recovery::NotGiven);
    assert_eq!(again, Stage::Setup { key_shown: false });
    close(&place, &holder);
}

/// #175 (break: what the start has to tell is lost on the way to the page).
#[test]
fn a_setup_that_replaces_an_unfinished_one_says_so() {
    let place = Place::new();
    let first = place.holder();
    assert!(first.notices().is_empty());
    close(&place, &first);
    let notices: Vec<_> = place.holder().notices().iter().map(|one| one.id).collect();
    assert_eq!(notices, [MessageId::FirstRunRestarted]);
}

/// SEC-08 (break: a request that comes after the end was asked for still begins a step).
#[test]
fn once_the_end_is_asked_for_nothing_begins() {
    let place = Place::new();
    let holder = place.holder();
    let key = shown(&holder);
    assert!(!holder.close_asked());
    holder.ask_to_close();
    assert!(holder.close_asked());
    assert_eq!(holder.stage(), Stage::Closed);
    assert!(is_not_pending(&holder.confirm(&key)));
    assert_eq!(holder.retry(Recovery::NotGiven), Stage::Closed);
    assert_eq!(holder.discard(), Err(DiscardError::NotRefused));
    assert!(is_held(place.dir()), "the launch has its last steps to do");
    close(&place, &holder);
    assert!(place.dir().join(CREATING_FILE).exists(), "still unfinished");
}

/// SEC-08 (breaks: closing does not wait for a step under way, or asking for the end does).
#[test]
fn closing_waits_for_the_step_that_is_under_way() {
    let place = Place::with_store();
    place.keys.next_read(NextRead::Fails);
    let holder = place.holder();
    let (begun, has_begun) = channel();
    let (go_on, may_go_on) = channel();
    place.keys.next_read(NextRead::Waits(begun, may_go_on));
    let retrying = thread::spawn({
        let holder = Arc::clone(&holder);
        move || holder.retry(Recovery::NotGiven)
    });
    has_begun.recv().unwrap();

    holder.ask_to_close();
    let closing = thread::spawn({
        let holder = Arc::clone(&holder);
        move || holder.close()
    });
    thread::sleep(Duration::from_millis(200));
    assert!(!closing.is_finished());
    go_on.send(()).unwrap();
    assert_eq!(retrying.join().unwrap(), Stage::Open, "the step ends first");
    let lock = closing.join().unwrap().expect("the lock");
    assert!(is_closed(place.dir()));
    assert!(is_held(place.dir()));
    drop(lock);
    assert_released(place.dir());
}
