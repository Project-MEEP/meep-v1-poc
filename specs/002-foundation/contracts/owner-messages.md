# Contract: Owner-facing messages (foundation)

Every message the foundation shows or returns, with its Fluent message ID (R10, PLAN-26). The wording is plain language, short sentences, no jargon, each error saying what to do next (spec 001 FR-034 principle, applied here). Text in quotation marks that the owner specified is **fixed and must not be reworded** (FOUND-04, FOUND-06). Variables are written `{name}`. All messages live in `crates/meep-web/locales/en/foundation.ftl`; only English ships in v1.0.

| Fluent ID | When | Text |
|---|---|---|
| `store-already-open` | Another running Meep holds the store, or Meep cannot tell (FR-024, FR-035, FOUND-04) | "Meep may already be open. If it isn't, restart your computer and try again." |
| `store-created-recovery-key` | First run (FR-002) | "Your recovery key is shown below. It is shown only once. Print it or write it down and keep it somewhere safe. If you lose both this key and the one on your computer, your data cannot be recovered." |
| `store-needs-recovery-key` | The normal key is not available (FR-004) | "Meep cannot find the key it keeps on this computer. Enter your recovery key to open your data." |
| `store-lost-both-keys` | Neither key works (FR-004) | "Your data cannot be opened without a key, and there is no way around this. If you have an owner backup, you can restore it into a new store." |
| `store-wrong-key` | Wrong key or no key (FR-003) | "That key does not open this store. Check it and try again." |
| `store-damaged-readonly` | Partly damaged store opened read-only (FR-028, FOUND-03) | "Some of your data could not be read. Meep has opened what it can, and you cannot make changes. You can make a rescue backup of what can be read." |
| `store-damaged-readonly-interim` | The same, until the rescue backup exists (User Story 5): owner decision D75-A. Its text is `store-damaged-readonly` without its last sentence; User Story 5 goes back to `store-damaged-readonly` and removes this ID | "Some of your data could not be read. Meep has opened what it can, and you cannot make changes." |
| `store-unreadable` | Nothing can be read (FR-028) | "Meep cannot read your data file. It has not been changed. Restore your latest owner backup into a new store." |
| `store-first-run-unproven` | A first-run marker beside a store that start-up cannot prove is an unfinished first run, so nothing is opened or deleted (no-data-loss review XDL8) | "Meep found an unfinished first start beside your data, so it did not open or delete anything. Your data is unchanged." **Proposed, interim:** for the owner's D153 batch |
| `store-version-too-new` | The store or its key-slot file was made by a newer version of Meep (T051, D24) | "This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed." |
| `history-does-not-verify` | Chain check fails (FR-033) | "Your history does not verify. The first entry that does not match is number {seq}. The most likely causes are a software fault or the store being edited outside Meep." |
| `backup-not-encrypted-warning` | Making an owner backup (FR-023, FOUND-02) | "This backup is not encrypted. Anyone who has the file can read everything in it. Keep it somewhere safe." |
| `backup-made` | Backup verified and named (FR-043) | "Backup saved. It shows your data as of {time}." |
| `backup-changes-after` | Changes exist after the as-of time (FR-042, FOUND-06) | "Changes you made after {time} aren't in this backup." |
| `backup-make-another` | Action label next to the message above | "Make another backup" |
| `backup-failed` | A backup was interrupted or failed (FR-043) | "The backup did not finish, so no backup file was made. Your data is unchanged. Try again." |
| `backup-records-unreadable` | An owner backup refused because some records could not be read, once the rescue backup exists (7e): owner decisions D145-C, D146-A, D148-A (the count) | "{count} of your records could not be read, so no backup file was made. Your data is unchanged. You can make a rescue backup of what can be read." |
| `backup-records-unreadable-interim` | The same, until the rescue backup exists (D146-A; as D75-A did for `store-damaged-readonly-interim`). Its text is `backup-records-unreadable` without its last sentence | "{count} of your records could not be read, so no backup file was made. Your data is unchanged." |
| `last-successful-backup` | Shown by the Settings screen (FR-044) | "Last successful backup: {time}" |
| `last-successful-backup-none` | No backup yet | "You have not made a backup yet." |
| `restore-needs-replace-everything` | Restoring into a store that holds data (FR-017) | "This store already holds data. Restoring will replace everything in it. Choose \"Replace everything\" to continue." |
| `restore-goes-back` | Before the owner confirms a restore: the live store has `count` entries after the backup's head, in the same account and history (FOUND-10, T159; owner decision D153) | "This backup is {count} changes older than your current data. Restoring it loses those changes." |
| `restore-same-history` | Before the owner confirms a restore: the backup's head is the live store's head (FOUND-10, T159; D153; its id per directive 7c2a Q6) | "This backup holds the same history as your current data." |
| `restore-cannot-compare` | Before the owner confirms a restore: another account, another entry at the backup's head, or a head past the live store's, so no count can be given (FOUND-10, T159; D153; WDP-7c item 12) | "This backup is from a different history than your current data, so Meep cannot say how much would change." |
| `restore-refused` | Any problem found in a backup (FR-017) | "This backup cannot be restored, and nothing was changed. These problems were found: {problems}" |
| `restore-version-too-new` | Newer incompatible format version (FR-039) | "This backup was made by a newer version of Meep and cannot be read by this one. Nothing was changed. Update Meep and try again." |
| `restore-backup-damaged` | A backup file that is damaged or incomplete (owner decision D91-B) | "This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup." |
| `restore-rescue-warning` | Importing a rescue backup (FR-030) | "This is a rescue backup from a damaged store. It does not include: {unreadable}. The old history is kept only as an unverified archive." |
| `restore-new-recovery-key` | After a restore into a new store (FR-032) | "Your data was restored into a new store. The recovery key you had before does not open this new store. Your new recovery key is shown below, once. Keep it somewhere safe." |
| `address-invalid-segments` | Address does not have five segments (FR-008) | "That address must have exactly five parts separated by dots." |
| `address-invalid-segment` | A segment breaks the rule | "Each part of the address must start with a letter and use only letters, numbers and hyphens." |
| `save-failed` | Any save, delete or append failed (FR-015) | "Your change could not be saved, and nothing was changed. Try again." |
| `store-read-only` | A write was attempted on a read-only store | "Your data is open in read-only mode, so changes cannot be saved." |
| `request-refused` | A request fails Host, Origin or token checks (FR-021) | "Meep refused a request that did not come from this computer's own Meep page." |
| `record-changed` | A save was refused because the record changed since it was read (FR-015, ports.md `Stale`) | "This item was changed in another window after you opened it, so your change wasn't saved. Copy anything you typed that you want to keep, then reload to see the latest version and try again." |
| `record-not-found` | The record does not exist (ports.md `NotFound`) | "That item no longer exists. It may have been deleted." |
| `record-unreadable` | One record cannot be decrypted or validated (FR-028, ports.md `Unreadable`) | "This item could not be read. The rest of your data is not affected. You can make a rescue backup of what can be read." |
| `record-deleted` | The record's key was destroyed (FR-010, ports.md `RecordKeyDestroyed`) | "This item was deleted, and Meep can no longer open it. If you made a backup before it was deleted, it is still in that backup." |
| `internal-error` | A programmer error reached the owner: `KindExists`, `UnknownKind` or `DetailRefused` (FR-025) | "Something went wrong inside Meep. If this keeps happening, report this code: {code}" |
| `store-recovered-new-key` | The recovery key opened the store and a fresh key was stored on this computer (FR-004, CHK004) | "Your data is open. Meep has stored a new key on this computer, so next time it opens without your recovery key." |
| `store-recovered-key-not-stored` | The recovery key opened the store, but no fresh key could be stored on this computer (FR-004, D27-A) | "Your data is open, but Meep could not store a new key on this computer. You will be asked for your recovery key next time." |
| `recovery-key-group-mistyped` | A group of a typed recovery key fails its check digit (FR-056, PLAN-29) | "Group {group} of your recovery key has a typing mistake. Check that group and try again." |
| `recovery-key-id` | Shown at every recovery prompt (FR-056, PLAN-29) | "Recovery key ID: {key_id}" |
| `record-delete-backups-note` | The delete confirmation (FR-010, CHK009) | "Backups you made before this deletion still contain this item until you delete those backups." |
| `recovery-key-not-valid` | Typed text is not a recovery key: other characters, the wrong number of digits, or a number too large (FR-056, PLAN-29) | "That doesn't look like a recovery key. A recovery key is 13 groups of 7 digits. Check it and try again." |
| `restore-record-unreadable` | Start-up, after an interrupted restore whose record cannot be read (WDP-7c V3 a, D1; owner decision D167 B2, its ID renamed from the plan's) | "A restore was interrupted, and Meep cannot read its notes, so it has not changed anything. Your earlier data is still in the folder. You can restore your latest backup, or follow the recovery guide." |
| `restore-inconsistent` | Start-up; a restore's files do not match what it recorded (WDP-7c Revision 5 section 3; D167 B3) | "A restore was interrupted and its files do not match what Meep recorded, so Meep has not changed anything, to avoid losing data. Restore your latest backup, or follow the recovery guide." |
| `restore-old-stranded` | Start-up; earlier data was found set aside and not in place (WDP-7c N2, I35; D167 B4). The refusal carries `folder`, which this text does not show yet (build criterion R5; see below) | "Meep found your earlier data set aside by an interrupted restore, and it is not back in place yet. Meep has not changed anything and will not start a new store over it. Follow the recovery guide to put it back." |
| `restore-other-computer` | Start-up; a restore started on another computer (D157 b; D167 B6) | "A restore was started on another computer and must be finished there. Open Meep on that computer to finish it. Meep has not changed this computer's copy of your data." |
| `restore-plan-too-new` | Start-up; a restore record written by a newer Meep (WDP-7c N21; D167 B10) | "A restore was started by a newer version of Meep. Nothing was changed. Update Meep to finish it." |
| `restore-leftover-folder` | Start-up; no store, and a folder left by an earlier restore that holds no store file (WDP-7c N2; 7c2b1 item 5). **Proposed** | "Meep found a folder named {folder} left by an earlier restore, so it has not started a new store beside it. Nothing was changed. If the folder is empty, choose \"Remove the empty leftover restore folder\", then open Meep again." |
| `restore-leftover-not-empty` | The owner chose to remove a leftover restore folder and it is not empty (7c2b1 item 5). **Proposed** | "The folder {folder} is not empty, so Meep did not remove it. Nothing was changed. Follow the recovery guide." |

The five rows from `record-changed` to `internal-error` were added on the owner's instruction (2026-11-21): the four record messages, and one generic message with a diagnostic code (`E-KIND-EXISTS`, `E-KIND-UNKNOWN`, `E-DETAIL-REFUSED`; registry in diagnostic-codes.md) in place of wording for each programmer error. The wording of `record-changed`, `record-not-found`, `record-deleted` and `internal-error` was approved by the owner on 2026-11-22 and is exact (tests assert it). `record-unreadable` is still draft wording. `record-changed` is shown with the owner's typed input still on screen (VAL-01), so they can copy it before reloading.

The five rows from `store-recovered-new-key` to `record-delete-backups-note` were added on the owner's instruction (2026-11-30, D29, T146), with the wording approved by the owner and exact (tests assert it). Where each is shown: `store-recovered-new-key` and `store-recovered-key-not-stored` with a recovery open (`Started::message`); `recovery-key-group-mistyped` and `recovery-key-id` at the recovery prompt (T151, T152); `record-delete-backups-note` in the delete confirmation (spec 001).

The last row, `recovery-key-not-valid`, was added on the owner's instruction (2026-12-01, D38-B), with the wording approved by the owner and exact (tests assert it). It is shown at the recovery prompt (T151, T152) for typed text that is not a recovery key; a mistyped group gets `recovery-key-group-mistyped` instead, one line per group (D39-A).

The five rows from `restore-record-unreadable` to `restore-plan-too-new` are the start-up refusals of an interrupted restore (directive 7c2b, 7c2b1), with the wording the owner confirmed in the D167 batch (B2, B3, B4, B6, B10; exact, tests assert it). `restore-record-unreadable` is B2's text under a new ID, because the record replaced the plan; the ID and its code are Proposed for the next batch. Build criterion R5 says the stranded refusal names the folder; the confirmed B4 text has no place for it, so the refusal carries `folder` (`restore.old` or `restore.staging`) as a value the text does not use yet, and adding `{folder}` to B4 is a question for the owner (TPM: next batch). The two rows `restore-leftover-folder` and `restore-leftover-not-empty` are new and Proposed for the next batch (7c2b1 item 5, EXE ruling): start names a leftover restore folder and offers the owner action "Remove the empty leftover restore folder", and the action's refusal names the folder.

## Planned messages

history-from-newer-version = Some history was written by a newer version of Meep. It is kept unchanged. Update Meep to see it.

## Rules

- The two fixed owner-specified texts are `store-already-open` and `backup-changes-after` (with `{time}`); tests assert them exactly.
- Messages never contain a key, a recovery key (except the one-time display messages, which show it in a separate element), record content, or an implication of an intruder (FR-033).
- `history-does-not-verify` and `store-damaged-readonly` are different messages: one is about history, the other about unreadable data (FR-033). The same holds for `store-damaged-readonly-interim` (D75-A).
- A lint test fails the build if any foundation code path produces owner-visible text that is not one of these IDs (R10).

Any new tray notice adds a NoticeId variant in the same PR; a notice without a variant cannot be dismissed (notice_dismissed logs the NoticeId).
