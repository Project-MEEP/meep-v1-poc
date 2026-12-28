//! Meep's web layer (spec 002 foundation). No screens yet; specs 010 and 001 add them.
#![forbid(unsafe_code)]

pub mod address;
pub mod guard;
pub mod headers;
pub mod i18n;
pub mod launch_file;
pub mod opener;
pub mod random;
pub mod refusal;
pub mod server;
pub mod store_dir;
