"""Optional live rendering checks through Metis. Sites can vary by region and time."""
import argparse
import re
import tempfile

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
                                          session.screen_lines()[2])
                       and '[video]' in '\n'.join(session.screen_lines()[4:28]),
                       60, 'watch URL and video element')
    if shortcut == b'O':
        assert '> 2:' in session.screen_lines()[0]
        session.send(b'\x17')
        session.wait_loaded('www.youtube.com/results?search_query=rust')
        session.wait_until(lambda: youtube_result(session.screen_lines()[4:28]), 60,
                           'original results after closing the second tab')


def google_result(rows):
    # A numbered result title or link. The "unusual traffic" CAPTCHA page has neither.
    return any(re.search(r'\[\d+\]\s*[^\[\]]*\brust\b', row, re.I) for row in rows)


def react_input(rows):
    body = '\n'.join(rows)
    return '[What needs to be done?]' in body


def react_task(session):
    """Require a state update after each interaction, including controlled checkboxes."""
    def activate(pattern):
        match = re.search(r'\[(\d+)\]\s*' + pattern, session.screen_text())
        assert match, session.screen_text()
        session.send((match.group(1) + '\r').encode())

    activate(r'\[What needs to be done\?\]')
    session.wait_for('Enter applies')
    session.send(b'Metis todo\r')
    session.wait_for('Toggle All Input')
    session.send(b'G')
    session.wait_for('1 item left')
    session.wait_for('Metis todo')
    activate(r'\[ \] Toggle All Input')
    session.wait_for('Clear completed')
    session.wait_for('[x] Metis todo')
    activate('Clear completed')
    session.wait_until(lambda: 'Metis todo' not in session.screen_text()
                       and react_input(session.screen_lines()[4:28]))


PAGES = {
    'google': ('https://www.google.com/search?q=rust+programming+language&hl=vi', google_result),
    'react': ('https://todomvc.com/examples/react/dist/', react_input),
    'youtube': ('https://www.youtube.com/results?search_query=rust+programming', youtube_result),
    'youtube-watch': ('https://www.youtube.com/results?search_query=rust+programming', youtube_result),
}


def check(name):
    url, rendered = PAGES[name]
    with tempfile.TemporaryDirectory(prefix='metis-live-') as data:
        session = Session(data, extra_args=['--resource-mode', 'expanded'])
        try:
            session.wait_for('Create profile')
            session.send(b'live-test\r')
            session.wait_for('Welcome to Metis')
            session.send((url + '\r').encode())
            session.wait_loaded(url, timeout=45)
            if name == 'react':
                # The dynamically inserted learn bar can push the app below the fold.
                session.wait_for('Source', timeout=30)
                session.send(b'/What needs to be done?\r')
                session.wait_for('Found: What needs to be done?')
            session.wait_until(lambda: rendered(session.screen_lines()[4:28]), 60, name)
            if name == 'youtube-watch':
                youtube_watch(session, b'O')
            if name == 'react':
                react_task(session)
                session.send(b'\x1b[19~')
                session.wait_for('No document warnings')
                session.send(b'\x1b')
                session.wait_until(lambda: 'Page diagnostics' not in session.screen_text()
                                   and react_input(session.screen_lines()[4:28]))
            session.send(b'q')
            assert session.wait_exit() == 0
            outcome = {'react': 'created, completed and cleared one React task',
                       'google': 'Google result visible', 'youtube': 'YouTube result visible',
                       'youtube-watch': 'opened a result in a new tab, saw the video element and returned to results'}[name]
            print(f'PASS: {outcome} in expanded mode', flush=True)
        finally:
            session.close()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('sites', choices=PAGES, nargs='+')
    for site in parser.parse_args().sites:
        check(site)
