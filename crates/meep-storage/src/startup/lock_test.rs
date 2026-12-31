//! #262. Compete for the real file lock on this thread at each observed step.
//! No sleep or second process needs to hit the gap between two opens.
#![allow(clippy::unwrap_used, clippy::panic)]

use super::{DataKey, LockOutcome, Store, checked_open, lock};
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::errors::OpenStep;
use std::cell::RefCell;
use std::path::PathBuf;

#[derive(Debug, PartialEq)]
pub(crate) enum Point {
    Inspect,
    Reuse,
    Space,
    Archive(usize),
    Reminders,
    Open,
    Sql(OpenStep),
    HeaderChecked,
}

struct Probe {
    dir: PathBuf,
    seen: Vec<Point>,
}

thread_local! {
    static PROBE: RefCell<Option<Probe>> = const { RefCell::new(None) };
}

pub(crate) fn observe(point: Point) {
    PROBE.with_borrow_mut(|slot| {
        if let Some(probe) = slot {
            assert!(
                matches!(lock::acquire(&probe.dir), LockOutcome::Held),
                "expected the store lock to be held at {point:?}"
            );
            probe.seen.push(point);
        }
    });
}

#[test]
fn store_lock_is_held_through_retention_and_writable_open() {
    use Point::*;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let LockOutcome::Acquired(held) = lock::acquire(dir) else {
        panic!("expected a free lock");
    };
    let key = DataKey::from_bytes(rand::random());
    let clock = FixedClock::new(parse_rfc3339("2026-12-30T00:00:00Z").unwrap());
    let store = Store::create(dir, &key.db_key().unwrap(), &clock).unwrap();
    let id = store.header().unwrap().store_id;
    drop(store);

    // Where private copies are supported, exercise publication too. No
    // complete frame can be applied from this truncated synthetic commit.
    #[cfg(any(windows, target_os = "linux"))]
    {
        let log = include_bytes!("../../tests/fixtures/sqlcipher-4.20/pending-log/store.db-wal");
        let mut tail = log[..40].to_vec();
        tail[36..40].copy_from_slice(&1_u32.to_be_bytes());
        std::fs::write(dir.join(super::store::STORE_WAL_FILE), tail).unwrap();
    }
    PROBE.set(Some(Probe {
        dir: dir.to_owned(),
        seen: Vec::new(),
    }));
    let opened = checked_open(dir, &key, &id, &held).unwrap().holding(held);
    let seen = PROBE.take().unwrap().seen;

    // Initial read-only connection, then the proof and the writable connection.
    let proof = &OpenStep::ALL[..=OpenStep::FirstRead as usize];
    let writable = &OpenStep::ALL[..=OpenStep::ReadSettings as usize];
    let mut expected = vec![Open];
    expected.extend(proof.iter().copied().map(Sql));
    expected.extend([HeaderChecked, Inspect]);
    #[cfg(any(windows, target_os = "linux"))]
    {
        expected.extend([Reuse, Space]);
        expected.extend((0..9).map(Archive));
    }
    expected.extend([Reminders, Open]);
    expected.extend(proof.iter().copied().map(Sql));
    expected.extend(writable.iter().copied().map(Sql));
    expected.push(HeaderChecked);
    assert_eq!(seen, expected);
    assert!(matches!(lock::acquire(dir), LockOutcome::Held));
    drop(opened);
}
