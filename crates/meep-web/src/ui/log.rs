//! The page of the technical log (spec 010 Story 6, FR-045, FR-046, FR-050): one table, newest first, 50
//! entries at a time, with its filter, and the same entries as a file (`file.rs`) or to print (`print.rs`). It only
//! reads. The filter is the query of the address, and what the lists do not hold is refused by `LogQuery` before
//! anything here sees it.

mod file;
mod print;

use super::form::FormKeys;
use super::store::ask_in_turn;
use super::text::{Texts, page, text};
use askama::Template;
use axum::Router;
use axum::extract::{RawQuery, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use meep_core::clock::Clock;
use meep_core::log::{
    Area, CodeChoice, DiagnosticCode, FileKind, Filter, LogQuery, LogRow, TimeSpan, UnknownFilter,
};
use meep_core::messages::{MessageId, Severity};
use meep_core::time_text;
use meep_storage::diagnostic::{LogPage, NoPage};
use meep_storage::records::Records;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tokio::sync::Semaphore;

/// The routes of the page, its files and its print view, for `server::guarded`. `clock` gives the local time of an
/// entry.
pub fn pages(records: Arc<Records>, clock: Arc<dyn Clock>) -> Router {
    Router::new()
        .route("/log", get(show))
        .route("/log.csv", get(file::csv))
        .route("/log.md", get(file::markdown))
        .route("/log-print", get(print::view))
        .route("/print_button.js", get(print::button_script))
        .route("/log.css", get(style))
        .route("/log_print.css", get(print::style))
        .with_state(Source {
            records,
            clock,
            turn: Arc::new(Semaphore::new(1)),
            files: Arc::new(Semaphore::new(1)),
        })
}

#[derive(Clone)]
struct Source {
    records: Arc<Records>,
    clock: Arc<dyn Clock>,
    /// Each page, file and print view goes through the whole log, so one request at a time does.
    turn: Arc<Semaphore>,
    /// A file is whole in memory until it has been sent, so there is one at a time. It is not the turn: a browser
    /// that takes its time over a file must not hold up the page.
    files: Arc<Semaphore>,
}

/// What an address asks for.
type Asked = Result<LogQuery, UnknownFilter>;

fn asked_by(query: Option<String>) -> Asked {
    LogQuery::read(query.as_deref().unwrap_or_default())
}

async fn show(
    State(source): State<Source>,
    keys: FormKeys,
    RawQuery(query): RawQuery,
) -> Result<Response, StatusCode> {
    source.page(&keys, asked_by(query)).await
}

impl Source {
    async fn page(self, keys: &FormKeys, asked: Asked) -> Result<Response, StatusCode> {
        let wanted = asked.unwrap_or_default();
        let records = self.records;
        let found = ask_in_turn(self.turn, move || records.diagnostics().page(&wanted)).await?;
        answer(keys, asked, found, self.clock.as_ref())
    }
}

fn answer(
    keys: &FormKeys,
    asked: Asked,
    found: Result<LogPage, NoPage>,
    clock: &dyn Clock,
) -> Result<Response, StatusCode> {
    let content =
        Content::of(asked, found, clock).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(page(&Page {
        form_token: keys.form_token(),
        page_key: &keys.page_key(),
        content,
    }))
}

async fn style() -> impl IntoResponse {
    style_sheet(include_str!("../../static/log.css"))
}

fn style_sheet(rules: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], rules)
}

#[derive(Template)]
#[template(path = "ui/log.html")]
struct Page<'a> {
    /// For "Close Meep" in the header. The filter never holds it (FOUND-11).
    form_token: &'a str,
    page_key: &'a str,
    content: Content,
}

impl Texts for Page<'_> {}

struct Content {
    /// Sentences above the filter and the table.
    notices: Vec<String>,
    /// Absent when the log has nothing that could be filtered or listed.
    list: Option<List>,
}

