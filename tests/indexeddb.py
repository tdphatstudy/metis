"""A web page stores structured records without receiving profile access."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

PAGE = """<p id=result>Waiting for database</p><script>
const log=text=>document.getElementById('result').textContent=text;
const open=indexedDB.open('tasks',1);
open.onupgradeneeded=e=>{
  const store=e.target.result.createObjectStore('items',{keyPath:'id'});
  store.add({id:1,text:'first'});
};
open.onsuccess=()=>{
  const db=open.result;
  if(location.pathname==='/write'){
    const t=db.transaction('items','readwrite');
    const obj={id:2,text:'kept'};
    t.objectStore('items').put(obj);obj.text='changed';
    t.oncomplete=()=>{
      const bad=db.transaction('items','readwrite');
      bad.objectStore('items').delete(1);
      bad.objectStore('items').add({id:2,text:'duplicate'});
      bad.onabort=()=>log('Rolled back '+bad.error.name);
    };
  }else if(location.pathname==='/clear'){
    db.close();
    indexedDB.deleteDatabase('tasks').onsuccess=()=>log('Database deleted');
  }else{
    const tx=db.transaction('items');
    const store=tx.objectStore('items');
    try{store.clear();log('unexpected write');return;}catch(e){if(e.name!=='ReadOnlyError')throw e;}
    store.getAll().onsuccess=e=>log('Rows '+e.target.result.map(x=>x.text).join(','));
  }
};
</script>"""


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.end_headers()
        self.wfile.write(PAGE.encode())

    def log_message(self, *_):
        pass


with tempfile.TemporaryDirectory() as folder, ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        for host, path, want in [('127.0.0.1', 'write', 'Rolled back ConstraintError'),
                                 ('localhost', 'read', 'Rows first'),
                                 ('127.0.0.1', 'read', 'Rows first,kept'),
                                 ('127.0.0.1', 'clear', 'Database deleted'),
                                 ('127.0.0.1', 'read', 'Rows first')]:
            url = f'http://{host}:{server.server_port}/{path}'
            session = Session(folder, extra_args=['--profile', 'work', url])
            try:
                session.wait_for(want)
                if want == 'Rows first':
                    assert 'kept' not in session.screen_text()
                session.send(b'q')
                assert session.wait_exit() == 0
            finally:
                session.close()
    finally:
        server.shutdown()
print('PASS: IndexedDB upgrade, rollback, readonly, restart, origin isolation and deletion')
