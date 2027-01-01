# Contract: the severity of every message (FR-033)

**Status: Proposed, every row.** The owner has confirmed the four levels and the failures that FR-032 names (ERR-01 item 7), but no severity for a message. This is the table to review (UIP-5). To confirm or change a row, change its Status or Severity here and the same line in `crates/meep-core/src/ui/severity.rs`.

`crates/meep-core/tests/ui_severity.rs` reads the tables below: every message has one row, and the code gives the severity of that row. The texts are in spec 002, `contracts/owner-messages.md`.

| Level | Rule used here (Proposed) | Messages |
|---|---|---|
| info | It worked, or it is a fact, a label or the next step. Nothing is at risk. | 12 |
| warning | Meep goes on, or asks first. Something is missing, lost or at risk, and the owner should know it. | 26 |
| error | What was asked for did not happen. Meep itself goes on. | 36 |
| blocking | Meep did not start, or the store is not open, or it is open for reading only. | 40 |

## Open questions

1. **A store that is open for reading only.** FR-032 calls it a blocking screen. [shared-elements.md](shared-elements.md), "Where a failure shows", and T030 give it a line at the top of every page. The rows say `blocking`, after FR-032. They are `store-read-only`, `records-missing-readonly`, `history-does-not-verify` and `restore-finished-read-only`.
2. **How long a warning toast stays.** FR-010 covers info, success and error, not warning.

## Info

| Message | Severity | Status | Why |
|---|---|---|---|
| `first-run-confirm` | info | Proposed | What to do next |
| `backup-made` | info | Proposed | It worked |
| `backup-make-another` | info | Proposed | The label of a button |
| `last-successful-backup` | info | Proposed | A fact |
| `restore-same-history` | info | Proposed | A fact |
| `restore-key-not-used` | info | Proposed | A fact |
| `restore-replaced` | info | Proposed | It worked |
| `restore-finished-at-start` | info | Proposed | It worked |
| `recovery-key-confirm` | info | Proposed | What to do next |
| `store-recovered-new-key` | info | Proposed | It worked |
| `recovery-key-id` | info | Proposed | A fact |
| `start-waiting` | info | Proposed | A fact |

## Warning

| Message | Severity | Status | Why |
|---|---|---|---|
| `first-run-restarted` | warning | Proposed | An earlier key opens nothing |
| `store-created-recovery-key` | warning | Proposed | Shown only once, and data can be lost without it |
| `wal-copy-kept` | warning | Proposed | The store is open, but newest changes may be missing |
| `backup-not-encrypted-warning` | warning | Proposed | Before a backup: anyone with the file can read it |
| `rescue-backup-made` | warning | Proposed | It worked, but something is not in it |
| `rescue-backup-already-there` | warning | Proposed | Nothing new was needed, but something is not in the file |
| `backup-changes-after` | warning | Proposed | The backup lacks later changes |
| `backup-nearly-too-large` | warning | Proposed | It worked, but soon it will not |
| `backup-old-history-unknown` | warning | Proposed | It worked, but part of the old history lost its origin |
| `backup-old-history-missing` | warning | Proposed | It worked, but something is not in it |
| `last-successful-backup-none` | warning | Proposed | Nothing protects the data yet |
| `restore-needs-replace-everything` | warning | Proposed | Before a restore: what it replaces |
| `restore-goes-back` | warning | Proposed | Before a restore: what it loses |
| `restore-cannot-compare` | warning | Proposed | Before a restore: the loss cannot be told |
| `restore-other-account` | warning | Proposed | Before a restore: the data of another account. The refusal of a restore that was confirmed only once shows it too |
| `restore-rescue-warning` | warning | Proposed | Before a restore: what is not in the backup |
| `restore-unknown-parts` | warning | Proposed | Before a restore: what will not be restored |
| `restore-later-backups-too-large` | warning | Proposed | Before a restore: later backups will not work |
| `restore-new-recovery-key` | warning | Proposed | Shown only once, and data can be lost without it |
| `restore-replaced-unverified` | warning | Proposed | It worked, but the earlier data may not open again |
| `restore-undone-at-start` | warning | Proposed | The store is open, but the restore did not happen |
| `restore-finished-at-start-unverified` | warning | Proposed | It worked, but the earlier data may not open again |
| `restore-live-unreadable` | warning | Proposed | Before a restore: the loss cannot be told |
| `store-recovered-key-not-stored` | warning | Proposed | The store is open, but the key is asked for again next time |
| `record-delete-backups-note` | warning | Proposed | Before a deletion: what it does not reach |
| `store-in-sync-folder` | warning | Proposed | The store is open, but at risk |

## Error

