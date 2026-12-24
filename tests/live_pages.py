"""Optional live rendering checks through Metis. Sites can vary by region and time."""
import argparse
import json
from pathlib import Path
import re
import sys
import tempfile
import time

from startup import Session


def youtube_result(rows):
    # Capture the number next to a visible result title, never the query form.
    for row in rows:
        match = re.search(r'\[(\d+)\]\s*[^\[\]]*\brust\b', row, re.I)
        if match:
            return match.group(1)
    return None


def youtube_watch(session, shortcut):
    number = youtube_result(session.screen_lines()[4:28])
    assert number
    session.send(number.encode() + shortcut)
    session.wait_loaded('www.youtube.com/watch?v=', timeout=90)
    session.wait_until(lambda: re.search(r'https://www\.youtube\.com/watch\?v=[\w-]+',
                                          session.screen_lines()[1])
                       and '[video]' in '\n'.join(session.screen_lines()[4:28]),
                       60, 'watch URL and video element')
    if shortcut == b'L':
        assert '> 1:' in session.screen_lines()[0] and '2:' not in session.screen_lines()[0]
        session.send(b'\x1b[1;3D')
        session.wait_loaded('www.youtube.com/results?search_query=rust', timeout=90)
        session.wait_until(lambda: youtube_result(session.screen_lines()[4:28]), 60,
                           'results after Back in the same tab')
    if shortcut == b'O':
        assert '> 2:' in session.screen_lines()[0]
        session.send(b'\x17')
        session.wait_loaded('www.youtube.com/results?search_query=rust')
        session.wait_until(lambda: youtube_result(session.screen_lines()[4:28]), 60,
                           'original results after closing the second tab')


def google_result(rows):
    # A numbered result title or link. The "unusual traffic" CAPTCHA page has neither.
    return any(re.search(r'\[\d+\]\s*[^\[\]]*\brust\b', row, re.I) for row in rows)


def todo_input(rows):
    body = '\n'.join(rows)
    return '[What needs to be done?]' in body


def todo_task(session):
    """Require a state update after each interaction, including controlled checkboxes."""
    def activate(pattern):
        match = re.search(r'\[(\d+)\]\s*' + pattern, session.screen_text())
        assert match, 'Missing numbered TodoMVC control'
        session.send((match.group(1) + '\r').encode())

    activate(r'\[What needs to be done\?\]')
    session.wait_for('Enter applies')
    session.send(b'Metis todo\r')
    session.wait_until(lambda: 'Toggle All Input' in session.screen_text()
                       or 'Mark all as complete' in session.screen_text(), label='task toggle')
    session.send(b'G')
    session.wait_for('1 item left')
    session.wait_for('Metis todo')
    activate(r'\[ \]\s*(?:Toggle All Input|Mark all as complete)')
    session.wait_for('Clear completed')

    def check_task(done):
        marker = 'x' if done else ' '
        session.wait_until(lambda: re.search(r'\[' + marker + r'\]\s*Metis todo', session.screen_text()),
                           label='checked task' if done else 'active task')

    check_task(True)
    activate(r'\[x\]\s*Metis todo')
    check_task(False)
    session.wait_for('1 item left')
    activate(r'\[ \]\s*Metis todo')
    check_task(True)
    session.wait_for('Clear completed')
    activate('Clear completed')
    session.wait_until(lambda: 'Metis todo' not in session.screen_text()
                       and todo_input(session.screen_lines()[4:28]), label='empty task list and reset input')


TODOS = {
    'react': 'react/dist/', 'vue': 'vue/dist/', 'svelte': 'svelte/dist/',
    'preact': 'preact/dist/', 'angular': 'angular/dist/browser/',
    'ember': 'emberjs/todomvc/dist/', 'backbone': 'backbone/dist/',
    'redux': 'react-redux/dist/',
}


PAGES = {
    'google': ('https://www.google.com/search?q=rust+programming+language&hl=vi', google_result),
    **{key: ('https://todomvc.com/examples/' + path, todo_input) for key, path in TODOS.items()},
    'youtube': ('https://www.youtube.com/results?search_query=rust+programming', youtube_result),
    'youtube-direct': ('https://www.youtube.com/results?search_query=rust+programming', youtube_result),
    'youtube-watch': ('https://www.youtube.com/results?search_query=rust+programming', youtube_result),
    'youtube-enter': ('https://www.youtube.com/results?search_query=rust+programming', youtube_result),
}


