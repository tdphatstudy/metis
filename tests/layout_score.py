#!/usr/bin/env python3
"""Score Metis layout against what Chrome shows (docs/PLAN-v0.2.md, task 0.3).

    scripts/dev.sh build
    python3 tests/layout_score.py run [SITE...]   # table, compared with the baseline
    python3 tests/layout_score.py show SITE       # Chrome and Metis side by side
    python3 tests/layout_score.py update          # accept today's scores

The reference comes from tools/reference and stays on this machine. Metis lays
out the DOM Chrome ended with, so no script of Metis runs and the score measures
layout and CSS only.

Text is compared box by box (a paragraph, cell or button), so wrapping a
paragraph differently costs nothing.

    recall     share of the words Chrome shows that Metis shows too
    precision  share of the words Metis shows that Chrome shows
    order      longest run of text boxes in the same top-to-bottom, left-to-right
               order, over all boxes
    relation   share of neighbouring boxes that stay "on the same row, to the
               right" or "below"
    length     Metis rows over Chrome page height in 16 px rows (not scored)
    score      0.3 recall + 0.1 precision + 0.2 order + 0.4 relation

Columns side by side interleave their rows differently in a terminal than in
pixels, so `order` rarely reaches 100 on a wide page. Compare scores between two
builds on the same capture rather than reading them as absolute.
"""
import argparse
import bisect
import collections
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import unicodedata
from concurrent.futures import ThreadPoolExecutor

ROOT = pathlib.Path(__file__).resolve().parents[1]
BASELINE = pathlib.Path(__file__).with_name('layout_score_baseline.json')
# Chrome's 1200x800 window in terminal cells of 10x16 pixels.
COLUMNS, ROWS = 120, 50
DROP = 3.0

CJK = '\u3040-\u30ff\u3400-\u9fff\uac00-\ud7a3'
WORD = re.compile(f'[{CJK}]|[^\\W{CJK}]+')
# Link and form numbers. Chrome text loses the same shape, so that a page's own
# bracketed citations count on neither side.
MARKER = re.compile(r'\[\d+(?::[^\]\n]*)?\][+-]?')

Word = collections.namedtuple('Word', 'text row col end')
Block = collections.namedtuple('Block', 'words x y w h text')


def corpus():
    return pathlib.Path(os.environ.get('METIS_RENDER_CORPUS',
                                       pathlib.Path.home() / '.cache/metis-render-corpus'))


def dump_binary():
    return pathlib.Path(os.environ.get('METIS_DUMP_BINARY', ROOT / 'target/fast/examples/dump_dom'))


def clean(text):
    text = unicodedata.normalize('NFC', text)
    return MARKER.sub(lambda found: ' ' * len(found[0]), text)


def width(text):
    total = 0
    for char in text:
        if unicodedata.category(char) in ('Mn', 'Me', 'Cf'):
            continue
        total += 2 if unicodedata.east_asian_width(char) in 'WF' else 1
    return total


def words_of(text):
    return [found[0].casefold() for found in WORD.finditer(clean(text))]


def metis_words(lines):
    words = []
    for row, line in enumerate(lines):
        line = clean(line)
        column, done = 0, 0
        for found in WORD.finditer(line):
            column += width(line[done:found.start()])
            end = column + width(found[0])
            words.append(Word(found[0].casefold(), row, column, end))
            column, done = end, found.end()
    return words


