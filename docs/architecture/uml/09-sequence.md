# UML sequence diagrams: one directive from draft to merge, one record save, and the start-up check

- **UML 2.5.1 type:** sequence diagram (behavioural), chapter "Interactions".
- **Mermaid form:** `sequenceDiagram`, with `alt`, `loop`, `opt` and `critical` combined fragments. Disposition: **Adopt**.
- **Subjects:** (1) the delivery workflow (STD-02, ENG-05); (2) the MEEP system: `RecordStore::save` in `meep-storage` (spec 002 US2, T062, FR-006); (3) the MEEP system: the start-up check before a store opens (spec 002 US4, T079, T080).
- **Question answered:** in what order do the messages go, and where does the flow stop or loop?

## 1. The delivery workflow

```mermaid
sequenceDiagram
    autonumber
    actor Owner
    participant ORC as ORC orchestrator
    participant Fork as Prototype fork of ORC
    participant TPM as TPM reviewer
    participant Builder as Builder session
    participant GH as GitHub PR and CI
    participant Codex as Codex reviewer

    TPM->>TPM: Write the wave design package: scope, requirements trace, design, tests, D-questions
    TPM->>ORC: Wave design package for the feasibility check
    loop at most two rounds, then the owner decides
        ORC-->>TPM: Feasibility findings
        TPM->>TPM: Revise the package
    end
    ORC->>Owner: The package's D-questions, with recommendations
    Owner-->>ORC: Answers by decision ID: the package is confirmed
    Owner->>ORC: "draft X"
    ORC->>Owner: Directive draft with owner questions and recommendations
    Owner-->>ORC: Answers by decision ID and "prototype X", for example D63-A, prototype T070
    ORC->>Fork: Prototype the EXACT directive text
    Fork->>Fork: Two-sided dry run: tests fail before, pass after
    Fork->>Fork: Fail-closed accept block, PL-61, PL-63, PL-64 walks
    Fork-->>ORC: Dry-run tree and evidence
    ORC->>ORC: Re-check the prototype (PL-46)
    ORC->>TPM: A5 pre-send check request with the dry-run tree
    TPM->>TPM: Replay the patches, run both sides and the accept block on the real base, and match the directive to its design package (A5 item 12)
    TPM-->>ORC: Clear, or findings by line, back to the ORC as drafter (A5)
    Owner->>ORC: "start X", for example D62-A, one PR, start 4d2
    ORC->>Builder: Directive file
    Builder->>GH: Push branch, open draft PR
    GH-->>ORC: all-green and CodeQL pass
    ORC->>GH: Only after green: check PR tree equals dry-run tree, mark ready
    GH->>Codex: Review request (VZ-02)
    loop each finding
        Codex-->>GH: Finding
        ORC->>ORC: Prototype addendum (itself or in a fork), dry run both sides
        ORC->>Builder: Addendum directive
        Builder->>GH: Push fix
        ORC->>GH: Answer and resolve the thread
    end
    ORC->>TPM: Part B audit request
    TPM->>GH: Replay each commit, re-run the accept block, read the AI review gate line
    TPM-->>ORC: Audit result, filed as its own docs PR
    ORC->>Owner: Merge request with head SHA, CI result and the audit result
    Owner-->>ORC: Per-PR merge go
    opt main moved: GitHub merges main into the branch, no conflict
        ORC->>GH: The go holds only with no conflict, the same patch-id, every check green, no open alert, and a review or stated skip in the gate line (ENG-05 item 4, D114-A)
    end
    ORC->>GH: Squash-merge pinned to head SHA, no trailers
    ORC->>ORC: Record lessons as PL-NN
```

**What to notice:** the owner opens each stage by name (steps 6, 7, 9, 18 and 33), the builder never talks to the owner or to Codex directly, and the dry-run tree is the yardstick the PR is checked against (step 16). The TPM checks the order before it is sent (steps 9 to 11) and the build before it merges (steps 23 to 25). It never checks a directive it drafted itself (STD-02 section 2).

Answers and a gate often come in one message (step 9). The ORC prototypes an addendum in its own scratch worktree or in a fork; addenda 1507-CT and 1950-CT were done by the ORC itself.

## 2. The MEEP system: saving one record

