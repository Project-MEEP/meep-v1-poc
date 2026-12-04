# MEEP v1 PoC: functional and data architecture (draft, 2026-12-04)

Sources: `specs/002-foundation/data-model.md`, `plan.md`, `specs/001-identity-names/data-model.md`, `specs/010-shared-ui/spec.md`, and the merged code on `main` at `52ebe8c`. In the diagrams, done = merged, next = in progress or next wave, todo = not started.

## 1. What the v1 PoC does (general functional view)

```mermaid
flowchart LR
    owner([Owner in a browser on the same machine])

    subgraph web["meep-web: loopback-only shell (R5)"]
        guard[Host, Origin and session-token checks]
        ui["Shared UI, spec 010:<br/>theme, layout, toasts, confirm dialogs, form errors"]
        names["Names screens, spec 001:<br/>add a name, keep several, mark in use"]
        msgs["Owner messages, Fluent catalog<br/>(bidi isolation on, SEC-05)"]
    end

    subgraph core["meep-core: domain rules, no I/O"]
        ports["Ports: RecordStore, ChangeLog, KeyCustody"]
        env["Envelope: id, account_id, address,<br/>provenance, authority = none"]
        addr["Address checker, 5 segments (R16)"]
        alias["Record alias, 25 symbols,<br/>XXXX-XXXX (D41-A, D42-A)"]
    end

    subgraph storage["meep-storage: encrypted store"]
        startup["Start-up: create or open through key slots,<br/>recovery prompt, refusals"]
        recs["RecordStore: save, update, read, list<br/>(one transaction each)"]
        rkeys["Per-record keys and content encryption"]
        log["Hash-chained change log"]
    end

    subgraph disk["Owner's data folder"]
        db[(store.db, SQLCipher)]
        keys[[store.keys: wrapped data key per slot]]
        lock[[store.lock]]
    end

    kc[(OS keychain)]

    owner --> guard --> ui --> names
    names --> ports
    ports --> recs
    env -.-> recs
    addr -.-> recs
    alias -.-> recs
    recs --> rkeys --> db
    recs --> log --> db
    startup --> keys
    startup --> kc
    startup --> lock
    startup --> db
    startup --> msgs --> owner

    classDef done fill:#d4edda,stroke:#2e7d32,color:#000
    classDef next fill:#fff3cd,stroke:#b7791f,color:#000
    classDef todo fill:#f8d7da,stroke:#c62828,color:#000
    class startup,msgs,ports,env,addr,alias,keys,lock,kc,db done
    class recs,rkeys next
    class ui,names,guard,log todo
```

### PoC test path

```mermaid
flowchart TD
    A[First run] --> B[Store created, recovery key shown once<br/>with its key ID]
    B --> C[Later start: opens silently through the keychain slot]
    C --> D{Keychain slot missing?}
    D -- yes --> E[Recovery prompt: 13 groups of 7 digits]
    E --> F[Store open]
    D -- no --> F
    F --> G[Names screen: add a name in three boxes]
    G --> H[Saved as one encrypted record at<br/>Alpha.Meep.Personal.Identity.Names]
    H --> I[Add more names, mark which are in use]
    I --> J[Close and reopen: names come back]

    classDef done fill:#d4edda,stroke:#2e7d32,color:#000
    classDef todo fill:#f8d7da,stroke:#c62828,color:#000
    class A,C,D,F done
    class B,E,G,H,I,J todo
```

For B and E the logic is merged, but the screens that show it to the owner are still open (T161, T162).

## 2. Data architecture

### Store tables (inside `store.db`, SQLCipher)

