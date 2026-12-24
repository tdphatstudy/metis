"""Multipart form consent, local path isolation and confirmed byte snapshots."""
from email import policy
from email.parser import BytesParser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import tempfile
import threading

from startup import Session


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        action = '/send' if self.path != '/blocked' else 'http://localhost:1/other'
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.end_headers()
        self.wfile.write(f"""<p>Attach document</p><form method=post action="{action}" enctype=multipart/form-data>
            <input type=hidden name=csrf value=token>
            <input type=file name=attachment required value=/etc/hostname><button>Send</button>
            </form><script>document.title='Upload test'</script>""".encode())

    def do_POST(self):
        raw = self.rfile.read(int(self.headers['Content-Length']))
        self.server.posts.append((self.path, self.headers['Content-Type'], raw))
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.end_headers()
        self.wfile.write(b'<p>Upload received</p>')

    def log_message(self, *_):
        pass


with tempfile.TemporaryDirectory() as folder, ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server:
    server.posts = []
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{server.server_port}'
    path = Path(folder, 'report.bin')
    original = bytes(range(256))
    path.write_bytes(original)
    link = Path(folder, 'link')
    link.symlink_to(path)
    s = Session(folder, extra_args=['--profile', 'test', base + '/form'])
    try:
        s.wait_for('Attach document')
        s.send(b'f\r')
        s.wait_for('Upload file')
        s.send(str(link).encode() + b'\r')
        s.wait_for('regular file')
        s.send(b'\x15' + str(path).encode() + b'\r')
        s.wait_for('Send file?')
        s.send(b'\x1b')
        s.wait_for('Upload cancelled')
        assert not server.posts
        s.send(b'f\r')
        s.wait_for('Upload file')
        s.send(str(path).encode() + b'\r')
        s.wait_for('256 bytes')
        path.write_bytes(b'replaced')
        s.send(b'y')
        s.wait_for('Upload received')
        (endpoint, mime, raw), = server.posts
        assert endpoint == '/send' and folder.encode() not in raw
        msg = BytesParser(policy=policy.default).parsebytes(b'Content-Type: ' + mime.encode() + b'\r\n\r\n' + raw)
        token, file = msg.iter_parts()
        assert token.get_payload(decode=True) == b'token'
        assert file.get_filename() == path.name and file.get_param('name', header='content-disposition') == 'attachment'
        assert file.get_payload(decode=True) == original
        s.send(('\x0c' + base + '/blocked\r').encode())
        s.wait_for('Attach document')
        s.send(b'f\r')
        s.wait_for('Upload blocked')
        assert len(server.posts) == 1
        print('PASS: upload consent, snapshot, multipart fields, cancellation, symlink and origin refusal')
    finally:
        s.close()
        server.shutdown()
