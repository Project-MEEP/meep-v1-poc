//! The entries of the log page as a file to take along (spec 010 FR-047, FR-049; data-model.md, "The files"):
//! RFC 4180 for a spreadsheet, a GitHub Flavored Markdown table for notes.
//!
//! A file leaves Meep and its encryption, so it holds aliases only. It is made of rows, and nothing here takes an
//! `AliasResolver`, so there is no way to reach a value.

use super::LogRow;
use super::row::{DETAIL_NAMES, FROM_BOOT_LOG};
use crate::time_text;
use time::OffsetDateTime;

/// The columns of the CSV file before the details. The same rule as for `DETAIL_NAMES`: none is renamed.
const CSV_ENTRY_COLUMNS: [&str; 6] = [
    "number",
    "time_utc",
    "severity",
    "code",
    "area",
    "record_alias",
];

/// The columns of the Markdown table and of the print view: those of the page.
pub const MARKDOWN_COLUMNS: usize = 7;

/// What makes a spreadsheet take a cell for a formula (OWASP, "CSV Injection"), the full-width signs included.
const FORMULA_STARTS: [char; 11] = [
    '=', '+', '-', '@', '\t', '\r', '\n', '\u{FF1D}', '\u{FF0B}', '\u{FF0D}', '\u{FF20}',
];

/// What Markdown, or the HTML that it may hold, could take for a mark of its own.
const MARKDOWN_MARKS: [char; 10] = ['\\', '|', '<', '>', '&', '`', '*', '_', '[', ']'];

/// A kind of file that holds every entry of a filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Csv,
    Markdown,
}

impl FileKind {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Markdown => "md",
        }
    }

    /// The name of a file made at `made`, such as `meep-log-20270101T140509Z.csv`. Nothing of the filter is in it
    /// (FR-049).
    pub fn name(self, made: OffsetDateTime) -> String {
        let (date, time) = time_text::in_utc(made);
        let stamp = format!("{date}T{time}Z").replace(['-', ':'], "");
        format!("meep-log-{stamp}.{}", self.extension())
    }

    /// Adds the line of `row` to `text`. It takes nothing that knows a value:
    ///
    /// ```
    /// use meep_core::log::{FileKind, LogRow};
    /// fn add(row: &LogRow) {
    ///     FileKind::Csv.add_row(&mut String::new(), row);
    /// }
    /// ```
    ///
    /// ```compile_fail
    /// use meep_core::log::{AliasResolver, FileKind, LogRow};
    /// fn add(row: &LogRow, resolver: &impl AliasResolver) {
    ///     FileKind::Csv.add_row(&mut String::new(), row, resolver);
    /// }
    /// ```
    pub fn add_row(self, text: &mut String, row: &LogRow) {
        match self {
            Self::Csv => {
                let entry = entry_cells(row);
                let details = DETAIL_NAMES.map(|name| detail(row, name));
                add_csv_line(text, entry.iter().map(String::as_str).chain(details));
            }
            Self::Markdown => {
                add_markdown_line(text, table_cells(row).iter().map(String::as_str));
            }
        }
    }
}

/// The names of the columns, the first line of a CSV file.
pub fn csv_head() -> String {
    let mut text = String::new();
    let names = CSV_ENTRY_COLUMNS.into_iter().chain(DETAIL_NAMES);
    add_csv_line(&mut text, names);
    text
}

/// What stands before the rows of a Markdown file: the title, `lines` as one paragraph, and the head of the table.
pub fn markdown_head(
    title: &str,
    lines: &[String],
    columns: &[String; MARKDOWN_COLUMNS],
) -> String {
    let mut text = String::from("# ");
    add_markdown_text(&mut text, title);
    text.push_str("\n\n");
    for line in lines {
        add_markdown_text(&mut text, line);
        text.push('\n');
    }
    text.push('\n');
    add_markdown_line(&mut text, columns.iter().map(String::as_str));
    text.push('|');
    text.push_str(&"---|".repeat(MARKDOWN_COLUMNS));
    text.push('\n');
    text
}

/// What the Markdown table and the print view say of an entry, as plain text: whoever writes it escapes it. As for
/// `add_row`, nothing here knows a value:
///
/// ```
/// use meep_core::log::{LogRow, table_cells};
/// fn cells(row: &LogRow) {
///     table_cells(row);
/// }
/// ```
///
/// ```compile_fail
/// use meep_core::log::{AliasResolver, LogRow, table_cells};
/// fn cells(row: &LogRow, resolver: &impl AliasResolver) {
///     table_cells(row, resolver);
/// }
/// ```
pub fn table_cells(row: &LogRow) -> [String; MARKDOWN_COLUMNS] {
    let [number, time, severity, code, area, record] = entry_cells(row);
    let details = row.details_text();
    [number, time, severity, code, area, record, details]
}

/// What both files say of an entry, before its details.
fn entry_cells(row: &LogRow) -> [String; CSV_ENTRY_COLUMNS.len()] {
    let (date, time) = time_text::in_utc(row.at);
    [
        row.number.to_string(),
        format!("{date}T{time}Z"),
        row.severity.to_string(),
        row.code.as_str().to_owned(),
        row.code.area().to_string(),
        row.record_alias
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default(),
    ]
}

/// The detail `name` of `row`. One that the entry does not have is an empty cell.
fn detail<'r>(row: &'r LogRow, name: &str) -> &'r str {
    let given = row.details.iter().find(|(given, _)| *given == name);
    match given {
        Some((_, text)) => text,
        None if name == FROM_BOOT_LOG => "false",
        None => "",
    }
}

fn add_csv_line<'a>(text: &mut String, cells: impl Iterator<Item = &'a str>) {
    for (place, cell) in cells.enumerate() {
        if place > 0 {
            text.push(',');
        }
        add_csv_cell(text, cell);
    }
    text.push_str("\r\n");
}

/// The one place that writes a cell. No member of an entry can begin a formula or needs a quote; were one to, it
/// would still come out as text. No escaping is safe in every spreadsheet (OWASP), so the closed sets that the
/// members come from count, and this is the second layer.
fn add_csv_cell(text: &mut String, cell: &str) {
    let guard = if cell.starts_with(FORMULA_STARTS) {
        "'"
    } else {
        ""
    };
    if cell.contains([',', '"', '\r', '\n']) {
        text.push('"');
        text.push_str(guard);
        text.push_str(&cell.replace('"', "\"\""));
        text.push('"');
    } else {
        text.push_str(guard);
        text.push_str(cell);
    }
}

fn add_markdown_line<'a>(text: &mut String, cells: impl Iterator<Item = &'a str>) {
    text.push('|');
    for cell in cells {
        if !cell.is_empty() {
            text.push(' ');
            add_markdown_text(text, cell);
        }
        text.push_str(" |");
    }
    text.push('\n');
}

/// `plain` as it stands, on one line: without the backslash, `<dep>` would vanish as an HTML tag.
fn add_markdown_text(text: &mut String, plain: &str) {
    for character in plain.chars() {
        match character {
            '\r' | '\n' => text.push(' '),
            _ => {
                if MARKDOWN_MARKS.contains(&character) {
                    text.push('\\');
                }
                text.push(character);
            }
        }
    }
}
