//! The one-time launch token, its exchange for the session, and how long the start-up check answers
//! (spec 002 T139, token part; FR-052, FOUND-11, D203, SEC-08; SHELL work order F9, F13).
//!
//! The owner's browser opens the launch file. That page first asks the launch address, `/<random>/`,
//! for a proof that Meep is there (`launch_proof.rs`), and then sends the token there in a POST form.
//! The random part is the launch's own, never the session's: whoever sees a request to the one
//! learns nothing about the other. A valid token gives the session once, within `TOKEN_LIFETIME`.
//! The guard (`guard.rs`) checks the request and answers this address itself; this module holds the
//! token and decides who gets it.
//!
//! `Exchange`, which checks the token, keeps only a hash of it. The token itself is in the
//! `LaunchPass`, which `launch_page.rs` uses up by writing the launch file. No log, error text or
//! crash text shows the token, the key of the proof or the address.
//!
//! The exchange and the end of the token's time both ask for the same lock, and the first to change
//! the token's state wins. So a Meep that stops because nobody signed in cannot have given a session
//! away, and one that gave a session away is not stopped (SEC-08). The key of the proof is part of
//! that state: whatever ends the token ends the key with the same assignment. `Exchange::retire` ends
//! a waiting exchange early, under that same lock. `start.rs` stops Meep; the program does not call it yet.

use crate::launch_proof::{LAUNCH_LABEL, ProofKey, number_in};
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

/// What Meep holds while the token waits: the token's hash, and the key of the proof that the launch
/// file asks for before it sends the token.
struct Live {
    token: TokenHash,
    proof_key: ProofKey,
}

/// Where a launch token is in its life. It leaves `Waiting` once and never comes back. The hash and
/// the proof's key are dropped then, together; their bytes in memory are not overwritten.
enum Token {
    Waiting(Live),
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
    /// There was no exchange, and none can come any more. Only an initial timeout stops Meep (SEC-08).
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
        let proof_key = ProofKey::generate(LAUNCH_LABEL)?;
        let hash = TokenHash::of(token.as_str().as_bytes());
        let pass = LaunchPass {
            path: place.as_path(),
            token,
            proof_key: proof_key.as_text(),
        };
        let exchange = Self {
            place,
            dies_at,
            clock,
            token: Mutex::new(Token::Waiting(Live {
                token: hash,
                proof_key,
            })),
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
        let valid = matches!(&*token, Token::Waiting(live) if live.token.equals(&given));
        if valid {
            *token = Token::Exchanged;
        }
        valid
    }

