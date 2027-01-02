"""The runs of Meep's launch in real browsers (spec 002 T139). docs/testing/browser-launch-runs.md is the
run sheet: what to build first, what each name means, and the lines that need eyes.

    python scripts/browser-runs/run.py all                       every automated line, every installed browser
    python scripts/browser-runs/run.py all --browser edge --only works history
    python scripts/browser-runs/run.py look --browser edge --case open        by eye, in a window
    python scripts/browser-runs/run.py sleep --browser edge      the computer sleeps in between, by hand

Needs Python 3.10 or later and no package.
"""
import argparse
import datetime
import os
import platform
import sys
import time
from contextlib import ExitStack
from dataclasses import dataclass
from pathlib import Path

import loopback
from browser import Setup, first_installed
from chromium import Chromium
from firefox import Firefox
from last_words import public
from loopback import LoopbackServer
from scenarios import SCENARIOS, Findings, Kit, what_came
from trial import Trial

ROOT = Path(__file__).resolve().parents[2]
PROGRAM = ROOT / "target/debug" / ("browser_trial.exe" if os.name == "nt" else "browser_trial")

# A browser's control port has no password. No flag of Firefox gives it one.
CONTROL_PORT_WARNING = ("Run this only where nobody else is signed in, or on a fresh virtual machine: until it "
                        "ends, every account on this computer can drive the browser and read your files "
                        "through it.")

PASSED, FAILED, RECORDED = "pass", "FAIL", "recorded"
# The line was to run and did not, or no script can run it in this browser.
NOT_RUN, BY_HAND = "not run", "by hand"


@dataclass(frozen=True)
class KnownBrowser:
    browser_class: type
    windows_places: tuple
    linux_names: tuple

    def program(self):
        return first_installed(self.windows_places, self.linux_names)


BROWSERS = {
    "edge": KnownBrowser(Chromium, ("Microsoft/Edge/Application/msedge.exe",),
                         ("microsoft-edge", "microsoft-edge-stable")),
    "chrome": KnownBrowser(Chromium, ("Google/Chrome/Application/chrome.exe",),
                           ("google-chrome", "google-chrome-stable")),
    "firefox": KnownBrowser(Firefox, ("Mozilla Firefox/firefox.exe",), ("firefox",)),
}


@dataclass(frozen=True)
class Result:
    line: str
    browser: str
    version: str
    outcome: str
    detail: str

    def row(self, system, day):
        cells = (self.line, self.browser, self.version, system, day, self.outcome, self.detail)
        return "| " + " | ".join(cells) + " |"


def is_by_hand(scenario, browser_class):
    return bool(scenario.needs) and not getattr(browser_class, scenario.needs)


def outcome_of(scenario, findings):
    if findings.failures:
        return FAILED
    return RECORDED if scenario.is_record else PASSED


def print_error(error):
    """The log of a run on GitHub is public, and the text of any error can hold a path or an address."""
    for line in str(error).splitlines():
        print(f"  {public(line)}", file=sys.stderr, flush=True)


# Meep has to start the first time. A browser's very first start on a computer can take longer than any other.
TRIES_OF_MEEP = 1
TRIES_OF_A_BROWSER = 2


def why_not(start):
    """What kept `start` from working. None when it works."""
    try:
        start()
        return None
    except Exception as error:  # Whatever it is, it would end every line in the same way.
        return error


def start_trial(program):
    with Trial([str(program)]) as trial:
        trial.launch_file()


def start_browser(browser_class, program, is_shown):
    """Without Meep, so that what goes wrong here is the browser's own matter."""
    with LoopbackServer(loopback.refuse) as proxy:
        with browser_class(program, Setup(proxy_port=proxy.port, is_shown=is_shown)) as browser:
            browser.start()
            print(f"{browser.version} starts", flush=True)


def is_ready(what, start, tries):
    """Whether it starts at all. Each try that failed is said here, once for all the lines."""
    for number in range(1, tries + 1):
        reason = why_not(start)
        if reason is None:
            return True
        print(f"{what} did not start, try {number} of {tries} ({type(reason).__name__}):", flush=True)
        print_error(reason)
    print(f"The lines of {what} are not run.", flush=True)
    return False


def run_one(scenario, name, kit):
    """One line in one browser. A run that breaks off with no rule broken is no result about Meep."""
    if is_by_hand(scenario, kit.browser_class):
        return Result(scenario.name, name, "", BY_HAND, "no script can do this here")
    findings = Findings()
    try:
        scenario.run(kit, findings)
    except Exception as error:  # Whatever it is, the other lines still run and the table is written.
        # The results get only its kind: its text can be long.
        print_error(error)
        detail = "; ".join([*findings.failures, f"broke off ({type(error).__name__})"])
        # What was not so before the end stays a result about Meep.
        outcome = FAILED if findings.failures else NOT_RUN
        return Result(scenario.name, name, findings.version, outcome, detail)
    detail = "; ".join(findings.failures + findings.notes)
    return Result(scenario.name, name, findings.version, outcome_of(scenario, findings), detail)


def run_all(options):
    results = []
    trial_is_ready = is_ready("the trial program", lambda: start_trial(options.program), TRIES_OF_MEEP)
    for name in options.browser or BROWSERS:
        program = BROWSERS[name].program()
        if program is None:
            print(f"{name}: not installed")
            results.append(Result("all", name, "", NOT_RUN, "not installed"))
            continue
        kit = Kit(BROWSERS[name].browser_class, program, [str(options.program)], options.show)
        missing = what_is_missing(name, kit, trial_is_ready)
        for scenario in SCENARIOS:
            if options.only and scenario.name not in options.only:
                continue
            if missing and not is_by_hand(scenario, kit.browser_class):
                results.append(Result(scenario.name, name, "", NOT_RUN, missing))
                continue
            result = run_one(scenario, name, kit)
            results.append(result)
            print(f"{name:8} {result.line:22} {result.outcome:9} {result.detail}", flush=True)
    write_results(results, options.results)
    return any(result.outcome in (FAILED, NOT_RUN) for result in results)


