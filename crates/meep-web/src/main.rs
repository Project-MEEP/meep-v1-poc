//! Loopback server for Meep (spec 002 foundation). It does not start one yet: `meep_web::program::run` is the
//! whole program, and it waits for the runs in real browsers (T139; `contracts/local-access.md`, "Tests").
#![forbid(unsafe_code)]

fn main() {
    // First, so that no panic prints its message (ERR-01 item 1).
    meep_storage::crash_line::install();
}
