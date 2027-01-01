//! Canaries in the logs (spec 002 T134, T160; FR-050, LOG-01 item 9; contracts/logging.md, "Canary tests").
//! Made-up names, a street address, a credential and recovery keys go through the product's own API: saves,
//! edits, a delete, an ordinary backup, a restore, a rescue backup and refused calls. Then neither the
//! History log nor the Diagnostic log as the API reads them, nor the text of any error met, nor the raw bytes
//! of any file of the store folder (the boot log and the store's own encrypted file included), holds a
//! canary, as UTF-8 or as UTF-16 LE. Standard output, standard error and a panic are in
//! `log_canaries_child.rs`, which starts a process. Synthetic values only.
#![cfg(feature = "failpoints")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/canary_kit.rs"]
mod canary;
#[path = "support/damage_kit.rs"]
mod damage_kit;
#[path = "support/damaged.rs"]
mod damaged;
#[path = "support/prepare_kit.rs"]
mod kit;
mod support;

use canary::{CONSTANTS, Needles, Seen};

/// The scenario, with its own checks that each surface held something, then the scan.
#[test]
fn no_canary_reaches_a_log_a_log_file_or_an_error_text() {
    let root = tempfile::tempdir().unwrap();
    let seen = canary::run(root.path());
    assert_eq!(seen.leaks(), Vec::<String>::new());
}

fn with_canaries() -> Seen {
    let mut seen = Seen::default();
    for text in CONSTANTS {
        seen.canary(text);
    }
    seen.recovery_key("1234567 8901234 5678901");
    seen
}

/// The control: the scan finds every canary, in both encodings, in a text and in raw bytes.
#[test]
fn the_scan_finds_each_canary_in_both_encodings() {
    let seen = with_canaries();
    let needles = Needles::of(&seen.canaries);
    for text in &seen.canaries {
        let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for bytes in [text.as_bytes().to_vec(), wide] {
            let mut haystack = b"\x00padding ".to_vec();
            haystack.extend(&bytes);
            haystack.extend(b" padding");
            assert!(!needles.hits(&haystack).is_empty(), "{text}");
        }
    }
    assert!(
        needles
            .hits(b"nothing of the kind, in either encoding")
            .is_empty()
    );
}

/// The control for each surface: a canary planted in it is reported, and only then.
#[test]
fn the_scan_reports_a_canary_in_each_surface() {
    let wide: Vec<u8> = canary::STREET
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert!(with_canaries().leaks().is_empty());
    let plant: [fn(&mut Seen, &str); 5] = [
        |s, c| s.history.push(format!("entry {c}")),
        |s, c| s.diagnostic.push(format!("entry {c}")),
        |s, c| s.errors.push(format!("error {c}")),
        |s, c| s.files.push(("boot.log".into(), c.as_bytes().to_vec())),
        |s, c| {
            s.streams
                .push(("standard error".into(), c.as_bytes().to_vec()))
        },
    ];
    for plant in plant {
        let mut seen = with_canaries();
        plant(&mut seen, canary::CREDENTIAL);
        assert_eq!(seen.leaks().len(), 1, "{:?}", seen.leaks());
    }
    let mut seen = with_canaries();
    seen.files.push(("store.db".into(), wide));
    assert_eq!(seen.leaks().len(), 1);
}
