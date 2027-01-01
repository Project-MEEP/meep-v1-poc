# Spec 002 Story 5, the damaged-store half: a store opened for viewing only and its rescue backup
# (T108; Story 5 scenarios 8, 9, 10 and 14; quickstart scenarios 21, 22 and 23). A store is damaged
# outside Meep by the test-only hook of the other features (D74-B, D80-A; it edits the history or
# makes one note unreadable), opened for viewing by
# `damaged::view_fixture` (the test variant of the folder judgement, as the storage tests use), and
# rescued by `write_rescue`; the rescue backup is restored into an empty store on another computer
# through the preview, prepare, the new key typed back and commit.
#
# What waits, and is not faked here:
# - Quickstart 27 (a kill during a rescue) needs a second program: crates/meep-storage/tests/crash/.
# - The rescue offer on a page (Story 1 scenarios 7 and 10) waits for the shell's pages.
Feature: A damaged store is opened for viewing only and can be rescued

  Scenario: A partly damaged store opens for viewing with a warning and its files are not changed
    # Quickstart 21 (FR-028, FR-029, SC-012)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When Meep stops
    And entry 2 is edited outside Meep
    And the owner opens the damaged store for viewing
    Then the owner is warned that Meep opened what it could and that changes cannot be made
    And every change is refused as read-only
    When the damaged store is closed
    Then the store's files are byte for byte what they were before it was opened

  Scenario: A rescue backup of a store whose history does not verify holds every record and is labeled
    # Story 5 scenario 8, quickstart 22 (FR-030, SC-010, FOUND-03)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When Meep stops
    And entry 2 is edited outside Meep
    And the owner opens the damaged store for viewing
    And the owner makes a rescue backup
    Then the rescue backup is labeled as coming from a damaged store
    And the rescue backup holds all 5 records
    And the store's files are byte for byte what they were before it was opened

  Scenario: A rescue backup of a store with an unreadable note holds every record that could be read and lists the rest
    # Story 5 scenario 8, quickstart 22 (FR-030, FR-045, SC-010, FOUND-03)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When Meep stops
    And a note is damaged outside Meep
    And the owner opens the damaged store for viewing
    And the owner makes a rescue backup
    Then the rescue backup is labeled as coming from a damaged store
    And the rescue backup holds 4 records and lists the damaged note as unreadable
    And the damaged store lists the same records the rescue backup holds
    And the store's files are byte for byte what they were before it was opened

  Scenario: Importing a rescue backup shows the warning and the list again
    # Story 5 scenario 9 (FOUND-03, FR-030)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When Meep stops
    And a note is damaged outside Meep
    And the owner opens the damaged store for viewing
    And the owner makes a rescue backup
    And the owner previews the rescue backup in an empty store
    Then the preview says it is a rescue backup from a damaged store and lists what could not be read
    When the rescue backup is restored into an empty store
    Then the restore repeats the same warning before and after the key is typed back

  Scenario: A rescue backup restores cleanly, its old history is only an unverified archive and a new history starts
    # Story 5 scenario 10, quickstart 22 (FOUND-03, FR-031, FR-038, SC-010)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When Meep stops
    And entry 2 is edited outside Meep
    And the owner opens the damaged store for viewing
    And the owner makes a rescue backup
    And the rescue backup is restored into an empty store
    Then the restored store verifies and holds every record the rescue backup held
    And its history starts new with an entry "restored_from_rescue_backup" dated the day of the restore
    And the old history is kept apart as an unverified archive

  Scenario: After a rescue restore the old recovery key fails and the new one opens the store
    # Quickstart 23 (FR-032, SC-011, FOUND-03, R7)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When Meep stops
    And entry 2 is edited outside Meep
    And the owner opens the damaged store for viewing
    And the owner makes a rescue backup
    And the rescue backup is restored into an empty store
    Then neither old recovery key opens the restored store but the new one does

  Scenario: A rescue backup's own part lists what it left out, and its read-me repeats that and keeps the old history apart
    # Story 5 scenario 14 (FOUND-05, FOUND-03)
    Given a store Meep has made
    And 3 notes and 2 tasks saved by two features
    When Meep stops
    And a note is damaged outside Meep
    And the owner opens the damaged store for viewing
    And the owner makes a rescue backup
    Then the rescue backup's own part lists the damaged note as unreadable
    And the read-me in the rescue backup repeats what could not be read and keeps the old history apart
