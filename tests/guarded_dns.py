"""End-to-end DNS boundary check using an isolated hosts file and a local PTY.

The broker sees a public-looking .test name for the user-requested document.
Its mapping changes between two loopback servers before the first response.
A second .test name exercises the cross-origin path.
No external DNS, production overrides or privileged changes are necessary.
"""
import os
from pathlib import Path
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import startup


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append((self.server.server_address[0], self.path))
        if self.server.hosts is not None:
            # Change the existing inode because it is mounted into this broker.
            self.server.hosts.write_text('127.0.0.1 localhost page.example.test assets.example.test\n')
        kind = 'text/html'
        if self.path == '/':
            body = b"""<!doctype html><title>Network policy</title>
                <link rel="stylesheet" href="/theme.css">
                <script src="/library.js"></script>
                <p id="result">Pending DNS check</p>
                <script>
                const result=document.getElementById('result');
                async function read(url,options) {
                    try { await fetch(url,options); return 'ok'; }
                    catch (error) { return 'denied'; }
                }
                Promise.all([
                    read('/data'),
                    read('/anonymous',{credentials:'omit'}),
                    read('http://assets.example.test:PORT/remote'),
                    read('http://page.example.test:PORT/rebound'),
                    import('/module.js').then(()=>'ok',()=> 'denied')
                ]).then(all=>{
                    result.textContent='Requests '+all.join(' ')+' script '+(globalThis.library||'denied');
                });
                </script>""".replace(b'PORT', str(self.server.server_port).encode())
        elif self.path == '/theme.css':
            body, kind = b'p{font-weight:bold}', 'text/css'
        elif self.path.endswith('.js'):
            body, kind = b"globalThis.library='ok';", 'application/javascript'
        else:
            body, kind = b'OK', 'text/plain'
        self.send_response(200)
        self.send_header('Cache-Control', 'no-store')
        self.send_header('Access-Control-Allow-Origin', '*')
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def test_page(server, directory):
    hosts = directory / 'hosts'
    hosts.write_text('127.0.0.1 localhost assets.example.test\n127.0.0.2 page.example.test\n')
    server.hosts = hosts
    # Give just this broker a fixture name service. The browser's own worker
    # still runs in its usual nested network and filesystem sandbox.
    command = ['bwrap', '--die-with-parent', '--unshare-user', '--proc', '/proc', '--dev', '/dev',
               '--tmpfs', '/tmp', '--setenv', 'PATH', '/usr/bin:/bin', '--setenv', 'NO_PROXY', '*']
    for path in ('/usr', '/lib', '/lib64', '/etc'):
        if os.path.exists(path):
            command.extend(['--ro-bind', path, path])
    command += ['--ro-bind', str(hosts), '/etc/hosts',
                '--bind', str(directory), str(directory),
                '--ro-bind', str(startup.BINARY.resolve()), '/metis', '--chdir', '/tmp',
                '--', '/metis']
    session = startup.Session(str(directory), command=command)
    try:
        session.wait_for('Create profile')
        session.send(b'guard\r')
        session.wait_for('Welcome to Metis')
        port = server.server_port
        session.send(f'http://page.example.test:{port}/\r'.encode())
        session.wait_for('Requests denied denied denied denied denied script denied', timeout=30)
        assert server.requests == [('127.0.0.2', '/')], server.requests

        # Positive control using precisely the same fixture and HTTP stack.
        session.send(f'\x0chttp://127.0.0.1:{port}/\r'.encode())
        session.wait_for('Requests ok ok ok ok ok script ok', timeout=30)
        assert all(ip == '127.0.0.1' for ip, _ in server.requests[1:]), server.requests
        assert sorted(path for _, path in server.requests[1:]) == [
            '/', '/anonymous', '/data', '/library.js', '/module.js', '/rebound', '/remote', '/theme.css',
        ], server.requests
        session.send(b'q')
        assert session.wait_exit() == 0
    finally:
        session.close()


def main():
    with ThreadingHTTPServer(('127.0.0.2', 0), Handler) as server, \
            ThreadingHTTPServer(('127.0.0.1', server.server_port), Handler) as local:
        local.requests = server.requests = []
        local.hosts = None
        threads = [threading.Thread(target=s.serve_forever, daemon=True) for s in (server, local)]
        for thread in threads:
            thread.start()
        try:
            with tempfile.TemporaryDirectory(prefix='metis-dns-') as directory:
                test_page(server, Path(directory))
        finally:
            server.shutdown()
            local.shutdown()
            for thread in threads:
                thread.join()
    print('PASS: the real broker refused private DNS answers for a public-name document '
          'and loaded the same resources for a local document')


if __name__ == '__main__':
    main()
