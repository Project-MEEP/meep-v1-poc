# Spec 002 Story 2: every record carries the same standard envelope (T063; Story 2 scenarios 1 to
# 6; quickstart scenarios 5 and 6). Records are saved in a store made by `startup::start`, with an
# in-memory key store standing in for the keychain. The addresses come from the shared fixture
# tests/fixtures/addresses.json, which the unit tests in crates/meep-core/tests/address.rs read too.
Feature: Every record carries the same standard envelope

  Scenario: A saved record carries the whole envelope
    # Story 2 scenario 1, quickstart 5 (FR-006, FR-007, R9)
    Given a store Meep has made
    And a record saved with sentinel content
    Then the record has an id, the store's account ID, its address as written, the provenance "entered" and no authority claimed
    And the record was created and last changed at the time of the save

  Scenario: A record reads back exactly as it was written
    # Story 2 scenario 2 (FR-006)
    Given a store Meep has made
    And a record saved with sentinel content
    When Meep starts again with its record store
    Then reading the record gives the envelope that was saved and the sentinel content

  Scenario: The fixture's valid addresses are accepted
    # Story 2 scenario 3, quickstart 6 (FR-008, R16)
    Given the shared address fixtures
    Then the address "Alpha.Meep.Personal.Identity.Names" is accepted
    And every valid address in the fixtures is accepted

  Scenario: Each of the fixture's invalid addresses is refused with the reason
    # Story 2 scenario 4, quickstart 6 (FR-008, R16)
    Given the shared address fixtures
    And a store Meep has made
    And a record saved with sentinel content
    Then every invalid address in the fixtures is refused with its reason
    And saving a record at each invalid address is refused with its reason and writes nothing
    And the message "address-invalid-segments" reads "That address must have exactly five parts separated by dots."
    And the message "address-invalid-segment" reads "Each part of the address must start with a letter and use only letters, numbers and hyphens."

  Scenario: Addresses that differ only in case are the same address, written as given
    # Story 2 scenario 5 (FR-008, R16, D47-A, D49-A)
    Given the shared address fixtures
    And a store Meep has made
    And a record saved with sentinel content
    Then the fixture's addresses that differ only in case are the same address
    When a record is saved at "ALPHA.MEEP.PERSONAL.NOTES.SAMPLE"
    Then each record keeps its address as it was written
    And listing under "alpha.meep.personal.notes" or "ALPHA.Meep.Personal.NOTES" gives both records

  Scenario: Every record carries the same random account ID
    # Story 2 scenario 6, quickstart 5 (FR-007, R9)
    Given a store Meep has made
    And a record saved with sentinel content
    When a record is saved at "Alpha.Meep.Personal.Notes.Sample"
    And Meep starts again with its record store
    And a record is saved at "Alpha.Meep.Personal.Notes.Sample"
    Then every record carries the store's account ID
    And the account ID is a random identifier, not the label "Alpha"
    And a store made on another computer has a different account ID
