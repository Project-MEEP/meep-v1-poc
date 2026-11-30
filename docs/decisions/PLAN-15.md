# PLAN-15: Key hierarchy

- **ID:** PLAN-15
- **Status:** Confirmed (owner, 2026-11-20, as proposed in the plan for spec 002)
- **Date:** 2026-11-19
- **Owner:** Owner (proposed in the plan for spec 002)
- **Update 2026-11-29 (owner, D21-A):** on Windows, `OsKeyStore` writes the keychain slot's wrapping key as a generic credential with `Local` persistence, not the `Enterprise` persistence that `keyring` 4.2.0's `v1` store uses by default, so the credential never roams to the owner's logon sessions on other computers (FR-005: the key stays on the owner's machine). This makes `keyring-core` a direct dependency of `meep-storage`; it adds no new crate to `Cargo.lock`. The T035 spike confirmed both settings on Windows; T048 implements this.

## Decision

A random 256-bit store key in the OS keychain (`keyring` 4.2.0); a random 256-bit recovery key shown once, encoded as base32 groups, never stored; HKDF-SHA-256 subkeys with distinct labels for the database key, the record-wrapping key and the recovery wrap key; per-record 256-bit keys wrapped with XChaCha20-Poly1305 (record id as associated data); purpose subkeys derived from each record key; no recovery-key replacement in v1.0; a restored store gets a new store key and recovery key.

## Amended 2026-11-20

FOUND-12: the keychain now holds a wrapping key for a `keychain` slot instead of the data key itself, and every unlock method has a wrapped copy in `key_slots`. PLAN-29 (Confirmed 2026-11-20) replaces the base32 recovery-key encoding with digits, check digits and a key ID.

## Alternatives considered

A passphrase-derived recovery key; a 24-word phrase encoding; a single key for everything.

## Notes

Both keys are full-strength random values so no password-stretching is needed. Open: `keyring` backends per platform (recovery-key presentation was closed by PLAN-29, 2026-11-20). Refines PLAN-03, PLAN-04, PLAN-05.

Analysis fix (2026-11-19): key access goes through a `KeyStore` trait with `OsKeyStore` (keyring) and a test-only `InMemoryKeyStore`, so tests run on CI runners without a keychain (FOUND-07).
