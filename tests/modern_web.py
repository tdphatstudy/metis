"""Drive script-managed controls from the terminal, without a third-party site."""
import fcntl
import os
import signal
import struct
import tempfile
import termios
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from startup import Session


PAGE = b"""<!doctype html><title>Controls</title>
<p>Task <input placeholder="New task"></p>
<p>List <select><option value="todo">To do</option>
  <optgroup disabled><option>Unavailable</option></optgroup>
</select></p>
<p>Done <input type=checkbox></p>
<p>Secret <input type=PASSWORD></p>
<p><textarea placeholder="Notes"></textarea></p>
<p><input id=bound placeholder="Add item"></p>
<p id=result>Ready</p>
<style>
#short {display:none}
@media (height < 20em) { #short {display:block} #full {display:none} }
</style>
<p id=short>Short viewport</p><p id=full>Full viewport</p>
<p id=viewport></p>
<script>
const result = document.getElementById('result');
function reportSize() {
  document.getElementById('viewport').textContent=innerWidth+' x '+innerHeight+' '+matchMedia('(height < 20em)').matches;
}
reportSize();
addEventListener('resize',reportSize);
const [task, done, secret] = document.querySelectorAll('input');
const list = document.querySelector('select');
list.add(new Option('Archive','archive'));
// A component keeps track of values set from script and ignores unchanged values.
function track(control, key, handle) {
  const native = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,key);
  let previous = control[key];
  Object.defineProperty(control,key,{
    get:native.get,
    set(value) { previous=value; native.set.call(this,value); }
  });
  control.addEventListener('input',e=>{
    if(e.isTrusted && previous!==control[key])handle(previous=control[key]);
  });
}
let draft;
track(task,'value',value=>draft=value);
track(done,'checked',value=>result.textContent='Checked '+value);
task.addEventListener('beforeinput',e=>{
  if(e.data==='deny') { e.preventDefault(); result.textContent='Refused'; }
});
task.addEventListener('keydown',e=>{
  if(e.key==='Enter' && e.keyCode===13 && draft===task.value) {
    result.textContent='Added '+draft;
    task.value='';
  }
});
list.onchange=()=>result.textContent='List index '+list.selectedIndex+' '+list.value;
secret.onchange=()=>result.textContent='Entered '+secret.value.length+' chars';
document.querySelector('textarea').oninput=e=>result.textContent='Notes '+e.target.value;
// A batched view only updates the input when the model differs from its last render.
const bound = document.getElementById('bound');
let model = '', rendered = '';
function render() {
  if (model !== rendered) bound.value = rendered = model;
}
bound.oninput = () => {
  model = bound.value;
  Promise.resolve().then(() => setTimeout(() => {
    if (model === 'disable') {
      bound.disabled = true;
      result.textContent = 'Disabled before Enter';
    }
    render();
  }, 0));
};
bound.onkeyup = e => {
  if (e.key !== 'Enter') return;
  result.textContent = 'Saved item ' + model;
  model = '';
  setTimeout(render, 0);
};
</script>"""


ARTICLE = ("""<!doctype html><title>Reading</title>
<header>Outer navigation</header><main><article>
<h1>Reading guide</h1>
<p id="columns"></p>
<script>
function showColumns(){ document.getElementById('columns').textContent = 'Reader width ' + innerWidth; }
addEventListener('resize', showColumns);
showColumns();
</script>
<nav>Article menu</nav>
<h2 hidden>Invisible heading</h2>""" +
    "".join(f'<p>Introduction {i}</p>' for i in range(28)) +
    """<h2>Đọc bài viết</h2><p>Second section</p>
    <div role=heading aria-level=2>Appendix</div><aside>Side promotion</aside>
    <p><a href="/next">Next chapter</a></p>
    </article></main><footer>Outer footer</footer>""").encode()


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.paths.append(self.path)
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.end_headers()
        self.wfile.write(ARTICLE if self.path == '/article' else PAGE)

    def log_message(self, *args):
        pass


