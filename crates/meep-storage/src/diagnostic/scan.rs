//! One pass over the log (spec 010 FR-045, FR-047), newest first, for one page of it or for a list of every entry.
//! `LogFile::read_on` hands it the rows in parts, and other uses of the log come in between two parts.

use super::{LogPage, NUMBER_COLUMN, Numbered, PAGE_ENTRIES, WholeList, numbered_entry};
use meep_core::log::{DiagnosticCode, DiagnosticEvent, Filter, LogRow};
use rusqlite::Row;
use std::collections::{BTreeSet, VecDeque};
use time::OffsetDateTime;

/// What a pass does with the entries that the filter keeps.
pub(super) trait Keep {
    /// Takes the next one, which is older than every one before it.
    fn keep(&mut self, found: Numbered);
    /// The pass begins again in a new log, so nothing of the old one stays.
    fn forget(&mut self);
}

/// What the filter found in the whole log.
#[derive(Default)]
pub(super) struct Counts {
    matching: u64,
    pub(super) total: u64,
    left_out: u64,
    codes: BTreeSet<DiagnosticCode>,
}

pub(super) struct Scan<K> {
    filter: Filter,
    /// The log that it reads, as `LogFile::renewals` counts them. Nothing read from one log fits another.
    pub(super) log: u64,
    /// The highest number that the next row can have. An entry that arrives meanwhile has a higher one.
    pub(super) next: i64,
    /// One time for the whole pass, so that the filter by time keeps the same span in every part.
    now: OffsetDateTime,
    pub(super) counts: Counts,
    kept: K,
}

impl<K: Keep> Scan<K> {
    pub(super) fn new(filter: Filter, kept: K, log: u64, now: OffsetDateTime) -> Scan<K> {
        Scan {
            filter,
            log,
            next: i64::MAX,
            now,
            counts: Counts::default(),
            kept,
        }
    }

    pub(super) fn begin_again(&mut self, log: u64, now: OffsetDateTime) {
        self.log = log;
        self.next = i64::MAX;
        self.now = now;
        self.counts = Counts::default();
        self.kept.forget();
    }

    /// Takes the next row, which is older than every row before it.
    pub(super) fn take(&mut self, row: &Row<'_>) -> rusqlite::Result<()> {
        let number: i64 = row.get(NUMBER_COLUMN)?;
        self.next = number.saturating_sub(1);
        match numbered_entry(row) {
            Some(found) => self.count(found),
            None => self.counts.left_out += 1,
        }
        Ok(())
    }

    fn count(&mut self, found: Numbered) {
        let (_, at, _, entry) = &found;
        self.counts.total += 1;
        let DiagnosticEvent::Error(code) = entry.event();
        self.counts.codes.insert(code);
        if self.filter.keeps(entry, *at, self.now) {
            self.counts.matching += 1;
            self.kept.keep(found);
        }
    }

    /// No row so far. When entries are missing too, the log must not pass for an empty one (spec 010 Story 6,
    /// scenario 7).
    pub(super) fn found_nothing(&self) -> bool {
        self.counts.total == 0 && self.counts.left_out == 0
    }
}

/// The entries of one page.
pub(super) struct PageRows {
    /// Only entries with a lower number are on the page.
    before: Option<u64>,
    rows: Vec<LogRow>,
    has_older: bool,
    /// The last entries that the page begins after, at most `PAGE_ENTRIES`.
    passed: VecDeque<Numbered>,
}

impl PageRows {
    pub(super) fn before(before: Option<u64>) -> PageRows {
        PageRows {
            before,
            rows: Vec::new(),
            has_older: false,
            passed: VecDeque::new(),
        }
    }
}

impl Keep for PageRows {
    fn keep(&mut self, found: Numbered) {
        if self.before.is_some_and(|before| found.0 >= before) {
            if self.passed.len() == PAGE_ENTRIES {
                self.passed.pop_front();
            }
            self.passed.push_back(found);
        } else if self.rows.len() < PAGE_ENTRIES {
            self.rows.push(shown(&found));
        } else {
            self.has_older = true;
        }
    }

    fn forget(&mut self) {
        *self = PageRows::before(self.before);
    }
}

impl Scan<PageRows> {
    /// The page, after the last part. Where nothing is left that is old enough, because the log has dropped its
    /// oldest entries since the address was made, it is the oldest page that there is.
    pub(super) fn into_page(self) -> LogPage {
        let Scan { counts, kept, .. } = self;
        let mut rows = kept.rows;
        if rows.is_empty() {
            rows = kept.passed.iter().map(shown).collect();
        }
        LogPage {
            rows,
            has_older: kept.has_older,
            matching: counts.matching,
            total: counts.total,
            left_out: counts.left_out,
            codes: counts.codes,
        }
    }
}

/// Every entry, as `add` writes it down. One row at a time is in memory beside what `add` makes.
pub(super) struct EveryRow<T, F> {
    rows: T,
    add: F,
}

impl<T: Default, F: FnMut(&mut T, &LogRow)> EveryRow<T, F> {
    pub(super) fn with(add: F) -> EveryRow<T, F> {
        EveryRow {
            rows: T::default(),
            add,
        }
    }
}

impl<T: Default, F: FnMut(&mut T, &LogRow)> Keep for EveryRow<T, F> {
    fn keep(&mut self, found: Numbered) {
        (self.add)(&mut self.rows, &shown(&found));
    }

    fn forget(&mut self) {
        self.rows = T::default();
    }
}

impl<T, F> Scan<EveryRow<T, F>> {
    /// The list, after the last part.
    pub(super) fn into_list(self) -> WholeList<T> {
        WholeList {
            rows: self.kept.rows,
            matching: self.counts.matching,
            total: self.counts.total,
            left_out: self.counts.left_out,
        }
    }
}

fn shown((number, at, from_boot_log, entry): &Numbered) -> LogRow {
    LogRow::of(*number, *at, *from_boot_log, entry)
}
