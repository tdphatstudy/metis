"""Optional online acceptance: repository -> source directory -> Rust file.
Run after cargo build. This test intentionally depends on GitHub's current HTML.
"""
import argparse
import re
import tempfile
from startup import Session

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--expanded', action='store_true', help='use the larger resource budget')
args = parser.parse_args()


def wait_for_page(session, address):
    session.wait_loaded(address, timeout=60 if args.expanded else 30)
    assert 'Unable to load page:' not in session.screen_text(), session.screen_text()


with tempfile.TemporaryDirectory(prefix='metis-github-') as data:
    session=Session(data, extra_args=['--resource-mode', 'expanded'] if args.expanded else [])
    try:
        session.wait_for('Create profile')
        session.send(b'github-smoke\r')
        session.wait_for('Welcome to Metis')
        session.send(b'https://github.com/rust-lang/mdBook\r')
        wait_for_page(session, 'https://github.com/rust-lang/mdBook')
        # Wait for the document rather than the address/header being echoed.
        session.send(b'/src\r')
        session.wait_for('Found: src',timeout=30)
        match=re.search(r'\[(\d+)\]\s*src\b',session.screen_text())
        assert match, session.screen_text()
        session.send((match.group(1)+'\r').encode())
        wait_for_page(session, '/tree/main/src')
        session.send(b'/main.rs\r')
        session.wait_for('Found: main.rs',timeout=30)
        match=re.search(r'\[(\d+)\]\s*main\.rs\b',session.screen_text())
        assert match,session.screen_text()
        session.send((match.group(1)+'\r').encode())
        wait_for_page(session, '/blob/main/src/main.rs')
        session.send(b'/fn main\r')
        session.wait_for('Found: fn main',timeout=30)
        assert 'fn main' in session.screen_text(),session.screen_text()
        session.send(b'q')
        assert session.process.wait(timeout=5)==0
    finally:
        session.close()
print('PASS: live GitHub repository -> src directory -> main.rs -> find function')
