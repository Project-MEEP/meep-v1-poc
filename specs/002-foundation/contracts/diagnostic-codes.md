# Contract: Diagnostic codes (foundation)

The registry of every diagnostic code the foundation can produce (ERR-01, NAMING.md section 2). A code is `E-<AREA>-<CONDITION>`, uppercase, with every multi-word condition hyphenated. It is the `Display` text of its `Error` variant (`Error::diagnostic_code()`), so it is also what developers and support see in the Diagnostic log and in the owner's exported debug text.

**Rules**

- Codes are permanent: once shipped, a code is never reused for something else and never changes meaning. A removed code stays in this table, marked `Removed`.
- A code never holds record content, a key, a name or a path.
- The owner never sees prose from `Display` or `Debug` (R10). The owner sees the message in the last column. Programmer errors share `internal-error`, which shows the code itself.
- A test (`crates/meep-core/tests/errors.rs`) fails if a code in the code is missing here or listed twice.

| Code | Variant | Meaning | Owner message ID |
|---|---|---|---|
| `E-ADDRESS-SEGMENT-COUNT` | `AddressInvalid` (`WrongSegmentCount`) | The address does not have exactly five parts | `address-invalid-segments` |
| `E-ADDRESS-SEGMENT-CHARS` | `AddressInvalid` (`BadSegment`) | A part does not start with a letter or holds a character other than letters, digits or hyphens | `address-invalid-segment` |
| `E-ADDRESS-UNREGISTERED` | `AddressInvalid` (`Unregistered`) | The address is well formed but no feature registered it (FOUND-13) | `internal-error` |
| `E-ADDRESS-ALREADY-REGISTERED` | `AddressInvalid` (`AlreadyRegistered`) | A feature registered the same address twice (a programmer error) | `internal-error` |
| `E-STORE-READ-ONLY` | `StoreReadOnly` | A write was attempted on a read-only store | `store-read-only` |
| `E-STORE-WRITE-FAILED` | `StoreFailed` | A save, delete or append failed and nothing was changed; carries a content-free `Cause` | `save-failed` |
| `E-RECORD-STALE` | `Stale` | The record changed since it was read | `record-changed` |
| `E-RECORD-NOT-FOUND` | `NotFound` | No such record | `record-not-found` |
| `E-RECORD-UNREADABLE` | `Unreadable` | One record cannot be decrypted or validated | `record-unreadable` |
| `E-RECORD-DELETED` | `RecordKeyDestroyed` | The record's key was destroyed (the record was deleted) | `record-deleted` |
| `E-KIND-EXISTS` | `KindExists` | The event kind is already registered (programmer error) | `internal-error` |
| `E-KIND-UNKNOWN` | `UnknownKind` | The event kind is not registered (programmer error) | `internal-error` |
| `E-DETAIL-REFUSED` | `DetailRefused` | A detail key is not allowed for this event kind; the `DetailKey` goes to the Diagnostic log only (programmer error) | `internal-error` |
| `E-HISTORY-UNVERIFIED` | `ChainBroken` | The history chain does not verify; carries the first broken entry number | `history-does-not-verify` |
| `E-STORE-KEY-REJECTED` | `StoreKeyRejected` | No key, a wrong key, or a file that is not a Meep store; SQLCipher cannot tell these apart, and telling them apart would reveal something about the file (FR-003) | `store-wrong-key` |
| `E-STORE-MISSING` | `StoreMissing` | The store file to open does not exist | `store-unreadable` |
| `E-STORE-EXISTS` | `StoreExists` | Create was asked to write where a store already exists, and refused so nothing is overwritten (programmer error) | `internal-error` |
| `E-STORE-FIRST-RUN-UNPROVEN` | `StoreFirstRunUnproven` | A first-run marker beside a store that start-up cannot prove is an unfinished first run: no key on this computer, records, or history past its first entry; nothing is opened or deleted (XDL8) | `store-first-run-unproven` |
| `E-STORE-OPEN-FAILED` | `StoreOpenFailed` | Creating or opening the store failed for another reason (permission, disk I/O, locked); carries a content-free `Cause` | `store-unreadable` |
| `E-BUILD-TEST-FEATURES` | `TestBuildRefused` | A test-only cargo feature is compiled in (meep-storage `plaintext-test-store`, `in-memory-key-store` or `failpoints`; meep-core `testing` or `failpoints`) and the build is a release build or runs without `MEEP_ALLOW_TEST_FEATURES=1`, so no store is created or opened (FOUND-07 item 3, D13) | `internal-error` |
| `E-STORE-TOO-NEW` | `StoreTooNew` | The store's `format_version`, or its `store.keys` layout, is newer than this Meep opens, so it is not opened and nothing in it is changed (T051, D24) | `store-version-too-new` |
| `E-BACKUP-TOO-NEW` | `BackupTooNew` | A backup's format, or one of its fragments, has a greater major version than this Meep reads, so nothing is read from it and nothing is guessed (FR-039, CHK042) | `restore-version-too-new` |
| `E-BACKUP-DAMAGED` | `BackupDamaged` | A backup file is damaged or incomplete: no readable manifest, or a manifest member that does not read as this version writes it (D91-B) | `restore-backup-damaged` |
| `E-BACKUP-BUILD-REFUSED` | `BackupBuildRefused` | A backup could not be assembled: a duplicate, reserved or malformed fragment ID, data a fragment's own count cannot read, or a snapshot with no change log (programmer error) | `internal-error` |
| `E-BACKUP-FAILED` | `BackupFailed` | An owner backup did not finish: writing, verifying, flushing or naming the file failed, or the target folder could not be read; no backup file was made and the store is unchanged (FR-043, T091) | `backup-failed` |
| `E-BACKUP-RECORDS-LEFT-OUT` | `BackupRecordsLeftOut` | An owner backup was refused because records could not be read: rows the snapshot left out, or records whose read failed while it was written; nothing is written (D145-C, D146-A) | `backup-records-unreadable-interim` (until 7e) |
| `E-RESTORE-BACKUP-UNREADABLE` | `BackupUnreadable` | A supplied backup could not be read to the end: the source itself failed while the check read it, for example because the drive holding it was removed; or a backup another program saved again, not in the shape Meep writes (an archive comment, a split or ZIP64 archive, a central directory that does not end at the end record, entries listed out of file order, or added empty folder entries); nothing is restored and nothing read from it is kept (D170, batch 2 B3 a; the streaming design, condition b; D185) | `restore-backup-unreadable` |
| `E-BACKUP-RECORDS-UNCLAIMED` | `BackupRecordsUnclaimed` | An owner backup was refused because the fragments together did not account for exactly the records the snapshot lists: records no fragment claimed, or claimed twice; nothing is written, nothing is skipped silently (D152; no-silent-skip audit DL27) | `backup-failed` (until D162 gives it its own text) |
| `E-RESTORE-RECORD-UNREADABLE` | `RestoreRecordUnreadable` | Start-up found a restore record that cannot be read: its highest generation is torn, tampered or misnamed, or a name in the record's namespace is no generation number; nothing is opened, changed or deleted (WDP-7c V3 a, D1; R5). Code Confirmed (D170 C1): D167 B2 was drafted as `E-RESTORE-PLAN-UNREADABLE`, renamed when the record replaced the plan | `restore-record-unreadable` |
| `E-RESTORE-TOO-NEW` | `RestoreTooNew` | Start-up found a restore record in a newer format, major or minor (unlike backup data, a record with a newer minor is not read: TPM ruling 10); nothing is changed (WDP-7c N21). Code Confirmed (D170 C2) | `restore-plan-too-new` |
| `E-RESTORE-OTHER-COMPUTER` | `RestoreOtherComputer` | Start-up found an unfinished restore started on another computer; nothing is changed (D157 b, I32) | `restore-other-computer` |
| `E-RESTORE-INCONSISTENT` | `RestoreInconsistent` | Start-up found a restore whose files do not match its record, or that no row of the routing table covers; nothing is changed (WDP-7c Revision 5 section 3). Until 7c2b2 and 7c2b3, also the answer of the rows not built yet (roll back, roll forward, finish, recovery key), which no shipped code can reach | `restore-inconsistent` |
| `E-RESTORE-OLD-STRANDED` | `RestoreOldStranded` | Start-up found, with no restore record, `restore.old/` or `restore.staging/` holding a store file the store folder lacks; nothing is changed and no new store is made over it (WDP-7c N2, I35; R5). Carries the folder's fixed name, which the text shows (D170 B11) | `restore-old-stranded` |
| `E-RESTORE-LEFTOVER-FOLDER` | `RestoreLeftoverFolder` | Start-up found, with no store, `restore.old/` or `restore.staging/` left by an earlier restore and holding no store file; no new store is made beside it, and the folder is named so the owner can be offered its removal (WDP-7c N2; 7c2b1 item 5). Carries the folder's fixed name. Code Confirmed (D170 B9) | `restore-leftover-folder` |
| `E-RESTORE-LEFTOVER-NOT-EMPTY` | `RestoreLeftoverNotEmpty` | The owner action that removes an empty leftover restore folder found something in it, at any depth, when it re-read it under the lock; nothing is removed or changed (7c2b1 item 5). Carries the folder's fixed name. Code Confirmed (D170 B10) | `restore-leftover-not-empty` |
| `E-RESTORE-LEFTOVER-STORE-OPEN` | `RestoreLeftoverStoreOpen` | The owner action that removes an empty leftover restore folder was refused because a Meep holds the store, or the lock cannot be told; nothing is removed or changed (7c2b1 item 5; D186, known issue TXT-01). Carries the folder's fixed name. Code and message ID Confirmed (TPM; D186) | `restore-leftover-store-open` |
| `E-RESTORE-LEFTOVER-REMOVE-FAILED` | `RestoreLeftoverRemoveFailed` | The owner action that removes an empty leftover restore folder could not remove it, or could not flush the store folder after it; the folder is kept and nothing else is changed (7c2b1 item 5; the desk's ruling on #157, known issue TXT-01). Carries the folder's fixed name and, for the diagnostic log only, the I/O kind (as `StoreFailed` does). Code and message ID Confirmed (TPM; D186) | `restore-leftover-remove-failed` |

Not an `Error` variant: `E-CLOCK-NO-LOCAL-OFFSET` is reported once per process when the local offset cannot be determined and times are shown in UTC (D99-A; `meep_core::clock`). It is code only; until the diagnostic log exists, it is dropped.

Not `Error` variants: four codes an owner backup returns in `BackupOutcome::diagnostics` when it still counts as made (`meep_backup::codes`). `E-BACKUP-RECORD-FAILED`: the verified file is in place but recording it failed, so the last-backup time stays older (D98-A). `E-BACKUP-CHANGES-UNKNOWN`: whether a change came after the backup could not be read, so the changes-after messages are shown (the safe direction). `E-BACKUP-STALE-PARTIAL-KEPT`: a `.partial` file left by an earlier crash could not be removed (D103-A; warn, never block). `E-BACKUP-FLUSH-UNCONFIRMED`: the backup has its final name, but a folder flush after publishing failed, so the name may not survive a power loss (warn, never block). Until the diagnostic log exists, the caller drops them.

Not an `Error` variant: `E-PANIC` is the fixed code the panic hook writes (ERR-01 item 1), followed by a repository path and line, or `<dep>` for a panic outside the repository.
