//! Is a folder private on Windows? This crate makes a folder that is closed from its first moment, holds a
//! folder open, and judges who may use it from the access list Windows keeps for it (FR-052, FOUND-11).
//!
//! `meep-durable` uses this for startup and the damaged-store working copy.
//!
//! The rule, judged through one open handle:
//! - the owner is this user, SYSTEM or Administrators;
//! - there is an access list (a missing one lets everybody in);
//! - every entry that lets somebody in, also an inherited, conditional or children-only one, is for this user,
//!   SYSTEM, Administrators, OWNER RIGHTS or, children-only, CREATOR OWNER, whatever right it gives;
//! - an entry that shuts somebody out never makes a folder good;
//! - an entry of any other type, and anything that cannot be read to its last byte, refuses the folder.
//!
//! A folder that fails is refused and left as it was found. The refusals name no account and no path.
//!
//! **For the caller:** the folders above are not looked at here, nor is a `..` or a network path refused. This
//! process must not act for another user (impersonate): the user is the process's own.
//!
//! **Unsafe code (VZ-03).** This is the one crate that may have any, and only in the private module
//! `system_calls`: four calls into Windows, one per block. All bytes that come back are read by safe code.
//!
//! **Other systems.** Every module is compiled for Windows only, so elsewhere the crate is empty; the parts
//! that only read bytes are compiled for tests too, so those tests run on every system.
#![deny(unsafe_code)]
#![cfg_attr(test, allow(clippy::indexing_slicing, clippy::arithmetic_side_effects))]

#[cfg(any(windows, test))]
mod account;
#[cfg(any(windows, test))]
mod descriptor;
#[cfg(windows)]
mod folder;
#[cfg(any(windows, test))]
mod judge;
#[cfg(any(windows, test))]
mod new_folder;
#[cfg(test)]
#[cfg(windows)]
mod real_folders;
#[cfg(any(windows, test))]
mod refusal;
#[cfg(test)]
mod sample;
#[cfg(windows)]
mod system;
#[cfg(windows)]
#[allow(unsafe_code)]
mod system_calls;

#[cfg(windows)]
pub use folder::{PrivateFolder, judge_open_file};
#[cfg(any(windows, test))]
pub use refusal::Refusal;
