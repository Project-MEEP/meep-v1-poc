"""The lines of contracts/local-access.md, "Tests", that a script can drive in a real browser.

Each function is one row of docs/testing/browser-launch-runs.md, under the same name. It gets a `Kit`, says
what it expects through a `Findings`, and changes nothing outside the temporary folders of the run.
"""
import os
import re
import time
from contextlib import contextmanager
from dataclasses import dataclass, field
from pathlib import Path
from types import SimpleNamespace

import loopback
from browser import Setup
from loopback import FOREIGN_TEXT, LoopbackServer
from trial import Trial
from websocket import ControlError

START_TEXT = "Made-up start page"
SECOND_TEXT = "Made-up second page"

# A name that cannot exist (RFC 2606). The proxy of the run must see it, or its silence says nothing.
CONTROL_HOST = "control.meep-trial.invalid"

SIGN_IN_SECONDS = 20
TEXT_SECONDS = 15
# How long the launch file's ten seconds may seem from outside: counted from the arrival of the check, and
# with time for a slow computer to show the text.
TEN_SECONDS = (8, 14)
# The launch file sends the token itself one second after it has gone to the second page. Anything sooner
# came from the second page.
SOONEST_DIRECT_SEND = 0.9
# The path at the proxy that says that the launch file has asked for its second page.
SECOND_PAGE_MADE = "/second-page-made"
# Longer than the two seconds after which the launch file no longer sends, and its timer.
LATE_ARRIVAL_SECONDS = 4

LOCALES = Path(__file__).resolve().parents[2] / "crates/meep-web/locales/en"


def owner_text(message):
    """The text of a message in the English catalog."""
    for file in sorted(LOCALES.glob("*.ftl")):
        found = re.search(rf"^{re.escape(message)} = (.+)$", file.read_text(encoding="utf-8"), re.M)
        if found:
            return found.group(1).strip()
    raise LookupError(f"no message {message} in the catalog")


CHECK_FAILED = owner_text("launch-check-failed")
NEEDS_JAVASCRIPT = owner_text("launch-needs-javascript")


@dataclass
class Kit:
    """What every run is made of."""

    browser_class: type
    browser_program: str
    trial_command: list
    is_shown: bool = False


@dataclass
class Findings:
    """What a run has shown. The version is the browser's own word."""

    version: str = ""
    failures: list = field(default_factory=list)
    notes: list = field(default_factory=list)

    def expect(self, holds, rule):
        if not holds:
            self.failures.append(f"not so: {rule}")

    def note(self, seen):
        self.notes.append(seen)


def wait_until(holds, seconds):
    """Whether `holds()` becomes true in time. A page that is just changing cannot be asked; that is no end."""
    give_up = time.monotonic() + seconds
    while True:
        try:
            if holds():
                return True
        except ControlError:
            pass
        if time.monotonic() > give_up:
            return False
        time.sleep(0.1)


@contextmanager
def started(kit, findings, **setup):
    """A Meep that waits for its sign-in, a proxy that refuses everything, and a browser set to use it.
    The launch file is not open yet."""
    first_file = setup.pop("opens_by_command_line", False)
    with Trial(kit.trial_command) as trial, LoopbackServer(loopback.refuse) as proxy:
        launch = trial.launch_file()
        # Before the browser starts, because it reads the set-up script then.
        proxy.answer = with_own_pages({"/proxy.pac": set_up_script(proxy)}, loopback.refuse)
        setup = Setup(proxy_port=proxy.port, is_shown=kit.is_shown, **setup)
        with kit.browser_class(kit.browser_program, setup) as browser:
            browser.start(launch.path if first_file else None)
            findings.version = browser.version
            yield SimpleNamespace(trial=trial, proxy=proxy, launch=launch, browser=browser)


def shows(browser, text):
    return lambda: text in browser.text()


def is_signed_in(run):
    return run.trial.wait_for("signed-in", SIGN_IN_SECONDS)


def tokens_sent(run, server=None):
    return len((server or run.proxy).seen(lambda request: request.carries(run.launch.token)))


