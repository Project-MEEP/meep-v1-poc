# Spec 002 Story 3: deleting a record destroys it for good (T070; Story 3 scenarios 1 to 5;
# quickstart scenarios 7 to 9). Each scenario saves a record with sentinel content in a store made
# by `startup::start`, with an in-memory key store standing in for the keychain. "Meep starts
# again" ends the program before it and starts a new one, so each check also runs after a reopen.
Feature: Deleting a record destroys it for good

  Scenario: A deleted record cannot be read by any feature
    # Story 3 scenario 1, quickstart 7 (FR-010, R8, D55-A)
    Given a store Meep has made
    And a record saved with sentinel content
    When the owner deletes the record
    Then nothing can read, list, delete or key the record again
    When Meep starts again with its record store
    Then nothing can read, list, delete or key the record again

  Scenario: Nothing of a deleted record is left in what Meep manages
    # Story 3 scenario 2, quickstart 8 (FR-010, SC-002, D56-A, D64-A); the byte scan of the store
    # file, its write-ahead log and its free pages runs on the unencrypted test store in
    # crates/meep-storage/tests/destruction_scan.rs
    Given a store Meep has made
    And a record saved with sentinel content
    When the owner deletes the record
    And Meep stops
    Then the store folder holds only the store, its key slots and its lock
    And no file in the store folder holds the sentinel content
    When Meep starts again with its record store
    Then nothing can read, list, delete or key the record again

  Scenario: The change log shows only that a record was deleted and the date
    # Story 3 scenario 3, quickstart 7 (FR-011, R8, LOG-02 item A, D63-A)
    Given a store Meep has made
    And a record saved with sentinel content
    When the owner deletes the record
    And Meep starts again with its record store
    Then the last log entry is "record_deleted" by the owner for the record's alias, with no details and the date only
    And the earlier entries for the record keep its alias, its address and their kinds
    And no log entry holds the sentinel content
    And every log entry was read

  Scenario: A purpose value works before the deletion and is meaningless after it
    # Story 3 scenario 4, quickstart 9 (FR-012, NAMES-02, D55-A)
    Given a store Meep has made
    And a record saved with sentinel content
    When a feature asks for the record's purpose value for "edit_fingerprint"
    Then asking again gives the same value
    And another purpose gives a different value
    When the owner deletes the record
    Then the purpose value for "edit_fingerprint" is refused as not found
    When Meep starts again with its record store
    Then the purpose value for "edit_fingerprint" is refused as not found

  Scenario: Deleting does not claim to change earlier backups, and Meep says so
    # Story 3 scenario 5 (FR-010, R8, spec 001 FR-033, D29, D65-A); showing this message in the
    # delete confirmation is the names feature's (spec 001 T111) and the shared UI's (spec 010)
    Given a store Meep has made
    And a record saved with sentinel content
    When the owner deletes the record
    Then the message "record-delete-backups-note" reads "Backups you made and copies Meep kept before this deletion still contain this item until you delete them."
    And the deletion page in docs says that earlier backups and copies outside Meep cannot be recalled
