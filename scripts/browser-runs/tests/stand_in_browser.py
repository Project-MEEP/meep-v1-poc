"""Stands in for a browser in the tests of the kit: it does what the launch file's script does, so that every
line can run without a window. Each fault makes it break one rule that a line has to notice."""
import hashlib
import hmac
import http.client
import re
import secrets
import tempfile
import threading
import time
from pathlib import Path
from urllib.parse import urljoin, urlsplit

import scenarios
from browser import Browser
from trial import LaunchFile
from websocket import ControlError


class Tab:
    def __init__(self):
        self.entries, self.at, self.shown = [], 0, ""

    def show(self, address, text, replaces=False):
        if replaces and self.entries:
            self.entries[self.at] = address
        else:
            self.entries[self.at + 1:] = [address]
            self.at = len(self.entries) - 1
        self.shown = text


class StandInBrowser(Browser):
    can_copy_tabs = True
    can_change_proxy = True
    version = "StandIn/1"
    faults = frozenset()

    def __init__(self, program, setup):
        super().__init__(program, setup)
        self.cookie = ""
        self.tab = Tab()

    def write_profile(self):
        pass

    def start(self, first_file=None):
        if first_file:
            self.open_file(first_file)

    def show(self, file):
        self.open_file(file)

    def quit(self):
        pass

    # Requests

    def _send(self, method, address, body=""):
        """The status and the text of the answer, by the way that the proxy settings give."""
        to = urlsplit(address)
        is_own = to.hostname.startswith("127.")
        is_forced = self.setup.is_forced and "goes-round-a-forced-proxy" not in self.faults
        uses_proxy = is_forced or not is_own or "proxies-everything" in self.faults
        if uses_proxy and not is_own and self.setup.prefers_https:
            self._ask(self.setup.proxy, "CONNECT", f"{to.netloc}:443", to.netloc, "")
        target = address if uses_proxy else to.path
        return self._ask(self.setup.proxy if uses_proxy else to.netloc, method, target, to.netloc, body)

    def _ask(self, server, method, target, host, body):
        patience = 2 if "gives-up-early" in self.faults else 10
        connection = http.client.HTTPConnection(server, timeout=patience)
        try:
            connection.putrequest(method, target, skip_host=True)
            for name, value in (("Host", host), ("Content-Length", str(len(body))),
                                ("Cookie", self.cookie)):
                connection.putheader(name, value)
            connection.endheaders(body.encode())
            answer = connection.getresponse()
            deadline, text = time.monotonic() + patience, b""
            while (piece := answer.read1(64)) and time.monotonic() < deadline:
                text += piece
            if found := answer.getheader("Set-Cookie"):
                self.cookie = found.split(";")[0]
            return answer.status, text.decode()
        except (OSError, http.client.HTTPException):
            return 0, ""
        finally:
            connection.close()

    # Tabs

    def _load(self, tab, address, replaces=False, body=None):
        _, text = self._send("POST" if body else "GET", address, body or "")
        if moves_on := re.search(r'<a href="(/[^"]+)">Meep</a>', text):
            self._load(tab, urljoin(address, moves_on.group(1)), replaces)
        else:
            tab.show(address, text, replaces)

    def open(self, address, before=None):
        self.tab = Tab()
        if self.setup.is_by_script:
            self._ask(self.setup.proxy, "GET", "/proxy.pac", self.setup.proxy, "")
        self._load(self.tab, address)

    def go_to(self, address):
        self._load(self.tab, address)

    def open_file(self, file, before=None):
        launch, self.tab = LaunchFile(file), Tab()
        self.tab.show(Path(file).as_uri(), "")
        threading.Thread(target=self._run_page, args=(self.tab, launch, before or ""), daemon=True).start()

    # The launch file's script

    def _run_page(self, tab, launch, before):
        if not self.setup.has_javascript:
            tab.shown = scenarios.NEEDS_JAVASCRIPT
            return
        address = f"http://{launch.host}{launch.address_path}"
        if not self._is_proven(launch, address) and "skips-the-check" not in self.faults:
            tab.shown = scenarios.CHECK_FAILED
            return
        self._send_token(tab, address, f"token={launch.token}", before)

    def _is_proven(self, launch, address):
        number = secrets.token_hex(16)
        status, proof = self._send("POST", address, f"number={number}")
        text = f"meep-launch-proof-v1 {launch.host} {number}".encode()
        right = hmac.new(bytes.fromhex(launch.proof_key), text, hashlib.sha256).hexdigest()
        return status == 200 and proof == right and "fails-every-check" not in self.faults

    def _send_token(self, tab, address, form, before):
        if word := re.search(r"word\.open\('GET', '([^']+)'", before):
            self._send("GET", word.group(1))
        if "revokeObjectURL" in before and "ignores-the-block" not in self.faults:
            time.sleep(1)
        second_page = re.search(r"return '([^']+)'", before)
        keeps_file = "keeps-the-launch-file" in self.faults
        if second_page is None:
            self._load(tab, address, replaces=not keeps_file, body=form)
        elif second_page.group(1) == "http://[":
            tab.shown = scenarios.CHECK_FAILED
        else:
            self._wait_for_second_page(tab, address, form, second_page.group(1), "2500" in before)

    def _wait_for_second_page(self, tab, address, form, second_page, is_held_up):
        def second():
            _, text = self._send("GET", second_page)
            if "submit()" in text and "stops-nothing" in self.faults:
                self._send("POST", address, form)
        threading.Thread(target=second, daemon=True).start()
        time.sleep(2.5 if is_held_up else 1)
        if is_held_up:
            tab.shown = scenarios.CHECK_FAILED
        else:
            self._load(tab, address, body=form)

    # What the lines ask

    def text(self):
        return self.tab.shown

    def _reach_the_browser_itself(self):
        """As strict as Firefox, which allows this only to a run that has asked for it."""
        if not self.setup.needs_system_access:
            raise ControlError("no system access")

    def history(self):
        self._reach_the_browser_itself()
        return list(self.tab.entries)

    def address(self):
        return self.tab.entries[self.tab.at]

    def _step(self, distance):
        if 0 <= self.tab.at + distance < len(self.tab.entries):
            self.tab.at += distance
            self.reload()

    def back(self):
        self._step(-1)

    def forward(self):
        self._step(1)

    def reload(self):
        if self.address().startswith("file:"):
            self.tab.shown = ""
            return
        _, self.tab.shown = self._send("GET", self.address())

    def click(self):
        pass

    def duplicate_tab(self):
        self._reach_the_browser_itself()
        copy = Tab()
        copy.entries, copy.at = list(self.tab.entries), self.tab.at
        self.tab = copy
        self.reload()

    restore_closed_tab = duplicate_tab

    def change_proxy(self, setup):
        self._reach_the_browser_itself()
        self.setup = setup


class BrokenControl(StandInBrowser):
    """A browser whose control port is gone."""

    def text(self):
        raise ControlError("no answer")
