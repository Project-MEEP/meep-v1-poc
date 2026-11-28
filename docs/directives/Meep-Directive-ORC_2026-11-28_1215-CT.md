# Meep-Directive-ORC_2026-11-28_1215-CT

| Field | Value |
|---|---|
| Targets | PR #51, branch `feat/002-store-core`. Second addendum to `Meep-Directive-ORC_2026-11-28_0730-CT`, run after `…_1155-CT` |
| Expected head | Whatever the PR head is once 1155's steps are done. Stop if `apply_key` no longer runs the key statement with `execute_batch`. |
| Supersedes | 0730 S4.4's choice of `execute_batch`, for the key statement only |
| Standard | STD-02 |

**Owner confirmation:** none needed. This is a reversible hardening inside D11-A's intent ("in a buffer that is wiped after use"). It changes no format, code or owner text. The owner sees it in the merge ask.

## Verified facts (orchestrator's researcher, sources in the bundled `sqlcipher.c` of `sqlcipher-src` 420.0.0 and in rusqlite 0.43.0)

- F1. Freeing a lookaside slot (`sqlite3DbFreeNN`, around c:32374-32400) puts it back on a free list without calling `sqlcipher_mem_free`. Release builds don't scrub it (the `memset` is under `SQLITE_DEBUG`). The bytes stay until the slot is reused or the connection closes.
- F2. With the default `SQLITE_DEFAULT_LOOKASIDE 1200,40` and 128-byte small slots, all three copies of the 82-byte key statement land in lookaside. They are prepare's SQL copy, the statement's own copy, and the pragma value.
- F3. `SQLITE_PREPARE_PERSISTENT` turns lookaside off for that prepare (around c:155192-155195), so all three copies come from the heap. The heap is wiped on free because `cipher_memory_security` is on by then. rusqlite exposes this safely as `Connection::prepare_with_flags` with `PrepFlags::SQLITE_PREPARE_PERSISTENT`.
- F4. `PRAGMA key` returns a row ("ok"), so the statement must be stepped through its rows, not run with `execute`.

## S1. Key statement without lookaside

- **S1.1** In `apply_key`, replace the `execute_batch(&stmt)` call with:
  ```rust
  let mut s = conn.prepare_with_flags(&stmt, rusqlite::PrepFlags::SQLITE_PREPARE_PERSISTENT)?;
  let mut rows = s.query([])?;
  while rows.next()?.is_some() {}
  ```
  - The `// SEC-05 exception (D11)` marker moves to the `prepare_with_flags` line. It stays the only marker in the crate.
  - Drop `rows` and `s` before the `Zeroizing` buffer goes out of scope.
  - Update `apply_key`'s doc comment: which copies exist, that they now come from the heap and are wiped on free, and a citation of F3. Note that SQLite documents the flag as a hint, so re-check it on every SQLCipher upgrade.
- **S1.2** Add `.prepare_with_flags(` and `::prepare_with_flags(` to check 5(b)'s list of SQL-taking calls in `.github/scripts/check-sec05.sh`. Add a probe line for it to the S5.2 negative dry run of `…_1155-CT`, and record the output.
- **S1.3** The existing tests must pass unchanged, in particular the wrong-key, order and settings tests. Lookaside use can't be observed without unsafe code, so this change has no dedicated test. Say so in the PR body.
- **Stop if:** the key no longer takes effect, which any keyed test would show, or `prepare_with_flags` isn't available in rusqlite 0.43.0.

## S2. Record

- **S2.1** Commit this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-28_1215-CT.md`, before the S1 change. Cite its IDs in the PR body.

## Accept when

```
grep -q 'SQLITE_PREPARE_PERSISTENT' crates/meep-storage/src/store.rs \
&& ! grep -q 'execute_batch(&stmt' crates/meep-storage/src/store.rs \
&& [ "$(git grep -c 'SEC-05 exception (D11)' -- crates/meep-storage/src | awk -F: '{s+=$2} END {print s+0}')" -eq 1 ] \
&& grep -q 'prepare_with_flags' .github/scripts/check-sec05.sh \
&& cargo test -p meep-storage && cargo test -p meep-storage --features plaintext-test-store \
&& bash .github/scripts/check-sec05.sh
```

## Not in scope

- Turning lookaside off for the whole build (`LIBSQLITE3_FLAGS=-DSQLITE_DEFAULT_LOOKASIDE=0,0` through `.cargo/config.toml`) adds a measurable cost to every allocation under memory security. It is held as an optional extra protection, and the owner decides it later if wanted.
