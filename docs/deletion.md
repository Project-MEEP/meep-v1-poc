# Deleting a record

What deleting a record in Meep does, what it cannot do, and what the change log keeps
(spec 002 User Story 3; FR-010, FR-011, FR-012, R8, LOG-02 item A; task T070).

## What deleting does

- The live store destroys the record's content and its own key. From that moment you and Meep's features cannot read the record from that store (FR-010, R8).
- Its old bytes are then erased from the live store, including the store file, its history working
  files (the write-ahead log) and its freed space (FR-010, SC-002). Meep does this straight after
  the deletion. If a backup or another reader is using the store at that moment, Meep does not
  wait for it (FR-041). Then, or if the erasure fails, it is tried again before each later change
  is saved, when Meep closes the store once no backup is reading it, and when Meep next starts,
  until it succeeds (D56-A, D71-A). Until it has succeeded, the old bytes are still in the store
  file, so someone who held both that file and the store's key could recover the record. Once it
  has succeeded, not even they can.
- Values a feature made from the record's key for a purpose (for example a fingerprint of an
  earlier value) become meaningless, because the key they came from is gone (FR-012, NAMES-02).
- The change log gains one entry: that a record was deleted, and the date (FR-011).

## What deleting cannot do

Deleting a record leaves these copies alone (FR-010, R8, spec 001 FR-033).

- **Earlier restore safety copies and pending log copies** can still hold the record and its key. Keep this in mind if you keep the copies.

- **Backups and exports made before the deletion still contain the record and its key**, until
  you delete those backups or exports yourself. Meep does not change them, and does not claim to.
- **Copies outside Meep cannot be recalled.** Anything copied, printed, exported or shared before
  the deletion stays wherever it went.

When you delete, Meep tells you so (`record-delete-backups-note`, wording approved by the owner,
D29, updated 2026-12-29 for #262):

> Backups you made and copies Meep kept before this deletion still contain this item until you delete them.

## What the Diagnostic log keeps after a deletion

**Proposed** (T133; LOG-02 item A asks that this is listed). The Diagnostic log is a separate encrypted file about errors. Deleting a record does not remove its rows there. A row about an error with that record can keep:

- the record's alias, which no longer leads to anything;
- which part of the record it was about (for example `name.part[2].family`);
- the shape of the value: how many characters and bytes it had, its script (for example Latin or Arabic), and whether its text form was normalized;
- the error's code and the time.

It never holds the content, the address or the key. These rows go when the log reaches its size limit (oldest first), or when the log is replaced. After a restore, the earlier store's log is kept in the safety copy with that store's files, and goes when that copy goes (the owner, 2026-12-30). A log that cannot be moved whole, such as a damaged one, is deleted by the restored store's first start instead.

## What the change log keeps after a deletion

The change log is append-only, so a deletion adds an entry and changes none (FR-013, FR-014).
After a record is deleted (LOG-02, FR-011):

- **The deletion entry** holds only the fact that a record was deleted (`record_deleted`), the
  record's alias, and the date, with no time of day. It holds no content, no key and no address.
- **The earlier entries for that record** stay as they were. They keep:
  - the record's alias;
  - its address (for example `Alpha.Meep.Personal.Notes.Sample`);
  - the kinds of the events (for example `record_created`, `record_updated`, `name_added`);
  - the roles and positions of the parts that changed (for example `family[2]`);
  - their dates and times.
- A feature may log its own event with the deletion (for example a name's deletion); it carries
  the same date only, and only the details the feature registered.
- The log names a record by its alias, never by its id (FR-048), and none of these entries holds
  the record's content or its key (FR-014).

These earlier entries survive by design: the log is a hash chain, so it cannot be rewritten
without breaking it. A tamper-evident log cannot also forget, which is why content never goes into
it (LOG-01, LOG-02 item A).

Part roles can say something on their own: a role such as `particle` can hint at a naming
tradition, even though the name itself is gone (LOG-02).
