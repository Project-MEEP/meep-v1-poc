"""The kit's own tests: no browser, no Meep, loopback only.

    python -m unittest discover scripts/browser-runs/tests
"""
import contextlib
import io
import os
import re
import socket
import subprocess
import sys
import threading
import time
import types
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE.parent), str(HERE)]
import last_words  # noqa: E402
import loopback  # noqa: E402
import run  # noqa: E402
from browser import Browser, Setup  # noqa: E402
from chromium import Chromium  # noqa: E402
from firefox import Firefox, Marionette  # noqa: E402
from loopback import LoopbackServer, Request  # noqa: E402
from scenarios import SCENARIOS, START_TEXT, Findings, Kit, Scenario, wait_until  # noqa: E402
from stand_in_browser import BrokenControl, StandInBrowser  # noqa: E402
from trial import Trial, TrialError  # noqa: E402
from websocket import ControlError, JsonChannel  # noqa: E402

SHEET = HERE.parents[2] / "docs/testing/browser-launch-runs.md"
STAND_IN_TRIAL = [sys.executable, str(HERE / "stand_in_trial.py")]


def outcomes(browser_class, names=None):
    """The result of each line in a stand-in browser. They mostly wait, so they run side by side."""
    kit = Kit(browser_class, "", STAND_IN_TRIAL)
    wanted = [scenario for scenario in SCENARIOS if names is None or scenario.name in names]
    with ThreadPoolExecutor(8) as pool:
        results = pool.map(lambda scenario: run.run_one(scenario, "stand-in", kit), wanted)
        return {result.line: result for result in results}


def browser_with(*names):
    return type("Faulty", (StandInBrowser,), {"faults": frozenset(names)})


class EveryLine(unittest.TestCase):
    def test_each_line_passes_with_a_browser_that_keeps_the_rules(self):
        for line, result in outcomes(StandInBrowser).items():
            with self.subTest(line):
                record = next(scenario for scenario in SCENARIOS if scenario.name == line).is_record
                self.assertEqual(result.outcome, run.RECORDED if record else run.PASSED, result.detail)

    def expect_failures(self, fault, names):
        for line, result in outcomes(browser_with(fault), names).items():
            with self.subTest(fault=fault, line=line):
                self.assertEqual(result.outcome, run.FAILED, result.detail)

    def test_a_token_without_a_proof_is_noticed(self):
        self.expect_failures("skips-the-check", {
            "proxy-refuses", "proxy-own-page", "proxy-false-proof", "proxy-redirect", "old-launch-file"})

    def test_a_launch_file_in_the_history_is_noticed(self):
        self.expect_failures("keeps-the-launch-file", {"history", "history-click", "history-copied-tabs"})

    def test_a_launch_that_goes_through_the_proxy_is_noticed(self):
        """It cannot even be signed in to there: the proxy refuses."""
        self.expect_failures("proxies-everything", {"usual-proxy-by-hand", "usual-proxy-by-script"})

    def test_a_second_page_that_still_sends_is_noticed(self):
        self.expect_failures("stops-nothing", {"replace-slow", "replace-held-up"})

    def test_a_warning_that_has_another_cause_is_no_failed_replace(self):
        self.expect_failures("fails-every-check", {"replace-fails"})

    def test_a_check_that_ends_too_soon_is_noticed(self):
        self.expect_failures("gives-up-early", {"proxy-silent", "proxy-endless"})

    def test_a_second_page_that_is_not_blocked_is_noticed(self):
        self.expect_failures("ignores-the-block", {"second-page-blocked"})

    def test_a_relay_that_gets_nothing_is_no_record(self):
        self.expect_failures("goes-round-a-forced-proxy", {"relay"})

    def test_a_browser_out_of_control_gives_no_pass(self):
        result = outcomes(BrokenControl, {"works"})["works"]
        self.assertEqual(result.outcome, run.FAILED)


class BrokenOff(unittest.TestCase):
    """A run that ends in an error."""

    def outcome(self, rule_holds):
        def break_off(_kit, findings):
            findings.expect(rule_holds, "a made-up rule")
            raise ControlError("gone")
        with contextlib.redirect_stderr(io.StringIO()):
            return run.run_one(Scenario("made-up", break_off), "stand-in", Kit(StandInBrowser, "", []))

    def test_a_broken_rule_stays_a_failure(self):
        result = self.outcome(rule_holds=False)
        self.assertEqual(result.outcome, run.FAILED)
        self.assertIn("a made-up rule", result.detail)

    def test_without_a_broken_rule_it_says_nothing(self):
        self.assertEqual(self.outcome(rule_holds=True).outcome, run.NOT_RUN)


