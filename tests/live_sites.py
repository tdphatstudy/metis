#!/usr/bin/env python3
"""Optional online check of the real sites listed in tests/sites.toml.

    cargo build --locked
    python3 tests/live_sites.py [SITE...]

Each site is loaded once with `metis --dump` (METIS_TEST_BINARY selects the
binary), three sites at a time. The exit status is nonzero if a site expected
to be `ok` failed. `login` and `blocked` rows are reported but do not change it.
Sites differ by region, time and network address, so this never gates a merge.
A bot challenge is recorded as it is; nothing here tries to get past one.
"""
import argparse
import concurrent.futures
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import tomllib
import unicodedata

ROOT = Path(__file__).resolve().parent.parent
SITES = Path(__file__).with_name('sites.toml')
BINARY = Path(os.environ.get('METIS_TEST_BINARY', ROOT / 'target/debug/metis'))
WIDTH = 120
PARALLEL = 3
STATES = ('ok', 'login', 'blocked')
LINK = re.compile(r'\[\d+\] [a-z][a-z0-9+.-]*:\S*')


def load_sites(path):
    with open(path, 'rb') as source:
        sites = tomllib.load(source).get('site', [])
    names = set()
    for site in sites:
        name = site.get('name')
        unknown = set(site) - {'name', 'url', 'expect', 'text', 'links', 'seconds'}
        if (not name or name in names or unknown or not site.get('url')
                or site.get('expect') not in STATES or not site.get('text')
                or not isinstance(site.get('links'), int)
                or not isinstance(site.get('seconds'), int) or site['seconds'] <= 0):
            raise SystemExit(f'{path.name}: invalid entry {name!r}')
        names.add(name)
        for pattern in site['text']:
            re.compile(pattern)
    if not sites:
        raise SystemExit(f'{path.name}: no sites')
    return sites


def split_dump(output):
    """The page text and the number of link targets listed after it."""
    lines = output.rstrip('\n').split('\n')
    end = len(lines)
    while end and LINK.fullmatch(lines[end - 1]):
        end -= 1
    return '\n'.join(lines[:end]), len(lines) - end


def dump(url, limit):
    """Run one load. A load still running at `limit` seconds is stopped."""
    command = [str(BINARY), '--dump', '--width', str(WIDTH), '--resource-mode', 'expanded', url]
    started = time.monotonic()
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as process:
        try:
            output, errors = process.communicate(timeout=limit)
            code = process.returncode
        except subprocess.TimeoutExpired:
            # SIGTERM first, so that metis removes its scratch directory.
            process.terminate()
            try:
                output, errors = process.communicate(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                output, errors = process.communicate()
            code = None
    return (code, output.decode('utf-8', 'replace'), errors.decode('utf-8', 'replace'),
            time.monotonic() - started)


def check(site):
    # Keep running past the site's limit, to tell a slow page from a blank one.
    code, output, errors, seconds = dump(site['url'], site['seconds'] * 2)
    body, links = split_dump(output)
    # An error message can itself be the evidence that a site blocks us.
    seen = unicodedata.normalize('NFC', body + '\n' + (errors if site['expect'] == 'blocked' else ''))
    # A phrase that wraps inside its column is still the same phrase.
    seen = ' '.join(seen.split())
    missing = [pattern for pattern in site['text']
               if not re.search(unicodedata.normalize('NFC', pattern), seen, re.I)]
    problems = []
    if code is None:
        problems.append('timed out')
    else:
        if code and site['expect'] != 'blocked':
            reason = errors.strip().splitlines()
            problems.append(reason[0][:80] if reason else f'exit status {code}')
        if seconds > site['seconds']:
            problems.append(f'slower than {site["seconds"]}s')
    if not problems or code == 0:
        if missing:
            problems.append('missing /' + '/, /'.join(missing) + '/')
        if links < site['links']:
            problems.append(f'{links} links, need {site["links"]}')
    return dict(site=site['name'], expect=site['expect'], passed=not problems, seconds=seconds,
                words=len(body.split()), links=links, detail='; '.join(problems))


def table(results):
    width = max(len('site'), *(len(result['site']) for result in results))
    print(f'{"site":<{width}}  expect   result  seconds  words  links  detail')
    for result in results:
        print(f'{result["site"]:<{width}}  {result["expect"]:<7}  '
              f'{"PASS" if result["passed"] else "FAIL":<6}  {result["seconds"]:>7.1f}  '
              f'{result["words"]:>5}  {result["links"]:>5}  {result["detail"]}'.rstrip())


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('sites', nargs='*', help='names from sites.toml (default: all)')
    args = parser.parse_args()
    sites = load_sites(SITES)
    unknown = set(args.sites) - {site['name'] for site in sites}
    if unknown:
        parser.error('unknown site: ' + ', '.join(sorted(unknown)))
    if args.sites:
        sites = [site for site in sites if site['name'] in args.sites]
    if not os.access(BINARY, os.X_OK):
        parser.error(f'{BINARY} is not there; run cargo build --locked or set METIS_TEST_BINARY')
    with concurrent.futures.ThreadPoolExecutor(PARALLEL) as pool:
        results = list(pool.map(check, sites))
    table(results)
    for state in STATES:
        group = [result for result in results if result['expect'] == state]
        if group:
            print(f'{state}: {sum(result["passed"] for result in group)}/{len(group)} passed')
    return int(any(result['expect'] == 'ok' and not result['passed'] for result in results))


if __name__ == '__main__':
    sys.exit(main())
