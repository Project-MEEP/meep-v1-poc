# Meep-Directive-ORC_2026-11-28_2028-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `feat/002-change-log-entry` off `main`: spec 002 T029 (tests) and T030 (change-log entry model, canonical encoding, hash) |
| Expected head | `main` at `ded57d6` (#54 merged; since `89d6601` only `tasks.md` among this directive's files changed, by the T028 tick, which S2.4 does not touch). If `main` has moved, run `git diff --name-only ded57d6 origin/main`. A merged #53 (CI guard, SEC-06) touches none of this directive's files. Continue only if none of the files this directive names changed; otherwise stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** sending this records owner decision **D17-A**: in the hashed entry body, each `details` value is a JSON string holding the detail's canonical stored text (`DetailValue::to_stored`), so `format_version` 1 is `"1"`, not `1`. The owner answered D17-A on 2026-11-29.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-28_2028-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B, 2026-11-27):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a test; otherwise answer the thread and stop. Then send the A6 report.
- Tests first. The test commit comes before the code that makes it pass, and its message says it fails.
- Before using any new name, test name or ID, check that it isn't already taken.
- **EXACT** blocks land verbatim. Land them with a file tool, not through a shell command line.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing, and on any Stop-if.
- Test-name checks pair `grep` with `cargo test`, because `cargo test` passes when no test matches.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A). Synthetic data only.
- Never write a local path that names a real account in any file, commit or PR text. CI checks the PR title and body (SEC-06, once #53 merges); every body edit re-runs CI, so save the body as few times as you can.
- Don't install anything. Don't touch `crates/meep-storage`.
- **History note:** `main` was rewritten on 2026-11-28 (owner decision D14-A). Branch only from the current `origin/main`.

## Verified facts (orchestrator, `main` at `89d6601`)

These were checked by the orchestrator. If your work shows one is false, stop and report.

- F1. `crates/meep-core/Cargo.toml` already depends on `serde_json` 1, `serde_json_canonicalizer` 0.4.1 (PLAN-17), `sha2` 0.11.1 and `time` 0.3. No dependency change is needed. `src/change_log.rs` and `tests/change_log_entry.rs` don't exist, and `lib.rs` has no `change_log` module.
- F2. `crates/meep-core/src/ports.rs` already has the entry's fields, and this directive reuses them rather than defining a second model:
  - `LogEntryView { seq: u64, ts: OffsetDateTime, record_alias: Option<String>, actor: Actor, outcome: Outcome, kind: EventKind, details: Vec<DetailValue> }`
  - `Actor { Owner, System }` and `Outcome { Ok, Refused, Failed }`
  - `EventKind::as_str`

  Its doc comment says "The chain hashes belong to the stored entry (`change_log.rs`)". `plan.md` line 97 places `change_log.rs` (entry model, chain, verify) in `meep-core`.
- F3. `crates/meep-core/src/detail.rs`: `DetailValue::key()` and `DetailValue::to_stored()` (the canonical stored text). `DetailKey::as_str()` gives the key codes `format_version`, `address`, `changed_parts`, `as_of`, `record_count`, `date` and `notice_id`.
- F4. `crates/meep-core/src/clock.rs:14` `to_rfc3339` writes UTC RFC 3339 ending in `Z`, with a fraction only when the time has one, and returns `Err` for a time it can't write. Its module doc says it is the format for `change_log.ts`.
- F5. `specs/002-foundation/contracts/change-log-entry.md` defines:
  - the body members `seq` (integer), `ts` (string), `record_alias` (string or null), `actor` (`owner` or `system`), `outcome` (`ok`, `refused` or `failed`), `kind` (string), `details` (object of registered keys) and `prev_hash` (lowercase hex; 64 zeros for genesis)
  - `hash` = SHA-256 of the RFC 8785 canonical body, lowercase hex
  - a "Stored text" column for each detail key
- F6. `Error` (`crates/meep-core/src/errors.rs`) already has `ChainBroken { first_seq }`, `DetailRefused { key: DetailKey }` and `StoreFailed { cause: Cause }`. This directive adds no `Error` variant and no diagnostic code.
- F7. The names `ChainHash`, `ChainedEntry`, `canonical_body`, `seal`, `GENESIS` and `change_log_entry` don't occur anywhere under `crates/`.
- F8. The workspace denies `unwrap_used`, `expect_used`, `panic`, `todo` and `unimplemented` in non-test code (ERR-01 item 1). `cargo clippy -p meep-core --all-targets -- -D warnings` passes on `main` and prints one existing `unused dependency zeroize` warning, which is not yours to fix.
- F9. **Known-answer vectors.** The orchestrator computed them with a prototype of exactly the S2 rules, and checked both hashes with `sha256sum` on the body bytes. They are the EXACT constants in S1.1.

**Scope boundary:** kind registration, allowed-detail checks per kind, the stored `change_log` table, its triggers, append and `verify()` are T033 and T034. They are not in this PR.

---

## S0. Record

- **S0.1** Create branch `feat/002-change-log-entry` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-28_2028-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-28_2028-CT.md`

## S1. Tests (T029)

- **S1.1** Create `crates/meep-core/tests/change_log_entry.rs`. Start it with `#![allow(clippy::unwrap_used, clippy::expect_used)]`. Define these four constants with the EXACT text:

  EXACT:
  ```
  const GENESIS_BODY: &str = r#"{"actor":"system","details":{"format_version":"1"},"kind":"store_created","outcome":"ok","prev_hash":"0000000000000000000000000000000000000000000000000000000000000000","record_alias":null,"seq":0,"ts":"2026-11-22T08:00:00Z"}"#;
  const GENESIS_HASH: &str = "843075eaa49aeb5e58e6b30012810df611d07bdfa4e6399492686ef7622e7938";
  const SECOND_BODY: &str = r#"{"actor":"owner","details":{"address":"Alpha.Meep.Personal.Notes.Sample"},"kind":"record_created","outcome":"ok","prev_hash":"843075eaa49aeb5e58e6b30012810df611d07bdfa4e6399492686ef7622e7938","record_alias":"kq7m-x2rt","seq":1,"ts":"2026-11-22T08:00:01.5Z"}"#;
  const SECOND_HASH: &str = "76b0b8280002b01912b6e5d3b33b4c5aeeb2936695e79bdca9344ad801cf7bd1";
  ```

  and these two fixtures (`time::macros::datetime`):

  | Fixture | `seq` | `ts` | `record_alias` | `actor` | `outcome` | `kind` | `details` |
  |---|---|---|---|---|---|---|---|
  | `genesis_entry()` | 0 | `2026-11-22 08:00:00 UTC` | `None` | `System` | `Ok` | `store_created` | `[FormatVersion(1)]` |
  | `second_entry()` | 1 | `2026-11-22 08:00:01.5 UTC` | `Some("kq7m-x2rt")` | `Owner` | `Ok` | `record_created` | `[Address("Alpha.Meep.Personal.Notes.Sample")]` |

- **S1.2** Add these tests. Each one cites its source in a comment: data-model.md `change_log.seq`, `change_log.prev_hash` or `change_log.hash`, FR-013, FR-014, PLAN-17 or ERR-01.

  | Test function | Asserts |
  |---|---|
  | `the_genesis_entry_has_the_known_body_and_hash` | `canonical_body(&genesis_entry(), ChainHash::GENESIS)` as UTF-8 equals `GENESIS_BODY`; the sealed hash's `to_hex()` equals `GENESIS_HASH` |
  | `a_linked_entry_has_the_known_body_and_hash` | `second_entry()` linked to the genesis hash gives `SECOND_BODY` and `SECOND_HASH`; `prev_hash()` is the genesis hash; `entry()` equals `second_entry()` |
  | `reordered_members_give_identical_canonical_bytes` | `GENESIS_BODY`'s members written in reverse order, parsed with `serde_json::from_str` and encoded with `serde_json_canonicalizer::to_vec`, equal `canonical_body(&genesis_entry(), ChainHash::GENESIS)` |
  | `the_hash_is_sha256_of_the_canonical_body` | for `second_entry()`, `hash().to_hex()` equals the lowercase hex of `sha2::Sha256::digest` of `canonical_body` |
  | `prev_hash_is_inside_the_body` | the body of `second_entry()` linked to `GENESIS_HASH` contains `"prev_hash":"<GENESIS_HASH>"`; sealing the same entry to two different prev hashes gives two different hashes |
  | `the_genesis_entry_has_seq_zero_and_64_zeros` | `ChainHash::GENESIS.to_hex()` is 64 `0`s; sealing `genesis_entry()` to a non-genesis hash is `Err(Error::ChainBroken { first_seq: 0 })`; sealing `second_entry()` to `ChainHash::GENESIS` is `Err(Error::ChainBroken { first_seq: 1 })` |
  | `hashes_are_64_lowercase_hex` | a sealed hash is 64 characters, all `0-9a-f`; `from_hex` round-trips it; `from_hex` returns `None` for its uppercase form, for 63 characters and for 65 characters |
  | `an_entry_without_details_has_an_empty_details_object` | `second_entry()` with kind `record_deleted` and no details gives a body containing `"details":{}` |
  | `a_repeated_detail_key_is_refused` | `genesis_entry()` with details `[RecordCount(1), RecordCount(2)]` is `Err(Error::DetailRefused { key: DetailKey::RecordCount })` |
  | `a_time_that_cannot_be_written_is_refused` | `genesis_entry()` with `ts` `-0001-01-01 00:00:00 UTC` is `Err(Error::StoreFailed { cause: Cause::None })` |

  Commit; the tests fail to compile.
- **Accept when** (after S2):
  ```
  for t in the_genesis_entry_has_the_known_body_and_hash a_linked_entry_has_the_known_body_and_hash reordered_members_give_identical_canonical_bytes the_hash_is_sha256_of_the_canonical_body prev_hash_is_inside_the_body the_genesis_entry_has_seq_zero_and_64_zeros hashes_are_64_lowercase_hex an_entry_without_details_has_an_empty_details_object a_repeated_detail_key_is_refused a_time_that_cannot_be_written_is_refused; do grep -q "fn $t" crates/meep-core/tests/change_log_entry.rs || { echo "missing $t"; exit 1; }; done \
  && grep -qF '843075eaa49aeb5e58e6b30012810df611d07bdfa4e6399492686ef7622e7938' crates/meep-core/tests/change_log_entry.rs \
  && grep -qF '76b0b8280002b01912b6e5d3b33b4c5aeeb2936695e79bdca9344ad801cf7bd1' crates/meep-core/tests/change_log_entry.rs \
  && cargo test -p meep-core --test change_log_entry 2>&1 | tee /dev/stderr | grep -q 'test result: ok. 10 passed'
  ```

## S2. Entry model, canonical encoding and hash (T030)

- **S2.1** Create `crates/meep-core/src/change_log.rs` and add `pub mod change_log;` to `lib.rs`, in alphabetical order after `pub mod address;`. Its module doc cites contracts/change-log-entry.md, PLAN-17, FR-013, FR-014 and LOG-01. These public names and signatures are fixed:
  - `pub struct ChainHash([u8; 32])`, deriving `Debug, Clone, Copy, PartialEq, Eq, Hash`, with:
    - `pub const GENESIS: ChainHash` (32 zero bytes)
    - `pub fn to_hex(&self) -> String` (64 lowercase hex characters)
    - `pub fn from_hex(text: &str) -> Option<ChainHash>` (only exactly 64 characters of `0-9a-f`; anything else is `None`)
  - `pub struct ChainedEntry`, deriving `Debug, Clone, PartialEq, Eq`, with **private** fields `entry: LogEntryView`, `prev_hash: ChainHash` and `hash: ChainHash`, and:
    - `pub fn seal(entry: LogEntryView, prev_hash: ChainHash) -> Result<ChainedEntry, Error>`: computes `hash` as SHA-256 of `canonical_body(&entry, prev_hash)`. It is the only way to build a `ChainedEntry`.
    - `pub fn entry(&self) -> &LogEntryView`, `pub fn prev_hash(&self) -> ChainHash` and `pub fn hash(&self) -> ChainHash`
  - `pub fn canonical_body(entry: &LogEntryView, prev_hash: ChainHash) -> Result<Vec<u8>, Error>`
- **S2.2** `canonical_body` builds a `serde_json::Value` object with exactly these eight members and encodes it with `serde_json_canonicalizer::to_vec`:

  | Member | Value |
  |---|---|
  | `seq` | `entry.seq` as a JSON number |
  | `ts` | `to_rfc3339(entry.ts)` as a string |
  | `record_alias` | the alias as a string, or JSON `null` |
  | `actor` | `"owner"` or `"system"` |
  | `outcome` | `"ok"`, `"refused"` or `"failed"` |
  | `kind` | `entry.kind.as_str()` |
  | `details` | an object: for each value, key `value.key().as_str()`, value the JSON **string** `value.to_stored()` (D17-A); `{}` when there are none |
  | `prev_hash` | `prev_hash.to_hex()` |

  - The `actor` and `outcome` strings come from two private functions in `change_log.rs` with exhaustive `match`es and no wildcard arm. Don't change `ports.rs`.
- **S2.3** Refusals, checked in this order:

  | Case | Result |
  |---|---|
  | `entry.seq == 0` and `prev_hash != ChainHash::GENESIS`, or `entry.seq != 0` and `prev_hash == ChainHash::GENESIS` | `Err(Error::ChainBroken { first_seq: entry.seq })` |
  | a `DetailKey` appears twice in `entry.details` | `Err(Error::DetailRefused { key })` for that key |
  | `to_rfc3339` fails, or the encoder fails | `Err(Error::StoreFailed { cause: Cause::None })` |

  - No `From` impls, no `unwrap` or `expect`, and no wildcard arms.
  - The duplicate-key refusal is the orchestrator's reversible choice: an object can't hold one key twice, and silently keeping one value would lose data.
- **S2.4** In `specs/002-foundation/tasks.md`, tick T029 and T030 (`- [ ]` becomes `- [x]`). Change no other text.
- **Accept when:**
  ```
  cargo test -p meep-core \
  && cargo test -p meep-core --features testing \
  && cargo clippy -p meep-core --all-targets -- -D warnings \
  && cargo fmt --all --check \
  && grep -q '^pub mod change_log;$' crates/meep-core/src/lib.rs \
  && grep -q 'pub fn seal(entry: LogEntryView, prev_hash: ChainHash) -> Result<ChainedEntry, Error>' crates/meep-core/src/change_log.rs \
  && grep -q 'pub fn canonical_body(entry: &LogEntryView, prev_hash: ChainHash) -> Result<Vec<u8>, Error>' crates/meep-core/src/change_log.rs \
  && ! grep -nE '^\s*_ =>|\.unwrap\(\)|\.expect\(' crates/meep-core/src/change_log.rs \
  && ! git diff --name-only origin/main | grep -qE '^crates/meep-core/src/(ports|errors|detail)\.rs$' \
  && grep -qE '^- \[x\] T029 ' specs/002-foundation/tasks.md && grep -qE '^- \[x\] T030 ' specs/002-foundation/tasks.md \
  && bash .github/scripts/guard.sh && bash .github/scripts/check-sec05.sh && bash .github/scripts/check-logging.sh
  ```

## S3. Finish

- **S3.1** Whole-PR check:
  ```
  [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = "crates/meep-core/src/change_log.rs crates/meep-core/src/lib.rs crates/meep-core/tests/change_log_entry.rs docs/directives/Meep-Directive-ORC_2026-11-28_2028-CT.md specs/002-foundation/tasks.md " ]
  ```
- **S3.2** Open the PR as a draft, titled `Foundation: change-log entry and hash (002:T029, T030; PLAN-17, D17-A)`. Its body lists every instruction ID with its Accept-when command and raw output (with any local path replaced by `<repo>`), and every Deviation.
- **S3.3** Wait for `all-green` on the latest run. Then **stop and report to the orchestrator** (stop point in the standing rules). Don't mark the PR ready.
- **S3.4** When the orchestrator says the PR is ready, wait for Codex and handle each thread under the standing rules. Then send the A6 report. Don't merge.
