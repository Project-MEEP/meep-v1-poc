# Stores written by SQLCipher 4.20

Made-up content only, under a fixed synthetic test key (bytes 0xA0 to 0xBF; see
`tests/cross_version_store.rs`). Not a real store.

- Written by: commit `f97b8f2` of `main` (rusqlite 0.43.0, SQLCipher 4.20.0), through
  `Store::create` and the record store (`Records::save`, `Records::update`).
- `closed/store.db`: closed cleanly. Three records, one updated, and a change log of six entries.
- `pending-log/store.db` and `store.db-wal`: the same writes, copied while the store was open, so
  the write-ahead log holds changes not yet folded into the file.
- Read by: `cargo test -p meep-storage --test cross_version_store` on the new build. It works on
  copies in a temporary folder and checks that the files here are unchanged.

To write them again, on a checkout whose `Cargo.lock` has SQLCipher 4.20 (commit `f97b8f2`), copy
`tests/cross_version_store.rs` there and run:

    cargo test -p meep-storage --test cross_version_store -- --ignored write_the_fixtures

SHA-256 of the files as written (pinned in the test; a changed file fails every test with a message):

    fff45cd2364e75d0ec68a3aaf19702831c1502cd8acbe57b6be60e26f04e5bc7  closed/store.db
    87de29282d601bc877cab8352aeb6b51d7ddce27e69f23edbdfbbc1399ff0ac4  pending-log/store.db
    88b560ad1ff9a1f20f688284985a790a11aa0bfadc29e8be3f8c6b8fefc1274e  pending-log/store.db-wal

The generator refuses to run unless the engine reports SQLCipher 4.20.x, and it writes to a
temporary folder first. After writing again, pin the sums it prints (`PIN ...`) here and in the test.

Do not regenerate them with a newer SQLCipher: the point is the older writer.
