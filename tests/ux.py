"""Reading, pointer and help behavior through the real TUI, sandbox and a local origin."""
import tempfile
import time
import threading
import tomllib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from startup import STRICT, Session, configure

PARAGRAPHS = 70


def page(body, title='Reading fixture'):
    return f'<html><head><title>{title}</title></head><body>{body}</body></html>'.encode()


def home():
    rows = ''.join(
        f"<p>Paragraph {n} with a <a href='/p{n}'>link {n}</a> and enough words to stay on one row.</p>"
        for n in range(PARAGRAPHS))
    return page('<h1>Hello Metis</h1>' + rows)


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == '/':
            body = home()
        elif self.path == '/dock':
            rows = ''.join(f'<p>Dock row {n} of the long article</p>' for n in range(80))
            body = page("<style>.chat{position:fixed;right:20px;bottom:20px}</style>"
                        "<div class=chat><a href='/ask'>Ask the assistant</a></div>" + rows)
        elif self.path == '/short':
            body = page("<h1>Short page</h1><p>Needle A</p><p>Needle B</p><p>Needle C</p>"
                        "<div style='position:fixed;right:0;bottom:0'><a href='/p8'>Ask here</a></div>")
        elif self.path == '/stack':
            body = page("<style>.chat{position:fixed;right:0;bottom:0}</style>"
                        + ''.join(f'<div class=chat>Chat {i}</div>' for i in range(3))
                        + ''.join(f'<p>Section {i}</p>' for i in range(80)))
        elif self.path == '/details':
            body = page("<details><summary><div>Languages</div></summary>"
                        "<a href='/p8'>Choose locale</a></details>"
                        "<details><summary id='locked'>Locked</summary>Should stay hidden</details>"
                        "<p id='result'>After menus</p>"
                        "<script>document.getElementById('locked').addEventListener('click', e => {"
                        "e.preventDefault();document.getElementById('result').textContent='Click cancelled';"
                        "});</script>")
        elif self.path == '/wide':
            body = page('<pre>START' + 'x' * 104 + 'END</pre>' +
                        ''.join(f'<p>Code row {n}</p>' for n in range(50)))
        elif self.path == '/player':
            body = page("<p>Clip title</p><div><p>Your browser can't play this video.</p><a href='/x'>Learn more</a></div>")
        elif self.path == '/big':
            body = page("<p id='r'>big script pending</p><script src='/big.js'></script>")
        elif self.path == '/big.js':
            # Over the 2 MB Standard budget, well inside the 24 MB Expanded one.
            body = b'document.getElementById("r").textContent="big script ran";\n' + (b'//' + b'x' * 78 + b'\n') * 30000
            self.send_response(200)
            self.send_header('Content-Type', 'text/javascript')
            self.end_headers()
            self.wfile.write(body)
            return
        elif self.path == '/form':
            body = page("<p>Search the fixture</p><form action='/p9'><input name='q'><input type='submit' value='Go'></form>")
        elif self.path.startswith('/p'):
            body = page(f'<p>Target page {self.path[2:]} opened</p>', 'Target')
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def status(session):
    """The second status row, where the reading position is drawn."""
    return session.screen_lines()[29]


def mouse(button, column, row, press=True):
    # SGR reports are 1-based; the browser converts them to cells.
    return f'\x1b[<{button};{column};{row}{"M" if press else "m"}'.encode()


