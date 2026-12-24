"""The layout score itself: hand-written Chrome captures of small pages.

    cargo build --locked --example dump_dom
    METIS_DUMP_BINARY=target/debug/examples/dump_dom python3 tests/layout_score_test.py
"""
import contextlib
import io
import json
import os
import pathlib
import tempfile

import layout_score

PAGE = """<!DOCTYPE html><style>body{margin:0} .row{display:flex} .row>div{width:600px}
p,h1{margin:0}</style><h1>Daily report</h1><div class=row>
<div><p>Alpha river stays low</p><p>Bravo harbour reopens today</p></div>
<div><p>Charlie market closes early</p><p>Delta school adds lessons</p></div></div>"""


def segment(text, x, y):
    return {'text': text, 'x': x, 'y': y, 'w': 8 * len(text), 'h': 16}


def capture(**changes):
    data = {
        'finalUrl': 'https://page.invalid/', 'blocked': False, 'capturedAt': 'one', 'height': 48,
        'segments': [
            segment('Daily report', 0, 0),
            segment('Alpha river stays low', 0, 16), segment('Bravo harbour reopens today', 0, 32),
            segment('Charlie market closes early', 600, 16), segment('Delta school adds lessons', 600, 32),
        ],
    }
    data.update(changes)
    return data


def site(folder, name, chrome, page=PAGE):
    home = folder / name
    (home / 'chrome_cache').mkdir(parents=True)
    (home / 'chrome.dom.html').write_text(page)
    (home / 'chrome.json').write_text(json.dumps(chrome))


def score(name):
    chrome = layout_score.load(name)
    return layout_score.evaluate(chrome, layout_score.render(name, chrome))[0]


def command(*args):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        status = layout_score.main(list(args))
    return status, out.getvalue()


with tempfile.TemporaryDirectory(prefix='metis-score-') as temporary:
    folder = pathlib.Path(temporary)
    os.environ['METIS_RENDER_CORPUS'] = temporary
    layout_score.BASELINE = folder / 'baseline.json'

    site(folder, 'exact', capture())
    exact = score('exact')
    assert exact['score'] == 100 and exact['relation'] == 100 and exact['order'] == 100, exact

    # Chrome shows the columns the other way round.
    swapped = capture()
    for item in swapped['segments'][1:]:
        item['x'] = 600 - item['x']
    site(folder, 'swapped', swapped)
    result = score('swapped')
    assert result['recall'] == 100 and result['relation'] < exact['relation'], result
    assert result['order'] < 100, result

    # Text Chrome shows and Metis lost, and the other way round.
    missing = capture()
    missing['segments'].append(segment('Echo bridge is painted', 0, 48))
    site(folder, 'missing', missing)
    result = score('missing')
    assert result['recall'] < 100 and result['precision'] == 100, result
    site(folder, 'extra', capture(), PAGE + '<p>Foxtrot hidden menu entry</p>')
    result = score('extra')
    assert result['precision'] < 100 and result['recall'] == 100, result

    # Two columns drawn as one stack keep "below" but lose "beside".
    site(folder, 'stacked', capture(), PAGE.replace('display:flex', 'display:block'))
    result = score('stacked')
    assert result['recall'] == 100 and result['relation'] < 100, result

    # One paragraph that Chrome and Metis wrap in different places costs nothing.
    lines = ['Golf winds rise over the northern hills and', 'the valley towns before noon today']
    wrapped = capture(segments=[dict(segment(text, 0, 16 * i), block=1) for i, text in enumerate(lines)])
    site(folder, 'wrapped', wrapped, f'<style>p{{width:250px}}</style><p>{" ".join(lines)}</p>')
    result = score('wrapped')
    assert result['score'] == 100, result
    # Without a box number each line stands alone, and the same wrap is punished.
    for item in wrapped['segments']:
        del item['block']
    site(folder, 'unboxed', wrapped, (folder / 'wrapped/chrome.dom.html').read_text())
    assert score('unboxed')['score'] < 100

    # A paragraph must not be stitched together from words above it.
    text = 'river stays low through the whole dry season'
    site(folder, 'stitched', capture(segments=[segment('Low river', 0, 0), segment('through', 0, 32),
                                               dict(segment(text, 0, 64), block=7)]),
         f'<p>Low river</p><p>stays the whole</p><p>through</p><p>{text}</p>')
    result = score('stitched')
    assert result['relation'] == 100 and result['order'] == 100, result

    # A repeated byline belongs to the story next to it, not to the first one.
    byline = 'by Sam Reed'
    stories = ['Harbour dues rise again', 'Night ferry returns', 'Old mill reopens']
    site(folder, 'repeated', capture(segments=[
        dict(segment(text, 0, 32 * i + 16 * j), block=2 * i + j + 1)
        for i, story in enumerate(stories) for j, text in enumerate((story, byline))]),
        ''.join(f'<p>{story}</p><p>{byline}</p>' for story in stories))
    result = score('repeated')
    assert result['score'] == 100, result

    # Link numbers are not words, and decomposed accents match composed ones.
    accents = capture(segments=[segment('Tie\u0302\u0301ng Vie\u0323\u0302t', 0, 0), segment('More', 0, 16)])
    site(folder, 'accents', accents, '<p>Ti\u1ebfng Vi\u1ec7t</p><p><a href=/x>More</a></p>')
    result = score('accents')
    assert result['recall'] == 100 and result['precision'] == 100, result

    # A refusal is no reference, a broken render fails the run, and `run` flags a drop.
    site(folder, 'refused', capture(blocked=True))
    status, out = command('run', 'refused', 'exact')
    assert status == 0 and 'blocked in Chrome' in out and 'mean of 1' in out, out
    assert command('update')[0] == 0
    assert command('run')[0] == 0
    (folder / 'exact/chrome.dom.html').write_text('<p>Daily report</p>')
    status, out = command('run', 'exact')
    assert status == 1 and 'FAIL exact: score 100.0' in out, out
    (folder / 'exact/chrome.json').write_text(json.dumps(capture(capturedAt='two')))
    status, out = command('run', 'exact')
    assert status == 0 and 'not comparable' in out, out
    (folder / 'exact/chrome.dom.html').unlink()
    status, out = command('run', 'exact')
    assert status == 1 and 'FAILED' in out, out
    before = layout_score.BASELINE.read_text()
    try:
        command('update')
        raise AssertionError('update accepted a failing page')
    except SystemExit:
        pass
    assert layout_score.BASELINE.read_text() == before
    status, out = command('show', 'swapped')
    assert status == 0 and 'broken relations' in out and 'CHROME' in out, out

print('PASS: layout score')
