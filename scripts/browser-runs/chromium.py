"""Edge and Chrome, driven through the DevTools protocol on a loopback port."""
import json
from pathlib import Path

from browser import Browser
from websocket import ControlError, JsonChannel


class Chromium(Browser):
    def write_profile(self):
        preferences = {"https_only_mode_enabled": self.setup.prefers_https}
        if not self.setup.has_javascript:
            blocked = 2
            preferences["profile"] = {"default_content_setting_values": {"javascript": blocked}}
        folder = self.profile / "Default"
        folder.mkdir()
        (folder / "Preferences").write_text(json.dumps(preferences))

    def command(self, is_controlled):
        setup = self.setup
        proxy = (f"--proxy-pac-url={setup.script_address}" if setup.is_by_script
                 else f"--proxy-server={setup.proxy}")
        command = [
            self.program,
            f"--user-data-dir={self.profile}",
            proxy,
            # No name is looked up, so nothing can go round the proxy to the network.
            "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.*",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-sync",
            "--password-store=basic",
        ]
        if setup.is_forced:
            command.append("--proxy-bypass-list=<-loopback>")
        if is_controlled:
            command.append("--remote-debugging-port=0")
        if is_controlled and not setup.is_shown:
            command.append("--headless=new")
        return command

    def connect(self):
        port, path = self.read_port_file("DevToolsActivePort")[:2]
        self._channel = JsonChannel(f"ws://127.0.0.1:{port}{path}")
        self.version = self._channel.call("Browser.getVersion")["product"]
        targets = self._channel.call("Target.getTargets")["targetInfos"]
        pages = [target["targetId"] for target in targets if target["type"] == "page"]
        if not pages:
            raise ControlError("the browser has no tab")
        self._attach(pages[0])

    def quit(self):
        channel = getattr(self, "_channel", None)
        if channel:
            channel.call("Browser.close")

    def _attach(self, target):
        attached = self._channel.call("Target.attachToTarget", {"targetId": target, "flatten": True})
        self._tab = attached["sessionId"]

    def _call(self, method, **params):
        return self._channel.call(method, params, sessionId=self._tab)

    def open(self, address, before=None):
        """Opens an address in a new tab. `before` is a script that runs ahead of the page's own."""
        if before is None:
            self._attach(self._channel.call("Target.createTarget", {"url": address})["targetId"])
            return
        self._attach(self._channel.call("Target.createTarget", {"url": "about:blank"})["targetId"])
        self._call("Page.enable")
        self._call("Page.addScriptToEvaluateOnNewDocument", source=before)
        self._call("Page.navigate", url=address)

    def open_file(self, file, before=None):
        self.open(Path(file).as_uri(), before)

    def go_to(self, address):
        """Opens an address in the same tab, as if it had been typed."""
        self._call("Page.navigate", url=address)

    def text(self):
        """The text that the tab shows, hidden text left out. It needs no script in the page."""
        shot = self._call("DOMSnapshot.captureSnapshot", computedStyles=[])
        strings = shot["strings"]
        return " ".join(strings[index] for document in shot["documents"]
                        for index in document["layout"]["text"] if index >= 0)

    def _history(self):
        history = self._call("Page.getNavigationHistory")
        return history["currentIndex"], history["entries"]

    def history(self):
        """The addresses in this tab's history, the oldest first."""
        return [entry["url"] for entry in self._history()[1]]

    def address(self):
        current, entries = self._history()
        return entries[current]["url"]

    def _step(self, distance):
        current, entries = self._history()
        if 0 <= current + distance < len(entries):
            self._call("Page.navigateToHistoryEntry", entryId=entries[current + distance]["id"])

    def back(self):
        self._step(-1)

    def forward(self):
        self._step(1)

    def reload(self):
        self._call("Page.reload")

    def click(self):
        for kind in ("mousePressed", "mouseReleased"):
            self._call("Input.dispatchMouseEvent", type=kind, x=40, y=40, button="left", clickCount=1)

    def clocks(self):
        """The monotonic clock and the time of day as a page reads them, in milliseconds."""
        answer = self._call("Runtime.evaluate", returnByValue=True,
                            expression="[performance.now(), Date.now()]")
        return answer["result"]["value"]
