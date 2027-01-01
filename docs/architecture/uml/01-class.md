# UML class diagram: the foundation ports and the record store

- **UML 2.5.1 type:** class diagram (structural), chapters "Structured Classifiers" and "Classification".
- **Mermaid form:** `classDiagram`. Disposition: **Adopt**.
- **Subject:** the MEEP system. The three feature-facing ports of spec 002 (FOUND-01, FR-025, `contracts/ports.md`), the foundation-only `FoundationLog` (FOUND-08), the record envelope (spec 002 US2), the batch types (FOUND-09, FR-058, D61-A), and the open store that hands a checked store to `Records` (T079, T080).
- **Source:** `crates/meep-core/src/ports.rs`, `envelope.rs`, `change_log.rs`; `crates/meep-storage/src/records.rs`, `startup.rs`; `crates/meep-core/src/testing.rs`. Read at `main` 318d371 (first drawn at 9945540).

Rust has no classes. The mapping used here: a `trait` is an «interface», a `struct` is a class, an `enum` is an «enumeration» (or a class with variants when the variants carry data), and `impl Trait for Type` is interface realization.

```mermaid
classDiagram
    direction TB

    class RecordStore {
        <<interface>>
        +save(address, content, provenance, events) Envelope
        +update(id, expected_updated_at, content, events) Envelope
        +read(id) Record
        +list(address_prefix) Vec~Envelope~
        +delete(id, events)
        +apply(changes) Vec~Envelope~
    }
    class ChangeLog {
        <<interface>>
        +register_address(address)
        +register_kind(kind, allowed_details)
        +verify() u64
        +read_log(range) Vec~LogEntryView~
    }
    class FoundationLog {
        <<interface>>
        +append(kind, record, details)
    }
    class KeyCustody {
        <<interface>>
        +purpose_value(record, purpose, input) bytes
        +destroy_record_key(record)
    }

    class Records {
        -store : Store
        -wrap_subkey : Subkey
        -account_id : AccountId
        -registry : Registry
        -access : Access
        +register_address(address)
        +register_kind(kind, allowed)
        +left_out() u64
        +checkpoints_failed() u64
    }
    class OpenStore {
        -store : Store
        -record_wrap : Subkey
        -lock : StoreLock
        -health : Health
        +warnings() Vec~OwnerMessage~
        +into_records(clock) Result~Records~
    }
    class Health {
        <<enumeration>>
        Sound
        HistoryBroken
        Unreadable
    }
    class FakeStore {
        <<testing feature only>>
        +snapshot() FakeSnapshot
        +set_read_only(flag)
    }

    class Envelope {
        +id : RecordId
        +account_id : AccountId
        +address : Address
        +provenance : Provenance
        +created_at : OffsetDateTime
        +updated_at : OffsetDateTime
        +authority() str
    }
    class Provenance {
        <<enumeration>>
        Entered
        Imported
        Restored
    }
    class Record {
        +envelope : Envelope
        +content : bytes
    }
    class Address {
        +parse(text) Address
        +has_prefix(prefix) bool
    }
    class Event {
        +kind : EventKind
        +details : Vec~DetailValue~
    }
    class Change {
        <<enumeration>>
        Save
        Update
        Delete
    }
    class ApplyError {
        +index : usize [0..1]
        +error : Error
    }
    class LogEntryView {
        +seq : u64
        +ts : OffsetDateTime
        +record_alias : String [0..1]
        +actor : Actor
        +outcome : Outcome
        +kind : EventKind
    }
    class Registry {
        +check_address(address)
        +check_details(kind, details)
        +check_events(events)
    }

    Records ..|> RecordStore
    Records ..|> ChangeLog
    Records ..|> FoundationLog
    Records ..|> KeyCustody
    OpenStore *-- "1" Health
    OpenStore ..> Records : into_records
    FakeStore ..|> RecordStore
    FakeStore ..|> ChangeLog
    FakeStore ..|> FoundationLog
    FakeStore ..|> KeyCustody

    Record *-- "1" Envelope
    Envelope --> "1" Address
    Envelope --> "1" Provenance
    Change *-- "0..*" Event
    RecordStore ..> ApplyError : apply returns
    RecordStore ..> Change : applies
    RecordStore ..> Record : returns
    Records *-- "1" Registry
    ChangeLog ..> LogEntryView : returns
```

**What to notice:** features see only three of the four «interface» boxes, because `FoundationLog` is the foundation's own; `Records` is the one production type behind all four, and nothing on a port returns key material. Whether that `Records` can write is decided once, at start-up, by the `OpenStore`'s health.

## Notes

- **Fact:** on `main` 318d371, `Records` realizes `ChangeLog`, all four of its methods (`register_address`, `register_kind`, `verify`, `read_log`; since wave 6a, PR #104). Since T136 it realizes `FoundationLog` too. Every other entry of the stored log is written through module functions in `meep-storage/src/log_store.rs` (`create`, `append`, `chain_end`), called inside the `Records` transactions. Each port method calls the `Records` method of the same name.
- **Fact:** `verify` walks the chain with `meep_core::change_log::verify_chain` over `ChainRow` values and a `ChainHead`, which `log_store` reads from the database (D79-A, PR #110). They are plain data, so they are not drawn.
- `Health` is private to `startup.rs`. `HistoryBroken` carries `first_seq`. A store that is not `Sound` becomes a read-only `Records` (`Access::ReadOnly`, D72-A), and `warnings()` names why (T080, D75-A).
- `Change` is drawn as an enumeration; each variant carries data (`Save { address, content, provenance, events }` and so on). UML would model that as three subclasses of an abstract `Change`. The enumeration form keeps the diagram readable.
- `authority()` always returns `"none"` (spec 002 US2).

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Multiplicity on attributes | Written in the type text, for example `[0..1]` | Not a separate model element |
| Interface realization | `..|>` | Same notation as UML, no loss |
| Package qualification (`meep_core::ports::RecordStore`) | Omitted | See `06-package.md` |
