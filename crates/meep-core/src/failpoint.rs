//! Feature-gated failpoints (FR-015, PLAN-18, PLAN-27): a named point in the code that a crash
//! test can turn into a process termination or an injected I/O error. Without the `failpoints`
//! feature the point compiles to nothing.

use std::io;

/// Exit code of a process ended by a `Terminate` failpoint, so a parent test can tell it apart.
pub const FAILPOINT_EXIT_CODE: i32 = 86;

/// Environment variable read by `configure_from_env`: `name=action;name=action`.
pub const FAILPOINTS_ENV: &str = "MEEP_FAILPOINTS";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// End the process at once, like a crash (no clean-up, no unwinding).
    Terminate,
    /// Return an I/O error of this kind (for example `StorageFull`, `PermissionDenied`).
    Error(io::ErrorKind),
    /// `Terminate` on the N-th hit of the name only (N counts from 1); earlier and later hits pass.
    /// Lets a crash test stop part-way through a loop, for example a torn write (WDP-7b 7b2c).
    TerminateAt(u32),
    /// `Error` on the N-th hit only.
    ErrorAt(io::ErrorKind, u32),
}

/// Parse `name=action;name=action`; actions are `terminate`, `disk-full`, `permission-denied`,
/// each optionally followed by `@N` (N >= 1) to act on the N-th hit only.
pub fn parse_spec(spec: &str) -> Result<Vec<(String, Action)>, String> {
    if spec.is_empty() {
        return Ok(Vec::new());
    }
    spec.split(';')
        .map(|part| {
            let (name, action) = part
                .split_once('=')
                .ok_or_else(|| format!("failpoint entry {part:?} has no '='"))?;
            if name.is_empty() {
                return Err(format!("failpoint entry {part:?} has no name"));
            }
            let (kind, nth) = match action.split_once('@') {
                None => (action, None),
                Some((kind, n)) => match n.parse::<u32>() {
                    Ok(n) if n >= 1 => (kind, Some(n)),
                    _ => return Err(format!("failpoint entry {part:?} has a bad hit number")),
                },
            };
            let action = match (kind, nth) {
                ("terminate", None) => Action::Terminate,
                ("terminate", Some(n)) => Action::TerminateAt(n),
                ("disk-full", None) => Action::Error(io::ErrorKind::StorageFull),
                ("disk-full", Some(n)) => Action::ErrorAt(io::ErrorKind::StorageFull, n),
                ("permission-denied", None) => Action::Error(io::ErrorKind::PermissionDenied),
                ("permission-denied", Some(n)) => {
                    Action::ErrorAt(io::ErrorKind::PermissionDenied, n)
                }
                (other, _) => return Err(format!("unknown failpoint action {other:?}")),
            };
            Ok((name.to_string(), action))
        })
        .collect()
}

#[cfg(any(test, feature = "failpoints"))]
mod active {
    use super::{Action, FAILPOINT_EXIT_CODE, FAILPOINTS_ENV, parse_spec};
    use std::collections::HashMap;
    use std::io;
    use std::sync::{Mutex, OnceLock, PoisonError};

    /// Each armed name: its action and how many times it has been hit since it was set.
    fn registry() -> &'static Mutex<HashMap<String, (Action, u32)>> {
        static REGISTRY: OnceLock<Mutex<HashMap<String, (Action, u32)>>> = OnceLock::new();
        REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
    }

    pub fn set(name: &str, action: Action) {
        registry()
            .lock()
            // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
            .unwrap_or_else(PoisonError::into_inner)
            .insert(name.to_string(), (action, 0));
    }

    pub fn remove(name: &str) {
        registry()
            .lock()
            // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
            .unwrap_or_else(PoisonError::into_inner)
            .remove(name);
    }

    /// A failpoint armed for one in-process test, removed when this is dropped (WDP-7b revision
    /// 3). It holds a process-wide lock, so in-process failpoint tests run one at a time. Take one
    /// guard per test: the lock is not re-entrant, and a second `armed` call on the same thread
    /// deadlocks. A test that arms a failpoint lives in its own test file, so no other test in
    /// its binary can hit the armed name.
    pub struct Armed {
        name: String,
        _serial: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for Armed {
        fn drop(&mut self) {
            remove(&self.name);
        }
    }

    pub fn armed(name: &str, action: Action) -> Armed {
        static ARM_LOCK: Mutex<()> = Mutex::new(());
        // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
        let serial = ARM_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        set(name, action);
        Armed {
            name: name.to_string(),
            _serial: serial,
        }
    }

    /// Arm the failpoints named in `MEEP_FAILPOINTS` (used by crash-test child processes).
    pub fn configure_from_env() -> Result<(), String> {
        if let Ok(spec) = std::env::var(FAILPOINTS_ENV) {
            for (name, action) in parse_spec(&spec)? {
                set(&name, action);
            }
        }
        Ok(())
    }

    pub fn hit(name: &str) -> io::Result<()> {
        let action = {
            let mut registry = registry()
                .lock()
                // ERR-01: poison is ignored here only because this holds plain test data; storage never does this.
                .unwrap_or_else(PoisonError::into_inner);
            match registry.get_mut(name) {
                None => None,
                Some((action, hits)) => {
                    *hits = hits.saturating_add(1);
                    match *action {
                        Action::TerminateAt(n) if *hits == n => Some(Action::Terminate),
                        Action::ErrorAt(kind, n) if *hits == n => Some(Action::Error(kind)),
                        Action::TerminateAt(_) | Action::ErrorAt(..) => None,
                        other => Some(other),
                    }
                }
            }
        };
        match action {
            None => Ok(()),
            Some(Action::Error(kind)) => Err(io::Error::new(
                kind,
                format!("injected failure at failpoint {name}"),
            )),
            Some(Action::Terminate) => std::process::exit(FAILPOINT_EXIT_CODE),
            Some(Action::TerminateAt(_) | Action::ErrorAt(..)) => Ok(()),
        }
    }
}

