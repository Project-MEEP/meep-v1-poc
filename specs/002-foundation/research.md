# Research: Foundation (v1.0)

Phase 0 output. Every technology choice is **Proposed** until the owner confirms its decision record (`docs/decisions/PLAN-13.md` to `PLAN-27.md`). Choices that implement a Confirmed decision say which one. PLAN-01 to PLAN-12 (from the names plan) are treated as Proposed inputs: reused where they fit, refined by a new record where the foundation needs something different, and never rewritten.

## Verification log (2026-11-19)

| Item | Source or method | Result |
|---|---|---|
| Crate names, versions, licenses, last update | crates.io API | All found. `rusqlite` 0.43.0 (MIT), `libsqlite3-sys` 0.40.0, `sqlcipher-src` 420.0.0 (SQLCipher 4.20.0 on SQLite 3.54.1, libtomcrypt 1.18.2; license "MIT AND BSD-3-Clause AND blessing AND WTFPL"), `keyring` 4.2.0, `zip` 9.8.0 (MIT), `schemars` 1.2.3 (MIT), `jsonschema` 0.61.2 (MIT), `serde_json_canonicalizer` 0.4.1 (MIT), `serde_jcs` 0.3.0, `data-encoding` 2.11.1, `subtle` 2.6.1 (**BSD-3-Clause**), `tower` 0.5.3, `tower-http` 0.7.1, `cookie` 0.18.2, `tempfile` 3.27.0, `time` 0.3.55. `fd-lock` 4.0.4 and `fs4` 1.1.0 exist but are not needed (see lock row). `fail` 0.5.1 was last updated in 2022 and is not used. |
| `rusqlite` SQLCipher features | crates.io feature list for `libsqlite3-sys` 0.40.0 | `bundled-sqlcipher` (pulls `sqlcipher-src`), `bundled-sqlcipher-vendored-openssl` (adds `openssl-sys/vendored`), `sqlcipher` (link a system SQLCipher) |
| **SQLCipher build on this PC, `bundled-sqlcipher`** | Throwaway project in the session scratchpad, outside the repo | **Fails**: the build script stops with "Missing environment variable OPENSSL_DIR or OPENSSL_DIR is not set". `sqlcipher-src` mentions a libtomcrypt provider "for targets without a system crypto library", but `libsqlite3-sys` still asks for OpenSSL on Windows MSVC. |
| **SQLCipher build, `bundled-sqlcipher-vendored-openssl`** | Same throwaway project, after installing Strawberry Perl 5.42.3 with `winget` | **Passes on this PC** (cold debug build 7 min 41 s, OpenSSL compiled from source). The program printed `cipher_version=4.20.0 community`, `plaintext_visible_in_file=false` and `open_without_key_fails=true`. Harmless linker warnings (LNK4099, a missing debug-symbol file for OpenSSL). The first attempts failed for two separate reasons, both now understood: no native Perl on the Windows PATH, and the OpenSSL source copy exceeding Windows' 260-character path limit when the project sat in a deeply nested folder. |
| One-running-copy lock | Throwaway project using `std::fs::File::try_lock` (rustc 1.100.0) | **Verified on this PC**: a second process was refused ("lock held by another") while the first held the lock; after the first was hard-killed (a simulated crash) a third process acquired the lock. No crate is needed. |
| Operating-system keychain backends | Sources of `keyring` 4.2.0, `keyring-core` 1.1.0 and the platform store crates; `crates/meep-storage/tests/keyring_spike.rs` run by hand on Windows 11 (T035, 2026-11-29) | **Settled.** The default `v1` feature picks the Windows Credential Manager, the macOS legacy keychain and the Secret Service on Linux; no feature change is needed. Verified on Windows: a synthetic secret is stored, read and deleted, and no entry is left. Windows writes `Enterprise` persistence unless an entry asks for `Local` (owner decision D21). Details in PLAN-15. |
| SQLite and SQLCipher behaviors (WAL recovery on open, `secure_delete`, `wal_checkpoint(TRUNCATE)`, `cipher_integrity_check`) | Documented behavior known to the author | **Not machine-verified in this session.** A behavior-spike task with tests now proves the three load-bearing claims before they are relied on: in-place open can change the file, `cipher_integrity_check` flags a corrupted page, `secure_delete` zeroes freed content (analysis finding M7; PLAN-16, PLAN-20). |
| In-place open of a store with a pending log (T028 a, 2026-11-28) | `crates/meep-storage/tests/engine_behavior.rs` `an_in_place_open_changes_a_store_with_a_pending_log`, run locally on Windows and in CI | **Holds.** A read-write open in place, with the right key and only one read, changed `store.db` and removed its `-wal` and `-shm` when the connection closed (the log was checkpointed). PLAN-20's copy-first rule stands. A wrong key does the same, which is why `open` now proves the key on a read-only connection first (D15-A). |
| `cipher_integrity_check` (T028 b, 2026-11-28) | `engine_behavior.rs` `cipher_integrity_check_flags_a_corrupted_page` | **Holds.** A clean store reports no rows; one changed byte in the third page reports `HMAC verification failed for page 3`. |
| `secure_delete` (T028 c, 2026-11-28) | `engine_behavior.rs` `secure_delete_zeroes_freed_content`, with the control `secure_delete_off_leaves_freed_content`, in the unencrypted test-store run | **Holds.** After a delete and a truncating checkpoint, a planted sentinel is gone from `store.db` and its log; with `secure_delete` off it stays in `store.db`. |
| macOS and Linux SQLCipher builds (T038, 2026-11-29) | CI jobs `build-macos` (macos-latest) and `unit` (ubuntu-latest), with `crates/meep-storage/tests/cipher_build.rs` | **Both build and pass.** SQLCipher 4.20 on each. Crypto provider: `openssl` (vendored) on Windows, `openssl` (system) on Linux, `commoncrypto` on macOS. |
| Standard-library file locking | Rust release notes | `File::lock`, `try_lock` and `unlock` were added to the standard library; confirmed present in the installed 1.100.0 by compiling the spike. |
| License fit with MIT (principle 18) | crate licenses | All MIT, Apache-2.0, BSD-3-Clause or Unicode-3.0 family. `deny.toml` must allow **Unicode-3.0 and BSD-3-Clause** and handle the **blessing** (SQLite public-domain notice) and **WTFPL** terms that `sqlcipher-src` carries; confirm they pass `cargo-deny` or add reviewed exceptions. |

