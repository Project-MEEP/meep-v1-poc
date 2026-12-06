# UML package diagram: crates and the modules that matter

- **UML 2.5.1 type:** package diagram (structural), chapter "Packages".
- **Mermaid form:** `flowchart`. Subgraphs are packages (crates), nodes are nested packages (Rust modules), dashed arrows are dependencies. Disposition: **Adapt**. Mermaid has no package (folder-tab) notation; `classDiagram` has `namespace` blocks but cannot draw dependencies between them.
- **Subject:** the MEEP system. The Rust workspace (PLAN-13) as namespaces. 15 modules are drawn, plus one placeholder: the ones on the record path and the start-up path. Test-only modules (`testing`, `test_features`, `failpoint`) and small helpers are left out.
- **Question answered:** which module depends on which, and does any dependency point outward from `meep-core`?
- **Source:** the `use crate::…`, `use meep_core::…` and `use meep_storage::…` lines in each module, and each crate's `Cargo.toml`. Read at `main` 318d371 (first drawn at 9945540).

```mermaid
flowchart TB
    subgraph web["meep-web"]
        refusal["refusal"]
        i18n["i18n"]
    end

    subgraph backup["meep-backup"]
        bk["(no modules yet)"]
    end

    subgraph storage["meep-storage"]
        startup["startup"]
        keychain["keychain"]
        slots["slots"]
        keys["keys"]
        records["records"]
        log_store["log_store"]
        store["store"]
    end

    subgraph core["meep-core"]
        ports["ports"]
        change_log["change_log"]
        envelope["envelope"]
        address["address"]
        errors["errors"]
        messages["messages"]
    end

    refusal -.-> startup
    i18n -.-> messages

    startup -.-> slots
    startup -.-> keychain
    store -.-> log_store
    store -.-> records
    startup -.-> records
    startup -.-> store
    startup -.-> log_store
    slots -.-> keys
    records -.-> keys
    records -.-> log_store
    records -.-> store
    records -.-> ports
    log_store -.-> change_log
    startup -.-> messages

    change_log -.-> ports
    ports -.-> envelope
    envelope -.-> address
    ports -.-> errors
    errors -.-> messages

    bk -.-> core
```

**What to notice:** every arrow that crosses a crate boundary points toward `meep-storage` or `meep-core`, and nothing in `meep-core` points up, so the domain stays free of storage and web types (plan.md, R1, R3).

## Notes

- **Fact:** inside `meep-storage`, `records` and `store` use each other (`store.rs` calls `records::create` and `log_store` while creating the schema). The cycle stays inside one crate; it is a candidate for problem management, not a defect in this diagram.
- **Fact:** since wave 6c (PR #111), `startup` uses `log_store` to run the chain check before the store opens read-write. It is the only drawn module dependency added since 9945540; `startup` also gained `use crate::sql`, which is not drawn.
- `meep-backup` depends on `meep-core` in `Cargo.toml` but has no modules on `main` 318d371, so its arrow starts at a placeholder.
- Not drawn but present: `meep-storage` also has `recovery`, `lock`, `shred`, `sql` and `test_features`; `meep-core` also has `alias`, `clock`, `detail`, `fragment`, `ids`, `failpoint`, `panic_hook` and `testing`; `meep-web` also has `store_dir` and `main`. The class-level detail for the core is in `01-class.md`.
- All of these are plain `use` statements, which are private to the module that writes them. In UML terms that is an «access» (private import), not an «import»; the arrows are left unlabelled because Mermaid draws both the same way.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Package (folder with a tab) | Subgraph or rectangle | The folder shape |
| «import» versus «access» | Unlabelled dashed arrow | The public or private distinction (see the notes) |
| Package merge | Not used | Rust has no equivalent |
