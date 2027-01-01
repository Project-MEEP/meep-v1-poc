# Contract: the severity of every message (FR-033)

**Status: Proposed, every row.** The owner has confirmed the four levels and the failures that FR-032 names (ERR-01 item 7), but no severity for a message. This is the table to review (UIP-5). To confirm or change a row, change it here; a changed severity also changes its line in `crates/meep-core/src/ui/severity.rs`. The status stands only here. A message with a second use has one severity, for its first; the row names the other.

`crates/meep-core/tests/ui_severity.rs` reads the tables below: every message has one row, and the code gives the severity of that row. The texts are in spec 002, `contracts/owner-messages.md`.

| Level | Rule used here (Proposed) | Messages |
|---|---|---|
| info | It worked, or it is a fact, a label or the next step. Nothing is at risk. | 13 |
| warning | Meep goes on, or asks first. Something is missing, lost or at risk, and the owner should know it. A store that can only be read belongs here. | 34 |
| error | What was asked for did not happen. Meep itself goes on. | 37 |
| blocking | Meep did not start, or the store cannot be opened, or not yet. | 35 |

## Answered by the owner

- **A store that can only be read** (2026-12-31, button card): a line at the top of every page, which stays and says why. Blocking screens are for a store that cannot be opened. **Proposed from that:** the messages that say why are `warning`, and show in that line, not as a toast: `store-damaged-readonly`, `store-damaged-readonly-interim`, `records-missing-readonly`, `history-does-not-verify` and `restore-finished-read-only`. `store-read-only` answers a refused write, so it is `error`.

## Open question

**How long a warning toast stays.** FR-010 covers info, success and error, not warning. **Proposed:** until the owner closes it, like an error. By [WCAG 2.2, SC 2.2.1](https://www.w3.org/WAI/WCAG22/Understanding/timing-adjustable.html), a toast that goes away by itself is a time limit when its information cannot be found elsewhere. The tray keeps it, so 8 seconds could pass too; but a notice that cannot be stored is not kept (FR-041), and a warning tells of something missing or at risk, which slow readers and people who use a magnifier must not miss.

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
| `notice-unknown` | info | Proposed | A fact: a notice this version cannot show (a newer Meep's, or damaged), as one neutral sentence |

## Warning

| Message | Severity | Status | Why |
|---|---|---|---|
| `first-run-restarted` | warning | Proposed | An earlier key opens nothing |
| `store-created-recovery-key` | warning | Proposed | Shown only once, and data can be lost without it |
| `store-damaged-readonly` | warning | Proposed | The store can only be read: the line at the top (FR-032) |
| `store-damaged-readonly-interim` | warning | Proposed | The store can only be read: the line at the top (FR-032) |
| `work-copy-kept` | warning | Proposed | The store is open, but newer records may be only in the copy that was kept. Second use: the store was not opened, because the data file does not open or a new check needs the copy's place |
| `wal-copy-kept` | warning | Proposed | The store is open, but newest changes may be missing |
| `history-does-not-verify` | warning | Proposed | The store can only be read: the line at the top (FR-032) |
| `history-from-newer-version` | warning | Proposed | Meep goes on, but this version cannot show some of the history |
| `records-missing-readonly` | warning | Proposed | The store can only be read: the line at the top (FR-032) |
| `backup-not-encrypted-warning` | warning | Proposed | Before a backup: anyone with the file can read it |
| `rescue-backup-made` | warning | Proposed | It worked, but something is not in it |
| `rescue-backup-already-there` | warning | Proposed | Nothing new was needed, but something is not in the file |
| `backup-changes-after` | warning | Proposed | The backup lacks later changes |
| `backup-nearly-too-large` | warning | Proposed | It worked, but soon it will not |
| `backup-old-history-unknown` | warning | Proposed | It worked, but part of the old history lost its origin |
| `backup-old-history-missing` | warning | Proposed | It worked, but something is not in it |
| `last-successful-backup-none` | warning | Proposed | Nothing protects the data yet |
| `restore-needs-replace-everything` | warning | Proposed | Before a restore: what it replaces. Second use: the refusal of a restore that was not confirmed |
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
| `restore-finished-read-only` | warning | Proposed | The store can only be read: the line at the top (FR-032) |
| `restore-live-unreadable` | warning | Proposed | Before a restore: the loss cannot be told |
| `store-recovered-key-not-stored` | warning | Proposed | The store is open, but the key is asked for again next time |
| `record-delete-backups-note` | warning | Proposed | Before a deletion: what it does not reach |
| `store-in-sync-folder` | warning | Proposed | The store is open, but at risk |
| `notice-not-saved` | warning | Proposed | A notice that could not be stored is lost when Meep closes (FR-041) |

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
| `store-read-only` | error | Proposed | A refused write. Second use: a start shows it beside `history-does-not-verify` |
| `request-refused` | error | Proposed | The request was refused |
| `record-changed` | error | Proposed | The save was refused |
| `record-not-found` | error | Proposed | The item cannot be shown |
| `record-unreadable` | error | Proposed | The item cannot be shown |
| `record-deleted` | error | Proposed | The item cannot be shown |
| `internal-error` | error | Proposed | The action did not finish. Second use: a start that failed shows it with a code, and then Meep did not start |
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
| `work-copy-folder-refused` | blocking | Proposed | The store was not opened |
| `work-copy-no-space` | blocking | Proposed | The store was not opened |
| `work-copy-failed` | blocking | Proposed | The store was not opened |
| `work-copy-remove-failed` | blocking | Proposed | The store was not opened |
| `store-original-changed` | blocking | Proposed | The store was not opened |
| `wal-copy-failed` | blocking | Proposed | The store was not opened |
| `store-missing-with-copy` | blocking | Proposed | The store was not opened |
| `work-copy-cleanup-failed` | blocking | Proposed | The store was not opened |
| `store-unreadable` | blocking | Proposed | The store was not opened |
| `store-folder-unreadable` | blocking | Proposed | Meep did not start |
| `store-first-run-unproven` | blocking | Proposed | The store was not opened |
| `store-version-too-new` | blocking | Proposed | The store was not opened |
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
| `launch-check-failed` | blocking | Proposed | Meep did not start |
| `launch-needs-javascript` | blocking | Proposed | Meep did not start |
| `start-no-address` | blocking | Proposed | Meep did not start |
| `start-no-browser` | blocking | Proposed | Meep did not start |
| `start-folder-refused` | blocking | Proposed | Meep did not start |
| `start-no-sign-in` | blocking | Proposed | Meep did not start |
| `start-not-on-macs` | blocking | Proposed | Meep did not start |
