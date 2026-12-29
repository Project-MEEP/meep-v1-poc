//! T019, FR-001a/b, FR-004. A spy for PLAN-06 verifies the order and inputs of
//! the two Unicode operations. These are contract tests, not Unicode conformance tests.
#![allow(clippy::unwrap_used)]
use meep_core::text::{Limits, TextError, Unicode, normalize};

struct Vector<'a> {
    raw: &'a str,
    nfc: &'a str,
    collapsed: &'a str,
    graphemes: usize,
}

impl Unicode for Vector<'_> {
    fn nfc(&self, text: &str) -> String {
        assert_eq!(text, self.raw);
        self.nfc.to_owned()
    }
    fn grapheme_count(&self, normalized: &str) -> usize {
        assert_eq!(normalized, self.collapsed);
        self.graphemes
    }
}

#[test]
fn id09_preserves_accents_hyphens_and_apostrophes() {
    let raw = "  Mari\u{301}a   Jose\u{301}-Garci\u{301}a'López  ";
    let collapsed = "María José-García'López";
    let spy = Vector {
        raw,
        nfc: "  María   José-García'López  ",
        collapsed,
        graphemes: 23,
    };
    assert_eq!(normalize(raw, Limits::Part, &spy).unwrap(), collapsed);
}

#[test]
fn names03_both_forms_of_maria_count_as_five() {
    for raw in ["Mari\u{301}a", "María"] {
        let spy = Vector {
            raw,
            nfc: "María",
            collapsed: "María",
            graphemes: 5,
        };
        assert_eq!(normalize(raw, Limits::Part, &spy).unwrap(), "María");
    }
}

#[test]
fn sec05_byte_cap_applies_after_nfc_in_both_directions() {
    let raw = "e\u{302}\u{301}".repeat(128);
    let nfc = "ế".repeat(128);
    let spy = Vector {
        raw: &raw,
        nfc: &nfc,
        collapsed: &nfc,
        graphemes: 128,
    };
    assert!(raw.len() > 512 && nfc.len() <= 512);
    assert_eq!(normalize(&raw, Limits::Part, &spy).unwrap(), nfc);
    let raw = format!("J{}", "\u{344}".repeat(128));
    let nfc = format!("J{}", "\u{308}\u{301}".repeat(128));
    let spy = Vector {
        raw: &raw,
        nfc: &nfc,
        collapsed: &nfc,
        graphemes: 1,
    };
    assert!(raw.len() <= 512 && nfc.len() > 512);
    assert_eq!(
        normalize(&raw, Limits::Part, &spy),
        Err(TextError::TooManyBytes)
    );
}

#[test]
fn names03_inclusive_caps_and_empty_after_trimming() {
    for (limits, count, bytes) in [(Limits::Part, 128, 512), (Limits::FullName, 384, 1536)] {
        let blank = Vector {
            raw: "   ",
            nfc: "   ",
            collapsed: "",
            graphemes: 0,
        };
        assert_eq!(normalize("   ", limits, &blank), Err(TextError::Empty));
        for length in [count - 1, count, count + 1] {
            let text = "J".repeat(length);
            let spy = Vector {
                raw: &text,
                nfc: &text,
                collapsed: &text,
                graphemes: length,
            };
            let want = if length <= count {
                Ok(text.clone())
            } else {
                Err(TextError::TooManyCharacters)
            };
            assert_eq!(normalize(&text, limits, &spy), want);
        }
        for length in [bytes - 1, bytes, bytes + 1] {
            // One or two starters, then two-byte combining marks to reach the exact length.
            let starters = 2 - length % 2;
            let text = format!(
                "{}{}",
                "J".repeat(starters),
                "\u{301}".repeat((length - starters) / 2)
            );
            assert_eq!(text.len(), length);
            let spy = Vector {
                raw: &text,
                nfc: &text,
                collapsed: &text,
                graphemes: starters,
            };
            let want = if length <= bytes {
                Ok(text.clone())
            } else {
                Err(TextError::TooManyBytes)
            };
            assert_eq!(normalize(&text, limits, &spy), want);
        }
    }
}

#[test]
fn fr001c_tabs_and_control_line_breaks_are_refused() {
    for raw in [
        "\t",
        "Jordan\tRivera",
        "Jordan\nRivera",
        "Jordan\rRivera",
        "Jordan\r\nRivera",
        "Jordan\u{85}Rivera",
    ] {
        let spy = Vector {
            raw,
            nfc: raw,
            collapsed: raw,
            graphemes: raw.chars().count(),
        };
        for limits in [Limits::Part, Limits::FullName] {
            assert_eq!(
                normalize(raw, limits, &spy),
                Err(TextError::ControlCharacter)
            );
        }
    }
}

#[test]
fn fr004_trims_unicode_whitespace_from_both_ends() {
    let raw = " \u{a0}\u{2003}Jordan Rivera\u{202f}\u{3000} ";
    let spy = Vector {
        raw,
        nfc: raw,
        collapsed: "Jordan Rivera",
        graphemes: 13,
    };
    assert_eq!(
        normalize(raw, Limits::FullName, &spy).unwrap(),
        "Jordan Rivera"
    );
}

#[test]
fn fr004_refuses_only_unicode_whitespace_as_empty() {
    for raw in ["\u{a0}", " \u{2003}\u{a0}\u{202f}\u{3000} "] {
        let spy = Vector {
            raw,
            nfc: raw,
            collapsed: "",
            graphemes: 0,
        };
        for limits in [Limits::Part, Limits::FullName] {
            assert_eq!(normalize(raw, limits, &spy), Err(TextError::Empty));
        }
    }
}

#[test]
fn fr004_only_collapses_ordinary_spaces_inside_a_name() {
    let raw = "Jordan   Lee\u{a0}\u{a0}Rivera\u{2003}\u{2003}Okafor";
    let collapsed = "Jordan Lee\u{a0}\u{a0}Rivera\u{2003}\u{2003}Okafor";
    let spy = Vector {
        raw,
        nfc: raw,
        collapsed,
        graphemes: 26,
    };
    assert_eq!(normalize(raw, Limits::Part, &spy).unwrap(), collapsed);
}

#[test]
fn fr001c_controls_are_refused_before_trimming() {
    for raw in ["\tJordan", "Jordan\n", "\u{85}Jordan "] {
        let spy = Vector {
            raw,
            nfc: raw,
            collapsed: "Jordan",
            graphemes: 6,
        };
        assert_eq!(
            normalize(raw, Limits::Part, &spy),
            Err(TextError::ControlCharacter)
        );
    }
}
