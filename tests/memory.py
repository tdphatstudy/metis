"""RSS acceptance for five deterministic pages, including every child process.
Set METIS_TEST_BINARY to the release artifact. Results are JSON for release evidence.
"""
import json
import pathlib
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from startup import Session

from memory_fixtures import PAGES
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        index=int(self.path[1:].split('?')[0])%5
        body=f'<h1>Memory fixture {index}</h1>{PAGES[index]}'.encode()
        self.send_response(200);self.send_header('Content-Type','text/html');self.end_headers();self.wfile.write(body)
    def log_message(self,*_):pass

from process_memory import rss

server=ThreadingHTTPServer(('127.0.0.1',0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with tempfile.TemporaryDirectory(prefix='metis-memory-') as data:
        session=Session(data);samples=[];stop=threading.Event()
        def monitor():
            while not stop.is_set():samples.append(rss(session.process.pid));stop.wait(.01)
        thread=threading.Thread(target=monitor);thread.start()
        try:
            session.wait_for('Create profile');session.send(b'memory\r');session.wait_for('Welcome to Metis')
            startup=rss(session.process.pid)[0]
            for index in range(5):
                if index:session.send(b'\x14')
                address=f'http://127.0.0.1:{server.server_port}/{index}'
                session.send((address+'\r').encode());session.wait_loaded(address);session.wait_for(f'Memory fixture {index}')
            five_tabs=rss(session.process.pid)[0]
            for round in range(25):
                address=f'http://127.0.0.1:{server.server_port}/{round%5}?round={round}'
                session.send(('\x0c'+address+'\r').encode());session.wait_loaded(address)
            end=rss(session.process.pid)[0]
            peak=max(value for value,_ in samples);workers=max(value for _,value in samples)
            report={'fixture_pages':5,'navigation_rounds':25,'startup_rss_kib':startup,'five_tabs_rss_kib':five_tabs,'end_rss_kib':end,'peak_total_rss_kib':peak,'max_live_workers':workers,'limit_kib':250*1024}
            assert peak<=report['limit_kib'],report
            assert workers==1,report
            assert end-five_tabs<40*1024,report
            session.send(b'q');assert session.process.wait(timeout=5)==0
            print(json.dumps(report,indent=2))
        finally:stop.set();thread.join();session.close()
finally:server.shutdown();server.server_close()
