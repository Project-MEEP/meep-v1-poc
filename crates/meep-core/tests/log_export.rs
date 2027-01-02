//! The entries of the log page as a CSV file and a Markdown file (spec 010 T052; FR-047, FR-049). The lines that
//! are compared whole are the samples the owner confirmed on 2027-01-01. Synthetic values only.

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::alias::{ALPHABET, Alias};
use meep_core::clock::parse_rfc3339;
use meep_core::detail::DetailKey;
use meep_core::log::{
    AliasResolver, DebugView, DiagnosticCode, Entry, FileKind, LogRow, MARKDOWN_COLUMNS, RuleId,
    ScriptClass, StoredEntry, csv_head, markdown_head, table_cells,
};
use meep_core::messages::Severity;

/// A made-up value of a record. It must be in no file.
const VALUE: &str = "Zanzibarrow";

/// What the log holds for `code`, and nothing else.
fn stored(code: &str) -> StoredEntry {
    StoredEntry {
        level: "error".to_owned(),
        code: code.to_owned(),
        cause: "none".to_owned(),
        ..StoredEntry::default()
    }
}

fn row(number: u64, at: &str, from_boot_log: bool, stored: &StoredEntry) -> LogRow {
    let entry = Entry::from_stored(stored).expect("an entry of this version");
    LogRow::of(number, parse_rfc3339(at).unwrap(), from_boot_log, &entry)
}

/// The three entries of the confirmed samples.
fn sample() -> [LogRow; 3] {
    let failed = StoredEntry {
        cause: "io:storage-full".to_owned(),
        ..stored("E-BACKUP-FAILED")
    };
    let stale = StoredEntry {
        record_alias: Some("K7XB-9PMD".to_owned()),
        ..stored("E-RECORD-STALE")
    };
    let panic = StoredEntry {
        place: Some("<dep>".to_owned()),
        ..stored("E-PANIC")
    };
    [
        row(214, "2027-01-01T14:05:02Z", false, &failed),
        row(213, "2027-01-01T13:58:40Z", false, &stale),
        row(212, "2027-01-01T13:50:11Z", true, &panic),
    ]
}

/// An entry with every member that an entry can have.
fn whole() -> LogRow {
    let every_member = StoredEntry {
        cause: "sqlite:13".to_owned(),
        detail_key: Some("address".to_owned()),
        field: Some("name.part[1].family".to_owned()),
        record_alias: Some("K7XB-9PMD".to_owned()),
        rule: Some("NAMEVAL-03".to_owned()),
        grapheme_count: Some(4),
        byte_count: Some(5),
        script: Some("latin".to_owned()),
        nfc_changed: Some(false),
        count: Some(3),
        place: Some("crates/meep-core/src/clock.rs:40".to_owned()),
        ..stored("E-STORE-WRITE-FAILED")
    };
    row(7, "2027-01-01T14:05:02Z", true, &every_member)
}

/// A row whose place is a text that no entry can have.
fn with_place(place: &str) -> LogRow {
    LogRow {
        details: vec![("place", place.to_owned())],
        ..row(1, "2027-01-01T14:05:02Z", false, &stored("E-PANIC"))
    }
}

fn lines(kind: FileKind, rows: &[LogRow]) -> String {
    let mut text = String::new();
    for row in rows {
        kind.add_row(&mut text, row);
    }
    text
}

/// What the line of `with_place(place)` has as its cell for the place.
fn csv_cell(place: &str) -> String {
    let line = lines(FileKind::Csv, &[with_place(place)]);
    let before = "1,2027-01-01T14:05:02Z,error,E-PANIC,panic,,,,,,,,,,,";
    let cell = line.strip_prefix(before).expect("the cells before it");
    cell.strip_suffix(",false\r\n").unwrap().to_owned()
}

/// Others read the columns by these names, so the line is fixed (data-model.md, "The files").
#[test]
fn the_header_line_is_exactly_the_published_columns() {
    assert_eq!(
        csv_head(),
        "number,time_utc,severity,code,area,record_alias,cause,detail_key,field,rule,\
         grapheme_count,byte_count,script,nfc_changed,count,place,from_boot_log\r\n"
    );
}

