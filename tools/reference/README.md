# Chrome reference capture

A development tool, not part of a release. It records what a headless Chrome
shows for each site, so Metis layout can be scored against it (task 0.3 in
[PLAN-v0.2.md](../../docs/PLAN-v0.2.md)).

```sh
tools/reference/setup.sh                 # once: playwright-core, Chromium, libasound (no root)
node tools/reference/capture.mjs         # sites that have no capture yet
node tools/reference/capture.mjs github  # named sites, replaced
node tools/reference/capture.mjs --force # everything again (about 4 minutes)
(cd tools/reference && npm test)         # offline checks
```

Options: `--jobs=N` pages at once (default 2). `METIS_RENDER_CORPUS` moves the
corpus folder.

Sites are every corpus folder with a `url.txt` (saved by
`tests/render_quality.py`) plus [sites.json](sites.json).

## Safety

Chrome keeps its sandbox. Each site gets an empty, anonymous context; requests
to this machine or private addresses are refused; nothing is typed or signed in.
The user agent stays Chrome's own headless one, and a site that refuses it is
recorded as `blocked`, never worked around. Page data stays in the local corpus
folder and must not be committed.

## Files, in `~/.cache/metis-render-corpus/<site>/`

| File | Content |
|---|---|
| `chrome.json` | What was visible (below) |
| `chrome.dom.html` | The DOM after scripts, without scripts, shadow trees flattened and marked `data-metis-scope` |
| `chrome_cache/*.rc` | Its stylesheets, imports folded in, as `dump_dom` reads them |
| `chrome.png` | The page as drawn, up to 4000 px, for checking by eye |

Lay a capture out with Metis (`scripts/dev.sh build` first). Use `snapshot`,
which keeps shadow styles inside their trees; `raw` would apply them everywhere:

```sh
site=~/.cache/metis-render-corpus/github
target/fast/examples/dump_dom $site/chrome.dom.html https://github.com/rust-lang/rust $site/chrome_cache /tmp/github 120 snapshot
```

## `chrome.json`

All positions are CSS pixels from the top left of the page, 1200×800 window.

| Field | Meaning |
|---|---|
| `url`, `finalUrl`, `status` | Address asked for, address shown, HTTP status (0: `load` never fired) |
| `blocked` | A refusal or robot check. **Do not score these** |
| `partial` | `load` timed out; the capture may be incomplete |
| `missingSheets` | Stylesheets that never arrived; a high number means a poor reference |
| `truncated` | The DOM or segment limit was reached |
| `capturedAt`, `browser`, `viewport`, `title` | Provenance |
| `width`, `height` | Size of the whole page |
| `words` | Words in `segments` |
| `segments` | `{text,x,y,w,h,block}`: one per line of each text node, in DOM order, `text-transform` applied. `block` numbers the nearest box that is not inline, so the lines of a paragraph share it |
| `images` | `{x,y,w,h,tag,alt}` for `img`, `svg`, `video`, `canvas` |
| `links` | `{text,href,x,y}` |

Left out: text that is not displayed, transparent, clipped by `overflow: hidden`
or a screen-reader clip, inside a closed `<details>`, off the left or right
edge, or smaller than 2 px. Inner scrolling boxes are rewound to their top and
all their items are kept, so those below the box may overlap what follows it.
Not captured: `::before`/`::after` text, list markers, values and placeholders
of form fields, frame contents, and anything another element merely covers.
