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
//! These are public so the integration tests and the model check can drive them over the model;
//! the shell calls only `startup::start`, and from 7c2b3 the restore calls (prepare is reachable
//! only from tests until commit exists).

pub mod at_start;
pub mod confirm;
pub mod fs;
pub mod leftover;
pub mod observe;
pub mod prepare;
pub mod record;
pub mod rollback;
pub mod route;
pub mod space;
mod stage;

pub use prepare::{Cancelled, Prepared, RestoreRefusal, restore_prepare};
