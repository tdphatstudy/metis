"""Experimental capacity through the real broker, sandbox and terminal.

METIS_TEST_BINARY selects an immutable debug/release snapshot. Memory is measured
across its process tree as proportional set size (the VmRSS sampler of
tests/memory.py double-counts a forked child's shared pages and made this gate
flaky); this does not
establish the standard-mode release memory contract for expanded mode.
"""
import json
import tempfile
import threading
import pathlib
import tomllib
import fcntl
import termios
import struct
import signal
import select
import subprocess
import os
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from process_memory import pss as rss
from startup import BINARY, STRICT, Session, configure

# A distro run points METIS_TEST_BINARY at a launcher script that re-enters a userspace image.
# The worker admission probe launches the worker itself in a host sandbox, so it needs the ELF the
# launcher runs (the same release artifact), not the launcher.
WORKER_BINARY = BINARY.resolve()
if WORKER_BINARY.read_bytes()[:2] == b'#!':
    WORKER_BINARY = (pathlib.Path(__file__).resolve().parents[1] / 'dist/metis').resolve()


def script(size, result):
    # Quotes force JSON escaping: this valid 10.8 MB program also crosses the
    # old worker-frame ceiling. The observable DOM mutation proves execution.
    tail = b'*/document.getElementById("result").textContent="' + result + b'";'
    if result == b'Expanded large script executed':
        tail += b'''let clicks=0;document.getElementById("advance").addEventListener("click",()=>document.getElementById("result").textContent="Expanded click "+(++clicks));'''
    return b'/*' + b'"' * (size - len(tail) - 2) + tail


LARGE = script(10_800_000, b'Expanded large script executed')
SECOND = script(14_000_000, b'OVERBUDGET SCRIPT RAN')
SMALL = script(200, b'Safe recovery executed')


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        mime = 'text/html; charset=utf-8'
        body = b'<p id="result">Original capacity document</p><button id="advance">Advance</button>'
        paths = {
            '/fetch-limit': b"""<script>
                async function size(path) {
                    try { return (await (await fetch(path)).arrayBuffer()).byteLength; }
                    catch (error) { if (error instanceof TypeError) return 'blocked'; throw error; }
                }
                (async()=>{
                    const large=await size('/bytes-large');
                    const edge=await size('/bytes-edge');
                    const excessive=await size('/bytes-over');
                    const other='//localhost:'+location.port;
                    const cors=await size(other+'/bytes-large');
                    const control=await size(other+'/bytes-small');
                    const small=await size('/bytes-small');
                    document.getElementById('result').textContent=
                        'Fetch limits '+[large,edge,excessive,cors,control,small].join(' ');
                })();
            </script>""",
            '/large': b'<script src="/large.js"></script>',
            '/aggregate': b'<script src="/large.js"></script><script src="/second.js"></script>',
            '/bad-integrity': b'<script src="/large.js" integrity="sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="></script><script src="/second.js"></script>',
            '/truncated': b'<script src="/partial.js"></script><script src="/second.js"></script>',
            '/unknown-length': b'<script src="/unknown-length.js"></script><script src="/small.js"></script>',
            '/decoded': b'<script src="/decoded.js"></script><script src="/small.js"></script>',
            '/timeout': b'<script src="/slow.js"></script><script src="/small.js"></script>',
            '/wire-escaped': b'<script src="/escaped.js"></script>',
            '/loop': b'<script>while(true){}</script>',
            '/large-loop': b'<script>/*' + b'x' * 270_000 + b'*/while(true){}</script>',
            '/recovery': b'<script src="/small.js"></script>',
        }
        if self.path in ('/large-document', '/oversize-document'):
            size = 2_700_000 if self.path == '/large-document' else 4_000_001
            body = (b'<h1>Start of the ' + (b'large' if size < 4_000_000 else b'oversize') + b' document</h1>'
                    b'<script id="payload" type="application/json">"' + b'x' * size + b'"</script>'
                    b'<p id="result">Large document static fallback</p><button id="go">Check payload</button>'
                    b'<script>const check=()=>{if(document.getElementById("payload").text.length>2700000)'
                    b'document.getElementById("result").textContent="Large document data retained";};'
                    b'check();document.getElementById("go").onclick=()=>{check();document.title="Retained verified";};</script>')
        if self.path == '/large-loop':
            # A distinct marker prevents the prior loop's fallback from satisfying this wait.
            body = b'<p>Large application loop fallback</p>'
        body += paths.get(self.path, b'')
        if self.path.startswith('/bytes-'):
            mime = 'application/octet-stream'
            body = b'x' * {'/bytes-large': 1_048_577, '/bytes-edge': 4_194_304,
                           '/bytes-over': 4_194_305, '/bytes-small': 17}[self.path]
        if self.path.endswith('.js'):
            mime = 'application/javascript; charset=utf-8'
            body = {'/large.js': LARGE, '/second.js': SECOND, '/partial.js': LARGE,
                    '/small.js': SMALL, '/slow.js': SMALL}.get(self.path, b'')
            if self.path == '/escaped.js':
                body = b'\x01' * 7_000_000
            if self.path == '/unknown-length.js':
                body = b'/*' + b'x' * 24_000_001 + b'*/'
            if self.path == '/decoded.js':
                mime = 'application/javascript; charset=windows-1252'
                body = b'/*' + b'\xe9' * 12_100_000 + b'*/'
        self.send_response(200)
        if self.path.startswith('/bytes-'):
            self.send_header('Access-Control-Allow-Origin', '*')
        self.send_header('Content-Type', mime)
        if self.path != '/unknown-length.js':
            self.send_header('Content-Length', str(len(body) + (100 if self.path == '/partial.js' else 0)))
        self.end_headers()
        if self.path == '/slow.js':
            time.sleep(11)
        try:
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def log_message(self, *_):
        pass