#[test]
fn the_csv_lines_are_the_confirmed_sample() {
    assert_eq!(
        lines(FileKind::Csv, &sample()),
        "214,2027-01-01T14:05:02Z,error,E-BACKUP-FAILED,backup,,io:storage-full,,,,,,,,,,false\r\n\
         213,2027-01-01T13:58:40Z,error,E-RECORD-STALE,record,K7XB-9PMD,,,,,,,,,,,false\r\n\
         212,2027-01-01T13:50:11Z,error,E-PANIC,panic,,,,,,,,,,,<dep>,true\r\n"
    );
}

/// (Break: a detail without a column, which would be missing without a word.)
#[test]
fn every_member_of_an_entry_has_its_column() {
    assert_eq!(
        lines(FileKind::Csv, &[whole()]),
        "7,2027-01-01T14:05:02Z,error,E-STORE-WRITE-FAILED,store,K7XB-9PMD,sqlite:13,address,\
         name.part[1].family,NAMEVAL-03,4,5,latin,false,3,crates/meep-core/src/clock.rs:40,true\r\n"
    );
}

/// RFC 4180, section 2, rules 6 and 7.
#[test]
fn a_cell_with_a_comma_a_quote_or_a_line_break_is_quoted() {
    for (place, cell) in [
        ("a,b", "\"a,b\""),
        ("a\"b", "\"a\"\"b\""),
        ("a\r\nb", "\"a\r\nb\""),
        ("a\nb", "\"a\nb\""),
        ("a b;c", "a b;c"),
    ] {
        assert_eq!(csv_cell(place), cell);
    }
}

/// Each start that OWASP names ("CSV Injection"). (Break: the guard is left out where a cell is quoted.)
#[test]
fn a_cell_that_could_start_a_formula_is_defused() {
    for start in [
        "=", "+", "-", "@", "\t", "\u{FF1D}", "\u{FF0B}", "\u{FF0D}", "\u{FF20}",
    ] {
        assert_eq!(csv_cell(&format!("{start}1+1")), format!("'{start}1+1"));
    }
    for start in ["\r", "\n"] {
        assert_eq!(csv_cell(&format!("{start}=1")), format!("\"'{start}=1\""));
    }
    assert_eq!(
        csv_cell("=HYPERLINK(\"x\",\"y\")"),
        "\"'=HYPERLINK(\"\"x\"\",\"\"y\"\")\""
    );
    assert_eq!(csv_cell("a=1"), "a=1");
}

/// The layer that counts: whatever an entry can hold is ASCII, and begins with a letter, a digit or `<`. So no
/// spreadsheet has to guess the character set either. (Control: a formula and another script are found.)
#[test]
fn no_member_of_any_closed_set_can_start_a_formula() {
    fn is_harmless(text: &str) -> bool {
        text.is_ascii() && text.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '<')
    }
    for found in ["=1", "-1", "@a", "\u{FF1D}1", "a\u{431}", ""] {
        assert!(!is_harmless(found), "{found:?}");
    }
    let codes = DiagnosticCode::registered()
        .flat_map(|code| [code.as_str().to_owned(), code.area().to_string()]);
    let words = Severity::ALL
        .iter()
        .map(ToString::to_string)
        .chain(DetailKey::ALL.iter().map(ToString::to_string))
        .chain(ScriptClass::ALL.iter().map(ToString::to_string))
        .chain(RuleId::ALL.iter().map(|rule| rule.as_str().to_owned()))
        .chain(ALPHABET.chars().map(String::from));
    for member in codes.chain(words) {
        assert!(is_harmless(&member), "{member:?}");
    }
    for row in sample().into_iter().chain([whole()]) {
        for (name, member) in &row.details {
            assert!(is_harmless(member), "{name}: {member:?}");
        }
    }
    // The causes with a number: the sign of a negative one never comes first.
    for cause in ["sqlite:-1", "sqlite:key:-1", "io:other"] {
        let entry = StoredEntry {
            cause: cause.to_owned(),
            ..stored("E-BACKUP-FAILED")
        };
        assert_eq!(
            row(1, "2027-01-01T14:05:02Z", false, &entry).details[0].1,
            cause
        );
        assert!(is_harmless(cause));
    }
}

