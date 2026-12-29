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

## Spike result (T035, 2026-11-29)

Checked against the sources of `keyring` 4.2.0, `keyring-core` 1.1.0 and the three platform store crates, and by `crates/meep-storage/tests/keyring_spike.rs` run by hand on Windows 11.

- **Features.** `keyring` 4.2.0 is a thin layer over `keyring-core` 1.1.0. Its default feature `v1` picks one store per platform; `cli` links every store and is not needed. Meep keeps the default feature set, so no dependency changes for the backends.
- **Windows.** `v1` uses `windows-native-keyring-store` 1.1.0: a generic credential in the Windows Credential Manager whose target name is `<user>.<service>`, holding at most 2,560 bytes (the 32-byte wrapping key fits). Verified: a synthetic secret is stored, read and deleted, and no entry is left afterwards.
- **Windows persistence.** A `v1` entry is written with `Enterprise` persistence, which Windows also makes visible to the same user's logon sessions on other computers (a roaming profile). `Local` persistence keeps the credential on this computer. It needs `keyring_core::Entry::new_with_modifiers` with `persistence` set to `Local`, because a `v1` entry takes no modifiers. Both verified on Windows 11. Which one T048 uses is owner decision D21.
- **macOS.** `v1` uses `apple-native-keyring-store` 1.0.2 with its `keychain` feature: a generic-password item in the legacy (login) keychain, through `security-framework`. Not run here; T046 runs it in the macOS CI job (T038).
- **Linux and other Unix.** `v1` uses `zbus-secret-service-keyring-store` 1.0.1 with `crypto-rust`: the Secret Service over the session D-Bus. It needs a running session bus and a Secret Service provider (for example GNOME Keyring or KeePassXC). The store connects when it is created, so without them every entry fails with `NoDefaultStore`. GitHub's Linux runners have neither, which is why T046 is ignored there. The kernel keyutils store is reachable only through `cli`, so it is not used.
- **Licenses.** All four crates are MIT OR Apache-2.0 and already in `Cargo.lock`, so `cargo deny` sees no new crate. The spike adds `keyring-core` 1.1.0 as a dev-dependency only.

- **Implementation note 2026-11-29 (orchestrator, reversible; T046, T048):** `OsKeyStore` names each entry with the service `meep` and the store's `store_id` as the user, writes it with `Local` persistence on Windows (D21-A), and maps every platform failure to `E-STORE-OPEN-FAILED` with no cause, because the keychain is read and written only while a store is created or opened. `crates/meep-storage/tests/os_keystore.rs` replaces the T035 spike file and runs the same `KeyStore` rules as the in-memory double; its keychain tests run in the `build-windows` and `build-macos` CI jobs.
- **Update 2026-11-30 (owner, D23; T043, T049):** every subkey is 32 bytes of HKDF-SHA-256. The database key (`meep/db-key/v1`) and the record-wrapping key (`meep/record-wrap/v1`) are derived from the data key with no salt; the data key is already 32 uniformly random bytes (RFC 5869 section 3.1). The recovery wrap key (`meep/recovery-wrap/v1`) is derived from the recovery key's 256 bits with the 16 raw bytes of the store id (the UUID's binary form, not its text) as the salt. Known-answer tests in `crates/meep-storage/tests/key_hierarchy.rs` fix these values, so changing any of them breaks every existing store.
- **Implementation note 2026-12-27 (owner, by card 2026-12-27; RUSTSEC-2026-0724):** `meep-storage` uses `keyring-core` and the platform store crates directly, no longer through the `keyring` crate. `keyring` 4.2.0 picks one of these stores and registers it, and nothing more; its Linux store holds `zbus` at version 5, and the fix is in `zbus` 6.9.0. It has to go on every platform: kept for Windows and macOS alone, it still puts `zbus` 5 in `Cargo.lock`, which `cargo deny` reads whole. Using the store crates without `keyring` was part of option C of D21 on 2026-11-29, when the owner chose A. On 2026-12-27 the owner was asked again, because of the advisory: "OK to drop the 'keyring' library on Windows and Mac too, and merge once every check is green?" Answer: "Yes, drop it and merge (Recommended)".
  - **Windows and macOS:** the same store crates at the same versions (`windows-native-keyring-store` 1.1.0, `apple-native-keyring-store` 1.0.2 with `keychain`; since #264, 2026-12-29, `Cargo.lock` has 1.0.3), opened once per process as before. D21-A is unchanged.
  - **Linux:** `zbus-secret-service-keyring-store` 2.0.0 instead of 1.0.1, with `crypto-rust` as before. An entry keeps its stored form: the default collection, the attributes `service` and `username`, the label, the content type `application/octet-stream` and the raw bytes. So a key that an earlier version stored is found, read, replaced and deleted. `crates/meep-storage/tests/linux_secret_service.rs` pins that form and was run against both versions.