class Screen:
    """Where Metis put each word, and which words a block has claimed."""

    def __init__(self, words):
        self.words = words
        self.used = [False] * len(words)
        self.index = collections.defaultdict(list)
        for i, word in enumerate(words):
            self.index[word.text].append(i)
        self.rows = [word.row for word in words]

    def follow(self, start, wanted):
        """Match the rest of a block from `start`: along the row, or wrapped below.

        Also returns how often it had to jump over other text to do so.
        """
        found, jumps = [start], 0
        current, left = start, self.words[start].col
        misses, limit = 0, max(1, round(0.4 * len(wanted)))
        for text in wanted[1:]:
            if misses > limit:
                break
            chosen = None
            for i in range(current + 1, min(current + 4, len(self.words))):
                if self.words[i].row != self.words[current].row:
                    break
                if self.words[i].text == text and not self.used[i]:
                    chosen = i
                    break
            if chosen is None:
                row = self.words[current].row
                first = bisect.bisect_right(self.rows, row)
                last = bisect.bisect_right(self.rows, row + 3)
                below = [i for i in range(first, last)
                         if self.words[i].text == text and not self.used[i]]
                if below:
                    chosen = min(below, key=lambda i: (self.words[i].row, abs(self.words[i].col - left)))
            if chosen is None:
                misses += 1
                continue
            before, after = self.words[current], self.words[chosen]
            if not (after.row == before.row + 1 or (after.row == before.row and chosen == current + 1)):
                jumps += 1
            found.append(chosen)
            current = chosen
        return found, jumps

    def claim(self, wanted, near=None):
        """The best unused occurrence of a block, closest to `near` on a tie.

        Without `near`, only a block that reads whole in exactly one place is
        claimed: a repeated byline must wait for its neighbours.
        """
        candidates = [i for i in self.index.get(wanted[0], ()) if not self.used[i]]
        if near is not None:
            candidates.sort(key=lambda i: abs(self.words[i].row - near[0]) * 200
                            + abs(self.words[i].col - near[1]))
        best, value, whole = None, None, 0
        for start in candidates[:200]:
            found, jumps = self.follow(start, wanted)
            # A match that stays together beats one stitched across the page.
            if best is None or len(found) - jumps > value:
                best, value = found, len(found) - jumps
            if len(found) == len(wanted) and not jumps:
                best, value, whole = found, len(found), whole + 1
                if near is not None or whole > 1:
                    break
        if near is None and whole != 1:
            return None
        if best is None or len(best) < max(1, round(0.6 * len(wanted))):
            return None
        for i in best:
            self.used[i] = True
        return [self.words[i] for i in best]


def place(blocks, screen):
    """Blocks found in one place only anchor where the others go."""
    placed = [None] * len(blocks)
    for i in sorted(range(len(blocks)), key=lambda i: -len(blocks[i].words)):
        if len(blocks[i].words) >= 3:
            placed[i] = screen.claim(blocks[i].words)
    near = (0, 0)
    for i, block in enumerate(blocks):
        if placed[i] is None:
            placed[i] = screen.claim(block.words, near)
        if placed[i] is not None:
            near = (placed[i][-1].row, placed[i][-1].end)
    return placed


def longest_ordered(keys):
    tails = []
    for key in keys:
        at = bisect.bisect_right(tails, key)
        tails[at:at + 1] = [key]
    return len(tails)


def neighbours(blocks):
    """Pairs a reader sees as next to each other: (a, b, kind)."""
    by_top = sorted(range(len(blocks)), key=lambda i: blocks[i].y)
    tops = [blocks[i].y for i in by_top]
    pairs = []
    for i, a in enumerate(blocks):
        # To the right: overlapping in height, nearest first, at most 400 px away.
        right = None
        first = bisect.bisect_left(tops, a.y - 200)
        last = bisect.bisect_right(tops, a.y + a.h)
        for j in by_top[first:last]:
            b = blocks[j]
            overlap = min(a.y + a.h, b.y + b.h) - max(a.y, b.y)
            gap = b.x - (a.x + a.w)
            if j != i and overlap * 2 >= min(a.h, b.h) and -4 <= gap <= 400:
                if right is None or b.x < blocks[right].x:
                    right = j
        if right is not None:
            inline = blocks[right].x - (a.x + a.w) <= 12
            pairs.append((i, right, 'inline' if inline else 'beside'))
        # Below: overlapping in width, within 100 px.
        below = None
        for j in by_top[bisect.bisect_left(tops, a.y + a.h - 4):]:
            b = blocks[j]
            if b.y > a.y + a.h + 100 or (below is not None and b.y > blocks[below].y):
                break
            if j != i and min(a.x + a.w, b.x + b.w) > max(a.x, b.x):
                if below is None or b.x < blocks[below].x:
                    below = j
        if below is not None:
            pairs.append((i, below, 'below'))
    return pairs