class ByEye(unittest.TestCase):
    def test_another_program_at_a_closed_meeps_address_is_told_what_came(self):
        opened = []

        class Seen(StandInBrowser):
            def __enter__(self):
                opened.append(self)
                return super().__enter__()

        def orders():
            self.assertTrue(wait_until(lambda: START_TEXT in opened[0].text(), 20))
            yield "close"
            yield "other"
            opened[0].reload()
            yield ""
        given = orders()
        known = types.SimpleNamespace(browser_class=Seen, program=lambda: "made-up")
        options = types.SimpleNamespace(browser=["edge"], case="open", program=sys.executable)
        said = io.StringIO()
        with (mock.patch.dict(run.BROWSERS, edge=known), mock.patch("builtins.input", lambda _: next(given)),
              mock.patch.object(run, "Trial", lambda _: run_trial()), contextlib.redirect_stdout(said)):
            run.look(options)
        self.assertIn("1 requests, 1 with the session's cookie", said.getvalue())


def run_trial():
    return Trial(STAND_IN_TRIAL)


class WhyItDidNotStart(unittest.TestCase):
    SECRET = "ab12" * 16

    def reason_of_trial(self, code):
        with self.assertRaises(TrialError) as caught, Trial([sys.executable, "-c", code]) as trial:
            trial.launch_file()
        return str(caught.exception)

    def reason_of_browser(self, code):
        class Ending(Chromium):
            def command(self, is_controlled):
                return [sys.executable, "-c", code]
        with (mock.patch("browser.PORT_SECONDS", 20), mock.patch("browser.PORT_SECONDS_AFTER_THE_END", 0.5),
              self.assertRaises(ControlError) as caught, Ending("made-up", Setup(proxy_port=1)) as browser):
            browser.start()
        return str(caught.exception)

    def test_an_exit_code_and_the_last_lines_are_said(self):
        code = ("import sys; [print('line', n, file=sys.stderr) for n in range(50)]; "
                "print('No usable sandbox!', file=sys.stderr); sys.exit(7)")
        for reason in (self.reason_of_trial(code), self.reason_of_browser(code)):
            self.assertIn("exit code 7", reason)
            self.assertIn("No usable sandbox!", reason)
            self.assertNotIn("line 10\n", reason)

    def test_a_program_that_says_nothing_is_told_from_one_that_was_not_asked(self):
        self.assertIn("standard error is empty", self.reason_of_trial(""))

    def test_a_browser_that_still_runs_without_a_port_is_told_from_one_that_ended(self):
        class Silent(Chromium):
            def command(self, is_controlled):
                return [sys.executable, "-c", "import time; time.sleep(60)"]
        with (mock.patch("browser.PORT_SECONDS", 0.5), self.assertRaises(ControlError) as caught,
              Silent("made-up", Setup(proxy_port=1)) as browser):
            browser.start()
        self.assertIn("still running", str(caught.exception))

    def test_what_a_meep_said_before_it_stopped_is_passed_on(self):
        said = ('{"event": "stopped", "reason": "FolderRefused(..)", "store": "released"}',
                '{"event": "ended", "status": "exit code: 3"}')
        reason = self.reason_of_trial(f"print({said[0]!r}); print({said[1]!r})")
        self.assertIn("FolderRefused(..)", reason)
        self.assertIn("exit code: 3", reason)

    def test_no_secret_address_path_or_name_is_said(self):
        unwanted = ("Jane", "Doe", "127.9.8.7", "4321", self.SECRET, "AppData", "elsewhere")
        lines = (
            "cannot open C:\\Users\\%s\\AppData\\Local\\x.html" % "Jane Doe",
            "cannot open '\\\\server\\Jane Doe\\x'", "cannot open /home/%s/x" % "Jane Doe", "at ~/Jane Doe/x",
            f"at http://127.9.8.7:4321/{self.SECRET}/elsewhere", "file:///C:/Users/%s/%s" % ("Jane%20Doe", self.SECRET),
            f"token={self.SECRET}", "listening on 127.9.8.7:4321", "key Zm9vYmFyMTIzNDU2Nzg5MGFiY2RlZg==",
            "user Jane on JANE-pc", "%2Fhome%2FJane%20Doe%2Fx",
            "t=" + "".join(f"%{ord(digit):02x}" for digit in self.SECRET))
        with mock.patch("last_words.personal_names", lambda: ["Jane"]):
            for line in lines:
                shown = last_words.public(line)
                with self.subTest(line):
                    for word in (*unwanted, "Zm9v"):
                        self.assertNotIn(word.lower(), shown.lower())
            code = f"import sys; [print(line, file=sys.stderr) for line in {lines!r}]"
            for reason in (self.reason_of_trial(code), self.reason_of_browser(code)):
                for word in unwanted:
                    self.assertNotIn(word.lower(), reason.lower())

    def test_the_end_of_a_long_error_does_not_begin_inside_a_path(self):
        error = last_words.StandardError()
        self.addCleanup(error.close)
        error.file.write(b"/home/" + b"Jane Doe " * 9000 + b"\nlast line\n")
        error.file.flush()
        self.assertEqual(error.last_lines(), ["last line"])

    def test_what_helps_stays(self):
        places = {Path("/opt/made-up/browser"): "program", Path("/opt/made-up"): "program folder"}
        line = "/opt/made-up/other: error while loading shared libraries: libx.so.1"
        self.assertEqual(last_words.public(line, places), "<program folder>/other: error while loading shared "
                                                          "libraries: libx.so.1")
        for line in ("E-LAUNCH-FOLDER-NOT-JUDGED", "thread 'main' has overflowed its stack"):
            self.assertEqual(last_words.public(line), line)

    def test_exit_codes_in_words(self):
        for code, text in ((None, "still running"), (1, "exit code 1"), (-6, "ended by signal 6"),
                           (0xC00000FD, "exit code 0xC00000FD, stack overflow")):
            self.assertEqual(last_words.exit_text(code), text)

    def test_any_other_error_is_printed_without_its_path(self):
        said = io.StringIO()
        with contextlib.redirect_stderr(said):
            run.print_error(OSError(2, "gone", "/home/%s/x" % "Jane Doe"))
        self.assertIn("gone", said.getvalue())
        self.assertNotIn("Doe", said.getvalue())


