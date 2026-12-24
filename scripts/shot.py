#!/usr/bin/env python3
"""Screenshot a live Metis session in a pseudo-terminal as PNG images.

    scripts/shot.py OUT.png URL SECONDS [KEYS...]

Writes OUT0.png after SECONDS, then OUT1.png, ... after each of KEYS (escapes such
as '\\r' or '\\x1b' are understood). SIZE=ROWSxCOLUMNS sets the terminal (40x120),
ARGS adds command line options. Needs Pillow and a monospace TrueType font.
This is a development tool: it draws what the terminal would show, approximately.
It does not draw Sixel or Kitty images.
"""
import fcntl, glob, os, re, select, signal, struct, sys, tempfile, termios, time, unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tests"))
os.environ.setdefault("METIS_TEST_BINARY", str(ROOT / "target/fast/metis"))
from startup import Session  # noqa: E402  (reads METIS_TEST_BINARY when imported)

BASE = [(0, 0, 0), (205, 49, 49), (13, 188, 121), (229, 229, 16),
        (36, 114, 200), (188, 63, 188), (17, 168, 205), (229, 229, 229)]
QUADRANTS = " ▘▝▀▖▌▞▛▗▚▐▜▄▙▟█"
CELL = (9, 18)
ESCAPES = re.compile(
    r"\x1b\[([?>=]?[\d;:]*)([ -/]*[@-~])|\x1b[P_\]].*?(?:\x1b\\|\x07)|\x1b.|[\x00-\x1f]|[^\x00-\x1f]",
    re.S,
)


