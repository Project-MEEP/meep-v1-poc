# Run sheet: Meep's launch in real browsers

Status: Reference. It says how the browser and proxy lines of `specs/002-foundation/contracts/local-access.md`, "Tests", are run and where each result is written (spec 002 T139, SEC-08, SHELL S2 slice 11). It decides nothing. Nothing in the program may call the launch before these lines have passed. **Runs 1 and 2 (2027-01-02) passed in Chrome and Firefox on Linux only.** Edge on Linux and every browser on Windows did not get as far as a result.

## What is run

- **The trial program** `browser_trial` (`crates/meep-web/src/bin/browser_trial.rs`) calls Meep's real `take_store_lock`, `start_holding` and `launch`, over a made-up store. It is built only with the test-only feature `browser-trial`; `.github/scripts/check-release-features.sh` shows that a release holds nothing of it.
- **The script** `scripts/browser-runs/run.py` starts the trial, a proxy on a loopback port and a browser, and reads what happened. It needs Python 3.10 or later and no package.

**What keeps the owner's own Meep and browser out of it:**

| Of the owner's | How it is kept out |
|---|---|
| Meep folders | The trial makes one new temporary folder and removes it at the end. Its second process refuses every folder that is not such a one. |
| Keychain entry | The trial gives the store a key store that keeps nothing. |
| Browser and its profile | Meep's real opener would use the default browser. In the trial the opener finds a stand-in, which only notes the file's name; without it the trial refuses to start. The script then opens the file in a browser with a new temporary profile. |
| Proxy and firewall settings | Only the new browser is given a proxy, on its command line or in its own profile. Every listener is on a 127 address. |
| Network | Every browser here has a proxy that refuses whatever is not Meep's, so nothing it asks for by itself leaves the computer. |

Ending the trial with Ctrl+C can leave its temporary folder (`meep-browser-trial-…`) behind. It holds made-up data only.

