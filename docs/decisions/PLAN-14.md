# PLAN-14: Encrypted store access

- **ID:** PLAN-14
- **Status:** Confirmed (owner, 2026-11-20, as proposed in the plan for spec 002)
- **Date:** 2026-11-19
- **Owner:** Owner (proposed in the plan for spec 002)
- **Update 2026-11-29 (owner, D22 accepted):** SQLCipher's crypto provider may differ by platform, as `libsqlite3-sys` selects it when `OPENSSL_DIR` is not set: vendored OpenSSL on Windows, Apple CommonCrypto on macOS, and the system `libcrypto` on Linux. The choice is reversible by changing the `rusqlite` feature. Not yet verified: whether a store written with one provider opens with another.
- **Update 2026-12-28 (dependency bump, PR 247):** the version is now `rusqlite` 0.44.0 (SQLCipher 4.21.0). The decision stands; a store written by SQLCipher 4.20 opens with 4.21 (`tests/cross_version_store.rs`).

## Decision

`rusqlite` 0.43.0 with `bundled-sqlcipher-vendored-openssl` on Windows (verified), and `bundled-sqlcipher` where a system OpenSSL exists (the owner's R2 choice at product level); open with a raw 256-bit key derived from the store key, WAL mode, `synchronous=FULL`, `secure_delete=ON`.

## Alternatives considered

Plain SQLite with application-level encryption; a system SQLCipher through the `sqlcipher` feature; another encrypted database.

## Notes

Spike on this PC (2026-11-19): plain `bundled-sqlcipher` fails without `OPENSSL_DIR`. `bundled-sqlcipher-vendored-openssl` **passes** once Strawberry Perl is installed and the project is on a short path: SQLCipher 4.20.0 community, content not visible in the file, opening without the key fails; a cold debug build took 7 min 41 s. Windows build prerequisites: C++ Build Tools, Strawberry Perl on PATH, the vendored feature, and a **short build-folder path** (the `target` folder path must be 121 characters or fewer; Windows long paths were enabled and did not fix a deep path because the OpenSSL build tools are not long-path aware; fallback `CARGO_TARGET_DIR=C:\mt`). CI gets a `windows-latest` build and unit-test job in the `all-green` gate, with a build cache because OpenSSL is compiled from source. Open: macOS and Linux builds. Refines PLAN-02.

Analysis fix (2026-11-19): `plaintext-test-store` and `in-memory-key-store` are test-only cargo features, never default, never in release builds (FOUND-07). The store core is built in the foundational phase so later tasks can use it.
- **Update 2026-11-28 (owner, D8-A, D9 item d):** the store is opened with a raw 256-bit key, `PRAGMA key = "x'<64 lowercase hex characters>'"`, so SQLCipher does no key derivation of its own (the key is already derived from the store key). The SQLCipher 4 settings are pinned with `PRAGMA cipher_compatibility = 4`, so a library default change cannot silently change the file format. `PRAGMA cipher_memory_security = ON` wipes SQLCipher's memory after use. `busy_timeout` is 5000 ms.
- **Implementation note 2026-11-28 (orchestrator, reversible):** `foreign_keys = ON` on every open (research.md); every setting that SQLite or SQLCipher can report back is read back after it is set, and a value that did not take refuses the open.
- **Update 2026-11-29 (T038, verified in CI):** macOS and Linux build with no extra setup. The `build-macos` job (macos-latest) builds the workspace and runs its tests, and the `unit` job (ubuntu-latest) covers Linux. When `OPENSSL_DIR` is not set, the build script of `libsqlite3-sys` 0.40.0 picks the crypto provider, so it differs by platform: the vendored OpenSSL, linked statically, on Windows; the system OpenSSL (`libcrypto`, a runtime dependency) on Linux; Apple CommonCrypto (the Security framework) on macOS. `crates/meep-storage/tests/cipher_build.rs` checks SQLCipher 4.20 and the expected provider on every platform. Not yet verified: that a store written with one provider opens with another (SQLCipher documents the same file format for the same settings). Open for the owner: whether CommonCrypto on macOS and the system OpenSSL on Linux are accepted, or every platform uses the vendored OpenSSL.
