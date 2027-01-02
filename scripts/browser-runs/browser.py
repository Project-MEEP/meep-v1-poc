"""What both kinds of browser have in common: a fresh profile, the process, and its end."""
import os
import shutil
import signal
import subprocess
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path

from last_words import StandardError, places_of
from websocket import ControlError


PORT_SECONDS = 30
# A program can hand over to another process and end, and that one opens the port.
PORT_SECONDS_AFTER_THE_END = 5


@dataclass(frozen=True)
class Setup:
    """How a browser is set for one run. Every browser has a proxy on a loopback port that refuses
    everything, so nothing it asks for by itself leaves the computer."""

    proxy_port: int
    # The proxy gets this computer's own addresses too. Browsers normally go round it for them.
    is_forced: bool = False
    # The proxy comes from a set-up script and not from a field filled in by hand.
    is_by_script: bool = False
    prefers_https: bool = False
    has_javascript: bool = True
    is_shown: bool = False
    # A script has to reach the browser itself and not only its pages. Firefox wants that said at its start.
    needs_system_access: bool = False

    @property
    def proxy(self):
        return f"127.0.0.1:{self.proxy_port}"

    @property
    def script_address(self):
        return f"http://{self.proxy}/proxy.pac"


def first_installed(windows_places, linux_names):
    """The program of a browser, or None when it is not installed."""
    if os.name == "nt":
        roots = [os.environ.get(name) for name in ("ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA")]
        places = [Path(root, place) for root in roots if root for place in windows_places]
        return next((str(place) for place in places if place.is_file()), None)
    return next((found for name in linux_names if (found := shutil.which(name))), None)


def kill_tree(process):
    """Ends a process and its children, by their number and never by name."""
    if os.name == "nt":
        subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
    else:
        os.killpg(process.pid, signal.SIGKILL)
    process.wait(10)


class Browser:
    """One browser with a new profile in a temporary folder. Leaving the `with` block ends it and removes
    the folder. A subclass says how the program is started and controlled."""

    # Whether a script can duplicate a tab and bring a closed one back.
    can_copy_tabs = False
    # Whether a script can give a running browser another proxy.
    can_change_proxy = False

    def __init__(self, program, setup):
        self.program = program
        self.setup = setup

    def __enter__(self):
        self.profile = Path(tempfile.mkdtemp(prefix="meep-browser-profile-"))
        self._processes = []
        self._is_controlled = False
        self._standard_error = StandardError()
        try:
            self.write_profile()
        except BaseException:
            self._standard_error.close()
            self._remove_profile()
            raise
        return self

    def __exit__(self, *_):
        try:
            self._end_processes()
        finally:
            self._standard_error.close()
            self._remove_profile()

    def start(self, first_file=None):
        """Starts the browser under control, with `first_file` on its command line if there is one."""
        addresses = [str(first_file)] if first_file else []
        self._run(self.command(is_controlled=True) + addresses)
        self._is_controlled = True
        self.connect()

    def show(self, file):
        """Opens `file` as the system would, in a window and without any control."""
        self._run(self.command(is_controlled=False) + [str(file)])

    def environment(self):
        """The environment variables that the browser gets."""
        return dict(os.environ)

    def _run(self, command):
        """A second call normally hands its file to the browser that runs already and ends. One that does
        not would leave a window behind, so every process is remembered."""
        self._processes.append(subprocess.Popen(
            command, env=self.environment(), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
            stderr=self._standard_error.file, start_new_session=os.name != "nt"))

    def read_port_file(self, name):
        """The control port, which the browser writes into its profile."""
        give_up = time.monotonic() + PORT_SECONDS
        has_ended = False
        while time.monotonic() < give_up:
            if not has_ended and self._processes[0].poll() is not None:
                has_ended = True
                give_up = min(give_up, time.monotonic() + PORT_SECONDS_AFTER_THE_END)
            try:
                lines = (self.profile / name).read_text().split()
                if lines:
                    return lines
            except OSError:
                pass
            time.sleep(0.1)
        raise ControlError(self._standard_error.report(
            "the browser did not open its control port", self._processes[0].poll(),
            {**places_of(self.program), self.profile: "profile"}))

    def _end_processes(self):
        if self._is_controlled:
            try:
                self.quit()
                self._processes[0].wait(10)
            except (ControlError, OSError, subprocess.TimeoutExpired):
                pass
        for process in self._processes:
            if process.poll() is None:
                kill_tree(process)

    def _remove_profile(self):
        """A browser's last processes can hold files for a moment after it has ended."""
        for _ in range(50):
            shutil.rmtree(self.profile, ignore_errors=True)
            if not self.profile.exists():
                return
            time.sleep(0.2)
        print("A temporary browser profile could not be removed; its name begins with "
              "meep-browser-profile-.")
