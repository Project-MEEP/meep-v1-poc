//! The record envelope (spec 002 T060; FR-006, FR-007, R9): the standard outer wrapper every
//! record carries. data-model.md records.id, records.address, records.provenance,
//! records.authority, records.created_at and records.updated_at; the account ID is
//! store_header.account_id. `ports` re-exports these types, so features keep using
//! `meep_core::ports::Envelope`.

use crate::address::Address;
use crate::ids::{AccountId, RecordId};
use time::OffsetDateTime;

/// The text of `records.authority` on every record: Meep claims no authority over the content
/// (FR-006).
pub const AUTHORITY: &str = "none";

/// Where a record came from (data-model.md records.provenance, PLAN-24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
    Entered,
    Imported,
    Restored,
}

impl Provenance {
    /// Every provenance, in data-model.md's order.
    pub const ALL: [Provenance; 3] = [
        Provenance::Entered,
        Provenance::Imported,
        Provenance::Restored,
    ];

    /// The text kept in `records.provenance`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Provenance::Entered => "entered",
            Provenance::Imported => "imported",
            Provenance::Restored => "restored",
        }
    }

    /// The provenance kept as `text` in `records.provenance`, or `None` for any other text. The
    /// match is exact, since the store writes only `as_str`'s text.
    pub fn from_stored(text: &str) -> Option<Provenance> {
        Provenance::ALL.into_iter().find(|p| p.as_str() == text)
    }
}

/// The standard outer wrapper of every record (FR-006). Meep claims no authority over the
/// content, so `authority` is always `none`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub id: RecordId,
    pub account_id: AccountId,
    pub address: Address,
    pub provenance: Provenance,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl Envelope {
    /// The statement that Meep claims no authority over the record (FR-006): always `none`.
    pub fn authority(&self) -> &'static str {
        AUTHORITY
    }
}
