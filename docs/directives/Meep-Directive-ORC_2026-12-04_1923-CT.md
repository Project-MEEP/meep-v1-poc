# Meep-Directive-ORC_2026-12-04_1923-CT

| Field | Value |
|---|---|
| Targets | New branch `feat/002-registry` from `origin/main`. Wave 4d1a of spec 002: the kind and address registry the record store needs (the D47-A part of T078), and the in-memory fakes moved onto it. |
| Expected base | `origin/main` at `9e982e2` (PR #89 merged), or a later `main` that contains it. PR #90 changes only `.github/scripts`; if it merged first, the steps apply unchanged. Check F1 to F5 first; stop if any is false. |
| Supersedes | The registry part of the 4d draft `Meep-Directive-ORC_2026-12-04_1756-CT` (D47-A, and its settled-design item 5 on the fake). The record store is `Meep-Directive-ORC_2026-12-04_1924-CT` (4d1b), which needs this wave merged first. |
| Not in this directive | Anything in `crates/meep-storage`. T078's foundation-kind work beyond the registry, and `verify`, stay in Phase 6. |
| Standard | STD-02 |

**Owner confirmation:**
- **D47-A (owner, 2026-12-04):** the in-memory registry comes forward into `meep-core` as `change_log::Registry`. The fakes' rules move there, so the fakes and the real store share one implementation. Registration is per process, done by features at start-up, and not stored.
- **D52-A (owner, 2026-12-04):** the foundation's `record_updated` entry carries `address` only. A feature that reports which parts changed sends `changed_parts` in its own event. The contract row is corrected, and the registry allows only `address` on `record_updated`.
- **4d split (owner, 2026-12-04):** 4d1a (this), then 4d1b, then 4e, then 4d2.
- D41-A and D42-A (2026-12-03) already fix the alias shape; the fake now draws its aliases from `meep_core::alias::Alias`, as the real store will.

No dependency is added; `Cargo.lock` does not change.

**How to apply the steps.** Each step either creates a file with its EXACT text, or replaces its FIND text with its REPLACE text. Both are copied byte for byte, including blank lines and trailing spaces; the fences (four backticks) are not part of the text. Every FIND occurs exactly once in the file at the moment its step runs, in step order. If one does not, stop and report the step number; don't adjust it.

## Standing rules

- Copy EXACT, FIND and REPLACE text byte for byte. Tests are committed before the code they test.
- Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs. Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on `PATH`) applies on Windows.
- PL-31: no `format!`, `write!`, `.push_str(`, `.replace(` or `.add(` in `crates/meep-storage/src` outside the D11 marker; `check-sec05.sh` checks it.
- Don't change `crates/meep-web/src/main.rs` (D34-A). Change no file the steps don't name.
- Don't dismiss, close or comment on any code-scanning alert.
- No trailers in commits. No local paths or account names in commits or PR text.

## Stop-if facts (check before S1)

- F1. `crates/meep-core/src/change_log.rs` has no line `pub struct Registry {`.
- F2. `crates/meep-core/src/testing.rs` has the line `const ALIAS_ALPHABET: &[u8] = b"BCDFGHJKLMNPQRSTVWXZ23456789";` once, and `crates/meep-core/src/alias.rs` exists.
- F3. `specs/002-foundation/contracts/change-log-entry.md` has the line ``| `record_updated` | After an update | `address`, `changed_parts` (role and position only, supplied by the feature) |`` once.
- F4. In `specs/002-foundation/tasks.md`, the line starting `- [ ] T078 [US4] Implement the kind registry` occurs once.
- F5. `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-core --test fakes` gives `test result: ok. 22 passed; 0 failed`.

---

## S0. Record

- **S0.1** Create branch `feat/002-registry` from `origin/main`. The first commit (S1) adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-04_1923-CT.md`.

## S1. Test first (the fake matches the real store; D41, D42, D52-A)

- **S1.1** In `crates/meep-core/tests/fakes.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    assert_eq!(log[2].record_alias.as_deref(), Some(alias.as_str()));
}
````