def boxes(segments):
    """Join the lines Chrome reports into the boxes that hold them."""
    grouped = {}
    for index, segment in enumerate(segments):
        if words_of(segment['text']):
            grouped.setdefault(segment.get('block', f'line {index}'), []).append(segment)
    for lines in grouped.values():
        left, top = min(s['x'] for s in lines), min(s['y'] for s in lines)
        text = ' '.join(s['text'] for s in lines)
        yield Block(words_of(text), left, top, max(s['x'] + s['w'] for s in lines) - left,
                    max(s['y'] + s['h'] for s in lines) - top, text)


def holds(a, b, kind):
    """Does Metis keep the relation between two placed blocks?"""
    if a is None or b is None:
        return False
    top, bottom = min(w.row for w in a), max(w.row for w in a)
    start = b[0]
    if kind == 'below':
        return start.row > bottom
    if kind == 'inline':
        # Running text continues on the row, or wraps to the next one.
        last = a[-1]
        return (start.row == last.row and start.col >= last.end) or start.row == last.row + 1
    # Beside: the two share rows and b starts past everything of a.
    return (min(w.row for w in b) <= bottom and max(w.row for w in b) >= top
            and min(w.col for w in b) >= max(w.end for w in a))


def evaluate(chrome, lines):
    blocks = list(boxes(chrome['segments']))
    words = metis_words(lines)
    expected = collections.Counter(w for block in blocks for w in block.words)
    shown = collections.Counter(w.text for w in words)
    common = sum((expected & shown).values())
    placed = place(blocks, Screen(words))

    visual = sorted(range(len(blocks)), key=lambda i: (round(blocks[i].y / 16), blocks[i].x))
    keys = [(placed[i][0].row, placed[i][0].col) for i in visual if placed[i] is not None]
    pairs = neighbours(blocks)
    broken = [(a, b, kind) for a, b, kind in pairs if not holds(placed[a], placed[b], kind)]

    def percent(part, whole, empty=100.0):
        return round(100 * part / whole, 1) if whole else empty

    metrics = {
        'recall': percent(common, sum(expected.values())),
        'precision': percent(common, sum(shown.values()), 100.0 if not expected else 0.0),
        'order': percent(longest_ordered(keys), len(blocks)),
        'relation': percent(len(pairs) - len(broken), len(pairs)),
        'length': round(len(lines) / max(chrome.get('height', 0) / 16, 1), 2),
    }
    metrics['score'] = round(0.3 * metrics['recall'] + 0.1 * metrics['precision']
                             + 0.2 * metrics['order'] + 0.4 * metrics['relation'], 1)
    return metrics, blocks, placed, broken


def load(site):
    return json.loads((corpus() / site / 'chrome.json').read_text())


def render(site, chrome):
    folder = corpus() / site
    with tempfile.TemporaryDirectory(prefix='metis-layout-') as out:
        result = subprocess.run(
            [str(dump_binary()), str(folder / 'chrome.dom.html'), chrome['finalUrl'],
             str(folder / 'chrome_cache'), f'{out}/page', str(COLUMNS), 'snapshot', '1', str(ROWS)],
            capture_output=True, text=True, timeout=180)
        text = pathlib.Path(f'{out}/page.txt')
        if result.returncode or not text.exists():
            raise RuntimeError((result.stderr.strip().splitlines() or ['render failed'])[-1][:200])
        return text.read_text().split('\n')


def sites(wanted):
    """Captured sites that Chrome could read; a refusal is no reference."""
    found = sorted(p.parent.name for p in corpus().glob('*/chrome.json'))
    unknown = set(wanted) - set(found)
    if unknown:
        sys.exit(f'No capture for {", ".join(sorted(unknown))}. See tools/reference/README.md.')
    chosen = {}
    for name in wanted or found:
        chrome = load(name)
        if chrome.get('blocked'):
            if wanted:
                print(f'{name}: blocked in Chrome, not scored')
        else:
            chosen[name] = chrome
    return chosen


def measure(chosen, jobs):
    def one(item):
        name, chrome = item
        try:
            metrics = evaluate(chrome, render(name, chrome))[0]
            metrics['captured'] = chrome.get('capturedAt', '')
            return name, metrics, None
        except Exception as error:  # one broken page must not hide the others
            return name, None, str(error)

    with ThreadPoolExecutor(jobs) as pool:
        return list(pool.map(one, chosen.items()))


