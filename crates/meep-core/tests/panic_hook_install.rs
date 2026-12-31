//! ERR-01 item 1: the panic hook gives the place of a panic and never its message. The hook belongs to the
//! whole process, so this file holds one test and no other.

// ERR-01: helpers outside #[test] functions may unwrap in test code.
#![allow(clippy::unwrap_used)]

use meep_core::log::Place;
use meep_core::panic_hook::install;
use std::sync::Mutex;

static SEEN: Mutex<Vec<Place>> = Mutex::new(Vec::new());

fn sink(place: &Place) {
    SEEN.lock().unwrap().push(place.clone());
}

#[test]
fn the_hook_gives_the_place_and_never_the_panic_message() {
    install(sink);
    let at = line!() + 2;
    let caught = std::panic::catch_unwind(|| {
        panic!("owner-content-canary-4711");
    });
    // So that a failure of this test prints its own message again.
    let _ = std::panic::take_hook();
    assert!(caught.is_err());
    let seen = SEEN.lock().unwrap();
    let place = format!("crates/meep-core/tests/panic_hook_install.rs:{at}");
    assert_eq!(seen.iter().map(Place::as_str).collect::<Vec<_>>(), [place]);
}
