"""What a program said on standard error before it ended, in a form that a public log may hold."""
import getpass
import os
import platform
import re
import tempfile
from pathlib import Path
from urllib.parse import unquote

LINES = 10
LONGEST_LINE = 300
# Only the end of what was said is read.
MOST_BYTES = 64 * 1024

# Where a path or a web address begins. The rest of the line goes with it: a folder's name can have spaces,
# so nothing tells where the path ends.
PATH_START = re.compile(r"(?<![\w>])/\S")
NETWORK_ADDRESS = re.compile(r"\b\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?")
# Meep's tokens, keys and address paths are 32 or 64 such digits. The other two are for any other secret. A
# diagnostic code without a digit, such as E-LAUNCH-FOLDER-NOT-JUDGED, stays.
SECRET = re.compile(r"[0-9A-Fa-f]{16,}|(?=[\w+/=-]*\d)[\w+/=-]{24,}|[\w+/=-]{40,}")

# What Windows gives as the exit code of a program that it ended or could not load (ntstatus.h).
WINDOWS_ENDS = {
    0xC0000005: "access violation",
    0xC00000FD: "stack overflow",
    0xC0000135: "a DLL was not found",
    0xC0000139: "a DLL lacks a function",
    0xC0000142: "a DLL did not start",
    0xC0000409: "the program stopped itself",
}


def personal_names():
    """The names of this account and this computer."""
    names = {platform.node(), Path.home().name}
    try:
        names.add(getpass.getuser())
    except (OSError, KeyError, ImportError):
        pass  # The account has no name.
    return [name for name in names if name]


def public(line, places=None):
    """One line without paths, addresses, secrets and names. `places` gives folders of the run that may be
    named, each with the word that stands for it."""
    # A web address may write any character as %41.
    line = re.sub(r"[\x00-\x1f\x7f]", " ", unquote(line)).replace("\\", "/")
    for place, word in sorted((places or {}).items(), key=lambda known: -len(str(known[0]))):
        line = re.sub(re.escape(str(place).replace("\\", "/")) + r"(?![\w.-])", f"<{word}>", line,
                      flags=re.I if os.name == "nt" else 0)
    if path := PATH_START.search(line):
        line = line[:path.start()] + "<path>"
    for name in personal_names():
        line = re.sub(rf"(?<![^\W_]){re.escape(name)}(?![^\W_])", "<name>", line, flags=re.I)
    line = SECRET.sub("<hidden>", NETWORK_ADDRESS.sub("<address>", line))
    return line.encode("ascii", "replace").decode()[:LONGEST_LINE].rstrip()


def places_of(program):
    """The program itself and its folder, also where a link leads to."""
    if not program:
        return {}
    given, real = Path(program), Path(os.path.realpath(program))
    return {given: "program", real: "program", given.parent: "program folder", real.parent: "program folder"}


def exit_text(code):
    """An exit code as `subprocess` gives it, in words."""
    if code is None:
        return "still running"
    if code < 0:
        return f"ended by signal {-code}"
    if code >= 0x80000000:
        return f"exit code 0x{code:08X}" + (f", {WINDOWS_ENDS[code]}" if code in WINDOWS_ENDS else "")
    return f"exit code {code}"


class StandardError:
    """A file that a program gets as its standard error. It has no name that anybody else could open."""

    def __init__(self):
        self.file = tempfile.TemporaryFile()

    def close(self):
        self.file.close()

    def last_lines(self, places=None):
        """The last lines that say something, each `public`."""
        start = max(0, self.file.seek(0, os.SEEK_END) - MOST_BYTES)
        self.file.seek(start)
        lines = self.file.read().decode("utf-8", "replace").splitlines()
        if start:
            del lines[0]  # It may begin inside a path, which then does not look like one.
        return [public(line, places) for line in lines if line.strip()][-LINES:]

    def report(self, what, code, places=None):
        """`what` happened, the exit code, and the last lines below it."""
        said = self.last_lines(places)
        head = f"{what} ({exit_text(code)}); its standard error" + (":" if said else " is empty")
        return "\n".join([head, *(f"  | {line}" for line in said)])
