"""Scripts learn where the box layout put their elements, and where the reader scrolled to."""
import os
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

os.environ['METIS_LAYOUT'] = 'new'
from startup import Session  # noqa: E402 - the session copies the environment

FEED = """<title>Feed</title><style>body{margin:0}.row{display:flex}.side{width:200px}.rest{flex:1}</style>
<div class=row><div class=side>Side</div><div class=rest id=rest>Rest</div></div><p id=out>Not measured</p>
<div id=feed></div><script>
let count=0;const add=n=>{for(let i=0;i<n;i++)feed.insertAdjacentHTML('beforeend','<p>Entry '+(++count)+'.</p>');};
add(40);
new ResizeObserver(()=>{const r=rest.getBoundingClientRect();if(r.left)out.textContent='Rest from '+r.left+' to '+r.right+' of '+innerWidth;}).observe(rest);
addEventListener('scroll',()=>{
  // The usual way to load more of a list: its last entry is about to be seen.
  if(count<80 && feed.lastElementChild.getBoundingClientRect().top<innerHeight*2)add(20);
});
</script>"""


# The other usual way: an empty element after the last entry, watched by an observer.
WATCHED = """<title>Watched</title><style>body{margin:0}</style><div id=feed></div><div id=end></div><script>
let count=0;const add=n=>{for(let i=0;i<n;i++)feed.insertAdjacentHTML('beforeend','<p>Item '+(++count)+'.</p>');document.title='Watched '+count;};
add(100);
let first=true;
new IntersectionObserver(list=>{
  for(const e of list)if(e.isIntersecting){if(first)first=false;else if(count<200)add(50);}
}).observe(end);
</script>"""


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        body = (WATCHED if 'watched' in self.path else FEED).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


with tempfile.TemporaryDirectory() as folder, ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    session = Session(folder, extra_args=['--profile', 'work', f'http://127.0.0.1:{server.server_port}/'])
    try:
        session.wait_for('Rest from 200 to ')
        row = next(row for row in session.screen_lines() if 'Rest from' in row).split()
        # The flexible column ends at the edge of the page.
        assert row[4] == row[6], row
        # Reaching the end makes the page add entries, so the end is further down the next time.
        def further(entry):
            session.send(b'G')
            return f'Entry {entry}.' in session.screen_text()
        for entry in (40, 60, 80):
            session.wait_until(lambda: further(entry), label=f'entry {entry}')
        session.send(b'\x0c' + f'http://127.0.0.1:{server.server_port}/watched\r'.encode())
        session.wait_for('Item 1.')
        # Far from the end nothing more is loaded.
        until = time.monotonic() + 1.5
        session.wait_until(lambda: time.monotonic() > until, label='time to load more')
        assert 'Watched 100' in session.screen_text(), session.screen_text()

        def reaches(item):
            session.send(b'G')
            return f'Item {item}.' in session.screen_text()
        for item in (150, 200):
            session.wait_until(lambda: reaches(item), label=f'item {item}')
        session.send(b'q')
        assert session.wait_exit() == 0
    finally:
        session.close()
        server.shutdown()
print('PASS: scripts measure the layout and follow the reader down the page')
