//! The trial of spec 010 T001: an `askama` template that takes every text from the Fluent catalog through
//! `t("message-id", values)`. Its result is in `specs/010-shared-ui/research.md`.
//!
//! Beside a check stands a control: a template with the fault, which the same check must find. The one test
//! without a control says why.
#![forbid(unsafe_code)]
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use askama::Template;
use meep_core::messages::{MessageId, OwnerMessage};
use meep_web::i18n::render;

/// Gives a template the helper `t`. `askama` turns `t(...)` in a template into `self.t(...)`.
trait Texts {
    /// The catalog text of the message `id` with its values. An ID without a text is an error, so the page
    /// is not made and never shows a raw ID.
    fn t(&self, id: &str, values: &[(&'static str, &str)]) -> askama::Result<String> {
        MessageId::ALL
            .iter()
            .copied()
            .find(|known| known.as_str() == id)
            .and_then(|known| {
                render(&OwnerMessage {
                    id: known,
                    args: values
                        .iter()
                        .map(|(name, value)| (*name, (*value).to_string()))
                        .collect(),
                })
            })
            .ok_or_else(|| askama::Error::custom(format!("no text for the message {id}")))
    }
}

/// A page made of two files: `refused.html` fills the blocks of `layout.html`.
#[derive(Template)]
#[template(path = "refused.html")]
struct RefusedPage<'a> {
    folder: &'a str,
    code: &'a str,
}
impl Texts for RefusedPage<'_> {}

/// Control: escaping switched off.
#[derive(Template)]
#[template(
    source = r#"<p>{{ t("internal-error", [("code", code)])? }}</p>"#,
    ext = "html",
    escape = "none"
)]
struct Unescaped<'a> {
    code: &'a str,
}
impl Texts for Unescaped<'_> {}

/// Control: a value that does not go through `t`.
#[derive(Template)]
#[template(source = "<p>{{ code }}</p>", ext = "html")]
struct BareValue<'a> {
    code: &'a str,
}

/// Control: a message that no catalog has.
#[derive(Template)]
#[template(source = r#"<p>{{ t("no-such-message", [])? }}</p>"#, ext = "html")]
struct UnknownMessage;
impl Texts for UnknownMessage {}

const HOSTILE: &str = "</p><script>alert(\"x\")</script><img src='y' onerror=\"z\">&";
/// `HOSTILE` as `askama` writes it: with the numbers of the characters, not their names.
const HOSTILE_ESCAPED: &str = "&#60;/p&#62;&#60;script&#62;alert(&#34;x&#34;)&#60;/script&#62;\
    &#60;img src=&#39;y&#39; onerror=&#34;z&#34;&#62;&#38;";

/// First strong isolate and pop directional isolate (SEC-05 item 5), and the right-to-left override.
const FSI: &str = "\u{2068}";
const PDI: &str = "\u{2069}";
const RLO: &str = "\u{202e}";

fn refused_page(folder: &str) -> String {
    RefusedPage {
        folder,
        code: "E-MADE-UP",
    }
    .render()
    .unwrap()
}

fn has_hostile_markup(page: &str) -> bool {
    page.contains("<script") || page.contains("<img")
}

fn isolates(page: &str, value: &str) -> bool {
    page.contains(&[FSI, value, PDI].concat())
}

/// No control: the whole text is compared, so any other text fails.
#[test]
fn a_template_shows_the_text_of_the_catalog() {
    let page = refused_page("made-up");
    assert!(
        page.contains("<title>Make another backup</title>"),
        "{page}"
    );
    assert!(page.contains("<h1>Make another backup</h1>"), "{page}");
}

/// In an element and in an attribute: a hostile value adds no character of markup to the page.
#[test]
fn a_hostile_value_is_escaped() {
    let page = refused_page(HOSTILE);
    assert!(!has_hostile_markup(&page), "{page}");
    let shown = format!("check the folder {FSI}{HOSTILE_ESCAPED}{PDI}, and report this code");
    assert_eq!(page.matches(&shown).count(), 2, "{page}");
    let harmless = refused_page("made-up");
    for mark in ['<', '>', '"', '\''] {
        assert_eq!(
            page.matches(mark).count(),
            harmless.matches(mark).count(),
            "{mark}"
        );
    }

    let control = Unescaped { code: HOSTILE }.render().unwrap();
    assert!(has_hostile_markup(&control), "{control}");
}

/// The marks come from Fluent, so only a value inside a message has them. A bare `{{ value }}` is escaped
/// but not isolated.
#[test]
fn a_value_keeps_the_isolation_marks() {
    let value = format!("a{RLO}b");
    let page = refused_page(&value);
    assert!(isolates(&page, &value), "{page:?}");
    assert_eq!(page.matches(FSI).count(), page.matches(PDI).count());

    let control = BareValue { code: &value }.render().unwrap();
    assert!(control.contains(&value), "{control:?}");
    assert!(!isolates(&control, &value), "{control:?}");
}

/// The control is a template that differs in having a known ID: it makes a page.
#[test]
fn a_message_without_a_text_makes_no_page() {
    let error = UnknownMessage.render().unwrap_err();
    assert_eq!(error.to_string(), "no text for the message no-such-message");

    let control = Unescaped { code: "E-MADE-UP" }.render();
    assert!(control.is_ok(), "{control:?}");
}

/// `text` without everything from an `open` to the next `close`.
fn without(text: &str, open: &str, close: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(open) {
        kept.push_str(before);
        rest = after.split_once(close).map_or("", |(_, later)| later);
    }
    kept + rest
}

/// What a template says by itself: no expression, no tag of the engine, no comment and no markup. Words in
/// an attribute are not found; that is for T006.
fn literal_text(template: &str) -> String {
    [("{{", "}}"), ("{%", "%}"), ("{#", "#}"), ("<", ">")]
        .iter()
        .fold(template.to_string(), |text, (open, close)| {
            without(&text, open, close)
        })
        .trim()
        .to_string()
}

#[test]
fn no_literal_text_stands_in_a_template() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/templates");
    let mut seen = 0;
    for entry in std::fs::read_dir(folder).expect("the templates") {
        let path = entry.expect("a template").path();
        let template = std::fs::read_to_string(&path).expect("a template's text");
        assert_eq!(literal_text(&template), "", "{}", path.display());
        seen += 1;
    }
    assert_eq!(seen, 2);

    let control = "<h1 class=\"x\">{{ t(\"backup-made\", [])? }}</h1>\n<p>Hello</p>";
    assert_eq!(literal_text(control), "Hello");
}