```mermaid
sequenceDiagram
    autonumber
    participant F as Feature (names, spec 001)
    participant R as Records
    participant Reg as Registry
    participant K as keys and records crypto
    participant L as log_store
    participant DB as store.db

    F->>R: save(address, content, provenance, events)
    R->>R: writable(), else ReadOnly
    R->>DB: begin transaction
    R->>R: Address::parse(address)
    R->>Reg: check_address, check_events (FOUND-13)
    alt address malformed, or address or event not registered
        Reg-->>R: Error
        R-->>F: Err (transaction dropped, nothing written)
    else registered
        R->>K: generate record key, wrap it under the record-wrap subkey (AAD = id)
        R->>K: seal content (AAD = id and address)
        R->>DB: fresh alias, INSERT records
        R->>DB: INSERT record_keys
        R->>L: append record_created with the address, then the feature's events
        L->>DB: chain_end: last entry and change_log_head
        alt head does not name the last entry (D66-A, D67-A)
            L-->>R: ChainBroken
            R-->>F: Err (transaction dropped, nothing written)
        else head names the last entry
            L->>DB: INSERT change_log rows with prev_hash and hash, move change_log_head
            R->>DB: commit
            R-->>F: Ok(Envelope)
        end
    end
```

**What to notice:** the record, its key, its log entries and the head land in one transaction, so a crash leaves either all of them or none (FR-006, FOUND-08). A log cut or edited outside Meep refuses the write instead of hiding the damage (D67-A).

Source for diagram 2: `crates/meep-storage/src/records.rs` (`impl RecordStore for Records`, `transact`, `save_in`), `log_store.rs` (`append`). **Fact:** the steps follow `save_in` and `log_store::append` in that order on `main` 318d371 (first drawn at 9945540; the head check is wave 6a, PR #104). Before the transaction, `transact` retries any checkpoint still owed after a delete (D56-A); it is not drawn. A refusal returns before commit, and the dropped transaction rolls back. The failpoints `save.after_record`, `save.after_key` and `save.after_log` (PLAN-18) sit after each insert step.

## 3. The MEEP system: the start-up check (a later run)

```mermaid
sequenceDiagram
    autonumber
    participant W as Caller (tests today, the shell in US6)
    participant S as startup::start
    participant K as lock, slots, keychain
    participant St as Store
    participant L as log_store and change_log
    participant R as Records

    W->>S: start(dir, key store, recovery, clock)
    S->>K: take the lock (FR-024)
    alt lock held, or Meep cannot tell
        S-->>W: Refusal AlreadyOpen
    else lock taken, store and slots exist
        S->>K: unwrap the data key (keychain slot, else the recovery key)
        alt no key given, both keys lost, or the wrong key
            S-->>W: Refusal NeedsRecoveryKey, LostBothKeys or WrongKey
        end
        S->>St: open_read_only: prove the key, no read-write connection
        alt too new a format, or not the store this slot file belongs to
            St-->>S: Error
            S-->>W: Refusal Failed
        end
        S->>St: cipher_integrity_check, then quick_check
        opt every page reads
            S->>L: verify: walk the chain to the head in one snapshot (verify_chain)
        end
        alt Sound
            S->>St: drop, then open read-write
            S-->>W: Started Opened (or Recovered with a fresh keychain key)
            W->>R: into_records: ReadWrite, then retry an owed checkpoint (D71-A)
        else HistoryBroken or Unreadable
            S->>St: drop, then hash the files and copy them into the private folder (T104)
            alt the files read whole
                S->>St: read every record of the copy, open the copy read-only
                S-->>W: Started, or refused when no record reads. No key stored (D78-A)
            else the drive returns an error for part of them (DMG-02, Confirmed by the owner 2027-01-01)
                S->>St: open the original read-only, no copy
                S-->>W: Started, view only, on the original. No key stored (D78-A)
            end
            W->>R: into_records: ReadOnly, every change refused
            W->>W: show warnings(): history-does-not-verify and store-read-only, or store-damaged-readonly-interim
        end
    end
```

**What to notice:** nothing can write before the check passes. A store that fails it never gets a read-write connection, so its files stay as they were (FR-029, D76-B), apart from SQLite's index file `store.db-shm` (D77-A). SQLite's own checks come first, so unreadable data is never reported as a broken history (FR-033).

Source for diagram 3: `crates/meep-storage/src/startup.rs` (`start`, `open`, `checked_open`, `health`, `OpenStore::warnings`, `OpenStore::into_records`), `store.rs` (`open_read_only`), `records.rs` (`with_lock`). **Fact:** read at `main` 318d371 (wave 6c, PR #111). Today the callers of `start`, `into_records` and `warnings` are the tests (`tests/crash/unexpected_stop.rs`, `startup_check.rs`, the acceptance harness); `meep-web/src/main.rs` is still empty, so the shell calling them is the US6 target design. The first-run path (`create`) has nothing to check and is not drawn. On the recovery-key path, a store that fails the check returns `Recovered` with `keychain_key_stored: false`, and the owner sees `store-recovered-key-not-stored` as well (D78-A, D89-A).

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Execution specifications (activation bars) | Not drawn | Mermaid supports them, but they add noise at this size |
| Interaction use (`ref`) | Not drawn | See `13-interaction-overview.md` |
