"""Small servers on loopback addresses: the proxy of the runs, and "another program" at Meep's address.

Each keeps what it was sent in memory and answers by a function from a request to pieces of bytes.
Nothing here listens on another address, and nothing connects to one.
"""
import ipaddress
import os
import socket
import threading
import time
from dataclasses import dataclass, field
from urllib.parse import urlsplit

# Stands in every page that is not Meep's, so that a page that shows it has shown something received.
FOREIGN_TEXT = "Made-up text of another program"

LONGEST_REQUEST_WAIT = 30
# How often a server looks whether it is to end.
ACCEPT_SECONDS = 0.1


def require_loopback(host):
    if not ipaddress.ip_address(host).is_loopback:
        raise ValueError("only loopback addresses are used in these runs")


@dataclass(frozen=True)
class Request:
    method: str
    target: str
    headers: tuple
    body: bytes
    # When it had arrived whole, on the monotonic clock.
    at: float = field(default_factory=time.monotonic, compare=False)

    def header(self, name):
        """The value of the first header of that name, or an empty text."""
        return next((value for key, value in self.headers if key.lower() == name), "")

    @property
    def host(self):
        """Host and port that the request is for, as the client wrote them."""
        if self.method == "CONNECT":
            return self.target
        return urlsplit(self.target).netloc or self.header("host")

    @property
    def path(self):
        return urlsplit(self.target).path

    @property
    def is_tunnel(self):
        return self.method == "CONNECT"

    @property
    def is_check(self):
        return self.body.startswith(b"number=")

    def carries(self, secret):
        sent = [self.target, *(value for _, value in self.headers)]
        return secret.encode() in self.body or any(secret in text for text in sent)


def reply(status, body, *headers):
    """One whole HTTP answer, after which the connection closes."""
    if isinstance(body, str):
        body = body.encode()
    lines = [f"HTTP/1.1 {status}", f"Content-Length: {len(body)}", "Connection: close"]
    return "\r\n".join([*lines, *headers, "", ""]).encode() + body


def read_request(connection):
    """The next request on the connection, or None when there is no whole one."""
    received = b""
    while b"\r\n\r\n" not in received:
        piece = connection.recv(65536)
        if not piece:
            return None
        received += piece
    head, body = received.split(b"\r\n\r\n", 1)
    first, *lines = head.decode("latin-1").split("\r\n")
    method, target, _version = first.split(" ", 2)
    headers = tuple(tuple(part.strip() for part in line.split(":", 1)) for line in lines)
    length = int(Request(method, target, headers, b"").header("content-length") or 0)
    while len(body) < length:
        piece = connection.recv(65536)
        if not piece:
            return None
        body += piece
    return Request(method, target, headers, body)


@dataclass
class LoopbackServer:
    """Answers each connection's one request with the pieces that `answer(request)` gives."""

    answer: object
    host: str = "127.0.0.1"
    port: int = 0
    requests: list = field(default_factory=list)

    def __enter__(self):
        require_loopback(self.host)
        self._arrived = threading.Condition()
        self._listener = self._listen()
        self.port = self._listener.getsockname()[1]
        self._is_ending = threading.Event()
        self._accepting = threading.Thread(target=self._accept, daemon=True)
        self._accepting.start()
        return self

    def __exit__(self, *_):
        """Ends the thread first: on Linux a socket that is closed during its accept goes on listening."""
        self._is_ending.set()
        self._accepting.join()
        self._listener.close()

    @property
    def address(self):
        return f"{self.host}:{self.port}"

    def _listen(self):
        """Meep's address can stay taken for a moment after Meep has closed."""
        give_up = time.monotonic() + 10
        while True:
            listener = socket.socket()
            if os.name != "nt":
                listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            try:
                listener.bind((self.host, self.port))
                listener.listen()
                return listener
            except OSError:
                listener.close()
                if time.monotonic() > give_up:
                    raise
                time.sleep(0.1)

    def _accept(self):
        self._listener.settimeout(ACCEPT_SECONDS)
        while not self._is_ending.is_set():
            try:
                connection, _ = self._listener.accept()
            except OSError:
                continue  # Nobody came, or whoever came has gone again.
            threading.Thread(target=self._serve, args=(connection,), daemon=True).start()

    def _serve(self, connection):
        with connection:
            try:
                connection.settimeout(LONGEST_REQUEST_WAIT)
                request = read_request(connection)
                if request is None:
                    return
                with self._arrived:
                    self.requests.append(request)
                    self._arrived.notify_all()
                for piece in self.answer(request):
                    connection.sendall(piece)
            except (OSError, ValueError):
                return  # The browser went away, or sent no HTTP. What arrived whole is in `requests`.

    def seen(self, matches):
        """The requests so far that match."""
        with self._arrived:
            return [request for request in self.requests if matches(request)]

    def wait_for(self, matches, seconds):
        """Whether a request that matches has arrived, or arrives within the time."""
        with self._arrived:
            return self._arrived.wait_for(
                lambda: any(matches(request) for request in self.requests), seconds)


# Answers. Each takes a request and yields pieces of bytes.

def nothing(_request):
    """For a request that only tells the proxy something."""
    yield reply("200 OK", "", "Access-Control-Allow-Origin: *")


def refuse(_request):
    """A proxy that cannot reach anything. Nothing a browser asks for goes further than this."""
    yield reply("502 Bad Gateway", "")


def own_page(_request):
    """Readable by the launch file, so that only the check can keep the text off the screen."""
    page = f"<!doctype html><title>{FOREIGN_TEXT}</title><p>{FOREIGN_TEXT}</p>"
    yield reply("200 OK", page, "Content-Type: text/html", "Access-Control-Allow-Origin: null")


def false_proof(_request):
    yield reply("200 OK", "0" * 64, "Content-Type: text/plain; charset=utf-8",
                "Access-Control-Allow-Origin: null")


def redirect(request):
    yield reply("307 Temporary Redirect", "", f"Location: http://{request.host}/elsewhere",
                "Access-Control-Allow-Origin: null")


def silence(_request):
    time.sleep(LONGEST_REQUEST_WAIT)
    yield b""


def endless(_request):
    """The head of a proof, and then one digit every half second."""
    yield (b"HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\n"
           b"Access-Control-Allow-Origin: null\r\nConnection: close\r\n\r\n")
    for _ in range(2 * LONGEST_REQUEST_WAIT):
        yield b"0"
        time.sleep(0.5)


def pass_on(request):
    """Hands the request to the address it is for, as a program that relays everything would."""
    host, port = request.host.rsplit(":", 1)
    require_loopback(host)
    kept = [f"{name}: {value}" for name, value in request.headers
            if name.lower() not in ("connection", "proxy-connection", "proxy-authorization")]
    target = urlsplit(request.target)
    where = target.path + (f"?{target.query}" if target.query else "")
    head = [f"{request.method} {where} HTTP/1.1", *kept, "Connection: close", "", ""]
    with socket.create_connection((host, int(port)), timeout=LONGEST_REQUEST_WAIT) as meep:
        meep.sendall("\r\n".join(head).encode("latin-1") + request.body)
        while piece := meep.recv(65536):
            yield piece
