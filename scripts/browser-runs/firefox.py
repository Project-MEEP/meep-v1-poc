"""Firefox, driven through Marionette on a loopback port, and through WebDriver BiDi for the one thing that
Marionette lacks: a script that runs ahead of a page's own."""
import json
import os
import socket
from pathlib import Path

from browser import Browser
from websocket import ControlError, JsonChannel

BY_HAND, BY_SCRIPT = 1, 2
# With "1" a script can leave the pages (Firefox source docs, "Security aspects of the Remote Agent"). The
# command line option of that name is gone since Firefox 159.
SYSTEM_ACCESS = "MOZ_REMOTE_ALLOW_SYSTEM_ACCESS"
# How WebDriver names an element in an answer (W3C WebDriver, "Elements").
ELEMENT = "element-6066-11e4-a52e-4f735466cecf"


def proxy_preferences(setup):
    host, port = setup.proxy.split(":")
    return {
        "network.proxy.type": BY_SCRIPT if setup.is_by_script else BY_HAND,
        "network.proxy.autoconfig_url": setup.script_address,
        "network.proxy.http": host,
        "network.proxy.http_port": int(port),
        "network.proxy.ssl": host,
        "network.proxy.ssl_port": int(port),
        "network.proxy.no_proxies_on": "",
        "network.proxy.allow_hijacking_localhost": setup.is_forced,
    }


# Whatever Firefox would do by itself goes to the proxy, which refuses it. These keep it quiet.
QUIET = {
    "app.normandy.enabled": False,
    "app.update.disabledForTesting": True,
    "browser.aboutwelcome.enabled": False,
    "browser.shell.checkDefaultBrowser": False,
    "browser.startup.page": 0,
    "datareporting.policy.dataSubmissionEnabled": False,
    "marionette.port": 0,
    "network.captive-portal-service.enabled": False,
    "network.connectivity-service.enabled": False,
    "network.dns.disablePrefetch": True,
    # No way round a proxy that refuses, and no names asked over https.
    "network.proxy.failover_direct": False,
    "network.trr.mode": 5,
}


class Marionette:
    """Messages are JSON after their length and a colon: [0, id, name, params] and [1, id, error, result]."""

    def __init__(self, port):
        self._socket = socket.create_connection(("127.0.0.1", port), 20)
        self._received = b""
        self._number = 0
        self._read()  # The greeting.

    def close(self):
        self._socket.close()

    def call(self, name, **params):
        self._number += 1
        message = json.dumps([0, self._number, name, params]).encode()
        self._socket.sendall(str(len(message)).encode() + b":" + message)
        while True:
            _, number, error, result = self._read()
            if number == self._number:
                if error:
                    raise ControlError(f"{name}: {error.get('error')}: {error.get('message')}")
                return result

    def _read(self):
        while b":" not in self._received:
            self._receive_more()
        length, self._received = self._received.split(b":", 1)
        while len(self._received) < int(length):
            self._receive_more()
        message = self._received[:int(length)]
        self._received = self._received[int(length):]
        return json.loads(message)

    def _receive_more(self):
        try:
            piece = self._socket.recv(65536)
        except OSError as error:
            raise ControlError("no answer from Firefox") from error
        if not piece:
            raise ControlError("the connection to Firefox ended")
        self._received += piece