def indexed(n):
    if n < 16:
        return BASE[n % 8]
    if n > 231:
        return ((n - 232) * 10 + 8,) * 3
    steps = [0, 95, 135, 175, 215, 255]
    n -= 16
    return (steps[n // 36], steps[n // 6 % 6], steps[n % 6])


class Screen:
    """The few control sequences Metis uses to paint."""

    def __init__(self, width, height):
        self.width, self.height = width, height
        self.x = self.y = 0
        self.clear()
        self.reset()

    def clear(self):
        self.cells = [[(" ", None, None, frozenset())] * self.width for _ in range(self.height)]

    def reset(self):
        self.fg = self.bg = None
        self.attributes = set()

    def feed(self, data):
        for match in ESCAPES.finditer(data.decode("utf-8", "replace")):
            token = match[0]
            if match[2]:
                self.control([int(x) if x.isdigit() else 0 for x in re.split("[;:]", match[1])], match[2])
            elif token == "\n":
                self.y = min(self.y + 1, self.height - 1)
            elif token == "\r":
                self.x = 0
            elif token >= " ":
                self.put(token)

    def control(self, params, command):
        if command == "H":
            self.y = max(params[0], 1) - 1
            self.x = max(params[1], 1) - 1 if len(params) > 1 else 0
        elif command == "J":
            self.clear()
        elif command == "K" and self.y < self.height:
            for x in range(self.x, self.width):
                self.cells[self.y][x] = (" ", None, self.bg, frozenset())
        elif command == "C":
            self.x += max(params[0], 1)
        elif command == "m":
            self.colors(params)

    def put(self, char):
        if unicodedata.combining(char):
            if 0 < self.x <= self.width and self.y < self.height:
                old = self.cells[self.y][self.x - 1]
                self.cells[self.y][self.x - 1] = (old[0] + char,) + old[1:]
            return
        if self.x < self.width and self.y < self.height:
            self.cells[self.y][self.x] = (char, self.fg, self.bg, frozenset(self.attributes))
        self.x += 2 if unicodedata.east_asian_width(char) in "WF" else 1

    def colors(self, params):
        i = 0
        while i < len(params):
            v = params[i]
            color = None
            if v in (38, 48) and i + 4 < len(params) and params[i + 1] == 2:
                color, step = tuple(params[i + 2:i + 5]), 4
            elif v in (38, 48) and i + 2 < len(params) and params[i + 1] == 5:
                color, step = indexed(params[i + 2]), 2
            if color is not None:
                if v == 38:
                    self.fg = color
                else:
                    self.bg = color
                i += step
            elif v == 0:
                self.reset()
            elif v in (1, 2, 3, 4, 7, 9):
                self.attributes.add(v)
            elif v == 22:
                self.attributes -= {1, 2}
            elif v in (23, 24, 27, 29):
                self.attributes.discard(v - 20)
            elif v == 39:
                self.fg = None
            elif v == 49:
                self.bg = None
            elif 30 <= v < 38:
                self.fg = BASE[v - 30]
            elif 40 <= v < 48:
                self.bg = BASE[v - 40]
            i += 1

    def save(self, path, font):
        from PIL import Image, ImageDraw

        width, height = CELL
        image = Image.new("RGB", (self.width * width, self.height * height), (18, 18, 18))
        draw = ImageDraw.Draw(image)
        # Text goes on last: stacked accents reach outside their cell.
        words = []
        for row, cells in enumerate(self.cells):
            for column, (char, fg, bg, attributes) in enumerate(cells):
                fg, bg = fg or (220, 220, 220), bg or (18, 18, 18)
                if 7 in attributes:
                    fg, bg = bg, fg
                if 2 in attributes:
                    fg = tuple((a + b) // 2 for a, b in zip(fg, bg))
                x, y = column * width, row * height
                draw.rectangle([x, y, x + width - 1, y + height - 1], fill=bg)
                quadrant = QUADRANTS.find(char)
                if quadrant > 0:
                    for bit in range(4):
                        if quadrant >> bit & 1:
                            left = x + (width // 2 + 1) * (bit % 2)
                            right = x + width // 2 if bit % 2 == 0 else x + width - 1
                            top = y + height // 2 * (bit // 2)
                            draw.rectangle([left, top, right, top + height // 2 - 1], fill=fg)
                elif char != " ":
                    words.append((x, y, char, fg, 4 in attributes))
        for x, y, char, fg, underlined in words:
            draw.text((x, y), char, font=font, fill=fg)
            if underlined:
                draw.line([x, y + 16, x + width, y + 16], fill=fg)
        image.save(path)


def font():
    from PIL import ImageFont

    for pattern in ("/usr/share/fonts/**/DejaVuSansMono.ttf", "/mnt/c/Windows/Fonts/consola.ttf",
                    "/usr/share/fonts/**/*ono*.ttf"):
        found = glob.glob(pattern, recursive=True)
        if found:
            return ImageFont.truetype(found[0], 15)
    raise SystemExit("No monospace TrueType font found")


def main():
    if len(sys.argv) < 4:
        raise SystemExit(__doc__)
    out, url, seconds, keys = sys.argv[1], sys.argv[2], float(sys.argv[3]), sys.argv[4:]
    rows, columns = (int(v) for v in os.environ.get("SIZE", "40x120").split("x"))
    face = font()
    received = bytearray()

    def pump(session, duration):
        end = time.monotonic() + duration
        while time.monotonic() < end:
            if select.select([session.master], [], [], 0.05)[0]:
                chunk = os.read(session.master, 65536)
                session.output += chunk
                session.screen_bytes += chunk
                received.extend(chunk)

    def save(number):
        screen = Screen(columns, rows)
        screen.feed(bytes(received))
        path = Path(out)
        screen.save(path.with_name(f"{path.stem}{number}.png"), face)

    with tempfile.TemporaryDirectory() as home:
        session = Session(home, term="xterm-direct",
                          extra_args=["--profile", "shot", url] + os.environ.get("ARGS", "").split())
        fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))
        os.kill(session.process.pid, signal.SIGWINCH)
        try:
            pump(session, seconds)
            save(0)
            for number, key in enumerate(keys, 1):
                session.send(key.encode().decode("unicode_escape").encode("latin1"))
                pump(session, 2.5)
                save(number)
        finally:
            session.process.kill()
            session.process.wait()


if __name__ == "__main__":
    main()
