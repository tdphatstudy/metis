"""Compare sandboxed resizes with independent renders of locally captured HTML."""
import argparse
import hashlib
import json
from pathlib import Path
from statistics import median

from benchmark import measure, spawn
from startup import BINARY


def drawn(page):
    """What two renders of one document must agree on: everything but how long they took."""
    return {key: value for key, value in page.items() if key != 'timing'}


def benchmark(folder, binary):
    request = dict(version=1, html=(folder / 'page.html').read_text(), javascript=False,
                   resources={}, base_url=(folder / 'url.txt').read_text().strip(), csp=[])

    # Isolate HTML/layout cost. No live requests, external CSS or script execution.
    def render(width):
        return dict(command='render', request=dict(request, width=width))

    expected = {}
    for width in (80, 120):
        with spawn(binary) as worker:
            try:
                expected[width], _ = measure(worker, 1, render(width))
                assert expected[width] and expected[width]['lines']
                expected[width] = drawn(expected[width])
            finally:
                worker.kill()
    samples = []
    with spawn(binary) as worker:
        try:
            measure(worker, 1, render(120))
            for index, width in enumerate([80, 120] * 6, 2):
                page, row = measure(worker, index, dict(command='resize', width=width))
                assert drawn(page) == expected[width], (folder.name, width, 'resize differs from fresh render')
                if index > 3:
                    samples.append(row)
        finally:
            worker.kill()
    digest = hashlib.sha256(json.dumps(expected, sort_keys=True).encode()).hexdigest()
    return dict(sha256=digest, **{key: round(median(row[key] for row in samples), 2)
                                 for key in ('cpu_ms', 'wall_ms', 'settled_pss_kib')})


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('folders', type=Path, nargs='+', help='directories with page.html and url.txt')
    parser.add_argument('--baseline', type=Path, help='compare against this earlier Metis binary')
    args = parser.parse_args()
    results = {}
    for folder in args.folders:
        pair = {}
        if args.baseline:
            pair['before'] = benchmark(folder, args.baseline)
        pair['current'] = benchmark(folder, BINARY)
        if args.baseline:
            before, current = pair['before'], pair['current']
            if before['sha256'] != current['sha256']:
                raise ValueError(f'{folder}: page changed relative to baseline')
            pair['cpu_change_percent'] = round(100 * (current['cpu_ms'] / before['cpu_ms'] - 1), 1)
        results[str(folder)] = pair
    print(json.dumps(results, indent=2))