class Preflight(unittest.TestCase):
    def run_all(self, browser_class, trial_command):
        """Both lines of one made-up browser: the results, and everything that was printed."""
        results, said = [], io.StringIO()
        known = types.SimpleNamespace(browser_class=browser_class, program=lambda: "made-up")
        options = types.SimpleNamespace(browser=["edge"], only=["works", "proxy-refuses", "old-tab"],
                                        program="made-up", results=None, show=False)
        with (mock.patch.dict(run.BROWSERS, edge=known), mock.patch.object(run, "write_results",
                                                                           lambda got, _: results.extend(got)),
              mock.patch.object(run, "Trial", lambda _: Trial(trial_command)),
              mock.patch.object(run, "Kit", lambda *given: Kit(given[0], given[1], trial_command)),
              contextlib.redirect_stdout(said), contextlib.redirect_stderr(said)):
            has_failed = run.run_all(options)
        return has_failed, results, said.getvalue()

    def expect_not_run(self, browser_class, trial_command, cause, detail, tries):
        has_failed, results, said = self.run_all(browser_class, trial_command)
        self.assertTrue(has_failed)
        self.assertEqual([(result.outcome, result.detail) for result in results], [(run.NOT_RUN, detail)] * 3)
        self.assertEqual(said.count(cause), tries, said)

    def test_a_trial_program_that_does_not_start_is_said_once(self):
        self.expect_not_run(StandInBrowser, [sys.executable, "-c", "import sys; sys.exit('made-up cause')"],
                            "made-up cause", "the trial program did not start", tries=1)

    def test_a_browser_that_does_not_start_is_said_once_for_each_try(self):
        class NoPort(StandInBrowser):
            def start(self, first_file=None):
                raise ControlError("made-up cause")
        self.expect_not_run(NoPort, STAND_IN_TRIAL, "made-up cause", "the browser did not start",
                            tries=2)

    def test_a_trial_program_that_starts_only_the_second_time_has_failed(self):
        """Meep that starts on the second try is a finding, never a pass."""
        starts = []

        def start_trial(_):
            starts.append(1)
            if len(starts) == 1:
                raise TrialError("made-up cause")
        with mock.patch.object(run, "start_trial", start_trial):
            self.expect_not_run(StandInBrowser, STAND_IN_TRIAL, "made-up cause",
                                "the trial program did not start", tries=1)

    def test_a_browser_that_starts_only_the_second_time_is_used(self):
        starts = []

        class Slow(StandInBrowser):
            def start(self, first_file=None):
                starts.append(self)
                if len(starts) == 1:
                    raise ControlError("slow")
                super().start(first_file)
        has_failed, results, said = self.run_all(Slow, STAND_IN_TRIAL)
        self.assertFalse(has_failed, results)
        self.assertIn("StandIn/1 starts", said)
        self.assertIn("slow", said)


