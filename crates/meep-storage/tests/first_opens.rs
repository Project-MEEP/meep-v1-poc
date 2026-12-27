//! #162 (STORE-CREATE-01): the first stores a process opens, all at the same moment, must not fail
//! in the engine's one-time set-up. SQLCipher's `sqlite3_initialize` marks itself done and lets go of
//! its mutex before it runs its own set-up, so a thread that opens a store in that gap reached the key
//! step unready and got SQLITE_ERROR (`StoreOpenFailed`, step Key, code 1). `Store` now finishes the
//! set-up under one `Once` before any connection is opened (`store::set_up_once`).
//!
//! The test starts fresh child processes of itself. Each child opens `OPENS` stores on as many threads,
//! released together by a barrier, as the first thing it does; `PARALLEL` children run at once. A fresh
//! process is needed because the set-up happens once per process.
//!
//! HOW OFTEN IT FAILS UNMENDED: rarely. A single run can pass without the mend. Measured with the
//! mend taken out (4 threads, 8 processes at once, the best setting found): 12 of 1,032 child
//! processes failed on Linux. Mended: 0 failures in 5,000 runs of `store_core` (3 of 2,500 before).
//! Only a count over many processes shows the fault, which is why this test starts about 1,000.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_storage::store::{DbKey, Store};
use std::process::Command;
use std::sync::{Barrier, Mutex};

/// Names the child mode and holds the number of the child.
const CHILD: &str = "MEEP_TEST_FIRST_OPENS_CHILD";
/// Stores opened at once in each child.
const OPENS: usize = 4;
/// Child processes run at once.
const PARALLEL: usize = 8;
/// Child processes started in all.
const CHILDREN: usize = 1_000;

/// The child side: open `OPENS` stores at once as the process's first act; fail on any refusal.
fn child() {
    let barrier = Barrier::new(OPENS);
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for n in 0..OPENS {
            let (barrier, failures) = (&barrier, &failures);
            scope.spawn(move || {
                let dir = tempfile::tempdir().unwrap();
                let key = DbKey::from_bytes([0x11; 32]);
                let clock = FixedClock::new(parse_rfc3339("2026-11-28T07:30:00Z").unwrap());
                barrier.wait();
                if let Err(e) = Store::create(dir.path(), &key, &clock) {
                    failures.lock().unwrap().push(format!("open {n}: {e:?}"));
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn the_first_stores_a_process_opens_at_once_do_not_fail() {
    if std::env::var_os(CHILD).is_some() {
        child();
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for lane in 0..PARALLEL {
            let (exe, failed) = (&exe, &failed);
            scope.spawn(move || {
                for _ in 0..CHILDREN / PARALLEL {
                    let out = Command::new(exe)
                        .args([
                            "--exact",
                            "the_first_stores_a_process_opens_at_once_do_not_fail",
                            "--test-threads=1",
                        ])
                        .env(CHILD, "1")
                        .output()
                        .unwrap();
                    if !out.status.success() {
                        let text = format!(
                            "{}\nstdout: {}\nstderr: {}",
                            out.status,
                            String::from_utf8_lossy(&out.stdout),
                            String::from_utf8_lossy(&out.stderr)
                        );
                        failed.lock().unwrap().push((lane, text));
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    assert!(
        failed.is_empty(),
        "{} of {CHILDREN} child processes failed; first: {:?}",
        failed.len(),
        failed.first()
    );
}