class Firefox(Browser):
    can_copy_tabs = True
    can_change_proxy = True

    def write_profile(self):
        preferences = {
            **QUIET,
            **proxy_preferences(self.setup),
            "dom.security.https_only_mode": self.setup.prefers_https,
            "javascript.enabled": self.setup.has_javascript,
        }
        lines = [f"user_pref({json.dumps(name)}, {json.dumps(value)});\n"
                 for name, value in preferences.items()]
        (self.profile / "user.js").write_text("".join(lines))

    def command(self, is_controlled):
        command = [self.program, "-profile", str(self.profile)]
        if os.name == "nt":
            # Firefox starts through a launcher there. Without this the launcher ends at once, and nobody
            # knows the number of the browser's own process any more.
            command.append("--wait-for-browser")
        if is_controlled:
            command += ["--new-instance", "--marionette", "--remote-debugging-port=0"]
        if is_controlled and not self.setup.is_shown:
            command.append("--headless")
        return command

    def environment(self):
        """Whoever reaches the control port can do with the browser what its scripts can. So they get only
        its pages, unless the run needs more, and whatever the variable was before."""
        variables = super().environment()
        variables.pop(SYSTEM_ACCESS, None)
        if self.setup.needs_system_access:
            variables[SYSTEM_ACCESS] = "1"
        return variables

    def connect(self):
        self._marionette = Marionette(int(self.read_port_file("MarionetteActivePort")[0]))
        session = self._call("WebDriver:NewSession", webSocketUrl=True, pageLoadStrategy="none")
        about = session["capabilities"]
        self.version = f"Firefox/{about['browserVersion']}"
        self._bidi_address = about.get("webSocketUrl")
        self._bidi = None

    def quit(self):
        marionette = getattr(self, "_marionette", None)
        if marionette:
            marionette.call("Marionette:Quit", flags=["eForceQuit"])

    def _call(self, name, **params):
        return self._marionette.call(name, **params)

    def _in_window(self, script, *values):
        """Runs a script in the browser's own window, outside every page. The run's `Setup` has to say
        `needs_system_access`."""
        self._call("Marionette:SetContext", value="chrome")
        try:
            return self._call("WebDriver:ExecuteScript", script=script, args=list(values))["value"]
        finally:
            self._call("Marionette:SetContext", value="content")

    def _new_tab(self, make):
        """Switches to the tab that `make` opens."""
        before = self._call("WebDriver:GetWindowHandles")
        make()
        new = [tab for tab in self._call("WebDriver:GetWindowHandles") if tab not in before]
        if not new:
            raise ControlError("no new tab")
        self._call("WebDriver:SwitchToWindow", handle=new[0], focus=True)

    def open(self, address, before=None):
        """Opens an address in a new tab. `before` is a script that runs ahead of the page's own."""
        if before is not None:
            self._run_ahead(before)
        self._new_tab(lambda: self._call("WebDriver:NewWindow", type="tab", focus=True))
        self.go_to(address)

    def _run_ahead(self, script):
        if not self._bidi_address:
            raise ControlError("this Firefox offers no WebDriver BiDi")
        self._bidi = JsonChannel(self._bidi_address)
        self._bidi.call("script.addPreloadScript", {"functionDeclaration": f"() => {{ {script} }}"})

    def open_file(self, file, before=None):
        self.open(Path(file).as_uri(), before)

    def go_to(self, address):
        """Opens an address in the same tab, as if it had been typed."""
        self._call("WebDriver:Navigate", url=address)

    def text(self):
        """The text that the tab shows, hidden text left out. It needs no script in the page."""
        found = self._call("WebDriver:FindElement", using="css selector", value="body")
        return self._call("WebDriver:GetElementText", id=found["value"][ELEMENT])["value"]

    def history(self):
        """The addresses in this tab's history, the oldest first."""
        return self._in_window(
            "const history = gBrowser.selectedBrowser.browsingContext.sessionHistory;"
            "return Array.from({ length: history.count }, (_, i) => history.getEntryAtIndex(i).URI.spec);")

    def address(self):
        return self._call("WebDriver:GetCurrentURL")["value"]

    def back(self):
        self._call("WebDriver:Back")

    def forward(self):
        self._call("WebDriver:Forward")

    def reload(self):
        self._call("WebDriver:Refresh")

    def click(self):
        steps = [{"type": "pointerMove", "x": 40, "y": 40, "duration": 0},
                 {"type": "pointerDown", "button": 0}, {"type": "pointerUp", "button": 0}]
        mouse = {"type": "pointer", "id": "mouse", "parameters": {"pointerType": "mouse"},
                 "actions": steps}
        self._call("WebDriver:PerformActions", actions=[mouse])

    def clocks(self):
        """The monotonic clock and the time of day as a page reads them, in milliseconds."""
        script = "return [performance.now(), Date.now()];"
        return self._call("WebDriver:ExecuteScript", script=script, args=[])["value"]

    def duplicate_tab(self):
        self._new_tab(lambda: self._in_window(
            "gBrowser.selectedTab = gBrowser.duplicateTab(gBrowser.selectedTab); return true;"))

    def restore_closed_tab(self):
        """Closes the tab and brings it back."""
        left = self._call("WebDriver:CloseWindow")
        self._call("WebDriver:SwitchToWindow", handle=left[0], focus=True)
        self._new_tab(lambda: self._in_window("SessionStore.undoCloseTab(window, 0); return true;"))

    def change_proxy(self, setup):
        """Gives the running browser another proxy, as its settings page does."""
        self._in_window(
            "for (const [name, value] of Object.entries(arguments[0])) {"
            "  if (typeof value === 'number') Services.prefs.setIntPref(name, value);"
            "  else if (typeof value === 'boolean') Services.prefs.setBoolPref(name, value);"
            "  else Services.prefs.setStringPref(name, value);"
            "} return true;", proxy_preferences(setup))
