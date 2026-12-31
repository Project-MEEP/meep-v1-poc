//! Loopback server for Meep (spec 002 foundation). No screens yet.
#![forbid(unsafe_code)]

fn main() {
    // First, so that no panic prints its message (ERR-01 item 1).
    meep_storage::crash_line::install();
}
