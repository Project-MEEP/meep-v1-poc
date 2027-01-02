//! One pass over the log for one page of it (spec 010 FR-045), newest first. `LogFile::read_on` hands it the rows
//! in parts, and other uses of the log come in between two parts.

use super::{LogPage, NUMBER_COLUMN, Numbered, PAGE_ENTRIES, numbered_entry};
use meep_core::log::{DiagnosticEvent, LogQuery, LogRow};
use rusqlite::Row;
use std::collections::VecDeque;
use time::OffsetDateTime;

pub(super) struct Scan<'q> {
    pub(super) query: &'q LogQuery,
    /// The log that it reads, as `LogFile::renewals` counts them. Nothing read from one log fits another.
    pub(super) log: u64,
    /// The highest number that the next row can have. An entry that arrives meanwhile has a higher one.
    pub(super) next: i64,
    pub(super) page: LogPage,
    /// One time for the whole pass, so that the filter by time keeps the same span in every part.
    now: OffsetDateTime,
    /// The last entries that the filter keeps and the page begins after, at most `PAGE_ENTRIES`.
    passed: VecDeque<Numbered>,
}

impl<'q> Scan<'q> {
    pub(super) fn new(query: &'q LogQuery, log: u64, now: OffsetDateTime) -> Scan<'q> {
        Scan {
            query,
            log,
            next: i64::MAX,
            page: LogPage::default(),
            now,
            passed: VecDeque::new(),
        }
    }

    /// Takes the next row, which is older than every row before it.
    pub(super) fn take(&mut self, row: &Row<'_>) -> rusqlite::Result<()> {
        let number: i64 = row.get(NUMBER_COLUMN)?;
        self.next = number.saturating_sub(1);
        match numbered_entry(row) {
            Some(found) => self.count(found),
            None => self.page.left_out += 1,
        }
        Ok(())
    }

    fn count(&mut self, found: Numbered) {
        let (number, at, _, entry) = &found;
        self.page.total += 1;
        let DiagnosticEvent::Error(code) = entry.event();
        self.page.codes.insert(code);
        if !self.query.filter.keeps(entry, *at, self.now) {
            return;
        }
        self.page.matching += 1;
        if self.query.before.is_some_and(|before| *number >= before) {
            self.pass(found);
        } else if self.page.rows.len() < PAGE_ENTRIES {
            self.page.rows.push(shown(&found));
        } else {
            self.page.has_older = true;
        }
    }

    fn pass(&mut self, found: Numbered) {
        if self.passed.len() == PAGE_ENTRIES {
            self.passed.pop_front();
        }
        self.passed.push_back(found);
    }

    /// The page, after the last part. Where nothing is left that is old enough, because the log has dropped its
    /// oldest entries since the address was made, it is the oldest page that there is.
    pub(super) fn into_page(self) -> LogPage {
        let mut page = self.page;
        if page.rows.is_empty() {
            page.rows = self.passed.iter().map(shown).collect();
        }
        page
    }
}

fn shown((number, at, from_boot_log, entry): &Numbered) -> LogRow {
    LogRow::of(*number, *at, *from_boot_log, entry)
}
