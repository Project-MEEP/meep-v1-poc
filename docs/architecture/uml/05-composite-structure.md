# UML composite structure diagram: inside the record store

- **UML 2.5.1 type:** composite structure diagram (structural), chapter "Structured Classifiers" (parts, ports, connectors).
- **Mermaid form:** `flowchart`. The outer subgraph is the structured classifier `Records`; inner nodes are its parts; the nodes named `port:` are its ports, each typed by the interface it provides; arrows are connectors. Disposition: **Deviate**: Mermaid cannot place a port on a boundary or draw a part's multiplicity, so this is a sketch of the structure, not UML notation.
- **Subject:** the MEEP system: the internal structure of `meep_storage::records::Records`, the one production implementation of the record store (spec 002 US2, T062).
- **Question answered:** which parts a record operation passes through between the port and the database.
- **Source:** `crates/meep-storage/src/records.rs` (struct `Records` and its `impl` blocks), `startup.rs` (`OpenStore::into_records`). Read at `main` 318d371 (first drawn at 9945540).

```mermaid
flowchart LR
    feature["names feature<br/>(spec 001, a client)"]

    subgraph Records["Records : structured classifier"]
        direction LR
        pRS["port: RecordStore"]
        pCL["port: ChangeLog"]
        pKC["port: KeyCustody"]
        store["store : Mutex of Store<br/>[1]"]
        wrap["wrap_subkey : Subkey<br/>[1]"]
        registry["registry : Mutex of Registry<br/>[1]"]
        clock["clock : Clock<br/>[1]"]
        lock["lock : StoreLock<br/>[0..1]"]
        counters["left_out, checkpoint_owed,<br/>checkpoints_failed : counters"]
    end

    db[("store.db")]

    feature --> pRS
    feature --> pCL
    feature --> pKC
    pRS --> registry
    pRS --> clock
    pRS --> wrap
    pRS --> store
    pKC --> wrap
    pKC --> store
    pCL --> registry
    pCL --> store
    store --> db
    pRS -.-> counters
    pKC -.-> counters
    pCL -.-> counters
```

**What to notice:** all three ports funnel through the same `store` part (one mutex). The two that touch records depend on `wrap_subkey`, so a record key is only ever unwrapped inside this boundary; `ChangeLog` needs no key.

## Notes

- `wrap_subkey` is the record-wrap subkey derived from the data key with HKDF `meep/record-wrap/v1` (see the key hierarchy in `../v1-poc-diagrams.md`). `OpenStore::into_records` hands it over at start-up.
- `lock` is `Some` for a store opened by `startup::start` (it holds `store.lock`, one running copy) and `None` for a store built in tests.
- `registry` holds the registered addresses and event kinds (FOUND-13, D47-A, D52-A). Writes check it before anything is stored.
- `counters`: `left_out` counts rows that `list` skipped (D51-C, D54-A); `checkpoint_owed` and `checkpoints_failed` track the WAL checkpoint after a delete (D56-A). A read-write `Records` starts owing a checkpoint and tries it as it is built, without waiting; a read-only one owes nothing (D71-A).
- `ChangeLog::verify` reads the chain and its head in one snapshot (a savepoint, 6b) and walks it with the core's `verify_chain` (D79-A); `register_address` and `register_kind` write the `registry` part.
- `access` (read-write or read-only) and `account_id` (stamped on every new envelope) are plain attributes, not drawn.
- `KeyCustody::destroy_record_key` also checkpoints the WAL, so it touches the counters too.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Port on the classifier boundary (small square) | Node inside the subgraph, named `port:` | Its position on the boundary |
| Part multiplicity `[0..1]` | Text in the label | Not a model element |
| Connector typed by an association | Plain arrow | The connector's type and end names |
| Delegation connector from port to part | Plain arrow | The «delegate» meaning |