impl Content {
    fn of(
        asked: Asked,
        found: Result<LogPage, NoPage>,
        clock: &dyn Clock,
    ) -> askama::Result<Content> {
        let found = match found {
            Ok(found) => found,
            Err(why) => return Ok(Content::saying(vec![text(sentence_for(why), Vec::new())?])),
        };
        let mut notices = Vec::new();
        if asked.is_err() {
            notices.push(text(MessageId::LogFilterUnknown, Vec::new())?);
        }
        if found.left_out > 0 {
            notices.push(left_out_text(found.left_out)?);
        } else if found.total == 0 {
            notices.push(text(MessageId::LogEmpty, Vec::new())?);
        }
        if found.total == 0 {
            return Ok(Content::saying(notices));
        }
        Ok(Content {
            notices,
            list: Some(List::of(asked.unwrap_or_default(), found, clock)?),
        })
    }

    fn saying(notices: Vec<String>) -> Content {
        Content {
            notices,
            list: None,
        }
    }
}

fn left_out_text(entries: u64) -> askama::Result<String> {
    let count = vec![("count", entries.to_string())];
    text(MessageId::LogEntriesLeftOut, count)
}

/// How many entries match, of how many.
fn count_text(matching: u64, total: u64) -> askama::Result<String> {
    let counts = vec![
        ("matching", matching.to_string()),
        ("total", total.to_string()),
    ];
    text(MessageId::LogCount, counts)
}

fn sentence_for(why: NoPage) -> MessageId {
    match why {
        NoPage::NotKept => MessageId::LogNotKept,
        NoPage::MadeByNewerMeep => MessageId::LogTooNew,
        NoPage::NotNow => MessageId::LogUnreadable,
    }
}

/// The filter and the entries it keeps.
struct List {
    severities: Vec<Choice>,
    areas: Vec<AreaChoices>,
    times: Vec<Choice>,
    is_filtered: bool,
    /// How many entries match, of how many.
    count: String,
    /// Empty only when the filter keeps no entry: for an address past the oldest one, storage gives the oldest page.
    rows: Vec<Line>,
    has_alias: bool,
    /// The addresses of the next page, and of the first one when this is not it.
    older: Option<String>,
    newest: Option<String>,
    /// The addresses of the two files and of the print view. They are offered when there is an entry to put in.
    csv: String,
    markdown: String,
    print: String,
}

/// One choice in a list of the filter.
struct Choice {
    value: String,
    text: String,
    chosen: bool,
}

/// The codes of one area, after the choice of the whole area.
struct AreaChoices {
    area: String,
    choices: Vec<Choice>,
}

/// One entry, as text.
struct Line {
    number: u64,
    time: String,
    sign: &'static str,
    severity: String,
    code: &'static str,
    area: String,
    record: String,
    details: String,
}

impl List {
    fn of(asked: LogQuery, found: LogPage, clock: &dyn Clock) -> askama::Result<List> {
        let LogQuery { filter, before } = asked;
        let last = found.rows.last().map(|row| row.number);
        let page_before = |before| address(LogQuery { filter, before });
        Ok(List {
            severities: severity_choices(filter.severity)?,
            areas: area_choices(found.codes, filter.code)?,
            times: time_choices(filter.time)?,
            is_filtered: filter != Filter::default(),
            count: count_text(found.matching, found.total)?,
            has_alias: found.rows.iter().any(|row| row.record_alias.is_some()),
            older: last
                .filter(|_| found.has_older)
                .map(|number| page_before(Some(number))),
            newest: before.map(|_| page_before(None)),
            csv: file_address(FileKind::Csv, filter),
            markdown: file_address(FileKind::Markdown, filter),
            print: format!("log-print{}", question(every_page(filter))),
            rows: found
                .rows
                .iter()
                .map(|row| Line::of(row, clock))
                .collect::<askama::Result<_>>()?,
        })
    }
}

/// Relative, so the random part of this launch's address stands in no page.
fn address(asked: LogQuery) -> String {
    format!("log{}#entries", question(asked))
}