def worker_mode_admission():
    def call(process, index, limits):
        request = {'version':1, 'html':'<p>Mode admission fixture</p>', 'width':80, 'javascript':False,
                   'resources':{}, 'base_url':'https://fixture.invalid/', 'csp':[], 'limits':limits}
        process.stdin.write((json.dumps({'id':index,'payload':{'command':'render','request':request}})+'\n').encode()); process.stdin.flush()
        encoded=b''; end=time.monotonic()+6
        while not encoded.endswith(b'\n'):
            assert time.monotonic()<end, 'worker mode admission stalled'
            if select.select([process.stdout],[],[],.05)[0]:
                data=os.read(process.stdout.fileno(),65536)
                assert data, 'worker exited during mode admission'
                encoded+=data; assert len(encoded)<=8_000_000
        result=json.loads(encoded); assert result['id']==index
        return result
    expanded={'mode':'expanded','resource_bytes':16_000_000,'javascript_memory_mb':64,
              'javascript_timeout_ms':2000,'worker_memory_mb':384,'worker_timeout_ms':10_000}
    for mode,memory in [('standard',192),('expanded',192),('expanded',384)]:
        args=['bwrap','--unshare-all','--die-with-parent','--new-session','--clearenv','--ro-bind','/usr','/usr']
        for directory in ['/lib','/lib64']:
            if pathlib.Path(directory).exists():args+=['--ro-bind',directory,directory]
        args+=['--proc','/proc','--dev','/dev','--tmpfs','/tmp','--ro-bind',str(WORKER_BINARY),'/metis',
               '--','/metis','--worker','--worker-resource-mode',mode,'--worker-memory-mb',str(memory)]
        process=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        try:
            result=call(process,1,expanded)
            if mode=='expanded' and memory==384:
                assert result['error'] is None and 'Mode admission fixture' in result['page']['lines'],result
            else:
                assert result['error'] and result['prevented'] and result['page'] is None,result
                # A refused JSON upgrade cannot poison the next permitted request.
                allowed={} if mode=='standard' else {'mode':'expanded','worker_memory_mb':192}
                assert call(process,2,allowed)['error'] is None
        finally:
            process.kill();process.wait(timeout=5)