def default_search():
    """Search from a fresh profile in Standard mode, read a result, then go Back."""
    with tempfile.TemporaryDirectory(prefix='metis-search-') as data:
        session = Session(data)
        try:
            session.wait_for('Create profile')
            session.send(b'search-test\r')
            session.wait_for('Welcome to Metis')
            session.send(b'rust programming language\r')
            session.wait_loaded('duckduckgo.com/')
            result = re.compile(r'\[(\d+)\]\s*Rust \(programming language\)')
            match = result.search(session.screen_text())
            assert match, 'Missing Wikipedia result'
            session.send((match[1] + '\r').encode())
            session.wait_loaded('en.wikipedia.org/wiki/Rust_(programming_language)')
            session.send(b'/memory safety\r')
            session.wait_for('Found: memory safety')
            session.send(b'\x1b[1;3D')
            session.wait_loaded('duckduckgo.com/')
            session.wait_until(lambda: result.search(session.screen_text()), label='results after Back')
            session.send(b'q')
            assert session.wait_exit() == 0
            print('PASS: search in standard mode', flush=True)
        finally:
            session.close()


def check(name):
    if name == 'search':
        return default_search()
    url, rendered = PAGES[name]
    with tempfile.TemporaryDirectory(prefix='metis-live-') as data:
        session = Session(data, extra_args=['--resource-mode', 'expanded'])
        try:
            session.wait_for('Create profile')
            session.send(b'live-test\r')
            session.wait_for('Welcome to Metis')
            session.send((url + '\r').encode())
            if name == 'google':
                session.wait_until(lambda: '/sorry/' in session.screen_lines()[1]
                                   or google_result(session.screen_lines()[4:28]), 60, 'search result')
                if '/sorry/' in session.screen_lines()[1]:
                    raise AssertionError('Google redirected to a traffic challenge')
            else:
                session.wait_loaded(url, timeout=45)
            if name in TODOS:
                # The dynamically inserted learn bar can push the app below the fold.
                session.wait_for('Source', timeout=30)
                session.send(b'/What needs to be done?\r')
                session.wait_for('Found: What needs to be done?')
            session.wait_until(lambda: rendered(session.screen_lines()[4:28]), 60, name)
            actions = {'youtube-watch': b'O', 'youtube-direct': b'L', 'youtube-enter': b'\r'}
            if name in actions:
                youtube_watch(session, actions[name])
            if name in TODOS:
                todo_task(session)
                session.send(b'\x1b[19~')
                session.wait_for('No document warnings')
                session.send(b'\x1b')
                session.wait_until(lambda: 'Page diagnostics' not in session.screen_text()
                                   and todo_input(session.screen_lines()[4:28]))
            session.send(b'q')
            assert session.wait_exit() == 0
            print(f'PASS: {name} in expanded mode', flush=True)
        finally:
            session.close()


def run(sites):
    results = []
    expanded = (key for name in sites for key in (TODOS if name == 'todos' else [name]))
    for site in dict.fromkeys(expanded):
        started = time.monotonic()
        try:
            check(site)
            status = 'passed'
        except Exception as error:
            status = 'failed'
            # A PTY dump can contain a public IP or a redirect token.
            message = ''
            if isinstance(error, AssertionError):
                reason = str(error)
                if reason.startswith('Missing '):
                    message = reason.partition(': ')[0][:140]
                elif reason == 'Google redirected to a traffic challenge':
                    message = reason
            print(f'FAIL: {site} ({type(error).__name__}) {message}', file=sys.stderr, flush=True)
        results.append(dict(site=site, status=status, seconds=round(time.monotonic() - started, 2)))
    return results


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('sites', choices=[*PAGES, 'todos', 'search'], nargs='+')
    parser.add_argument('--report', type=Path, help='Write per-site results and wall times as JSON')
    args = parser.parse_args()
    results = run(args.sites)
    if args.report:
        args.report.write_text(json.dumps(results, indent=2) + '\n')
    passed = sum(result['status'] == 'passed' for result in results)
    print(f'{passed}/{len(results)} live checks passed')
    sys.exit(int(passed != len(results)))