REPLACE:
````
    assert_eq!(log[2].record_alias.as_deref(), Some(alias.as_str()));
}

#[test]
fn the_alias_and_the_update_entry_match_the_real_store() {
    // The fake draws its aliases from the curated `Alias` (D41, D42) and logs `record_updated`
    // with the address only, as the real store does (D52-A).
    let (s, _) = store();
    let e = save(&s, b"x");
    s.update(e.id, e.updated_at, b"y".to_vec(), vec![]).unwrap();
    let log = s.read_log(0..100);
    let alias = log[0].record_alias.clone().unwrap();
    assert!(
        meep_core::alias::Alias::from_stored(&alias).is_some(),
        "{alias}"
    );
    assert_eq!(log[1].kind.as_str(), "record_updated");
    assert_eq!(log[1].details, [DetailValue::Address(e.address.clone())]);
}
````

- Commit S0.1 and S1.1 as one commit with the subject `Fakes: alias and record_updated entry match the real store (002:T078 part; D41, D42, D52-A)`. No trailers.
- **S1.2** First side: `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-core --test fakes` gives `test result: FAILED. 22 passed; 1 failed`. The failing test is `the_alias_and_the_update_entry_match_the_real_store`, panicking at `crates/meep-core/tests/fakes.rs:203:5` (the old 8-symbol alias). Report both lines.

## S2. The registry, and the fakes on it (T078 part; FR-014, FOUND-08, FOUND-13, D47-A, D52-A)

- **S2.1** In `crates/meep-core/src/change_log.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
//! Each `details` value is a JSON string of the detail's canonical stored text (D17-A), so
//! `format_version` 1 is `"1"`, not `1`. Kind registration, allowed-detail checks, the stored
//! table and `verify()` are T033 and T034.

use crate::clock::to_rfc3339;
use crate::detail::DetailKey;
use crate::errors::{Cause, Error};
use crate::ports::{Actor, LogEntryView, Outcome};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
````

REPLACE:
````
//! Each `details` value is a JSON string of the detail's canonical stored text (D17-A), so
//! `format_version` 1 is `"1"`, not `1`. The stored table is T034 and `verify()` is T077. The
//! kind and address registry (`Registry`) is the part of T078 the record store needs (D47-A).

use crate::address::Address;
use crate::clock::to_rfc3339;
use crate::detail::{DetailKey, DetailValue};
use crate::errors::{AddressReason, Cause, Error};
use crate::ports::{Actor, Event, EventKind, LogEntryView, Outcome};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
````

- **S2.2** In `crates/meep-core/src/change_log.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    serde_json_canonicalizer::to_vec(&Value::Object(body)).map_err(|_| store_failed())
}
````

REPLACE:
````
    serde_json_canonicalizer::to_vec(&Value::Object(body)).map_err(|_| store_failed())
}

/// The foundation's own kinds and the detail keys each may carry (contracts/change-log-entry.md).
/// The foundation writes only `address` on `record_updated`; a feature that reports the changed
/// parts sends them in its own event (D52-A).
const FOUNDATION_KINDS: &[(&str, &[DetailKey])] = &[
    ("store_created", &[DetailKey::FormatVersion]),
    ("record_created", &[DetailKey::Address]),
    ("record_updated", &[DetailKey::Address]),
    ("record_deleted", &[]),
    ("backup_made", &[DetailKey::AsOf, DetailKey::RecordCount]),
    ("restored_from_rescue_backup", &[DetailKey::Date]),
    ("restored_from_backup", &[DetailKey::Date]),
    ("notice_dismissed", &[DetailKey::NoticeId]),
];

