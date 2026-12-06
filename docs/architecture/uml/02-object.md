# UML object diagram: an open store holding one name record

- **UML 2.5.1 type:** object diagram (structural). In UML 2.5.1 this is a class diagram whose elements are InstanceSpecifications (chapter "Classification", Instances).
- **Mermaid form:** `classDiagram`, with each box named `instance : Classifier` and attributes given values. Disposition: **Adapt**.
- **Subject:** the MEEP system, as a snapshot. A store right after first run, the owner has saved one name (spec 001 US1) through `RecordStore::save`. All values are **synthetic** (CLAUDE.md rule 4); identifiers are placeholders, not real UUIDs or keys.
- **Source:** the class model in `01-class.md`; `specs/002-foundation/data-model.md` (store_header, records, record_keys, change_log, change_log_head); `specs/001-identity-names/data-model.md` (address R6). Checked against `main` 318d371.

```mermaid
classDiagram
    direction LR

    class `openStore : OpenStore` {
        record_wrap = [redacted Subkey]
        lock = held
        health = Sound
    }
    class `store : Store` {
        connection = SQLCipher, open
    }
    class `header : StoreHeader` {
        store_id = "store-0001 (synthetic)"
        account_id = "acct-0001 (synthetic)"
        format_version = 1
        created_at = "2026-01-01T09:00:00Z"
        last_successful_backup_at = null
    }
    class `slots : Slots` {
        format_version = 1
        store_id = "store-0001 (synthetic)"
    }
    class `keychainSlot : Slot` {
        slot_id = 1
        method = keychain
        key_id = null
    }
    class `recoverySlot : Slot` {
        slot_id = 2
        method = recovery
        key_id = "00000000 (synthetic)"
    }
    class `nameRecord : Envelope` {
        id = "rec-0001 (synthetic)"
        account_id = "acct-0001 (synthetic)"
        address = "Alpha.Meep.Personal.Identity.Names"
        provenance = Entered
        created_at = "2026-01-01T09:05:00Z"
        updated_at = "2026-01-01T09:05:00Z"
        authority() = "none"
    }
    class `nameKey : WrappedRecordKey` {
        wrapped_key = [ciphertext]
        wrap_nonce = [nonce]
    }
    class `genesis : LogEntryView` {
        seq = 0
        kind = store_created
        actor = System
        outcome = Ok
        record_alias = null
    }
    class `created : LogEntryView` {
        seq = 1
        kind = record_created
        actor = Owner
        outcome = Ok
        record_alias = "BCDF-2567 (synthetic)"
    }
    class `head : ChainHead` {
        seq = 1
        hash = [hash of entry 1]
    }

    `openStore : OpenStore` *-- `store : Store` : store
    `store : Store` ..> `header : StoreHeader` : header()
    `slots : Slots` *-- `keychainSlot : Slot` : slots
    `slots : Slots` *-- `recoverySlot : Slot` : slots
    `nameRecord : Envelope` ..> `nameKey : WrappedRecordKey` : record_keys row keyed by record id
    `genesis : LogEntryView` --> `created : LogEntryView` : prev_hash chain
    `created : LogEntryView` ..> `nameRecord : Envelope` : by alias, never by id
    `head : ChainHead` ..> `created : LogEntryView` : names the last entry
```

**What to notice:** one saved name already produces an envelope, a wrapped key row and a log entry, and none of them holds a reference to another: they are tied by the record id (key row) and the alias (log).

## Notes

- `slots` is read from `store.keys` at start-up (`slots::read`); it is not held by `OpenStore`, so it has no link to the store objects. The header and the slot file share `store_id`, and the header and the record share `account_id`: shared values, not references, so they are not drawn as links.
- `health = Sound`: a first run has nothing to check, so its `OpenStore` starts `Sound`. On a later run, `Sound` means the start-up check passed (`cipher_integrity_check`, `quick_check`, then the chain) and the store was opened again read-write (T079).
- `head` is the one `change_log_head` row (D66-A). Every append moves it, in the same transaction, to the entry just written; the chain check fails if it names any other entry (D67-A).
- Seq 0 is the genesis entry (data-model.md change_log). Seq 1 is the foundation's `record_created`; a feature's own events (for example `name_added`) would follow in the same transaction (FOUND-08).
- The log refers to the record by alias only (FR-048). The alias uses the 25-symbol alphabet in `XXXX-XXXX` form (D41-A, D42-A).
- Key material never appears as a value. `[redacted Subkey]` mirrors the `Debug` output of the key types (principle 15).

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Instance name underlined (`openStore : OpenStore`) | Plain text in backticks | The underline that tells an instance from a class |
| Links (instances of associations) | Class-diagram associations | No visual difference from an association |
| Slot values typed against the classifier's attributes | Free text | Mermaid does not check the value against the type |
