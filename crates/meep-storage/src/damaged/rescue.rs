//! T105, FR-030. A damaged session as the source of a rescue backup: the records that read, what does not,
//! and the old history, all from the private working copy (FR-045). It offers no write, and it says it was
//! opened because of damage, so the ordinary backup writer refuses it (FR-028).
use super::classify::copy_result;
use super::old_history;
use super::session::Session;
use crate::log_store::store_failed;
use crate::sql;
use crate::store::FORMAT_VERSION_WITH_OLD_LOG;
use meep_core::{
    address::Address,
    change_log::ChainHash,
    clock::Clock,
    errors::{Cause, Error},
    fragment::{LogHead, Snapshot},
    ids::{AccountId, RecordId},
    log::{DiagnosticEvent, Entry},
    ports::{Envelope, Record},
    rescue::{
        KeptArchive, Missing, OLD_HISTORY_LIMIT, OldHistory, RescueSource, Unread, UnreadRecord,
    },
};
use std::collections::BTreeMap;
use time::OffsetDateTime;

/// What can be rescued of a damaged store, fixed when it is taken. Contents are read as they are asked for.
pub struct DamagedSnapshot<'a> {
    session: &'a Session,
    clock: &'a dyn Clock,
    as_of: OffsetDateTime,
    account_id: AccountId,
    envelopes: Vec<Envelope>,
    unread: Unread,
    warnings: Vec<(RecordId, &'static str)>,
    old_history: OldHistory,
}

/// Where each row says it belongs, walked from both ends, so a damaged page hides only its own rows. The
/// address needs no key, so a record that lost its key is still named.
const ADDRESSES: &str = "SELECT id, address FROM records NOT INDEXED ORDER BY rowid";
const ADDRESSES_BACKWARD: &str = "SELECT id, address FROM records NOT INDEXED ORDER BY rowid DESC";

impl Session {
    /// Read every record once more and give what can be rescued. The session holds the store's lock, so what
    /// it shows is the store as of now. An error means the working copy could not be used, never that a
    /// record is damaged: those are in `unread`.
    pub fn rescue_source<'a>(&'a self, clock: &'a dyn Clock) -> Result<DamagedSnapshot<'a>, Error> {
        self.noted_source(clock, OLD_HISTORY_LIMIT)
    }

    /// `rescue_source` with another limit for the old history, so no test needs a gigabyte (FOUND-07: only
    /// with `failpoints`).
    #[cfg(feature = "failpoints")]
    pub fn rescue_source_within<'a>(
        &'a self,
        clock: &'a dyn Clock,
        history_limit: u64,
    ) -> Result<DamagedSnapshot<'a>, Error> {
        self.noted_source(clock, history_limit)
    }

    /// A rescue that cannot begin is a failed action: one line (contracts/logging.md, "Failed actions").
    fn noted_source<'a>(
        &'a self,
        clock: &'a dyn Clock,
        history_limit: u64,
    ) -> Result<DamagedSnapshot<'a>, Error> {
        self.source_within(clock, history_limit)
            .inspect_err(|error| self.note(error.into(), clock))
    }

    fn source_within<'a>(
        &'a self,
        clock: &'a dyn Clock,
        history_limit: u64,
    ) -> Result<DamagedSnapshot<'a>, Error> {
        let as_of = clock.now();
        // Before `unread` and `warnings`: a record that fails now moves to the session's unreadable ones.
        let envelopes = self.list(None)?;
        let header = self.open_copy().and_then(|copy| copy.header());
        let header = copy_result(header)?.ok_or(Error::StoreFailed { cause: Cause::None })?;
        let has_archive = header.format_version >= FORMAT_VERSION_WITH_OLD_LOG;
        Ok(DamagedSnapshot {
            session: self,
            clock,
            as_of,
            account_id: header.account_id,
            envelopes,
            unread: self.unread()?,
            warnings: self.warnings(),
            old_history: old_history::read(|| self.open_copy(), has_archive, history_limit)?,
        })
    }

    fn unread(&self) -> Result<Unread, Error> {
        let unreadable = self.unreadable();
        let mut addresses = if unreadable.is_empty() {
            BTreeMap::new()
        } else {
            self.addresses()?
        };
        let records = unreadable
            .into_iter()
            .map(|id| UnreadRecord {
                record_id: id,
                address: addresses.remove(&id),
            })
            .collect();
        Ok(Unread {
            records,
            missing: self.missing(),
            damaged_part: self.failed_check(),
        })
    }

    /// The addresses of as many rows as still say one.
    fn addresses(&self) -> Result<BTreeMap<RecordId, Address>, Error> {
        let mut addresses = BTreeMap::new();
        for statement in [ADDRESSES, ADDRESSES_BACKWARD] {
            // A fresh connection each time: a failed page can spoil later reads on the same one.
            let Some(copy) = copy_result(self.open_copy())? else {
                continue;
            };
            let walked = sql::query_rows(copy.conn(), statement, [], |row| {
                let text =
                    |column: usize| row.get_ref(column).map(|v| v.as_str().unwrap_or_default());
                let (id, address) = (text(0)?.parse::<RecordId>(), Address::parse(text(1)?));
                if let (Ok(id), Ok(address)) = (id, address) {
                    addresses.insert(id, address);
                }
                Ok(())
            });
            // What was read before a damaged page is kept; a failure of the machine is an error.
            copy_result(walked.map_err(|e| store_failed(&e)))?;
        }
        Ok(addresses)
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
        let missing = match self.unread.missing {
            Missing::Counted(count) => count,
            Missing::NotChecked => 0,
        };
        let unread = u64::try_from(self.unread.records.len()).unwrap_or(u64::MAX);
        unread.saturating_add(missing)
    }

    fn opened_read_only_for_damage(&self) -> bool {
        true
    }

    /// None: a record without its key is damage here (D152 B), so it is unread, not destroyed on purpose.
    fn key_destroyed(&self) -> &[RecordId] {
        &[]
    }

    /// An error, never "none": `old_history` has it.
    fn old_archive(&self, _: u64) -> Result<Option<KeptArchive>, Error> {
        Err(Error::StoreFailed { cause: Cause::None })
    }

    fn note(&self, entry: Entry) {
        let DiagnosticEvent::Error(code) = entry.event();
        self.session.note(code, self.clock);
    }
}

impl RescueSource for DamagedSnapshot<'_> {
    fn unread(&self) -> &Unread {
        &self.unread
    }

    fn warnings(&self) -> &[(RecordId, &'static str)] {
        &self.warnings
    }

    fn old_history(&self) -> &OldHistory {
        &self.old_history
    }
}
