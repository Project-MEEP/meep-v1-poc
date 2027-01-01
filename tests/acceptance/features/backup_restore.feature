# Spec 002 Story 5: the owner backup and its restore (T108; Story 5 scenarios 1 to 7, 11 to 13 and
# 15 to 19; quickstart scenarios 12 to 15, 17 and 18). Each scenario saves synthetic records from two
# sample features in a store made by `startup::start`, with an in-memory key store standing in for
# the keychain; a backup is made by `write_backup`, read back from its file, and restored through
# the preview, prepare, the new key typed back and commit. "Another computer" is a second folder
# with a keychain of its own. The rescue backup scenarios (8, 9, 10 and 14) are in
# damaged_store.feature.
#
# What waits, and is not faked here:
# - Scenario 11, the message that shows the new recovery key (restore-new-recovery-key): no product
#   function returns it yet, so it is not judged here; the restored store's own outcome message, the new
#   key typed back, and the old keys failing are.
# - Scenario 15, the archive's own format version: no public function writes an archive of another
#   format version, so the scenario uses a feature whose data is of a newer major version (FR-039) and
#   checks that the archive's own version is the current one; an archive of a newer format version is
#   judged by crates/meep-backup/tests/version.rs.
# - Scenarios 16, 17 and 19, "on screen": the time, "Make another backup" and "Last successful
#   backup" are checked as owner messages with their approved text; showing them waits for the
#   shell's pages. So does the restore page that shows the new recovery key once (T108's own line).
# - Scenario 18, a failure after bytes are written: both places here fail before anything is written.
#   A failure after that is crates/meep-backup/tests/write_failpoints.rs.
# - Quickstart 16 (a kill at every point) and 27 (a kill during a rescue) need a second program:
#   crates/meep-storage/tests/crash/. Quickstart 26 (format description against the read-me) is
#   the format-docs test of T106 and T107, which is not written yet.
Feature: The owner backup and its restore

  Scenario: An owner backup holds every record, each feature's fragment and what is needed to read it without Meep
    # Story 5 scenario 1, quickstart 12 (FR-036, FR-037, principle 27)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When the owner makes an owner backup
    Then the backup file holds 5 records, 3 from the notes feature and 2 from the tasks feature
    And it holds each feature's data and schema, the store's data and both schemas in standard formats
    And it can be read with no key and no Meep running

  Scenario: A restore into an empty store brings every record back and backing it up again gives an equal backup
    # Story 5 scenario 2, quickstart 13 (FR-018, SC-004)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    And the owner has made an owner backup
    When the backup is restored into an empty store
    Then every record is back exactly as it was
    And a backup of the restored store holds the same data, schemas and account as the first

  Scenario Outline: A store that already holds records asks for "Replace everything" before anything changes
    # Story 5 scenario 3, quickstart 14 (FR-017, NAMES-05)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    And the owner has made an owner backup
    And a note is saved after the backup
    When the owner tries to restore the backup into this store answering <answer>
    Then Meep warns "restore-needs-replace-everything" and nothing is changed
    When the owner restores the backup into this store answering "Replace everything"
    Then the store holds the backup's 5 records and not the later note

    Examples:
      | answer                  |
      | ""                      |
      | "replace everything"    |
      | "Replace everything "   |

  Scenario: A backup that breaks a rule is refused whole with every problem listed
    # Story 5 scenario 4, quickstart 15 (FR-017, FR-019, NAMES-05)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    And an owner backup in which a record is at an invalid address and another has content its feature refuses
    When the owner previews restoring that backup into this store
    Then the preview refuses the backup whole and the message lists 2 problems
    And nothing in the store has changed

  Scenario: A restore that fails partway leaves the store exactly as it was and says so
    # Story 5 scenario 5 (NAMES-05, all-or-nothing; SC-005). The failure is a backup file that stops
    # being readable after half of it: the restore has begun by then. The kill at every point is
    # crates/meep-storage/tests/restore_model.rs and crash/restore.rs.
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    And the owner has made an owner backup
    And a note is saved after the backup
    When the owner confirms the restore and the backup file stops being readable partway
    Then the restore is refused and the store holds exactly what it held before
    And Meep says plainly that nothing was changed

  Scenario: A fragment for a feature that is not installed is named and not dropped
    # Story 5 scenario 6 (FR-019, NAMES-05)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    And the owner has made an owner backup
    When the owner previews restoring it where only the notes feature is installed
    Then the preview refuses the backup naming the fragment "sample-tasks" as one this Meep cannot read
    And nothing in the store has changed

  Scenario: The owner backup is a plain open file and the owner is warned of it when it is made
    # Story 5 scenario 7 (FOUND-02, FR-023)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When the owner makes an owner backup
    Then the first thing the owner is told is "backup-not-encrypted-warning"
    And that message says anyone who has the file can read it and suggests keeping it somewhere safe
    And the file is a plain zip that starts with the zip signature and names its parts in the clear

  Scenario: A restore adopts the backup's account ID, gives a new recovery key and the old one does not open the new store
    # Story 5 scenario 11, quickstart 23 for an owner backup (FR-032, SC-011, R7, R9, FOUND-03)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    And the owner has made an owner backup
    And an empty store on another computer
    When the backup is restored into an empty store
    Then the restored store uses the account ID of the backup
    And a new recovery key was shown, different from the old ones
    And neither old recovery key opens the restored store but the new one does

  Scenario: An owner backup is one zip with a read-me, a manifest, the data and the schemas, and a format version
    # Story 5 scenario 12, quickstart 12 (FOUND-05, FR-036, FR-037)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When the owner makes an owner backup
    Then the backup is one zip file named for its moment, with a format version
    And it holds the read-me, the manifest, the data and the schemas

  Scenario: The read-me is complete on its own
    # Story 5 scenario 13 (FOUND-05, FOUND-02)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When the owner makes an owner backup
    Then the read-me in the file is the one that explains the backup on its own

  Scenario: A backup made with a newer incompatible version is refused with a plain message
    # Story 5 scenario 15, quickstart 18 (FR-039, FOUND-05)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    And an owner backup made by a feature whose data is of a newer major version
    When the owner previews restoring that backup into this store
    Then the preview refuses it as made by a newer version of Meep and guesses nothing
    And nothing in the store has changed

  Scenario: A backup made while changes are saved delays none of them and shows the store as of its start
    # Story 5 scenario 16, quickstart 17 (FOUND-06, FR-015, FR-041, SC-016). The save is made by a
    # feature's export, so it happens while the backup is being made.
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When a record is saved while the owner's backup is being made
    Then the save went through normally
    And the backup shows the store as it was when the backup started and says so

  Scenario: A change made after the backup's moment is told, and the next backup does not tell it again
    # Story 5 scenario 17, quickstart 17 (FOUND-06, FR-042)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When a record is saved while the owner's backup is being made
    Then Meep says the changes made after the backup's moment are not in it and offers to make another
    And a backup made after that says nothing of later changes

  Scenario Outline: A backup that cannot be made leaves no file that looks like a backup and says so
    # Story 5 scenario 18 (FOUND-06, FR-043). The kill at every point of a write is
    # crates/meep-backup/tests/write_failpoints.rs and crates/meep-storage/tests/crash/.
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When the owner makes an owner backup into <place>
    Then the backup failed plainly and no file looks like a complete backup

    Examples:
      | place                          |
      | a-folder-that-does-not-exist   |
      | a-path-that-is-a-file          |

  Scenario: Settings can say when the last successful backup was made
    # Story 5 scenario 19 (FOUND-06, FR-044)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    Then Settings would say that no backup has been made
    When the owner makes an owner backup
    Then Settings would say when the last successful backup was made