def expect_sign_in(run, findings):
    findings.expect(is_signed_in(run), "Meep was signed in to")
    findings.expect(run.trial.wait_for("page", SIGN_IN_SECONDS, name="start"),
                    "the cookie came back with the next request")
    findings.expect(wait_until(shows(run.browser, START_TEXT), TEXT_SECONDS), "Meep's page shows")


def expect_warning(run, findings):
    """The fixed text, nothing received, and no sign-in, now and a while later."""
    findings.expect(wait_until(shows(run.browser, CHECK_FAILED), TEXT_SECONDS),
                    "the text for a failed check shows")
    time.sleep(LATE_ARRIVAL_SECONDS)
    findings.expect(wait_until(shows(run.browser, CHECK_FAILED), 1), "the text stays")
    findings.expect(wait_until(lambda: FOREIGN_TEXT not in run.browser.text(), 1),
                    "nothing received shows")
    findings.expect(not run.trial.events("signed-in"), "nobody was signed in")


def expect_proxy_in_use(run, findings):
    """A made-up name has to reach the proxy. This opens it in a tab of its own."""
    run.browser.open(f"http://{CONTROL_HOST}/")
    asked = run.proxy.wait_for(lambda request: CONTROL_HOST in request.host, TEXT_SECONDS)
    findings.expect(asked, "the browser uses the proxy for other addresses")


def expect_nothing_of_the_launch(run, findings):
    findings.expect(not run.proxy.seen(run.launch.is_for_meep), "the proxy saw nothing of the launch")
    findings.expect(tokens_sent(run) == 0, "the proxy saw no token")


# "It works", and "Usual proxy settings"

def works(kit, findings):
    """Opened by the command line, as the system opens it, with the browser set to prefer https."""
    with started(kit, findings, prefers_https=True, opens_by_command_line=True) as run:
        expect_sign_in(run, findings)
        expect_proxy_in_use(run, findings)
        findings.expect(run.proxy.wait_for(
            lambda request: request.is_tunnel and CONTROL_HOST in request.host, TEXT_SECONDS),
            "the browser prefers https for another address")


def usual_proxy_by_hand(kit, findings):
    with started(kit, findings) as run:
        run.browser.open_file(run.launch.path)
        expect_sign_in(run, findings)
        expect_proxy_in_use(run, findings)
        expect_nothing_of_the_launch(run, findings)


def usual_proxy_by_script(kit, findings):
    with started(kit, findings, is_by_script=True) as run:
        expect_proxy_in_use(run, findings)
        run.browser.open_file(run.launch.path)
        expect_sign_in(run, findings)
        findings.expect(run.proxy.seen(lambda request: request.path == "/proxy.pac"),
                        "the browser read the set-up script")
        expect_nothing_of_the_launch(run, findings)


def set_up_script(proxy):
    """Sends every address to the proxy, this computer's own too. The browser leaves those out itself."""
    script = f'function FindProxyForURL(url, host) {{ return "PROXY {proxy.address}"; }}'

    def answer(_request):
        yield loopback.reply("200 OK", script, "Content-Type: application/x-ns-proxy-autoconfig")
    return answer


def with_own_pages(pages, otherwise):
    """Answers the given paths of the proxy's own address, and everything else by `otherwise`."""
    def answer(request):
        return pages.get(request.path, otherwise)(request)
    return answer


# "No valid proof, no token", and "What the owner sees"

def no_proof(answer, takes_ten_seconds=False):
    def run_it(kit, findings):
        with started(kit, findings, is_forced=True) as run:
            run.proxy.answer = answer
            run.browser.open_file(run.launch.path)
            findings.expect(run.proxy.wait_for(is_check_of(run), TEXT_SECONDS),
                            "the check arrives at the proxy")
            if takes_ten_seconds:
                expect_ten_seconds(run, findings)
            expect_warning(run, findings)
            findings.expect(tokens_sent(run) == 0, "no token arrives at the proxy")
            findings.expect(not run.proxy.seen(lambda request: request.path == "/elsewhere"),
                            "no redirect is followed")
    return run_it


