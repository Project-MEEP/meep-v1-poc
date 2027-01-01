//! The panic hook (ERR-01 item 1). It takes a panic's place in Meep's own code and nothing else: the
//! payload and message may hold owner content, so they are never read. It takes the default hook's
//! place, which would print them to standard error. `meep_storage::crash_line` is the sink.

use crate::log::Place;
use std::panic;

/// Install the hook. `sink` gets the place of each panic, on the thread that panicked, before
/// anything is unwound: it may not panic, nor wait for a lock which that thread can hold. A second
/// call takes the first one's place.
pub fn install(sink: fn(&Place)) {
    panic::set_hook(Box::new(move |info| {
        let at = info.location().map(|loc| (loc.file(), loc.line()));
        sink(&Place::of(at));
    }));
}