**While a browser runs under the script, every account on this computer can drive it, and read through it the files of whoever runs the script.** Its control port is on a 127 address, with a number that the system picks, and asks for no password; Firefox has none to offer ([Mozilla, "Security aspects of the Remote Agent"](https://firefox-source-docs.mozilla.org/remote/Security.html)). So:

- Run the script only on a computer where nobody else is signed in, or on a fresh virtual machine. The script says so at its start and cannot check it: a service, a planned task or a remote session of another account does not show reliably.
- Run it only as it is here: over the made-up store, in the temporary profile. Never sign in to anything in such a window.

Firefox gives its scripts the browser itself ("system access"), and not only its pages, in seven lines alone: `history`, `history-click`, `history-file-kept`, `history-copied-tabs`, `replace-declined`, `proxy-after-launch` and `old-tab`. They read a tab's history, copy a tab or change the proxy. The `look` windows of the part "By eye" have no control port; `eye-sleep` has one.

## Before the runs

1. Close what must not be disturbed. Windows open only in the part "By eye".
2. Build the trial alone, from the repository root. Built by `cargo test` or with `--all-targets`, it refuses to run. On Windows the build needs Strawberry Perl (`docs/standards/DEV-SETUP.md`).

   ```
   cargo build -p meep-web --bin browser_trial --features browser-trial
   ```

   With another target folder, give the script the program with `--program`.
3. Check the script itself, without a browser and without Meep (about 3 minutes):

   ```
   python -m unittest discover scripts/browser-runs/tests
   ```

## Automated lines

```
python scripts/browser-runs/run.py all
```

It runs every line in each of Edge, Chrome and Firefox that is installed, without a window (estimate: 5 minutes for each browser). One browser or some lines only: `--browser edge --only works history`. With windows: `--show`.

Before the lines it starts the trial program once alone, and each browser once without Meep, with a second try if the first fails. What does not start is said once, with its exit code and the last lines of its standard error, and the lines that need it are **not run**.

The log of a run on GitHub is public. So every error is printed without what follows the beginning of a path or a web address in its line, and without network addresses, long codes such as tokens, and the names of the account and the computer (`scripts/browser-runs/last_words.py`, with its tests in `tests/test_kit.py`).

It prints each result and writes the table for "Results" below to `target/browser-runs/`.

- **pass** and **FAIL** are about the rule. A FAIL names what was not so, also when the run broke off after that.
- **recorded** is for what the contract wants written down and does not judge. Read the detail. A FAIL there means that the run did not get as far as the record.
- **not run** says nothing about Meep: the browser or the trial did not start, or broke off before any rule was broken. Mend the cause that the log names, and run the line again.
- **by hand** means that no script can do it in this browser; the part "By eye" or "Open" has it.

Meep itself writes no request to a log (LOG-01), so what was sent is read from the proxy. Where a line has to count tokens or hold something up, the browser is forced through that proxy, and the proxy passes everything on to Meep.

| Line | Of the contract | What the script does | Expected |
|---|---|---|---|
| `works` | It works | Opens the launch file from disk by the browser's command line, with the browser set to prefer https | Signed in, the cookie comes back, Meep's page shows; another address is asked for by https first |
| `proxy-refuses` | No valid proof | Forces the browser through a proxy that answers 502 | The check arrives, no token; the fixed text |
| `proxy-own-page` | No valid proof; what the owner sees | The proxy answers with a page of its own | As above, and nothing of that page shows |
| `proxy-false-proof` | No valid proof | The proxy answers with 64 zeros in the form of a proof | As above |
| `proxy-redirect` | No valid proof | The proxy redirects | As above, and the redirect is not followed |
| `proxy-silent` | No valid proof | The proxy never answers | As above, and the text comes after 10 seconds (8 to 14 from the arrival of the check; the detail has the time) |
| `proxy-endless` | No valid proof | The proxy's answer never ends | As above, with the same time |
| `usual-proxy-by-hand` | Usual proxy settings | A proxy entered by hand, not forced | Signed in; the proxy sees other addresses, and nothing of the launch |
| `usual-proxy-by-script` | Usual proxy settings | The same with a set-up script that names the proxy for every address | As above, and the script was read |
| `javascript-off` | What the owner sees | JavaScript off in the profile, browser forced through the proxy | The text for that case; no request at all |
| `history` | The history | Signs in, goes to a second page, Back, Forward, then Back to the beginning | No launch file and no second page in the tab's history; the file is deleted |
| `history-click` | The history | The same with a click while the check runs | As above |
| `history-file-kept` | The history | The same while Meep cannot delete the file | As above; the file goes once Meep can delete it |
| `history-copied-tabs` | The history | Duplicates the tab; closes a tab and brings it back (Firefox only) | Meep's page, and no launch file in the copy's history |
| `replace-declined` | The history | The second page's address gets the answer 204, on which a browser stays where it is | Signed in, the token sent once; the launch file may be in the history |
| `replace-fails` | The history | The second page's address is not valid, so the replace throws | The fixed text, no token |
| `replace-slow` | The history | The second page comes after 3 seconds and would send the token too | Signed in, the token sent once |
| `replace-held-up` | The history | The timer comes after 2.5 seconds, the second page after 4 | The fixed text, and no token arrives later |
| `second-page-blocked` | The history | The second page's address is taken back before the browser goes there. This stands in for an add-on | The token sent once at most, and not by the second page: it would come within the first second; the detail says how it ended |
| `address-taken` | The history | From the proof on, another program answers in Meep's place | The token sent once at most, Meep not signed in to; the detail says what Back shows |
| `old-launch-file` | An old launch file | Opens a copy of a used-up launch file while another program holds its address | The check arrives there, no token; the fixed text |
| `relay` | Recorded, not stopped | A program passes everything on to Meep | The check arrives at that program. Recorded: how many tokens it got |
| `proxy-after-launch` | Recorded, not stopped | After the sign-in the browser gets a proxy that takes this computer's addresses too (Firefox only) | Recorded: what the proxy got |
| `old-tab` | Recorded, not stopped | Meep closes; its tab is reloaded, and in Firefox also closed and brought back, with nobody and then with another program at the address. Edge and Chrome: `eye-old-tab` has the tab brought back | Meep's page is gone. Recorded: whether the session's cookie is sent |

**How far the stand-ins go.** No browser is known that declines the replace, so the replace lines give the launch file's script another second page from outside; Meep's page is unchanged. The changed part tells the proxy when the launch file uses it, and without that word the line fails. `address-taken` uses the proxy, because between the proof and the token there is no time to take the real address.

## By eye

Each opens a window with a new profile. End it with Enter in the terminal. There `again` opens Meep a second time, `close` closes Meep, and `other` has another program take its address. Sign-in has to happen within a minute of the start, and it does by itself. Write the result into the table below under the line's name.

| Line | Of the contract | Step | Expected |
|---|---|---|---|
| `eye-nothing-asked` | It works | `run.py look --browser edge --case open`, and the same with `chrome` and `firefox` | "Made-up start page" within a few seconds, with no question, warning or permission box |
| `eye-warning` | What the owner sees | The same with `--case warning` | Only the text of `launch-check-failed`; nothing of "another program" |
| `eye-javascript-off` | What the owner sees | The same with `--case javascript-off` | Only the text of `launch-needs-javascript` |
| `eye-back-and-forward` | The history | `--case open`; follow "Second page"; press the browser's Back and Forward buttons, then hold Back to see its list | No launch file in the list. Back never shows a warning |
| `eye-copied-tabs` | The history | `--case open` in Edge and Chrome; duplicate the tab from its menu; close the copy and reopen it with Ctrl+Shift+T | Both show Meep's page, and the launch file is in neither's Back list |
| `eye-old-tab` | Recorded, not stopped | `--case open` in Edge and Chrome. Type `close`; close the tab and reopen it with Ctrl+Shift+T (keep another tab open). Type `other`; close and reopen it again. Press Enter | After `close`, no Meep page. Recorded: what the script then says the other program got, and whether the session's cookie was with it |
| `eye-sleep` | The history | `run.py sleep --browser edge`, and the same with each browser; put the computer to sleep when asked. Nothing else may be running that sleep would break | Recorded: whether the page's clock goes on in sleep. Where it stands still, the 2 seconds do not see the sleep |
| `eye-open-again` | "Opening Meep again" (not in "Tests") | `--case open`; type something into the field; type `again` in the terminal | A second tab with Meep's page, the browser comes to the front, and the typed text is still in the first tab |

## Open: not possible with this kit

| Line | Of the contract | What it needs |
|---|---|---|
| `open-second-account-port` | A second real account | A second account of the system tries to listen on Meep's address and port. Expected: refused |
| `open-second-account-file` | A second real account | The second account reads the launch file while Meep waits. Expected: refused |
| `open-second-account-old-tab` | Recorded, not stopped | `old-tab` with the other program run by a second account. An administrator has to make the account |
| `open-add-on` | The history | A real add-on that blocks the second page, installed in the trial's profile. `second-page-blocked` is its stand-in |
| `open-proxy-after-launch` | Recorded, not stopped | Edge and Chrome take a proxy while they run only from the system's settings or from an administrator's policy, and these runs change neither |
| `open-real-opener` | `opener.rs`, a comma in a Windows path | Meep's real opener and the owner's default browser with its everyday profile. The trial keeps away from both on purpose |

Elsewhere, and not run again here: the wildcard listener on Meep's port (`crates/meep-web/tests/binding.rs`, in CI on Windows and Linux), and the stop and the second start (`tests/start.rs`, `second_start.rs`, `start_failure.rs`). macOS does not launch (D203).

## Results

One row for each line and browser. Paste the rows that the script wrote, and add those by eye. A row that names a person, an account or a path does not belong here (CLAUDE.md, rule 4). The contract asks for Edge or Chrome, for Firefox, and for one browser on Linux.

**Run 1:** GitHub run 53269780719, at commit `acc8238b1035ccfd12d78759ed34b00c9493106d`. The log does not print the browsers' versions. Lines that broke off in the same way share a row.

| Line | Browser | Version | System | Date | Result | Detail |
|---|---|---|---|---|---|---|
| works | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-refuses | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-own-page | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-false-proof | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-redirect | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-silent | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | waited 10.1 seconds |
| proxy-endless | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | waited 10.0 seconds |
| usual-proxy-by-hand | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| usual-proxy-by-script | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| javascript-off | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| history | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-click | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-file-kept | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-copied-tabs | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | by hand | no script can do this here |
| replace-declined | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | launch file in the history: yes (yes is accepted) |
| replace-fails | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-slow | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-held-up | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| second-page-blocked | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | the launch file signed in itself |
| address-taken | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | the other program got the token: yes; Back leads to the warning: no (no is accepted) |
| old-launch-file | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| relay | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | tokens the relay got: 1; signed in: yes |
| proxy-after-launch | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | by hand | no script can do this here |
| old-tab | chrome | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | reloaded: 1 requests, 1 with the session's cookie |
| works | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-refuses | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-own-page | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-false-proof | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-redirect | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-silent | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | waited 10.1 seconds |
| proxy-endless | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | waited 10.1 seconds |
| usual-proxy-by-hand | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| usual-proxy-by-script | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| javascript-off | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| history | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-click | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-file-kept | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-copied-tabs | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-declined | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | launch file in the history: yes (yes is accepted) |
| replace-fails | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-slow | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-held-up | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| second-page-blocked | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | nobody was signed in |
| address-taken | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | the other program got the token: yes; Back leads to the warning: no (no is accepted) |
| old-launch-file | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| relay | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | tokens the relay got: 1; signed in: yes |
| proxy-after-launch | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | 1 requests, 1 with the session's cookie |
| old-tab | firefox | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | reloaded: 1 requests, 1 with the session's cookie; restored: 1 requests, 1 with the session's cookie |
| 22 lines | edge | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | not run | Each broke off after 30 seconds: the browser did not open its control port |
| history-copied-tabs, proxy-after-launch | edge | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | by hand | no script can do this here |
| 22 lines | edge | not in the log | Windows, image windows-2025-vs2026 20261213.340.1 | 2027-01-02 | not run | Each broke off at once: the trial program ended before it showed a launch file |
| 22 lines | chrome | not in the log | Windows, image windows-2025-vs2026 20261213.340.1 | 2027-01-02 | not run | Each broke off at once: the trial program ended before it showed a launch file |
| 24 lines | firefox | not in the log | Windows, image windows-2025-vs2026 20261213.340.1 | 2027-01-02 | not run | Each broke off at once: the trial program ended before it showed a launch file |
| history-copied-tabs, proxy-after-launch | edge, chrome | not in the log | Windows, image windows-2025-vs2026 20261213.340.1 | 2027-01-02 | by hand | no script can do this here |

**Run 2:** GitHub run 53272878321, at commit `19f94763d3aeb3fc55bfc38706ce195f2d3e9046`. Lines that were not run for the same reason share a row.

- **Windows:** the trial gives its Meep a Windows folder of its own, and OpenSSL's random numbers come from a library that Windows looks for there. The trial now copies that library too; no run has shown yet that this is enough.
- **Edge on Linux:** a fault of that machine, not of Meep. Edge says that its helper `msedge-sandbox` has to belong to root with mode 4755, and ends itself. The kit never turns a browser's sandbox off, so these lines stay not run until the machine is right.

| Line | Browser | Version | System | Date | Result | Detail |
|---|---|---|---|---|---|---|
| works | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-refuses | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-own-page | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-false-proof | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-redirect | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-silent | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | waited 10.0 seconds |
| proxy-endless | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | waited 10.1 seconds |
| usual-proxy-by-hand | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| usual-proxy-by-script | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| javascript-off | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| history | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-click | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-file-kept | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-copied-tabs | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | by hand | no script can do this here |
| replace-declined | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | launch file in the history: yes (yes is accepted) |
| replace-fails | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-slow | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-held-up | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| second-page-blocked | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | the launch file signed in itself |
| address-taken | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | the other program got the token: yes; Back leads to the warning: no (no is accepted) |
| old-launch-file | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| relay | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | tokens the relay got: 1; signed in: yes |
| proxy-after-launch | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | by hand | no script can do this here |
| old-tab | chrome | Chrome/159.0.8154.112 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | reloaded: 1 requests, 1 with the session's cookie |
| works | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-refuses | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-own-page | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-false-proof | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-redirect | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| proxy-silent | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | waited 10.0 seconds |
| proxy-endless | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | waited 10.0 seconds |
| usual-proxy-by-hand | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| usual-proxy-by-script | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| javascript-off | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| history | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-click | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-file-kept | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | 2 entries in the history |
| history-copied-tabs | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-declined | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | launch file in the history: yes (yes is accepted) |
| replace-fails | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-slow | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| replace-held-up | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| second-page-blocked | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | nobody was signed in |
| address-taken | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass | the other program got the token: yes; Back leads to the warning: no (no is accepted) |
| old-launch-file | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | pass |  |
| relay | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | tokens the relay got: 1; signed in: yes |
| proxy-after-launch | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | 1 requests, 1 with the session's cookie |
| old-tab | firefox | Firefox/162.0.1 | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | recorded | reloaded: 1 requests, 1 with the session's cookie; restored: 1 requests, 1 with the session's cookie |
| 22 lines | edge | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | not run | Edge did not start: its sandbox helper is not set up on that image |
| history-copied-tabs, proxy-after-launch | edge | not in the log | Linux, image ubuntu-26.04 20261220.41.1 | 2027-01-02 | by hand | no script can do this here |
| 22 lines | edge | Edg/159.0.4402.55 | Windows, image windows-2025-vs2026 20261213.340.1 | 2027-01-02 | not run | The trial program did not start: OpenSSL got no random numbers, so the store did not open |
| history-copied-tabs, proxy-after-launch | edge | Edg/159.0.4402.55 | Windows, image windows-2025-vs2026 20261213.340.1 | 2027-01-02 | by hand | no script can do this here |
| 22 lines | chrome | Chrome/159.0.8154.59 | Windows, image windows-2025-vs2026 20261213.340.1 | 2027-01-02 | not run | The trial program did not start: OpenSSL got no random numbers, so the store did not open |
| history-copied-tabs, proxy-after-launch | chrome | Chrome/159.0.8154.59 | Windows, image windows-2025-vs2026 20261213.340.1 | 2027-01-02 | by hand | no script can do this here |
| 24 lines | firefox | Firefox/162.0 | Windows, image windows-2025-vs2026 20261213.340.1 | 2027-01-02 | not run | The trial program did not start: OpenSSL got no random numbers, so the store did not open |
