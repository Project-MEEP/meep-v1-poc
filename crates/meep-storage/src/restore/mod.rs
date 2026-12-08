//! Restoring an owner backup (spec 002 T093, T095, T096, T097; WDP-7c Revisions 5 to 6). This wave
//! part (7c2b1) holds what every later part stands on:
//! - `fs`: the file-system port, with the product adapter over `meep-durable` (the persistence
//!   model, its second adapter, lives with the tests);
//! - `record`: the one record of a restore's state, in generations;
//! - `observe` and `route`: what a start sees, and the pure decision table that says what it means;
//! - `at_start`: the restore's part of every start, wired into `startup::start`;
//! - `leftover`: the owner action that removes an empty leftover restore folder (item 5).
//!
//! These are public so the integration tests and the model check can drive them over the model;
//! the shell calls only `startup::start`, and from 7c2b2 the restore calls.

pub mod at_start;
pub mod fs;
pub mod leftover;
pub mod observe;
pub mod record;
pub mod route;
