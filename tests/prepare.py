"""A worker can compile its built-in libraries before it knows the document (Prepare)."""
import json
import os
import select
from statistics import median
from time import monotonic

from benchmark import cpu_ms, measure, spawn

HTML = ('<p id="r">pending</p><script>'
        'document.getElementById("r").innerHTML="<b>ready</b> "+new URL("/x","https://a.invalid/").pathname;'
        '</script>')
REQUEST = dict(version=1, html=HTML, javascript=True, resources={}, base_url='https://a.invalid/',
               csp=[], width=80)


def raw(worker, sequence, payload):
    """One exchange whose error reply is returned instead of failing the test."""
    worker.stdin.write(json.dumps(dict(id=sequence, payload=payload)).encode() + b'\n')
    worker.stdin.flush()
    data = bytearray()
    end = monotonic() + 8
    while not data.endswith(b'\n'):
        assert select.select([worker.stdout], [], [], max(0, end - monotonic()))[0], 'no reply'
        chunk = os.read(worker.stdout.fileno(), 65536)
        assert chunk, 'worker closed its output'
        data.extend(chunk)
    return json.loads(data)


def render(prepare):
    with spawn() as worker:
        try:
            prepare_cpu = None
            if prepare:
                before = cpu_ms(worker.pid)
                reply = raw(worker, 1, dict(command='prepare', limits={}))
                assert not reply['error'] and reply['page'] is None, reply
                prepare_cpu = cpu_ms(worker.pid) - before
            page, row = measure(worker, 2, dict(command='render', request=REQUEST))
            return page, row['cpu_ms'], prepare_cpu
        finally:
            worker.kill()


def main():
    cold = [render(False) for _ in range(5)]
    warm = [render(True) for _ in range(5)]
    for page, _, _ in cold + warm:
        assert page['lines'] == cold[0][0]['lines'] and 'ready /x' in ' '.join(page['lines']), page['lines']
        assert not page['warnings'], page['warnings']
    cold_cpu = median(row for _, row, _ in cold)
    warm_cpu = median(row for _, row, _ in warm)
    prepare_cpu = median(row for _, _, row in warm)
    assert prepare_cpu > cold_cpu * 0.3, 'Prepare did not do the bootstrap work'
    assert warm_cpu < cold_cpu * 0.75, (cold_cpu, warm_cpu)

    with spawn() as worker:
        try:
            # Repeating it is harmless, and the second runtime replaces the first.
            for sequence in (1, 2):
                assert not raw(worker, sequence, dict(command='prepare', limits={}))['error']
            page, _ = measure(worker, 3, dict(command='render', request=REQUEST))
            assert 'ready /x' in ' '.join(page['lines'])
            # A worker that has a document refuses it and keeps that document.
            reply = raw(worker, 4, dict(command='prepare', limits={}))
            assert 'preparation' in reply['error'] and 'Invalid renderer preparation request' in reply['error'], reply
            resized, _ = measure(worker, 5, dict(command='resize', width=100))
            assert 'ready /x' in ' '.join(resized['lines'])
        finally:
            worker.kill()
    with spawn() as worker:
        try:
            # Limits of another mode, or ones the profile cannot hold, are refused.
            for limits in (dict(mode='expanded'), dict(worker_memory_mb=100_000),
                           dict(javascript_memory_mb=0)):
                reply = raw(worker, 1, dict(command='prepare', limits=limits))
                assert reply['error'], limits
            page, _ = measure(worker, 2, dict(command='render', request=REQUEST))
            assert 'ready /x' in ' '.join(page['lines'])
        finally:
            worker.kill()
    print(f'PASS: prepared worker renders like a cold one, {round(cold_cpu)} ms -> {round(warm_cpu)} ms of '
          f'CPU after {round(prepare_cpu)} ms of preparation; repeat, late and invalid requests are handled')


if __name__ == '__main__':
    main()
