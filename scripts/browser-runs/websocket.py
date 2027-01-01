"""The client side of a WebSocket (RFC 6455) for text messages, as the browsers' control ports need it."""
import base64
import json
import os
import socket
import struct
from urllib.parse import urlsplit

from loopback import require_loopback

TEXT, CLOSE, PING, PONG = 0x1, 0x8, 0x9, 0xA


class ControlError(Exception):
    """The browser did not take a command, or its control port is gone."""


class WebSocket:
    def __init__(self, url, timeout=20):
        parts = urlsplit(url)
        require_loopback(parts.hostname)
        self._socket = socket.create_connection((parts.hostname, parts.port), timeout)
        self._received = b""
        key = base64.b64encode(os.urandom(16)).decode()
        self._socket.sendall(
            f"GET {parts.path} HTTP/1.1\r\nHost: {parts.netloc}\r\nUpgrade: websocket\r\n"
            f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n\r\n".encode())
        while b"\r\n\r\n" not in self._received:
            self._receive_more()
        head, self._received = self._received.split(b"\r\n\r\n", 1)
        if b" 101 " not in head.split(b"\r\n")[0]:
            raise ControlError("the browser refused the control connection")

    def close(self):
        self._socket.close()

    def send(self, text):
        self._send_frame(TEXT, text.encode())

    def receive(self):
        """The next whole text message."""
        message = b""
        while True:
            is_last, kind, payload = self._read_frame()
            if kind == PING:
                self._send_frame(PONG, payload)
            elif kind == CLOSE:
                raise ControlError("the browser closed the control connection")
            elif kind != PONG:
                message += payload
                if is_last:
                    return message.decode()

    def _send_frame(self, kind, payload):
        length = len(payload)
        if length < 126:
            size = struct.pack("!B", 0x80 | length)
        elif length < 65536:
            size = struct.pack("!BH", 0x80 | 126, length)
        else:
            size = struct.pack("!BQ", 0x80 | 127, length)
        mask = os.urandom(4)
        masked = bytes(byte ^ mask[i % 4] for i, byte in enumerate(payload))
        self._socket.sendall(bytes([0x80 | kind]) + size + mask + masked)

    def _read_frame(self):
        first, second = self._take(2)
        length = second & 0x7F
        if length == 126:
            length, = struct.unpack("!H", self._take(2))
        elif length == 127:
            length, = struct.unpack("!Q", self._take(8))
        return bool(first & 0x80), first & 0x0F, self._take(length)

    def _take(self, count):
        while len(self._received) < count:
            self._receive_more()
        taken, self._received = self._received[:count], self._received[count:]
        return taken

    def _receive_more(self):
        try:
            piece = self._socket.recv(65536)
        except OSError as error:
            raise ControlError("no answer on the control connection") from error
        if not piece:
            raise ControlError("the control connection ended")
        self._received += piece


class JsonChannel:
    """Numbered commands and their answers, as both CDP and WebDriver BiDi send them."""

    def __init__(self, url):
        self._socket = WebSocket(url)
        self._number = 0

    def close(self):
        self._socket.close()

    def call(self, method, params=None, **extra):
        self._number += 1
        command = {"id": self._number, "method": method, "params": params or {}, **extra}
        self._socket.send(json.dumps(command))
        while True:
            answer = json.loads(self._socket.receive())
            if answer.get("id") == self._number:
                if "error" in answer:
                    raise ControlError(f"{method}: {answer.get('message') or answer['error']}")
                return answer.get("result", {})