| Message | Severity | Status | Why |
|---|---|---|---|
| `backup-unconfirmed` | error | Proposed | A failed backup (FR-032) |
| `backup-failed` | error | Proposed | A failed backup (FR-032) |
| `backup-too-large` | error | Proposed | A failed backup (FR-032) |
| `backup-too-large-old-history` | error | Proposed | A failed backup (FR-032) |
| `backup-records-unreadable` | error | Proposed | A failed backup (FR-032) |
| `backup-records-unreadable-interim` | error | Proposed | A failed backup (FR-032) |
| `restore-refused` | error | Proposed | The restore did not happen |
| `restore-version-too-new` | error | Proposed | The restore did not happen |
| `restore-backup-damaged` | error | Proposed | The restore did not happen |
| `restore-backup-unreadable` | error | Proposed | The restore did not happen |
| `restore-leftover-not-empty` | error | Proposed | The folder was not removed |
| `restore-leftover-store-open` | error | Proposed | The folder was not removed |
| `restore-leftover-remove-failed` | error | Proposed | The folder was not removed |
| `restore-leftovers` | error | Proposed | The restore did not happen |
| `restore-path-too-long` | error | Proposed | The restore did not happen |
| `restore-no-computer-id` | error | Proposed | The restore did not happen |
| `restore-store-busy` | error | Proposed | The restore did not happen |
| `restore-store-changed` | error | Proposed | The restore did not happen |
| `restore-no-hard-links` | error | Proposed | The restore did not happen |
| `restore-backup-changed` | error | Proposed | The restore did not happen |
| `restore-mismatch` | error | Proposed | The restore did not happen |
| `restore-no-space` | error | Proposed | The restore did not happen |
| `restore-no-safety-copy` | error | Proposed | The restore did not happen |
| `restore-safety-folder-exists` | error | Proposed | The restore did not happen |
| `recovery-key-mismatch-group` | error | Proposed | The typed key was refused |
| `address-invalid-segments` | error | Proposed | The typed address was refused |
| `address-invalid-segment` | error | Proposed | The typed address was refused |
| `save-failed` | error | Proposed | A failed save (FR-032) |
| `request-refused` | error | Proposed | The request was refused |
| `record-changed` | error | Proposed | The save was refused |
| `record-not-found` | error | Proposed | The item cannot be shown |
| `record-unreadable` | error | Proposed | The item cannot be shown |
| `record-deleted` | error | Proposed | The item cannot be shown |
| `internal-error` | error | Proposed | The action did not finish |
| `recovery-key-group-mistyped` | error | Proposed | The typed key was refused |
| `recovery-key-not-valid` | error | Proposed | The typed key was refused |

## Blocking

| Message | Severity | Status | Why |
|---|---|---|---|
| `store-already-open` | blocking | Proposed | Meep did not start |
| `store-needs-recovery-key` | blocking | Proposed | The store is not open until the key is typed |
| `store-keychain-unreachable` | blocking | Proposed | The store is not open until the key is typed |
| `store-lost-both-keys` | blocking | Proposed | The store cannot be opened |
| `store-wrong-key` | blocking | Proposed | FR-032 names it |
| `store-damaged-readonly` | blocking | Proposed | FR-032 names it |
| `store-damaged-readonly-interim` | blocking | Proposed | FR-032 names it |
| `work-copy-folder-refused` | blocking | Proposed | The store was not opened |
| `work-copy-no-space` | blocking | Proposed | The store was not opened |
| `work-copy-failed` | blocking | Proposed | The store was not opened |
| `work-copy-remove-failed` | blocking | Proposed | The store was not opened |
| `store-original-changed` | blocking | Proposed | The store was not opened |
| `wal-copy-failed` | blocking | Proposed | The store was not opened |
| `store-missing-with-copy` | blocking | Proposed | The store was not opened |
| `work-copy-cleanup-failed` | blocking | Proposed | The store was not opened |
| `store-unreadable` | blocking | Proposed | The store was not opened |
| `store-first-run-unproven` | blocking | Proposed | The store was not opened |
| `store-version-too-new` | blocking | Proposed | The store was not opened |
| `history-does-not-verify` | blocking | Proposed | The store is open for reading only: open question 1 |
| `records-missing-readonly` | blocking | Proposed | The store is open for reading only: open question 1 |
| `restore-record-unreadable` | blocking | Proposed | An interrupted restore; the store was not opened |
| `restore-inconsistent` | blocking | Proposed | An interrupted restore; the store was not opened |
| `restore-old-stranded` | blocking | Proposed | An interrupted restore; the store was not opened |
| `restore-other-computer` | blocking | Proposed | An interrupted restore; the store was not opened |
| `restore-plan-too-new` | blocking | Proposed | An interrupted restore; the store was not opened |
| `restore-leftover-folder` | blocking | Proposed | No store was opened or made |
| `restore-not-undone` | blocking | Proposed | The data cannot be opened now |
| `restore-cannot-tell` | blocking | Proposed | An interrupted restore; the store was not opened |
| `restore-ask-old-key` | blocking | Proposed | The store is not open until the key is typed |
| `restore-ask-new-key` | blocking | Proposed | The store is not open until the key is typed |
| `restore-recovery-failed` | blocking | Proposed | An interrupted restore; the store was not opened |
| `restore-finished-read-only` | blocking | Proposed | The store is open for reading only: open question 1 |
| `store-read-only` | blocking | Proposed | FR-032 names it. The contract "Where a failure shows" gives a read-only store a line at the top instead: open question 1 |
| `launch-check-failed` | blocking | Proposed | Meep did not start |
| `launch-needs-javascript` | blocking | Proposed | Meep did not start |
| `start-no-address` | blocking | Proposed | Meep did not start |
| `start-no-browser` | blocking | Proposed | Meep did not start |
| `start-folder-refused` | blocking | Proposed | Meep did not start |
| `start-no-sign-in` | blocking | Proposed | Meep did not start |
| `start-not-on-macs` | blocking | Proposed | Meep did not start |