## Spike status

- **Done and verified:** the operating-system lock (works on Windows, releases on a kill); the crate and feature inventory; **the SQLCipher build on Windows through `bundled-sqlcipher-vendored-openssl`**.
- **Done and verified 2026-11-28 (T028):** an in-place open changes a store that has a pending log; `cipher_integrity_check` flags a corrupted page; `secure_delete` zeroes freed content. `Store::open` proves the key on a read-only connection before it opens read-write (D15-A).
- **Windows build prerequisites (verified on this PC, 2026-11-19):**
  1. The Microsoft C++ Build Tools (already installed for Rust).
  2. **Strawberry Perl** (installed with `winget install StrawberryPerl.StrawberryPerl`; the install needed an administrator approval). It must be on the Windows PATH before the build; Git's bash-side Perl does not count and OpenSSL's Windows build should not use it.
  3. The **vendored OpenSSL feature**: `rusqlite` with `bundled-sqlcipher-vendored-openssl`. Plain `bundled-sqlcipher` fails without `OPENSSL_DIR`.
  4. **Keep the build folder path short.** The OpenSSL source tree is copied into the build folder and its longest file path inside is 70 characters; with the fixed folders Cargo adds (69 characters) the total must stay under Windows' 260-character limit, so the `target` folder path must be **121 characters or fewer**. Verified: a scratch folder with a 128-character `target` path failed with "files missing" during OpenSSL's configure step (267 characters in total), `C:\mt` passed (144), and the repository's own `<repo>\target` fits (173). **Enabling Windows long paths did not fix it**: with `LongPathsEnabled` set to 1 (on this PC, 2026-11-19) and `git config core.longpaths true`, the deep scratch build failed the same way, because the OpenSSL build tools (Perl and friends) do not opt in to long paths. The settings are harmless and stay on, but the rule is: keep the repository and its build folder at a short path, or set `CARGO_TARGET_DIR` to a short folder such as `C:\mt`.
  5. A cold build takes several minutes because OpenSSL is compiled from source; CI caches the build (PLAN-14).
- **Windows CI:** a `windows-latest` build job (build plus unit tests) is added to the workflow and the `all-green` gate so Windows-only failures are caught. The runner image already provides Perl 5.42.0, the C++ tools and Rust; it was not run yet because the workspace does not exist.
- **Settled in the scaffold:** the macOS and Linux builds (T038, PLAN-14) and the `keyring` per-platform backends (T035, PLAN-15).

