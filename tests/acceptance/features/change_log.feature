# Spec 002 Story 4: every change is recorded in a tamper-evident history (T081; Story 4 scenarios 1
# to 8; quickstart scenarios 10, 11, 20, 24 and 28). Each scenario runs on the encrypted store a
# first run made, with an in-memory key store standing in for the keychain. Edits "outside Meep"
# go through the test-only hook behind the in-memory-key-store feature (owner decisions D74-B,
# D80-A) and happen only after Meep stops (FR-024).
Feature: Every change is recorded in a tamper-evident history

  Scenario: A save adds an entry at the end with its time, the record and only its registered details
    # Story 4 scenario 1 (FR-014, FOUND-01, R8)
    Given a store Meep has made
    And 1 record saved
    Then the last entry is "record_created" at the time of the save, names the record by its alias and holds only the address

  Scenario: A history of several entries verifies and says how many it checked
    # Story 4 scenario 2, quickstart 10 (FR-013, SC-003)
    Given a store Meep has made
    And 3 records saved
    When Meep starts again with its record store
    Then the start shows no warning
    And the history verifies with 4 entries

  Scenario Outline: A history edited outside Meep opens read-only and names the first broken entry
    # Story 4 scenario 3, quickstart 10 (FR-013, FR-028, SC-003, D67-A, D72-A, D76-B)
    Given a store Meep has made
    And 3 records saved
    When Meep stops
    And entry 2 is <edit> outside Meep
    And Meep starts again with its record store
    Then the start warns "history-does-not-verify" naming entry 2, then "store-read-only"
    And saving a record is refused because the store is read-only
    And the history check fails at entry 2

    Examples:
      | edit    |
      | edited  |
      | removed |
      | moved   |

  Scenario: Changing or removing an earlier entry is refused
    # Story 4 scenario 4, quickstart 11 (FR-014): the record store has no way to change or remove
    # an entry, and the store's own rules refuse it even from outside Meep
    Given a store Meep has made
    And 3 records saved
    When Meep stops
    Then an attempt to change entry 1 is refused
    And an attempt to remove entry 1 is refused
    When Meep starts again with its record store
    Then the start shows no warning
    And the history verifies with 4 entries

  Scenario: A feature cannot put content or key material in an entry
    # Story 4 scenario 5, quickstart 11 (FR-014, FOUND-01, R8)
    Given a store Meep has made
    And 1 record saved
    When a feature saves a record with its own kind and a detail it did not register for it
    Then the save is refused for that detail and nothing is written
    And no detail can hold key-shaped text or the record's content

  Scenario: A feature's own kind is logged in the same entry format
    # Story 4 scenario 6 (FOUND-01, FOUND-08, D52-A)
    Given a store Meep has made
    And 1 record saved
    When a feature saves a record with its own kind "name_edited" and the changed part "family" at 1
    Then the last two entries are "record_created" then "name_edited", for the same record at the same time
    And the history verifies with 4 entries

  Scenario: The history message names the entry and the likely causes, never an intruder
    # Story 4 scenario 7, quickstart 24 (FR-033, FOUND-03, D29)
    Given a store Meep has made
    And 3 records saved
    When Meep stops
    And entry 2 is edited outside Meep
    And Meep starts again
    Then the history message reads the approved text naming entry 2
    And it names a software fault or editing outside Meep, and no intruder

  Scenario: Data that cannot be read gives a different message from a broken history
    # Story 4 scenario 8, quickstart 24 (FR-033, FOUND-03, D72-A, D75-A); the approved text with the
    # rescue backup offer returns with User Story 5 (D86-A)
    Given a store Meep has made
    And 3 records saved
    When Meep stops
    And the last page of the store is damaged outside Meep
    And Meep starts again with its record store
    Then the start warns only "store-damaged-readonly-interim"
    And saving a record is refused because the store is read-only
    And that message is not the history message

  Scenario: After a hard stop the next start checks the store and opens it normally
    # Quickstart 20 (FR-034, SC-013, FOUND-04, D71-A). Per owner decision D81-A the power cut is
    # simulated: the store folder is copied as it stands while Meep runs with a pending write-ahead
    # file. The real kill is crates/meep-storage/tests/crash/unexpected_stop.rs.
    Given a store Meep has made
    And 3 records saved
    When the power fails while Meep runs
    And Meep starts again with its record store
    Then the start shows no warning
    And the history verifies with 4 entries
    And a record can be saved
    And no first-run marker is left in the store folder

  Scenario: A clock set back between two saves leaves the history verifying and in order
    # Quickstart 28 (FR-013)
    Given a store Meep has made
    And 1 record saved
    When Meep starts again with its record store and the clock set back a day
    And another record is saved
    Then the newest entry is dated a day before the one before it, and follows it in order
    And the history verifies with 3 entries
