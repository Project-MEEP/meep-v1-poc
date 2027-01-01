# Spec 002 Story 1: the encrypted store only the owner can open (T053; Story 1 scenarios 1 to 6,
# 11 and 12; quickstart scenarios 1 to 4 and 19). Each start runs `startup::start` against a
# synthetic store in a temporary folder, with an in-memory key store standing in for the keychain.
# Scenarios tagged @needs-first-run-page need the shell's first-run page (T161) and are not run
# until it exists.
Feature: The encrypted store only the owner can open

  Scenario: The first run creates the store and gives the recovery key once
    # Story 1 scenario 1, quickstart 1 (FR-002, FR-003)
    Given a computer where Meep has never run
    When Meep starts
    Then a new store is created and its recovery key is given once
    And the start shows the message "store-created-recovery-key"
    When Meep starts again
    Then the store opens with no typing and no message

  @needs-first-run-page
  Scenario: The first-run page shows the recovery key once
    # Story 1 scenario 1 (FR-002, PLAN-29, D28-C); waits on T161
    Given a computer where Meep has never run
    When the owner opens Meep for the first time
    Then the first-run page shows the recovery key and its key ID once, with the instruction to print it or keep it offline

  Scenario: No key or a wrong key is refused and reveals nothing
    # Story 1 scenario 2, quickstart 2 (FR-003)
    Given a store Meep has made
    And the key on this computer is lost
    When Meep starts without the recovery key
    Then the start is refused with "store-needs-recovery-key" and nothing from the store
    When Meep starts with the recovery key of another store
    Then the start is refused with "store-wrong-key" and nothing from the store

  Scenario: The normal key opens the store with no typing
    # Story 1 scenario 3, quickstart 2 (FR-003)
    Given a store Meep has made
    When Meep starts
    Then the store opens with no typing and no message

  Scenario: The recovery key opens the store and a fresh normal key is stored
    # Story 1 scenario 4, quickstart 2 (FR-004, D27-A)
    Given a store Meep has made
    And the key on this computer is lost
    When Meep starts with the store's recovery key
    Then the store opens and the start shows the message "store-recovered-new-key"
    When Meep starts again
    Then the store opens with no typing and no message

  Scenario: With both keys lost the store stays closed
    # Story 1 scenario 5, quickstart 4 (FR-004)
    Given a store Meep has made
    And the key on this computer is lost
    When Meep starts and the owner says the recovery key is lost too
    Then the start is refused with "store-lost-both-keys" and nothing from the store
    And the store's files are unchanged but for one boot log line "E-STORE-LOST-BOTH-KEYS"

  Scenario: A copy of the store on another computer cannot be read
    # Story 1 scenario 6, quickstart 3 (FR-001)
    Given a store Meep has made
    When its folder is copied to another computer
    Then the copied store file does not start with the plain SQLite header
    And Meep on the other computer refuses with "store-needs-recovery-key" and nothing from the store

  Scenario: A second Meep is refused and the store is untouched
    # Story 1 scenario 11, quickstart 19 (FR-024, SC-013); the two-process proof is in
    # crates/meep-storage/tests/startup_lock.rs
    Given a store Meep has made
    And Meep is running with the store open
    When a second Meep starts
    Then the start is refused with "store-already-open" and nothing from the store
    And the store's files are unchanged

  Scenario: When Meep cannot tell whether another copy holds the store, it refuses without asking
    # Story 1 scenario 12 (FR-035)
    Given a store Meep has made
    And the lock state cannot be read
    When Meep starts
    Then the start is refused with "store-already-open" and nothing from the store
    And the refusal reads "Meep may already be open. If it isn't, restart your computer and try again."
    And the store's files are unchanged
