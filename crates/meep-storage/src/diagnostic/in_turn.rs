//! A lock that goes by turns (spec 010 FR-045). `std::sync::Mutex` promises no order: a thread that lets go and
//! locks again at once can come before one that has waited all the while. A page of the log locks once for each part
//! that it reads, so an entry could wait for all of them.

use std::sync::{Mutex, MutexGuard};

pub(super) struct InTurn<T> {
    /// Held by the one that comes next, only while it waits for `value`.
    next: Mutex<()>,
    value: Mutex<T>,
}

impl<T> InTurn<T> {
    pub(super) fn new(value: T) -> InTurn<T> {
        InTurn {
            next: Mutex::new(()),
            value: Mutex::new(value),
        }
    }

    /// The value, after whoever is next already. `None` after a panic of one that held it: ERR-01, a poisoned lock
    /// is not entered.
    pub(super) fn lock(&self) -> Option<MutexGuard<'_, T>> {
        let _next = self.next.lock().ok()?;
        self.value.lock().ok()
    }

    pub(super) fn is_poisoned(&self) -> bool {
        self.value.is_poisoned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (Break: `lock` without `next`. Then the order is left to chance.)
    #[test]
    fn who_waits_comes_before_who_locks_again() {
        let order = InTurn::new(Vec::new());
        let held = order.lock().unwrap();
        std::thread::scope(|threads| {
            threads.spawn(|| order.lock().unwrap().push("waited"));
            while order.next.try_lock().is_ok() {
                std::thread::yield_now();
            }
            drop(held);
            order.lock().unwrap().push("again");
        });
        assert_eq!(*order.lock().unwrap(), ["waited", "again"]);
    }
}
