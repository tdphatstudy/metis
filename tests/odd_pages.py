"""One bad tag must not cost the page, and a page's dialog works from the keyboard."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

LONG = 'a' * 9000
ODD = f"""<title>Odd</title><link rel=stylesheet href="/x?{LONG}"><script src="data:text/javascript,{LONG}"></script>
<form action="/x?{LONG}"><input type=hidden name=state value="{'v' * 70000}"><input name=q></form>
<main><p id=line>Readable content</p></main><script>line.textContent+=' and running script';</script>"""
DIALOG = """<title>Dialog</title><button id=open>Open settings</button><p id=out>Nothing chosen</p>
<dialog id=box><p>Pick a colour</p><form method=dialog><button value=red>Red</button><button value=blue>Blue</button></form></dialog>
<script>document.getElementById('open').onclick=()=>box.showModal();
box.onclose=()=>{out.textContent='Chosen '+box.returnValue+' '+confirm('Really?');};</script>"""
MENU = """<title>Menu</title><button id=open>Actions</button><p id=out>Idle</p>
<script>const open_=document.getElementById('open');
open_.onclick=()=>{const m=document.createElement('div');m.setAttribute('role','menu');
m.style.cssText='position:absolute;left:200px;top:64px;border:1px solid';m.innerHTML='<button>Rename</button><button>Delete</button>';
document.body.append(m);const close=e=>{if(e.key!=='Escape')return;m.remove();out.textContent='Closed by '+e.key;removeEventListener('keydown',close);};
addEventListener('keydown',close);};</script>
<input id=box role=combobox aria-label=Colour><div id=list role=listbox hidden></div>
<script>box.onfocus=()=>{list.hidden=false;list.innerHTML='<div role=option>Crimson</div><div role=option>Teal</div>';};
list.onclick=e=>{list.hidden=true;out.textContent='Picked '+e.target.textContent;};</script>"""
requests = []


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        requests.append(self.path)
        body = {'/odd': ODD, '/menu': MENU}.get(self.path, DIALOG).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


with tempfile.TemporaryDirectory() as folder, ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{server.server_port}'
    session = Session(folder, extra_args=['--profile', 'work', base + '/odd'])
    try:
        session.wait_for('Readable content and running script')
        # The form with state too large to send stays on the page and refuses.
        session.send(b'1\r')
        session.wait_for('Form 1/1')
        session.send(b'\x1b[B\r')
        session.wait_for('unsupported')
        assert requests == ['/odd'], requests
        session.send(b'\x1b')
        session.wait_until(lambda: 'Form 1/1' not in session.screen_text(), label='page after Esc')
        session.send(b'q')
        assert session.wait_exit() == 0
    finally:
        session.close()
    session = Session(folder, extra_args=['--profile', 'work', base + '/dialog'])
    try:
        session.wait_for('Nothing chosen')
        assert 'Pick a colour' not in session.screen_text()
        session.send(b'1\r')
        session.wait_for('Pick a colour')
        rows = session.screen_lines()
        blue = next(row for row in rows if 'Blue' in row)
        number = blue[:blue.index('Blue')].rsplit('[', 1)[1].split(']')[0]
        session.send(number.encode() + b'\r')
        session.wait_for('Chosen blue false')
        # The terminal gets a redraw in pieces: the new text can arrive before the window is cleared.
        session.wait_until(lambda: 'Pick a colour' not in session.screen_text(), label='dialog closed')
        # The dismissed question is reported, and the dialog form sent nothing.
        session.send(b'\x1b[19~')
        session.wait_for('answered No: Really?')
        assert requests == ['/odd', '/dialog'], requests
    finally:
        session.close()
    session = Session(folder, extra_args=['--profile', 'work', base + '/menu'])
    try:
        session.wait_for('Idle')
        session.send(b'1\r')
        session.wait_for('Rename')
        # Escape reaches the page, which puts its menu away.
        session.send(b'\x1b')
        session.wait_for('Closed by Escape')
        session.wait_until(lambda: 'Rename' not in session.screen_text(), label='menu closed')
        # A field with suggestions shows them as soon as it is opened, and one can be chosen.
        assert 'Teal' not in session.screen_text()
        session.send(b'2\r')
        session.wait_for('Teal')
        session.wait_for('Enter applies')
        session.send(b'\x1b')
        session.wait_until(lambda: 'Enter applies' not in session.screen_text(), label='editor closed')
        row = next(row for row in session.screen_lines() if 'Teal' in row)
        number = row[:row.index('Teal')].rsplit('[', 1)[1].split(']')[0]
        session.send(number.encode() + b'\r')
        session.wait_for('Picked Teal')
    finally:
        session.close()
        server.shutdown()
print('PASS: odd resource and form tags, script dialogs, dismissed prompts, Escape in a menu and suggestions')