/// FR-047: the time zone of an entry, or of the owner, is in neither file.
#[test]
fn times_are_utc_in_whole_seconds() {
    let row = row(1, "2026-12-31T23:30:00.75-06:00", false, &stored("E-PANIC"));
    for kind in [FileKind::Csv, FileKind::Markdown] {
        let line = lines(kind, std::slice::from_ref(&row));
        assert!(line.contains("2027-01-01T05:30:00Z"), "{line}");
    }
}

/// (Break: the place of a panic without its backslashes, which a reader of Markdown drops as an HTML tag.)
#[test]
fn a_pipe_and_a_dependency_place_stay_in_their_cell() {
    let [_, stale, panic] = sample();
    assert_eq!(
        lines(FileKind::Markdown, &[stale, panic]),
        "| 213 | 2027-01-01T13:58:40Z | error | E-RECORD-STALE | record | K7XB-9PMD | |\n\
         | 212 | 2027-01-01T13:50:11Z | error | E-PANIC | panic | | \
         place=\\<dep\\> from\\_boot\\_log=true |\n"
    );
    let marks = with_place("a|b\\c\n`d` *e* [f](g) &amp;");
    assert_eq!(
        lines(FileKind::Markdown, &[marks]),
        "| 1 | 2027-01-01T14:05:02Z | error | E-PANIC | panic | | \
         place=a\\|b\\\\c \\`d\\` \\*e\\* \\[f\\](g) \\&amp; |\n"
    );
}

/// The print view shows these, and its page escapes them. (Break: the backslashes of the Markdown file on paper.)
#[test]
fn the_cells_of_an_entry_are_those_of_the_markdown_file_as_plain_text() {
    let [_, stale, panic] = sample();
    let time = "2027-01-01T13:58:40Z";
    assert_eq!(
        table_cells(&stale),
        [
            "213",
            time,
            "error",
            "E-RECORD-STALE",
            "record",
            "K7XB-9PMD",
            ""
        ]
    );
    let [.., record, details] = table_cells(&panic);
    assert_eq!([record, details], ["", "place=<dep> from_boot_log=true"]);
}

#[test]
fn the_head_of_a_markdown_file_is_a_title_a_paragraph_and_the_head_of_the_table() {
    let columns: [String; MARKDOWN_COLUMNS] =
        ["No.", "Time (UTC)", "C", "D", "E", "F", "G"].map(str::to_owned);
    let lines = ["One | two.".to_owned(), "Three.".to_owned()];
    assert_eq!(
        markdown_head("A title", &lines, &columns),
        "# A title\n\nOne \\| two.\nThree.\n\n\
         | No. | Time (UTC) | C | D | E | F | G |\n|---|---|---|---|---|---|---|\n"
    );
}

/// The screen can show what an alias stands for, which is the control. A file is made of the same entry and has
/// the alias alone (LOG-01 item 8). That no resolver can be given is a `compile_fail` example of `add_row`.
#[test]
fn no_file_holds_the_value_of_an_alias() {
    struct AlwaysKnown;
    impl AliasResolver for AlwaysKnown {
        fn resolve(&self, _: &Alias) -> Option<String> {
            Some(VALUE.to_owned())
        }
    }
    let stale = StoredEntry {
        record_alias: Some("K7XB-9PMD".to_owned()),
        ..stored("E-RECORD-STALE")
    };
    let entry = Entry::from_stored(&stale).unwrap();
    let on_screen = DebugView::new(vec![entry]).display(&AlwaysKnown);
    assert_eq!(on_screen[0].value.as_deref(), Some(VALUE));
    let row = row(213, "2027-01-01T13:58:40Z", false, &stale);
    for kind in [FileKind::Csv, FileKind::Markdown] {
        let line = lines(kind, std::slice::from_ref(&row));
        assert!(
            line.contains("K7XB-9PMD") && !line.contains(VALUE),
            "{line}"
        );
    }
}

/// FR-049. The name is made of the time alone, so nothing of the filter can be in it.
#[test]
fn a_file_name_holds_the_time_in_utc_and_fixed_words() {
    let made = parse_rfc3339("2027-01-01T08:05:09.9-06:00").unwrap();
    assert_eq!(FileKind::Csv.name(made), "meep-log-20270101T140509Z.csv");
    assert_eq!(
        FileKind::Markdown.name(made),
        "meep-log-20270101T140509Z.md"
    );
}
