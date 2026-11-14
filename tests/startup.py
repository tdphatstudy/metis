"""PTY smoke test. Run after cargo build: python3 tests/startup.py."""
import errno
import fcntl
import os
import pathlib
import pty
import re
import select
import struct
import subprocess
import tempfile
import termios
import time
import unicodedata

BINARY = pathlib.Path(os.environ.get("METIS_TEST_BINARY",str(pathlib.Path(__file__).resolve().parents[1] / "target/debug/metis")))

def terminal_clusters(text):
    """Clusters used by these fixtures: combining marks, emoji joins/modifiers and flags."""
    cluster=''
    for char in text:
        extends=unicodedata.category(char).startswith('M')or char in ('\ufe0f','\ufe0e','\u200d')or 0x1f3fb<=ord(char)<=0x1f3ff
        flag_pair=len(cluster)==1 and 0x1f1e6<=ord(cluster)<=0x1f1ff and 0x1f1e6<=ord(char)<=0x1f1ff
        if cluster and (extends or cluster.endswith('\u200d')or flag_pair):cluster+=char
        else:
            if cluster:yield cluster
            cluster=char
    if cluster:yield cluster

def terminal_width(cluster):
    if any(0x1f1e6<=ord(c)<=0x1f1ff for c in cluster)or'\u200d'in cluster or'\ufe0f'in cluster:return 2
    return max((2 if unicodedata.east_asian_width(c)in('W','F')else 1 for c in cluster if not unicodedata.category(c).startswith('M')),default=0)

class Session:
    def __init__(self, data, term="xterm-256color", no_color=False):
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 110, 0, 0))
        env={**os.environ,"XDG_DATA_HOME":data,"XDG_CONFIG_HOME":str(pathlib.Path(data)/"config"),"TERM":term}
        env.pop("COLORTERM",None)
        env.pop("NO_COLOR",None)
        if no_color:env["NO_COLOR"]="1"
        self.process=subprocess.Popen([str(BINARY)],stdin=slave,stdout=slave,stderr=slave,env=env)
        os.close(slave)
        self.output = b""
        self.screen_bytes = b""

    def wait_for(self, text, timeout=10):
        self.wait_until(lambda: text in self.screen_text(), timeout, text)

    def wait_until(self, predicate, timeout=10, label="screen state"):
        end = time.monotonic() + timeout
        while not predicate():
            if time.monotonic() > end:
                raise AssertionError(f"Missing {label!r}: {self.screen_text()!r}")
            if select.select([self.master], [], [], 0.1)[0]:
                try:
                    chunk = os.read(self.master, 65536)
                except OSError as e:
                    if e.errno == errno.EIO:
                        raise AssertionError(f"Unexpected exit: {self.output!r}") from e
                    raise
                assert chunk, self.output
                self.output += chunk
                self.screen_bytes += chunk

    def wait_loaded(self, address, timeout=30):
        self.wait_until(lambda: address in self.screen_lines()[2] and "Ctrl+L address" in self.screen_lines()[1] and "Loading…" not in self.screen_lines()[29], timeout, "loaded " + address)

    def screen_lines(self):
        rows = [[" "] * 110 for _ in range(30)]
        y = x = 0
        for token in re.split(r"(\x1b\[[0-?]*[ -/]*[@-~])", self.screen_bytes.decode(errors="replace")):
            if token.startswith("\x1b["):
                command = token[-1]
                fields = token[2:-1]
                if command=="h" and fields=="?1049":
                    rows=[[" "]*110 for _ in range(30)];y=x=0
                elif command in ("H", "f"):
                    args = fields.split(";")
                    y = max(0, min(29, int(args[0] or 1) - 1))
                    x = max(0, min(109, int(args[1] or 1) - 1)) if len(args) > 1 else 0
                elif command == "J" and fields in ("2", "3"):
                    rows = [[" "] * 110 for _ in range(30)]
                elif command == "K":
                    mode=int(fields or 0)
                    start=0 if mode in (1,2)else x
                    end=110 if mode in (0,2)else x+1
                    rows[y][start:end]=[" "]*(end-start)
                elif command == "J" and fields in ("", "0"):
                    rows[y][x:]=[" "]*(110-x)
                    for following in range(y+1,30):rows[following]=[" "]*110
                continue
            for char in terminal_clusters(token):
                if char == "\n": y = min(29, y + 1)
                elif char == "\r": x = 0
                elif char >= " " and x < 110:
                    if terminal_width(char)==0:
                        previous=max(0,x-1)
                        if not rows[y][previous] and previous:previous-=1
                        rows[y][previous]+=char
                        continue
                    # Overwriting either half of a wide cell clears its old partner.
                    if rows[y][x]=='':
                        if x:rows[y][x-1]=' '
                    if x+1<110 and rows[y][x+1]=='':rows[y][x+1]=' '
                    rows[y][x] = char
                    width=terminal_width(char)
                    if width==2 and x+1<110:rows[y][x+1]=''
                    x += width
        return ["".join(row) for row in rows]

    def screen_text(self):
        return re.sub(r"\s+", " ", "\n".join(self.screen_lines()))

    def send(self, keys):
        self.output = b""
        os.write(self.master, keys)

    def close(self):
        if self.process.poll() is None:
            self.process.terminate()
        self.process.wait(timeout=5)
        os.close(self.master)

if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="metis-startup-") as data:
        first = Session(data)
        second = None
        try:
            first.wait_for("Create profile")
            first.send(b"work\r")
            first.wait_for("Welcome to Metis")
            assert pathlib.Path(data, "metis/work/browser.sqlite").exists()
            first.send(b"\x03")
            assert first.process.wait(timeout=5) == 0
            first.close()
            first = Session(data)
            first.wait_for("work")
            first.send(b"\r")
            first.wait_for("Welcome to Metis")
            second = Session(data)
            second.wait_for("work")
            second.send(b"\r")
            second.wait_for("already in use")
            second.send(b"n")
            second.wait_for("Create profile")
            second.send(b"personal\r")
            second.wait_for("Welcome to Metis")
            second.send(b"\x03")
            assert second.process.wait(timeout=5) == 0
            first.send(b"\x03")
            assert first.process.wait(timeout=5) == 0
        finally:
            first.close()
            if second:
                second.close()
    print("PASS: first launch, creation, reopen, profile lock, second profile, clean exit")
