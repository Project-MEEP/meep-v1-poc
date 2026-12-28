//! The one-time launch token and its exchange for the session (spec 002 T139, token part; FR-052,
//! FOUND-11, D203, SEC-08; SHELL work order F9, F13).
//!
//! The owner's browser opens the launch file, and that page sends the token in a POST form to the
//! launch address, `/<random>/`. The random part is the launch's own, never the session's: whoever
//! sees a request to the one learns nothing about the other. A valid token gives the session once,
//! within `TOKEN_LIFETIME`. The guard (`guard.rs`) checks the request and answers this address
//! itself; this module holds the token and decides who gets it.
//!
//! `Exchange`, which checks the token, keeps only a hash of it. The token itself is in the
//! `LaunchPass`, for as long as the caller holds that: slice 8 must use it up by writing the launch
//! file. No log, error text or crash text shows the token or the address.
//!
//! The exchange and the end of the token's time both ask for the same lock, and the first to change
//! the token's state wins. So a Meep that stops because nobody signed in cannot have given a session
//! away, and one that gave a session away is not stopped (SEC-08). `Exchange::retire` ends a waiting
//! exchange early, under that same lock. Stopping, the launch file and the start-up check are later
//! slices; nothing calls this yet.

use crate::random::RandomError;
use crate::session::{SecretText, Session};
use axum::http::{Uri, header};
use axum::response::{Html, IntoResponse, Response};
use sha2::{Digest, Sha256};
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

/// How long a launch token lives, from `Exchange::begin` (FR-052). At 60 seconds it is dead.
pub const TOKEN_LIFETIME: Duration = Duration::from_secs(60);

/// The name of the only field of the exchange's form.
pub const LAUNCH_TOKEN_FIELD: &str = "token";

/// Gives the present moment. The program has one, `Instant::now`: a monotonic clock, so setting the
/// computer's time neither lengthens nor shortens the 60 seconds. Tests bring their own.
type Clock = Box<dyn Fn() -> Instant + Send + Sync>;

/// The SHA-256 of a launch token's text. A plain hash is enough: the token is 256 random bits, so
/// there is nothing to guess from it.
struct TokenHash([u8; 32]);

impl TokenHash {
    fn of(token: &[u8]) -> Self {
        Self(Sha256::digest(token).into())
    }

    fn equals(&self, other: &Self) -> bool {
        self.0.as_slice().ct_eq(other.0.as_slice()).into()
    }
}

/// Where a launch token is in its life. It leaves `Waiting` once and never comes back. The hash is
/// dropped then; its bytes in memory are not overwritten.
enum Token {
    Waiting(TokenHash),
    /// It gave the session to a browser.
    Exchanged,
    /// Its time ran out first, or its exchange was retired.
    Dead,
}

/// How a token ended, and what that means for Meep (`Exchange::end_if_due`, `Exchange::retire`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenEnd {
    /// The token can still be exchanged for this long.
    NotYet { left: Duration },
    /// The token was exchanged: Meep goes on (SEC-08).
    Exchanged,
    /// There was no exchange, and none can come any more. When the time ran out, Meep stops (SEC-08);
    /// whoever retired the exchange knows why it did.
    NoExchange,
}

/// One launch's exchange: its address, and the token that is good for one session. It has no
/// `Clone`, so the token cannot be used once in each of two copies; the guard and whoever stops
/// Meep share it. Its `Debug` shows nothing of it (SEC-07).
pub struct Exchange {
    place: SecretText,
    dies_at: Instant,
    clock: Clock,
    token: Mutex<Token>,
}

impl Exchange {
    /// A new launch address and a new token, both from the operating system's random source. The 60
    /// seconds start here. A failing source is a start error (L2, I6).
    pub fn begin() -> Result<(Self, LaunchPass), RandomError> {
        Self::begin_with(Box::new(Instant::now))
    }

    fn begin_with(clock: Clock) -> Result<(Self, LaunchPass), RandomError> {
        let dies_at = clock() + TOKEN_LIFETIME;
        let place = SecretText::generate()?;
        let token = SecretText::generate()?;
        let hash = TokenHash::of(token.as_str().as_bytes());
        let pass = LaunchPass {
            path: place.as_path(),
            token,
        };
        let exchange = Self {
            place,
            dies_at,
            clock,
            token: Mutex::new(Token::Waiting(hash)),
        };
        Ok((exchange, pass))
    }