/// The same for a file, which holds the entries of every page.
fn file_address(kind: FileKind, filter: Filter) -> String {
    format!("log.{}{}", kind.extension(), question(every_page(filter)))
}

fn every_page(filter: Filter) -> LogQuery {
    LogQuery {
        filter,
        before: None,
    }
}

fn question(asked: LogQuery) -> String {
    let query = asked.to_string();
    let mark = if query.is_empty() { "" } else { "?" };
    format!("{mark}{query}")
}

fn severity_choices(chosen: Option<Severity>) -> askama::Result<Vec<Choice>> {
    Severity::ALL
        .iter()
        .map(|severity| {
            Ok(Choice {
                value: severity.to_string(),
                text: word_for(*severity)?,
                chosen: chosen == Some(*severity),
            })
        })
        .collect()
}

fn time_choices(chosen: Option<TimeSpan>) -> askama::Result<Vec<Choice>> {
    TimeSpan::ALL
        .iter()
        .map(|span| {
            Ok(Choice {
                value: span.to_string(),
                text: words_for(*span)?,
                chosen: chosen == Some(*span),
            })
        })
        .collect()
}

fn words_for(span: TimeSpan) -> askama::Result<String> {
    let id = match span {
        TimeSpan::Day => MessageId::LogTimeDay,
        TimeSpan::Week => MessageId::LogTimeWeek,
        TimeSpan::Month => MessageId::LogTimeMonth,
    };
    text(id, Vec::new())
}

fn everything_in(area: Area) -> askama::Result<String> {
    text(MessageId::LogFilterArea, vec![("area", area.to_string())])
}

/// What the log holds now, by area. What is chosen is always among it: an address can name a code that has
/// left the log, and a form without it would show "All".
fn area_choices(
    in_the_log: BTreeSet<DiagnosticCode>,
    chosen: Option<CodeChoice>,
) -> askama::Result<Vec<AreaChoices>> {
    let mut areas: BTreeMap<Area, BTreeSet<DiagnosticCode>> = BTreeMap::new();
    for code in in_the_log {
        areas.entry(code.area()).or_default().insert(code);
    }
    match chosen {
        Some(CodeChoice::Area(area)) => {
            areas.entry(area).or_default();
        }
        Some(CodeChoice::Code(code)) => {
            areas.entry(code.area()).or_default().insert(code);
        }
        None => {}
    }
    let choice = |value: CodeChoice, text| Choice {
        value: value.to_string(),
        text,
        chosen: chosen == Some(value),
    };
    areas
        .into_iter()
        .map(|(area, codes)| {
            let mut choices = vec![choice(CodeChoice::Area(area), everything_in(area)?)];
            choices.extend(
                codes
                    .into_iter()
                    .map(|code| choice(CodeChoice::Code(code), code.as_str().to_owned())),
            );
            Ok(AreaChoices {
                area: area.to_string(),
                choices,
            })
        })
        .collect()
}

impl Line {
    fn of(row: &LogRow, clock: &dyn Clock) -> askama::Result<Line> {
        Ok(Line {
            number: row.number,
            time: time_text::on_screen(row.at, clock.offset_at(row.at)),
            sign: sign_for(row.severity),
            severity: word_for(row.severity)?,
            code: row.code.as_str(),
            area: row.code.area().to_string(),
            record: row
                .record_alias
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
            details: row.details_text(),
        })
    }
}

fn word_for(severity: Severity) -> askama::Result<String> {
    let id = match severity {
        Severity::Info => MessageId::LogSeverityInfo,
        Severity::Warning => MessageId::LogSeverityWarning,
        Severity::Error => MessageId::LogSeverityError,
        Severity::Blocking => MessageId::LogSeverityBlocking,
    };
    text(id, Vec::new())
}

