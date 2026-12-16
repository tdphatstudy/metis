"""Time a synthetic document in the real sandbox. This is a diagnostic, not a release gate."""
import json
import os
from pathlib import Path
import select
from statistics import median
import subprocess
from time import monotonic

from process_memory import processes, pss
from startup import BINARY


def spawn(binary=BINARY):
    flags = ['bwrap', '--unshare-all', '--die-with-parent', '--new-session', '--clearenv']
    for directory in ['/usr', '/lib', '/lib64']:
        if Path(directory).exists():
            flags += ['--ro-bind', directory, directory]
    flags += ['--proc', '/proc', '--dev', '/dev', '--tmpfs', '/tmp',
              '--ro-bind', str(binary.resolve()), '/metis', '--', '/metis', '--worker']
    return subprocess.Popen(flags, stdin=subprocess.PIPE, stdout=subprocess.PIPE)


def cpu_ms(root):
    # The observer can read procfs. The worker itself cannot open any files.
    return sum(int(Path(f'/proc/{pid}/schedstat').read_text().split()[0])
               for pid in processes(root)) / 1_000_000


def measure(worker, sequence, payload):
    wire = json.dumps(dict(id=sequence, payload=payload)).encode() + b'\n'
    cpu = cpu_ms(worker.pid)
    start = monotonic()
    worker.stdin.write(wire)
    worker.stdin.flush()
    data = bytearray()
    while not data.endswith(b'\n'):
        remaining = start + 6 - monotonic()
        if remaining <= 0 or not select.select([worker.stdout], [], [], remaining)[0]:
            raise TimeoutError('renderer did not answer')
        chunk = os.read(worker.stdout.fileno(), 65536)
        assert chunk and len(data) + len(chunk) <= 8_000_000
        data.extend(chunk)
    elapsed = (monotonic() - start) * 1000
    used = cpu_ms(worker.pid) - cpu
    reply = json.loads(data)
    assert reply['id'] == sequence and not reply['error'], reply.get('error')
    page = reply['page']
    return page, dict(wall_ms=elapsed, cpu_ms=used, request_bytes=len(wire),
                      reply_bytes=len(data), settled_pss_kib=pss(worker.pid)[0])


def exchange(worker, sequence, payload):
    page, metrics = measure(worker, sequence, payload)
    assert page and not page['warnings'] and 'Row 199' in ' '.join(page['lines'])
    if payload.get('request', {}).get('javascript') or payload['command'] == 'resize':
        assert page['title'] == 'JS ready'
    return metrics


def workloads():
    rows = ''.join(f'<p class="r{i % 20}">Row {i} sample text</p>' for i in range(200))
    style = ''.join(f'.r{i} {{ color: #345678; padding-left: {i % 3}ch }}' for i in range(20))
    script = '<script>document.title="JS ready";</script>'
    for name, html, js in [('html', rows, False), ('css', '<style>' + style + '</style>' + rows, False),
                           ('js', '<style>' + style + '</style>' + rows + script, True)]:
        yield name, dict(command='render', request=dict(
            version=1, html=html, width=120, javascript=js, resources={},
            base_url='https://fixture.invalid/', csp=[]))
    for width in [80, 200]:
        yield f'reflow_{width}', dict(command='resize', width=width)


if __name__ == '__main__':
    samples = {}
    for name, command in workloads():
        # Keep each comparison in its own process. An HTML-only request
        # should not include the cost of tearing down the previous JS realm.
        with spawn() as worker:
            try:
                if command['command'] == 'resize':
                    exchange(worker, 1, dict(workloads())['js'])
                for run in range(6):
                    if command['command'] == 'resize':
                        exchange(worker, 2 * run + 2, dict(command='resize', width=120))
                    row = exchange(worker, 2 * run + 3, command)
                    if run:
                        samples.setdefault(name, []).append(row)
            finally:
                worker.kill()
    print(json.dumps({name: {key: round(median(r[key] for r in rows), 2)
                             for key in rows[0]} for name, rows in samples.items()}, indent=2))
