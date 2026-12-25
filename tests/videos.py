"""Real video codecs through broker, namespace, native TUI and media policy."""
import os,pathlib,re,select,tempfile,threading,time,fcntl,termios,struct,signal
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from startup import Session,BINARY, blocks
from process_memory import rss
ROOT=pathlib.Path(__file__).resolve().parent/'fixtures/media'
WEBM=(ROOT/'fixture.webm').read_bytes();MP4=(ROOT/'fixture.mp4').read_bytes()
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        assert self.headers.get('User-Agent','').startswith('Metis/') and self.headers.get('Accept-Language')=='en-US',dict(self.headers)
        self.server.requests.append((self.path,self.headers.get('Cookie','')))
        if self.path=='/forbidden':self.server.forbidden+=1
        if self.path=='/redirect-video':
            self.send_response(302);self.send_header('Location',f'http://localhost:{self.server.server_port}/fixture.webm');self.end_headers();return
        if self.path in ['/fixture.webm','/fixture.mp4','/slow.webm','/long.webm','/smooth.webm','/bad','/huge','/unknown-huge','/manifest']:
            if self.path=='/slow.webm':time.sleep(.6)
            mime='video/mp4'if self.path.endswith('.mp4')else'video/webm'
            body=MP4 if self.path.endswith('.mp4')else WEBM
            if self.path=='/long.webm':body=(ROOT/'long.webm').read_bytes()
            if self.path=='/smooth.webm':body=(ROOT/'smooth.webm').read_bytes()
            if self.path=='/bad':body=b'not a video'
            if self.path=='/manifest':body=f'#EXTM3U\n#EXTINF:1,\nhttp://127.0.0.1:{self.server.server_port}/forbidden\n'.encode()
            self.send_response(200);self.send_header('Content-Type',mime)
            if self.path!='/unknown-huge':self.send_header('Content-Length',str(16*1024*1024+1 if self.path=='/huge'else len(body)))
            self.end_headers()
            try:
                if self.path=='/huge':return
                if self.path=='/unknown-huge':
                    for _ in range(257):self.wfile.write(b'x'*65536)
                else:self.wfile.write(body)
            except (BrokenPipeError,ConnectionResetError):pass
            return
        body="<title>Video fixture</title><h1>Video fixture</h1><button id=increment>Increment</button><p id=count>Count 0</p><video id='runtime-video' title='Embedded WebM'></video><video title='Source MP4'><source id='runtime-source' type='video/mp4'></video><video src='/bad' title='Bad video'></video><video src='/slow.webm' title='Slow video'></video><script>document.getElementById('runtime-video').src='/fixture.webm';document.getElementById('runtime-source').src='/fixture.mp4';let n=0;document.getElementById('increment').addEventListener('click',()=>document.getElementById('count').textContent='Count '+(++n))</script>"
        policy=None
        if self.path=='/blocked':policy="media-src 'none'"
        if self.path=='/sandbox':policy="sandbox allow-scripts;media-src *"
        if self.path=='/redirect-policy':body="<h1>Redirect video fixture</h1><video src='/redirect-video'></video>";policy="media-src 'self'"
        if self.path=='/dynamic-policy':body+="<script>let meta=document.createElement('meta');meta.setAttribute('http-equiv','Content-Security-Policy');meta.setAttribute('content',\"media-src 'none'\");document.head.appendChild(meta);</script>"
        self.send_response(200);self.send_header('Content-Type','text/html; charset=utf-8');self.send_header('Set-Cookie','video_profile=one; HttpOnly; SameSite=Strict; Path=/')
        if policy:self.send_header('Content-Security-Policy',policy)
        self.end_headers();self.wfile.write(body.encode())
    def log_message(self,*_):pass
def drain(s,seconds):
    # Joined once at the end: adding each piece to all the output so far copied so much that the
    # test read slower than Metis draws, and measured itself.
    end=time.monotonic()+seconds;chunks=[]
    while time.monotonic()<end:
        if select.select([s.master],[],[],.02)[0]:chunks.append(os.read(s.master,65536))
    s.output+=b''.join(chunks);s.screen_bytes+=b''.join(chunks)

