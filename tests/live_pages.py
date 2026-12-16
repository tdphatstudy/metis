"""Optional live rendering checks through Metis. Sites can vary by region and time."""
import argparse
import re
import tempfile

from startup import Session


def youtube_result(rows):
    # Exclude the window title, address bar, query box and unnumbered heading.
    return any(re.search(r'\[\d+\]\s*[^\[\]]*\brust\b', row, re.I) for row in rows)


def react_input(rows):
    body = '\n'.join(rows)
    return '[What needs to be done?]' in body


PAGES = {
    'react': ('https://todomvc.com/examples/react/dist/', react_input),
    'youtube': ('https://www.youtube.com/results?search_query=rust+programming', youtube_result),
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
            if name == 'react':
                session.send(b'\x1b[19~')
                session.wait_for('No document warnings')
                session.send(b'\x1b')
                session.wait_for('[What needs to be done?]')
            session.send(b'q')
            assert session.wait_exit() == 0
            print(f'PASS: {name} visible in expanded mode', flush=True)
        finally:
            session.close()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('sites', choices=PAGES, nargs='+')
    for site in parser.parse_args().sites:
        check(site)