    /// Whether `target` is the launch address: its whole path is `/<random>/`, and it has no query.
    /// The random part is compared in constant time. A `#` and what follows it is not seen here: the
    /// `http` crate cuts it off when it reads the target. No browser sends one (RFC 9110 section 7.1).
    pub(crate) fn is_at(&self, target: &Uri) -> bool {
        let random = target
            .path()
            .strip_prefix('/')
            .and_then(|rest| rest.strip_suffix('/'));
        target.query().is_none() && random.is_some_and(|part| self.place.matches(part.as_bytes()))
    }

    /// Whether `form` is the exchange's form with the valid token. If so, the token is used up by
    /// this very call: of two calls at once, one gets `true`. Anything else uses nothing up.
    pub(crate) fn takes(&self, form: &[u8]) -> bool {
        let Some(given) = token_in(form) else {
            return false;
        };
        let given = TokenHash::of(given);
        let mut token = self.locked();
        self.expire(&mut token);
        let valid = matches!(&*token, Token::Waiting(kept) if kept.equals(&given));
        if valid {
            *token = Token::Exchanged;
        }
        valid
    }

    /// For whoever stops a Meep that nobody signed in to (SEC-08): how the token ended. Once this says
    /// `NoExchange`, no exchange succeeds any more; it says so from 60 seconds on, and after a `retire`
    /// at once. While the token waits it changes nothing and says how long to wait before asking again.
    pub fn end_if_due(&self) -> TokenEnd {
        let mut token = self.locked();
        let left = self.expire(&mut token);
        match *token {
            Token::Waiting(_) => TokenEnd::NotYet { left },
            Token::Exchanged => TokenEnd::Exchanged,
            Token::Dead => TokenEnd::NoExchange,
        }
    }

    /// Ends an exchange that still waits, at once and for good: from here on its token is refused, also
    /// in a request that the guard is already reading. What waits with the token ends in the same step.
    /// For a launch that is given up before its time, because its file could not be written or Meep is
    /// closing.
    ///
    /// It says how the token ended, never `NotYet`. `Exchanged` means that a browser was faster: that
    /// session stands, and this call changed nothing. A second call says the same as the first.
    pub fn retire(&self) -> TokenEnd {
        let mut token = self.locked();
        match *token {
            Token::Exchanged => TokenEnd::Exchanged,
            Token::Waiting(_) | Token::Dead => {
                *token = Token::Dead;
                TokenEnd::NoExchange
            }
        }
    }

    /// The time the token has left. With none left, a token that still waits dies here. The clock is
    /// read while the caller holds the lock, so nobody decides on a time from before another's change.
    fn expire(&self, token: &mut Token) -> Duration {
        let left = self.dies_at.saturating_duration_since((self.clock)());
        if left.is_zero() && matches!(token, Token::Waiting(_)) {
            *token = Token::Dead;
        }
        left
    }

    /// The token under its lock. A panic elsewhere cannot leave a half-made state behind (each
    /// change is one assignment), so a poisoned lock is used as it is.
    fn locked(&self) -> MutexGuard<'_, Token> {
        self.token.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for Exchange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Exchange(..)")
    }
}

/// The token in a form that is exactly `token=<token>`, taken as it stands: nothing is decoded, and
/// a form with anything more in it has no valid token.
fn token_in(form: &[u8]) -> Option<&[u8]> {
    form.strip_prefix(LAUNCH_TOKEN_FIELD.as_bytes())?
        .strip_prefix(b"=")
}

/// What the launch file carries to the browser. It holds the token itself, and nothing here ends it:
/// not the exchange, not the 60 seconds. So its only user, slice 8, must take it by value, write it
/// into the launch file and drop it there. No `Clone`, and its `Debug` shows nothing of it (SEC-07).
pub struct LaunchPass {
    path: String,
    token: SecretText,
}

impl LaunchPass {
    /// The path of the launch address, and the token.
    #[cfg_attr(
        not(feature = "testing"),
        expect(dead_code, reason = "slice 8's launch file is its first caller")
    )]
    pub(crate) fn path_and_token(&self) -> (&str, &str) {
        (&self.path, self.token.as_str())
    }
}

impl fmt::Debug for LaunchPass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LaunchPass(..)")
    }
}

