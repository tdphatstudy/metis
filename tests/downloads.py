"""Real download UI: attachment navigation, streaming/cancel, cookies, safe files, failures and restart."""
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from urllib.parse import quote
import pathlib,sqlite3,tempfile,threading,time
from startup import Session
from process_memory import rss
DATA=b'Metis binary download\x00\xff\n'*4096
NAME='Tiếng Việt.txt'
HINT='Nội dung.txt'
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        assert self.headers.get('User-Agent','').startswith('Metis/') and self.headers.get('Accept-Language')=='en-US',dict(self.headers)
        if self.path=='/sandbox':
            self.send_response(200);self.send_header('Content-Type','text/html');self.send_header('Content-Security-Policy','sandbox allow-same-origin');self.end_headers();self.wfile.write(b"<title>Sandbox fixture</title><h1>Sandbox fixture</h1><a href='/file' download='blocked.txt'>Blocked HTML download</a><a href='/file'>Blocked attachment</a>");return
        if self.path in ('/','/other'):
            page=("<title>Download fixture</title><h1>Download fixture</h1><a href='/file'>Get file</a><button id='counter'>Increment</button><p id='count'>Count 0</p><a href='/text' download='Nội dung.txt'>Save text</a><a id='blocked' href='/forbidden' download='blocked.txt'>Blocked download</a><p id='feedback'></p><form method='post' action='/post'><input type='hidden' name='csrf' value='token'><button>Download post</button></form><script>document.getElementById('blocked').addEventListener('click',e=>{e.preventDefault();document.getElementById('feedback').textContent='Download prevented';});let count=0;document.getElementById('counter').addEventListener('click',()=>document.getElementById('count').textContent='Count '+(++count));</script>" if self.path=='/'else "<title>Other page</title><h1>Other page remains responsive</h1><a href='/file'>Manual file</a><a href='/too-large'>Large</a>").encode()
            self.send_response(200);self.send_header('Content-Type','text/html');self.send_header('Set-Cookie','download_profile=one; HttpOnly; SameSite=Strict; Path=/');self.end_headers();self.wfile.write(page);return
        self.server.requests.append((self.path,self.headers.get('Cookie','')))
        if self.path=='/missing':self.send_response(404);self.end_headers();return
        self.send_response(200);self.send_header('Content-Type','application/octet-stream')
        filename=NAME if self.path=='/file'else ('../../outside.txt' if self.path=='/traversal'else self.path[1:]+'.bin')
        if self.path!='/text':self.send_header('Content-Disposition',"attachment; filename=download.bin; filename*=UTF-8''"+quote(filename,safe=''))
        total=101*1024*1024 if self.path=='/too-large'else 8*1024*1024 if self.path=='/slow'else len(DATA)
        if self.path!='/unknown-size':self.send_header('Content-Length',str(total))
        self.end_headers()
        try:
            if self.path=='/too-large':return
            if self.path=='/slow':
                for _ in range(total//16384):self.wfile.write(b'x'*16384);self.wfile.flush();time.sleep(.025)
            elif self.path=='/unknown-size':
                block=b'x'*65536
                for _ in range(102*16):self.wfile.write(block)
            elif self.path=='/broken':self.wfile.write(DATA[:100]);self.wfile.flush()
            else:self.wfile.write(DATA)
        except (BrokenPipeError,ConnectionResetError):pass
    def do_POST(self):
        assert self.headers.get('User-Agent','').startswith('Metis/') and self.headers.get('Accept-Language')=='en-US',dict(self.headers)
        self.server.posts+=1
        assert self.path=='/post'and self.rfile.read(int(self.headers.get('Content-Length',0)))==b'csrf=token'
        self.send_response(200);self.send_header('Content-Type','application/octet-stream');self.send_header('Content-Disposition','attachment; filename=post.bin');self.send_header('Content-Length',str(len(DATA)));self.end_headers();self.wfile.write(DATA)
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler);server.requests=[];server.posts=0
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with tempfile.TemporaryDirectory(prefix='metis-downloads-')as data:
        root=pathlib.Path(data,'metis/work');folder=root/'downloads'
        base=f'http://127.0.0.1:{server.server_port}'
        session=Session(data)
        def latest():
            with sqlite3.connect(root/'browser.sqlite')as db:
                return db.execute('SELECT id,name,state,received,path,error FROM downloads ORDER BY id DESC LIMIT 1').fetchone()
        def job(state,name=None):
            session.wait_until(lambda: (row:=latest())is not None and row[2]==state and (name is None or row[1]==name)and state in session.screen_text(),timeout=20,label=state+' '+str(name))
            return latest()
        def visit(path):
            session.send(('\x0c'+base+path+'\r').encode())
        def close_downloads(expected):
            session.send(b'\x1b')
            # Tab titles remain visible inside this modal; wait for the actual
            # mode transition before another key can combine with Escape.
            session.wait_until(lambda:'Downloads ·'not in session.screen_text(),label='downloads closed')
            session.wait_for(expected)
        try:
            session.wait_for('Create profile');session.send(b'work\r');session.wait_for('Welcome to Metis')
            session.send((base+'/\r').encode());session.wait_for('Download fixture')
            session.send(b'\r');session.wait_for('Downloads ·');row=job('Completed',NAME)
            assert pathlib.Path(row[4]).read_bytes()==DATA
            assert (folder/NAME).stat().st_mode&0o777==0o600
            assert server.requests[-1][0]=='/file'and 'download_profile=one'in server.requests[-1][1]
            close_downloads('Download fixture')
            session.send(b'\t\r');session.wait_for('Count 1')  # same document VM survives attachment
            session.send(b'\t\r');session.wait_for('Downloads ·');row=job('Completed',HINT)
            assert pathlib.Path(row[4]).read_bytes()==DATA
            close_downloads('Download fixture');session.send(b'\t\r');session.wait_for('Download prevented')
            assert not any(path=='/forbidden'for path,_ in server.requests)
            session.send(b'f');session.wait_for('Form');session.send(b'\r');session.wait_for('Downloads ·');row=job('Completed','post.bin')
            assert pathlib.Path(row[4]).read_bytes()==DATA and server.posts==1
            close_downloads('Download fixture')
            visit('/slow');session.wait_for('Downloads ·');job('Downloading','slow.bin')
            close_downloads('Download fixture')
            session.wait_until(lambda: latest()[3]>0,label='partial transfer before Expanded')
            received=latest()[3]
            session.send(b'E')
            session.wait_for('Finish or cancel downloads in F7')
            session.wait_until(lambda: latest()[3]>received,label='download continues after refused restart')
            assert latest()[2]=='Downloading'
            visit('/other');session.wait_for('Other page remains responsive',timeout=5)
            session.send(b'\x1b[18~');session.wait_for('Downloads ·');session.send(b'c');job('Cancelled','slow.bin')
            assert not list(folder.glob('*.part'))and not list(folder.glob('.metis-download-*.part'))
            close_downloads('Other page remains responsive');session.send(b'd');session.wait_for('Downloads ·');row=job('Completed',NAME)
            assert pathlib.Path(row[4]).name=='1-'+NAME and pathlib.Path(row[4]).read_bytes()==DATA
            assert (folder/NAME).read_bytes()==DATA
            close_downloads('Other page remains responsive');visit('/traversal');session.wait_for('Downloads ·');row=job('Completed','outside.txt')
            assert pathlib.Path(row[4])==folder/'outside.txt'and not pathlib.Path(data,'outside.txt').exists()
            close_downloads('Other page remains responsive');visit('/too-large');session.wait_for('Downloads ·');row=job('Failed','too-large')
            assert '100 MiB'in row[5]and not(folder/'too-large.bin').exists()
            close_downloads('Other page remains responsive');visit('/broken');session.wait_for('Downloads ·');job('Failed','broken.bin')
            assert not(folder/'broken.bin').exists()and not list(folder.glob('.metis-download-*.part'))
            close_downloads('Other page remains responsive')
            baseline=rss(session.process.pid)[0];samples=[];stop=threading.Event()
            def monitor():
                while not stop.is_set():samples.append(rss(session.process.pid)[0]);stop.wait(.01)
            sampler=threading.Thread(target=monitor);sampler.start()
            try:
                visit('/unknown-size');session.wait_for('Downloads ·');row=job('Failed','unknown-size.bin')
                assert 'quota'in row[5]and not(folder/'unknown-size.bin').exists()
            finally:stop.set();sampler.join()
            assert max(samples,default=baseline)-baseline<32*1024,('download buffered the entire response',baseline,max(samples))
            assert not list(folder.glob('.metis-download-*.part'))
            close_downloads('Other page remains responsive')
            quota=folder/'quota-fixture';quota.touch()
            with quota.open('wb')as file:file.truncate(512*1024*1024)
            try:
                session.send(b'd');session.wait_for('Downloads ·');row=job('Failed',NAME);assert 'quota'in row[5]
            finally:quota.unlink()
            close_downloads('Other page remains responsive')
            outside=pathlib.Path(data,'outside-private');outside.write_bytes(b'original private data')
            trap=folder/f'.metis-download-{latest()[0]+1}.part';trap.symlink_to(outside)
            try:
                session.send(b'd');session.wait_for('Downloads ·');row=job('Failed',NAME)
                assert outside.read_bytes()==b'original private data'and trap.is_symlink()
            finally:trap.unlink()
            close_downloads('Other page remains responsive');visit('/sandbox');session.wait_for('Sandbox fixture')
            previous_id=latest()[0];requests=len(server.requests)
            session.send(b'\r');session.wait_for('Downloads blocked by page sandbox policy')
            assert latest()[0]==previous_id and len(server.requests)==requests
            session.send(b'\t\r');session.wait_for('Unable to load page');session.wait_for('Downloads blocked by page sandbox policy')
            assert latest()[0]==previous_id
            visit('/file');session.wait_for('Downloads ·');job('Completed',NAME) # explicit browser address is a user action
            session.send(b'\x03');assert session.process.wait(timeout=5)==0
        finally:session.close()
        session=Session(data)
        try:
            session.wait_for('Profiles');session.send(b'\r');session.wait_for('Welcome to Metis')
            session.send(b'\x1b[18~');session.wait_for('Downloads ·');session.wait_for(NAME);session.wait_for('Completed')
            close_downloads('Welcome to Metis')
            session.send((base+'/slow\r').encode());session.wait_for('Downloads ·');job('Downloading','slow.bin')
            session.wait_until(lambda: latest()[3]>0,label='persisted partial progress')
            session.process.terminate();session.process.wait(timeout=5)
        finally:session.close()
        session=Session(data)
        try:
            session.wait_for('Profiles');session.send(b'\r');session.wait_for('Welcome to Metis')
            session.send(b'\x1b[18~');session.wait_for('Downloads ·');job('Interrupted','slow.bin')
            assert not list(folder.glob('.metis-download-*.part'))and not(folder/'slow.bin').exists()
            session.send(b'\x03');assert session.process.wait(timeout=5)==0
        finally:session.close()
finally:server.shutdown();server.server_close()
print('PASS: attachment/POST/HTML-download handling, VM retention, preventDefault, cookie context, refused Expanded restart during transfer, responsive cancel, Unicode names, no overwrite/symlink/traversal, streamed size/quota bounds, low RSS, truncation and restart recovery')
