//! #162 (STORE-CREATE-01): the first stores a process opens, all at the same moment, must not fail
//! in the engine's one-time set-up. SQLCipher's `sqlite3_initialize` marks itself done and lets go of
//! its mutex before it runs its own set-up, so a thread that opens a store in that gap reached the key
//! step unready and got SQLITE_ERROR (`StoreOpenFailed`, step Key, code 1). `Store` now finishes the
//! set-up under one lock before any connection is opened (`store::set_up_once`).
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

// How the child waits for its threads matters, and was measured (Linux, Ubuntu 24.04, 4 cores, glibc
// 2.39, system OpenSSL 3.0.13, 100 runs of 1,000 children each, alternating): with each thread joined
// by hand (`JoinHandle::join`, which std documents as fully waiting for the thread, "including all
// destructors for thread-local variables"), 0 of 100,000 children failed; with `thread::scope`'s own
// wait, 5 of 100,000 were killed by signal 6 after the test had printed ok ("double free or corruption"
// four times, "malloc_consolidate(): invalid chunk size" once): a thread still ending its thread-local
// clean-up while the main thread ran the exit handlers. So the child joins by hand (STORE-EXIT-01).

/// Everything one thread needs, made before any thread starts: a failing temporary folder then fails
/// the child before there is a barrier for peers to wait at.
struct Input {
    n: usize,
    dir: tempfile::TempDir,
    key: DbKey,
    clock: FixedClock,
}

fn inputs() -> Vec<Input> {
    (0..OPENS)
        .map(|n| Input {
            n,
            dir: tempfile::tempdir().unwrap(),
            key: DbKey::from_bytes([0x11; 32]),
            clock: FixedClock::new(parse_rfc3339("2026-11-28T07:30:00Z").unwrap()),
        })
        .collect()
}

/// One thread's work: open a store at the barrier; return the refusal, if any. Nothing in here can
/// panic before the barrier.
fn open_one(input: &Input, barrier: &Barrier) -> Option<String> {
    barrier.wait();
    Store::create(input.dir.path(), &input.key, &input.clock)
        .err()
        .map(|e| format!("open {}: {e:?}", input.n))
}

/// The child side: open `OPENS` stores at once as the process's first act; fail on any refusal.
fn child() {
    let barrier = std::sync::Arc::new(Barrier::new(OPENS));
    let handles: Vec<_> = inputs()
        .into_iter()
        .map(|input| {
            let barrier = std::sync::Arc::clone(&barrier);
            std::thread::spawn(move || open_one(&input, &barrier))
        })
        .collect();
    let failures: Vec<String> = handles
        .into_iter()
        .filter_map(|h| h.join().unwrap())
        .collect();
    assert!(failures.is_empty(), "{failures:?}");
}

/// The longest a child may live. A child takes about 0.1 s; past this it is stuck.
const CHILD_DEADLINE: std::time::Duration = std::time::Duration::from_secs(120);

/// Run one child of this test to its end within `CHILD_DEADLINE`.
fn run_child(exe: &std::path::Path) -> Option<String> {
    use std::process::Stdio;
    let child = Command::new(exe)
        .args([
            "--exact",
            "the_first_stores_a_process_opens_at_once_do_not_fail",
            "--test-threads=1",
        ])
        .env(CHILD, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    run_bounded(child, CHILD_DEADLINE)
}

/// Read a pipe to its end on its own thread; a pipe that is not there reads as empty at once.
fn read_in_background(
    pipe: Option<impl std::io::Read + Send + 'static>,
) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = sender.send(bytes);
    });
    receiver
}

/// Wait for `child` to end, all of it within one `deadline`: its pipes closing is not its ending, so
/// after the pipes the wait goes on with `try_wait` against the same deadline. At the deadline the
/// child is killed by its own handle and reaped. `None` when it succeeded; otherwise the report.
fn run_bounded(mut child: std::process::Child, deadline: std::time::Duration) -> Option<String> {
    let started = std::time::Instant::now();
    let readers = [
        read_in_background(child.stdout.take()),
        read_in_background(child.stderr.take()),
    ];
    let mut output = Vec::new();
    let mut ended = None;
    for receiver in &readers {
        match receiver.recv_timeout(deadline.saturating_sub(started.elapsed())) {
            Ok(bytes) => output.push(String::from_utf8_lossy(&bytes).into_owned()),
            Err(_) => break,
        }
    }
    while output.len() == readers.len() {
        match child.try_wait().unwrap() {
            Some(status) => {
                ended = Some(status);
                break;
            }
            None if started.elapsed() >= deadline => break,
            None => std::thread::park_timeout(std::time::Duration::from_millis(10)),
        }
    }
    // An error of `try_wait` panics; an error of `kill` is ignored, so "killed" assumes the system's
    // clean-up worked. The null-stream test takes this branch after the streams' end, not a real pipe closing.
    let Some(status) = ended else {
        let _ = child.kill();
        let _ = child.wait();
        return Some(format!("TIMED OUT after {deadline:?}, killed"));
    };
    (!status.success()).then(|| {
        format!(
            "{}\nstdout: {}\nstderr: {}",
            how_it_ended(status),
            output[0],
            output[1]
        )
    })
}

/// A child that has closed both its streams and stays alive is still killed at the deadline. The
/// child is this test binary, told to idle; its streams are null, so they are closed from the start.
#[test]
fn a_child_that_closes_its_streams_and_stays_alive_is_killed_at_the_deadline() {
    use std::process::Stdio;
    const IDLE: &str = "MEEP_TEST_FIRST_OPENS_IDLE";
    if std::env::var_os(IDLE).is_some() {
        std::thread::sleep(std::time::Duration::from_secs(600));
        return;
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_child_that_closes_its_streams_and_stays_alive_is_killed_at_the_deadline",
            "--test-threads=1",
        ])
        .env(IDLE, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let report = run_bounded(child, std::time::Duration::from_secs(2));
    assert!(
        report.is_some_and(|r| r.starts_with("TIMED OUT")),
        "the idle child was not killed at the deadline"
    );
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
                    if let Some(report) = run_child(exe) {
                        failed.lock().unwrap().push((lane, report));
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
