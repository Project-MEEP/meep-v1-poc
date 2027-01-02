//! The print view: the newest entries of a filter as a page of its own, which a person prints or saves as a PDF in
//! the browser (spec 010 FR-047, FR-048). It says what the Markdown file says and has the same cells, so it holds
//! aliases and no value. It stands behind the guard, as the page does.

use super::file::{columns, lines_above};
use super::{Asked, Source, address, answer, asked_by, every_page, style_sheet};
use crate::script::PRINT_BUTTON;
use crate::ui::form::FormKeys;
use crate::ui::store::ask_in_turn;
use crate::ui::text::{Texts, page, text};
use askama::Template;
use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use meep_core::log::{Filter, LogQuery, LogRow, MARKDOWN_COLUMNS, table_cells};
use meep_core::messages::MessageId;
use meep_core::time_text;
use meep_storage::diagnostic::WholeList;
use std::sync::Arc;

/// The most entries in the view (FR-048). A browser lays out every sheet before it prints the first.
const MOST_ENTRIES: usize = 2000;

/// One entry, as the Markdown file has it.
type Cells = [String; MARKDOWN_COLUMNS];

pub(super) async fn view(
    State(source): State<Source>,
    keys: FormKeys,
    RawQuery(query): RawQuery,
) -> Result<Response, StatusCode> {
    source.print_view(&keys, asked_by(query)).await
}

pub(super) async fn button_script() -> Response {
    PRINT_BUTTON.answer()
}

pub(super) async fn style() -> impl IntoResponse {
    style_sheet(include_str!("../../../static/log_print.css"))
}

impl Source {
    /// The view, or the page that says why there is none.
    async fn print_view(self, keys: &FormKeys, asked: Asked) -> Result<Response, StatusCode> {
        // The view begins with the newest entry, so the place of a page in the log says nothing here.
        let Ok(LogQuery { filter, before: _ }) = asked else {
            return self.page(keys, asked).await;
        };
        let (records, clock) = (Arc::clone(&self.records), Arc::clone(&self.clock));
        let (now, found) = ask_in_turn(Arc::clone(&self.turn), move || {
            let now = clock.now();
            (now, records.diagnostics().list(&filter, keep_newest))
        })
        .await?;
        match found {
            // Nothing to print. The page has a sentence for an empty log, and one for a filter without a match.
            Ok(list) if list.rows.is_empty() => self.page(keys, asked).await,
            Ok(list) => {
                let (date, time) = time_text::in_utc(now);
                let content = Content::of(&date, &time, filter, list)
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                Ok(page(&PrintView {
                    form_token: keys.form_token(),
                    page_key: &keys.page_key(),
                    content,
                }))
            }
            Err(why) => answer(keys, asked, Err(why), self.clock.as_ref()),
        }
    }
}

/// The entries come newest first.
fn keep_newest(rows: &mut Vec<Cells>, row: &LogRow) {
    if rows.len() < MOST_ENTRIES {
        rows.push(table_cells(row));
    }
}

#[derive(Template)]
#[template(path = "ui/log_print.html")]
struct PrintView<'a> {
    /// For "Close Meep" in the header, which is not printed.
    form_token: &'a str,
    page_key: &'a str,
    content: Content,
}

impl Texts for PrintView<'_> {}

struct Content {
    title: String,
    /// Sentences above the table, on paper too.
    lines: Vec<String>,
    columns: Cells,
    rows: Vec<Cells>,
    /// The address of the page with the same filter.
    back: String,
}

impl Content {
    /// `date` and `time` are those of the making, in UTC.
    fn of(
        date: &str,
        time: &str,
        filter: Filter,
        list: WholeList<Vec<Cells>>,
    ) -> askama::Result<Content> {
        let mut lines = lines_above(&format!("{date} {time}"), filter, &list)?;
        lines.extend(limited_text(list.rows.len(), list.matching)?);
        Ok(Content {
            title: title(date, time)?,
            lines,
            columns: columns()?,
            rows: list.rows,
            back: address(every_page(filter)),
        })
    }
}

/// What a browser proposes as the name of the PDF: fixed words and the time in UTC, and nothing of the filter
/// (FR-049). A file name can hold no colon. It can hold the marks that isolate a value (SEC-05 item 5), but a
/// browser writes others in their place, and digits of our own need none: so they are taken out here alone.
fn title(date: &str, time: &str) -> askama::Result<String> {
    let made = format!("{date} {}Z", time.replace(':', ""));
    let title = text(MessageId::LogPrintTitle, vec![("time", made)])?;
    Ok(title.replace(['\u{2068}', '\u{2069}'], ""))
}

