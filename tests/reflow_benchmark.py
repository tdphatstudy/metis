"""Compare sandboxed resizes with independent renders of locally captured HTML."""
import argparse
import hashlib
import json
from pathlib import Path
from statistics import median

from benchmark import measure, spawn


def benchmark(folder):
    request = dict(version=1, html=(folder / 'page.html').read_text(), javascript=False,
                   resources={}, base_url=(folder / 'url.txt').read_text().strip(), csp=[])
    # Isolate HTML/layout cost. No live requests, external CSS or script execution.
    def render(width):
        return dict(command='render', request=dict(request, width=width))

    expected = {}
    for width in (80, 120):
        with spawn() as worker:
            try:
                expected[width], _ = measure(worker, 1, render(width))
                assert expected[width] and expected[width]['lines']
            finally:
                worker.kill()
    samples = []
    with spawn() as worker:
        try:
            measure(worker, 1, render(120))
            for index, width in enumerate([80, 120] * 6, 2):
                page, row = measure(worker, index, dict(command='resize', width=width))
                assert page == expected[width], (folder.name, width, 'resize differs from fresh render')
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
    print(json.dumps({folder.name: benchmark(folder) for folder in parser.parse_args().folders}, indent=2))
