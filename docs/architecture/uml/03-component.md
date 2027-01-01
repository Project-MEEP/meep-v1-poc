# UML component diagram: the four crates and their interfaces

- **UML 2.5.1 type:** component diagram (structural), chapter "Structured Classifiers", section "Components".
- **Mermaid form:** `flowchart`, with «component» stereotypes in the labels, provided interfaces as circles (lollipop) and required interfaces as dashed «use» arrows. Disposition: **Adapt**. Mermaid has no component notation.
- **Subject:** the MEEP system. The Rust workspace (PLAN-13, FOUND-01): `meep-core`, `meep-storage`, `meep-backup`, `meep-web`, and the `tests/acceptance` harness. Features reach the store only through the three ports (FR-025).
- **Source:** the crates' `Cargo.toml` dependencies and `src/lib.rs`; `specs/002-foundation/plan.md`; `contracts/ports.md`. Read at `main` 318d371 (first drawn at 9945540).

```mermaid
flowchart LR
    subgraph web["«component» meep-web (binary + library)"]
        direction TB
        webStart["start-up and refusal reporting<br/>(refusal.rs, store_dir.rs)"]
        webI18n["owner messages, Fluent<br/>(i18n.rs, SEC-05)"]
    end

    subgraph storage["«component» meep-storage"]
        direction TB
        stStartup["startup::start"]
        stRecords["Records"]
        stKeys["keys, slots, recovery, keychain"]
        stLog["log_store"]
    end

    subgraph core["«component» meep-core (no I/O)"]
        direction TB
        corePorts["ports, envelope, address, alias,<br/>change_log, errors, messages<br/>(declares the port traits)"]
        fake["FakeStore<br/>(testing feature only)"]
    end

    backup["«component» meep-backup<br/>(scaffold, US5 later)"]
    accept["«component» tests/acceptance<br/>(cucumber features)"]

    iRS(("RecordStore"))
    iCL(("ChangeLog"))
    iKC(("KeyCustody"))
    iFL(("FoundationLog"))
    iKS(("KeyStore"))

    stRecords --- iRS
    stRecords --- iCL
    stRecords --- iKC
    stRecords --- iFL
    fake --- iRS
    fake --- iCL
    fake --- iKC
    fake --- iFL
    stKeys --- iKS

    webStart -. "«use»" .-> stStartup
    webI18n -. "«use»" .-> corePorts
    stStartup --> stKeys
    stStartup --> stRecords
    stStartup -- "start-up check" --> stLog
    stRecords --> stLog
    backup -. "«use» (Cargo dependency, no calls yet)" .-> corePorts
    accept -. "«use»" .-> stStartup
    accept -. "«use» in-memory double" .-> iKS
    accept -. "«use» slots::read" .-> stKeys
    accept -. "«use» i18n::render" .-> webI18n

    os[("«external» OS keychain")]
    db[("«artifact» store.db<br/>SQLCipher")]
    iKS -. "«use»" .-> os
    stRecords --> db
    stLog --> db
```

**What to notice:** only `meep-storage` reaches `store.db` and the OS keychain; product crates reach storage only through its start-up API or the ports, and only the test harness uses the in-memory key store.

## Notes

- **Fact:** the dependency direction points inward (the Clean Architecture dependency rule): `meep-storage`, `meep-backup` and `meep-web` depend on `meep-core`; `meep-core` depends on no workspace crate. `meep-web` depends on `meep-storage` directly for start-up.
- **Fact:** `meep-web/src/main.rs` is an empty `main` on `main` 318d371; the web crate so far holds start-up refusal reporting, the store folder and the Fluent catalog (spec 002 T039 to T041 area). The loopback shell (US6) is not built.
- **Fact:** `meep-backup` is a scaffold on `main` 318d371 (`src/lib.rs` has no items). It is drawn because the crate exists; its behaviour is spec 002 US5.
- **Fact:** `meep-core` declares the port traits but provides none in production. `Records` provides `RecordStore`, `ChangeLog`, `KeyCustody` and, since T136, `FoundationLog`; the stored log is written through `log_store` functions inside `Records`.
- **Fact:** `startup` uses `log_store` directly: before any read-write connection exists, the start-up check runs `log_store::verify` on a read-only connection (T079, D76-B). The chain walk itself is `meep_core::change_log::verify_chain`, pure code in the core (D79-A). `BackupFragment` (`fragment.rs`) has one implementation, `InterfaceFragment` in `meep-core/src/ui/fragment.rs` (spec 010 T020); it is not drawn.
- `KeyStore` is internal to `meep-storage`: `OsKeyStore` wraps the OS keychain (`keyring-core` and one store crate per platform, PLAN-15, D21-A); `InMemoryKeyStore` exists only with the `in-memory-key-store` test feature (FOUND-07).
- The names feature (spec 001) and the shared UI (spec 010) are not built yet. They will use the ports, never `meep-storage` internals (FOUND-01).

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Component icon and «component» keyword | Keyword in the subgraph title | The icon |
| Provided interface (lollipop) | Circle node joined by a plain line | Ball-and-socket assembly connector |
| Required interface (socket) | Dashed `«use»` arrow | The socket half-circle |
| Ports on the component boundary | Not drawn | See `05-composite-structure.md` for ports |
