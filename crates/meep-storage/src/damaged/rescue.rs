//! T105, FR-030. A damaged session as the source of a rescue backup: the records that read, what does not,
//! and the old history, all from the private working copy (FR-045). It offers no write, and it says it was
//! opened because of damage, so the ordinary backup writer refuses it (FR-028).
use super::classify::copy_result;
use super::old_history;
use super::session::Session;
use crate::records;
use meep_core::{
    address::Address,
    change_log::ChainHash,
    clock::Clock,
    errors::{Cause, Error},
    fragment::{LogHead, Snapshot},
    ids::{AccountId, RecordId},
    ports::{Envelope, Record},
    rescue::{OldHistory, RescueSource, Unread, UnreadReason},
};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicU64;
use time::OffsetDateTime;

/// What can be rescued of a damaged store, fixed when it is taken. Contents are read as they are asked for.
pub struct DamagedSnapshot<'a> {
    session: &'a Session,
    as_of: OffsetDateTime,
    account_id: AccountId,
    envelopes: Vec<Envelope>,
    unread: Vec<Unread>,
    warnings: Vec<(RecordId, &'static str)>,
    old_history: OldHistory,
}

impl Session {
    /// Read every record once more and give what can be rescued. The session holds the store's lock, so what
    /// it shows is the store as of now. An error means the working copy could not be used, never that a
    /// record is damaged: those are in `unread`.
    pub fn rescue_source(&self, clock: &dyn Clock) -> Result<DamagedSnapshot<'_>, Error> {
        let as_of = clock.now();
        // First: a record that fails now moves to the session's unreadable ones.
        let envelopes = self.list(None)?;
        let header = self.open_copy().and_then(|copy| copy.header());
        let account_id = copy_result(header)?
            .ok_or(Error::StoreFailed { cause: Cause::None })?
            .account_id;
        Ok(DamagedSnapshot {
            session: self,
            as_of,
            account_id,
            envelopes,
            unread: self.unread(account_id)?,
            warnings: self.warnings(),
            old_history: old_history::read(|| self.open_copy())?,
        })
    }

    fn unread(&self, account_id: AccountId) -> Result<Vec<Unread>, Error> {
        let mut addresses = self.addresses(account_id)?;
        let mut unread: Vec<Unread> = self
            .unreadable()
            .into_iter()
            .map(|id| Unread {
                record_id: Some(id),
                address: addresses.remove(&id),
                reason: UnreadReason::Unreadable,
            })
            .collect();
        let nameless = |reason| Unread {
            record_id: None,
            address: None,
            reason,
        };
        unread.extend((0..self.missing()).map(|_| nameless(UnreadReason::Missing)));
        if self.failed_check() {
            unread.push(nameless(UnreadReason::DamagedPart));
        }
        Ok(unread)
    }

    /// Where the rows say they belong, for as many as still say it: a record whose content is damaged can
    /// often still be named to the owner.
    fn addresses(&self, account_id: AccountId) -> Result<BTreeMap<RecordId, Address>, Error> {
        let rows = copy_result(self.open_copy())?.map(|copy| {
            let uncounted = AtomicU64::new(0);
            records::list_in(account_id, copy.conn(), None, &uncounted)
        });
        Ok(rows
            .into_iter()
            .flatten()
            .map(|e| (e.id, e.address))
            .collect())
    }
}

impl Snapshot for DamagedSnapshot<'_> {
    fn as_of(&self) -> OffsetDateTime {
        self.as_of
    }

    fn list(&self, address_prefix: Option<&str>) -> Vec<Envelope> {
        self.envelopes
            .iter()
            .filter(|e| address_prefix.is_none_or(|p| e.address.has_prefix(p)))
            .cloned()
            .collect()
    }

    fn read(&self, id: RecordId) -> Result<Record, Error> {
        self.session.read(id)
    }

    fn account_id(&self) -> AccountId {
        self.account_id
    }

    /// None: this history is not vouched for, so no head of it is claimed.
    fn log_head(&self) -> Option<LogHead> {
        None
    }

    /// An error, never "no entry": this history cannot be compared with another.
    fn log_hash_at(&self, _: u64) -> Result<Option<ChainHash>, Error> {
        Err(Error::StoreFailed { cause: Cause::None })
    }

    fn left_out(&self) -> u64 {
        let named = |u: &&Unread| u.reason != UnreadReason::DamagedPart;
        u64::try_from(self.unread.iter().filter(named).count()).unwrap_or(u64::MAX)
    }

    fn opened_read_only_for_damage(&self) -> bool {
        true
    }

    /// None: a record without its key is damage here (D152 B), so it is unread, not destroyed on purpose.
    fn key_destroyed(&self) -> &[RecordId] {
        &[]
    }
}

impl RescueSource for DamagedSnapshot<'_> {
    fn unread(&self) -> &[Unread] {
        &self.unread
    }

    fn warnings(&self) -> &[(RecordId, &'static str)] {
        &self.warnings
    }

    fn old_history(&self) -> &OldHistory {
        &self.old_history
    }
}
