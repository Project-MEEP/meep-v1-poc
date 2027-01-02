//! The entries of a filter as a CSV or a Markdown file (spec 010 FR-047, FR-049, FR-050). It stands behind the guard
//! as the page does, so no other site can ask for it.
//!
//! **No half file.** The file is made whole before its first byte is sent. A log that cannot be read to its end gives
//! the page with its sentence, and no file. The answer says how long it is, so a browser knows when a part is missing.
//!
//! **Memory.** The size of the log bounds the file (data-model.md, "The files"), and one file exists at a time.

use super::{
    Asked, Source, answer, asked_by, count_text, everything_in, left_out_text, word_for, words_for,
};
use crate::ui::form::FormKeys;
use crate::ui::store::ask_in_turn;
use crate::ui::text::text;
use axum::body::{Body, Bytes};
use axum::extract::{RawQuery, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use meep_core::log::{
    CodeChoice, FileKind, Filter, LogQuery, MARKDOWN_COLUMNS, csv_head, markdown_head,
};
use meep_core::messages::MessageId;
use meep_core::time_text;
use meep_storage::diagnostic::WholeList;
use std::sync::Arc;
use tokio::sync::OwnedSemaphorePermit;

/// What stands between two choices where the filter is told in words. The one thing in the files, and in the
/// text of the print view, that is not among the texts the owner confirmed (Proposed).
const BETWEEN_CHOICES: &str = ", ";

pub(super) async fn csv(
    State(source): State<Source>,
    keys: FormKeys,
    RawQuery(query): RawQuery,
) -> Result<Response, StatusCode> {
    source.file(FileKind::Csv, &keys, asked_by(query)).await
}

pub(super) async fn markdown(
    State(source): State<Source>,
    keys: FormKeys,
    RawQuery(query): RawQuery,
) -> Result<Response, StatusCode> {
    let asked = asked_by(query);
    source.file(FileKind::Markdown, &keys, asked).await
}

impl Source {
    /// The file, or the page that says why there is none.
    async fn file(
        self,
        kind: FileKind,
        keys: &FormKeys,
        asked: Asked,
    ) -> Result<Response, StatusCode> {
        // A file holds every entry, so the place of a page in the log says nothing here.
        let Ok(LogQuery { filter, before: _ }) = asked else {
            return self.page(keys, asked).await;
        };
        // The semaphore is never closed; if it were, nobody would get a place.
        let place = self
            .files
            .acquire_owned()
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let (records, clock) = (self.records, Arc::clone(&self.clock));
        // The place goes along, so a file that is made for nobody keeps it too.
        let (place, now, found) = ask_in_turn(self.turn, move || {
            let now = clock.now();
            let found = records
                .diagnostics()
                .list(&filter, |rows: &mut String, row| kind.add_row(rows, row));
            (place, now, found)
        })
        .await?;
        match found {
            Ok(list) => {
                let (date, time) = time_text::in_utc(now);
                let text = whole_text(kind, &format!("{date} {time}"), filter, list)
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                let file = Held {
                    text,
                    _place: place,
                };
                Ok(attachment(kind, &kind.name(now), file))
            }
            Err(why) => answer(keys, asked, Err(why), self.clock.as_ref()),
        }
    }
}

/// A file on its way to the browser. Its place is free again when the last byte is sent or the connection is gone.
struct Held {
    text: String,
    _place: OwnedSemaphorePermit,
}

impl AsRef<[u8]> for Held {
    fn as_ref(&self) -> &[u8] {
        self.text.as_bytes()
    }
}

/// `headers.rs` adds `no-store` and `nosniff`, as to every answer.
fn attachment(kind: FileKind, name: &str, file: Held) -> Response {
    let media_type = match kind {
        FileKind::Csv => "text/csv; charset=utf-8; header=present",
        FileKind::Markdown => "text/markdown; charset=utf-8",
    };
    let headers = [
        (header::CONTENT_TYPE, media_type.to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
    ];
    (headers, Body::from(Bytes::from_owner(file))).into_response()
}

/// `made` is the date and the time in UTC. The head goes in front of the rows in their own memory, so no second copy
/// of them is made.
fn whole_text(
    kind: FileKind,
    made: &str,
    filter: Filter,
    list: WholeList<String>,
) -> askama::Result<String> {
    let head = match kind {
        FileKind::Csv => csv_head(),
        FileKind::Markdown => markdown_before_rows(made, filter, &list)?,
    };
    let mut text = list.rows;
    text.insert_str(0, &head);
    Ok(text)
}

/// The title, what the file is of, and the head of the table. A CSV file is a table and nothing else.
fn markdown_before_rows(
    made: &str,
    filter: Filter,
    list: &WholeList<String>,
) -> askama::Result<String> {
    let title = text(MessageId::LogTitle, Vec::new())?;
    Ok(markdown_head(
        &title,
        &lines_above(made, filter, list)?,
        &columns()?,
    ))
}

/// The sentences above the table, in the Markdown file and in the print view.
pub(super) fn lines_above<T>(
    made: &str,
    filter: Filter,
    list: &WholeList<T>,
) -> askama::Result<Vec<String>> {
    let about = [
        text(MessageId::LogMadeAt, vec![("time", made.to_owned())])?,
        text(
            MessageId::LogMadeFilter,
            vec![("filter", filter_in_words(filter)?)],
        )?,
        count_text(list.matching, list.total)?,
    ];
    let mut lines = vec![about.join(" ")];
    if list.left_out > 0 {
        lines.push(left_out_text(list.left_out)?);
    }
    lines.push(text(MessageId::LogAliasNote, Vec::new())?);
    Ok(lines)
}

pub(super) fn columns() -> askama::Result<[String; MARKDOWN_COLUMNS]> {
    let name = |id| text(id, Vec::new());
    Ok([
        name(MessageId::LogColumnNumber)?,
        name(MessageId::LogColumnTimeUtc)?,
        name(MessageId::LogColumnSeverity)?,
        name(MessageId::LogColumnCode)?,
        name(MessageId::LogColumnArea)?,
        name(MessageId::LogColumnRecord)?,
        name(MessageId::LogColumnDetails)?,
    ])
}

/// The choices as the lists of the filter name them, in their order on the page.
fn filter_in_words(filter: Filter) -> askama::Result<String> {
    let Filter {
        severity,
        code,
        time,
    } = filter;
    let code = code.map(|chosen| match chosen {
        CodeChoice::Area(area) => everything_in(area),
        CodeChoice::Code(code) => Ok(code.as_str().to_owned()),
    });
    let choices: Vec<String> = [severity.map(word_for), code, time.map(words_for)]
        .into_iter()
        .flatten()
        .collect::<askama::Result<_>>()?;
    if choices.is_empty() {
        return text(MessageId::LogFilterAny, Vec::new());
    }
    Ok(choices.join(BETWEEN_CHOICES))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Semaphore;

    const MADE: &str = "2027-01-01 14:05:09";

    /// The file of `query` whose only row is `rows`. The marks that isolate a value from the text around it
    /// (SEC-05 item 5) are taken out, so that the rest can be compared as it is seen.
    fn markdown_of(query: &str, left_out: u64, rows: &str) -> String {
        let list = WholeList {
            rows: rows.to_owned(),
            matching: 3,
            total: 214,
            left_out,
        };
        let filter = LogQuery::read(query).unwrap().filter;
        let whole = whole_text(FileKind::Markdown, MADE, filter, list).unwrap();
        whole.replace(['\u{2068}', '\u{2069}'], "")
    }

    /// The sample that the owner confirmed on 2027-01-01, up to its first row.
    #[test]
    fn a_markdown_file_begins_as_the_confirmed_sample_does() {
        assert_eq!(
            markdown_of("", 0, "| a row |\n"),
            "# Technical log\n\n\
             Made on 2027-01-01 14:05:09 (UTC). Filter: All. Entries that match: 3 of 214.\n\
             A record alias, such as K7XB-9PMD, stands for one of your records. Only Meep can say which.\n\n\
             | No. | Time (UTC) | Severity | Code | Area | Record | Details |\n\
             |---|---|---|---|---|---|---|\n\
             | a row |\n"
        );
    }

    /// (Breaks: one choice left out; the entries that could not be read not mentioned.)
    #[test]
    fn the_lines_above_the_table_say_time_filter_count_and_what_is_left_out() {
        for (query, words) in [
            ("severity=error", "Error"),
            (
                "severity=error&code=backup&time=week",
                "Error, Everything in backup, Last 7 days",
            ),
            (
                "code=E-BACKUP-FAILED&time=day",
                "E-BACKUP-FAILED, Last 24 hours",
            ),
        ] {
            let file = markdown_of(query, 2, "");
            let line = format!(
                "\nMade on 2027-01-01 14:05:09 (UTC). Filter: {words}. Entries that match: 3 of 214.\n\
                 Entries that could not be read: 2. "
            );
            assert!(file.contains(&line), "{file}");
        }
        assert!(!markdown_of("", 0, "").contains("could not be read"));
    }

    #[test]
    fn a_csv_file_is_its_header_line_and_the_rows() {
        let list = WholeList {
            rows: "1,a\r\n".to_owned(),
            left_out: 2,
            ..WholeList::default()
        };
        let whole = whole_text(FileKind::Csv, MADE, Filter::default(), list).unwrap();
        assert_eq!(whole, csv_head() + "1,a\r\n");
    }

    /// (Break: the place goes back when the answer is made, so files that nobody reads pile up in memory.)
    #[test]
    fn a_file_keeps_its_place_until_the_last_of_it_is_gone() {
        let files = Arc::new(Semaphore::new(1));
        let file = Held {
            text: "a file".to_owned(),
            _place: Arc::clone(&files).try_acquire_owned().unwrap(),
        };
        let sending = Bytes::from_owner(file);
        let rest = sending.slice(2..);
        drop(sending);
        assert_eq!(files.available_permits(), 0);
        assert_eq!(&rest[..], b"file");
        drop(rest);
        assert_eq!(files.available_permits(), 1);
    }
}