def expect_ten_seconds(run, findings):
    """The text comes when the launch file's time is over, and not for another reason before or after."""
    wait_until(shows(run.browser, CHECK_FAILED), TEXT_SECONDS)
    checks = run.proxy.seen(is_check_of(run))
    waited = time.monotonic() - checks[0].at if checks else 0
    shortest, longest = TEN_SECONDS
    findings.expect(shortest <= waited <= longest, "the text comes after about 10 seconds")
    findings.note(f"waited {waited:.1f} seconds")


def is_check_of(run):
    return lambda request: request.is_check and run.launch.is_for_meep(request)


def javascript_off(kit, findings):
    with started(kit, findings, is_forced=True, has_javascript=False) as run:
        run.browser.open_file(run.launch.path)
        findings.expect(wait_until(shows(run.browser, NEEDS_JAVASCRIPT), TEXT_SECONDS),
                        "the text for JavaScript that is off shows")
        time.sleep(LATE_ARRIVAL_SECONDS)
        expect_nothing_of_the_launch(run, findings)
        findings.expect(not run.trial.events("signed-in"), "nobody was signed in")
        expect_proxy_in_use(run, findings)


# "The history"

def history_after_sign_in(kit, findings):
    with started(kit, findings, needs_system_access=True) as run:
        run.browser.open_file(run.launch.path)
        expect_sign_in(run, findings)
        findings.expect(wait_until(lambda: not run.launch.path.exists(), 5), "the launch file is gone")
        expect_clean_history(run, findings)


def history_with_a_click(kit, findings):
    """The click comes while the check waits: the proxy holds it for a while and then passes it on."""
    with started(kit, findings, is_forced=True, needs_system_access=True) as run:
        def hold_the_check(request):
            if request.is_check:
                time.sleep(2)
            return loopback.pass_on(request)
        run.proxy.answer = hold_the_check
        run.browser.open_file(run.launch.path)
        findings.expect(run.proxy.wait_for(is_check_of(run), TEXT_SECONDS), "the check is on its way")
        run.browser.click()
        expect_sign_in(run, findings)
        expect_clean_history(run, findings)


def history_with_the_file_kept(kit, findings):
    with started(kit, findings, needs_system_access=True) as run:
        with kept(run.launch.path):
            run.browser.open_file(run.launch.path)
            expect_sign_in(run, findings)
            findings.expect(run.launch.path.exists(), "the launch file is still there")
            expect_clean_history(run, findings)
        findings.expect(wait_until(lambda: not run.launch.path.exists(), 5),
                        "Meep removes the file once it can")


@contextmanager
def kept(file):
    """Keeps Meep from removing the file, and the browser can still read it."""
    if os.name == "nt":
        # Python opens without the right for others to delete.
        with open(file, "rb"):
            yield
        return
    folder = file.parent
    folder.chmod(0o500)
    try:
        yield
    finally:
        folder.chmod(0o700)


def expect_clean_history(run, findings):
    """No launch file in the tab's history, and none on the way back to its beginning and forward again."""
    browser = run.browser
    expect_no_launch_file(run, findings, browser.history(), "after the sign-in")
    browser.go_to(browser.address().rstrip("/") + "/second")
    findings.expect(wait_until(shows(browser, SECOND_TEXT), TEXT_SECONDS), "the second page shows")
    browser.back()
    findings.expect(wait_until(shows(browser, START_TEXT), TEXT_SECONDS), "Back shows the start page")
    browser.forward()
    findings.expect(wait_until(shows(browser, SECOND_TEXT), TEXT_SECONDS),
                    "Forward shows the second page")
    passed = []
    for _ in browser.history():
        browser.back()
        time.sleep(0.5)
        passed.append(browser.address())
    expect_no_launch_file(run, findings, passed, "on the way back")
    findings.note(f"{len(browser.history())} entries in the history")


def is_of_a_launch(run, address):
    return run.launch.path.name in address or address.startswith("blob:")