/// The registry of event kinds and addresses (the part of T078 the record store needs, D47-A;
/// FR-014, FOUND-08, FOUND-13). Features register their kinds and addresses when the program
/// starts; nothing here is stored. The in-memory fakes and the real record store both check
/// against it, so their rules cannot drift apart.
#[derive(Debug, Clone)]
pub struct Registry {
    kinds: BTreeMap<String, BTreeSet<DetailKey>>,
    /// Registered addresses, lowercased for the ASCII case-insensitive comparison (R16).
    addresses: BTreeSet<String>,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    /// A registry holding only the foundation's kinds and no address.
    pub fn new() -> Registry {
        let kinds = FOUNDATION_KINDS
            .iter()
            .map(|(k, d)| ((*k).to_string(), d.iter().copied().collect()))
            .collect();
        Registry {
            kinds,
            addresses: BTreeSet::new(),
        }
    }

    /// Declare an address a feature owns. Registering it twice, in any case, is refused.
    pub fn register_address(&mut self, address: &Address) -> Result<(), Error> {
        if self.addresses.insert(address.as_str().to_ascii_lowercase()) {
            Ok(())
        } else {
            Err(Error::AddressInvalid {
                reason: AddressReason::AlreadyRegistered,
            })
        }
    }

    /// Declare an event kind and the only detail keys it may carry.
    pub fn register_kind(&mut self, kind: &EventKind, allowed: &[DetailKey]) -> Result<(), Error> {
        if self.kinds.contains_key(kind.as_str()) {
            return Err(Error::KindExists);
        }
        self.kinds
            .insert(kind.as_str().to_string(), allowed.iter().copied().collect());
        Ok(())
    }

    /// `Ok` when a feature registered `address`, compared ignoring ASCII case (FOUND-13).
    pub fn check_address(&self, address: &Address) -> Result<(), Error> {
        if self
            .addresses
            .contains(&address.as_str().to_ascii_lowercase())
        {
            Ok(())
        } else {
            Err(Error::AddressInvalid {
                reason: AddressReason::Unregistered,
            })
        }
    }

    /// `Ok` when `kind` is registered and every detail is allowed for it, at a registered address
    /// where it is one, and survives its own stored round trip.
    pub fn check_details(&self, kind: &EventKind, details: &[DetailValue]) -> Result<(), Error> {
        let allowed = self.kinds.get(kind.as_str()).ok_or(Error::UnknownKind)?;
        for value in details {
            if let DetailValue::Address(address) = value {
                self.check_address(address)?;
            }
            let key = value.key();
            if !allowed.contains(&key) {
                return Err(Error::DetailRefused { key });
            }
            // A value that would not survive its own stored round trip is refused (for example an
            // empty or over-long ChangedParts).
            if !key.accepts(&value.to_stored()) {
                return Err(Error::DetailRefused { key });
            }
        }
        Ok(())
    }

    /// `Ok` when every event passes `check_details` (FOUND-08).
    pub fn check_events(&self, events: &[Event]) -> Result<(), Error> {
        events
            .iter()
            .try_for_each(|event| self.check_details(&event.kind, &event.details))
    }
}
````

- **S2.3** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
//! refused, delete destroys the key, an append-only log with registered kinds and no content,
//! read-only mode, and all-or-nothing writes and batches. They are test aids only: nothing is
//! encrypted, the log has no hash chain (that is the real store's, `change_log.rs`), and the
//! alias source is not the curated one of FR-048. Never in a release build (FOUND-07).

use crate::address::Address;
use crate::clock::Clock;
use crate::detail::{DetailKey, DetailValue};
use crate::errors::{AddressReason, Error};
use crate::fragment::Snapshot;
````

REPLACE:
````
//! refused, delete destroys the key, an append-only log with registered kinds and no content,
//! read-only mode, and all-or-nothing writes and batches. Kinds and addresses are checked by the
//! same `Registry` the real store uses, and aliases come from the same `Alias` (D41, D42, D47-A).
//! They are test aids only: nothing is encrypted and the log has no hash chain (that is the real
//! store's, `change_log.rs`). Never in a release build (FOUND-07).

