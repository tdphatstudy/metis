"""Measure one changing paragraph among unchanged rows in the sandbox."""
import argparse
import hashlib
import json
from pathlib import Path
from statistics import median

from benchmark import measure, spawn
from startup import BINARY


def digest(page):
    return hashlib.sha256(json.dumps(page, sort_keys=True).encode()).digest()


def run(binary, count, blocks):
    rows = ''.join(f'<p>Row {n} with ordinary wrapping text and Unicode 日本語</p>'
                   for n in range(count))
    if blocks:
        rows = ''.join(f'<section><p>Row {n} with <b>Unicode 日本語</b></p><p>Another line</p></section>'
                       for n in range(count))
    script = """<script>
        let n=0;
        document.querySelector('button').onclick=()=>{
          document.getElementById('value').textContent='Counter '+(++n);
        };
        </script>"""
    if blocks:
        rows = '<article><p id="extra">Total 0</p></article>' + rows
        script = script.replace('};', "document.getElementById('extra').textContent='Total '+n;};")
    html = '<button>Change</button><p id="value">Counter 0</p>' + rows + script
    request = dict(version=1, html=html, width=48, javascript=True, resources={},
                   base_url='https://fixture.invalid/', csp=[])
    with spawn(binary) as worker:
        try:
            page, _ = measure(worker, 1, dict(command='render', request=request))
            assert page and not page['warnings'] and len(page['links']) == 1
            target = page['links'][0]['node_id']
            frames = [digest(page)]
            samples = []
            for n in range(1, 13):
                command = dict(command='event', width=48, kind='click', target=target, value=None)
                page, row = measure(worker, n + 1, command)
                assert page and not page['warnings'] and f'Counter {n}' in page['lines']
                assert f'Row {count - 1} ' in ' '.join(page['lines'])
                if blocks:
                    assert f'Total {n}' in page['lines']
                frames.append(digest(page))
                if n > 2:
                    samples.append(row)
            return frames, {key: round(median(s[key] for s in samples), 2)
                          for key in ('cpu_ms', 'wall_ms', 'settled_pss_kib')}
        finally:
            worker.kill()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--baseline', type=Path)
    parser.add_argument('--rows', type=int, default=500)
    parser.add_argument('--blocks', action='store_true',
                        help='update two counters among independent text sections')
    args = parser.parse_args()
    result = {}
    if args.baseline:
        original, result['before'] = run(args.baseline, args.rows, args.blocks)
    final, result['current'] = run(BINARY, args.rows, args.blocks)
    if args.baseline:
        assert final == original, 'rendered pages differ from baseline'
    print(json.dumps(result, indent=2))