def expect_no_launch_file(run, findings, addresses, when):
    findings.expect(not any(is_of_a_launch(run, address) for address in addresses),
                    f"no launch file in the history {when}")


def copied_tabs(kit, findings):
    """A duplicated tab, and a tab that was closed and brought back."""
    with started(kit, findings, needs_system_access=True) as run:
        run.browser.open_file(run.launch.path)
        expect_sign_in(run, findings)
        for make, name in ((run.browser.duplicate_tab, "duplicated"),
                           (run.browser.restore_closed_tab, "restored")):
            make()
            findings.expect(wait_until(shows(run.browser, START_TEXT), TEXT_SECONDS),
                            f"the {name} tab shows Meep's page")
            expect_no_launch_file(run, findings, run.browser.history(), f"of the {name} tab")


# "A replace that is declined, fails at once or is slow"

def replaced_second_page(proxy, body):
    """A script that puts `body` in the place of what makes the second page's address. It tells the proxy
    first, and waits until that is sent, because the launch file may stop everything right after."""
    return ("const make = URL.createObjectURL;"
            "URL.createObjectURL = (page) => {"
            "  const word = new XMLHttpRequest();"
            f"  word.open('GET', 'http://{proxy.address}{SECOND_PAGE_MADE}', false);"
            "  try { word.send(); } catch { }"
            f"  {body} }};")


def page_that_sends_the_token(launch, after_seconds):
    """A second page that comes late. It sends the token as the launch file's own would."""
    page = ("<!doctype html><title>Meep</title>"
            f'<form method="post" action="http://{launch.host}{launch.address_path}">'
            f'<input type="hidden" name="token" value="{launch.token}"></form>'
            "<script>document.forms[0].submit();</script>")

    def answer(_request):
        time.sleep(after_seconds)
        yield loopback.reply("200 OK", page, "Content-Type: text/html")
    return answer


def decline(_request):
    """A browser stays where it is on this answer and says nothing."""
    yield loopback.reply("204 No Content", "")


@contextmanager
def with_second_page(kit, findings, answer=None, body="", before="", **setup):
    """The launch goes through a proxy that passes everything on to Meep and so counts the tokens. The
    launch file's way to its second page is changed: with `answer`, the page comes from the proxy; `body`
    is the script's own way. Without a word that the change was used, the line shows nothing."""
    with started(kit, findings, is_forced=True, **setup) as run:
        pages = {SECOND_PAGE_MADE: loopback.nothing}
        if answer is not None:
            pages["/second-page"] = answer(run.launch)
            body = f"return 'http://{run.proxy.address}/second-page';"
        run.proxy.answer = with_own_pages(pages, loopback.pass_on)
        run.browser.open_file(run.launch.path, before + replaced_second_page(run.proxy, body))
        findings.expect(run.proxy.wait_for(asks_for_second_page, TEXT_SECONDS),
                        "the launch file asks for the changed second page")
        if answer is not None:
            findings.expect(
                run.proxy.wait_for(lambda request: request.path == "/second-page", TEXT_SECONDS),
                "the launch file goes to the second page")
        yield run


def asks_for_second_page(request):
    return request.path == SECOND_PAGE_MADE


def replace_declined(kit, findings):
    with with_second_page(kit, findings, lambda _launch: decline, needs_system_access=True) as run:
        expect_sign_in(run, findings)
        findings.expect(tokens_sent(run) == 1, "the token is sent once")
        in_history = any(is_of_a_launch(run, address) for address in run.browser.history())
        findings.note(f"launch file in the history: {'yes' if in_history else 'no'} (yes is accepted)")


def replace_fails_at_once(kit, findings):
    with with_second_page(kit, findings, body="return 'http://[';") as run:
        expect_warning(run, findings)
        findings.expect(tokens_sent(run) == 0, "no token is sent")


def replace_slow(kit, findings):
    """The second page comes after the launch file has stopped it and sent the form itself."""
    def late_page(launch):
        return page_that_sends_the_token(launch, after_seconds=3)
    with with_second_page(kit, findings, late_page) as run:
        expect_sign_in(run, findings)
        time.sleep(LATE_ARRIVAL_SECONDS)
        findings.expect(tokens_sent(run) == 1, "the token is sent once")