def saved_profile_mode(base):
    with tempfile.TemporaryDirectory(prefix='metis-capacity-preset-') as data:
        configure(data, 'saved', STRICT)
        session=Session(data)
        try:
            session.wait_for('Create profile');session.send(b'saved\r');session.wait_for('Welcome to Metis')
            session.send(('\x0c'+base+'/recovery\r').encode());session.wait_for('Safe recovery executed')
            session.send(b's');session.wait_for('Resource preset: standard')
            session.send(b'\x1b[B'*7+b'\r');session.wait_for('Resource preset saved; reopen this profile to apply')
            settings=tomllib.loads(pathlib.Path(data,'config/metis/profiles/saved/config.toml').read_text())
            assert settings['limits']['mode']=='expanded' and settings['limits']['javascript_memory_mb']==192,settings
            session.send(b'\x1b');session.wait_for('Safe recovery executed')
            session.send(b'q');assert session.wait_exit()==0
        finally:session.close()
        # Opening the same profile without a CLI override applies its saved mode.
        session=Session(data)
        try:
            session.wait_for('saved');session.send(b'\r');session.wait_for('Welcome to Metis')
            session.wait_for('· Expanded ›')
            session.send(('\x0c'+base+'/large\r').encode());session.wait_for('Expanded large script executed')
            session.send(b's');session.wait_for('Resource preset: expanded')
            session.send(b'\x1b[B'*7+b'\r');session.wait_for('Resource preset saved; reopen this profile to apply')
            settings=tomllib.loads(pathlib.Path(data,'config/metis/profiles/saved/config.toml').read_text())
            assert settings['limits'].get('mode','standard')=='standard' and settings['limits']['resource_bytes']==2_000_000,settings
            session.send(b'\x1b');session.wait_for('Expanded large script executed')
            session.send(b'q');assert session.wait_exit()==0
        finally:session.close()
        session=Session(data)
        try:
            session.wait_for('saved');session.send(b'\r');session.wait_for('Welcome to Metis')
            session.send(('\x0c'+base+'/large\r').encode());session.wait_for('Original capacity document')
            session.send(b'\x1b[19~');session.wait_for('Page diagnostics');session.wait_for('Resource mode: standard')
            session.wait_for('Resource exceeds byte limit')
            session.send(b'\x1b');session.wait_until(lambda:'Page diagnostics' not in session.screen_text())
            session.send(b'q');assert session.wait_exit()==0
        finally:session.close()