def run(wanted, jobs, update):
    if not dump_binary().exists():
        sys.exit(f'{dump_binary()} is missing; run scripts/dev.sh build')
    chosen = sites(wanted)
    if not chosen:
        sys.exit('No captures to score. Run node tools/reference/capture.mjs first.')
    baseline = json.loads(BASELINE.read_text()) if BASELINE.exists() else {}
    results = measure(chosen, jobs)
    columns = ('score', 'recall', 'precision', 'order', 'relation', 'length')
    print(f'{"site":16}' + ''.join(f'{c:>10}' for c in columns) + '    change')
    problems, scores = [], []
    for name, metrics, error in results:
        if metrics is None:
            print(f'{name:16} FAILED {error}')
            problems.append(f'{name}: {error}')
            continue
        scores.append(metrics['score'])
        before = baseline.get(name)
        note = 'new'
        if before:
            change = metrics['score'] - before['score']
            note = f'{change:+.1f}'
            if before.get('captured') != metrics['captured']:
                note += ' (captured again, not comparable)'
            elif change < -DROP:
                problems.append(f'{name}: score {before["score"]} -> {metrics["score"]}')
        print(f'{name:16}' + ''.join(f'{metrics[c]:10}' for c in columns) + f'    {note}')
    if not wanted:
        for name in sorted(set(baseline) - {name for name, _, _ in results}):
            print(f'{name:16} in the baseline but not captured here')
    if scores:
        print(f'{"mean of " + str(len(scores)):16}{sum(scores) / len(scores):10.1f}')
    if update:
        if any(metrics is None for _, metrics, _ in results):
            sys.exit('Not updating the baseline while a page fails to render.')
        baseline.update({name: metrics for name, metrics, _ in results})
        BASELINE.write_text(json.dumps(baseline, indent=1, sort_keys=True) + '\n')
        print(f'Baseline written for {len(results)} sites.')
        return 0
    for problem in problems:
        print('FAIL', problem)
    return 1 if problems else 0


def sketch(chrome):
    """Chrome's text on the terminal's grid, for reading next to Metis."""
    rows = collections.defaultdict(list)
    for segment in chrome['segments']:
        rows[segment['y'] // 16].append((segment['x'] // 10, segment['text']))
    lines = []
    for row in range(max(rows, default=-1) + 1):
        line = ''
        for column, text in sorted(rows.get(row, ())):
            line += ' ' * max(column - width(line), 1 if line else 0) + text
        if line or (lines and lines[-1]):
            lines.append(line)
    return lines


def fit(text, size):
    out, used = '', 0
    for char in text:
        step = width(char)
        if used + step > size:
            break
        out, used = out + char, used + step
    return out + ' ' * (size - used)


def show(site, size, limit):
    chrome = sites([site]).get(site)
    if chrome is None:
        return 1
    lines = render(site, chrome)
    metrics, blocks, placed, broken = evaluate(chrome, lines)
    left = sketch(chrome)
    print(fit('CHROME', size) + ' | METIS')
    for row in range(min(max(len(left), len(lines)), limit)):
        a = left[row] if row < len(left) else ''
        b = lines[row] if row < len(lines) else ''
        print(f'{fit(a, size)} | {fit(b, size).rstrip()}')

    def where(i):
        return 'missing' if placed[i] is None else f'row {placed[i][0].row} col {placed[i][0].col}'

    print(f'\n{len(broken)} broken relations (first {min(len(broken), 30)}):')
    for a, b, kind in broken[:30]:
        print(f'  {kind:6} {blocks[a].text[:36]!r} ({where(a)}) -> {blocks[b].text[:36]!r} ({where(b)})')
    print(' '.join(f'{key}={value}' for key, value in metrics.items()))
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    parser.add_argument('command', choices=('run', 'show', 'update'))
    parser.add_argument('site', nargs='*')
    parser.add_argument('--jobs', type=int, default=3)
    parser.add_argument('--width', type=int, default=90, help='width of each column of `show`')
    parser.add_argument('--rows', type=int, default=200, help='rows printed by `show`')
    args = parser.parse_args(argv)
    if args.command == 'show':
        if len(args.site) != 1:
            parser.error('show takes one site')
        return show(args.site[0], args.width, args.rows)
    return run(args.site, args.jobs, args.command == 'update')


if __name__ == '__main__':
    sys.exit(main())
