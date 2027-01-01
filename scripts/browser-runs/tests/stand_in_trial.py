"""Stands in for the program browser_trial in the tests of the kit: the same events and orders, and the
answers of Meep's launch address as contracts/local-access.md gives them. No Meep is in it."""
import hashlib
import hmac
import json
import re
import secrets
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import loopback  # noqa: E402
import scenarios  # noqa: E402

PAGE = Path(__file__).resolve().parents[3] / "crates/meep-web/src/launch_page.html"


def say(event, **details):
    print(json.dumps({"event": event, **details}), flush=True)


class StandInMeep:
    def __init__(self):
        self.path = f"/{secrets.token_hex(16)}/"
        self.session = f"/{secrets.token_hex(16)}/"
        self.token, self.key, self.cookie = (secrets.token_hex(32) for _ in range(3))
        self.is_open = False

    def launch_page(self, host):
        values = {"host": host, "path": self.path, "token": self.token, "proof-key": self.key,
                  "needs-javascript": scenarios.NEEDS_JAVASCRIPT, "check-failed": scenarios.CHECK_FAILED}
        return re.sub(r"\[\[([a-z-]+)\]\]", lambda place: values[place.group(1)],
                      PAGE.read_text(encoding="utf-8"))

    def answer(self, request):
        pages = {self.session: ("start", scenarios.START_TEXT),
                 self.session + "second": ("second", scenarios.SECOND_TEXT)}
        if request.target == self.path and not self.is_open:
            if request.is_check:
                number = request.body.decode().removeprefix("number=")
                text = f"meep-launch-proof-v1 {request.host} {number}".encode()
                proof = hmac.new(bytes.fromhex(self.key), text, hashlib.sha256).hexdigest()
                yield loopback.reply("200 OK", proof, "Content-Type: text/plain; charset=utf-8",
                                     "Access-Control-Allow-Origin: null")
                return
            if request.body == f"token={self.token}".encode():
                self.is_open = True
                say("signed-in")
                yield loopback.reply("200 OK", f'<a href="{self.session}">Meep</a>',
                                     f"Set-Cookie: meep_session={self.cookie}; Path={self.session}")
                return
        if request.target in pages and self.cookie in request.header("cookie"):
            name, text = pages[request.target]
            say("page", name=name)
            yield loopback.reply("200 OK", text)
            return
        yield loopback.reply("403 Forbidden", "refused")


def remove_once_signed_in(meep, file):
    while file.exists():
        time.sleep(0.05)
        if meep.is_open:
            try:
                file.unlink()
            except OSError:
                pass


def main():
    meep = StandInMeep()
    host = f"127.{secrets.randbelow(200) + 20}.{secrets.randbelow(200)}.7"
    with tempfile.TemporaryDirectory(prefix="meep-kit-test-") as folder:
        with loopback.LoopbackServer(meep.answer, host) as server:
            file = Path(folder, f"meep-launch-{secrets.token_hex(32)}.html")
            file.write_text(meep.launch_page(server.address), encoding="utf-8")
            threading.Thread(target=remove_once_signed_in, args=(meep, file), daemon=True).start()
            say("opened", file=str(file))
            for line in sys.stdin:
                if line.strip() == "stop":
                    break


if __name__ == "__main__":
    main()