def replace_held_up(kit, findings):
    """The launch file's timer comes after its two seconds, and the second page later still."""
    late_timer = ("const later = window.setTimeout;"
                  "window.setTimeout = (work, wait) => later(work, wait === 1000 ? 2500 : wait);")

    def later_page(launch):
        return page_that_sends_the_token(launch, after_seconds=4)
    with with_second_page(kit, findings, later_page, before=late_timer) as run:
        expect_warning(run, findings)
        findings.expect(tokens_sent(run) == 0, "the stop ends the page change on its way")


def second_page_blocked(kit, findings):
    """Stands in for an add-on that blocks the second page: its address is taken back at once."""
    take_back = "const address = make.call(URL, page); URL.revokeObjectURL(address); return address;"
    with with_second_page(kit, findings, body=take_back) as run:
        signed_in = run.trial.wait_for("signed-in", LATE_ARRIVAL_SECONDS)
        findings.expect(tokens_sent(run) <= 1, "the token is sent once at most")
        findings.expect(not second_page_sent_the_token(run), "the blocked second page sends nothing")
        findings.note("the launch file signed in itself" if signed_in else "nobody was signed in")


def second_page_sent_the_token(run):
    made = run.proxy.seen(asks_for_second_page)
    tokens = run.proxy.seen(lambda request: request.carries(run.launch.token))
    return bool(made and tokens) and tokens[0].at - made[0].at < SOONEST_DIRECT_SEND


# "The address taken by another program", "An old launch file", and what is only recorded

def address_taken_after_the_proof(kit, findings):
    """From the proof on, another program answers in Meep's place."""
    with started(kit, findings, is_forced=True) as run:
        def answer(request):
            return (loopback.pass_on if request.is_check else loopback.own_page)(request)
        run.proxy.answer = answer
        run.browser.open_file(run.launch.path)
        findings.expect(run.proxy.wait_for(is_check_of(run), TEXT_SECONDS), "the check arrives")
        arrived = run.proxy.wait_for(
            lambda request: request.carries(run.launch.token), TEXT_SECONDS)
        findings.expect(wait_until(shows(run.browser, FOREIGN_TEXT), TEXT_SECONDS),
                        "the other program's page shows")
        findings.expect(tokens_sent(run) <= 1, "the token is sent once at most")
        findings.expect(not run.trial.events("signed-in"), "Meep was not signed in to")
        run.browser.back()
        time.sleep(1)
        warned = wait_until(shows(run.browser, CHECK_FAILED), 1)
        findings.note(f"the other program got the token: {'yes' if arrived else 'no'}; "
                      f"Back leads to the warning: {'yes' if warned else 'no'} (no is accepted)")


def old_launch_file(kit, findings):
    with started(kit, findings) as run:
        old = run.browser.profile / run.launch.path.name
        old.write_text(run.launch.page, encoding="utf-8")
        run.trial.stop()
        host, port = run.launch.host.split(":")
        with LoopbackServer(loopback.false_proof, host, int(port)) as other:
            run.browser.open_file(old)
            findings.expect(other.wait_for(lambda request: request.is_check, TEXT_SECONDS),
                            "the check arrives at the other program")
            expect_warning(run, findings)
            findings.expect(tokens_sent(run, other) == 0, "no token is sent")


def relay(kit, findings):
    """Recorded, not stopped: a program that passes everything on gets a valid proof and then the token."""
    with started(kit, findings, is_forced=True) as run:
        run.proxy.answer = loopback.pass_on
        run.browser.open_file(run.launch.path)
        findings.expect(run.proxy.wait_for(is_check_of(run), TEXT_SECONDS),
                        "the check arrives at the relay")
        signed_in = is_signed_in(run)
        findings.note(f"tokens the relay got: {tokens_sent(run)}; "
                      f"signed in: {'yes' if signed_in else 'no'}")