    /// The answer to the start-up check: when `form` is the check's form, the proof for its number, for
    /// as long as the token waits. It uses nothing up. `host` is this launch's `<ip>:<port>`. The proof
    /// is made under the lock, so none is made with a key whose token has ended.
    pub(crate) fn proof_for(&self, form: &[u8], host: &str) -> Option<String> {
        let number = number_in(form)?;
        let mut token = self.locked();
        self.expire(&mut token);
        match &*token {
            Token::Waiting(live) => live.proof_key.proof(host, number),
            Token::Exchanged | Token::Dead => None,
        }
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

/// What the launch file carries to the browser. It holds the token itself and the proof's key, and
/// nothing here ends it: not the exchange, not the 60 seconds. So its only user, `write_launch_page`,
/// takes it by value, writes it into the launch file and drops it. No `Clone`, and its `Debug` shows
/// nothing of it (SEC-07).
pub struct LaunchPass {
    /// `/<random>/`, the path of the launch address.
    pub(crate) path: String,
    pub(crate) token: SecretText,
    pub(crate) proof_key: SecretText,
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
        /// The key of the start-up check's proof, in hex digits.
        pub proof_key: String,
    }

    pub fn carried(pass: &LaunchPass) -> Carried {
        Carried {
            path: pass.path.clone(),
            token: pass.token.as_str().to_string(),
            proof_key: pass.proof_key.as_str().to_string(),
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

    /// A check's form with a made-up number, and a made-up address to prove.
    const CHECK: &[u8] = b"number=000102030405060708090a0b0c0d0e0f";
    const HOST: &str = "127.1.2.3:4567";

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
        assert!(matches!(&*exchange.locked(), Token::Waiting(live) if live.token.0 == hash.0));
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

    /// SEC-08: the check answers while the token waits, uses nothing up, and ends with the token, at
    /// the exchange or at 60 seconds. The key is gone then, not only out of use.
    #[test]
    fn the_proofs_key_ends_with_the_token() {
        let has_key = |exchange: &Exchange| matches!(&*exchange.locked(), Token::Waiting(_));
        let (exchange, clock, form) = launch();
        clock.set(seconds(60) - Duration::from_millis(1));
        assert!(exchange.proof_for(CHECK, HOST).is_some());
        assert!(exchange.proof_for(CHECK, HOST).is_some(), "a second check");
        assert!(exchange.takes(&form), "the token is still good");
        assert!(!has_key(&exchange), "after the exchange");
        assert!(exchange.proof_for(CHECK, HOST).is_none());

        let (exchange, clock, form) = launch();
        clock.set(seconds(60));
        assert!(exchange.proof_for(CHECK, HOST).is_none(), "at 60 seconds");
        assert!(!has_key(&exchange), "after a late check");
        clock.set(NO_TIME);
        assert!(exchange.proof_for(CHECK, HOST).is_none(), "dead for good");
        assert!(!exchange.takes(&form), "and the token with it");
        assert_eq!(exchange.end_if_due(), TokenEnd::NoExchange);

        let (exchange, clock, _) = launch();
        clock.set(seconds(60));
        assert_eq!(exchange.end_if_due(), TokenEnd::NoExchange);
        clock.set(NO_TIME);
        assert!(
            exchange.proof_for(CHECK, HOST).is_none(),
            "the end was told"
        );
    }

    /// The key goes with a retire too: a check that Meep answered a moment before gets no proof any more,
    /// not even on a clock that goes back.
    #[test]
    fn a_retired_exchange_answers_no_check() {
        let (exchange, clock, _) = launch();
        clock.set(seconds(30));
        assert!(exchange.proof_for(CHECK, HOST).is_some(), "it still waits");
        assert_eq!(exchange.retire(), TokenEnd::NoExchange);
        assert!(
            matches!(&*exchange.locked(), Token::Dead),
            "the key is gone"
        );
        for _ in 0..2 {
            assert!(exchange.proof_for(CHECK, HOST).is_none());
        }
        clock.set(NO_TIME);
        assert!(exchange.proof_for(CHECK, HOST).is_none(), "for good");
    }

    /// A check that has begun is no exception: the guard has looked at the address and is reading the
    /// form when the retire comes, and then asks for the proof.
    #[test]
    fn a_retire_reaches_a_check_that_has_begun() {
        let (exchange, pass) = Exchange::begin().unwrap();
        let exchange = Arc::new(exchange);
        let held_by_a_handler = Arc::clone(&exchange);
        assert!(held_by_a_handler.is_at(&pass.path.parse().unwrap()));
        assert_eq!(exchange.retire(), TokenEnd::NoExchange);
        assert!(held_by_a_handler.proof_for(CHECK, HOST).is_none());
    }

    /// A retire that comes after the exchange does not bring the check back.
    #[test]
    fn a_retire_after_an_exchange_leaves_the_check_refused() {
        let (exchange, _clock, form) = launch();
        assert!(exchange.takes(&form));
        assert_eq!(exchange.retire(), TokenEnd::Exchanged);
        assert!(exchange.proof_for(CHECK, HOST).is_none());
    }

    /// Neither form passes for the other, and a form with both is neither.
    #[test]
    fn the_two_forms_are_told_apart() {
        let (exchange, _clock, form) = launch();
        let both = [&form[..], b"&", CHECK].concat();
        assert!(!exchange.takes(CHECK));
        assert!(!exchange.takes(&both));
        assert!(exchange.proof_for(&form, HOST).is_none());
        assert!(exchange.proof_for(&both, HOST).is_none());
        assert!(exchange.takes(&form));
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

    /// The clock is read while the lock is held, in every call that reads it. A check made before the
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
        assert!(exchange.proof_for(CHECK, HOST).is_some());
        assert!(exchange.takes(&form(&pass)));
        assert_eq!(reads.load(Ordering::SeqCst), 3, "each call read it once");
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

/// The guard snapshots one exchange before reading a request body.
#[derive(Clone, Debug)]
pub(crate) struct Current(std::sync::Arc<Mutex<std::sync::Arc<Exchange>>>);
impl Current {
    pub(crate) fn first(exchange: std::sync::Arc<Exchange>) -> Self {
        Self(std::sync::Arc::new(Mutex::new(exchange)))
    }
    pub(crate) fn get(&self) -> std::sync::Arc<Exchange> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
    pub(crate) fn renew(&self) -> Result<Option<LaunchPass>, RandomError> {
        let mut active = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(active.end_if_due(), TokenEnd::NotYet { .. }) {
            return Ok(None);
        }
        let (exchange, pass) = Exchange::begin()?;
        *active = exchange.into();
        Ok(Some(pass))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod reopening {
    use super::*;
    #[test]
    fn one_new_pass_only_after_the_last_ended() {
        let (first, pass) = Exchange::begin().unwrap();
        let current = Current::first(first.into());
        assert!(current.renew().unwrap().is_none());
        let old = current.get();
        let form = format!("token={}", pass.token.as_str());
        let number = b"number=00000000000000000000000000000000";
        let proof = old.proof_for(number, "localhost").unwrap();
        assert!(old.takes(form.as_bytes()));
        let next = current.renew().unwrap().unwrap();
        let now = current.get();
        assert!(!now.is_at(&pass.path.parse().unwrap()));
        assert!(now.is_at(&next.path.parse().unwrap()));
        assert!(old.proof_for(number, "localhost").is_none());
        assert!(now.proof_for(number, "localhost").unwrap() != proof);
        assert!(!now.takes(form.as_bytes()));
        let fresh = format!("token={}", next.token.as_str());
        assert!(!old.takes(fresh.as_bytes()));
        assert!(now.takes(fresh.as_bytes()));
        assert!(!now.takes(fresh.as_bytes()));
        assert!(current.renew().unwrap().is_some());
        current.get().retire();
        assert!(current.renew().unwrap().is_some());
    }
}