/// The answer to a valid exchange: the session's cookie, and a page that moves on by itself to the
/// start page (FOUND-11). It is a page and never a redirect: a browser counts the request after a
/// redirect as cross-site and holds the `SameSite=Strict` cookie back (SEC-08, "Evidence"). The link
/// is for a browser that does not follow the refresh. There is no script, and nothing of the launch
/// address or the token. The session's random part is hex digits, so it needs no escaping.
///
/// The form token is not in it. The exchange issues only the cookie, and the form token is given only
/// inside the forms of pages that require that cookie (FR-052, FOUND-11).
pub(crate) fn page_that_moves_on(session: &Session) -> Response {
    let start = session.address_prefix();
    let page = format!(
        "<!doctype html>\n\
         <html lang=\"en\">\n\
         <meta charset=\"utf-8\">\n\
         <meta http-equiv=\"refresh\" content=\"0; url={start}\">\n\
         <title>Meep</title>\n\
         <p><a href=\"{start}\">Meep</a></p>\n\
         </html>\n"
    );
    ([(header::SET_COOKIE, session.set_cookie())], Html(page)).into_response()
}

/// What the launch file holds, and a launch with a clock the test sets, for this crate's own server
/// tests. Only under the test-only feature `testing`, which no release build can have (FOUND-07;
/// `lib.rs`).
#[cfg(feature = "testing")]
pub mod testing {
    use super::{Exchange, LaunchPass};
    use crate::random::RandomError;
    use std::time::Instant;

    /// A `LaunchPass`, readable. No `Debug`, so that a failing test prints nothing of it.
    #[derive(Clone)]
    pub struct Carried {
        /// `/<random>/`, the path of the launch address.
        pub path: String,
        pub token: String,
    }

    pub fn carried(pass: &LaunchPass) -> Carried {
        let (path, token) = pass.path_and_token();
        Carried {
            path: path.to_string(),
            token: token.to_string(),
        }
    }

    pub fn begin_with_clock(
        clock: impl Fn() -> Instant + Send + Sync + 'static,
    ) -> Result<(Exchange, LaunchPass), RandomError> {
        Exchange::begin_with(Box::new(clock))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Barrier, OnceLock};
    use std::thread;

    const NO_TIME: Duration = Duration::ZERO;

    /// A clock that stands where the test sets it, in milliseconds after the launch.
    struct SetClock(Arc<AtomicU64>);

    impl SetClock {
        fn set(&self, after_launch: Duration) {
            let milliseconds = u64::try_from(after_launch.as_millis()).unwrap();
            self.0.store(milliseconds, Ordering::SeqCst);
        }
    }

    /// A launch on such a clock, and its form.
    fn launch() -> (Exchange, SetClock, Vec<u8>) {
        let clock = SetClock(Arc::new(AtomicU64::new(0)));
        let (start, passed) = (Instant::now(), Arc::clone(&clock.0));
        let now = move || start + Duration::from_millis(passed.load(Ordering::SeqCst));
        let (exchange, pass) = Exchange::begin_with(Box::new(now)).unwrap();
        (exchange, clock, form(&pass))
    }

    fn form(pass: &LaunchPass) -> Vec<u8> {
        ["token=", pass.token.as_str()].concat().into_bytes()
    }

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    /// The hash is SHA-256, by the example of FIPS 180-4 for "abc", and a waiting exchange keeps that
    /// hash of its token. It shows nothing about what is left in memory afterwards, nor about the
    /// token in the `LaunchPass`.
    #[test]
    fn what_is_kept_is_a_hash() {
        let digits: String = TokenHash::of(b"abc")
            .0
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            digits,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let (exchange, pass) = Exchange::begin().unwrap();
        let hash = TokenHash::of(pass.token.as_str().as_bytes());
        assert!(matches!(&*exchange.locked(), Token::Waiting(kept) if kept.0 == hash.0));
    }

    #[test]
    fn a_token_dies_at_60_seconds_and_not_before() {
        let (exchange, clock, form) = launch();
        clock.set(seconds(60) - Duration::from_millis(1));
        assert!(exchange.takes(&form), "a millisecond before the end");
        let (exchange, clock, form) = launch();
        clock.set(seconds(60));
        assert!(!exchange.takes(&form), "at 60 seconds");
    }