/// How many entries the view leaves out, when it does.
fn limited_text(shown: usize, matching: u64) -> askama::Result<Option<String>> {
    let shown = shown as u64;
    if matching <= shown {
        return Ok(None);
    }
    let counts = vec![
        ("shown", shown.to_string()),
        ("matching", matching.to_string()),
        ("left_out", (matching - shown).to_string()),
    ];
    text(MessageId::LogPrintLimited, counts).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATE: &str = "2027-01-01";
    const TIME: &str = "14:05:09";

    fn cells(number: u64, place: &str) -> Cells {
        let time = "2027-01-01T13:50:11Z";
        let number = number.to_string();
        let number = number.as_str();
        [number, time, "error", "E-PANIC", "panic", "", place].map(str::to_owned)
    }

    /// The view without the marks that isolate a value from the text around it (SEC-05 item 5).
    fn shown(query: &str, list: WholeList<Vec<Cells>>) -> String {
        let filter = LogQuery::read(query).unwrap().filter;
        let view = PrintView {
            form_token: "the-form-token",
            page_key: "the-page-key",
            content: Content::of(DATE, TIME, filter, list).unwrap(),
        };
        let page = view.render().unwrap();
        page.replace(['\u{2068}', '\u{2069}'], "")
    }

    /// What is left of the page in print: `log_print.css` leaves out the header and what is marked for the screen.
    fn printed(page: &str) -> String {
        let (before, rest) = page.split_once("<div class=\"screen-only\">").unwrap();
        let (_, after) = rest.split_once("</div>").unwrap();
        let (top, rest) = before.split_once("<header>").unwrap();
        let (_, main) = rest.split_once("</header>").unwrap();
        format!("{top}{main}{after}")
    }

    fn list(rows: Vec<Cells>, matching: u64) -> WholeList<Vec<Cells>> {
        WholeList {
            rows,
            matching,
            total: 214,
            left_out: 0,
        }
    }

    /// The lines and the table of the sample that the owner confirmed, on paper too. (Break: a cell that is written
    /// without its escapes, so `<dep>` vanishes as a tag.)
    #[test]
    fn the_printed_part_has_the_lines_and_the_cells_of_the_markdown_file() {
        let rows = vec![cells(212, "place=<dep>"), cells(211, "")];
        let page = shown("severity=error", list(rows, 2));
        let paper = printed(&page);
        let mut rest = paper.as_str();
        for part in [
            "<h1 id=\"title\">Technical log</h1>",
            "<p>Made on 2027-01-01 14:05:09 (UTC). Filter: Error. Entries that match: 2 of 214.</p>",
            "<p>A record alias, such as K7XB-9PMD, stands for one of your records. Only Meep can say which.</p>",
            "<th scope=\"col\">No.</th>",
            "<th scope=\"col\">Time (UTC)</th>",
            "<th scope=\"col\">Details</th>",
            "<th scope=\"row\">212</th>",
            "<td>2027-01-01T13:50:11Z</td>",
            "<td>place=&#60;dep&#62;</td>",
            "<th scope=\"row\">211</th>",
        ] {
            let (_, after) = rest.split_once(part).unwrap_or_else(|| panic!("{part}"));
            rest = after;
        }
        assert_eq!(
            paper.matches("<th scope=\"col\">").count(),
            MARKDOWN_COLUMNS
        );
        assert_eq!(paper.matches("<td>").count(), 2 * (MARKDOWN_COLUMNS - 1));
    }

    /// FR-048: how many are left out stands above the table, on paper too. (Break: marked for the screen only.)
    #[test]
    fn what_the_view_leaves_out_is_printed_above_the_table() {
        let page = shown("", list(vec![cells(7, "")], 3));
        let paper = printed(&page);
        let (above, _) = paper.split_once("<table").unwrap();
        assert!(
            above.contains("the newest 1 of 3 entries. Left out: 2. "),
            "{above}"
        );
        assert!(!shown("", list(vec![cells(7, "")], 1)).contains("Left out"));
    }

    /// How to print, the button and the way back are for the screen. The button is sent hidden: its script shows it.
    #[test]
    fn how_to_print_the_button_and_the_way_back_are_not_printed() {
        let page = shown("code=backup&before=9", list(vec![cells(7, "")], 1));
        let paper = printed(&page);
        for part in [
            "choose &#34;Save as PDF&#34; in place of a printer.",
            "<button type=\"button\" hidden data-opens-print-window>Open the print window</button>",
            "<a href=\"log?code=backup#entries\">Back to the technical log</a>",
            "the-form-token",
        ] {
            assert_eq!(page.matches(part).count(), 1, "{part}");
            assert!(!paper.contains(part), "{part}");
        }
        assert!(page.contains("<script src=\"print_button.js\" integrity=\"sha256-"));
    }

    /// A browser proposes the title as a file name, and keeps it in its history (FR-046, FR-049).
    #[test]
    fn the_title_is_the_time_in_utc_and_fixed_words() {
        let filter = LogQuery::read("severity=error").unwrap().filter;
        let content = Content::of(DATE, TIME, filter, WholeList::default()).unwrap();
        assert_eq!(content.title, "Meep technical log 2027-01-01 140509Z");
    }
}