#[cfg(any(test, feature = "failpoints"))]
pub use active::{Armed, armed, configure_from_env, hit, remove, set};

/// Without the `failpoints` feature a failpoint does nothing and the call is optimized away.
#[cfg(not(any(test, feature = "failpoints")))]
#[inline(always)]
pub fn hit(_name: &str) -> io::Result<()> {
    Ok(())
}

/// Mark a failpoint: `failpoint!("save.after_key")?;`
#[macro_export]
macro_rules! failpoint {
    ($name:expr) => {
        $crate::failpoint::hit($name)
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn an_unconfigured_failpoint_does_nothing() {
        assert!(hit("test.unconfigured").is_ok());
    }

    #[test]
    fn an_error_failpoint_returns_the_chosen_io_error_until_removed() {
        set("test.disk_full", Action::Error(io::ErrorKind::StorageFull));
        assert_eq!(
            hit("test.disk_full").unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
        set(
            "test.disk_full",
            Action::Error(io::ErrorKind::PermissionDenied),
        );
        assert_eq!(
            hit("test.disk_full").unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        remove("test.disk_full");
        assert!(hit("test.disk_full").is_ok());
    }

    #[test]
    fn a_failpoint_only_affects_its_own_name() {
        set("test.one", Action::Error(io::ErrorKind::StorageFull));
        assert!(hit("test.two").is_ok());
        remove("test.one");
    }

    #[test]
    fn the_macro_returns_the_injected_error_to_the_caller() {
        fn operation() -> io::Result<()> {
            failpoint!("test.macro")?;
            Ok(())
        }
        assert!(operation().is_ok());
        set("test.macro", Action::Error(io::ErrorKind::PermissionDenied));
        assert_eq!(
            operation().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        remove("test.macro");
    }

    #[test]
    fn a_spec_string_lists_failpoints_and_actions() {
        let parsed = parse_spec("a.b=terminate;c.d=disk-full;e.f=permission-denied").unwrap();
        assert_eq!(
            parsed,
            vec![
                ("a.b".to_string(), Action::Terminate),
                ("c.d".to_string(), Action::Error(io::ErrorKind::StorageFull)),
                (
                    "e.f".to_string(),
                    Action::Error(io::ErrorKind::PermissionDenied)
                ),
            ]
        );
        assert_eq!(parse_spec("").unwrap(), vec![]);
    }

    #[test]
    fn a_malformed_spec_is_refused() {
        for bad in ["noequals", "=terminate", "a=explode", "a=terminate;;b"] {
            assert!(parse_spec(bad).is_err(), "{bad}");
        }
    }

    /// Helper run only as a child of `a_terminate_failpoint_ends_the_process_with_its_exit_code`.
    #[test]
    fn child_terminate_helper() {
        if std::env::var("MEEP_FAILPOINT_CHILD").is_err() {
            return;
        }
        set("child.point", Action::Terminate);
        let _ = hit("child.point");
        std::process::exit(1); // reached only if the failpoint did not terminate
    }

    #[test]
    fn a_terminate_failpoint_ends_the_process_with_its_exit_code() {
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "failpoint::tests::child_terminate_helper",
                "--nocapture",
            ])
            .env("MEEP_FAILPOINT_CHILD", "1")
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(FAILPOINT_EXIT_CODE));
    }

    /// WDP-7b 7b2c: `@N` acts on the N-th hit only; earlier and later hits pass.
    #[test]
    fn an_nth_hit_failpoint_acts_once_on_that_hit() {
        set("test.nth", Action::ErrorAt(io::ErrorKind::StorageFull, 2));
        assert!(hit("test.nth").is_ok());
        assert_eq!(
            hit("test.nth").unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
        assert!(hit("test.nth").is_ok());
        remove("test.nth");
    }

    #[test]
    fn a_spec_string_parses_hit_numbers_and_refuses_bad_ones() {
        assert_eq!(
            parse_spec("a=terminate@2;b=disk-full@3").unwrap(),
            vec![
                ("a".to_string(), Action::TerminateAt(2)),
                (
                    "b".to_string(),
                    Action::ErrorAt(io::ErrorKind::StorageFull, 3)
                ),
            ]
        );
        for bad in ["a=terminate@0", "a=terminate@x", "a=terminate@"] {
            assert!(parse_spec(bad).is_err(), "{bad}");
        }
    }
}
