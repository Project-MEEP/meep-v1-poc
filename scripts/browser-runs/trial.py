"""The trial program (crates/meep-web/src/bin/browser_trial.rs) as the runs see it."""
import json
import re
import subprocess
import threading
import time
from pathlib import Path

from last_words import StandardError, places_of, public


class TrialError(Exception):
    """The trial program did not do what every run needs. Not a result about a browser."""


class LaunchFile:
    """What the launch file holds. A browser reads the same."""

    def __init__(self, path):
        self.path = Path(path)
        self.page = self.path.read_text(encoding="utf-8")
        self.host = self._value("host")
        self.address_path = self._value("path")
        self.token = self._value("token")
        self.proof_key = self._value("proof-key")

    def _value(self, name):
        found = re.search(f'data-{name}="([^"]+)"', self.page)
        if not found:
            raise TrialError(f"the launch file has no {name}")
        return found.group(1)

    def is_for_meep(self, request):
        """Whether a request went to Meep's address."""
        return request.host == self.host


class Trial:
    """One running trial program. Leaving the `with` block ends it, and it removes its folder."""

    def __init__(self, command):
        self._command = command

    def __enter__(self):
        self._events = []
        self._news = threading.Condition()
        self._standard_error = StandardError()
        try:
            self._process = subprocess.Popen(
                self._command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=self._standard_error.file, text=True, encoding="utf-8")
        except BaseException:
            self._standard_error.close()
            raise
        self._reader = threading.Thread(target=self._read_events, daemon=True)
        self._reader.start()
        return self

    def __exit__(self, *_):
        try:
            self.stop()
        finally:
            self._standard_error.close()

    def _read_events(self):
        for line in self._process.stdout:
            try:
                event = json.loads(line)
            except ValueError:
                continue
            with self._news:
                self._events.append(event)
                self._news.notify_all()

    def events(self, event, **details):
        """The events of that name so far, with those details."""
        wanted = {"event": event, **details}
        with self._news:
            return [said for said in self._events if wanted.items() <= said.items()]

    def wait_for(self, event, seconds, **details):
        """Whether such an event has come, or comes within the time."""
        give_up = time.monotonic() + seconds
        while time.monotonic() < give_up:
            if self.events(event, **details):
                return True
            with self._news:
                self._news.wait(0.1)
        return False

    def launch_file(self, number=1):
        """The launch file that the given start of Meep has asked the browser to show."""
        give_up = time.monotonic() + 60
        while time.monotonic() < give_up:
            files = [event["file"] for event in self.events("opened")
                     if Path(event["file"]).name.startswith("meep-launch-")]
            if len(files) >= number:
                return LaunchFile(files[number - 1])
            if self.events("refused") + self.events("failed"):
                raise TrialError(self._why("the trial program stopped"))
            if self._process.poll() is not None:
                self._reader.join(5)  # Its last events can still be on their way.
                raise TrialError(self._why("the trial program ended before it showed a launch file"))
            time.sleep(0.05)
        raise TrialError(self._why("no launch file within a minute"))

    def _why(self, what):
        """What happened, with everything that the program has said about it. A Meep that stops says so in an
        event of its own, and the program around it then ends without an error."""
        for event in self._said_about_the_end():
            details = ", ".join(f"{name}: {value}" for name, value in event.items() if name != "event")
            what += f"; it said {event['event']} ({details})"
        return self._standard_error.report(public(what), self._process.poll(), places_of(self._command[0]))

    def _said_about_the_end(self):
        return [event for name in ("refused", "failed", "stopped", "ended") for event in self.events(name)]

    def open_again(self):
        self._order("again")

    def stop(self):
        if self._process.poll() is None:
            self._order("stop")
        try:
            self._process.wait(30)
        except subprocess.TimeoutExpired:
            self._process.kill()
            self._process.wait()
        self._reader.join(5)
        for pipe in (self._process.stdin, self._process.stdout):
            try:
                pipe.close()
            except OSError:
                pass  # The program ended with an order on its way.

    def _order(self, order):
        try:
            self._process.stdin.write(order + "\n")
            self._process.stdin.flush()
        except (OSError, ValueError):
            pass  # It has ended by itself, for example after the 60 seconds.
