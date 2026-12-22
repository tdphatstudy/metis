"""A paused sandbox must not charge elapsed time to an active JS callback."""
import json
import os
from pathlib import Path
import select
import signal
import time

from benchmark import cpu_ms, spawn
from process_memory import processes


def send(worker, sequence, payload):
    worker.stdin.write(json.dumps(dict(id=sequence, payload=payload)).encode() + b'\n')
    worker.stdin.flush()


def receive(worker):
    assert select.select([worker.stdout], [], [], 6)[0], 'No worker reply'
    return json.loads(worker.stdout.readline(8_000_000))


with spawn() as worker:
    try:
        send(worker, 1, dict(command='set_suspended', suspended=True))
        assert receive(worker)['error']
        send(worker, 2, dict(command='render', request=dict(
            html='<p>Paused</p><script>setTimeout(()=>document.title="Awake", 60000)</script>',
            version=1, width=80, javascript=True,
            base_url='https://fixture.invalid/', resources={}, csp=[])))
        assert receive(worker)['page']['has_timers']
        send(worker, 3, dict(command='set_suspended', suspended=True))
        assert not receive(worker)['error']
        send(worker, 4, dict(command='tick', width=80))
        assert receive(worker)['error']
        send(worker, 5, dict(command='set_suspended', suspended=False))
        assert not receive(worker)['error']
        send(worker, 6, dict(command='resize', width=80))
        assert 'Paused' in ' '.join(receive(worker)['page']['lines'])
    finally:
        worker.kill()

with spawn() as worker:
    try:
        html = """<a href="/next" id="action">Run</a>
          <script>document.getElementById('action').onclick = () => { while(true){} }</script>"""
        send(worker, 1, dict(command='render', request=dict(
            html=html, version=1, width=80, javascript=True,
            base_url='https://fixture.invalid/', resources={}, csp=[])))
        page = receive(worker)['page']
        assert not page['warnings'], page['warnings']
        renderer, = [pid for pid in processes(worker.pid)
                     if Path(f'/proc/{pid}/comm').read_text().strip() == 'metis']
        start = cpu_ms(worker.pid)
        send(worker, 2, dict(command='event', kind='click', width=80,
                             target=page['links'][0]['node_id'], value=None))
        end = time.monotonic() + 4
        while cpu_ms(worker.pid) - start < 60:
            assert time.monotonic() < end, 'Callback did not start'
            time.sleep(.005)
        os.kill(renderer, signal.SIGSTOP)
        try:
            time.sleep(.65)
        finally:
            os.kill(renderer, signal.SIGCONT)
        reply = receive(worker)
        used = cpu_ms(worker.pid) - start
        assert reply['id'] == 2 and 'deadline exceeded' in reply['error'], reply
        assert 480 <= used < 800, f'Unexpected CPU charge for 500 ms callback: {used:.1f} ms'
        print(f'PASS: 650 ms suspension, callback interrupted after {used:.1f} ms CPU')
    finally:
        worker.kill()
