# Contract: the severity of every message (FR-033)

**Status: Confirmed, every row (owner, 2027-01-01, button card).** The owner accepted the levels of all messages as one batch, and can move any message to another level after seeing it in the real screens. A message that is added later starts as Proposed. To confirm or change a row, change it here; a changed severity also changes its line in `crates/meep-core/src/messages.rs`, and with it the level in the Diagnostic log and the first letter of its codes (spec 002, contracts/diagnostic-codes.md). The status stands only here. A message with a second use has one severity, for its first; the row names the other.

`crates/meep-core/tests/ui_severity.rs` reads the tables below: every message has one row, and the code gives the severity of that row. The texts are in spec 002, `contracts/owner-messages.md`.

| Level | Rule used here | Messages |
|---|---|---|
| info | It worked, or it is a fact, a label or the next step. Nothing is at risk. | 60 |
| warning | Meep goes on, or asks first. Something is missing, lost or at risk, and the owner should know it. A store that can only be read belongs here. | 41 |
| error | What was asked for did not happen. Meep itself goes on. | 38 |
| blocking | Meep did not start, or the store cannot be opened, or not yet. | 35 |

## Answered by the owner

- **A store that can only be read** (2026-12-31, button card): a line at the top of every page, which stays and says why. Blocking screens are for a store that cannot be opened. So the messages that say why are `warning`, and show in that line, not as a toast: `store-damaged-readonly`, `store-damaged-readonly-interim`, `records-missing-readonly`, `history-does-not-verify` and `restore-finished-read-only`. `store-read-only` answers a refused write, so it is `error`.
- **How long a warning toast stays** (2027-01-01, button card): "Until I close it", like an error (FR-010). Why it was proposed: by [WCAG 2.2, SC 2.2.1](https://www.w3.org/WAI/WCAG22/Understanding/timing-adjustable.html), a toast that goes away by itself is a time limit when its information cannot be found elsewhere. Neither a failure nor a warning is kept in the tray (FR-012, FR-043), and a warning tells of something missing or at risk, which slow readers and people who use a magnifier must not miss.

## Info

| Message | Severity | Status | Why |
|---|---|---|---|
| `first-run-confirm` | info | Confirmed | What to do next |
| `first-run-title` | info | Proposed | The title of a page |
| `first-run-show-key` | info | Proposed | The label of a button |
| `first-run-finish` | info | Proposed | The label of a button |
| `recovery-key-field` | info | Proposed | The label of a field |
| `meep-open` | info | Proposed | The title of a page |
| `close-meep` | info | Proposed | The label of a button |
| `meep-closed` | info | Proposed | The title of a page |
| `backup-made` | info | Confirmed | It worked |
| `backup-make-another` | info | Confirmed | The label of a button |
| `last-successful-backup` | info | Confirmed | A fact |
| `restore-same-history` | info | Confirmed | A fact |
| `restore-key-not-used` | info | Confirmed | A fact |
| `restore-replaced` | info | Confirmed | It worked |
| `restore-finished-at-start` | info | Confirmed | It worked |
| `recovery-key-confirm` | info | Confirmed | What to do next |
| `store-recovered-new-key` | info | Confirmed | It worked |
| `recovery-key-id` | info | Confirmed | A fact |
| `start-waiting` | info | Confirmed | A fact |
| `log-title` | info | Proposed | A label |
| `log-intro` | info | Proposed | A fact |
| `log-alias-note` | info | Proposed | A fact |
| `log-filter-severity` | info | Proposed | A label |
| `log-filter-code` | info | Proposed | A label |
| `log-filter-area` | info | Proposed | A label |
| `log-filter-time` | info | Proposed | A label |
| `log-filter-any` | info | Proposed | A label |
| `log-time-day` | info | Proposed | A label |
| `log-time-week` | info | Proposed | A label |
| `log-time-month` | info | Proposed | A label |
| `log-severity-info` | info | Proposed | A label |
| `log-severity-warning` | info | Proposed | A label |
| `log-severity-error` | info | Proposed | A label |
| `log-severity-blocking` | info | Proposed | A label |
| `log-filter-apply` | info | Proposed | A label |
| `log-filter-clear` | info | Proposed | A label |
| `log-count` | info | Proposed | A fact |
| `log-column-number` | info | Proposed | A label |
| `log-column-time` | info | Proposed | A label |
| `log-column-time-utc` | info | Proposed | A label |
| `log-column-severity` | info | Proposed | A label |
| `log-column-code` | info | Proposed | A label |
| `log-column-area` | info | Proposed | A label |
| `log-column-record` | info | Proposed | A label |
| `log-column-details` | info | Proposed | A label |
| `log-older` | info | Proposed | A label |
| `log-newest` | info | Proposed | A label |
| `log-empty` | info | Proposed | A fact |
| `log-none-match` | info | Proposed | A fact |
| `log-not-kept` | info | Confirmed | A fact. The owner's list of texts has this level |
| `log-download-csv` | info | Proposed | The label of a link |
| `log-download-markdown` | info | Proposed | The label of a link |
| `log-print` | info | Proposed | The label of a link |
| `log-print-how` | info | Proposed | What to do next |
| `log-print-title` | info | Proposed | The title of a page |
| `log-print-button` | info | Proposed | The label of a button |
| `log-print-back` | info | Proposed | The label of a link |
| `log-made-at` | info | Proposed | A fact |
| `log-made-filter` | info | Proposed | A fact |
| `form-needs-javascript` | info | Proposed | What to do next |

## Warning

| Message | Severity | Status | Why |
|---|---|---|---|
| `first-run-restarted` | warning | Confirmed | An earlier key opens nothing |
| `store-created-recovery-key` | warning | Confirmed | Shown only once, and data can be lost without it |
| `first-run-key-shown-before` | warning | Proposed | Without the saved key the setup has to start again |
| `recovery-key-print` | warning | Proposed | A copy that others can open gives the key away |
| `store-damaged-readonly` | warning | Confirmed | The store can only be read: the line at the top (FR-032) |
| `store-damaged-readonly-interim` | warning | Confirmed | The store can only be read: the line at the top (FR-032) |
| `work-copy-kept` | warning | Confirmed | The store is open, but newer records may be only in the copy that was kept. Second use: the store was not opened, because the data file does not open or a new check needs the copy's place |
| `wal-copy-kept` | warning | Confirmed | The store is open, but newest changes may be missing |
| `history-does-not-verify` | warning | Confirmed | The store can only be read: the line at the top (FR-032) |
| `history-from-newer-version` | warning | Confirmed | Meep goes on, but this version cannot show some of the history |
| `records-missing-readonly` | warning | Confirmed | The store can only be read: the line at the top (FR-032) |
| `backup-not-encrypted-warning` | warning | Confirmed | Before a backup: anyone with the file can read it |
| `rescue-backup-made` | warning | Confirmed | It worked, but something is not in it |
| `rescue-backup-already-there` | warning | Confirmed | Nothing new was needed, but something is not in the file |
| `backup-changes-after` | warning | Confirmed | The backup lacks later changes |
| `backup-nearly-too-large` | warning | Confirmed | It worked, but soon it will not |
| `backup-old-history-unknown` | warning | Confirmed | It worked, but part of the old history lost its origin |
| `backup-old-history-missing` | warning | Confirmed | It worked, but something is not in it |
| `last-successful-backup-none` | warning | Confirmed | Nothing protects the data yet |
| `restore-needs-replace-everything` | warning | Confirmed | Before a restore: what it replaces. Second use: the refusal of a restore that was not confirmed |
| `restore-goes-back` | warning | Confirmed | Before a restore: what it loses |
| `restore-cannot-compare` | warning | Confirmed | Before a restore: the loss cannot be told |
| `restore-other-account` | warning | Confirmed | Before a restore: the data of another account. The refusal of a restore that was confirmed only once shows it too |
| `restore-rescue-warning` | warning | Confirmed | Before a restore: what is not in the backup |
| `restore-unknown-parts` | warning | Confirmed | Before a restore: what will not be restored |
| `restore-later-backups-too-large` | warning | Confirmed | Before a restore: later backups will not work |
| `restore-new-recovery-key` | warning | Confirmed | Shown only once, and data can be lost without it |
| `restore-replaced-unverified` | warning | Confirmed | It worked, but the earlier data may not open again |
| `restore-undone-at-start` | warning | Confirmed | The store is open, but the restore did not happen |
| `restore-finished-at-start-unverified` | warning | Confirmed | It worked, but the earlier data may not open again |
| `restore-finished-read-only` | warning | Confirmed | The store can only be read: the line at the top (FR-032) |
| `restore-live-unreadable` | warning | Confirmed | Before a restore: the loss cannot be told |
| `store-recovered-key-not-stored` | warning | Confirmed | The store is open, but the key is asked for again next time |
| `record-delete-backups-note` | warning | Confirmed | Before a deletion: what it does not reach |
| `store-in-sync-folder` | warning | Confirmed | The store is open, but at risk |
| `log-filter-unknown` | warning | Confirmed | The list is not the one that was asked for |
| `log-unreadable` | warning | Confirmed | The log cannot be seen now |
| `log-too-new` | warning | Confirmed | The log cannot be seen, and nothing is added to it |
| `log-entries-left-out` | warning | Confirmed | Entries are missing from the list |
| `log-file-not-encrypted` | warning | Confirmed | Before a download: anyone with the file can read it |
| `log-print-limited` | warning | Confirmed | Entries are missing from the print view |

## Error

| Message | Severity | Status | Why |
|---|---|---|---|
| `backup-unconfirmed` | error | Confirmed | A failed backup (FR-032) |
| `backup-failed` | error | Confirmed | A failed backup (FR-032) |
| `backup-too-large` | error | Confirmed | A failed backup (FR-032) |
| `backup-too-large-old-history` | error | Confirmed | A failed backup (FR-032) |
| `backup-records-unreadable` | error | Confirmed | A failed backup (FR-032) |
| `backup-records-unreadable-interim` | error | Confirmed | A failed backup (FR-032) |
| `restore-refused` | error | Confirmed | The restore did not happen |
| `restore-version-too-new` | error | Confirmed | The restore did not happen |
| `restore-backup-damaged` | error | Confirmed | The restore did not happen |
| `restore-backup-unreadable` | error | Confirmed | The restore did not happen |
| `restore-leftover-not-empty` | error | Confirmed | The folder was not removed |
| `restore-leftover-store-open` | error | Confirmed | The folder was not removed |
| `restore-leftover-remove-failed` | error | Confirmed | The folder was not removed |
| `restore-leftovers` | error | Confirmed | The restore did not happen |
| `restore-path-too-long` | error | Confirmed | The restore did not happen |
| `restore-no-computer-id` | error | Confirmed | The restore did not happen |
| `restore-store-busy` | error | Confirmed | The restore did not happen |
| `restore-store-changed` | error | Confirmed | The restore did not happen |
| `restore-no-hard-links` | error | Confirmed | The restore did not happen |
| `restore-backup-changed` | error | Confirmed | The restore did not happen |
| `restore-mismatch` | error | Confirmed | The restore did not happen |
| `restore-no-space` | error | Confirmed | The restore did not happen |
| `restore-no-safety-copy` | error | Confirmed | The restore did not happen |
| `restore-safety-folder-exists` | error | Confirmed | The restore did not happen |
| `recovery-key-mismatch-group` | error | Confirmed | The typed key was refused |
| `address-invalid-segments` | error | Confirmed | The typed address was refused |
| `address-invalid-segment` | error | Confirmed | The typed address was refused |
| `save-failed` | error | Confirmed | A failed save (FR-032) |
| `store-read-only` | error | Confirmed | A refused write. Second use: a start shows it beside `history-does-not-verify` |
| `request-refused` | error | Confirmed | The request was refused |
| `page-check-failed` | error | Proposed | The form was not sent, or cannot be |
| `record-changed` | error | Confirmed | The save was refused |
| `record-not-found` | error | Confirmed | The item cannot be shown |
| `record-unreadable` | error | Confirmed | The item cannot be shown |
| `record-deleted` | error | Confirmed | The item cannot be shown |
| `internal-error` | error | Confirmed | The action did not finish. Second use: a start that failed shows it with a code, and then Meep did not start |
| `recovery-key-group-mistyped` | error | Confirmed | The typed key was refused |
| `recovery-key-not-valid` | error | Confirmed | The typed key was refused |

## Blocking

| Message | Severity | Status | Why |
|---|---|---|---|
| `store-already-open` | blocking | Confirmed | Meep did not start |
| `store-needs-recovery-key` | blocking | Confirmed | The store is not open until the key is typed |
| `store-keychain-unreachable` | blocking | Confirmed | The store is not open until the key is typed |
| `store-lost-both-keys` | blocking | Confirmed | The store cannot be opened |
| `store-wrong-key` | blocking | Confirmed | FR-032 names it |
| `work-copy-folder-refused` | blocking | Confirmed | The store was not opened |
| `work-copy-no-space` | blocking | Confirmed | The store was not opened |
| `work-copy-failed` | blocking | Confirmed | The store was not opened |
| `work-copy-remove-failed` | blocking | Confirmed | The store was not opened |
| `store-original-changed` | blocking | Confirmed | The store was not opened |
| `wal-copy-failed` | blocking | Confirmed | The store was not opened |
| `store-missing-with-copy` | blocking | Confirmed | The store was not opened |
| `work-copy-cleanup-failed` | blocking | Confirmed | The store was not opened |
| `store-unreadable` | blocking | Confirmed | The store was not opened |
| `store-folder-unreadable` | blocking | Confirmed | Meep did not start |
| `store-first-run-unproven` | blocking | Confirmed | The store was not opened |
| `store-version-too-new` | blocking | Confirmed | The store was not opened |
| `restore-record-unreadable` | blocking | Confirmed | An interrupted restore; the store was not opened |
| `restore-inconsistent` | blocking | Confirmed | An interrupted restore; the store was not opened |
| `restore-old-stranded` | blocking | Confirmed | An interrupted restore; the store was not opened |
| `restore-other-computer` | blocking | Confirmed | An interrupted restore; the store was not opened |
| `restore-plan-too-new` | blocking | Confirmed | An interrupted restore; the store was not opened |
| `restore-leftover-folder` | blocking | Confirmed | No store was opened or made |
| `restore-not-undone` | blocking | Confirmed | The data cannot be opened now |
| `restore-cannot-tell` | blocking | Confirmed | An interrupted restore; the store was not opened |
| `restore-ask-old-key` | blocking | Confirmed | The store is not open until the key is typed |
| `restore-ask-new-key` | blocking | Confirmed | The store is not open until the key is typed |
| `restore-recovery-failed` | blocking | Confirmed | An interrupted restore; the store was not opened |
| `launch-check-failed` | blocking | Confirmed | Meep did not start |
| `launch-needs-javascript` | blocking | Confirmed | Meep did not start |
| `start-no-address` | blocking | Confirmed | Meep did not start |
| `start-no-browser` | blocking | Confirmed | Meep did not start |
| `start-folder-refused` | blocking | Confirmed | Meep did not start |
| `start-no-sign-in` | blocking | Confirmed | Meep did not start |
| `start-not-on-macs` | blocking | Confirmed | Meep did not start |