def main():
    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f'http://127.0.0.1:{server.server_port}/'
    with tempfile.TemporaryDirectory(prefix='metis-ux-') as data:
        configure(data, 'ux', STRICT)
        session = Session(data)
        try:
            session.wait_for('Create profile')
            session.send(b'ux\r')
            session.wait_for('Welcome to Metis')
            assert b'\x1b[?1000h' in session.screen_bytes, 'mouse reporting is on by default'
            session.send((url + '\r').encode())
            session.wait_loaded(url)

            # The terminal's title bar follows the page, and nothing page-controlled reaches it raw.
            assert b'\x1b]0;Reading fixture - Metis\x07' in session.screen_bytes, 'window title'
            assert session.screen_bytes.count(b'\x1b[22;0t') == 1, 'title is saved once on start'

            # y copies the address through OSC 52 and says so.
            session.send(b'y')
            session.wait_for('Address copied')
            assert session.clipboard() == url, 'clipboard sequence'

            # The key reference is announced, and the reading position starts at the top.
            assert '? help' in session.screen_lines()[28], session.screen_lines()[28]
            session.wait_until(lambda: 'Top ·' in status(session), 10, 'top position')
            assert f'/{PARAGRAPHS + 1}' in status(session), status(session)

            session.send(b'\x1b[6~')
            session.wait_until(lambda: '%' in status(session), 10, 'page down percentage')
            page_down = status(session)
            session.send(b'\x1b[5~')
            session.wait_until(lambda: 'Top ·' in status(session), 10, 'page up')

            session.send(b'\x04')
            session.wait_until(lambda: status(session) != page_down and '%' in status(session), 10, 'half page')
            assert 'Download' not in session.screen_text(), 'Ctrl+D must not save the page'
            session.send(b'\x15')
            session.wait_until(lambda: 'Top ·' in status(session), 10, 'Ctrl+U back to top')

            session.send(b' ')
            session.wait_until(lambda: '%' in status(session), 10, 'Space pages down')
            session.send(b'G')
            session.wait_until(lambda: 'Bot ·' in status(session), 10, 'bottom')
            # The page stops with its last line at the bottom of the screen, not at the top of a blank one.
            session.wait_until(lambda: 'Paragraph 69' in session.screen_lines()[27], 10, 'last paragraph on the last row')
            assert 'Paragraph 50' in session.screen_text(), 'the rows above the last line stay on screen'
            session.send(b' ')
            session.send(b'j' * 5)
            time.sleep(0.3)
            assert 'Paragraph 69' in session.screen_lines()[27], 'paging and j stop at the end of the page'
            session.send(b'g')
            session.wait_until(lambda: 'Top ·' in status(session), 10, 'top again')
            session.send(b'\x1b[F')
            session.wait_until(lambda: 'Bot ·' in status(session), 10, 'End key')
            session.send(b'\x1b[H')
            session.wait_until(lambda: 'Top ·' in status(session), 10, 'Home key')

            # Selecting a link draws it in reverse video: the diff must repaint two links.
            session.send(b'\t')
            session.wait_until(lambda: '[2] /p1' in session.screen_lines()[28], 10, 'second link focused')
            assert b'\x1b[7m' in session.output, 'focused link is reversed'
            session.send(b'\x1b[Z')
            session.wait_until(lambda: '[1] /p0' in session.screen_lines()[28], 10, 'first link focused')

            # Search counts the matching rows, highlights them and steps both ways.
            session.send(b'/')
            session.wait_for('Find:')
            session.send(b'link 1\r')
            session.wait_until(lambda: 'Found: link 1 (1 of 11)' in status(session), 10, 'first match')
            # Black on yellow in the 256-color palette this terminal reports.
            assert b'38;5;0;48;5;3m' in session.output, 'matches are highlighted'
            session.send(b'n')
            session.wait_until(lambda: '(2 of 11)' in status(session), 10, 'next match')
            session.send(b'N')
            session.wait_until(lambda: '(1 of 11)' in status(session), 10, 'previous match')
            session.send(b'N')
            session.wait_until(lambda: '(11 of 11)' in status(session), 10, 'previous wraps to the last')
            session.send(b'/')
            session.wait_for('Find:')
            session.send(b'no such words\r')
            session.wait_until(lambda: 'No match: no such words' in status(session), 10, 'no match')
            session.send(b'\x1b')
            session.send(b'g')
            session.wait_until(lambda: 'Top ·' in status(session), 10, 'top after search')

            # The wheel scrolls three rows per notch and stays inside the page.
            session.send(mouse(65, 10, 12) * 4)
            session.wait_until(lambda: '%' in status(session), 10, 'wheel down')
            session.send(mouse(64, 10, 12) * 8)
            session.wait_until(lambda: 'Top ·' in status(session), 10, 'wheel up')

            # A click follows the link under the pointer. "Paragraph 0 with a " is 19 cells,
            # so the marker starts at 1-based column 20; line 1 is the first paragraph.
            session.send(mouse(0, 22, 4) + mouse(0, 22, 4, press=False))
            session.wait_for('Target page 0 opened')
            session.send(b'\x1b[1;3D')
            session.wait_for('Hello Metis')

            # A click on the address box starts editing instead of following anything.
            session.send(mouse(0, 5, 2) + mouse(0, 5, 2, press=False))
            session.wait_for('Address — Enter opens')
            session.send(b'\x1b')
            # A lone Esc and the next escape sequence must not arrive in one read.
            session.wait_until(lambda: 'Address — Enter opens' not in session.screen_text(), 10, 'address closed')

            # Back returns to where the page was left; a new visit to the same address starts at the top.
            session.send(b'\x1b[6~')
            session.wait_until(lambda: '%' in status(session), 10, 'scrolled before leaving')
            left_at = status(session)
            session.send(('\x0c' + url + 'p5\r').encode())
            session.wait_for('Target page 5 opened')
            session.send(b'\x1b[1;3D')
            session.wait_for('Paragraph')
            session.wait_until(lambda: status(session) == left_at, 10, 'back restores the reading position')
            session.send(b'r')
            session.wait_until(lambda: status(session) == left_at and 'Loading' not in session.screen_text(), 10, 'reload keeps the position')
            session.send(('\x0c' + url + '\r').encode())
            session.wait_until(lambda: 'Top ·' in status(session), 10, 'visiting the address again starts at the top')

            # Ctrl+L shows this page's address, selected: typing replaces it, Right keeps it for editing.
            session.send(b'\x0c')
            session.wait_for('Address — Enter opens')
            assert url in session.screen_lines()[1], session.screen_lines()[1]
            assert b'\x1b[7m' in session.output, 'the selected address is drawn in reverse video'
            session.send(b'\x1b[C')
            session.send(b'p3\r')
            session.wait_for('Target page 3 opened')
            session.send(b'\x1b[1;3D')
            session.wait_for('Hello Metis')
            session.send(b'\x0c')
            session.wait_for('Address — Enter opens')
            session.send(b'\x7f')
            session.wait_until(lambda: url not in session.screen_lines()[1], 10, 'backspace clears the selected address')
            session.send(b'\x1b')
            session.wait_until(lambda: 'Address — Enter opens' not in session.screen_text(), 10, 'address closed')
            session.send(b'o')
            session.wait_for('Address — Enter opens')
            assert url in session.screen_lines()[1], 'o also shows the address'
            session.send(b'\x1b')
            session.wait_until(lambda: 'Address — Enter opens' not in session.screen_text(), 10, 'address closed again')

            # The caret edits inside the address: Left/Right, Home/End, Delete and Backspace.
            def address():
                return session.screen_lines()[1].split('› ', 1)[-1].split('Address — Enter opens')[0].strip()
            session.send(b'\x0c')
            session.wait_for('Address — Enter opens')
            session.send(b'xyz')
            session.wait_until(lambda: address() == 'xyz', 10, 'typed over the selection')
            session.send(b'\x1b[D\x1b[D')
            session.send(b'Q')
            session.wait_until(lambda: address() == 'xQyz', 10, 'inserted before y')
            session.send(b'\x1b[3~')
            session.wait_until(lambda: address() == 'xQz', 10, 'Delete removed y')
            session.send(b'\x7f')
            session.wait_until(lambda: address() == 'xz', 10, 'Backspace removed Q')
            session.send(b'\x1b[F!')
            session.wait_until(lambda: address() == 'xz!', 10, 'End then type')
            session.send(b'\x1b[H>')
            session.wait_until(lambda: address() == '>xz!', 10, 'Home then type')
            session.send(b'\x1b[C\x1b[C\x1b[C\x1b[C\x1b[C\x1b[C\x1b[3~\x1b[3~')
            session.wait_until(lambda: address() == '>xz!', 10, 'Right and Delete stop at the end')
            session.send(b'\x1b')
            session.wait_until(lambda: 'Address — Enter opens' not in session.screen_text(), 10, 'address closed after editing')

            # A refused connection explains itself, keeps the raw cause and says what to do next.
            session.send(b'\x0chttp://127.0.0.1:1/\r')
            session.wait_for('Unable to load page: The server refused the connection.')
            session.wait_for('Press r to try again or Ctrl+L to change the address.')
            session.wait_for('Details: error sending request')
            session.send(b'\x1b[1;3D')
            session.wait_for('Hello Metis')

            # The tab strip marks the active tab; a click or Shift+F6 changes it.
            assert '> 1: Reading fixture' in session.screen_lines()[0], session.screen_lines()[0]
            session.send(b'\x14')
            session.wait_until(lambda: '> 2:' in session.screen_lines()[0], 10, 'second tab active')
            assert '1: Reading fixture' in session.screen_lines()[0]
            session.send(mouse(0, 3, 1) + mouse(0, 3, 1, press=False))
            session.wait_until(lambda: '> 1: Reading fixture' in session.screen_lines()[0], 10, 'tab click')
            session.wait_for('Hello Metis')
            session.send(b'\x1b[17;2~')
            session.wait_until(lambda: '> 2:' in session.screen_lines()[0], 10, 'Shift+F6 goes back a tab')
            session.send(b'\x17')
            session.wait_until(lambda: '2:' not in session.screen_lines()[0], 10, 'tab closed')
            session.wait_for('Hello Metis')

            # O opens the focused link in a new tab and leaves this page where it was.
            session.send(b'\t')
            session.send(b'O')
            session.wait_until(lambda: '> 2:' in session.screen_lines()[0], 10, 'link opened in a second tab')
            session.wait_for('Target page 1 opened')
            assert '1: Reading fixture' in session.screen_lines()[0], session.screen_lines()[0]
            session.send(b'\x1b[17;2~')
            session.wait_until(lambda: '> 1:' in session.screen_lines()[0], 10, 'back to the first tab')
            session.wait_for('Hello Metis')
            session.send(b'\x1b[17~')
            session.wait_until(lambda: '> 2:' in session.screen_lines()[0], 10, 'second tab again')
            session.send(b'\x17')
            session.wait_until(lambda: '2:' not in session.screen_lines()[0], 10, 'opened tab closed')
            session.wait_for('Hello Metis')

            # The numeric shortcut never activates the previously focused link.
            session.send(b'12')
            session.wait_for('O new tab')
            session.send(b'O')
            session.wait_for('Target page 11 opened')
            session.wait_loaded(url + 'p11')
            session.send(b'\x17')
            session.wait_for('Hello Metis')
            session.send(b'9999O')
            session.wait_for('Link number is not on this page')
            assert '2:' not in session.screen_lines()[0]

            # A form control is not a link: O refuses it and opens nothing.
            session.send(('\x0c' + url + 'form\r').encode())
            session.wait_for('Search the fixture')
            session.send(b'1O')
            session.wait_for('Only plain links open in a new tab')
            assert '2:' not in session.screen_lines()[0]
            session.send(b'\t')
            session.send(b'O')
            session.wait_for('Only plain links open in a new tab')
            assert '2:' not in session.screen_lines()[0], session.screen_lines()[0]
            session.send(b'\x1b[1;3D')
            session.wait_for('Hello Metis')

            # Help opens from F1 and from ?, scrolls and closes without leaving the page.
            session.send(b'\x1bOP')
            session.wait_for('Metis keys')
            session.wait_for('Ctrl+D/U')
            session.send(b'\x1b')
            session.wait_until(lambda: 'Metis keys' not in session.screen_text(), 10, 'help closed')
            session.send(b'?')
            session.wait_for('Metis keys')
            session.send(b'?')
            session.wait_until(lambda: 'Metis keys' not in session.screen_text(), 10, 'help toggled')
            assert 'Hello Metis' in session.screen_text()

            # A launcher fixed to the bottom-right corner stays on the last row of the screen
            # while the page scrolls above it, and is still a link.
            session.send(('\x0c' + url + 'dock\r').encode())
            session.wait_for('Dock row 0')
            def dock_row():
                return [i for i, l in enumerate(session.screen_lines()) if 'Ask the assistant' in l]
            session.wait_until(lambda: dock_row() == [27], 10, 'launcher on the last page row at the top')
            session.send(b'\x04')
            session.wait_until(lambda: 'Dock row 0 ' not in session.screen_text(), 10, 'scrolled down')
            assert dock_row() == [27], dock_row()
            session.send(b'G')
            session.wait_until(lambda: 'Dock row 79' in session.screen_text(), 10, 'bottom of the article')
            assert dock_row() == [27] and 'Dock row 79' in session.screen_lines()[26], session.screen_lines()[24:28]
            assert 'Ask the assistant' in session.screen_lines()[27].replace('\u2588', ' ')
            assert session.screen_lines()[27].rstrip().endswith('Ask the assistant'), 'right aligned'
            session.send(b'g')
            session.send(b'\t')
            time.sleep(0.3)
            session.send(b'\r')
            session.wait_for('/ask')
            session.send(b'\x1b[1;3D')
            session.wait_for('Dock row 0')

            # Only the painted dock is clickable. Its original line in the gap is blank.
            session.send(('\x0c' + url + 'short\r').encode())
            session.wait_until(lambda: 'Ask here' in session.screen_lines()[27], label='short dock')
            assert not session.screen_lines()[8].strip()
            session.send(mouse(0, 105, 7) + mouse(0, 105, 7, False))
            session.send(b'/Needle\r')
            session.wait_for('Found: Needle (1 of 3)')
            for key, ordinal in [(b'n', 2), (b'n', 3), (b'n', 1), (b'N', 3), (b'N', 2)]:
                session.send(key)
                session.wait_for(f'Found: Needle ({ordinal} of 3)')
                assert 'Short page' in session.screen_text()
            session.send(mouse(0, 105, 28) + mouse(0, 105, 28, False))
            session.wait_for('Target page 8 opened')

            # Three pinned lines leave 23 rows to read. Page keys overlap by one.
            session.send(('\x0c' + url + 'stack\r').encode())
            session.wait_until(lambda: 'Section 22' in session.screen_lines()[24], label='stacked dock')
            for key, top in [(b' ', 22), (b'\x1b[6~', 44), (b'\x1b[5~', 22),
                             (b'\x04', 33), (b'\x15', 22), (b'G', 57)]:
                session.send(key)
                session.wait_until(lambda: session.screen_lines()[2].strip() == f'Section {top}',
                                   label=f'page starts at {top}')
                assert 'Chat 2' in session.screen_lines()[27]
            session.send(b'/Section 7\r')
            session.wait_for('Found: Section 7 (2 of 11)')
            session.send(b'n')
            session.wait_for('Found: Section 7 (3 of 11)')
            assert 'Section 59' in session.screen_text()

            # Disclosures are numbered actions. They can be cancelled by the page.
            session.send(('\x0c' + url + 'details\r').encode())
            session.wait_for('[1]+ Languages')
            assert 'Choose locale' not in session.screen_text()
            session.send(b'O')
            session.wait_for('Only plain links open in a new tab')
            session.send(b'\r')
            session.wait_for('[2]Choose locale')
            row = next(i for i, line in enumerate(session.screen_lines()) if '[1]- Languages' in line)
            session.send(mouse(0, 5, row + 1))
            session.wait_for('[1]+ Languages')
            assert 'Choose locale' not in session.screen_text()
            session.send(b'\t\r')
            session.wait_for('Click cancelled')
            assert 'Should stay hidden' not in session.screen_text()

            # A 112-cell line in a 110-cell terminal pans by exactly two cells.
            session.send(('\x0c' + url + 'wide\r').encode())
            session.wait_for('START')
            session.send(b'\x1b[C' * 3 + b'b')
            session.wait_for('Bookmark saved')
            assert session.screen_lines()[2] == 'ART' + 'x' * 104 + 'END'
            session.send(b'GH')
            session.wait_for('Welcome to Metis')
            assert url not in address()
            session.send(b'E')
            session.wait_for('Open a page first')
            session.send(b'\x1b[1;3D')
            session.wait_for('Code row 49')
            session.send(b'\x1b[CB')
            session.wait_for('Bookmarks — 1 site')
            assert url not in address()
            session.send(b'O')
            session.wait_for('START')
            assert '> 2:' in session.screen_lines()[0]
            session.send(b'\x17')
            session.wait_for('Bookmarks — 1 site')
            session.send(b'\r')
            session.wait_for('START')

            # A player that refuses to run says that mpv can play the page, not only "update your browser".
            session.send(('\x0c' + url + 'player\r').encode())
            session.wait_for("The page's own video player cannot run in Metis")
            session.wait_for('p plays this page in mpv')

            # A page that lost a script to the Standard budget says so, and E reopens it in Expanded mode.
            session.send(('\x0c' + url + 'big\r').encode())
            session.wait_for('big script pending')
            session.wait_for('E reopens in Expanded mode')
            session.send(b'\x14')
            session.wait_until(lambda: '> 2:' in session.screen_lines()[0], 10, 'second tab for the refusal')
            session.send(b'\x1b')
            session.wait_until(lambda: 'Address — Enter opens' not in session.screen_text(), 10, 'address closed on the second tab')
            session.send(b'E')
            session.wait_for('Close the other tabs first')
            session.send(b'\x17')
            session.wait_until(lambda: '2:' not in session.screen_lines()[0], 10, 'second tab closed')
            session.wait_for('big script pending')
            session.send(b'E')
            session.wait_for('big script ran', timeout=30)
            session.wait_for('· Expanded ›')
            session.send(b'E')
            session.wait_for('Already in Expanded mode')

            # H returns to the built-in home page.
            session.send(b'H')
            session.wait_for('Welcome to Metis')

            # The mouse can be switched off, and the choice is saved with the profile.
            session.send(b's')
            session.wait_for('Settings')
            session.send(b'j' * 10 + b'\r')
            session.wait_for('Mouse: off')
            assert b'\x1b[?1000l' in session.output, 'mouse reporting is released'
            config = next(Path(data).rglob('config.toml'))
            assert tomllib.loads(config.read_text())['mouse'] is False
            session.send(b'\x1b')
            session.wait_until(lambda: 'Up/Down selects' not in session.screen_text(), 10, 'settings closed')
            session.send(b'q')
            assert session.wait_exit() == 0
            assert b'\x1b[?1000l' in session.output + session.screen_bytes
        finally:
            session.close()
    print('PASS: disclosure actions, home and bookmark navigation, horizontal limits, scroll position, paging above a stacked dock, empty gaps and pinned clicks, link focus, search on short and long pages, wheel, click, tabs, help, window title, address copy, open in new tab, editable address with a caret, load failures, scroll restore, Expanded reopen and mouse setting')


if __name__ == '__main__':
    main()