def test_inputs(session, url, requests):
    session.wait_for('Create profile')
    session.send(b'controls\r')
    session.wait_for('Welcome to Metis')
    session.send((url + '\r').encode())
    session.wait_for('[1][New task]')
    session.wait_for('[2][To do')
    session.wait_for('1100 x 384 false')
    for rows, label, dimensions in [(23, 'Short viewport', '1100 x 272 true'),
                                    (30, 'Full viewport', '1100 x 384 false')]:
        fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack('HHHH',rows,110,0,0))
        os.kill(session.process.pid, signal.SIGWINCH)
        session.wait_for(dimensions)
        session.wait_for(label)
    session.send(b'1\r')
    session.wait_for('Enter applies')
    session.send(b'Cancel this')
    session.wait_for('Cancel this')
    session.send(b'\x1b')
    session.wait_until(lambda: 'Enter applies' not in session.screen_text())
    session.send(b'1\r')
    session.wait_for('Enter applies')
    assert 'Cancel this' not in session.screen_text()
    session.send('bad\x15Việt!\x1b[D\x1b[200~ Nam\x1b[201~\r'.encode())
    session.wait_for('Added Việt Nam!')
    session.send(b'1\r')
    session.wait_for('Enter applies')
    session.send(b'deny\r')
    session.wait_for('Refused')
    session.wait_for('[1][New task]')
    session.send(b'2\r')
    session.wait_for('1/2 To do')
    session.send(b'\x1b[B')
    session.wait_for('2/2 Archive')
    session.send(b'\r')
    session.wait_for('List index 2 archive')
    session.wait_for('[2][Archive')
    session.send(b'3\r')
    session.wait_for('Checked true')
    session.wait_for('[3][x]')
    session.send(b'3\r')
    session.wait_for('Checked false')
    session.send(b'4\r')
    session.wait_for('Enter applies')
    session.send(b'notvisible')
    session.wait_for('**********')
    session.send(b'\r')
    session.wait_for('Entered 10 chars')
    assert b'notvisible' not in session.output
    session.send(b'5\r')
    session.wait_for('Enter applies')
    session.send(b'\x1b[200~one\ntwo\x1b[201~\r')
    session.wait_for('Notes one two')
    for item in ('first', 'second', 'disable'):
        session.send(b'6\r')
        session.wait_for('Enter applies')
        session.send((item + '\r').encode())
        if item == 'disable':
            session.wait_for('Disabled before Enter')
            assert 'Saved item disable' not in session.screen_text()
        else:
            session.wait_for('Saved item ' + item)
            session.wait_for('[6][Add item]', 3)
    session.send(b'\x1b[19~')
    session.wait_for('No document warnings')
    session.send(b'\x1b')
    session.wait_until(lambda: 'Page diagnostics' not in session.screen_text()
                       and 'Disabled before Enter' in session.screen_text())
    session.send(b'R')
    session.wait_for('No visible main')
    session.wait_for('Disabled before Enter')
    session.send(b'\x0c' + (url + 'article\r').encode())
    session.wait_loaded(url + 'article')
    session.wait_for('Outer navigation')
    session.send(b']')
    session.wait_for('Heading 1/3')
    session.send(b']')
    session.wait_for('Heading 2/3')
    session.wait_for('Đọc bài viết')
    session.send(b']')
    session.wait_for('Heading 3/3')
    session.send(b'[')
    session.wait_for('Heading 2/3')
    session.send(b'Y')
    copied = session.clipboard()
    session.wait_for('Sent page text')
    assert 'Đọc bài viết' in copied and 'Outer footer' in copied, copied
    assert 'Invisible heading' not in copied and 'notvisible' not in copied
    session.wait_for('Outer footer')
    session.send(b'R')
    session.wait_for('Reader mode')
    session.wait_for('Reading guide')
    assert 'Article menu' not in session.screen_text() and 'Outer navigation' not in session.screen_text()
    for columns in (80, 120, 200):
        fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack('HHHH', 30, columns, 0, 0))
        os.kill(session.process.pid, signal.SIGWINCH)
        session.wait_for(f'Reader width {columns * 10}')
        session.wait_for('Reading guide')
        session.send(b'Y')
        text = session.clipboard()
        assert 'Đọc bài viết' in text and 'Next chapter' in text
        for label in ['Article menu', 'Outer navigation', 'Outer footer', 'Side promotion']:
            assert label not in text
    assert requests == ['/', '/article'], ('reader view must not refetch', requests)
    # Reload, and back from another page, return in reader view. The screen
    # decoder is 110 columns wide, so return to that size for the status row.
    fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack('HHHH', 30, 110, 0, 0))
    os.kill(session.process.pid, signal.SIGWINCH)
    session.wait_for('Reader width 1100')
    session.send(b'r')
    session.wait_for('Loaded')
    session.wait_for('Reader ·')
    assert 'Outer navigation' not in session.screen_text()
    # The home address is a prefix of the article's, and the old page stays on
    # screen while loading: wait for content that only the new page has.
    session.send(b'\x0c' + (url + '\r').encode())
    session.wait_until(lambda: 'Full viewport' in session.screen_text()
                       and 'Loading' not in session.screen_lines()[29])
    session.send(b'\x1b[1;3D')
    session.wait_until(lambda: 'Reading guide' in session.screen_text()
                       and 'Reader ·' in session.screen_text()
                       and 'Loading' not in session.screen_lines()[29])
    assert 'Outer navigation' not in session.screen_text()
    session.send(b'R')
    session.wait_for('Full page')
    session.wait_for('Outer footer')
    assert 'Outer navigation' not in session.screen_text(), 'failed to restore scroll position'
    session.send(b'q')
    assert session.wait_exit() == 0


def main():
    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    server.paths = []
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        with tempfile.TemporaryDirectory() as data:
            session = Session(data)
            try:
                test_inputs(session, f'http://127.0.0.1:{server.server_port}/', server.paths)
            finally:
                session.close()
        assert server.paths == ['/', '/article', '/article', '/', '/article'], server.paths
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
    print('PASS: standalone controls, controlled inputs, cancellation, masked editing, heading navigation, text copy and reader reflow')


if __name__ == '__main__':
    main()