use crate::address::Address;
use crate::alias::Alias;
use crate::change_log::Registry;
use crate::clock::Clock;
use crate::detail::{DetailKey, DetailValue};
use crate::errors::Error;
use crate::fragment::Snapshot;
````

- **S2.4** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
use uuid::Uuid;

/// The foundation's own kinds and the detail keys each may carry (contracts/change-log-entry.md).
const FOUNDATION_KINDS: &[(&str, &[DetailKey])] = &[
    ("store_created", &[DetailKey::FormatVersion]),
    ("record_created", &[DetailKey::Address]),
    (
        "record_updated",
        &[DetailKey::Address, DetailKey::ChangedParts],
    ),
    ("record_deleted", &[]),
    ("backup_made", &[DetailKey::AsOf, DetailKey::RecordCount]),
    ("restored_from_rescue_backup", &[DetailKey::Date]),
    ("restored_from_backup", &[DetailKey::Date]),
    ("notice_dismissed", &[DetailKey::NoticeId]),
];

/// Letters and digits that cannot spell words or look like names (a stand-in for PLAN-28).
const ALIAS_ALPHABET: &[u8] = b"BCDFGHJKLMNPQRSTVWXZ23456789";
````

REPLACE:
````
use uuid::Uuid;
````

- **S2.5** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    destroyed: BTreeSet<RecordId>,
    kinds: BTreeMap<String, BTreeSet<DetailKey>>,
    /// Registered addresses, lowercased for the ASCII case-insensitive comparison (R16).
    addresses: BTreeSet<String>,
    log: Vec<LogEntryView>,
````

REPLACE:
````
    destroyed: BTreeSet<RecordId>,
    registry: Registry,
    log: Vec<LogEntryView>,
````

