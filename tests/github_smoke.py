"""Optional online acceptance: repository -> source directory -> Rust file.
Run after cargo build. This test intentionally depends on GitHub's current HTML.
"""
import re
import tempfile
from startup import Session

with tempfile.TemporaryDirectory(prefix='metis-github-') as data:
    session=Session(data)
    try:
        session.wait_for('Create profile')
        session.send(b'github-smoke\r')
        session.wait_for('Welcome to Metis')
        session.send(b'https://github.com/rust-lang/mdBook\r')
        session.wait_loaded('https://github.com/rust-lang/mdBook')
        # Wait for the document rather than the address/header being echoed.
        session.send(b'/src\r')
        session.wait_for('Found: src',timeout=30)
        match=re.search(r'\[(\d+)\]\s*src\b',session.screen_text())
        assert match, session.screen_text()
        session.send((match.group(1)+'\r').encode())
        session.wait_loaded('/tree/main/src')
        session.send(b'/main.rs\r')
        session.wait_for('Found: main.rs',timeout=30)
        match=re.search(r'\[(\d+)\]\s*main\.rs\b',session.screen_text())
        assert match,session.screen_text()
        session.send((match.group(1)+'\r').encode())
        session.wait_loaded('/blob/main/src/main.rs')
        session.send(b'/fn main\r')
        session.wait_for('Found: fn main',timeout=30)
        assert 'fn main' in session.screen_text(),session.screen_text()
        session.send(b'q')
        assert session.process.wait(timeout=5)==0
    finally:
        session.close()
print('PASS: live GitHub repository -> src directory -> main.rs -> find function')
