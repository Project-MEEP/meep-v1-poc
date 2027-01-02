//! What no template may hold (spec 010 T006, first part; FR-006, FR-026, SEC-05, SC-007): words of its own, a style
//! or a script in the page, a message that no catalog has, or a message without its values. The engine checks none
//! of this when Meep is built. That a value comes out escaped is tested with the pages (`first_run.rs`).
//!
//! Beside a check stands a template with the fault, which the same check must find.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::messages::MessageId;
use std::collections::BTreeSet;
use std::path::Path;

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// Every file under `folder`, with its name and its text.
fn files(folder: &str, kind: &str) -> Vec<(String, String)> {
    fn gather(folder: &Path, kind: &str, into: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                gather(&path, kind, into);
            } else if path.extension().is_some_and(|found| found == kind) {
                let text = std::fs::read_to_string(&path).expect("a text");
                into.push((path.display().to_string(), text));
            }
        }
    }
    let mut found = Vec::new();
    gather(&Path::new(CRATE).join(folder), kind, &mut found);
    // A check that cannot run fails (PL-56).
    assert!(!found.is_empty(), "nothing in {folder}");
    found
}

/// The parts of `text` between an `open` and the next `close`, and the rest.
fn split<'a>(text: &'a str, open: &str, close: &str) -> (Vec<&'a str>, String) {
    let (mut parts, mut kept, mut rest) = (Vec::new(), String::new(), text);
    while let Some((before, after)) = rest.split_once(open) {
        kept.push_str(before);
        let (part, later) = after.split_once(close).unwrap_or((after, ""));
        parts.push(part);
        rest = later;
    }
    (parts, kept + rest)
}

/// What a template says by itself: in an element, or in an attribute that a browser shows or reads out.
fn own_words(template: &str) -> Vec<String> {
    let plain = [("{{", "}}"), ("{%", "%}"), ("{#", "#}")]
        .iter()
        .fold(template.to_string(), |text, (open, close)| {
            split(&text, open, close).1
        });
    let (_, text) = split(&plain, "<", ">");
    let mut words = vec![text.trim().to_string()];
    for name in ["title", "placeholder", "aria-label", "alt"] {
        let (values, _) = split(&plain, &format!(" {name}=\""), "\"");
        words.extend(values.iter().map(|value| value.trim().to_string()));
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Whether the tag of a script names the hash of the very file it loads (010:FR-040).
fn is_tied_to_its_file(script: &str) -> bool {
    let (names, _) = split(script, " src=\"", "\"");
    let [name] = names[..] else { return false };
    script.contains(&format!(" integrity=\"{{{{ integrity(\"{name}\")? }}}}\""))
}

/// A style, a script that is no file of Meep's or not tied to it, an event in an attribute, or escaping switched off.
fn forbidden(template: &str) -> Vec<&'static str> {
    let squeezed: String = template.split_whitespace().collect();
    let (scripts, _) = split(template, "<script", "</script>");
    let inline = scripts
        .iter()
        .any(|script| !script.trim_start().starts_with("src=\"") || !script.ends_with('>'));
    let event = template
        .split_whitespace()
        .any(|word| word.starts_with("on") && word.contains("=\""));
    [
        (
            "style",
            template.contains("<style") || template.contains(" style="),
        ),
        ("script", inline),
        (
            "integrity",
            !scripts.iter().all(|tag| is_tied_to_its_file(tag)),
        ),
        ("event", event),
        ("safe", squeezed.contains("|safe")),
    ]
    .into_iter()
    .filter_map(|(what, found)| found.then_some(what))
    .collect()
}

/// The faults of the messages a template asks for with `t("id", [("name", value)])`.
fn wrong_messages(template: &str) -> Vec<String> {
    let catalog: String = files("locales/en", "ftl")
        .into_iter()
        .map(|(_, text)| text + "\n")
        .collect();
    let text_of = |id: &str| {
        let known = MessageId::ALL.iter().any(|known| known.as_str() == id);
        let line = |line: &'_ str| line.strip_prefix(&format!("{id} = ")).map(str::to_owned);
        catalog.lines().find_map(line).filter(|_| known)
    };
    let (calls, _) = split(template, "t(\"", "])");
    let mut wrong = Vec::new();
    for call in calls {
        let (id, values) = call.split_once('"').unwrap();
        let (given, _) = split(values, "(\"", "\"");
        let given: BTreeSet<&str> = given.into_iter().collect();
        let Some(text) = text_of(id) else {
            wrong.push(format!("{id}: no text"));
            continue;
        };
        let (used, _) = split(&text, "{ $", " }");
        if given != used.into_iter().collect() {
            wrong.push(format!("{id}: other values"));
        }
    }
    wrong
}

#[test]
fn a_template_has_no_words_of_its_own() {
    for (name, text) in files("templates", "html") {
        assert_eq!(own_words(&text), Vec::<String>::new(), "{name}");
    }
    let fault = "<p title=\"Hi\" class=\"x\">{{ t(\"backup-made\", [])? }}</p><p>Hello</p>";
    assert_eq!(own_words(fault), ["Hello", "Hi"]);
}

#[test]
fn a_template_has_no_style_no_inline_script_and_escapes() {
    for (name, text) in files("templates", "html") {
        assert!(
            forbidden(&text).is_empty(),
            "{name}: {:?}",
            forbidden(&text)
        );
    }
    let fault = "<p style=\"x\" onclick=\"y\">{{ a | safe }}</p><script>z</script>";
    let found = ["style", "script", "integrity", "event", "safe"];
    assert_eq!(forbidden(fault), found);
    let tag = |hash: &str| format!("<script src=\"a.js\" {hash}defer></script>");
    for fault in ["", "integrity=\"{{ integrity(\"b.js\")? }}\" "] {
        assert_eq!(forbidden(&tag(fault)), ["integrity"], "{fault}");
    }
    let right = tag("integrity=\"{{ integrity(\"a.js\")? }}\" ");
    assert!(forbidden(&right).is_empty());
}

#[test]
fn every_message_of_a_template_has_a_text_with_its_values() {
    let mut asked = 0;
    for (name, text) in files("templates", "html") {
        assert!(
            wrong_messages(&text).is_empty(),
            "{name}: {:?}",
            wrong_messages(&text)
        );
        asked += split(&text, "t(\"", "])").0.len();
    }
    assert!(asked > 0);
    let fault = "{{ t(\"no-such\", [])? }}{{ t(\"recovery-key-id\", [(\"id\", x)])? }}\
                 {{ t(\"recovery-key-id\", [(\"key_id\", x)])? }}";
    let found = ["no-such: no text", "recovery-key-id: other values"];
    assert_eq!(wrong_messages(fault), found);
}

/// SEC-05 item 2: `check-sec05.sh` reads the templates, not the Rust code that uses them.
#[test]
fn no_code_switches_escaping_off() {
    for (name, text) in files("src", "rs") {
        let squeezed: String = text.split_whitespace().collect();
        for off in ["escape=\"", ",ext=\"", "MarkupSafe", "filters::Safe"] {
            assert!(!squeezed.contains(off), "{name}: {off}");
        }
    }
}
