"""PTY smoke test. Run after cargo build: python3 tests/startup.py."""
import errno
import base64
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

def configure(data, profile, text):
    """Settings a profile starts with."""
    config = pathlib.Path(data, f'config/metis/profiles/{profile}/config.toml')
    config.parent.mkdir(parents=True)
    config.write_text(text)

# A page too large for Standard then stays in Standard instead of getting the larger budget.
STRICT = 'auto_expand = false\n'

# What a picture without real pixels is made of: two colours per cell in one of these shapes.
BLOCKS = '▘▀▌▛▚▜▙'


def blocks(text):
    return sum(text.count(shape) for shape in BLOCKS)


class Session:
    def __init__(self, data, term="xterm-256color", no_color=False, extra_args=None, *, command=None):
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 110, 0, 0))
        env={**os.environ,"XDG_DATA_HOME":data,"XDG_CONFIG_HOME":str(pathlib.Path(data)/"config"),"TERM":term}
        env.pop("COLORTERM",None)
        env.pop("WT_SESSION",None)
        env.pop("NO_COLOR",None)
        if no_color:env["NO_COLOR"]="1"
        self.process=subprocess.Popen([*(command or [str(BINARY)]), *(extra_args or [])],stdin=slave,stdout=slave,stderr=slave,env=env)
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
        self.wait_until(lambda: address in self.screen_lines()[1] and "Ctrl+L address" in self.screen_lines()[1] and "Loading…" not in self.screen_lines()[29], timeout, "loaded " + address)

    def clipboard(self, timeout=10):
        """The text of the OSC 52 copy made since the last send().

        Wait for its bytes, not for a status line that an earlier copy may have
        left on screen.
        """
        start = b'\x1b]52;c;'
        self.wait_until(lambda: b'\x07' in self.output.partition(start)[2], timeout, 'clipboard sequence')
        return base64.b64decode(self.output.partition(start)[2].partition(b'\x07')[0], validate=True).decode()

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
        position=0;saved=(x,y)
        while position<len(text):
            if text[position]!='\x1b':
                end=text.find('\x1b',position)
                if end<0:end=len(text)
                for cluster in terminal_clusters(text[position:end]):write(cluster)
                position=end;continue
            if position+1==len(text):st['escape']=text[position:];break
            if text[position+1]==']':
                # An operating system command (window title, clipboard) draws nothing.
                bell=text.find('\x07',position);string=text.find('\x1b\\',position)
                ends=[(bell,1)]if string<0 else[(string,2)]if bell<0 else[(bell,1)if bell<string else(string,2)]
                if bell<0 and string<0:st['escape']=text[position:];break
                position=ends[0][0]+ends[0][1];continue
            if text[position+1]in'_P':
                # A picture (Kitty graphics or Sixel) changes no character.
                end=text.find('\x1b\\',position+2)
                if end<0:st['escape']=text[position:];break
                position=end+2;continue
            if text[position+1]=='7':saved=(x,y);position+=2;continue
            if text[position+1]=='8':x,y=saved;last=None;position+=2;continue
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

    def wait_exit(self, timeout=5):
        """Drain the PTY while awaiting exit, including a final large raster frame."""
        end = time.monotonic() + timeout
        while self.process.poll() is None:
            if time.monotonic() >= end:
                raise AssertionError('Process did not exit: ' + self.screen_text())
            if select.select([self.master], [], [], .05)[0]:
                try:
                    chunk = os.read(self.master, 65536)
                except OSError as error:
                    if error.errno != errno.EIO:
                        raise
                    return self.process.wait(timeout=max(.01, end-time.monotonic()))
                self.output += chunk
                self.screen_bytes += chunk
        return self.process.returncode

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

    # Keep the shared observer unchanged; every narrow-screen assertion uses only
    # the real visible viewport, never stale cells outside a resized PTY.
    import signal
    def visible(session, width, height):
        return '\n'.join(line[:width] for line in session.screen_lines()[:height])
    def resize(session, width, height):
        fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack('HHHH', height, width, 0, 0))
        session.process.send_signal(signal.SIGWINCH)
    def wait_visible(session, width, height, text):
        session.wait_until(lambda:text in visible(session,width,height), label=f'{width}x{height} visible {text}')

    previews=pathlib.Path(__file__).resolve().parents[1]/'.validation-cache/tui-previews'
    previews.mkdir(parents=True,exist_ok=True)
    for terminal,no_color in [('xterm-direct',False),('vt100',False),('xterm-direct',True),('linux',False)]:
        with tempfile.TemporaryDirectory(prefix='metis-startup-small-')as data:
            session=Session(data,term=terminal,no_color=no_color)
            try:
                session.wait_for('Create profile')
                legacy=terminal in ('vt100','linux')
                if legacy:assert '██'.encode()not in session.screen_bytes
                resize(session,38,12)
                compact='M E T I S' if legacy else '◆ M E T I S'
                session.wait_until(lambda:session.screen_lines()[0][:38].strip()==compact,label='compact picker frame')
                wait_visible(session,38,12,'Profiles')
                wait_visible(session,38,12,'Create profile')
                long_name='start-'+('a'*45)+'-tail'
                session.send(long_name.encode())
                wait_visible(session,38,12,'-tail')
                assert 'start-'not in visible(session,38,12),'input tail did not follow cursor'
                (previews/f'picker-{terminal}-{no_color}-38x12.txt').write_text(visible(session,38,12))
                resize(session,24,8)
                session.wait_until(lambda:session.screen_lines()[0][:24].startswith('METIS / Create profile'),label='minimal picker frame')
                wait_visible(session,24,8,'Name:')
                wait_visible(session,24,8,'-tail')
                assert 'start-'not in visible(session,24,8)
                session.send(b'/\r')
                wait_visible(session,24,8,'Use 1')
                assert not pathlib.Path(data,'metis',long_name).exists()
                session.send(b'\x7f\r')
                wait_visible(session,24,8,'Welcome to Metis')
                wait_visible(session,24,8,'URL / search, then Enter')
                assert pathlib.Path(data,'metis',long_name,'browser.sqlite').exists()
                (previews/f'home-{terminal}-{no_color}-24x8.txt').write_text(visible(session,24,8))
                resize(session,110,30)
                wait_visible(session,110,30,'Type a website or search query,')
                resize(session,24,8)
                wait_visible(session,24,8,'Welcome to Metis')
                wait_visible(session,24,8,'URL / search, then Enter')
                session.send(b'\x03')
                assert session.process.wait(timeout=5)==0
                attrs=termios.tcgetattr(session.master)
                assert attrs[3]&termios.ECHO and attrs[3]&termios.ICANON,'terminal mode was not restored'
                if no_color or terminal=='vt100':
                    color_codes=set(range(30,38))|set(range(40,48))|set(range(90,98))|set(range(100,108))|{38,48}
                    for fields in re.findall(rb'\x1b\[([0-9;]*)m',session.screen_bytes):
                        assert not color_codes.intersection(int(part or 0)for part in fields.split(b';')),('monochrome emitted color',fields)
            finally:session.close()

    with tempfile.TemporaryDirectory(prefix='metis-startup-list-')as data:
        for index in range(30):pathlib.Path(data,'metis',f'p{index:02}').mkdir(parents=True)
        session=Session(data)
        try:
            session.wait_for('Profiles')
            resize(session,38,12)
            session.wait_until(lambda:session.screen_lines()[0][:38].strip()=='◆ M E T I S',label='compact profile list')
            wait_visible(session,38,12,'> p00')
            capacity=len(re.findall(r'[> ] (p\d\d)',visible(session,38,12)))
            assert capacity>=1
            session.send(b'\x1b[6~')
            wait_visible(session,38,12,f'> p{capacity:02}')
            session.send(b'\x1b[F')
            wait_visible(session,38,12,'> + Create profile')
            session.send(b'\x1b[H')
            wait_visible(session,38,12,'> p00')
            session.send(b'\r')
            wait_visible(session,38,12,'Welcome to Metis')
            assert pathlib.Path(data,'metis/p00/browser.sqlite').exists()
            session.send(b'\x03');assert session.process.wait(timeout=5)==0
        finally:session.close()
    print('PASS: responsive 38x12/24x8 picker/create/home, long-name tail, invalid-name recovery, profile-list paging, ASCII/NO_COLOR and restored terminal mode')