    /// The state decides, not the clock alone: once the end has been told, or an exchange has come too
    /// late, the token stays dead even on a clock that goes back.
    #[test]
    fn a_dead_token_stays_dead() {
        let (exchange, clock, form) = launch();
        clock.set(seconds(60));
        assert_eq!(exchange.end_if_due(), TokenEnd::NoExchange);
        clock.set(NO_TIME);
        assert!(!exchange.takes(&form), "after the end was told");
        let (exchange, clock, form) = launch();
        clock.set(seconds(60));
        assert!(!exchange.takes(&form));
        clock.set(NO_TIME);
        assert!(!exchange.takes(&form), "after a late exchange");
        assert_eq!(exchange.end_if_due(), TokenEnd::NoExchange);
    }

    #[test]
    fn the_end_is_told_with_the_time_that_is_left() {
        let (exchange, clock, form) = launch();
        clock.set(seconds(45));
        assert_eq!(
            exchange.end_if_due(),
            TokenEnd::NotYet { left: seconds(15) }
        );
        assert!(exchange.takes(&form), "asking used nothing up");
    }

    /// SEC-08: after an exchange Meep does not stop, also after one in the last moment.
    #[test]
    fn an_exchange_stays_one_after_60_seconds() {
        let (exchange, clock, form) = launch();
        clock.set(seconds(60) - Duration::from_millis(1));
        assert!(exchange.takes(&form));
        assert_eq!(exchange.end_if_due(), TokenEnd::Exchanged);
        clock.set(seconds(3600));
        assert_eq!(exchange.end_if_due(), TokenEnd::Exchanged);
        assert!(!exchange.takes(&form), "a second time");
    }

    /// An exchange can be given up while its token is still good, and it stays given up: asked again,
    /// and on a clock that goes back.
    #[test]
    fn a_retired_exchange_is_dead_at_once_and_for_good() {
        let (exchange, clock, form) = launch();
        clock.set(seconds(30));
        assert_eq!(exchange.retire(), TokenEnd::NoExchange);
        assert!(
            matches!(&*exchange.locked(), Token::Dead),
            "the hash is gone"
        );
        assert!(!exchange.takes(&form), "at once");
        assert_eq!(exchange.end_if_due(), TokenEnd::NoExchange);
        assert_eq!(exchange.retire(), TokenEnd::NoExchange, "a second time");
        clock.set(NO_TIME);
        assert!(!exchange.takes(&form), "for good");
        assert_eq!(exchange.end_if_due(), TokenEnd::NoExchange);
    }

    /// The guard looks at the address, reads the form and then asks for the token. A retire after the
    /// first of these steps still counts: whoever holds the exchange holds the same state.
    #[test]
    fn a_retire_reaches_whoever_holds_the_exchange() {
        let (exchange, pass) = Exchange::begin().unwrap();
        let exchange = Arc::new(exchange);
        let held_by_a_handler = Arc::clone(&exchange);
        assert!(held_by_a_handler.is_at(&pass.path.parse().unwrap()));
        assert_eq!(exchange.retire(), TokenEnd::NoExchange);
        assert!(!held_by_a_handler.takes(&form(&pass)));
    }

    /// SEC-08: a Meep that somebody signed in to does not stop, so a retire that comes too late must
    /// not make the token look as if nobody had used it.
    #[test]
    fn a_retire_after_an_exchange_changes_nothing() {
        let (exchange, clock, form) = launch();
        assert!(exchange.takes(&form));
        for _ in 0..2 {
            assert_eq!(exchange.retire(), TokenEnd::Exchanged);
        }
        clock.set(seconds(60));
        assert_eq!(exchange.end_if_due(), TokenEnd::Exchanged);
        assert!(!exchange.takes(&form), "a second time");
    }

    /// A retire against a running exchange, many times over. Whoever comes first, one of them wins, the
    /// retire is told which, and the end says the same afterwards.
    #[test]
    fn an_exchange_and_a_retire_cannot_both_win() {
        for _ in 0..500 {
            let (exchange, _clock, form) = launch();
            let together = Barrier::new(2);
            let (taken, end) = thread::scope(|scope| {
                let browser = scope.spawn(|| {
                    together.wait();
                    exchange.takes(&form)
                });
                let retire = scope.spawn(|| {
                    together.wait();
                    exchange.retire()
                });
                (browser.join().unwrap(), retire.join().unwrap())
            });
            let expected = if taken {
                TokenEnd::Exchanged
            } else {
                TokenEnd::NoExchange
            };
            assert_eq!(end, expected);
            assert_eq!(exchange.end_if_due(), expected);
            assert!(!exchange.takes(&form), "none after both");
        }
    }