def what_is_missing(name, kit, trial_is_ready):
    """Why no line can run in this browser, or nothing. A browser is tried also without a trial program, so
    that one run tells about both."""
    browser_is_ready = is_ready(name, lambda: start_browser(
        kit.browser_class, kit.browser_program, kit.is_shown), TRIES_OF_A_BROWSER)
    both = (("the trial program", trial_is_ready), ("the browser", browser_is_ready))
    missing = [what for what, ready in both if not ready]
    return f"{' and '.join(missing)} did not start" if missing else ""


def write_results(results, folder):
    now = datetime.datetime.now()
    system = f"{platform.system()} {platform.version() if os.name == 'nt' else platform.release()}"
    rows = [result.row(system, f"{now:%Y-%m-%d}") for result in results]
    folder.mkdir(parents=True, exist_ok=True)
    file = folder / f"results-{now:%Y-%m-%d-%H%M%S}.md"
    head = ["| Line | Browser | Version | System | Date | Result | Detail |", "|---|---|---|---|---|---|---|"]
    file.write_text("\n".join([*head, *rows, ""]), encoding="utf-8")
    counts = ", ".join(f"{outcome}: {sum(result.outcome == outcome for result in results)}"
                       for outcome in (PASSED, FAILED, RECORDED, NOT_RUN, BY_HAND))
    print(f"{counts}. Table for the run sheet: {shown_place(file)}")


def shown_place(file):
    """A file's place in the repository, or only its name: the folders above can name a person."""
    return file.relative_to(ROOT).as_posix() if file.is_relative_to(ROOT) else file.name


# By eye

# How the browser is set for each thing to look at, and what its proxy answers.
CASES = {
    "open": ({}, loopback.refuse),
    "warning": ({"is_forced": True}, loopback.own_page),
    "javascript-off": ({"has_javascript": False}, loopback.refuse),
}


def look(options):
    """Meep and one browser in a window, with a profile of its own, until Enter."""
    name = only_browser(options)
    setting, answer = CASES[options.case]
    with Trial([str(options.program)]) as trial, LoopbackServer(answer) as proxy:
        setup = Setup(proxy_port=proxy.port, is_shown=True, **setting)
        launch = trial.launch_file()
        with BROWSERS[name].browser_class(BROWSERS[name].program(), setup) as browser:
            browser.show(launch.path)
            take_orders(trial, launch, browser)
    return False


def take_orders(trial, launch, browser):
    """What the person who looks asks for, until Enter."""
    starts, other = 1, None
    with ExitStack() as at_the_end:
        while order := input("Enter ends it; `again` opens Meep a second time; `close` closes Meep; "
                             "`other` has another program take its address: ").strip():
            if order == "again":
                trial.open_again()
                starts += 1
                browser.show(trial.launch_file(starts).path)
            elif order == "close":
                trial.stop()
            elif order == "other" and other is None:
                trial.stop()
                host, port = launch.host.split(":")
                other = at_the_end.enter_context(LoopbackServer(loopback.own_page, host, int(port)))
        if other:
            print(f"The other program got {what_came(other, launch)}.")


def sleep(options):
    """Whether the clock that the launch file reads goes on while the computer sleeps."""
    name = only_browser(options)
    with LoopbackServer(loopback.refuse) as proxy:
        setup = Setup(proxy_port=proxy.port, is_shown=options.show)
        with BROWSERS[name].browser_class(BROWSERS[name].program(), setup) as browser:
            browser.start()
            page_before, day_before = browser.clocks()
            input("Put the computer to sleep for about a minute, wake it, then press Enter: ")
            page_after, day_after = browser.clocks()
            passed, counted = (day_after - day_before) / 1000, (page_after - page_before) / 1000
            print(f"{browser.version}: {passed:.0f} seconds have passed, the page's clock counted "
                  f"{counted:.0f}. It {'goes on' if passed - counted < 5 else 'stands still'} in sleep.")
    return False


def only_browser(options):
    if not options.browser or len(options.browser) != 1:
        sys.exit("name one browser with --browser")
    if BROWSERS[options.browser[0]].program() is None:
        sys.exit(f"{options.browser[0]} is not installed")
    return options.browser[0]


def read_options(arguments):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("what", choices=("all", "look", "sleep"))
    parser.add_argument("--browser", nargs="+", choices=BROWSERS)
    parser.add_argument("--only", nargs="+", choices=[scenario.name for scenario in SCENARIOS],
                        metavar="LINE", help="only these lines of the run sheet")
    parser.add_argument("--case", choices=CASES, default="open", help="what to look at")
    parser.add_argument("--show", action="store_true", help="show the browsers that a script drives")
    parser.add_argument("--program", type=Path, default=PROGRAM, help="the built browser_trial")
    parser.add_argument("--results", type=Path, default=ROOT / "target/browser-runs",
                        help="the folder for the results table")
    options = parser.parse_args(arguments)
    if options.what != "sleep" and not options.program.is_file():
        parser.error("browser_trial is not built; the run sheet says how")
    return options


def main(arguments):
    options = read_options(arguments)
    if options.what != "look":  # There no browser has a control port.
        print(CONTROL_PORT_WARNING, flush=True)
    began = time.monotonic()
    has_failed = {"all": run_all, "look": look, "sleep": sleep}[options.what](options)
    print(f"{time.monotonic() - began:.0f} seconds")
    return 1 if has_failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
