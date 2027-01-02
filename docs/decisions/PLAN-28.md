# PLAN-28: Logging design (foundation)

- **ID:** PLAN-28
- **Status:** Confirmed (owner, 2026-11-20, as proposed)
- **Date:** 2026-11-20
- **Owner:** Owner; implements LOG-01 (Confirmed)

## Decision

History log = the change log with fields `record_alias`, `actor`, `outcome`. Diagnostic log = a second encrypted database under an HKDF subkey of the store key, fixed columns, oldest rows dropped at a size cap (default 5 MiB). Record aliases come from a vowel-free alphabet of 25 symbols in two groups of four, unique at save (D41-A, D42-A, which replaced "32-symbol" and "three or four"). Before the store key exists, diagnostics go to a size-capped plaintext boot log of fixed error codes and timestamps only, moved into the encrypted Diagnostic log after unlock and then cleared (LOG-01 item 3). A typed `log` module is the only way to log; CI scripts ban other logging calls.

## Update 2026-12-30

The boot log (owner): a crash line also names the file and line of Meep's own code (LOG-01 item 3).

## Update 2027-01-01

**One set of levels (owner, button card):** "one seriousness level per message that the log uses too". An entry's level is the severity of the message its code goes with (ERR-01 item 7); the log has no levels of its own any more.

## Alternatives considered

- A plain-text rotating file: rejected, it would not be at the store's protection level (LOG-01 item 3).
- Putting diagnostics in the main database: rejected, a size-capped churning table would add free-page and file-size noise to the store the destruction proof scans (FR-010); a separate file keeps that proof simple.
- The `tracing` or `log` library instead of our own module (written down 2027-01-01; **Proposed** as the reason for a choice that stands): not used, because both record any value that has a text form, and LOG-01 item 6 forbids free text. Our module refuses it when compiling. A library would also not replace the encrypted file.
- Alias derived from the record id by hashing: rejected, LOG-01 item 5 forbids deriving it from anything; it is random and stored.
