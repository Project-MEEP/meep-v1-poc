# Spec 002 Story 1 scenarios 7, 9 and 10: the start-up check as the owner meets it (T053, T081;
# FOUND-03, FOUND-04). Only the parts that need no rescue backup run here: the offer of a backup
# in scenarios 7 and 10 comes with User Story 5 (waves 7d and 7e), scenario 8 with wave 7d, and
# scenario 13 needs the shell. Edits outside Meep go through the test-only hook (D74-B, D80-A).
Feature: Meep checks the store each time it starts

  Scenario Outline: A partly damaged store opens read-only with a warning and is not changed
    # Story 1 scenario 7, read-only half (FOUND-03, FR-028, FR-029, D72-A, D76-B, D77-A)
    Given a store Meep has made
    And 3 records saved
    When Meep stops
    And <damage> outside Meep
    And Meep starts again with its record store
    Then the start warns that changes cannot be made
    And saving a record is refused because the store is read-only
    When Meep stops
    Then the store's files are unchanged apart from SQLite's index and the Diagnostic log

    Examples:
      | damage                        |
      | entry 2 is edited             |
      | the last page of the store is damaged |

  Scenario: After Meep stops unexpectedly the next start checks the store and opens it normally
    # Story 1 scenario 9 (FOUND-04, FR-024, FR-034). The stop is simulated per D81-A; the real
    # kill is crates/meep-storage/tests/crash/unexpected_stop.rs.
    Given a store Meep has made
    And 3 records saved
    When the power fails while Meep runs
    And Meep starts again with its record store
    Then the start shows no warning
    And the history verifies with 4 entries

  Scenario: When that check fails after an unexpected stop the store opens read-only with a warning
    # Story 1 scenario 10, read-only half (FOUND-04, FOUND-03, D72-A); the rescue backup comes
    # with User Story 5 (wave 7e)
    Given a store Meep has made
    And 3 records saved
    When the power fails while Meep runs
    And entry 2 is edited outside Meep
    And Meep starts again with its record store
    Then the start warns "history-does-not-verify" naming entry 2, then "store-read-only"
    And saving a record is refused because the store is read-only
