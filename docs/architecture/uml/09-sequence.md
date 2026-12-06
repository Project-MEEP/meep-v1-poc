# UML sequence diagrams: one directive from draft to merge, and one record save

- **UML 2.5.1 type:** sequence diagram (behavioural), chapter "Interactions".
- **Mermaid form:** `sequenceDiagram`, with `alt`, `loop`, `opt` and `critical` combined fragments. Disposition: **Adopt**.
- **Subjects:** (1) the delivery workflow; (2) the MEEP system: `RecordStore::save` in `meep-storage` (spec 002 US2, T062, FR-006).
- **Question answered:** in what order do the messages go, and where does the flow stop or loop?

## 1. The delivery workflow

```mermaid
sequenceDiagram
    autonumber
    actor Owner
    participant ORC as ORC orchestrator
    participant Fork as Prototype fork of ORC
    participant Builder as Builder session
    participant GH as GitHub PR and CI
    participant Codex as Codex reviewer

    Owner->>ORC: "draft X"
    ORC->>Owner: Directive draft with owner questions and recommendations
    Owner-->>ORC: Answers by decision ID and "prototype X", for example D63-A, prototype T070
    ORC->>Fork: Prototype the EXACT directive text
    Fork->>Fork: Two-sided dry run: tests fail before, pass after
    Fork->>Fork: Fail-closed accept block, PL-61, PL-63, PL-64 walks
    Fork-->>ORC: Dry-run tree and evidence
    ORC->>ORC: Re-check the prototype (PL-46)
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
    ORC->>Owner: Merge request with head SHA and CI result
    Owner-->>ORC: Per-PR merge go
    critical outside 00:00 to 06:00 CT (ENG-04, D35)
        ORC->>GH: Squash-merge pinned to head SHA, no trailers
    end
    ORC->>ORC: Record lessons as PL-NN
```

**What to notice:** the owner opens each stage by name (steps 1, 3, 9 and 20), the builder never talks to the owner or to Codex directly, and the dry-run tree is the yardstick the PR is checked against (step 13).

Answers and a gate often come in one message (step 3). The ORC prototypes an addendum in its own scratch worktree or in a fork; addenda 1507-CT and 1950-CT were done by the ORC itself.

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
        L->>DB: INSERT change_log rows with prev_hash and hash
        R->>DB: commit
        R-->>F: Ok(Envelope)
    end
```

**What to notice:** the record, its key and its log entries land in one transaction, so a crash leaves either all of them or none (FR-006, FOUND-08).

Source for diagram 2: `crates/meep-storage/src/records.rs` (`impl RecordStore for Records`, `transact`, `save_in`), `log_store.rs` (`append`). **Fact:** the steps follow `save_in` in that order on `main` 9945540. A refusal returns before commit, and the dropped transaction rolls back. The failpoints `save.after_record`, `save.after_key` and `save.after_log` (PLAN-18) sit after each insert step.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Execution specifications (activation bars) | Not drawn | Mermaid supports them, but they add noise at this size |
| Interaction use (`ref`) | Not drawn | See `13-interaction-overview.md` |
| Timing constraint on the merge | `critical` fragment with the window in its guard | A true duration constraint `{00:00..06:00}` |
