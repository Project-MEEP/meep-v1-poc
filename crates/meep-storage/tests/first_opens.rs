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

/// Names the switch for how the child waits for its threads. Read only by this test. `scope` (the
/// scope's own wait) or, by default, `joined` (each thread joined by hand). The two forms exist so a
/// run can measure both: the hypothesis for the one exit failure seen (an "ok" test, then a non-zero
/// exit, 1 of about 13,000 mended Linux children) is that the scope's wait can end before a thread's
/// thread-local destructors have run, so OpenSSL's per-thread clean-up could meet its exit clean-up.
/// `JoinHandle::join` is documented to wait for the associated thread to finish (std::thread
/// documentation); whether that covers the destructors is what the measurement is for.
const FORM: &str = "MEEP_TEST_FIRST_OPENS_FORM";

/// One thread's work: open a store at the barrier; return the refusal, if any.
fn open_one(n: usize, barrier: &Barrier) -> Option<String> {
    let dir = tempfile::tempdir().unwrap();
    let key = DbKey::from_bytes([0x11; 32]);
    let clock = FixedClock::new(parse_rfc3339("2026-11-28T07:30:00Z").unwrap());
    barrier.wait();
    Store::create(dir.path(), &key, &clock)
        .err()
        .map(|e| format!("open {n}: {e:?}"))
}

/// The child side: open `OPENS` stores at once as the process's first act; fail on any refusal.
fn child() {
    let scoped = std::env::var(FORM).is_ok_and(|v| v == "scope");
    let failures: Vec<String> = if scoped {
        let barrier = Barrier::new(OPENS);
        let failures = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for n in 0..OPENS {
                let (barrier, failures) = (&barrier, &failures);
                scope.spawn(move || {
                    if let Some(f) = open_one(n, barrier) {
                        failures.lock().unwrap().push(f);
                    }
                });
            }
        });
        failures.into_inner().unwrap()
    } else {
        let barrier = std::sync::Arc::new(Barrier::new(OPENS));
        let handles: Vec<_> = (0..OPENS)
            .map(|n| {
                let barrier = std::sync::Arc::clone(&barrier);
                std::thread::spawn(move || open_one(n, &barrier))
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().unwrap())
            .collect()
    };
    assert!(failures.is_empty(), "{failures:?}");
}

/// The exit code, or on Unix the signal, of a child that did not succeed.
fn how_it_ended(status: std::process::ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return format!("killed by signal {signal}");
        }
    }
    format!("exit code {:?}", status.code())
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
                            how_it_ended(out.status),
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
    let report: Vec<String> = failed
        .iter()
        .map(|(lane, t)| format!("lane {lane}: {t}"))
        .collect();
    assert!(
        failed.is_empty(),
        "{} of {CHILDREN} child processes failed:\n{}",
        failed.len(),
        report.join("\n---\n")
    );
}
