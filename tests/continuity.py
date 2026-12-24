"""PTY regression tests for keeping a form, a running tab and the intended session data."""
import pathlib
import sqlite3
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from startup import Session

F9 = b'\x1b[20~'
COUNTER = """<p id=state></p><button id=inc>Increment</button>
<script>
const name=location.pathname;
const starts=Number(sessionStorage.getItem('boots') || 0)+1;
sessionStorage.setItem('boots',starts);
let n=0;
function show(){document.getElementById('state').textContent=name+' started '+starts+' clicks '+n;}
document.getElementById('inc').addEventListener('click',()=>{n++;show()});
show();
</script>"""


class Handler(BaseHTTPRequestHandler):
    def reply(self, text, status=200, **headers):
        data = text.encode()
        self.send_response(status)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.send_header('Content-Length', str(len(data)))
        for name, value in headers.items():
            self.send_header(name.replace('_', '-'), value)
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self.server.gets.append(self.path)
        if self.path == '/late-capacity.js':
            data = b'/*' + b'x' * 300_000 + b'*/setTimeout(()=>{for(;;);},100)'
            self.send_response(200)
            self.send_header('Content-Type', 'text/javascript')
            self.send_header('Content-Length', str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        if self.path == '/saved':
            return self.reply('<p>GET replaced the confirmation</p>')
        if self.path == '/after-303':
            return self.reply('<p>Saved through 303</p><script src="/late-capacity.js"></script>')
        if self.path.startswith('/shared'):
            return self.reply("""<button id=go>Check</button><p id=result></p><p id=notice></p><script>
              const saved=localStorage, page=location.pathname;
              let calls=0;
              function changed(e){
                if(e instanceof StorageEvent && e.storageArea===saved && e.target===window &&
                   e.url===location.origin+(page==='/shared-a'?'/shared-b':'/shared-a'))
                  document.getElementById('notice').textContent='change '+(++calls)+' '+e.key+' '+e.oldValue+' '+e.newValue;
              }
              if(page==='/shared-a') window.onstorage=changed;
              else window.addEventListener('storage',changed);
              sessionStorage.page=page;
              if(page==='/shared-a') saved.value='first';
              document.getElementById('go').onclick=()=>{
                document.getElementById('result').textContent=sessionStorage.page+' saw '+saved.getItem('value');
                if(page==='/shared-b') saved.value='second';
                else if(calls===1) saved.clear();
                else saved.removeItem('value');
              };
            </script>""")
        if self.path == '/edit':
            return self.reply('<p>Write here</p><input placeholder="Notes"><form><input name=mail></form>'
                              '<script>document.title="Notes"</script>')
        if self.path.startswith('/form/'):
            action = self.path[len('/form'):]
            return self.reply(f'<p>Draft form</p><form method=post action="{action}">'
                              '<input name=title value=draft><button name=action value=save>Save</button></form>')
        if self.path == '/login':
            return self.protected()
        self.reply(COUNTER)

    def do_POST(self):
        data = self.rfile.read(int(self.headers['Content-Length']))
        self.server.posts.append((self.path, data, self.headers['Origin']))
        if self.path in ('/303', '/307'):
            return self.reply('', int(self.path[1:]), Location='/login')
        if self.path in ('/save-303', '/save-307'):
            status = int(self.path.rsplit('-', 1)[1])
            return self.reply('', status, Location='/after-303' if status == 303 else '/saved')
        if self.path == '/saved':
            return self.reply('<p>Saved by POST</p><script src="/late-capacity.js"></script>')
        self.protected()

    def protected(self):
        if self.headers.get('Authorization') != 'Basic dTpw':
            return self.reply('Not authorized', 401, WWW_Authenticate='Basic realm="Editors"')
        self.reply('Accepted ' + self.command)

    def log_message(self, *_):
        pass


class Continuity(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix='metis-continuity-')
        self.addCleanup(folder.cleanup)
        self.data = folder.name
        self.db = pathlib.Path(self.data, 'metis/work/browser.sqlite')
        self.server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        self.server.gets, self.server.posts = [], []
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.base = f'http://127.0.0.1:{self.server.server_port}'

    def open(self, path=None):
        args = ['--profile', 'work']
        if path:
            args.append(self.base + path)
        browser = Session(self.data, extra_args=args)
        self.addCleanup(browser.close)
        return browser

    def login(self, action):
        s = self.open('/form/' + action)
        s.wait_for('Draft form')
        s.send(b'f\x1b[B\r')
        s.wait_for('Sign in to')
        s.send(b'u\rp\r')
        return s

    def test_capacity_failure_keeps_post_confirmation(self):
        for route, expected, posts, get_count in (
            ('saved', 'Saved by POST', ['/saved'], 0),
            ('save-307', 'Saved by POST', ['/save-307', '/saved'], 0),
            ('save-303', 'Saved through 303', ['/save-303'], 1),
        ):
            with self.subTest(route=route):
                self.server.gets.clear()
                self.server.posts.clear()
                # Each case gets its own profile and auto-expansion state.
                with tempfile.TemporaryDirectory() as profile:
                    s = Session(profile, extra_args=['--profile', 'work', self.base + '/form/' + route])
                    try:
                        s.wait_for('Draft form')
                        s.send(b'f\x1b[B\r')
                        s.wait_for(expected)
                        s.wait_for('warnings')
                        s.send(b'\x1b[19~')
                        s.wait_for('deadline')
                        s.send(b'\x1b')
                        s.wait_for(expected)
                        self.assertNotIn('/saved', self.server.gets)
                        self.assertEqual(self.server.gets.count('/after-303'), get_count)
                        self.assertEqual([post[0] for post in self.server.posts], posts)
                    finally:
                        s.close()

    def test_post_history_and_session_restore_do_not_send_a_request(self):
        s = self.open('/form/saved')
        s.wait_for('Draft form')
        s.send(b'f\x1b[B\r')
        s.wait_for('Saved by POST')
        s.send(b'r')
        s.wait_for('Form result cannot be reloaded')
        s.wait_for('Saved by POST')
        s.send(('\x0c' + self.base + '/a\r').encode())
        s.wait_for('/a started 1 clicks 0')
        s.send(b'\x1b[1;3D')
        s.wait_for('Form result unavailable')
        s.send(b'\x17')
        s.wait_for('Welcome to Metis')
        s.send((self.base + '/a\r').encode())
        s.wait_for('/a started 1 clicks 0')
        s.send(b'u')
        s.wait_for('Form result unavailable')
        s.send(b'q')
        self.assertEqual(s.wait_exit(), 0)

        restored = self.open()
        restored.wait_for('F9 restores the 2 tabs')
        restored.send(F9)
        restored.wait_for('Form result unavailable')
        restored.send(b'r')
        restored.wait_for('Form result cannot be reloaded')
        self.assertNotIn('/saved', self.server.gets)
        self.assertEqual([post[0] for post in self.server.posts], ['/saved'])

    def test_post(self):
        s = self.login('login')
        s.wait_for('Resend form')
        self.assertEqual(len(self.server.posts), 1)
        s.send(b'\r')
        s.wait_for('Accepted POST')
        self.assertEqual(self.server.posts, [('/login', b'title=draft&action=save', self.base)] * 2)
        self.assertNotIn('/login', self.server.gets)

    def test_redirects_and_cancel(self):
        s = self.login('307')
        s.wait_for('Resend form')
        s.send(b'\x1b')
        s.wait_for('Not signed in')
        s.send(b'r')
        s.wait_for('Sign in to')
        self.assertEqual([p[0] for p in self.server.posts], ['/307', '/login'])
        s.send(b'u\rp\r')
        s.wait_for('Accepted GET')

    def test_see_other(self):
        s = self.login('303')
        s.wait_for('Accepted GET')
        self.assertEqual(len(self.server.posts), 1)

    def test_switch_and_close(self):
        s = self.open('/a')
        s.wait_for('/a started 1 clicks 0')
        s.send(b'\r')
        s.wait_for('/a started 1 clicks 1')
        s.send(b'\x14')
        s.wait_for('Welcome to Metis')
        s.send((self.base + '/b\r').encode())
        s.wait_for('/b started 1 clicks 0')
        s.send(b'\r')
        s.wait_for('/b started 1 clicks 1')
        for key, path, count in [(b'\x1b1', 'a', 2), (b'\x1b2', 'b', 2), (b'\x17', 'a', 3)]:
            s.send(key)
            s.wait_loaded(self.base + '/' + path)
            s.send(b'\r')
            s.wait_for(f'/{path} started 1 clicks {count}')
        self.assertEqual(self.server.gets, ['/a', '/b'])

    def test_storage_on_resume(self):
        s = self.open('/shared-a')
        s.wait_for('Check')
        s.send(b'\x14')
        s.wait_for('Welcome to Metis')
        s.send((self.base + '/shared-b\r').encode())
        for key, tab, value in [(b'', 'b', 'first'), (b'\x1b1', 'a', 'second'), (b'\x1b2', 'b', 'null')]:
            if key:
                s.send(key)
            path = '/shared-' + tab
            s.wait_loaded(self.base + path)
            if key:
                s.wait_for('change 1 ' + ('value first second' if tab == 'a' else 'null null null'))
            else:
                self.assertNotIn('change 1', s.screen_text())
            s.send(b'\r')
            s.wait_for(path + ' saw ' + value)
        s.send(b'\x1b1')
        s.wait_for('change 2 value null second')
        s.send(b'\r')
        s.wait_for('/shared-a saw second')
        s.send(b'\x1b2')
        s.wait_for('change 2 value second null')
        self.assertEqual(self.server.gets, ['/shared-a', '/shared-b'])

    def test_three_realms_and_eviction(self):
        s = self.open('/a')
        for name in 'abc':
            if name != 'a':
                s.send(b'\x14')
                s.wait_for('Welcome to Metis')
                s.send((self.base + '/' + name + '\r').encode())
            s.wait_for(f'/{name} started 1 clicks 0')
            s.send(b'\r')
            s.wait_for(f'/{name} started 1 clicks 1')
        for name in 'bac':
            s.send(b'\x1b' + str('abc'.index(name) + 1).encode())
            s.wait_loaded(self.base + '/' + name)
            s.send(b'\r')
            s.wait_for(f'/{name} started 1 clicks 2')
        # B was least recently used. Only its realm should need a restart.
        s.send(b'\x14')
        s.wait_for('Welcome to Metis')
        s.send((self.base + '/d\r').encode())
        s.wait_for('/d started 1 clicks 0')
        s.send(b'\x1b1')
        s.wait_loaded(self.base + '/a')
        s.send(b'\r')
        s.wait_for('/a started 1 clicks 3')
        s.send(b'\x1b2')
        s.wait_loaded(self.base + '/b')
        s.send(b'\r')
        s.wait_for('/b started 2 clicks 1')
        self.assertEqual(self.server.gets, ['/a', '/b', '/c', '/d'])

    def test_two_drafts(self):
        s = self.open('/edit')
        s.wait_for('Write here')
        s.send(b'f\rform draft')
        s.wait_for('form draft')
        s.send(b'\x14')
        s.wait_for('Welcome to Metis')
        s.send((self.base + '/edit\r').encode())
        s.wait_for('Write here')
        self.assertNotIn('form draft', s.screen_text())
        s.send(b'1\r')
        s.wait_for('Enter applies')
        s.send(b'control draft')
        s.wait_for('control draft')
        s.send(b'\x1b1')
        # The PTY can split the frame between the form body and the footer.
        s.wait_until(lambda: 'form draft' in s.screen_text() and 'control draft' not in s.screen_text(),
                     label='form editor and footer restored')
        s.send(b'\x1b2')
        s.wait_for('control draft')
        s.send(b'\x17')
        s.wait_for('form draft')
        s.send(b' continued')
        s.wait_for('form draft continued')
        s.send(b'\x1b')
        s.wait_until(lambda: 'form draft' not in s.screen_text())

    def test_forget_previous(self):
        s = self.open('/old')
        s.wait_for('/old started')
        s.send(b'q')
        self.assertEqual(s.wait_exit(), 0)
        s = self.open('/current')
        s.wait_for('/current started')
        s.send(b'bs')
        s.wait_for('Clear browsing history')
        s.send(b'j' * 9 + b'\r')
        s.wait_for('Clear the whole history?')
        s.send(b'\r')
        s.wait_for('History cleared')
        with sqlite3.connect(self.db) as db:
            self.assertEqual(db.execute('SELECT url FROM history').fetchall(), [])
            self.assertEqual(db.execute('SELECT url FROM session_older').fetchall(), [])
            for table in ('session_tabs', 'bookmarks'):
                self.assertEqual(db.execute(f'SELECT url FROM {table}').fetchall(), [(self.base + '/current',)])
        s.send(b'\x1b')
        s.wait_for('/current started')
        s.send(F9)
        s.wait_for('No earlier tabs to restore')
        s.send(b'q')
        self.assertEqual(s.wait_exit(), 0)
        s = self.open()
        s.wait_for('F9 restores')
        s.send(F9)
        s.wait_for('/current started')
        s.send(F9)
        s.wait_for('No earlier tabs to restore')
        self.assertEqual(self.server.gets.count('/old'), 1)


if __name__ == '__main__':
    unittest.main()