class NothingStaysBehind(unittest.TestCase):
    def test_every_process_and_the_profile_are_gone(self):
        class Sleeper(Browser):
            def write_profile(self):
                (self.profile / "made-up").write_text("")

            def command(self, is_controlled):
                return [sys.executable, "-c", "import time; time.sleep(60)"]

        started, popen = [], subprocess.Popen

        def remember(*arguments, **options):
            started.append(popen(*arguments, **options))
            return started[-1]
        with Sleeper("made-up", Setup(proxy_port=1)) as browser:
            with mock.patch("browser.subprocess.Popen", remember):
                browser.show("first")
                browser.show("second")
        self.assertEqual(len(started), 2)
        self.assertTrue(all(process.poll() is not None for process in started))
        self.assertFalse(browser.profile.exists())

    def test_a_profile_that_cannot_be_written_is_removed(self):
        class Unwritable(Browser):
            def write_profile(self):
                raise OSError("made-up")
        browser = Unwritable("made-up", Setup(proxy_port=1))
        with self.assertRaises(OSError), browser:
            pass
        self.assertFalse(browser.profile.exists())

    def test_firefox_on_windows_is_always_waited_for(self):
        with Firefox("made-up", Setup(proxy_port=1)) as firefox:
            for is_controlled in (True, False):
                is_there = "--wait-for-browser" in firefox.command(is_controlled)
                self.assertEqual(is_there, os.name == "nt")


class RunSheet(unittest.TestCase):
    def test_the_sheet_and_the_script_have_the_same_lines(self):
        rows = re.findall(r"^\| `((?!eye-|open-)[a-z-]+)` \|", SHEET.read_text(encoding="utf-8"), re.M)
        self.assertEqual(rows, [scenario.name for scenario in SCENARIOS])


class Loopback(unittest.TestCase):
    def test_no_other_address_is_used(self):
        for host in ("0.0.0.0", "192.0.2.1"):
            with self.assertRaises(ValueError), LoopbackServer(loopback.refuse, host):
                pass
        outside = Request("GET", "http://192.0.2.1:80/", (), b"")
        with self.assertRaises(ValueError):
            list(loopback.pass_on(outside))

    def test_a_server_that_has_ended_has_left_its_port(self):
        """On Linux this fails when the socket is only closed: the waiting accept keeps it."""
        with LoopbackServer(loopback.refuse) as server:
            time.sleep(0.3)  # So that it waits in its accept.
        with self.assertRaises(ConnectionRefusedError):
            socket.create_connection((server.host, server.port), 10)
        with LoopbackServer(loopback.refuse, server.host, server.port) as next_one:
            self.assertEqual(next_one.port, server.port)
        self.assertEqual(server.requests, [])

    def test_a_request_is_passed_on_as_meep_has_to_get_it(self):
        with LoopbackServer(loopback.own_page) as meep, LoopbackServer(loopback.pass_on) as proxy:
            with socket.create_connection((proxy.host, proxy.port)) as browser:
                browser.sendall(f"POST http://{meep.address}/a/ HTTP/1.1\r\nHost: {meep.address}\r\n"
                                "Proxy-Connection: keep-alive\r\nContent-Length: 8\r\n\r\n"
                                "number=1".encode())
                answer = b""
                while piece := browser.recv(4096):
                    answer += piece
        self.assertIn(loopback.FOREIGN_TEXT.encode(), answer)
        sent, = meep.requests
        self.assertEqual((sent.method, sent.target, sent.body), ("POST", "/a/", b"number=1"))
        self.assertEqual(sent.header("host"), meep.address)
        self.assertEqual(sent.header("proxy-connection"), "")
        self.assertTrue(proxy.requests[0].is_check)

    def test_a_secret_is_found_wherever_it_travels(self):
        for request in (Request("GET", "/?token=abc", (), b""), Request("GET", "/", (("A", "abc"),), b""),
                        Request("POST", "/", (), b"token=abc")):
            self.assertTrue(request.carries("abc"))
        self.assertFalse(Request("GET", "/", (), b"").carries("abc"))


