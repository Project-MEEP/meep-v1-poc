# PLAN-06: Text normalization and character counting

- **ID:** PLAN-06
- **Status:** Confirmed
- **Date:** 2026-11-19
- **Confirmed:** 2026-12-29 by the owner for both packages
- **Owner:** Owner

## Decision

Normalize to NFC with `unicode-normalization` 0.1.26, then count user-perceived characters as extended grapheme clusters with `unicode-segmentation` 1.14.0. Both use Unicode 18.0.0. Pin the pair and test that their table versions match. The previously proposed segmentation version 1.13.3 uses Unicode 17, which counts U+05C8 after a base letter as a separate grapheme. Unicode 18 treats it as an extending mark. That difference can change whether a name fits at the limit.

Bound work before normalization by the existing 16,384-byte whole-form ceiling in [local access](../../specs/002-foundation/contracts/local-access.md) (MAX_FORM_BYTES). A single submitted value cannot exceed the entire form. This bounds buffering of combining marks. Apply the actual field limits (NAMES-03, SEC-05) after NFC and spacing (FR-004). Store an accent-folded match key separately.

## Alternatives considered

`chars().count()` or byte length (miscounts combined characters); `icu_segmenter` 2.4.0 (larger, locale-aware; revisit for later languages).

## Notes

Makes "María" count as 5 either way and keeps other scripts from hitting limits early. Open: the accent-folding algorithm and test cases.
