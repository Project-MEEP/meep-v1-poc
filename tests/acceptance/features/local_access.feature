# Spec 002 Story 6: Meep is reachable only from my own machine (T116; Story 6 scenarios 1 to 5;
# quickstart 25; FR-020, FR-021, FR-052, FOUND-02, FOUND-11, R5). Each scenario starts Meep's server as
# the program does: a fresh loopback address from `address::bind_fresh`, a session, a launch token
# (`Exchange::begin`), the launch file written by `write_launch_page`, and the guarded router served by
# `server::serve`. The pages behind the guard are one stand-in page (T161 builds the real ones). The
# requests are raw HTTP over a real socket, written as a browser or another program would send them.
# The owner gets in the way a browser does: the token is read from the launch file and posted to the
# launch address, and the cookie comes from the answer. The expected values (status 403, the message,
# the four headers, the cookie's attributes, the refusals of a Host or an Origin) come from
# contracts/local-access.md and contracts/owner-messages.md.
#
# What waits, and is not faked here:
# - Scenario 1, another machine: no second machine, and no connection beyond this computer, is used.
#   What is judged is that Meep listens on a 127.x.y.z address that is not 127.0.0.1 (nothing else on
#   the network can reach it) and that 127.0.0.1 and the next address do not answer as Meep on Meep's
#   port. A connection to the machine's own network address is judged today by
#   crates/meep-web/tests/binding.rs (the_machines_network_address_cannot_reach_meep); a real second
#   machine is the owner's run of quickstart 25.
# - macOS: Meep does not launch there and opens no listener (D203, Q7), so the scenarios tagged
#   @needs-a-listener are not run on a Mac. crates/meep-web/tests/binding.rs judges the unsupported
#   error there.
# - Scenarios 2 and 3, a real web page on another site: no browser is used (T139, slice 11). The
#   requests carry the headers a browser sets (Origin, Sec-Fetch-Site, the cookie or none); that a
#   browser sets them, and holds a SameSite=Strict cookie back from another site, is not judged here.
#   The script of the launch file is judged by crates/meep-web/tests/launch_page.rs and
#   launch_page.test.mjs.
# - Scenarios 2 and 4, a change that is accepted: the form token is given only inside the forms of
#   pages (FOUND-11), and no page has a form yet (T161, specs 001 and 010), so no accepted change is
#   shown here. Changes that are refused, with and without a token, are. An accepted change with the
#   form token is judged by crates/meep-web/tests/request_checks.rs and session.rs.
# - Scenario 4, "opens Meep": the real first page (T161) and the program's own start (`main` starts
#   nothing yet). What is judged is that the launch file's exchange and the page after it ask for no
#   name, password or code, and that the owner's browser gets the page and a second tab too.
# - Scenario 5, a second operating-system account: none is used. What is judged is the port's side,
#   what a program gets that has not the launch token, and the launch file's place outside the store
#   folder and, on Linux and macOS, its mode 0600 in a folder of mode 0700. The launch file's rights on
#   Windows are judged by crates/meep-web/tests/launch_file.rs; a run with a real second account is a
#   later test. The token's end after 60 seconds is judged by crates/meep-web/tests/launch_token.rs
#   (it needs a clock that the test sets, which the test-only feature gives; not switched on here).
# - Scenario 5, the documentation: docs/keeping-records-safe.md is read for each statement by its key
#   words. The page says "administrator access" and "a one-time check"; it does not use the words
#   "root" or "launch token".

Feature: Meep is reachable only from my own machine

  @needs-a-listener
  Scenario: Another machine on the network cannot connect
    # Story 6 scenario 1, quickstart 25 (R5, FR-020)
    Given Meep's server is running on its own address
    And the owner has Meep open in their browser
    Then Meep listens on an address that only this machine can use
    And Meep does not answer on the address 127.0.0.1
    And Meep does not answer on a neighbouring local address

  @needs-a-listener
  Scenario: A web page on another site cannot read or change Meep's data
    # Story 6 scenario 2, quickstart 25 (R5, FR-021)
    Given Meep's server is running on its own address
    And the owner has Meep open in their browser
    Then the cookie Meep gave is kept from other sites and from scripts
    When another web page sends Meep requests that would read data
    Then every one of these requests is refused
    And every refusal says "Meep could not accept this page's request. Close this page and open Meep again. If this keeps happening, clear your browser's cookies."
    And all these refusals are the same bytes
    When another web page sends Meep requests that would change data
    Then every one of these requests is refused
    And every refusal says "Meep could not accept this page's request. Close this page and open Meep again. If this keeps happening, clear your browser's cookies."
    And all these refusals are the same bytes
    And no page of Meep was shown and nothing was changed

  @needs-a-listener
  Scenario: A request that claims a name or an origin that is not the owner's local one is refused
    # Story 6 scenario 3, quickstart 25 (R5, FR-021)
    Given Meep's server is running on its own address
    And the owner has Meep open in their browser
    When a request claims a name for Meep that is not the owner's local one
    Then every one of these requests is refused
    And every refusal says "Meep could not accept this page's request. Close this page and open Meep again. If this keeps happening, clear your browser's cookies."
    And all these refusals are the same bytes
    And no refusal repeats a name or origin the request claimed
    When a request claims an origin that is not the owner's local one
    Then every one of these requests is refused
    And every refusal says "Meep could not accept this page's request. Close this page and open Meep again. If this keeps happening, clear your browser's cookies."
    And all these refusals are the same bytes
    And no refusal repeats a name or origin the request claimed
    And no page of Meep was shown and nothing was changed

  @needs-a-listener
  Scenario: The owner's own use on their own machine works with no sign-in
    # Story 6 scenario 4, quickstart 25 (R5, FR-020, FR-024, FR-052)
    Given Meep's server is running on its own address
    When the owner opens the launch file Meep wrote, as their browser does
    Then Meep answers with a page that moves on by itself and not with a redirect
    And the answer asks for no name, password or code
    And the answer carries Meep's four security headers
    When the owner's browser follows the link that page gave
    Then the page opens
    When the owner opens a second tab with the same cookie
    Then the page opens

  @needs-a-listener
  Scenario: Another account on the computer is blocked at the port by the launch token, and the documentation says what is out of scope
    # Story 6 scenario 5, quickstart 25 (FR-022, FR-052, FOUND-02, FOUND-11)
    Given Meep's server is running on its own address
    And the launch file is outside the store folder and readable by the owner's account only
    When a program of another account, that has not read the launch file, tries the port
    Then every one of these requests is refused
    And every refusal says "Meep could not accept this page's request. Close this page and open Meep again. If this keeps happening, clear your browser's cookies."
    And all these refusals are the same bytes
    And no page of Meep was shown and nothing was changed
    When the owner then opens the launch file
    Then the owner gets in with the launch file
    When a program replays the launch token the owner used
    Then every one of these requests is refused
    When a program that knows the session address but has not the owner's cookie asks for it
    Then every one of these requests is refused
    And the documentation says that anyone using the owner's computer account can see everything in Meep
    And the documentation says that programs running under the owner's account can reach Meep
    And the documentation says that a one-time check at the opening keeps other computer accounts from connecting
    And the documentation says that Meep cannot protect against someone with administrator access
