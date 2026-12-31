//! #262, FOUND-16. A start that is stopped on either side of the writable open of a torn log
//! keeps the pair. The test starts a child process and stands alone for that reason. On Linux a child
//! shares every open lock file of this program between fork and exec, so another test's store may look
//! open (`AlreadyOpen`) for that moment. That is the likely cause (a hypothesis) of one failure in
//! `wal_warning.rs` on 2026-12-31, which did not come back when the same code ran again.
#![cfg(all(feature = "failpoints", any(windows, target_os = "linux")))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use damaged::{Case, Fixture};
use meep_storage::startup::{self, Recovery, Refusal, Started};
use std::fs;
use std::path::Path;
const ROOT: &str = "wal-copies";
fn open(k: &kit::Kit) -> Result<Started, Refusal> {
    startup::start(&k.dir, &k.keys, Recovery::NotGiven, k.clock.as_ref())
}
fn bytes(path: &Path) -> [Vec<u8>; 2] {
    ["store.db", "store.db-wal"].map(|n| fs::read(path.join(n)).unwrap())
}
fn torn() -> Fixture {
    let f = Fixture::new(Case::PendingLog);
    let dir = &f.kit.dir;
    let mut wal = bytes(dir)[1].clone();
    wal.pop();
    fs::write(dir.join("store.db-wal"), wal).unwrap();
    f
}
#[test]
fn crashes_on_both_sides_of_writable_open_preserve_the_pair() {
    use meep_core::failpoint::{self, Action};
    const CHILD: &str = "MEEP_TEST_WAL_OPEN";
    if let Ok(point) = std::env::var(CHILD) {
        let dir = std::env::current_dir().unwrap();
        let keys = kit::LogKeys::at(&dir.join("keychain.json"));
        failpoint::set(&point, Action::Terminate);
        let _ = startup::start(
            &dir.join("store"),
            &keys,
            Recovery::NotGiven,
            kit::clock().as_ref(),
        );
        panic!("did not stop");
    }
    for point in ["wal.before_open", "wal.after_open"] {
        let f = torn();
        let dir = &f.kit.dir;
        let before = bytes(dir);
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "crashes_on_both_sides_of_writable_open_preserve_the_pair",
            ])
            .env(CHILD, point)
            .current_dir(dir.parent().unwrap())
            .spawn()
            .unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert_eq!(status.code(), Some(failpoint::FAILPOINT_EXIT_CODE));
                break;
            }
            if std::time::Instant::now() > end {
                let _ = child.kill();
                let _ = child.wait();
                panic!("timeout");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let root = dir.join(ROOT);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        let kept = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
        assert!(bytes(&kept) == before);
        if point == "wal.before_open" {
            assert!(bytes(dir) == before);
        }
        let Started::Opened(store) = open(&f.kit).unwrap() else {
            panic!()
        };
        assert_eq!(store.warnings().len(), 1);
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        assert!(bytes(&kept) == before);
    }
}