def frame(s):
    match=re.search(r'Frame (\d+)/(\d+)',s.screen_text());return int(match[1])if match else 0

def pictures(stream):
    """The Kitty pictures the terminal holds after this output, and the most it held at once.

    A reading can stop inside a picture, before the delete of the one it replaces, so
    "sent" and "freed" may then differ by two. Following the deletes in order does not care.
    """
    held=set();most=0
    for action,number in re.findall(rb'\x1b_Ga=(T,f=100|d,d=I),i=(\d+),',stream):
        if action.startswith(b'T'):held.add(number);most=max(most,len(held))
        else:held.discard(number)
    return held,most

def enter(s,base,path):
    s.send(('\x0c'+base+path+'\r').encode())

def boot(data,term='xterm-direct',no_color=False):
    s=Session(data,term=term,no_color=no_color);s.wait_for('Create profile');s.send(b'video\r');s.wait_for('Welcome to Metis');return s
server=ThreadingHTTPServer(('127.0.0.1',0),Handler);server.requests=[];server.forbidden=0
threading.Thread(target=server.serve_forever,daemon=True).start();base=f'http://127.0.0.1:{server.server_port}'
try:
    for term,no_color in [('xterm-direct',False),('vt100',False),('xterm-direct',True),('linux',False)]:
        with tempfile.TemporaryDirectory(prefix='metis-video-')as data:
            s=boot(data,term,no_color);peak=[0];stop=threading.Event()
            def sample():
                while not stop.wait(.005):peak[0]=max(peak[0],rss(s.process.pid)[0])
            monitor=threading.Thread(target=sample,daemon=True);monitor.start()
            try:
                for kind in (['webm','mp4']if term=='xterm-direct'and not no_color else ['webm']):
                    enter(s,base,'/fixture.'+kind);s.wait_for('Video preview · Playing',timeout=20);s.send(b' ');s.wait_for('Paused')
                    frozen=frame(s);pixels=s.screen_lines()[6:28];drain(s,.35);assert frame(s)==frozen,'paused video advanced'
                    s.send(b' ');s.wait_until(lambda:frame(s)>=min(frozen+8,30),label='video frame advancement')
                    if term!='xterm-direct'or no_color:assert s.screen_lines()[6:28]!=pixels,'ASCII raster did not change with frame'
                    if term=='xterm-direct'and not no_color:assert b'38;2;'in s.output and b'48;2;'in s.output,'moving raster color updates missing'
                    else:assert b'38;2;'not in s.screen_bytes
                    if term=='vt100'or no_color:assert not blocks(s.screen_text())
                    s.send(b' ');s.wait_until(lambda:'Paused'in s.screen_text()or'Ended'in s.screen_text(),label='pause/end')
                    s.send(b'\x1b[C');s.wait_for('Ended');s.send(b' ');s.wait_for('Playing');s.send(b' ');s.wait_for('Paused');s.send(b'\x1b[H');s.wait_for('Frame 1/30')
                # Validated samples resize in the native widget without another fetch/decode.
                before=len(server.requests);fcntl.ioctl(s.master,termios.TIOCSWINSZ,struct.pack('HHHH',30,70,0,0));os.kill(s.process.pid,signal.SIGWINCH)
                if term=='xterm-direct'and not no_color:s.wait_until(lambda:0<max(blocks(line)for line in s.screen_lines())<=70,label='scaled video raster')
                drain(s,.15);assert len(server.requests)==before
                fcntl.ioctl(s.master,termios.TIOCSWINSZ,struct.pack('HHHH',30,110,0,0));os.kill(s.process.pid,signal.SIGWINCH)
                enter(s,base,'/');s.wait_for('Count 0');s.send(b'\r');s.wait_for('Count 1');s.send(b'v');s.wait_for('Videos in this page');s.wait_for('Source MP4')
                for index in range(2):
                    if index:s.send(b'\x1b[B')
                    s.send(b'\r');s.wait_for('Video preview · Playing',timeout=20);s.send(b'\x1b');s.wait_for('Videos in this page')
                s.send(b'\x1b[B\r');s.wait_for('Video preview failed:')
                s.send(b'\x1b');s.wait_for('Count 1');s.send(b'\r');s.wait_for('Count 2')
                if term=='xterm-direct'and not no_color:
                    # A closed loading preview must never reopen when its response arrives.
                    s.send(b'v');s.wait_for('Videos in this page');s.send(b'\x1b[B'*3+b'\r');s.wait_for('Loading video');s.send(b'\x1b');s.wait_for('Videos in this page');drain(s,1);assert 'Video preview ·'not in s.screen_text()
                    s.send(b'\x1b');s.wait_for('Count 2');s.send(b'\r');s.wait_for('Count 3')
                    # The same film in its place in the page: Enter starts, Space holds, Esc ends it.
                    s.send(b'\t\r');s.wait_for('· Space ·',timeout=20);s.wait_until(lambda:sum(blocks(line)for line in s.screen_lines())>100,label='film in the page');s.wait_for('Count 3')
                    s.send(b' ');s.wait_for('⏸');drain(s,.2);still=s.screen_lines();drain(s,.3);assert s.screen_lines()==still,'paused film moved'
                    s.send(b'\x1b');s.wait_for('Video stopped');s.wait_for('▶ [2] Embedded WebM');s.wait_until(lambda:not blocks(s.screen_text()),label='film gone')
                    # Leaving the page while it loads drops it.
                    s.send(b'\t\t\t\r');s.wait_for('Loading…');enter(s,base,'/');s.wait_for('Count 0');drain(s,.9);assert '· Space ·'not in s.screen_text();s.send(b'\r');s.wait_for('Count 1')
                    for path in ['/blocked','/dynamic-policy','/sandbox']:
                        start=len(server.requests);enter(s,base,path);s.wait_loaded(base+path);s.wait_until(lambda:any(p==path for p,_ in server.requests[start:]),30,path);before=len(server.requests);s.send(b'v');s.wait_for('Videos in this page');s.send(b'\r');s.wait_for('Video preview failed: Video blocked by document policy');assert len(server.requests)==before;s.send(b'\x1b');s.wait_for('Count 0')
                    enter(s,base,'/redirect-policy');s.wait_for('Redirect video fixture');before=len(server.requests);s.send(b'v');s.wait_for('Videos in this page');s.send(b'\r');s.wait_for('Video preview failed:');assert [p for p,_ in server.requests[before:]]==['/redirect-video'];s.send(b'\x1b');s.wait_for('Redirect video fixture')
                    enter(s,base,'/long.webm');s.wait_for('Frame 1/450',timeout=20);s.send(b' ');s.wait_for('Paused');s.send(b'\x1b[C'*6);s.wait_for('Ended');s.wait_for('30.0/30.0s')
                    for path in ['/bad','/manifest','/huge','/unknown-huge']:
                        enter(s,base,path);s.wait_for('Unable to load page',timeout=20)
                        if 'huge'in path:s.wait_for('Video exceeds 16 MiB preview limit')
                    assert not server.forbidden,'decoder fetched manifest URLs'
                    enter(s,base,'/slow.webm');s.wait_for('Loading…');enter(s,base,'/');s.wait_for('Count 0');s.send(b'\r');s.wait_for('Count 1')
                    enter(s,base,'/fixture.webm');s.wait_for('Video preview · Playing',timeout=20);s.send(b'D');s.wait_for('Downloads');s.wait_for('Completed');assert pathlib.Path(data,'metis/video/downloads/fixture.webm').read_bytes()==WEBM
                assert peak[0]<250*1024,peak[0]
                s.send(b'\x1b');drain(s,.1);s.send(b'\x1b[14~');s.wait_for('History —');assert 'Video preview ·'not in s.screen_text()
                s.send(b'\x1b[14~');s.wait_until(lambda:'History —'not in s.screen_text(),label='history overlay closed');s.send(b'q');assert s.wait_exit()==0
            finally:stop.set();monitor.join(timeout=1);s.close()
            print(f'PASS: {term} NO_COLOR={no_color}: moving video raster, pause/seek/restart, resize, embedded codecs/VM, failure recovery; peak RSS {peak[0]} KiB',flush=True)
    # Real pixels: every new picture replaces the last one, and pausing sends none.
    for kind,start,size in [('sixel',b'\x1bP0;1;0q',re.compile(rb'q"1;1;(\d+);(\d+)#')),('kitty',b'\x1b_Ga=T,f=100',re.compile(rb'c=(\d+),r=(\d+),'))]:
        os.environ['METIS_GRAPHICS']=kind
        with tempfile.TemporaryDirectory(prefix='metis-video-pixels-')as data:
            s=boot(data);peak=0
            try:
                enter(s,base,'/smooth.webm');s.wait_for('Video preview · Playing',timeout=20);begin=s.screen_bytes.count(start);clock=time.monotonic()
                while time.monotonic()-clock<3:drain(s,.5);peak=max(peak,rss(s.process.pid)[0])
                rate=(s.screen_bytes.count(start)-begin)/3
                # Unoptimized builds encode Sixel at about a quarter of the speed of the video.
                assert rate>=(3 if kind=='sixel'else 10),f'{kind}: {rate:.1f} pictures per second'
                assert len(set(size.findall(s.screen_bytes)))==1 and not blocks(s.screen_text())
                if kind=='sixel':assert b'\x1b[2J'not in s.screen_bytes[s.screen_bytes.index(start):],'the screen was wiped between pictures'
                # One picture is replaced by the next: the new one goes up before the old one is freed.
                else:held,most=pictures(s.screen_bytes);assert most==2,f'old pictures pile up in the terminal: {most} held at once'
                s.send(b' ');s.wait_for('Paused');drain(s,.3);begin=s.screen_bytes.count(start);drain(s,.5);assert s.screen_bytes.count(start)==begin
                if kind=='kitty':held,most=pictures(s.screen_bytes);assert(len(held),most)==(1,2),f'old pictures pile up in the terminal: {len(held)} held when paused, {most} at once, stream ends {s.screen_bytes[-80:]!r}'
                assert peak<250*1024,peak
                s.send(b'q');assert s.wait_exit()==0
            finally:s.close();os.environ.pop('METIS_GRAPHICS')
        print(f'PASS: {kind}: {rate:.1f} pictures per second in the terminal, peak RSS {peak} KiB',flush=True)
    # Optional dependency and sandbox startup failures must never execute unsandboxed.
    for variable,value,message in [('METIS_VIDEO_RUNTIME',None,'Video preview needs FFmpeg'),('PATH',None,'Cannot start sandboxed video decoder')]:
        with tempfile.TemporaryDirectory(prefix='metis-video-missing-')as empty,tempfile.TemporaryDirectory(prefix='metis-video-failure-')as data:
            with BINARY.open('rb')as binary:is_wrapper=binary.read(2)==b'#!'
            if variable=='PATH'and is_wrapper:variable='METIS_TEST_INNER_PATH'
            previous=os.environ.get(variable);os.environ[variable]=empty;s=None
            try:
                s=boot(data);enter(s,base,'/fixture.webm');s.wait_for(message,timeout=20);s.send(b'q');assert s.process.wait(timeout=5)==0
            finally:
                if s:s.close()
                if previous is None:os.environ.pop(variable,None)
                else:os.environ[variable]=previous
    assert any(path=='/fixture.mp4'and'video_profile=one'in cookies for path,cookies in server.requests),'embedded media did not use broker cookie context'
    print('PASS: media CSP/meta/redirects, byte/manifest bounds, download, broker cookies, missing runtime and fail-closed sandbox')
finally:server.shutdown();server.server_close()
