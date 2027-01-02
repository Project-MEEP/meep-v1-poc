//! What keeps markup and text safe (spec 002 T137; SEC-05 items 2 and 5, FR-051).
//!
//! The pages that Meep serves are templates (`ui_templates.rs`, `first_run.rs`). The two that a browser opens from
//! disk are `.html` files with `[[place]]` marks that `launch_page::escaped` fills in. The test of what comes out escaped is beside that code, in the
//! unit tests of `message_page.rs` and `launch_page.rs`, because the functions are crate-private.
//! Here: the build check that refuses `|safe`, and Fluent's direction isolation.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::messages::{MessageId, OwnerMessage};
use meep_web::i18n::render;

const WORKSPACE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{WORKSPACE}/{path}")).expect(path)
}

/// Both CI workflows that run on a branch call the build check, so a template with `|safe` cannot
/// reach `main` without it running.
#[test]
fn both_workflows_run_the_build_check() {
    for workflow in [
        ".github/workflows/ci.yml",
        ".github/workflows/push-guard.yml",
    ] {
        assert!(
            read(workflow).contains("bash .github/scripts/check-sec05.sh"),
            "{workflow} does not call check-sec05.sh"
        );
    }
}

/// The check itself, run as CI runs it (`bash .github/scripts/check-sec05.sh`, in a git work tree) on a
/// made-up repository that holds one file. Linux only: the script needs GNU `xargs -d`, which macOS does
/// not have, and Windows may find another `bash`. CI's `guard` job runs it on Linux.
#[cfg(target_os = "linux")]
mod build_check {
    use super::WORKSPACE;
    use std::process::Command;

    /// The exit success and the output of the check in a new repository with this one file.
    fn check(name: &str, text: &str) -> (bool, String) {
        let repo = tempfile::tempdir().unwrap();
        let file = repo.path().join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        let git = |args: &[&str]| {
            let done = Command::new("git")
                .args(args)
                .current_dir(repo.path())
                .env_remove("GIT_DIR")
                .output()
                .unwrap();
            assert!(done.status.success(), "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["add", "-A"]);
        let script = format!("{WORKSPACE}/.github/scripts/check-sec05.sh");
        let done = Command::new("bash")
            .arg(script)
            .current_dir(repo.path())
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&done.stdout).into_owned();
        (done.status.success(), said)
    }

    #[test]
    fn a_template_with_safe_is_refused() {
        for (name, text) in [
            ("page.html", "<p>{{ name|safe }}</p>\n"),
            ("page.html", "<p>{{ name | safe }}</p>\n"),
            ("page.html", "<p>{{ name|safe}}</p>\n"),
            ("crates/x/templates/page.txt", "{{ name|safe }}\n"),
            (
                "page.html",
                "#[template(path = \"p\", escape = \"none\")]\n",
            ),
        ] {
            let (passed, said) = check(name, text);
            assert!(!passed, "{name}: {text:?} passed: {said}");
            assert!(
                said.contains("|safe or disabled escaping in a template"),
                "{name}: {said}"
            );
        }
    }

    /// The control: the same kind of file without `|safe` passes, so the test above fails for that reason.
    #[test]
    fn a_template_that_escapes_passes() {
        let (passed, said) = check("page.html", "<p>{{ name }}</p>\n<p>[[message]]</p>\n");
        assert!(passed, "{said}");
        assert!(said.contains("check-sec05: clean"), "{said}");
    }
}

/// First strong isolate and pop directional isolate (SEC-05 item 5).
const FSI: &str = "\u{2068}";
const PDI: &str = "\u{2069}";

fn code_message(value: &str) -> OwnerMessage {
    OwnerMessage {
        id: MessageId::InternalError,
        args: vec![("code", value.to_string())],
    }
}

/// The direction characters that SEC-05 item 4 refuses in a name do not get from an argument into the text, so the
/// only marks there are Fluent's own pair, and nothing in an argument can end its isolation or turn the text around
/// it. The message keeps the argument as it was. (Breaks: one of the nine left in; the argument without its marks.)
#[test]
fn a_direction_character_in_an_argument_cannot_leave_its_isolation() {
    for c in ('\u{202a}'..='\u{202e}').chain('\u{2066}'..='\u{2069}') {
        for value in [format!("{c}E-MADE{c}-UP{c}"), format!("E-MADE-UP\n{c}")] {
            let message = code_message(&value);
            let text = render(&message).unwrap();
            let kept = value.replace(c, "");
            assert!(text.ends_with(&format!("{FSI}{kept}{PDI}")), "{text:?}");
            assert_eq!(
                text.matches(['\u{2068}', '\u{2069}']).count(),
                2,
                "{text:?}"
            );
            assert_eq!(message, code_message(&value));
        }
    }
}

/// A name in Arabic or Hebrew comes through whole, also with the plain direction marks U+200E, U+200F and U+061C and
/// the joiners U+200C and U+200D. (Break: every invisible character taken out.) Synthetic values only.
#[test]
fn an_arabic_or_hebrew_argument_is_unchanged() {
    for value in [
        "\u{645}\u{62b}\u{627}\u{644}",
        "\u{5d3}\u{5d5}\u{5d2}\u{5de}\u{5d4}",
        "\u{5d3}\u{200f}-\u{200e}1 \u{61c}\u{645}\u{200c}\u{62b}\u{200d}",
    ] {
        let text = render(&code_message(value)).unwrap();
        assert!(text.ends_with(&format!("{FSI}{value}{PDI}")), "{text:?}");
    }
}

/// Hostile markup is not changed by Fluent: it is isolated, and the page that shows it escapes it
/// (the unit tests of `message_page.rs`).
#[test]
fn an_argument_keeps_its_text_between_the_marks() {
    let hostile = "<script>alert(\"x\")</script>";
    let text = render(&code_message(hostile)).unwrap();
    assert!(text.ends_with(&format!("{FSI}{hostile}{PDI}")), "{text:?}");
}

/// Isolation is Fluent's default: the loader's own code neither turns it off nor builds the bundle
/// through a `customise` closure (which is where `set_use_isolating(false)` would stand).
#[test]
fn the_loader_does_not_turn_isolation_off() {
    let source =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/i18n.rs")).unwrap();
    let code: String = source
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(code.contains("static_loader!"), "the loader was not found");
    for never in ["set_use_isolating", "customise", "customize"] {
        assert!(!code.contains(never), "src/i18n.rs says {never}");
    }
}