def proxy_set_after_the_launch(kit, findings):
    """Recorded: what a proxy gets that takes this computer's addresses too and was set after the sign-in."""
    with started(kit, findings, needs_system_access=True) as run:
        run.browser.open_file(run.launch.path)
        expect_sign_in(run, findings)
        run.browser.change_proxy(Setup(proxy_port=run.proxy.port, is_forced=True))
        run.browser.reload()
        run.proxy.wait_for(run.launch.is_for_meep, TEXT_SECONDS)
        findings.note(what_came(run.proxy, run.launch))


def old_tab(kit, findings):
    """Recorded: a tab of a closed Meep, reloaded, and where a script can do it closed and brought back,
    with nobody and then with another program at its address."""
    with started(kit, findings, needs_system_access=True) as run:
        run.browser.open_file(run.launch.path)
        expect_sign_in(run, findings)
        run.trial.stop()
        run.browser.reload()
        time.sleep(2)
        findings.expect(wait_until(lambda: START_TEXT not in run.browser.text(), TEXT_SECONDS),
                        "Meep's page is gone after a reload")
        if run.browser.can_copy_tabs:
            run.browser.restore_closed_tab()
            time.sleep(2)
            findings.expect(wait_until(lambda: START_TEXT not in run.browser.text(), TEXT_SECONDS),
                            "Meep's page is gone from the restored tab")
        host, port = run.launch.host.split(":")
        with LoopbackServer(loopback.own_page, host, int(port)) as other:
            run.browser.reload()
            other.wait_for(run.launch.is_for_meep, TEXT_SECONDS)
            findings.note(f"reloaded: {what_came(other, run.launch)}")
            findings.expect(tokens_sent(run, other) == 0, "no launch token is sent")
            if run.browser.can_copy_tabs:
                other.requests.clear()
                run.browser.restore_closed_tab()
                other.wait_for(run.launch.is_for_meep, TEXT_SECONDS)
                findings.note(f"restored: {what_came(other, run.launch)}")


def what_came(server, launch):
    came = server.seen(launch.is_for_meep)
    cookies = [request for request in came if "meep_session=" in request.header("cookie")]
    return f"{len(came)} requests, {len(cookies)} with the session's cookie"


@dataclass(frozen=True)
class Scenario:
    name: str
    run: object
    # A line that the contract wants written down and does not judge.
    is_record: bool = False
    # What the browser class must be able to do (an attribute of `Browser`).
    needs: str = ""


SCENARIOS = [
    Scenario("works", works),
    Scenario("proxy-refuses", no_proof(loopback.refuse)),
    Scenario("proxy-own-page", no_proof(loopback.own_page)),
    Scenario("proxy-false-proof", no_proof(loopback.false_proof)),
    Scenario("proxy-redirect", no_proof(loopback.redirect)),
    Scenario("proxy-silent", no_proof(loopback.silence, takes_ten_seconds=True)),
    Scenario("proxy-endless", no_proof(loopback.endless, takes_ten_seconds=True)),
    Scenario("usual-proxy-by-hand", usual_proxy_by_hand),
    Scenario("usual-proxy-by-script", usual_proxy_by_script),
    Scenario("javascript-off", javascript_off),
    Scenario("history", history_after_sign_in),
    Scenario("history-click", history_with_a_click),
    Scenario("history-file-kept", history_with_the_file_kept),
    Scenario("history-copied-tabs", copied_tabs, needs="can_copy_tabs"),
    Scenario("replace-declined", replace_declined),
    Scenario("replace-fails", replace_fails_at_once),
    Scenario("replace-slow", replace_slow),
    Scenario("replace-held-up", replace_held_up),
    Scenario("second-page-blocked", second_page_blocked),
    Scenario("address-taken", address_taken_after_the_proof),
    Scenario("old-launch-file", old_launch_file),
    Scenario("relay", relay, is_record=True),
    Scenario("proxy-after-launch", proxy_set_after_the_launch, is_record=True, needs="can_change_proxy"),
    Scenario("old-tab", old_tab, is_record=True),
]
