# Data Model: Foundation (v1.0)

Phase 1 output. What the store holds, how keys relate, and the rules that keep it valid. It names no SQL; table shapes are intentions for the implementation tasks. All example data is synthetic.

## Store layout on disk

| Item | Purpose |
|---|---|
| `store.db` | The SQLCipher-encrypted database (all tables below) |
| `store.db-wal` | The database's write-ahead log, created and removed by the database engine |
| `.meep-damaged/` | Reserved inside the store folder for the private encrypted working copy (T103, FR-045). No marker. Cleanup accepts only plain `store.db`, `store.db-wal`, `store.db-shm` and `store.db-journal` files and empty legacy `.meep-owner-probe-<pid>-<counter>` files. Any other entry stops cleanup before deletion. A leftover is cleaned up only when its `store.db`, `store.db-wal` and `store.db-journal` are each the same as the live file or a beginning of it; any other is kept and the owner is told (owner, 2026-12-31, #273). |
| `store.lock` | A lock file the running Meep holds with an operating-system lock (PLAN-19); contains nothing the owner needs |
| `diagnostic.db` | The Diagnostic log (T133): a second SQLCipher database under its own subkey, with `-wal` and `-shm` files while it is open. Made with its first entry, so a store with nothing to log has none. Not part of the store: no backup holds it. A restore moves the earlier store's log into the safety copy (`safety/<UTC>/diagnostic.db`; the owner, 2026-12-30), or leaves it when it cannot be moved whole (contracts/logging.md). Meep replaces a log that is damaged or belongs to an earlier store. `diagnostic.db.new` is a new log, the first one or a replacement, while it is being made. Names **Proposed** |
| `boot.log` | The plaintext boot log (T133): one `<UTC time in whole seconds> <code>` per line, at most 64 KiB; the line of a panic has its place in Meep's own code behind the code (contracts/logging.md). A refused start may write it under the rule in contracts/ports.md. When the open store becomes usable through `into_records`, Meep tries to move the lines to the encrypted log. It removes `boot.log` only after the lines have been stored. `boot.log.new` is the next one while it is being written. Names **Proposed** |
| `store.creating` | Held until recovery key confirmation (#175, FOUND-02). A restart replaces a proven empty unfinished store including its keychain entry and warns about the new key. If proof fails, it refuses and keeps the files. |
| `store.keys.making` | The slot file of a first run until it is whole and flushed; then it becomes `store.keys` (FIRST-01). The setup's clean-up and the discard remove it. Name **Proposed** |
| `backups/` | Default folder for owner backups, with `.partial` files only while one is being written (PLAN-21) |
| `damaged-work/` | Private owner-only working folder used only while a damaged store is examined; empty otherwise, and any leftover is deleted at the next start, unless it holds more than the live data (FR-045, PLAN-20, #273) |

The data key (called the store key elsewhere in this document, FOUND-12) is never stored in the clear: the keychain slot holds a key that unwraps it, and each unlock method has a wrapped copy in `key_slots`. The recovery key is never stored anywhere (FOUND-02).

## Tables

### `store_header` (one row)

| Field | Meaning | Rule |
|---|---|---|
| `store_id` | Random identifier of this store | UUID v4; names the keychain entry and salts the recovery wrap (PLAN-15) |
| `account_id` | The owner's random account ID | UUID v4, same on every record (R9, FR-007); a restore adopts the backup's value (FR-032) |
| `format_version` | Version of the store's own layout | Integer; a newer value than the running Meep understands is refused (not guessed) |
| `created_at` | When the store was created | UTC, RFC 3339 |
| `last_successful_backup_at` | Time of the last verified backup | Written only after a backup is verified and renamed (FR-044); null until the first |

**Layout (owner, 2026-11-28, D9):** `format_version` starts at 1. A store that keeps old history has 2 (**Confirmed**, owner, 2026-12-31): version 1 with the two tables of the old history, written when a restore creates the store. No store is changed from one version to the other. A Meep that knows only version 1 refuses it with `store-version-too-new`, because it would leave the old history out of its backups. The table is `STRICT` and holds exactly one row (`id INTEGER PRIMARY KEY CHECK (id = 1)`). `store_id`, `account_id` and `created_at` are `TEXT NOT NULL` (UUID v4 in hyphenated form; UTC RFC 3339) and `format_version` is `INTEGER NOT NULL`. `last_successful_backup_at` is `TEXT`, NULL until the first verified backup, and is created with the table so the backup task needs no layout change.

### `key_slots` (one row per unlock method, FOUND-12)

| Field | Meaning | Rule |
|---|---|---|
| `slot_id` | Identifier of the slot | Integer, unique |
| `method` | The unlock method | Enum: `keychain`, `recovery` in v1.0; `passkey`, `hardware` later (AUTH-01) |
| `wrapped_data_key`, `wrap_nonce` | The data key encrypted under that method's key | XChaCha20-Poly1305, random nonce never reused; the only copy of the data key in the file (R7, FR-004, FR-055) |
| `key_id` | The short key ID (FR-056) | Digits, non-secret; set for `recovery` slots, null otherwise |
| `created_at` | When the slot was made | UTC, RFC 3339 |

The `keychain` slot's wrapping key is a random 256-bit key held in the operating-system keychain (FR-005); the `recovery` slot's wrapping key comes from the recovery key (PLAN-15, PLAN-29). Adding or replacing a slot rewraps the data key only (FOUND-12).

**Where the slots live (owner, 2026-11-30, D25):** the slots are kept in `store.keys`, a JSON file beside `store.db`, not in the database. They must be read before the database key exists, and adding or replacing a slot must leave every database page unchanged (FR-055). The file holds `format_version` (1), the `store_id` (which names the keychain entry before the store is open) and one entry per slot with the fields above. `wrapped_data_key` is the 32-byte ciphertext followed by the 16-byte tag (96 hex characters), and `wrap_nonce` is 24 random bytes (48 hex characters). Each wrap's associated data is `meep/key-slot/v1`, then the 16 raw bytes of `store_id`, then the method's name, so a slot cannot be moved to another store or method. Nothing in the file is secret on its own.

**After a restore (Proposed, #235):** a `store.keys` that a start rewrote after a restore is accepted on its recovery slot and the store that slot's key opens. Its keychain slot is not proven there, because the key path does not ask the keychain for it. A keychain slot whose wrapped key is garbled costs one more asking for the recovery key, which rewraps the slot (FR-004).

### `records` (one row per record)

| Field | Meaning | Rule |
|---|---|---|
| `id` | Record identifier | UUID v4 (envelope, FR-006) |
| `alias` | Short random name used by logs instead of the id or content | Random, assigned at creation, from a curated character set that cannot spell words or look like names (PLAN-28); unique among records; never derived from content; gone with the row, so a deleted record's alias resolves to nothing (FR-048, R8) |
| `address` | Where the record lives | Five dot-separated segments, validated by the shared checker (R16, FR-008); stored as written, compared case-insensitively |
| `provenance` | Where the record came from | Text from a small set: entered, imported, restored (PLAN-24) |
| `authority` | The statement Meep claims no authority | Always the value `none` (FR-006) |
| `created_at`, `updated_at` | Timestamps | UTC; informational, never used to order the chain (spec edge case) |
| `content_ct`, `content_nonce` | The record's content, encrypted with its own record key | XChaCha20-Poly1305; additional authenticated data binds `id` and `address` so ciphertext cannot be moved to another record |

The account ID is carried by every record through the header, not repeated as unprotected text in each row; the envelope returned to features includes it (FR-006, FR-007).

### `record_keys` (one row per record)

| Field | Meaning | Rule |
|---|---|---|
| `record_id` | The record the key belongs to | Primary key |
| `wrapped_key`, `wrap_nonce` | The 256-bit record key encrypted under the record-wrapping subkey of the store key | Overwritten with zeros and then deleted when the record is deleted (FR-009, FR-010, PLAN-16) |

### `change_log` (append-only)

| Field | Meaning | Rule |
|---|---|---|
| `seq` | Entry number | Starts at 0 with the genesis entry; strictly increasing, no gaps |
| `ts` | Time of the event | UTC, informational |
| `record_alias` | The record concerned, by alias | Null for store-level events; replaces the earlier `record_id` column so the log never carries the id (LOG-01, FR-048) |
| `actor` | Who or what did it | Enum: `owner`, `system` (LOG-01) |
| `outcome` | How it ended | Enum: `ok`, `refused`, `failed` (LOG-01) |
| `kind` | Kind of event | From a registry; each feature registers its kinds and the detail keys each may carry (FR-014, PLAN-17) |
| `details` | Feature-defined details | Only registered keys; never content or keys (FR-014, R8) |
| `prev_hash`, `hash` | The chain links | SHA-256 over the canonical entry body, which includes `prev_hash` (PLAN-17) |

Triggers inside the store refuse any update or delete of a row (FR-013, FR-014).

### `change_log_head` (one row)

Where the chain ends, so verification can tell a chain cut short from a whole one (D66-A, SC-003). Every append moves it in the same transaction as the new entry. A chain whose last entry is not the one named here does not verify (T077).

| Field | Meaning | Rule |
|---|---|---|
| `seq` | The last entry's number | Equals the highest `change_log.seq` |
| `hash` | The last entry's hash | Equals that entry's `change_log.hash` |

**Layout (D66-A):** `STRICT`, exactly one row (`id INTEGER PRIMARY KEY CHECK (id = 1)`), `seq INTEGER NOT NULL CHECK (seq >= 0)`, `hash TEXT NOT NULL CHECK (length(hash) = 64)`. It sits in the same database file as the log: it catches a lost or cut tail from a software fault, a partial copy or a hand edit, and is not meant to stop someone who edits both (FR-013, FR-033).

### `unverified_log_import` (one row per import)

One row for each time a rescue restore imported an old change log, also when no entry came with it. What it says is of that import alone. Null is unknown, and never means whole.

| Field | Meaning | Rule |
|---|---|---|
| `id` | The order of the imports | From 1 without a gap, oldest first, so that a lost row is missed; a lost last row is missed by the `import_count` of the restore's change-log entry |
| `source_as_of` | The as-of time of the rescue backup it came from | UTC; may be null |
| `imported_at` | When it was imported | UTC; may be null |
| `read_to_end` | Whether the rescue read all of that history | 0, 1 or null |
| `too_large` | Whether that history did not fit in the rescue backup, so no entry came | 0, 1 or null |
| `entry_count` | How many entries were imported | May be null; never changed, so fewer rows in the archive mean that some were lost since |

### `unverified_log_archive`

Holds the old change logs that rescue restores imported. It is never part of the live chain, and any place that shows it says it is unverified (FR-031, FOUND-03).

Both tables are `STRICT` and are made only in the new staged store of a restore that brings old history, in the restore's one transaction, which gives that store version 2; every other store has neither. They are read-only: triggers refuse every update and delete, and, from the last row on, every insert, `INSERT OR REPLACE` included. A found value may be of any type, so its column is `ANY`. Two losses are accepted: text that is not UTF-8 comes back as bytes, because the backup gives both in hexadecimal, and a real number that is none is null.

| Field | Meaning | Rule |
|---|---|---|
| `id` | The order found | `INTEGER PRIMARY KEY`; `seq` can repeat |
| `import_id` | The import it came with | A row of `unverified_log_import` |
| `seq` | The entry number as found in the backup | Kept as found; gaps and duplicates are not corrected |
| `ts` | The time as found | Informational only |
| `record_id` | The record concerned, as found | May be null |
| `kind` | The kind of event, as found | Not checked against the registry |
| `details` | The details as found | Kept as text; never interpreted |
| `stored_prev_hash`, `stored_hash` | The links as found | Never recomputed or trusted |
| `actor`, `outcome` | Who, and how it ended, as found | Both null when the backup did not have them; a later rescue then gives them as null, and nothing tells that from a null that was found (T105) |
| `source_as_of` | The as-of time of the rescue backup it came from | UTC |
| `imported_at` | When it was imported | UTC |

### `diagnostic_log` (in `diagnostic.db`, not in the store)

One row per entry of the typed log API (contracts/logging.md); the oldest rows go first at the size cap (default 5 MiB, side files included). `PRAGMA user_version` is its layout, 2. Layout 1 had no `place`; Meep can't use such a log, so a new one takes its place and says that entries are missing (`E-LOG-ENTRIES-LOST`).

| Field | Meaning | Rule |
|---|---|---|
| `seq` | The order of the entries | Integer |
| `at` | Time of the entry | UTC, RFC 3339, whole seconds; informational |
| `boot` | Whether it came from the boot log | 0 no; 1 while the boot log may still hold the line; 2 after that |
| `level`, `code`, `cause`, `detail_key`, `field`, `record_alias`, `rule`, `grapheme_count`, `byte_count`, `script`, `nfc_changed`, `count`, `place` | The entry's members | Only registered codes, closed names and, for a panic, a file of the repository with a line, as `meep_core::log::StoredEntry` writes them |

## Key hierarchy

```text
data_key (32 random bytes)  --- one per store (FOUND-12); only wrapped copies are stored, one per unlock method in key_slots
   |-- HKDF "meep/db-key/v1"          -> the SQLCipher database key
   |-- HKDF "meep/diagnostic-log/v1"  -> the Diagnostic log's database key, used for nothing else
   `-- HKDF "meep/record-wrap/v1"     -> wraps each record key (AAD = record id)

keychain slot wrapping key (32 random bytes)  --- kept in the OS keychain, entry named by store_id; unwraps the data key

recovery_key (digits, PLAN-29)  --- shown once, never stored (FOUND-02)
   `-- HKDF(salt = store_id, "meep/recovery-wrap/v1") -> recovery wrap key; unwraps the data key in the recovery slot

record_key (32 random bytes, one per record)  --- wrapped in record_keys
   `-- HKDF "meep/purpose/<purpose>"  -> purpose subkey (for example an edit fingerprint, NAMES-02)
```

Destroying a record's wrapped key makes its content and every purpose subkey unrecoverable even if the store key later leaks (R8, FR-012).

## Validation rules (each citing the spec)

1. Every record carries the whole envelope; a record missing a field is refused (FR-006).
2. `account_id` is one random value for the store; the label "Alpha" is never an identifier (FR-007).
3. `address` must pass the shared checker: exactly five dot-separated segments, each starting with a letter and holding only letters, digits and hyphens; comparison ignores case (FR-008, R16).
4. Every write operation is one transaction: record, key and log entry land together or not at all (FR-015, PLAN-18).
5. The change log accepts only appends, never carries content or keys, and verifies by recomputing every hash from the genesis entry (FR-013, FR-014).
6. A record's content can be read only with its own key; deleting the key destroys the record (FR-009, FR-010).
7. A store opens only with the unwrapped data key, through the keychain slot or the recovery slot; the file alone reveals nothing (FR-001, FR-003, FR-004).
8. A restore targets an empty store unless the owner chooses "Replace everything"; any breached rule refuses the whole restore (FR-017). "Empty" ignores settings and the log entries they make themselves (spec 010 FR-042, D208): the change log names a record by alias, and `record_created` and `record_updated` carry the address, so they prove whose they are; anything that cannot be proven is not empty.

## State transitions

```text
          (no store)
              | first run: create store key, recovery key (shown once), header, genesis entry
              v
        CLOSED  --- open with store key (silent) or recovery key -->  OPEN (read/write)
           ^                                                           |  |
           |   lock held by another / cannot tell                      |  | close
           +--- refuse (plain message) --------------------------------+  |
                                                                            v
        OPEN --- damaged or chain fails on start --> OPEN READ-ONLY (damaged copy) --> rescue backup
        OPEN --- unreadable --> REFUSED (point to latest owner backup)
        OPEN --- unexpected stop --> next start: lock free; integrity and chain check; open or follow damaged path
```

## Synthetic fixtures used by tests

| Fixture | Used for |
|---|---|
| Record A at `Alpha.Meep.Personal.Identity.Names`, content "synthetic sample A" | Envelope, save, read, delete, backup |
| Record B at `Alpha.Meep.Personal.Notes.Sample`, content "synthetic sample B" | Two-feature backup and restore |
| Addresses with four or six segments, a leading digit, an underscore, a space | Address checker refusals |
| Sentinel content strings and a fixed fake record key | Raw-byte destruction scans |
| A partly corrupted copy of a fixture store | Damaged-store, rescue backup and chain-break tests |
| A fixture owner backup with a newer major format version | Newer-version refusal |

No real personal data and no email addresses appear anywhere.