- **S2.6** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        let kinds = FOUNDATION_KINDS
            .iter()
            .map(|(k, d)| ((*k).to_string(), d.iter().copied().collect()))
            .collect();
        Self {
````

REPLACE:
````
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
````

- **S2.7** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
                destroyed: BTreeSet::new(),
                kinds,
                addresses: BTreeSet::new(),
                log: Vec::new(),
````

REPLACE:
````
                destroyed: BTreeSet::new(),
                registry: Registry::new(),
                log: Vec::new(),
````

- **S2.8** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
impl State {
    fn check_registered(&self, address: &Address) -> Result<(), Error> {
        if self
            .addresses
            .contains(&address.as_str().to_ascii_lowercase())
        {
            Ok(())
        } else {
            Err(Error::AddressInvalid {
                reason: AddressReason::Unregistered,
            })
        }
    }

    fn validate_events(&self, events: &[Event]) -> Result<(), Error> {
        for event in events {
            self.validate_details(&event.kind, &event.details)?;
        }
        Ok(())
    }

    fn validate_details(&self, kind: &EventKind, details: &[DetailValue]) -> Result<(), Error> {
        let allowed = self.kinds.get(kind.as_str()).ok_or(Error::UnknownKind)?;
        for value in details {
            if let DetailValue::Address(address) = value {
                self.check_registered(address)?;
            }
            let key = value.key();
            if !allowed.contains(&key) {
                return Err(Error::DetailRefused { key });
            }
            // A value that would not survive its own stored round trip is refused (e.g. empty or over-long ChangedParts).
            if !key.accepts(&value.to_stored()) {
                return Err(Error::DetailRefused { key });
            }
        }
        Ok(())
    }

    fn push(
````

REPLACE:
````
impl State {
    fn push(
````

- **S2.9** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
                let address = Address::parse(&address)?;
                self.check_registered(&address)?;
                self.validate_events(&events)?;
                let id = RecordId::new();
````

REPLACE:
````
                let address = Address::parse(&address)?;
                self.registry.check_address(&address)?;
                self.registry.check_events(&events)?;
                let id = RecordId::new();
````

- **S2.10** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
                }
                self.validate_events(&events)?;
                let alias = stored.alias.clone();
                // Strictly later than before, so two updates in one instant still conflict.
                let updated_at = now.max(stored.envelope.updated_at + Duration::nanoseconds(1));
                self.push(now, Some(&alias), "record_updated", Vec::new());
                self.push_events(now, &alias, events);
````

REPLACE:
````
                }
                self.registry.check_events(&events)?;
                let alias = stored.alias.clone();
                let address = stored.envelope.address.clone();
                // Strictly later than before, so two updates in one instant still conflict (D50-A).
                let updated_at = now.max(stored.envelope.updated_at + Duration::nanoseconds(1));
                // The foundation's entry carries the address only (D52-A).
                self.push(
                    now,
                    Some(&alias),
                    "record_updated",
                    vec![DetailValue::Address(address)],
                );
                self.push_events(now, &alias, events);
````

- **S2.11** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
                let stored = self.records.get(&id).ok_or(Error::NotFound)?;
                self.validate_events(&events)?;
                let alias = stored.alias.clone();
````

REPLACE:
````
                let stored = self.records.get(&id).ok_or(Error::NotFound)?;
                self.registry.check_events(&events)?;
                let alias = stored.alias.clone();
````

- **S2.12** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
fn new_alias() -> String {
    Uuid::new_v4()
        .as_bytes()
        .iter()
        .take(8)
        .map(|b| char::from(ALIAS_ALPHABET[usize::from(*b) % ALIAS_ALPHABET.len()]))
        .collect()
}
````

REPLACE:
````
fn new_alias() -> String {
    Alias::new().as_str().to_string()
}
````

- **S2.13** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
    fn register_address(&self, address: Address) -> Result<(), Error> {
        let mut state = self.lock();
        if !state
            .addresses
            .insert(address.as_str().to_ascii_lowercase())
        {
            return Err(Error::AddressInvalid {
                reason: AddressReason::AlreadyRegistered,
            });
        }
        Ok(())
    }

    fn register_kind(&self, kind: EventKind, allowed_details: &[DetailKey]) -> Result<(), Error> {
        let mut state = self.lock();
        if state.kinds.contains_key(kind.as_str()) {
            return Err(Error::KindExists);
        }
        state.kinds.insert(
            kind.as_str().to_string(),
            allowed_details.iter().copied().collect(),
        );
        Ok(())
    }
````

REPLACE:
````
    fn register_address(&self, address: Address) -> Result<(), Error> {
        self.lock().registry.register_address(&address)
    }

    fn register_kind(&self, kind: EventKind, allowed_details: &[DetailKey]) -> Result<(), Error> {
        self.lock().registry.register_kind(&kind, allowed_details)
    }
````

- **S2.14** In `crates/meep-core/src/testing.rs`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
        }
        state.validate_details(&kind, &details)?;
        let alias = record
````

REPLACE:
````
        }
        state.registry.check_details(&kind, &details)?;
        let alias = record
````

- **S2.15** Second side: `MEEP_ALLOW_TEST_FEATURES=1 cargo test -p meep-core --test fakes` gives `test result: ok. 23 passed; 0 failed`. Report that line.
- Commit S2 as one commit with the subject `Core: kind and address registry shared by the fakes (002:T078 part; FR-014, FOUND-08, FOUND-13, D47-A, D52-A)`. No trailers.

## S3. Contract and tasks (D52-A; T078 noted)

- **S3.1** In `specs/002-foundation/contracts/change-log-entry.md`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
| `record_created` | After a save | `address` |
| `record_updated` | After an update | `address`, `changed_parts` (role and position only, supplied by the feature) |
| `record_deleted` | After a delete | none (only the date and the record alias, R8, FR-048) |
````

REPLACE:
````
| `record_created` | After a save | `address` |
| `record_updated` | After an update | `address`. The foundation writes only the address; a feature that reports which parts changed sends `changed_parts` (role and position only) in its own event (owner decision D52-A, 2026-12-04) |
| `record_deleted` | After a delete | none (only the date and the record alias, R8, FR-048) |
````

- **S3.2** In `specs/002-foundation/tasks.md`, replace the FIND text, which occurs exactly once, with the REPLACE text.

FIND:
````
- [ ] T078 [US4] Implement the kind registry and detail validation in `crates/meep-core/src/change_log.rs` with the v1.0 foundation kinds from contracts/change-log-entry.md; cite data-model.md change_log.kind, change_log.details (FR-014, FOUND-01) **[UNBLOCKS 001]**; the same validation is applied to events passed through the record operations (FOUND-08)
- [ ] T079 [US4] Implement the start-up sequence in `crates/meep-storage/src/startup.rs`: take the lock, open, run the integrity check and chain verification, then open normally or hand over to damaged-store handling (FR-034, FR-024, FOUND-04, FOUND-03)
````

REPLACE:
````
- [ ] T078 [US4] Implement the kind registry and detail validation in `crates/meep-core/src/change_log.rs` with the v1.0 foundation kinds from contracts/change-log-entry.md; cite data-model.md change_log.kind, change_log.details (FR-014, FOUND-01) **[UNBLOCKS 001]**; the same validation is applied to events passed through the record operations (FOUND-08)
  - **Note 2026-12-04 (orchestrator, reversible):** the registry the record store needs is `meep_core::change_log::Registry` (D47-A, directive `Meep-Directive-ORC_2026-12-04_1923-CT`): the foundation kinds, `register_kind`, `register_address` and the detail checks, shared by the fakes and the real store. Registration is per process and not stored. The rest of T078 stays here.
- [ ] T079 [US4] Implement the start-up sequence in `crates/meep-storage/src/startup.rs`: take the lock, open, run the integrity check and chain verification, then open normally or hand over to damaged-store handling (FR-034, FR-024, FOUND-04, FOUND-03)
````

- Commit S3 as one commit with the subject `Docs: record_updated carries the address only; T078 registry noted (D47-A, D52-A)`. No trailers. T078 stays unticked.

## S4. Accept when (the final tree)

Run it as one script in Git Bash (`bash accept.sh`, or paste it into `bash -c`). It stops at the first failure and prints `ACCEPT-OK` only when every step passed.

```
set -euo pipefail
count() { # $1 = output file, $2 = expected passed
  grep '^test result' "$1" | awk -v want="$2" '{p+=$4; f+=$6} END {print "passed=" p " failed=" f; exit !(p == want && f == 0)}'
}
run() { # $1 = expected passed, then the cargo test arguments
  local want="$1"; shift
  local out; out="$(mktemp)"
  MEEP_ALLOW_TEST_FEATURES=1 cargo test "$@" > "$out" 2>&1 || { tail -40 "$out"; exit 1; }
  count "$out" "$want"
}
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "crates/meep-core/src/change_log.rs crates/meep-core/src/testing.rs crates/meep-core/tests/fakes.rs docs/directives/Meep-Directive-ORC_2026-12-04_1923-CT.md specs/002-foundation/contracts/change-log-entry.md specs/002-foundation/tasks.md " ]
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
run 260 --workspace
bash .github/scripts/guard.sh
bash .github/scripts/check-sec05.sh
bash .github/scripts/check-logging.sh
echo ACCEPT-OK
```

The workspace run must print `passed=260 failed=0` (259 on the base, plus the one new fakes test). Clippy may print the existing `unused dependency` manifest warnings for meep-core, meep-backup and meep-web; they are not errors and are not from this change.

## S5. Finish

1. Push and open a draft PR (`gh pr create --draft`). The body lists the first-side and second-side lines, the accept-block output, the owner decisions this directive cites, and the tasks ticked and noted.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds. If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code: report it and leave the rerun to the orchestrator. If CodeQL raises any alert, stop and report it.
3. Report to the orchestrator: the head SHA, the PR number, the check results, and the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
