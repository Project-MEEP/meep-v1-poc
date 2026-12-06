# UML class diagram: the foundation ports and the record store

- **UML 2.5.1 type:** class diagram (structural), chapters "Structured Classifiers" and "Classification".
- **Mermaid form:** `classDiagram`. Disposition: **Adopt**.
- **Subject:** the MEEP system. The three feature-facing ports of spec 002 (FOUND-01, FR-025, `contracts/ports.md`), the foundation-only `FoundationLog` (FOUND-08), the record envelope (spec 002 US2) and the batch types (FOUND-09, FR-058, D61-A).
- **Source:** `crates/meep-core/src/ports.rs`, `envelope.rs`, `change_log.rs`; `crates/meep-storage/src/records.rs`; `crates/meep-core/src/testing.rs`. Read at `main` 9945540.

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
    Records ..|> KeyCustody
    FakeStore ..|> RecordStore
    FakeStore ..|> ChangeLog
    FakeStore ..|> FoundationLog
    FakeStore ..|> KeyCustody

    Record *-- "1" Envelope
    Envelope --> "1" Address
    Envelope --> "1" Provenance
    Change o-- "0..*" Event
    ApplyError ..> Change : reports position in
    RecordStore ..> Change : applies
    RecordStore ..> Record : returns
    Records *-- "1" Registry
    ChangeLog ..> LogEntryView : returns
```

**What to notice:** features see only the four «interface» boxes; `Records` is the one production type behind `RecordStore` and `KeyCustody`, and nothing on a port returns key material.

## Notes

- **Fact:** on `main` 9945540 only the test double `FakeStore` realizes `ChangeLog` and `FoundationLog`. The stored log is reached through module functions in `meep-storage/src/log_store.rs` (`create`, `append`, `genesis`), called inside the `Records` transactions. `Records` offers `register_address` and `register_kind` as its own methods, not through `ChangeLog`.
- `Change` is drawn as an enumeration; each variant carries data (`Save { address, content, provenance, events }` and so on). UML would model that as three subclasses of an abstract `Change`. The enumeration form keeps the diagram readable.
- `authority()` always returns `"none"` (spec 002 US2).

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Multiplicity on attributes | Written in the type text, for example `[0..1]` | Not a separate model element |
| Interface realization | `..|>` | Same notation as UML, no loss |
| Package qualification (`meep_core::ports::RecordStore`) | Omitted | See `06-package.md` |