## Decisions

### D1. Workspace layout (PLAN-13)

- **Decision**: four crates: `meep-core` (pure domain and ports), `meep-storage` (encrypted store, keys, lock, damaged-store open, restore), `meep-backup` (archive writer and reader, read-me, schemas, verification), `meep-web` (server shell and message catalog; screens added later by specs 010 and 001). The server and anti-forgery parts of PLAN-07 move into the foundation.
- **Rationale**: keeps the domain testable without a database, keeps backup logic testable against the ports alone, and keeps web types out of the crates an Android wrapper will reuse (R3).
- **Alternatives**: three crates with backup inside storage (smaller, but mixes zip and schema code into the store crate); one crate (fastest, blocks reuse).

### D2. Encrypted store access (PLAN-14, refines PLAN-02)

- **Decision**: `rusqlite` 0.43.0 with `bundled-sqlcipher`, or `bundled-sqlcipher-vendored-openssl` when no system OpenSSL exists (the owner's R2 choice at product level). Open with a raw 256-bit key derived from the store key, WAL journal mode, `synchronous=FULL`, `secure_delete=ON`, foreign keys on.
- **Rationale**: SQLCipher gives whole-file encryption and is the confirmed choice. The spike showed the Windows build needs more than the crate alone.
- **Alternatives**: plain SQLite with application-level encryption of every column (loses whole-file encryption and the header), a different encrypted database (not the owner's choice), linking a system SQLCipher (`sqlcipher` feature; fewer build steps but a second thing to install and version).
- **Decision on the Windows route**: use `bundled-sqlcipher-vendored-openssl`, with the prerequisites in Spike status (Strawberry Perl, the C++ tools, a short build-folder path, and a CI build cache). Linux and macOS builds are to be confirmed in the scaffold.

### Test-only features (FOUND-07)

`plaintext-test-store` (opens the store without encryption so the destruction scan can see page bytes) and `in-memory-key-store` (so tests run on CI runners with no keychain) are cargo features used only by tests. They are never in a default feature set, never enabled in a release build, embed a marker string, are refused at start-up outside a test configuration, and a CI job fails if either appears in a release build or artifact.

### D3. Key hierarchy (PLAN-15, refines PLAN-03, PLAN-04, PLAN-05)

- **Decision**: a random 256-bit store key in the operating-system keychain through `keyring` 4.2.0; a random 256-bit recovery key shown once, presented as digits per PLAN-29 (Confirmed; the plan first proposed base32 groups with `data-encoding`), never stored; an HKDF-SHA-256 (`hkdf` 0.13.0, `sha2` 0.11.1) derivation from the recovery key and the store id to a wrap key that encrypts a copy of the data key in the `recovery` slot (FOUND-12); the database key, the record-wrapping key and the recovery wrap key are separate HKDF subkeys with distinct labels; each record has a random 256-bit record key encrypted under the record-wrapping key with XChaCha20-Poly1305 (`chacha20poly1305` 0.11.0, record id as associated data); purpose subkeys are HKDF outputs of a record key with the label `meep/purpose/<purpose>`; secrets live in `zeroize`-wrapped memory; comparisons use `subtle`. No recovery-key replacement in v1.0 (FOUND-02); a restored store gets a new store key and a new recovery key (FOUND-03).
- **Rationale**: both keys are full-strength random values, so no slow password-stretching function is needed; separate labels mean one derived key cannot stand in for another; per-record keys give R8 its guarantee.
- **Alternatives**: a passphrase-derived recovery key (needs a stretching function and invites weak secrets); a 24-word phrase encoding (friendlier to write down; a close call, left to the owner as a presentation choice); a single key for everything (cannot destroy one record).
- **Open**: exact recovery-key encoding and length as shown to the owner. The per-platform `keyring` backends are settled by T035 (PLAN-15).

### D4. Crypto-shredding and proof (PLAN-16, refines PLAN-04)

- **Decision**: delete runs in one transaction: overwrite the record's wrapped-key row with zeros, delete the row, delete the record, append `record_deleted`; then checkpoint and truncate the write-ahead log; `secure_delete=ON` zeroes freed content. Proof: a test **opens the same code path against an unencrypted database** so page bytes are visible, plants sentinel content and a known fake key, deletes, and scans the raw database file, its log and its free pages for the sentinel and the key; a second test confirms the encrypted store still has no row for the key.
- **Rationale**: SQLCipher encrypts every page, so scanning the encrypted file cannot show whether content survived. The guarantee R8 needs is that content and key are gone even if the store key later leaks, and that is what an unencrypted-mode raw scan demonstrates.
- **Alternatives**: scanning only the encrypted file (cannot prove anything); trusting the database engine's behavior without a test (the spec's Risks table asks for purge tests).
- **Limit (stated plainly)**: this covers what Meep manages. Copies held by the operating system (file-system journals, SSD wear leveling, backups and exports made earlier) are outside it, which is why the spec says earlier backups cannot be recalled (FR-033 in spec 001, FR-010 here).

### D5. Change-log entry and hash chain (PLAN-17)

- **Decision**: entry body encoded with RFC 8785 JSON canonicalization (`serde_json_canonicalizer` 0.4.1, with `serde_jcs` 0.3.0 as the alternative), `hash` = SHA-256 of those bytes, `prev_hash` inside the body, genesis entry at `seq` 0 with 64 zeros, kinds and detail keys registered per feature, triggers refusing updates and deletes, verification that returns the first broken `seq`. Full contract in contracts/change-log-entry.md.
- **Rationale**: canonical encoding makes the hash the same on every platform; an unkeyed chain can be verified by anyone with the file, including a rescue reader; the spec asks for detectable alteration (FR-013), not protection against the key holder.
- **Alternatives**: a keyed chain (HMAC; verification then needs the key, and a damaged store may not have it); a Merkle tree (more than a linear log needs); ordering by timestamp (the spec says timestamps are informational only).

### D6. All-or-nothing writes and crash safety (PLAN-18)

- **Decision**: every record operation is one `BEGIN IMMEDIATE` transaction containing the record, its key and its log entry; WAL mode with `synchronous=FULL`; a failure rolls back and returns `save-failed`; a failpoint hook (a small feature-gated macro, not the stale `fail` crate) lets tests stop the process between steps.
- **Rationale**: SQLite's transaction guarantees give "nothing changes on failure" (FR-015); the failpoint tests prove it, including for restore.
- **Alternatives**: writing record and log separately (can leave a record with no log entry); the `fail` crate (not updated since 2022).

### D7. One running copy (PLAN-19, implements FOUND-04)

- **Decision**: at start, open or create `store.lock` beside the store and call the standard library's `File::try_lock`; hold the file handle for the life of the process; on `WouldBlock` or any error, refuse with `store-already-open`; never read a "who owns this" marker. After an unexpected stop the operating system has already released the lock, so the next start checks the store and the chain before opening normally (FR-034). Amended 2026-12-27 (owner, SEC-08): the start repeats the try for a limited time when it meets a Meep that has had no launch exchange.
- **Rationale**: verified on this PC that the lock is refused while held and free after a hard kill; no crate, no guessing (FOUND-04).
- **Alternatives**: `fs4` 1.1.0 or `fd-lock` 4.0.4 (same OS mechanism with an extra dependency; the API I tried for `fs4` did not match, and the standard library suffices); a PID marker file (the stale-marker problem FOUND-04 rules out).
- **Limit**: network drives and some cloud-synced folders may not honor file locks; the default store location is a local application-data folder, and the documentation says not to place the store on a network share.

### D8. Damaged-store handling (PLAN-20, implements FOUND-03)

- **Decision**: never open the damaged file in place. Copy `store.db` and `store.db-wal` byte-for-byte into a private temporary folder, compute SHA-256 of the original files before and after, and work on the copy, so pending write-ahead-log content is included and the original cannot be changed by recovery steps the database engine performs on open. Then run, in order: key check, `cipher_integrity_check` and `integrity_check`, change-log verification, and a read and validate of every record. Outcomes: normal; read-only damaged (some records or the chain fail); refused (nothing readable). The read-only mode is a Meep mode in which every write operation returns `store-read-only`; the only offered action is the rescue backup. The rescue backup includes only records that decrypt and validate fully, lists the rest, and carries the old log as an unverified archive. The working copy lives in a private owner-only folder, holds only the encrypted store files, is deleted when the session ends, and a copy left by an interrupted session is deleted at the next start (FR-045, SC-017).
- **Amended 2026-12-31 (owner, T104)**: the whole data file is copied only when the read-only start check finds damage, not at every start.
- **Amended 2026-12-31 (owner, #273)**: a leftover copy that holds more than the live data is kept and the owner is told; version 1 has no automatic way back from it. How Meep decides: a leftover copy is deleted only when each of its files is the same as the live file or a beginning of it; any other copy, and one that cannot be read, is kept and the owner is told. Every other leftover is deleted as before.
- **Amended 2027-01-01 (owner, DMG-02)**: when the drive is too broken to copy the files, "Open original, view only": "You can still see and rescue what's readable. MEEP writes nothing to it." The original is opened read-only, only when its files cannot be read whole. Every other reason a copy cannot be made still refuses the start.
- **Rationale**: the database engine can write while opening a log-mode database (even for reading), so any in-place open risks altering the file; a copy plus a hash comparison makes "never modifies" provable (FR-029, SC-012).
- **Alternatives**: opening in place with an immutable flag (ignores log content, so it would miss pending changes); asking the owner to copy files by hand (error-prone).
- **Decided in the analysis fix**: the working copy is owner-only, encrypted-files-only and cleaned up at the next start (FR-045); the key is still required to read it.
- **What a start ends in** (as built, T104; `startup.rs`). What a page may offer is `OpenStore::offered`.

| State | How it is found | Before T104 | Now | Offered |
|---|---|---|---|---|
| First run | No store, no evidence of one | Created; usable once the key is typed back | Same | Nothing until then |
| Sound | Pages, history and missing-record rule pass on the original | Opens read-write | Same, and nothing is copied | Everything |
| Sound, beside a kept copy that differs (#273) | The copy's files are compared with the live ones | Opens read-write and says so | Same | Everything |
| Sound, a restore's last step left | Restore record (Z5) | Opens read-only | Same | Viewing |
| History does not verify, or records missing | The same check | Read-only on the original | Read-only on a private copy; every record is read once | Viewing, rescue backup |
| A page does not verify, some record can be read | The same check | Read-only on the original | The same copy | Viewing, rescue backup |
| Damage found, and the drive returns an error for part of the files, so no whole copy can be made | Hashing or copying the originals | Read-only on the original | Same, on the original, and nothing is written to it: Confirmed (owner, 2027-01-01, DMG-02). Whether any record reads is not judged at the start. A copy left by an earlier check stays and does not block it | Viewing. No rescue backup, which is made from the copy |
| Damage found, and no record can be read | Reading every record of the copy | Read-only on the original | Refused, `store-unreadable` | Nothing |
| The copy cannot be made | Full disk, folder not private (on macOS always, DMG-03), a copy that differs kept (#273) | Not possible | Refused, `work-copy-*` | Nothing |
| Every page and the history pass, but a record does not decrypt | Not looked for at a start | Opens read-write; the record says so when it is read | Same: open question | Everything |
| The data file does not open, or is another store's | Key check, header | Refused, `store-unreadable` (DMG-01) | Same | Nothing |
| No key, wrong key, held by another Meep, newer format, unfinished work | Before the check | Refused with its own text | Same | Nothing |

### D9. Owner backup archive (PLAN-21, implements FOUND-05, FOUND-06)

- **Decision**: `zip` 9.8.0 writes the archive described in contracts/backup-archive-format.md; `schemars` 1.2.3 derives machine-readable schemas from the same serde types the data uses; a manifest carries the format version, as-of time, counts and SHA-256 of every entry; the backup is written to a `.partial` name, verified by re-reading, flushed and renamed; the snapshot is one read transaction so saves continue normally.
- **Rationale**: one archive meets the spec; deriving schemas from the types keeps data and schema from drifting; the temporary-name step means a failure never leaves a file that looks complete.
- **Alternatives**: a folder of files (not one file, harder to move and verify); tar (less familiar to the owner than zip); hand-written schemas (drift).

### D10. Published format description and CI check (PLAN-22)

- **Decision**: the description lives in the repository under `docs/format/`: `READ-ME-FIRST.txt` (the fixed text with placeholders) and one `fragments/<fragment_id>.txt` per feature. The same files are the sources the backup writer renders. A test renders the template with placeholders left intact and compares byte-for-byte with the published files; `docs/format/owner-backup-format.md` is generated by `gen_format_docs` from the same sources and the same test compares it, so no published copy can drift. The existing CI `unit` job runs it, so a mismatch fails the pull request.
- **Rationale**: one source for both the backup and the published copy removes drift by construction, and the test catches a mismatch if someone edits one side.
- **Alternatives**: publishing to a separate website (outside the repository, no pull-request check); generating the docs at release time only (drift can ship).
- **Open for the owner**: a rendered web page of the description can be added later; the repository copy is the authoritative one.

### D11. Restore (PLAN-23, implements FR-017, FR-029 to FR-032, NAMES-05)

- **Decision**: validate everything before writing (every fragment, address and limit), collect all problems, refuse the whole restore if there is one; otherwise apply in one transaction into an empty store or after "Replace everything"; adopt the backup's account ID; create a new store key and recovery key; for a rescue backup, restore readable records only, load the unverified archive, start a fresh chain with `restored_from_rescue_backup`.
- **Rationale**: it is the owner's own rule set; a dry-run validation is what makes "refuse whole, list every problem" possible.
- **Alternatives**: validating while writing and rolling back (cannot list every problem); partial restore (rejected by the spec).

### D12. Address checker, identifiers and time (PLAN-24, refines PLAN-11)

- **Decision**: a small hand-written address parser in `meep-core` following R16; UUID v4 for the store id, account ID and record ids (`uuid` 1.29.3, `rand` 0.10.4); UTC timestamps in RFC 3339 through `time` 0.3.55 with an injectable clock so tests can control time.
- **Rationale**: the grammar is tiny and fully specified; an injectable clock makes the as-of and chain tests deterministic.
- **Alternatives**: a regular-expression crate (extra dependency for one rule); sequential ids (leak ordering, against R9).

### D13. Loopback server and anti-forgery (PLAN-25, implements R5; refines and moves part of PLAN-07)

- **Decision**: `axum` 0.8.9 on `tokio` 1.54.1 with `tower-http` 0.7.1 layers; loopback binding only; Host, Origin and `Sec-Fetch-Site` checks; a per-session random token as an `HttpOnly`, `SameSite=Strict` cookie plus a matching request token (`cookie` 0.18.2); no-store and content-security headers. Contract in contracts/local-access.md.
- **Rationale**: with no sign-in, these checks are the only barrier against other web pages (R5, FR-021).
- **Alternatives**: a random secret in the launch address only (breaks bookmarks and still needs request checks); a sign-in (excluded by R5).
- **Not covered**: other user accounts on the same computer (FOUND-02).

### D14. Owner-facing messages and Fluent (PLAN-26, refines PLAN-08, implements R10)

- **Decision**: every foundation message is a Fluent ID in `crates/meep-web/locales/en/foundation.ftl` with the exact text in contracts/owner-messages.md; typed errors map to IDs; a lint test fails if owner-visible text bypasses the catalog. The two owner-specified texts are asserted exactly.
- **Rationale**: R10 requires all text in message files; fixed wording is a contract, not a style choice.

### D15. Test strategy (PLAN-27, refines PLAN-12)

- **Decision**: unit tests for the master spec's foundation list (envelope on every record, address parser valid and invalid, database will not open without its key, append-only hash-chained log, JSON export and re-import equal, key derivation, theme-independent items out of scope); property tests (`proptest` 1.12.0) for chain verification and backup round trips; failpoint and child-process kill tests for every all-or-nothing claim (save, delete, append, restore, backup, SC-005, SC-015); two-process lock tests (SC-013); raw-byte destruction scans in unencrypted mode (SC-002); before-and-after hash comparison for damaged-store opens (SC-012); Given/When/Then acceptance features with `cucumber` 0.23.0 for the six stories.
- **Rationale**: every spec claim of the form "in 100% of tested cases" needs a test that can fail.

## Design patterns (ENG-01)

Ports and adapters (the three ports, with the store and fakes as adapters); Strategy for fragments (`BackupFragment` implemented per feature); Builder for assembling a backup archive and its read-me; State for the store's modes (closed, open, open read-only, refused); Observer for domain events feeding the log is handled inside the record operations (one transaction), not through a separate bus.

## Remaining open items (none block planning)

1. The macOS and Linux SQLCipher builds. (Windows long paths were enabled on this PC but do not help the OpenSSL build; the working rule is a short build-folder path, see Spike status.) **Closed 2026-11-29 (T038):** both build in CI with no extra setup; the crypto provider differs by platform (PLAN-14 update 2026-11-29).
2. `keyring` per-platform backend features, (the recovery-key presentation is settled by PLAN-29). Settled by T035 (2026-11-29, PLAN-15); the Windows persistence choice is owner decision D21.
3. `cargo-deny` configuration for BSD-3-Clause, blessing and WTFPL.
4. Whether `sqlcipher-src`'s libtomcrypt option can avoid OpenSSL on Windows (not exposed by `libsqlite3-sys` today).
5. The exact text of the fixed READ-ME template, which the owner should review.