    /// The clock is read while the lock is held, in both calls that read it. A check made before the
    /// lock, or under a lock of its own, would read it without.
    #[test]
    fn the_clock_is_read_under_the_lock() {
        let shared: Arc<OnceLock<Exchange>> = Arc::new(OnceLock::new());
        let free = Arc::new(AtomicBool::new(false));
        let reads = Arc::new(AtomicU64::new(0));
        let (seen, found_free, counted) =
            (Arc::clone(&shared), Arc::clone(&free), Arc::clone(&reads));
        let now = move || {
            // Nothing to look at while the launch itself is being made.
            if let Some(exchange) = seen.get() {
                counted.fetch_add(1, Ordering::SeqCst);
                if exchange.token.try_lock().is_ok() {
                    found_free.store(true, Ordering::SeqCst);
                }
            }
            Instant::now()
        };
        let (exchange, pass) = Exchange::begin_with(Box::new(now)).unwrap();
        assert!(shared.set(exchange).is_ok());
        let exchange = shared.get().unwrap();
        assert!(matches!(exchange.end_if_due(), TokenEnd::NotYet { .. }));
        assert!(exchange.takes(&form(&pass)));
        assert!(reads.load(Ordering::SeqCst) >= 2, "each call read it");
        assert!(!free.load(Ordering::SeqCst), "read without the lock");
    }

    /// Eight at once, many times over: one of them gets the session. A race, so a fault could slip
    /// through one round; it does not slip through all of them.
    #[test]
    fn of_many_at_once_one_takes_the_token() {
        for _ in 0..500 {
            let (exchange, _clock, form) = launch();
            let together = Barrier::new(8);
            let taken = AtomicU64::new(0);
            thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        together.wait();
                        if exchange.takes(&form) {
                            taken.fetch_add(1, Ordering::SeqCst);
                        }
                    });
                }
            });
            assert_eq!(taken.load(Ordering::SeqCst), 1);
        }
    }

    /// An exchange in the last millisecond against the end, on a clock that goes on by itself: every
    /// reading is a millisecond later than the one before. Whoever comes first, one of them wins and
    /// the other is told so.
    #[test]
    fn an_exchange_and_the_end_cannot_both_win() {
        for _ in 0..500 {
            let (start, passed) = (Instant::now(), AtomicU64::new(0));
            let launched = Arc::new(AtomicBool::new(false));
            let running = Arc::clone(&launched);
            let now = move || {
                if !running.load(Ordering::SeqCst) {
                    return start;
                }
                let later = passed.fetch_add(1, Ordering::SeqCst);
                start + seconds(60) - Duration::from_millis(1) + Duration::from_millis(later)
            };
            let (exchange, pass) = Exchange::begin_with(Box::new(now)).unwrap();
            launched.store(true, Ordering::SeqCst);
            let form = form(&pass);
            let together = Barrier::new(2);
            let (taken, end) = thread::scope(|scope| {
                let browser = scope.spawn(|| {
                    together.wait();
                    exchange.takes(&form)
                });
                let stop = scope.spawn(|| {
                    together.wait();
                    loop {
                        match exchange.end_if_due() {
                            TokenEnd::NotYet { .. } => {}
                            end => return end,
                        }
                    }
                });
                (browser.join().unwrap(), stop.join().unwrap())
            });
            let expected = if taken {
                TokenEnd::Exchanged
            } else {
                TokenEnd::NoExchange
            };
            assert_eq!(end, expected);
        }
    }

    /// A check of the source, because no test can set the computer's clock: the program's clock is
    /// `Instant::now`, and the wall clock is named nowhere. It checks spellings, not what runs.
    #[test]
    fn the_programs_clock_is_the_monotonic_one() {
        let source = include_str!("launch.rs");
        let program = source.split("#[cfg(test)]").next().unwrap();
        assert!(program.contains("Self::begin_with(Box::new(Instant::now))"));
        for wall_clock in ["SystemTime", "UNIX_EPOCH"] {
            assert!(!program.contains(wall_clock), "names {wall_clock}");
        }
    }

    #[test]
    fn nothing_shows_in_debug() {
        let (exchange, pass) = Exchange::begin().unwrap();
        assert_eq!(format!("{exchange:?}"), "Exchange(..)");
        assert_eq!(format!("{pass:?}"), "LaunchPass(..)");
    }
}
