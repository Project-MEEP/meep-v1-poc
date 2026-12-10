//! Restoring an owner backup (spec 002 T093, T095, T096, T097; WDP-7c Revisions 5 to 6). This wave
//! part (7c2b1) holds what every later part stands on:
//! - `fs`: the file-system port, with the product adapter over `meep-durable` (the persistence
//!   model, its second adapter, lives with the tests);
//! - `record`: the one record of a restore's state, in generations;
//! - `observe` and `route`: what a start sees, and the pure decision table that says what it means;
//! - `at_start`: the restore's part of every start, wired into `startup::start`;
//! - `leftover`: the owner action that removes an empty leftover restore folder (item 5).
//!
//! 7c2b2 adds the prepare half (T093, T097; D154 a, D155 a, D165, D168; R7 for XDL11):
//! - `prepare`: `restore_prepare`, P1 to P6, over ports, so the model check runs it; `Prepared`, which
//!   holds the new recovery key and rolls back on `cancel` or `Drop`;
//! - `stage`: prepare's database work, the product adapter of its `PrepareStore` port;
//! - `rollback`: undoing the prepare half, in the call, on cancel and at the next start;
//! - `confirm`: D165's type-back of the new recovery key;
//! - `space`: D168's free-space margin and its port.
//!
//! 7c2b3 adds commit and the rest of start recovery (T093, T095, T097; D160, D161 S2, D190):
//! - `commit`: `restore_commit`, the swap C0 to C2, the safety copy's verify, Committed, F-s1 to F-s3
//!   and Done, and the roll forward a start runs from a Committed record;
//! - `safety`: the safety copy's verify, opened `immutable=1` (Q3, M13), and its port;
//! - `sweep`: M6b, keychain entries no kept store uses, removed at a later start (D190);
//! - `restored_keys`: the list of store ids a restore here made or replaced, the only ones the sweep may
//!   remove (D198).
//!
//! A damaged live store can be restored over (D197): the earlier store's files, its pending write-ahead
//! log included, are kept byte for byte, and the record and the kept folder say whether the copy also
//! verified.
//!
//! These are public so the integration tests and the model check can drive them over the model;
//! the shell calls only `startup::start`, and from 7c2b3 the restore calls (prepare is reachable
//! only from tests until commit exists).

pub mod at_start;
pub mod commit;
pub mod confirm;
pub mod fs;
pub mod leftover;
pub mod observe;
pub mod prepare;
pub mod record;
pub mod restored_keys;
pub mod rollback;
pub mod route;
pub mod safety;
pub mod space;
mod stage;
pub mod sweep;

pub use commit::{Restored, restore_commit};
pub use prepare::{Cancelled, Prepared, RestoreRefusal, restore_prepare};