def main():
    worker_mode_admission()
    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    server.requests = []
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{server.server_port}'
    report = {'large_script_bytes': len(LARGE), 'expanded_page_bytes': 4_000_000, 'expanded_resource_bytes': 24_000_000, 'modes': []}
    try:
        for mode in ['standard', 'expanded']:
            with tempfile.TemporaryDirectory(prefix='metis-capacity-') as data:
                configure(data, 'capacity', STRICT)
                session = Session(data, extra_args=['--resource-mode', mode])
                samples = []
                stop = threading.Event()

                def monitor():
                    while not stop.is_set():
                        samples.append(rss(session.process.pid))
                        stop.wait(.01)

                thread = threading.Thread(target=monitor)
                thread.start()
                try:
                    session.wait_for('Create profile')
                    session.send(b'capacity\r')
                    session.wait_for('Welcome to Metis')

                    def navigate(path, expected):
                        address = base + path
                        session.send(('\x0c' + address + '\r').encode())
                        # A partial PTY frame can update the address before the
                        # loading indicator. Wait for the page in the same frame
                        # under one timeout. The loop timing assertions stay independent.
                        def ready():
                            lines = session.screen_lines()
                            return (address in lines[1] and 'Ctrl+L address' in lines[1]
                                    and 'Loading…' not in lines[29]
                                    and expected in session.screen_text())

                        session.wait_until(ready, timeout=45, label=f'{address} showing {expected}')
                        assert 'OVERBUDGET SCRIPT RAN' not in session.screen_text()

                    def diagnostic(text):
                        session.send(b'\x1b[19~')
                        session.wait_for('Page diagnostics')
                        messages = text if isinstance(text, tuple) else (text,)
                        session.wait_until(lambda: any(message in session.screen_text() for message in messages), label=' / '.join(messages))
                        session.send(b'\x1b')
                        session.wait_until(lambda: 'Page diagnostics' not in session.screen_text(), label='diagnostics closed')

                    navigate('/fetch-limit', 'Fetch limits ' +
                             ('1048577 4194304' if mode == 'expanded' else 'blocked blocked') +
                             ' blocked blocked 17 17')
                    navigate('/large', 'Expanded large script executed' if mode == 'expanded' else 'Original capacity document')
                    if mode == 'standard':
                        diagnostic('Resource exceeds byte limit')
                    else:
                        session.send(b'\r'); session.wait_for('Expanded click 1')
                        fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack('HHHH', 30, 80, 0, 0))
                        session.process.send_signal(signal.SIGWINCH)
                        session.send(b'\r'); session.wait_for('Expanded click 2')
                        fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack('HHHH', 30, 110, 0, 0))
                        session.process.send_signal(signal.SIGWINCH)
                        session.send(b'\r'); session.wait_for('Expanded click 3')
                        assert server.requests.count('/large.js') == 2, server.requests
                        session.send(b's'); session.wait_for('Settings')
                        # 'Settings saved' is a transient status line that a late page-load
                        # status can overwrite, so wait for the persisted file itself.
                        config_path = pathlib.Path(data, 'config/metis/profiles/capacity/config.toml')
                        session.send(b'\x1b[B\x1b[B\r')
                        session.wait_until(lambda: config_path.exists() and tomllib.loads(config_path.read_text()).get('limits', {}).get('resource_bytes') == 2_000_000, label='saved standard preset')
                        config = tomllib.loads(config_path.read_text())
                        assert config['limits'].get('mode', 'standard') == 'standard' and config['limits']['resource_bytes'] == 2_000_000, config
                        session.send(b'\x1b'); session.wait_for('Expanded click 3')
                        navigate('/aggregate', 'Expanded large script executed')
                        diagnostic('Resource exceeds byte limit')
                        for path, warning in [('/bad-integrity', 'Resource integrity mismatch'),
                                              ('/truncated', 'Request failed')]:
                            navigate(path, 'Original capacity document')
                            diagnostic(warning)
                        for path, warning in [('/unknown-length', 'Resource exceeds byte limit'),
                                              ('/decoded', 'Decoded resource exceeds byte limit')]:
                            before = len(server.requests)
                            navigate(path, 'Original capacity document')
                            diagnostic(warning)
                            # Downloads run concurrently, so small.js may be requested; the ordered
                            # budget pass must still reject it, which the unchanged original document
                            # (small.js would replace it) verifies above.
                            # Late sub-resources of the previous page may still arrive first, so
                            # require the page itself before its own script instead of index zero.
                            fresh = server.requests[before:]
                            assert path in fresh, fresh
                            assert path + '.js' not in fresh[:fresh.index(path)], fresh
                        timeout_start = time.monotonic()
                        navigate('/timeout', 'Safe recovery executed')
                        assert 9 <= time.monotonic() - timeout_start < 20, 'resource request escaped its configured timeout'
                        diagnostic(('Request timed out', 'Request failed'))
                        navigate('/wire-escaped', 'Unable to load page')
                        session.wait_for('serialized frame limit')
                        started = time.monotonic()
                        navigate('/loop', 'Original capacity document')
                        assert 3.5 <= time.monotonic() - started < 10, 'startup escaped its bounded allowance'
                        diagnostic('JavaScript failed')
                        # This must cross the initial IPC deadline in a real Bubblewrap
                        # process tree and still let the JS interrupt return the HTML.
                        started = time.monotonic()
                        navigate('/large-loop', 'Large application loop fallback')
                        elapsed = time.monotonic() - started
                        assert 14 <= elapsed < 31, f'large script escaped its CPU or wall ceiling ({elapsed:.2f}s)'
                        diagnostic('JavaScript failed')
                    if mode == 'standard':
                        navigate('/large-document', 'Start of the large document')
                        assert 'Check payload' not in session.screen_text(), 'the page was not cut'
                        diagnostic('Document exceeds byte limit (2000000 bytes; mode: standard)')
                    else:
                        navigate('/large-document', 'Large document data retained')
                        session.send(b'\r'); session.wait_for('Retained verified')
                        navigate('/oversize-document', 'Start of the oversize document')
                        diagnostic('Document exceeds byte limit (4000000 bytes; mode: expanded)')
                    navigate('/recovery', 'Safe recovery executed')
                    session.send(b'q')
                    assert session.wait_exit() == 0
                    report['modes'].append({'mode': mode,
                                            'peak_total_rss_kib': max(value for value, _ in samples),
                                            'max_live_workers': max(value for _, value in samples)})
                    assert report['modes'][-1]['max_live_workers'] == 1, report
                    assert report['modes'][-1]['peak_total_rss_kib'] <= 250 * 1024, report
                finally:
                    stop.set()
                    thread.join()
                    session.close()
        saved_profile_mode(base)
        print(json.dumps(report, indent=2))
        print('PASS: oversized documents cut in both modes, expanded 2.7 MB HTML and 10.8 MB escaped script execution, aggregate/unknown-length/decoded/truncated/SRI/timeout limits, saved presets/session isolation and recovery')
    finally:
        server.shutdown()
        server.server_close()


if __name__ == '__main__':
    main()