```mermaid
erDiagram
    store_header ||--o{ records : "account_id carried by every record"
    records ||--|| record_keys : "one key per record"
    records ||--o{ change_log : "referenced by alias, never by id"

    store_header {
        int id PK "always 1"
        text store_id "UUID v4, names the keychain entry"
        text account_id "UUID v4, same on every record"
        int format_version "starts at 1"
        text created_at "UTC RFC 3339"
        text last_successful_backup_at "null until the first verified backup"
    }
    records {
        text id PK "UUID v4"
        text alias UK "random, 25-symbol alphabet"
        text address "5 segments, case-insensitive"
        text provenance "entered, imported or restored"
        text authority "always none"
        text created_at "UTC, informational"
        text updated_at "UTC, informational"
        blob content_ct "XChaCha20-Poly1305, AAD binds id and address"
        blob content_nonce
    }
    record_keys {
        text record_id PK
        blob wrapped_key "under the record-wrap subkey, AAD = record id"
        blob wrap_nonce "zeroed and then deleted on delete"
    }
    change_log {
        int seq PK "0 = genesis, no gaps"
        text ts "UTC, informational"
        text record_alias "null for store-level events"
        text actor "owner or system"
        text outcome "ok, refused or failed"
        text kind "registered per feature"
        text details "registered keys only, never content"
        text prev_hash "SHA-256"
        text hash "SHA-256 over the canonical body"
    }
```

`change_log` is append-only, and triggers refuse updates and deletes. `unverified_log_archive` exists only after a rescue restore and is outside the PoC.

### Files beside the database

```mermaid
flowchart LR
    subgraph folder["Meep/store (per-user app data folder)"]
        db[(store.db + store.db-wal)]
        sk[["store.keys (JSON, D25):<br/>format_version, store_id,<br/>one wrapped data key per slot"]]
        lk[[store.lock: OS lock, one running copy]]
        cr[[store.creating: only during first run]]
        bk[["backups folder (later wave)"]]
    end
    kc[(OS keychain entry,<br/>named by store_id)]
    kc -- keychain slot wrapping key --> sk
    sk -- unwrapped data key --> db
```

### Key hierarchy

```mermaid
flowchart TD
    kcw["Keychain wrapping key<br/>(32 random bytes, OS keychain)"] -- unwraps keychain slot --> dk
    rk["Recovery key<br/>(digits, shown once, never stored)"] -- "HKDF salt=store_id<br/>meep/recovery-wrap/v1" --> rw[Recovery wrap key] -- unwraps recovery slot --> dk
    dk["Data key (32 random bytes, one per store)<br/>stored only wrapped, in store.keys"]
    dk -- "HKDF meep/db-key/v1" --> dbk[SQLCipher database key]
    dk -- "HKDF meep/record-wrap/v1" --> rwk[Record-wrap subkey]
    rwk -- "wraps, AAD = record id" --> rck["Record key (32 random bytes per record)"]
    rck -- "encrypts content, AAD = id + address" --> ct[records.content_ct]
    rck -- "HKDF meep/purpose/..." --> pk[Purpose subkeys, e.g. edit fingerprint]

    classDef done fill:#d4edda,stroke:#2e7d32,color:#000
    classDef next fill:#fff3cd,stroke:#b7791f,color:#000
    class kcw,rk,rw,dk,dbk,rwk done
    class rck,ct,pk next
```

Deleting a record zeroes and deletes its wrapped key. That destroys the content and every purpose subkey, even if the data key leaks later (R8).

### Store lifecycle

```mermaid
stateDiagram-v2
    [*] --> Creating: first run
    Creating --> Closed: data key, recovery key, header, genesis entry
    Creating --> Creating: leftover store.creating found, cleaned and made again (D26)
    Closed --> Open: keychain slot (silent) or recovery key
    Closed --> Refused: lock held, too-new format, unreadable
    Open --> Closed: close
    Open --> ReadOnlyDamaged: damaged or chain check fails on start (later wave)
    ReadOnlyDamaged --> [*]: rescue backup (later wave)
```

## 3. Status legend for the PoC

| Area | Spec | State on `main` |
|---|---|---|
| Store create and open, key slots, recovery key, lock, refusals | 002 US1 | Done (14 of 17 tasks; the screens for T161/T162 and acceptance T053 remain) |
| Envelope, address checker, alias | 002 US2 | Done (4a, 4b) |
| Per-record keys and content encryption | 002 US2 | 4c, being prototyped |
| RecordStore save, update, read and list | 002 US2 | 4d, next; **unblocks the names feature** |
| Events and failure points | 002 US2 | 4e |
| Change-log chain, delete, backup, loopback access | 002 US3-US6 | After the PoC |
| Shared UI elements | 010 | No task list yet |
| Names screens: add, keep several, mark in use | 001 US1-US2 | Waits for 4d and 010 |