class Settings(unittest.TestCase):
    def test_firefox_opens_itself_only_to_a_run_that_needs_it(self):
        name = "MOZ_REMOTE_ALLOW_SYSTEM_ACCESS"
        for needs_it in (True, False):
            setup = Setup(proxy_port=1, needs_system_access=needs_it)
            with mock.patch.dict(os.environ, {name: "1"}), Firefox("made-up", setup) as firefox:
                self.assertEqual(firefox.environment().get(name), "1" if needs_it else None)
                self.assertNotIn("--remote-allow-system-access", firefox.command(is_controlled=True))

    def test_only_these_lines_open_firefox_itself(self):
        asked = {}
        for scenario in SCENARIOS:
            def note_the_setup(_program, setup, line=scenario.name):
                asked[line] = setup.needs_system_access
                raise ControlError("only the setup was wanted")
            with contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaises(ControlError):
                    scenario.run(Kit(note_the_setup, "", STAND_IN_TRIAL), Findings())
        self.assertEqual({line for line, is_asked in asked.items() if is_asked}, {
            "history", "history-click", "history-file-kept", "history-copied-tabs", "replace-declined",
            "proxy-after-launch", "old-tab"})
        self.assertEqual(len(asked), len(SCENARIOS))

    def test_whoever_starts_a_controlled_browser_is_warned(self):
        said = io.StringIO()
        options = types.SimpleNamespace(what="sleep")
        with (mock.patch.object(run, "read_options", lambda _: options),
              mock.patch.object(run, "sleep", lambda _: False), contextlib.redirect_stdout(said)):
            run.main([])
        self.assertIn(run.CONTROL_PORT_WARNING, said.getvalue())

    def test_every_browser_gets_the_proxy_and_a_profile_of_its_own(self):
        setup = Setup(proxy_port=4321, is_forced=True, has_javascript=False)
        with Chromium("made-up", setup) as chromium:
            command = chromium.command(is_controlled=True)
            self.assertIn("--proxy-server=127.0.0.1:4321", command)
            self.assertIn("--proxy-bypass-list=<-loopback>", command)
            self.assertIn(f"--user-data-dir={chromium.profile}", command)
        with Firefox("made-up", setup) as firefox:
            settings = (firefox.profile / "user.js").read_text()
            for line in ('"network.proxy.type", 1', '"network.proxy.http_port", 4321',
                         '"network.proxy.allow_hijacking_localhost", true', '"javascript.enabled", false'):
                self.assertIn(f"user_pref({line});", settings)
            self.assertIn(str(firefox.profile), firefox.command(is_controlled=False))
        self.assertFalse(chromium.profile.exists() or firefox.profile.exists())


def serve_once(talk):
    """A server for one connection, whose side of the talk is `talk(connection)`. Gives its port."""
    listener = socket.create_server(("127.0.0.1", 0))

    def serve():
        with listener, listener.accept()[0] as connection:
            talk(connection)
    threading.Thread(target=serve, daemon=True).start()
    return listener.getsockname()[1]


class ControlPorts(unittest.TestCase):
    def test_a_command_over_a_websocket_gets_its_own_answer(self):
        long_text = "x" * 70000

        def talk(connection):
            connection.recv(4096)
            connection.sendall(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")
            head = connection.recv(6)
            masked = connection.recv(head[1] & 0x7F)
            command = bytes(byte ^ head[2 + i % 4] for i, byte in enumerate(masked))
            self.assertEqual(command, b'{"id": 1, "method": "A.b", "params": {}}')
            event = b'{"method": "Some.event"}'
            answer = f'{{"id": 1, "result": {{"text": "{long_text}"}}}}'.encode()
            first, rest = answer[:10], answer[10:]
            connection.sendall(bytes([0x81, len(event)]) + event + bytes([0x89, 0]))
            connection.sendall(bytes([0x01, len(first)]) + first)
            connection.sendall(bytes([0x80, 127]) + len(rest).to_bytes(8, "big") + rest)
            connection.recv(4096)
        channel = JsonChannel(f"ws://127.0.0.1:{serve_once(talk)}/control")
        self.assertEqual(channel.call("A.b"), {"text": long_text})
        channel.close()

    def test_marionette_answers_and_errors(self):
        def talk(connection):
            connection.sendall(b'2:{}')
            connection.recv(4096)
            connection.sendall(b'20:[1,1,null,{"a":"b"}]'[:9])
            connection.sendall(b'20:[1,1,null,{"a":"b"}]'[9:])
            connection.recv(4096)
            connection.sendall(b'43:[1,2,{"error":"no","message":"gone"},null] ')
        marionette = Marionette(serve_once(talk))
        self.assertEqual(marionette.call("A"), {"a": "b"})
        with self.assertRaises(ControlError):
            marionette.call("B")
        marionette.close()


if __name__ == "__main__":
    unittest.main()