/// A shape for each severity, beside its word (FR-004). The status label of spec 010 U2 takes its place.
fn sign_for(severity: Severity) -> &'static str {
    match severity {
        Severity::Info => "●",
        Severity::Warning => "◆",
        Severity::Error => "▲",
        Severity::Blocking => "■",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meep_core::alias::Alias;
    use meep_core::clock::{FixedClock, parse_rfc3339};
    use meep_core::log;

    /// How the form of the filter begins.
    const FILTER: &str = "<form method=\"get\"";

    fn shown(query: &str, found: Result<LogPage, NoPage>) -> String {
        let clock = FixedClock::new(parse_rfc3339("2027-01-01T14:05:00Z").unwrap());
        let page = Page {
            form_token: "the-form-token",
            page_key: "the-page-key",
            content: Content::of(LogQuery::read(query), found, &clock).unwrap(),
        };
        page.render().unwrap()
    }

    fn row(number: u64, severity: Severity) -> LogRow {
        let entry = log::write_code(|entry| entry, DiagnosticCode::LOG_ENTRIES_LOST);
        let at = parse_rfc3339("2026-12-31T19:40:00Z").unwrap();
        LogRow {
            severity,
            ..LogRow::of(number, at, false, &entry)
        }
    }

    fn page_with(rows: Vec<LogRow>) -> LogPage {
        let count = rows.len() as u64;
        LogPage {
            codes: rows.iter().map(|row| row.code).collect(),
            rows,
            matching: count,
            total: count,
            ..LogPage::default()
        }
    }

    fn has(page: &str, id: MessageId) -> bool {
        page.contains(&text(id, Vec::new()).unwrap())
    }

    /// Each state has its own sentence, and no other's. (Break: a log of a newer Meep told as unreadable.)
    #[test]
    fn an_empty_log_no_match_a_log_not_readable_now_one_of_a_newer_meep_and_no_log_have_five_sentences()
     {
        let no_match = LogPage {
            total: 3,
            ..LogPage::default()
        };
        let states = [
            (MessageId::LogEmpty, Ok(LogPage::default())),
            (MessageId::LogNoneMatch, Ok(no_match)),
            (MessageId::LogUnreadable, Err(NoPage::NotNow)),
            (MessageId::LogTooNew, Err(NoPage::MadeByNewerMeep)),
            (MessageId::LogNotKept, Err(NoPage::NotKept)),
        ];
        let sentences = states.each_ref().map(|(id, _)| *id);
        for (id, found) in states {
            let page = shown("severity=info", found);
            for other in sentences {
                assert_eq!(has(&page, other), other == id, "{id:?}, {other:?}");
            }
            assert!(!page.contains("<table"), "{id:?}");
            // Nothing to take along, and no word about files (Story 6, scenarios 7 and 8).
            assert!(!page.contains("log.csv") && !page.contains("log.md"));
            assert!(!page.contains("log-print"), "{id:?}");
            assert!(!has(&page, MessageId::LogFileNotEncrypted), "{id:?}");
            // Only a log with entries has something to choose from.
            let can_filter = id == MessageId::LogNoneMatch;
            assert_eq!(page.contains(FILTER), can_filter, "{id:?}");
            assert_eq!(page.contains("<a "), can_filter, "{id:?}");
            // "Close Meep" is on each, switched off, so each says why (FR-039, FR-040).
            assert!(has(&page, MessageId::CloseMeep), "{id:?}");
            assert!(has(&page, MessageId::FormNeedsJavascript), "{id:?}");
        }
    }

    #[test]
    fn the_table_has_a_caption_and_a_header_for_each_column() {
        let page = shown("", Ok(page_with(vec![row(7, Severity::Warning)])));
        let count = text(
            MessageId::LogCount,
            vec![("matching", "1".to_owned()), ("total", "1".to_owned())],
        );
        let caption = format!("<caption id=\"count\">{}</caption>", count.unwrap());
        assert!(page.contains(&caption), "{page}");
        // The part that scrolls sideways can be reached by keyboard, and has a name.
        assert!(page.contains("role=\"region\" aria-labelledby=\"count\" tabindex=\"0\""));
        let headers: Vec<&str> = page
            .split("<th scope=\"col\">")
            .skip(1)
            .filter_map(|rest| rest.split('<').next())
            .collect();
        assert_eq!(
            headers,
            [
                "No.", "Time", "Severity", "Code", "Area", "Record", "Details"
            ]
        );
        let (_, body) = page.split_once("<tbody>").unwrap();
        assert_eq!(body.matches("<th scope=\"row\">").count(), 1);
        assert_eq!(body.matches("<td>").count(), headers.len() - 1);
    }

    /// Told apart without colour, and a screen reader says the word alone (FR-004).
    #[test]
    fn each_severity_has_a_word_and_a_sign_of_its_own() {
        let rows = Severity::ALL.iter().map(|level| row(1, *level)).collect();
        let page = shown("", Ok(page_with(rows)));
        let mut signs = BTreeSet::new();
        for severity in Severity::ALL {
            let (sign, word) = (sign_for(*severity), word_for(*severity).unwrap());
            let cell = format!("<td><span aria-hidden=\"true\">{sign}</span> {word}</td>");
            assert!(page.contains(&cell), "{cell}");
            assert!(signs.insert(sign), "{sign} stands for two");
        }
    }

    /// FR-040: the script of the page check switches the form on. Until then, and without JavaScript, the page says
    /// why it is off. The links are no forms, and work.
    #[test]
    fn the_form_is_sent_off_with_the_sentence_that_says_why_and_the_links_work() {
        let found = LogPage {
            has_older: true,
            ..page_with(vec![row(7, Severity::Error)])
        };
        let page = shown("severity=error&before=9", Ok(found));
        assert!(page.contains("<script src=\"page_check.js\" integrity=\"sha256-"));
        assert!(page.contains(" data-page-key=\"the-page-key\""));
        for (element, id) in [
            ("<noscript><p>", MessageId::FormNeedsJavascript),
            (
                "<p role=\"alert\" hidden data-page-check-failed>",
                MessageId::PageCheckFailed,
            ),
        ] {
            let sentence = format!("{element}{}</p>", text(id, Vec::new()).unwrap());
            assert_eq!(page.matches(&sentence).count(), 1, "{sentence}");
        }
        let (_, form) = page.split_once(FILTER).unwrap();
        let (form, after) = form.split_once("</form>").unwrap();
        let (before_off, off) = form
            .split_once("<fieldset disabled data-off-until-checked>")
            .unwrap();
        let (off, after_off) = off.split_once("</fieldset>").unwrap();
        for field in ["<select", "<button"] {
            assert!(off.contains(field), "{field}");
            assert!(!before_off.contains(field) && !after_off.contains(field));
        }
        for link in [
            "href=\"log#entries\"",
            "href=\"log?severity=error&#38;before=7#entries\"",
            "href=\"log?severity=error#entries\"",
        ] {
            assert!(after.contains(link), "{link}: {after}");
        }
    }

    #[test]
    fn every_list_of_the_form_has_a_label_and_begins_with_all() {
        let page = shown("", Ok(page_with(vec![row(7, Severity::Error)])));
        for name in ["severity", "code", "time"] {
            assert!(page.contains(&format!("<label for=\"filter-{name}\">")));
            let list = format!("<select id=\"filter-{name}\" name=\"{name}\">");
            let (_, options) = page.split_once(&list).unwrap();
            let first = options.trim_start();
            assert!(
                first.starts_with("<option value=\"\">All</option>"),
                "{name}"
            );
        }
        assert!(!page.contains(" selected"));
    }

    /// FR-049: what a file gives away is said before it is offered. The links carry the filter and no page, have no
    /// jump mark, and no `download`: with it, a page that says why there is no file would be saved as one.
    #[test]
    fn the_sentence_about_encryption_stands_before_the_links_to_the_files() {
        let found = page_with(vec![row(7, Severity::Error)]);
        let page = shown("severity=error&code=backup&before=9", Ok(found));
        let sentence = text(MessageId::LogFileNotEncrypted, Vec::new()).unwrap();
        let (before, after) = page.split_once(&sentence).unwrap();
        for (name, id) in [
            ("log.csv", MessageId::LogDownloadCsv),
            ("log.md", MessageId::LogDownloadMarkdown),
            ("log-print", MessageId::LogPrint),
        ] {
            let words = text(id, Vec::new()).unwrap();
            let link = format!("<a href=\"{name}?severity=error&#38;code=backup\">{words}</a>");
            assert!(after.contains(&link), "{link}: {after}");
            assert!(!before.contains(name), "{name}");
        }
    }

    /// (Break: the form says "All" while a filter is on.)
    #[test]
    fn a_chosen_code_that_has_left_the_log_still_stands_in_the_form() {
        for (query, value) in [
            ("code=E-BACKUP-FAILED", "E-BACKUP-FAILED"),
            ("code=restore", "restore"),
        ] {
            let found = LogPage {
                matching: 0,
                rows: Vec::new(),
                ..page_with(vec![row(7, Severity::Error)])
            };
            let page = shown(query, Ok(found));
            let chosen = format!("<option value=\"{value}\" selected>");
            assert!(page.contains(&chosen), "{chosen}");
        }
    }

    #[test]
    fn entries_left_out_are_counted_above_the_table() {
        let found = LogPage {
            left_out: 3,
            ..page_with(vec![row(7, Severity::Error)])
        };
        let count = vec![("count", "3".to_owned())];
        let sentence = text(MessageId::LogEntriesLeftOut, count).unwrap();
        let page = shown("", Ok(found));
        assert!(page.find(&sentence).unwrap() < page.find("<table").unwrap());
        // With no other entry the log is not called empty: it is not.
        let only_left_out = LogPage {
            left_out: 3,
            ..LogPage::default()
        };
        let page = shown("", Ok(only_left_out));
        assert!(page.contains(&sentence) && !has(&page, MessageId::LogEmpty));
    }

    /// Sending the same filter again must load the page again. With a jump mark in the address the browser only jumps,
    /// and the forms, which go off after each sending, stay off.
    #[test]
    fn the_form_has_no_jump_mark_in_its_address() {
        let page = shown("", Ok(page_with(vec![row(7, Severity::Error)])));
        assert!(page.contains(&format!("{FILTER} action=\"log\" ")));
    }

    #[test]
    fn what_an_alias_is_stands_beside_entries_that_have_one() {
        let alias = Alias::new();
        let with_alias = LogRow {
            record_alias: Some(alias.clone()),
            ..row(7, Severity::Error)
        };
        let page = shown("", Ok(page_with(vec![with_alias])));
        assert!(page.contains(&format!("<td>{alias}</td>")));
        assert!(has(&page, MessageId::LogAliasNote));
        let without = shown("", Ok(page_with(vec![row(7, Severity::Error)])));
        assert!(!has(&without, MessageId::LogAliasNote));
    }

    /// No member of an entry can hold markup today. Were one to, the page would still write it as text.
    #[test]
    fn a_detail_with_markup_comes_out_escaped() {
        let hostile = LogRow {
            details: vec![("place", "<dep>\"'&".to_owned())],
            ..row(7, Severity::Error)
        };
        let page = shown("", Ok(page_with(vec![hostile])));
        assert!(page.contains("<td>place=&#60;dep&#62;&#34;&#39;&#38;</td>"));
    }

    /// FR-006: what is left of the template without its marks and its elements is nothing.
    #[test]
    fn the_template_holds_no_text_of_its_own() {
        let mut template = include_str!("../../templates/ui/log.html").to_owned();
        for (start, end) in [("{#", "#}"), ("{{", "}}"), ("{%", "%}"), ("<", ">")] {
            while let Some(from) = template.find(start) {
                let length = template[from..].find(end).expect("an end") + end.len();
                template.replace_range(from..from + length, "");
            }
        }
        assert_eq!(template.trim(), "");
    }
}
