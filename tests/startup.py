"""PTY smoke test. Run after cargo build: python3 tests/startup.py."""
import errno
import codecs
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

CSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")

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
        # Replay only new bytes. Replaying the full RGB video transcript on every
        # observation made the observer itself block the PTY writer and lose deadlines.
        data=self.screen_bytes
        st=getattr(self,'_screen_state',None)
        if st is not None and data is st['bytes']:return [''.join(row)for row in st['rows']]
        if st is None or not data.startswith(st['bytes']):
            st={'bytes':b'','rows':[[' ']*110 for _ in range(30)],'x':0,'y':0,'escape':'','decoder':codecs.getincrementaldecoder('utf-8')('replace'),'last':None}
            self._screen_state=st
        if data is st['bytes']:return [''.join(row)for row in st['rows']]
        text=st['escape']+st['decoder'].decode(data[len(st['bytes']):],final=False)
        st['bytes']=data;st['escape']=''
        rows=st['rows'];x=st['x'];y=st['y'];last=st['last']
        def write(cluster):
            nonlocal x,y,last
            if cluster=='\r\n':y=min(29,y+1);x=0;last=None;return
            if cluster=='\n':y=min(29,y+1);last=None;return
            if cluster=='\r':x=0;last=None;return
            if cluster<' ':return
            previous=rows[last[0]][last[1]]if last else ''
            flag=lambda c:len(c)==1 and 0x1f1e6<=ord(c)<=0x1f1ff
            joins=previous and (previous.endswith('\u200d')or cluster.startswith('\u200d')or unicodedata.category(cluster[0]).startswith('M')or 0x1f3fb<=ord(cluster[0])<=0x1f3ff or flag(previous)and flag(cluster[0]))
            if joins:
                if flag(previous)and len(cluster)>1:
                    write(cluster[0]);write(cluster[1:]);return
                py,px=last;old=terminal_width(previous);combined=previous+cluster
                rows[py][px]=combined;new=terminal_width(combined)
                if new==2 and px+1<110:rows[py][px+1]=''
                x+=new-old;return
            if terminal_width(cluster)==0:
                px=max(0,min(109,x-1))
                if rows[y][px]=='':px=max(0,px-1)
                rows[y][px]+=cluster;return
            if x>=110:return
            if rows[y][x]=='':
                if x:rows[y][x-1]=' '
            if x+1<110 and rows[y][x+1]=='':rows[y][x+1]=' '
            rows[y][x]=cluster;width=terminal_width(cluster);last=(y,x)
            if width==2 and x+1<110:rows[y][x+1]=''
            x+=width
        position=0
        while position<len(text):
            if text[position]!='\x1b':
                end=text.find('\x1b',position)
                if end<0:end=len(text)
                for cluster in terminal_clusters(text[position:end]):write(cluster)
                position=end;continue
            if position+1==len(text):st['escape']=text[position:];break
            if text[position+1]!='[':position+=1;continue
            match=CSI.match(text,position)
            if not match:st['escape']=text[position:];break
            token=match[0];position+=len(token);command=token[-1];fields=token[2:-1]
            if command=='h'and fields=='?1049':rows=[[' ']*110 for _ in range(30)];y=x=0;last=None
            elif command in ('H','f'):
                args=fields.split(';');y=max(0,min(29,int(args[0]or 1)-1));x=max(0,min(109,int(args[1]or 1)-1))if len(args)>1 else 0;last=None
            elif command=='J'and fields in ('2','3'):rows=[[' ']*110 for _ in range(30)];last=None
            elif command=='K':
                mode=int(fields or 0);start=0 if mode in (1,2)else x;end=110 if mode in (0,2)else x+1
                rows[y][start:end]=[' ']*(end-start);last=None
            elif command=='J'and fields in ('','0'):
                rows[y][x:]=[' ']*(110-x)
                for following in range(y+1,30):rows[following]=[' ']*110
                last=None
        st.update(rows=rows,x=x,y=y,last=last)
        return [''.join(row)for row in rows]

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
