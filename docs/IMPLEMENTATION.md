# v0.1 completion ledger

Acceptance status and open evidence. Development checkpoints are in [DEVELOPMENT_LOG.md](DEVELOPMENT_LOG.md).

This ledger describes the published alpha snapshot, not completion of the user’s expanded browsing requirements. The active upgrade and its open Google/YouTube, rendering, download/media and suggestion gates are tracked in [EXPERIENCE_UPGRADE.md](EXPERIENCE_UPGRADE.md). Its event/style/navigation/animation checkpoints have bounded behavior evidence; general modern-site usability, the remaining Location/DOM APIs and renewed release certification remain open. The follow-up YouTube screenshot remains an unmet acceptance case. Expanded resource loading and optimized development JavaScript are now tested, but readable notices and larger capacity do not close the missing Web/DOM API or real-site gates.

The approved scope is the release contract. `metis` opens the profile picker/create form, then the browser TUI; URL/profile arguments are optional. The compatibility contract defines the supported terminal web platform. Gmail, Calendar, video, extensions and full SPA support remain future work.

## Implementation and acceptance

| Requirement | Evidence | Status |
|---|---|---|
| Cargo workspace and own terminal engine | `metis` + `crates/metis-engine`; workspace tests | Implemented |
| Profile picker/create, locks and isolated storage | `startup.py`, `browsing.py`, profile/cookie unit tests | Passed |
| HTML, CSS, code, tables and Unicode | Engine/CSS tests; browser fixtures; 300 malformed documents | Passed for the documented subset |
| Five tabs, links, back/forward, stale-response isolation | Browser tests; PTY workflow | Passed |
| History/bookmarks/find | PTY workflow; live GitHub file find | Passed |
| TOML and TUI settings | Configuration round-trip; browser settings; `limits.py` | Passed |
| Forms and live DOM events | Required/radio/fieldset/readonly tests; POST/CSRF/input/submit/preventDefault fixtures | Passed for URL-encoded same-origin forms |
| QuickJS/DOM, promises and monotonic timers | Persistent VM tests; click/timer/resize browser workflow | Passed for the documented subset |
| Cookies, origin, CSP and SRI | Cookie policy tests; integration/nonces/hashes/eval/meta/form/SRI/MIME cases | Passed for the documented subset |
| Sandbox and resource boundaries | Bubblewrap probe; seccomp denial tests; loop/depth/bytes/protocol recovery | Passed |
| Terminal color, Unicode and resize | `terminals.py`; browser resize; Linux/VT/256/truecolor/NO_COLOR | Passed |
| Actual SSH and tmux | Authenticated loopback SSH PTY; separate tmux session | Passed |
| Public GitHub repo → directory → source file → find | `github_smoke.py` against current `rust-lang/mdBook` HTML | Passed; online result is time-specific |
| Total process-tree RSS ≤250 MB with five tabs | `memory.py`, 25 navigations, all child threads/processes counted | Passed: host 22,696 KiB; 1 GB VM 19,064 KiB |
| Debian/Ubuntu/Fedora/Arch | One Debian-built binary; doctor + startup/browser/security/terminal/limits on all four | Passed on the final binary |
| No-GUI machine with 1 GB RAM | QEMU TCG, Debian kernel, ttyS0, five distinct fixtures / 25 navigations | Passed, including JavaScript fixture and clean exit |
| MIT source and Linux archive/checksums/notices | Allowlisted source package, dependency notices, extracted startup/source check | Passed: checksums, extracted TUI and source workspace build |
| Dependency audit and CI | Audit reports; `.github/workflows/ci.yml` | Passed: audit and all seven hosted CI jobs |
| Public source and binary release | `tdphatstudy/metis`; release archives | Public source; versioned release artifacts linked below |

## Release evidence

The final executable SHA-256 is `4bc25cf9404a5ba92eb18019a80f6153849ae8e62a3beb6d36556de36f8b039f`. All local runtime/package reports below match that binary; hosted CI is bound to its source fingerprint. Compiler/OCI provenance is in [build-info.json](validation/build-info.json).

- [Host/browser/security/fuzz/GitHub/memory](validation/release.json): five distinct fixtures, 25 navigations, peak total browser-tree RSS 22,696 KiB (22.2 MiB), one live worker. The GitHub workflow opens `rust-lang/mdBook`, `src`, `main.rs`, then finds the function.
- [Debian](validation/linux-debian.json), [Ubuntu](validation/linux-ubuntu.json), [Fedora](validation/linux-fedora.json), [Arch](validation/linux-arch.json): each runs doctor plus startup, browsing, security, terminal and configured-limit tests on the same executable. glibc versions: 2.36, 2.39, 2.44 and 2.44.
- [Actual SSH/tmux](validation/transports.json): profile selection, page navigation, live click and tab switching through a tmux server and authenticated loopback SSH PTY.
- [1 GB serial-console VM](validation/console-vm.json): QEMU TCG, Debian kernel 6.1.0-54, ttyS0, 1024 MiB guest RAM, five distinct fixture pages and 25 navigations. Peak total browser-tree RSS 19,064 KiB (18.6 MiB); one live worker; exit status zero.
- [Dependency audit](validation/audit.json) and [audit context](validation/audit-context.json): zero vulnerabilities and warnings, exact lockfile hash and RustSec advisory revision recorded. The database was refreshed for the release check.
- [Package checks](validation/package.json): checksums, safe archive members, dependency notices, extracted TUI startup and extracted source workspace build passed.
- [Hosted CI](validation/hosted-ci.json): [run 43564835110](https://github.com/tdphatstudy/metis/actions/runs/43564835110) passed all seven jobs at commit `563723d`. The tested commit has the same source fingerprint as the release executable. The initial CI run exposed a profile-lock lifetime race and registry redirect credential handling; both have regression tests and were corrected before the passing run.
- Workspace checks: formatting, 38 unit tests and Clippy with warnings denied passed after the final runtime change. The DOM ID index has regression coverage for literal and duplicate IDs and tree mutation.

The host and VM peaks are below the 250,000,000-byte budget. These are measured workload results, not a guarantee for arbitrary websites. The distro checks exercise each userspace's own glibc/Bubblewrap on a shared host kernel; the separate VM adds a Debian kernel and real serial console. Neither certifies every Linux kernel configuration or physical terminal. Public GitHub compatibility is one workflow, not general modern-browser compatibility.

`collect_evidence.py` refuses missing or mismatched report hashes. The source fingerprint covers Cargo manifests/lockfile and both crates. Package checks separately verify checksums, safe archive contents, dependency notices, extracted TUI startup and source workspace compilation.

## Release status

Source: [tdphatstudy/metis](https://github.com/tdphatstudy/metis). Binary/source archives, build metadata and SHA-256 checksums are distributed through [v0.1.0-alpha.1](https://github.com/tdphatstudy/metis/releases/tag/v0.1.0-alpha.1). The release page is authoritative for publication state; the included checksums identify the downloadable files.

Run the serial-console benchmark separately from local compilation and other CPU-intensive tests. QEMU TCG consumes host CPU and can hit the unchanged 500 ms script wall deadline under contention; that falls back to readable HTML as specified. The passing console report used an isolated local benchmark run with the original fixtures and limits. The measured RAM bound and JavaScript/timer assertions were retained.

## Render-quality corpus

`tests/render_quality.py` renders cached real pages (fetched once into
`~/.cache/metis-render-corpus`, never committed) offline with the engine and
compares blank-row share, longest blank run, one-letter-per-line columns, orphan
link markers, repeated rows, over-wide rows and word count with
`tests/render_quality_baseline.json`. Layout changes in `metis-engine` must keep it
passing; refresh the baseline with `run --update` only after reading the output.
`run` scores static HTML and CSS. `fetch-js` also downloads each page's scripts and
the requests they make while running, and `run --js` scores the DOM after the
engine's own QuickJS ran them (baseline keys `SITE@js`). When the initial view has
numbered disclosures the harness measures that view separately (`SITE@live` or
`SITE@live@js`) and replays the same snapshot in static mode for the existing
word-count comparison. A shell can still be empty offline (for example the static Algolia fixture).
A non-empty snapshot cannot prove that navigation or playback works.
The metrics catch symptoms, not whether text sits in the right place. This is supporting evidence, not v0.1 acceptance evidence.

## Layout score against Chrome

`tests/layout_score.py` compares where Metis puts text with where headless Chrome
put it (`tools/reference`). Both lay out the DOM Chrome ended with, so it measures
layout and CSS only: no script of Metis runs, and it says nothing about clicking,
speed or pages Chrome could not read. Run it after layout, CSS or DOM changes; a
page dropping more than 3 points on the same capture fails. It needs the local
captures, so CI runs only the scorer's own tests (`tests/layout_score_test.py`).

First scores, 2026-12-25, 45 captured pages, 120 columns, mean 85.3. Refused or
unreachable in Chrome and not scored: chatgpt, gnu, googlesearch, nytimes,
oldreddit, reddit, shopee, stackoverflow, x.

| Page | Score | Recall | Precision | Order | Relation |
|---|---|---|---|---|---|
| thegioididong | 65.4 | 99.8 | 58.7 | 46.2 | 50.8 |
| stripe | 65.8 | 98.4 | 57.7 | 57.5 | 47.5 |
| ycombinator | 73.3 | 95.9 | 90.5 | 67.6 | 54.8 |
| python | 76.9 | 100.0 | 98.1 | 58.0 | 63.6 |
| mdn | 77.5 | 99.7 | 42.2 | 75.0 | 70.8 |
| w3schools | 77.6 | 96.9 | 85.9 | 68.3 | 65.6 |
| vuejs | 78.8 | 98.3 | 69.6 | 59.7 | 75.9 |
| golang | 79.4 | 98.4 | 52.6 | 76.8 | 73.2 |
| gitlab | 79.5 | 98.8 | 64.0 | 69.8 | 73.8 |
| apple | 79.6 | 100.0 | 84.3 | 63.0 | 71.5 |
| microsoft | 79.6 | 99.8 | 84.4 | 72.5 | 66.7 |
| archlinux | 80.5 | 100.0 | 98.2 | 54.0 | 74.7 |
| tailwind | 80.7 | 97.8 | 85.7 | 76.7 | 68.5 |
| nasa | 81.0 | 100.0 | 89.7 | 67.9 | 71.2 |
| tuoitre | 81.2 | 100.0 | 77.2 | 65.2 | 76.1 |
| wikinews | 82.1 | 100.0 | 95.2 | 69.3 | 71.7 |
| dantri | 82.5 | 100.0 | 91.8 | 64.2 | 76.1 |
| youtube | 82.6 | 100.0 | 43.3 | 53.5 | 94.0 |
| vnexpress | 82.7 | 99.9 | 75.0 | 71.9 | 77.1 |
| debian | 82.8 | 100.0 | 76.9 | 69.8 | 77.8 |
| lazada | 83.0 | 100.0 | 71.9 | 64.9 | 82.1 |
| theverge | 83.4 | 100.0 | 85.7 | 66.8 | 78.7 |
| youtubesearch | 84.5 | 99.9 | 65.6 | 75.7 | 82.1 |
| tiki | 86.0 | 99.9 | 89.9 | 71.5 | 81.8 |
| sqlite | 86.9 | 97.7 | 96.0 | 76.7 | 81.6 |
| bootstrap | 87.4 | 100.0 | 95.4 | 76.1 | 81.5 |
| svelte | 88.0 | 100.0 | 41.5 | 100.0 | 84.6 |
| mozilla | 88.1 | 100.0 | 90.3 | 85.3 | 80.0 |
| reactdev | 88.4 | 99.7 | 83.2 | 77.1 | 86.8 |
| github | 88.6 | 98.0 | 86.4 | 79.4 | 86.6 |
| docsrs | 88.7 | 98.7 | 98.3 | 87.3 | 79.6 |
| kernel | 88.7 | 100.0 | 94.8 | 82.6 | 81.7 |
| devto | 89.1 | 100.0 | 87.4 | 86.2 | 82.7 |
| pkggodev | 89.4 | 100.0 | 78.7 | 87.5 | 85.0 |
| lobsters | 92.3 | 100.0 | 88.2 | 88.4 | 89.5 |
| rustlang | 92.3 | 100.0 | 94.3 | 92.5 | 85.9 |
| nodejs | 92.7 | 100.0 | 91.0 | 90.0 | 89.0 |
| discord | 93.4 | 100.0 | 88.5 | 72.7 | 100.0 |
| uctalent | 94.2 | 99.8 | 94.5 | 93.5 | 90.2 |
| wikipedia | 94.7 | 99.4 | 98.8 | 92.8 | 91.0 |
| facebook | 95.0 | 100.0 | 98.1 | 92.9 | 91.4 |
| pythondocs | 96.9 | 100.0 | 98.4 | 94.6 | 95.4 |
| algolia | 98.5 | 100.0 | 99.3 | 98.1 | 97.3 |
| hackernews | 99.8 | 100.0 | 99.9 | 99.0 | 100.0 |
| example | 100.0 | 100.0 | 100.0 | 100.0 | 100.0 |

### Box layout (`METIS_LAYOUT=new`), 2026-12-25

The second layout builds a tree of boxes and places them with Taffy before anything
is drawn. It is behind `METIS_LAYOUT=new`; the line layout stays the default until
task 3.9 and the user's agreement.

- Mean score of the same 45 captures: 87.6 (line layout 85.5). No page is more than
  3 points under its baseline.
- `METIS_LAYOUT=new cargo test -p metis-engine --locked engine::`: 161 pass, 12 fail.
  Each of the twelve describes what the line layout does; see
  [layout-test-review.md](layout-test-review.md).
- A page of about 5,000 nodes: 38 ms for a whole `dump_dom` process (line layout
  23 ms), fast profile. Under the 60 ms of task 2.8.
- Resize in the release build (`tests/reflow_benchmark.py`'s method, captured
  DOMs without their stylesheets, CPU ms, line layout then box layout): github
  7.2 and 9.4, vnexpress 142 and 68, wikipedia 78 and 48. The benchmark had
  compared step timings since they were added to `Page`; it now leaves them out.
- `tests/memory.py`, release build: peak 51.6 MiB with either layout.
- All 51 terminal tests CI runs pass with `METIS_LAYOUT=new` on this host.
- 1,000 pages of random boxes at widths 1 to 200 all make a page the broker accepts.
- Not done: the block cache of the line layout has no counterpart, so a change of
  text lays the page out again. The unit tests tasks 2.2 and 2.4 ask for by name
  (box coordinates, printed trees) are covered by behaviour tests instead. Four
  distributions and CI have not run it.

### Page interfaces and box layout, later on 2026-12-25

Commits `38d207f` to `95ac7e2` on `v02/m2-layout`, local only. CI and the four distributions have not run them.

Page interfaces: live NodeList and HTMLCollection, `fetch` modes and redirects (`tests/fetch_modes.py`), XML in DOMParser and XMLSerializer, stylesheets, modules and text scripts that pages add, `nomodule` left out, and a share of the 32 file places kept for scripts. The behaviour is in COMPATIBILITY.md.

Box layout:

- Fluid spacing (`clamp()` with `vw`), grid columns with named lines, items placed by those names, and `minmax(0, fr)` shares are read. MDN has its three columns and crates.io a wide main column again.
- Pictures wholly outside an `overflow: hidden` box are not drawn; words there are never dropped. A clipped box of zero width or height shows nothing.
- A box whose stated width is narrower than a word or a link number in it grows to it. A launcher in the corner takes one row.
- `b1184c8` broke long lines of code at the edge of their box, on the wrong ground that a screen cannot be scrolled sideways. `tests/borders.py` and `tests/ux.py` failed for it. Since `c4103ea` code is broken only where another box stands to its right, and the unit test that had been changed with it has its old expectation back.

Since then, commits `03a2a62` to `a2a5ec0`, for the box layout unless noted:

- Pages that wait for `load` or `error` on their pictures get it once the picture arrives, in both layouts (`tests/pictures.py`, `/fade`). Entries of IntersectionObserver keep their fields on the prototype. YouTube search shows its thumbnails for both reasons.
- Boxes in a line inside an `overflow: hidden` block share a row, and its columns stand side by side.
- An icon button keeps the width its name needs when its row is rearranged.
- An empty link laid over a card gives its number to the words of the card instead of repeating the headline.
- `justify-items`, `justify-self`, `place-items` and `place-self` are read.
- Items of one grid cell whose words would cover each other are stacked. This is a terminal rule in `adapt.rs`; it changes vnexpress and tailwindcss among the saved pages, and the Guardian's menu.
- A checkbox or radio button hidden behind its label is numbered at the label, so menus and tabs made with CSS alone can be used. `[ ]` is never cut in two.
- A closed `<details>` set in a line stays in it.
- Both layouts: a page runs 1024 of its scripts instead of 100, and says so past that. tailwindcss.com sends its data in 170 inline scripts and had lost its text since `7cd66b2`, which let it start its own code; it shows about 1100 words again. No test had caught this: the saved pages with scripts (`render_quality.py run --js`) did, and had not been run after that commit.

- An opened hint with nothing to show no longer wipes two cells of the page under it (`7a2576a`; "New" read "w" in the results of YouTube).
- Scripts measure the box layout, and hear of scrolling (`tests/measuring.py`, `runtime/media_tests.rs`). Sixteen live pages kept their words; GitHub and YouTube vary by more between two runs of one build than between the builds.

- Menus pinned to the side of the screen stand beside the page that leaves a margin for them, in the box layout (W3Schools, The Rust Programming Language, the mdBook guide). Without that margin they keep rows of their own.
- Icon buttons take the name that `aria-labelledby` gives them, and rows whose words covered each other are parted (the commit bar of GitHub).

At `70bd635` all 51 terminal tests of CI pass with either layout, and `tests/memory.py` peaks at 90 MB with either. At `a2a5ec0` the engine tests pass.

The saved pages still differ from their baseline, which is unchanged. New since the four pages known before: github (words 654 to 606) and theverge (15 numbers without words), both already so at `b2c55ad`; nasa with scripts, whose missing words are slides Chrome does not show either; nodejs with scripts, whose saved copy lacks a file the page now asks for, while the live page is whole.

The mean layout score over 45 saved pages is 87.8 for the box layout and 85.5 for the first one. That is short of the 10 points task 3.9 asks for, so the first layout stays the default.

Expectations changed because they contradicted the standard: `performance` is no longer frozen; a module browser never runs `nomodule` scripts; a selector may end inside an open bracket or quote; `XMLSerializer` writes the namespace.

Open: Bing, twitch.tv and chat.zalo.me show no or almost no text in `--dump`, and neither does the login page of Discord. Bing needs more than the 64 requests a document may make; Discord needs WebAssembly. Twitch and Zalo have scripts from another origin refused (82 and 14 warnings); whether that is all they need is not confirmed.

### Large stylesheets, media queries and rows, night of 2026-12-25

Found by opening real pages, each reduced to a small page with a test:

- An element could see 1,024 custom properties and lost all of them past that. GitHub and
  GitLab state over 2,000. The limit is 4,096 names and 1 MiB of values; tables are shared.
- Media queries knew five features and only `and`. A page with separate light and dark
  stylesheets got neither (GitLab). Conditions follow Media Queries 4, in CSS and in
  `matchMedia`, checked against each other by one list of queries. The colour scheme is
  always light: the terminal's own background is not looked at.
- `table-layout: fixed`; rows inside a row that was parted; marks over pictures; fields hidden
  behind drawn controls; menus and headers beside floats; buttons in grids.
- Scripts of other sites that the broker refuses no longer take places among the 32 files.
- Intersection observers follow the reader (within two screens) once the row is known.

One older test expectation changed: `(a) or (b)` is a valid query now.

The mean layout score over the 45 saved pages is 88.2 for the box layout (first layout 85.5).
With scripts, no saved page has fewer words than before these changes by more than 0.5%.
The first layout is still the default. Still blank or plain: pages of more than 32 files
(The Verge has 68 stylesheets), and pages whose scripts come from another site without
`crossorigin` or `Cross-Origin-Resource-Policy` (Pinterest, Shopee). Both are limits kept on
purpose. Not run on this tree: hosted CI, the four distributions, a real terminal window,
real sign-ins.

### Component libraries, menus and scripted controls, 2026-12-26

Found on Facebook, Instagram, X, Radix, react-select, shadcn/ui, MUI and DigitalOcean, each
reduced to a small page with a test:

- Scripts written into their own `data:` address run, in the page and when added later.
- Elements that a script made into a control have a number. A press is the whole pointer
  sequence, so menus that open on `pointerdown` do.
- DOM members stand on the interfaces the standard gives them: a library that read the native
  `nextElementSibling` getter from `Element.prototype` took the page down. `window.event`,
  `which`, `pageX`/`offsetX`, and the rest of `XMLHttpRequest` (`upload`, `progress`, `blob`).
- A panel is drawn where a script placed it (box layout). Escape reaches the page while
  something is open, then closes the last popover or modal dialog. A field with suggestions
  tells the page that it was opened.
- One invalid handler attribute no longer costs the page its scripts; translucent colours are
  painted once; dividers of a pixel or two are lines; text for nobody is left out.
- When more than 16 scripts cannot all load within the 32 files, stylesheets go first.

Expectations changed on purpose: a trusted click has `detail` 1 (was 0); the example of an
unusable script reference is an over-long address (a `data:` script is valid now); 60 styles
with 60 scripts share the places 28 and 4 (was 16 and 16); `style` is read from
`HTMLElement.prototype`. `Page::validate` accepts one new shape of border, a box one column
wide with only its left side.

Checked on this tree (debug build unless noted): 914 Rust tests, clippy, 51 interface tests with
each layout except `videos.py`, `memory.py` (peak 90,136 KiB), TodoMVC 8/8. `videos.py` failed in
both full runs on the Sixel rate. The test was the slow part: it copied all output so far for
each piece it read. Read properly, the debug build draws 5.0 pictures per second (3 wanted) and
the optimized one 15.3, twice each. Against the build before this stretch, no saved page lost
words, in either layout, with or without scripts. The mean layout score stays 88.2. Not run:
hosted CI, the four distributions, a real terminal window, real sign-ins.

Background turns: a tick ran one round of the event loop (8 timers, one message, 32 promise
jobs) and then waited 100 ms, so schedulers that work in small steps mostly waited. A tick now
repeats rounds while work is due, for up to 50 ms, within 15 s of such time per page and 5 s more
after a user action. Measured twice each, before and after: YouTube search shows its first screen
after 12.8 and 14.7 s, now 8.6 and 6.6 s; a watch page after 19.1 and 13.7 s, now 9.7 and 11.3 s.
uctalent.io, ChatGPT, Facebook, X and Radix are unchanged.

Documents over the byte limit are cut instead of refused (`tests/capacity.py`, both modes).
cnn.com sends 7.2 MB and used to show only an error; its first 4 MB now give 608 lines.

The limits behind pages that still do not work are unchanged and need a decision: 32 files,
64 script requests, scripts of another site without permission to be embedded.

## Open evidence since the alpha

The following checks cover development builds. The alpha requirements above retain their original status.

### Where the time went (2026-12-25, task 1.2)

`--dump --trace` showed layout ahead of everything else, and each page laid out
two or three times. Three causes, each fixed in its own commit, none specific to
a site. All 53 saved reference pages render byte for byte as before.

| Cause | Fix | Saved dantri / thegioididong |
|---|---|---|
| Asking a document which files it needs laid the whole page out and threw the result away | The worker reads the head only, then renders the page | discovery 1.1 s to 0.05 s |
| A rule with an escaped name (`.sm\:flex`) was tried against every element | Escapes are read when indexing rules | 1.4 s to 0.6 s, 2.8 s to 1.0 s |
| Each element declaring variables copied its parent's whole table | Tables are shared between elements that compute the same | 0.6 s to 0.13 s, 1.0 s to 0.2 s |

The last two times are the layout of the saved page alone. Real sites in the TUI,
fast build, Standard mode, median of three loads; "before" is commit bfd32be,
from before tasks 1.1 and 1.2:

| Page | Before: page | Now: first text | Now: finished page |
|---|---|---|---|
| vnexpress.net | 0.4 s | 0.35 s | 0.5 s |
| tuoitre.vn | 0.6 s | 0.4 s | 0.6 s |
| uctalent.io/jobs | 1.7 s | 0.7 s | 1.7 s |
| github.com/rust-lang/mdBook | 1.2 s | 0.75 s | 1.4 s |
| dantri.com.vn | 2.3 s | 0.3 s | 0.6 s |
| thegioididong.com | 3.4 s | 0.75 s | 1.2 s |
| nytimes.com | 7.0 s | 1.5 s | 2.2 s |
| news.ycombinator.com | 1.5 s | 1.45 s | 1.6 s |

### First text before scripts (2026-12-25, task 1.1)

`tests/preview.py` holds the script back: the text is readable in about 0.45 s,
actions wait, the finished page keeps the place that was read, a followed link
skips the old page's scripts, a page too slow to lay out twice gets no first
view, and each visit is recorded once. The test was seen to fail with no first
view, with the skip switched off and with no deadline.

The first view is a second layout ahead of the real one, so it has a deadline of
700 ms. When it was measured, before task 1.2, dantri.com.vn and
thegioididong.com were too slow to lay out and got none; the numbers above are
current.

Not done: a followed link still waits for the old page's script downloads; no
key stops a load; a slow site is tried again on every visit; nothing was
measured on a slow machine or connection, where the 700 ms deadline may give
up more often.

### Blank pages at the M0 gate (2026-12-25)

`metis --dump --trace --resource-mode expanded --width 120`, fast build, one page
at a time on an idle machine. Causes are what the trace shows; none is confirmed
by a reduced test yet (that is milestone 5). No challenge was bypassed.

| Page | What happens | Console and script errors | Limit or rule hit |
|---|---|---|---|
| shopee.vn | 200, stylesheets load, then 4 app script bundles from its CDN are refused; blank | none | "Script response did not grant cross-origin embedding": Metis requires `Cross-Origin-Resource-Policy: cross-origin` for a cross-origin script a page inserts without `crossorigin` or `integrity`. The CDN sends none and the page sends no embedder policy, which in other browsers means no such requirement |
| discord.com/login | the first 32 scripts load, the rest do not; blank | `ReferenceError: WebAssembly is not defined` (libdiscore) | 32 resources per document (`resource_count`); 100 or more "External script unavailable or blocked" warnings. A plain request for the page shows 312 script tags with `src` |
| x.com/i/flow/login | script, stylesheet and two API calls succeed, the page stays empty | none reported at all | none seen; cause unknown |
| lazada.vn | redirected to the site's firewall block page; 3 words | "Script 4/5/7/8: not a function" on the block page | blocked by the site; Metis does not say so |
| booking.com | 202 with a JavaScript challenge; its script runs and posts reports, the page never moves on | "Success: [object]", three times | site challenge; work still pending after 5 s; not investigated further |

Also blank: stackoverflow.com answers 403 and Metis only says there is no readable
content (milestone 1.3). No longer blank: the YouTube search page printed 450 to
718 words in three runs; x.com's front page printed 103 words earlier the same
day. dantri.com.vn (4965 words, 5 s) and thegioididong.com (3038 words, 11 s)
load in the fast build; their task 0.5 failures with the debug build on a loaded
machine were not repeated.

Gaps in the trace itself: "not a function" does not name the function, and the
x.com page fails without any message.

### Drawings in the page (2026-12-26)

Inline `<svg>` is drawn in the box layout only. Tests cover the size, the colours
(attribute, rule, `currentColor`), parts from elsewhere in the page, the limits,
words inside a drawing, and markup or addresses hidden in attributes. Seen in the
emulated terminal on stripe.com, edition.cnn.com, github.com/features and
vercel.com. The mean layout score stayed at 88.2 and no page's score changed.
Not seen in a real terminal window.

### Module failures that were silent, and text written from the head (2026-12-26)

- A module that throws, at once or after an `await`, is reported as `Script N: …`
  and to `window.onerror`. The failure sat in the promise of its evaluation, which
  nothing looked at.
- What a script of the head writes with `document.write` goes to the start of the
  body from the first element that is not for the head. It was put in the head and
  never drawn. web.telegram.org now shows its own message that it needs a newer
  browser (Web Workers, which Metis does not have) instead of a blank page.

### Ports that change hands, named script errors and centred buttons (2026-12-26)

- `postMessage` and `structuredClone` transfer `MessagePort` and `ArrayBuffer`
  objects; a refused message leaves them with the sender. netflix.com stopped on
  the refusal. The older test that expected it was changed.
- `iframe.sandbox.supports()` answers instead of throwing (trello.com, netflix.com).
- A script a page adds reports its own error and place, not "Dynamic script raised
  an exception", in the warnings and to `window.onerror`.
- Box layout: the text of a tall button or centred link is in its middle, and a
  two-row button without a frame is one row. No saved page lost more than 0.1 points;
  the mean of 45 stays 88.3.

Seen on live sites the same day, not fixed:

- translate.google.com draws its page, but choosing a language or typing does
  nothing. F8 lists a blocked cross-origin script.
- khanacademy.org and bsky.app stay blank for the same reason.
- mastodon.social/explore shows posts and pictures after about 10 seconds;
  `--dump` stops waiting before that.

### Closed and written shadow trees, and the interfaces around requests (2026-12-26)

- `attachShadow` refused `closed`, `delegatesFocus` and `clonable`, so components
  of archive.org were never drawn. All three work; a test holds that a closed
  tree stays out of `shadowRoot`, `assignedSlot` and outside event paths.
- `<template shadowrootmode>` builds the tree it describes. MDN shows its search
  box and language menu (saved copy 6,262 to 6,318 words with scripts).
  Not done: the same without JavaScript, and `slotAssignment: "manual"`.
- `Attr` is a `Node`, and `XMLHttpRequestEventTarget` exists: whatsapp.com and
  apnews.com walk those chains.
- 512 active observers with 1,024 registrations instead of 64 and 256
  (archive.org uses more than 64). The test of the limits was changed with them.
- The test that compares kept styles with fresh ones ran close to the time a
  script may take and failed once under load. It now runs 90 short sequences
  instead of 45 long ones.

### Transforms and refused requests as scripts expect them (2026-12-26)

- `getComputedStyle(…).transform` is the matrix the functions amount to, as the
  standard says. It used to be the text of the rule, on which animation
  libraries stop (gsap.com). One older test expected that text and was changed.
  A `calc()` inside a transform is still returned as written.
- `fetch` rejects with a `TypeError` when a request may not be made, not with the
  `QuotaExceededError` of Metis's own limit. remix.run writes to the message of
  that error, which an exception of the other kind does not allow.

### Packed streams, and less memory for every page (2026-12-26)

- `CompressionStream` and `DecompressionStream` handle gzip, deflate and
  deflate-raw inside the page's own virtual machine, up to 32 MB unpacked. They
  were compared with zlib on 1200 generated inputs, cut at random places and
  damaged; damaged, cut short and overlong data is refused. The code is compiled
  only when a page uses it.
- A `TransformStream` whose `transform` sent nothing on for a chunk used to stop
  for good.
- The table of international domain names is read when such a name first comes.
  An empty page takes 6.8 MB of script memory instead of 9.1, and a small page
  was ready in 197 ms instead of 300 (one run each).
- A blank page whose scripts were blocked for coming from another server says so.
- `HTMLScriptElement.supports` answers for classic, module and importmap.

### Pages that came out empty (2026-12-26)

Found by opening thirty popular sites; every cause has a test of its own.

- A page that hides everything with `visibility` until a script has chosen its
  colours is shown when nothing else is left to show. geeksforgeeks.org went
  from 0 to 645 words. A page that hides only a part of itself is unchanged.
- An empty list item beside an empty heading made the whole page invalid. The
  random page test found it; it was there before.
- The answer to a `HEAD` request that names an encoding no longer fails.
- `matchMedia` gives up to 4096 lists instead of 256 and reads each question
  once. paypal.com went from 0 to 1680 words with this.
- Drawings have their own interfaces (`SVGSVGElement`, `SVGPathElement`…), and
  the effect of an animation can be replaced. figma.com went from 313 to 688.

### Styles kept across changes of the tree (2026-12-26)

Scripts often insert an element, measure and remove it. Every such change used to
drop all computed styles. Now a style is dropped only when its element, an
ancestor, or a sibling that one of its selectors looked at changed; `:has()` is
asked again only in the part that changed. `:has` with a sibling argument,
`:empty` before a sibling combinator and `[style]` still start over.

- On deno.com, reading `transform` through its animation library took 33 ms for
  each element and takes 2 ms. Its scripts, which always met the 5 s limit,
  finish in 2.3 s.
- 45 random sequences of changes compare every kept style with a fresh one; each
  rule was removed in turn to see a test fail. Focus, form states, a new
  fragment and moved stylesheets have tests of their own.
- State selectors (`:checked`, `:focus`, `:placeholder-shown`…) now reach
  `getComputedStyle`; the parser used to drop those rules.
- The methods of `console` can be replaced, as in browsers. vietnamworks.com
  (168 words before, 6792 after) and coursera.org failed on this.
- `Intl.Locale` has `maximize`, `minimize` and `getTextInfo` for common languages.

### Background pictures, captions and walls of logos (2026-12-26)

Seen in the emulated terminal: the video previews on react.dev; svelte.dev, whose
own error page replaced it because a script read `video.textTracks[0]`; and
ycombinator.com, where a fixed layer of 32 logos stood above the page and is now
at its end. Such a layer has at least four pictures and shows no words and
nothing to press. The mean layout score stayed at 88.3 and no page's score
changed.

### Old markup and icon names (2026-12-26)

`bgcolor`, `<font color>` and `<body text>` give colours, below any rule. In the
box layout an unnamed picture of at most 20 pixels on a side, outside of a
control, leaves no mark; a frame around an icon takes no rows; and a control made
for an icon keeps a name of two or more words on one line, up to 24 cells. Seen on
news.ycombinator.com, paulgraham.com, vnexpress.net and lobste.rs. The mean layout
score went from 88.2 to 88.3 (ycombinator 86.7 to 89.3, mozilla 90.3 to 91.7,
reactdev 87.7 to 87.6).

### Video test (2026-12-25)

`tests/videos.py` "old pictures pile up" (task 0.6, 2026-12-25) was a test fault:
it counted pictures while a new one was only half read. Under load it failed 2 of
13 runs before the fix and 0 of 19 after it. A separate failure remains: the debug
build can miss the Sixel rate of 3 pictures per second on a loaded machine (1 of
20 runs). Later the reader of the test proved to be the slow part and was fixed
(see the 2026-12-26 entries).

### 2026-12-25

Live sites of [PLAN-v0.2.md](PLAN-v0.2.md) section 7: one run of `tests/live_sites.py` (task 0.5) with the debug build, Expanded, 120 columns, on x86_64 WSL2. Other builds and tests were running (load average 8 to 11 on 6 cores), so the times are upper bounds. A pass means only that the expected text and link count were in `--dump`; layout, navigation, sign-in and playback were not checked. 9 of 15 `ok` sites, 1 of 3 `login` sites and 1 of 3 `blocked` sites passed.

| Site | Expect | Result | Seconds | What was seen |
|---|---|---|---|---|
| uctalent.io/jobs | ok | Fail | 4.7 | "No matching jobs". The server's page data lists jobs with pay |
| vnexpress.net | ok | Pass | 2.1 | |
| dantri.com.vn | ok | Fail | 30.5 | Renderer response deadline exceeded. Same on three other runs at load 5 to 12; not measured on an idle machine |
| tuoitre.vn | ok | Pass | 2.6 | |
| Wikipedia (Rust) | ok | Pass | 20.6 | |
| MDN (`flex`) | ok | Pass | 8.2 | |
| github.com/rust-lang/mdBook | ok | Pass | 13.6 | |
| Hacker News | ok | Pass | 2.8 | |
| reddit.com/r/rust | ok | Pass | 23.6 | |
| docs.rs/serde | ok | Pass | 1.7 | |
| YouTube search | ok | Fail | 7.4 | No readable content |
| facebook.com/login | login | Pass | 4.5 | |
| x.com login | login | Fail | 2.0 | No readable content; the server sends a script-only shell |
| discord.com/login | login | Fail | 1.9 | No readable content; the server sends a script-only shell |
| chatgpt.com | ok | Pass | 2.9 | Message box shown; sending not checked |
| tiki.vn | ok | Fail | 2.2 | Menus and categories, no product prices |
| thegioididong.com | ok | Fail | 28.1 | Renderer response deadline exceeded. Same on three other runs at load 5 to 12; not measured on an idle machine |
| shopee.vn | ok | Fail | 1.0 | No readable content. A direct request got HTTP 200 and an application shell, no block page |
| lazada.vn | blocked | Fail | 1.1 | The server sends a firewall block page; Metis shows an empty page without a reason |
| stackoverflow.com | blocked | Fail | 0.8 | HTTP 403, `cf-mitigated: challenge`; Metis reports only "no readable content" |
| Google search | blocked | Pass | 2.2 | The "unusual traffic" page is shown |

No challenge was attempted and the browser identified itself as Metis.

Development fixes following the review:

- The broker keeps the final HTTP method after redirects. Automatic capacity retries can reuse an unopened GET response before page scripts run. A later script budget failure can mark a GET site for the next visit. The browser preserves the page already shown. `tests/continuity.py` checks request logs and the visible confirmation for direct POST, 307 and 303 when a script timer hits its deadline. A restored or reopened tab does not request the address of a POST result again (`tests/session.py`, `tests/continuity.py`).
- An explicit Standard session and custom resource limits take precedence over per-site expansion. Automatic expansion checks host memory and cgroup v2 ancestors. It stays disabled when a v1 memory controller is detected and available memory cannot be established. The address bar and F8 report the effective document budget. `tests/notices.py` and the broker unit test cover this policy. A real constrained cgroup run remains open.
- Inline images use a bounded queue, reserve bytes before concurrent reads and retain the charge across tab activation and same-document fragment navigation. Switching away signals cancellation. The foreground uses a shared 24 MiB allowance for retained RGBA samples. `tests/pictures.py` checks concurrent image delivery, policies and terminal output. The Rust test checks the document budget across tab switches and fragment navigation.
- Intrinsic width includes a leading breakable space after inline markup. The new engine fixture checks `<strong>1</strong> item left` beside a link. All 8 live TodoMVC examples pass (`tests/live_pages.py todos`). The release artifact still requires passing evidence.
- Hosted CI now includes the inline-picture PTY check. The shared release test manifest adds pictures, session restore, continuity, recovery, SSO, WebSocket, IndexedDB and uploads. Distro and package acceptance for this change remain open.

- Without Kitty or Sixel a picture cell still has two colours, but its shape is now chosen from a 2 by 2 grid. Unit tests in `media_view.rs` cover the shapes, near-even cells and 16 colours. No real terminal window has been checked.
- Script writes (PUT, PATCH, DELETE) and `Authorization` follow the CORS method and header lists (`tests/sso.py`).
- `calc()`, `min()`, `max()`, `clamp()`, content-sized grid tracks, state selectors and the one-row limit on empty space have engine tests. `:has()`, popovers, constructed stylesheets and the CSP replacement for `Function` have runtime tests. GitHub's repository page needed these: it loads with commit messages and dates and without warnings in Expanded.
- Connection attempts are repeated within the connect timeout. On the development network, where some first packets are lost, Hacker News went from 12-14 s to 1.4-6.5 s. Other networks were not measured.
- The 41-site corpus still flags four sites against the unchanged baseline. Node.js has 12% empty rows where it had none, because spacing is now honoured. Tailwind stacks an 18-column colour palette. Y Combinator and DEV have fewer words: text shown on hover only and repeated hidden titles are gone. The baseline should change only after these are accepted.

The original review below describes `c19985c`.

Review of `c19985c` on x86_64 WSL2. The cached 41-site corpus passed at `4e5a589` in both modes. With the same inputs and baseline, `tests/render_quality.py run` and `run --js` both flagged the same five sites on the new build.

| Priority | Observed behavior | Next acceptance check |
|---|---|---|
| P0 | A loopback form returned a confirmation from `POST /saved`. A timer from a 300 KB external script exceeded its deadline. The TUI then sent `GET /saved` and replaced the confirmation. With `auto_expand = false` the confirmation stayed. | Preserve the final HTTP method from `Exchange::send` through the broker. In [the TUI retry path](../src/browser/updates.rs#L199-L210), keep POST results on screen when a page outgrows its budget. Check the request log for a direct POST, a 307 and a 303. Never resend a form automatically. |
| P1 | With a fresh profile and `--resource-mode standard`, Metis requested a script over 2 MB twice and executed it. The Standard case in `tests/capacity.py` explicitly disables automatic expansion. | Test the flag with an untouched profile, show the effective per-site mode and give an explicit Standard choice precedence over automatic expansion. Check available memory inside a constrained cgroup. |
| P1 | A loopback gallery of 16 padded PNGs of 3 MiB each served 11 full responses (33 MiB). The broker [checks the 32 MiB limit before the read and charges bytes afterwards](../src/network/pictures.rs#L139-L171). Switching picture jobs between tabs also resets the counter. | Reserve bytes across concurrent reads per document, bound the job queue and cancel stale work. Verify the cap with parallel transfers, unknown lengths and tab switches. Measure both the document and picture workers. |
| P1 | At 120×24, Y Combinator, Bootstrap, Stripe, GitLab and DEV regressed. Without external scripts, Stripe's blank rows rose from 28% to 45%. Y Combinator fell from 1,499 to 1,117 words and DEV from 1,843 to 1,635 compared with `4e5a589`. | Compare the actual content and link targets, including narrow terminals. Keep the existing baseline until the differences are understood. |

The first three observations used temporary local PTY fixtures. The POST and Standard cases reproduced on both debug and optimized builds. Permanent regression tests are still needed.

- The optimized development binary passed `tests/console_vm.py` on a 1,024 MiB Debian guest with kernel 6.1.0-54-cloud-amd64 and serial console ttyS0. Five tabs and 25 navigations peaked at 53,920 KiB total RSS with one worker and a clean exit. Packaging and the full distro matrix remain separate release checks.
- The five-tab workload in `tests/memory.py` peaked at 82,852 KiB total RSS in debug and 51,296 KiB in the optimized build over 25 navigations with one worker. The separate debug gallery reached 137,880 KiB with two workers. The five-tab fixture contains no pictures.
- Formatting, Clippy and 736 Rust tests passed. The ignored codec test and `tests/videos.py` passed with the cached Debian FFmpeg runtime. The host lacked FFmpeg and the video test failed without that runtime. Startup, browsing, security, pictures, terminal modes, real tmux and authenticated loopback SSH passed on the debug build.
- Live search through DuckDuckGo to Wikipedia, find and Back passed, as did the GitHub repository → directory → source → find workflow. Google redirected to a traffic challenge. YouTube search returned a numbered result in Expanded. Watch navigation, playback and live sign-in remain unverified on this build.
- Expanded TodoMVC passed 6 of 8 workflows. In Svelte and Backbone, filter links separated `1 item` from `left` in reading order. A diagnostic run accepting the intervening controls completed the remaining actions on both sites. The original checks still fail.

### 2026-12-24

- Development multipart POST. `tests/uploads.py` checks the native review prompt, cancellation, refusal of a symlink and cross-origin destination, hidden form fields, basename privacy and the exact confirmed bytes after the source file changes. Multi-file selection, script file access and live-service uploads remain open.

- IndexedDB. Engine tests in `runtime/indexeddb_tests.rs` cover indexes, cursors, key ranges, key generators, typed keys and values across a reload, aborts, failed upgrades, blocked upgrades and the per-site limit. `tests/indexeddb.py` checks rollback, read-only refusal, persistence across restart, origin isolation and deletion through a PTY. No live site's use of IndexedDB was checked.

- Odd tags and page dialogs. An overlong or control-character script or stylesheet address, a long form action, an unknown form method and a hidden field over 64 KiB each used to replace the whole page with a renderer error. `tests/odd_pages.py` and two engine tests check that the page stays, that nothing is requested for the bad tag and that a form with incomplete state refuses to submit. The same PTY test opens and closes a script dialog from the keyboard and finds the dismissed `confirm` in the diagnostics.

- Page APIs. `runtime/platform_tests.rs` covers performance marks and observers, the selection, pointer event construction, dialogs, prompts and elements as window properties.

- Script-recovery window. A route retry after a heap failure stays eligible for 75 seconds in Expanded instead of 20. A Rust test checks both limits.

- Three-tab retention. `tests/continuity.py` verifies separate JavaScript counters through nonsequential switches and least-recently-used eviction on opening a fourth eligible page. The evicted tab reconstructs its VM from its snapshot with no repeat GET. `tests/worker_clock.py` rejects an out-of-range restore. The admission cap does not bound later per-page JS allocation, and the shared process can still exhaust its limits.

- Development build, first continuity checks. `tests/continuity.py` reproduces the former POST-to-GET loss and checks the extra confirmation, cancellation, a 307 and a 303. Two small same-origin pages retain separate counters across switching and closing. A form draft and a standalone input draft stay in their own tabs. Clearing history removes both old F9 offers across restart while preserving the active tab and bookmark. A Rust test checks transaction rollback and the option to keep previous sessions.
- `tests/worker_clock.py` checks that the paused slot rejects an active document, scripted discovery, origin changes, opaque policies and oversized content. `tests/browsing.py` forces cross-origin eviction to check startup POST replay denial. Expanded tabs and incompatible documents can still lose script state. General tab persistence and live-site sign-in remain open.
- The follow-up continuity test keeps a reference to localStorage across tab switches. A second tab changes a value, the first reads and clears it, and the second observes the deletion. Each retains its own sessionStorage. The worker rejects an oversized snapshot before consuming the paused document. The follow-up PTY check observes Window storage events on resume through both onstorage and addEventListener. It verifies insert, update, remove and clear with the source URL, storage identity and values before any user interaction. Exact multi-write order, per-write source attribution and execution while paused remain open.
- `tests/recovery.py` covers a click that updates the address without replacing the page. Both `L` and a number followed by `L` open a plain link in the current tab. The test checks query preservation, Back and refusal of controls and download links.
- Live checks on the development build passed for Standard search through DuckDuckGo to Wikipedia, find and Back, GitHub source navigation on retry, and all eight Expanded TodoMVC examples. YouTube results were missing on the first direct attempt. On retry, `tests/live_pages.py youtube-direct` reached a watch URL, showed `[video]` and returned to results with Back. With Enter the address changed but the video element was missing after 60 seconds. Playback, reliable site-script navigation and Google search remain open.
- The debug build peaked at 73,052 KiB total RSS for five tabs and 25 navigations with one live worker. The tmux session and authenticated loopback SSH PTY passed. Debian, Ubuntu, Fedora and Arch userspaces on the host kernel passed doctor, startup, continuity, recovery, terminal and configured-limit checks. Debian warned about a missing weak `GLIBC_2.39` version on this host-built executable. The 1 GB console VM, full release matrix and hosted CI still need a fresh run for these changes.

- Everyday browser functions on the development build: stored site data, HTTP Basic sign-in, private sessions, choosing a form's submit button, field checks, bookmark files, search keywords, numbered tabs and clearing history. `tests/everyday.py` and `tests/site_data.py` drive them through a PTY against loopback servers, including a refused password, a login that must not follow a redirect to another origin, a sandboxed document that must leave stored data alone, and a private session ended by a key and by SIGTERM. `tests/faults.py` covers a killed renderer, a blocked host in the resource cache and an interrupted `--dump`. No sign-in, storage or bookmark claim is made for any live site.
- Sign-in and web application support on the development build: `tests/page_cookies.py` (script cookies, HttpOnly isolation), `tests/sso.py` (a cross-site form sign-in, redirects, `form-action`, loops, cross-origin POST with and without preflight), `tests/websocket.py` (messages, subprotocol, cookies, closing, refusals, limits, flooding, tab switches) against loopback servers. `crypto.subtle` was compared with Node's implementation on 2,702 random cases outside the repository; a unit test keeps reference values. A `wss:` echo exchange with two public servers worked once by hand. No sign-in on a real site has been tested.
- `tests/recovery.py` now also covers a clicked route whose scripts are stopped at their deadline, not only by heap exhaustion. The reopened link also gets its own navigation deadline. After this change one live Expanded run went from YouTube results to a watch page with Enter; the results page itself failed to load in two of the preceding runs, so this is not repeatable evidence.
- Still missing compared with an ordinary browser: multi-file uploads (outside the v0.1 contract), frame documents inside their page, PUT/PATCH/DELETE and `Authorization` from scripts, public-key `crypto.subtle`, per-write storage events, blobs in IndexedDB, service workers, Digest/NTLM sign-in and page source view.
- Review fixes on the development build, uncommitted: typed words during a load, form field names, home-screen keys, one shared key table, renderer crash causes with one scriptless retry, grouped settings, dim link numbers, main-content start, per-site Expanded budget, administrator policy, a Vietnamese interface, a man page and `scripts/deb.py`. `tests/usability.py` checks typing during load, home keys, form names, the policy, home bookmarks, the language switch and the per-site budget through a PTY. The crash retry has no end-to-end test: only the cause text is unit tested. The connect retry has no test. The `.deb` was built and listed, not installed.

- Usability fixes on the development build: wrapped load errors, bookmark removal, a command list, reopening closed tabs, Markdown saving, `--dump`, main-content jump, own keys, system certificate roots, a four-row chrome and no redraw while idle. `tests/commands.py` checks these through a PTY, including silence over an idle second; `tests/session.py` and a unit test check the kept earlier session. On an x86_64 WSL2 host the release build used 27 ms of CPU over ten idle seconds on the home screen. System certificate roots have no automated test.
- Release checks on the uncommitted development tree passed: four pinned distros, the 1024 MiB serial-console VM (peak 34,420 KiB, one live worker), transports, host validation with the live GitHub check, dependency audit and package checks. Reports: [development checks](validation/dev-2026-12-24/README.md).
- GitHub's linked stylesheets total about 2.6 MB, more than the 2 MB Standard budget, so its menus stay open there. A page whose stylesheets were cut now opens at its `main` landmark; `tests/commands.py` checks this and a control page that fits. Expanded mode renders the repository with its menus closed.
- `p` hands a video page to mpv. One headless mpv run with yt-dlp played a public YouTube video for three seconds; this does not certify the handoff for other videos or networks.
- `tests/session.py` sends SIGTERM in the picker and SIGTERM, SIGHUP and SIGINT in the browser. Each run leaves the alternate screen, mouse and paste modes, restores echo and exits with 128 plus the signal number. It also kills Metis with three tabs open and restores them with F9, checking that only the tab in front makes a request, and that an unfinished download asks before quitting. `tests/player.py` checks SIGTERM while mpv holds the terminal. The restored terminal after a panic was checked by hand once with a temporary panic; no automated test covers it.
- Engine tests cover menu labels whose checkbox is hidden by an attribute, inline style or stylesheet, and labels with other words.

### 2026-12-23

- [Runtime and web quality plan](PLAN-runtime-quality.md). On the original `cc7c93f` build, a later History write moved a pending relative Location from `/items/next` to `/basket/next`. A relative base moved from `/static/assets/` to `/items/assets/`. A delayed Fetch under `base-uri 'none'` reached `/basket/product` instead of `/items/product`. All three cases now reach the expected HTTP paths in `tests/navigation.py`. It also checks link selection, a dynamic base, cloned Requests and delayed XHR. Engine and broker tests cover rejected credentials, invalid base URLs and forged captured origins. These fixtures do not establish live-site compatibility.

### 2026-12-22

- In Expanded mode, `python3 tests/live_pages.py todos` passed the create, toggle-all, individual toggle, clear and input reset checks on React, Vue, Svelte, Preact, Angular, Ember, Backbone and React Redux. Angular previously left the submitted text in the input. A bounded turn for deferred form updates now precedes Enter. `tests/modern_web.py` reproduces the deferred update locally and checks that a newly disabled input receives no Enter.
- `tests/navigation.py` covers direct and redirected entry to a page that calls `replaceState` and immediately pushes a relative URL. Back and Forward now restore both states without any further HTTP requests. Opening and closing a Home tab also preserves the original page's JavaScript counter. Rendering a different document still evicts that VM.
- `tests/browsing.py` checks binary and URL-encoded POSTs, gzip declarations, redirect cleanup, cloned response bytes, cross-origin refusal and oversized input. `tests/capacity.py` checks that same-origin Fetch responses of 1,048,577 and 4,194,304 bytes work only in Expanded. Both modes reject a 4,194,305-byte response and a 1,048,577-byte cross-origin response even with a CORS grant. Small cross-origin and same-origin controls then succeed.
- Both 120-column offline corpus passes (static and JavaScript) cleared the existing 41-site render baseline without changing it. This measures layout regressions only.
- The eight live TodoMVC workflows have a separate manual and weekly GitHub Actions workflow. Its JSON report contains case names, timings and outcomes. Hosted execution has not been verified.
- On the development build, `tests/live_pages.py youtube-watch` reached a visible video element with `O` and returned to results after closing the tab. `youtube-enter` reached the watch URL but found no video element within 60 seconds. A diagnostic run observed a successful HTTP 200 response for the navigation data after binary POST and response-limit changes. The missing in-page content remains unresolved. Neither check establishes playback.
- `tests/github_smoke.py` traversed a public repository and found a function in a source file. The five-tab, 25-navigation debug run of `tests/memory.py` peaked at 66,128 KiB RSS with one live worker. The Expanded capacity fixture peaked at 128,566 KiB in a separate run.
- Google still redirected to a traffic challenge. See [Google search](#google-search). No new release artifact, distro, transport or console VM results are claimed.

### 2026-12-19

- The release evidence in `docs/validation/` binds to the alpha binary. The 2026-12-24 checks ran on an uncommitted tree; their reports are in `docs/validation/dev-2026-12-24/` and must be regenerated from a committed tree before a release.
- Google search results remain blocked; see [Google search](#google-search) below.
- In Expanded mode, `tests/live_pages.py youtube-watch` opened a numbered search result with `O`, reached its watch URL, found the video element and returned to results after closing the tab. Pressing Enter instead lets the site's script handle the click. It changed the address to the watch URL, but the video was still missing after 55 seconds. Native playback and general browsing remain open. See [EXPERIENCE_UPGRADE.md](EXPERIENCE_UPGRADE.md).
- `tests/navigation.py` verifies a retained JavaScript document through same-origin History pushes and replacements, Back and Forward via both the keyboard and script, event order and relative link resolution. The local server sees no document fetch during those transitions. Tests independently cover origin, credential, CSP and traversal rejections. A site reading `location` in the same call stack still sees the previous address until broker confirmation.
- `tests/experience.py` observes elapsed fetch time and a separate render phase. The navigation fixture holds a response open and checks that old content and actions disappear while loading. `tests/notices.py` distinguishes HTTP 429 and 503 documents from a failed script on a successful page.
- The 41-site static and script-enabled corpus runs both pass with unchanged baselines at 120 columns. In the cached watch page, discarding excess height reserved for the compact video label brought the blank-row share from 25% to 19% with all 433 words retained. No claim is made about playback.
- The watch-page snapshot after 40 ticks contains one search component, one input wrapper and one search form. Earlier [observations](DEVELOPMENT_LOG.md#youtube-masthead-search-box-built-more-than-once-still-open) of repeated construction during attachment remain distinct from the final visible state. No reference-browser lifecycle comparison has been made.
- `tests/guarded_dns.py` uses two loopback servers and an isolated hosts file. The name of the user-requested document changes its address before the first response. The real broker refuses every subsequent stylesheet, script, fetch and module request from the public-name document. All seven resources reach the second server in the local control. This covers the browser through a PTY with simulated name resolution. No external DNS service is involved.
- Reader view is a development feature outside the v0.1 contract. Its evidence is the worker and browser unit tests and `tests/modern_web.py`. It recognises only a visible `main` landmark or a single article.

## Google search

**Not working.** Another check on 2026-12-22 still reached the `/sorry` address without any result. A live query in expanded mode ends on `google.com/sorry/index`, HTTP 429, a CAPTCHA about unusual traffic from the network. No result title or link is shown. `python3 tests/live_pages.py google` reproduces it and fails.

Found on 2026-12-18, from the live broker and a sandbox replay of the captured response:

1. `/search` answers 200 with a script challenge. Its token program appends a hidden sourceless `iframe` and reads `contentWindow`. Metis had none, so the program disabled itself and sent the text of its own error as the token, which Google answered with 429. This gap is fixed: blank frames now have a separate realm (`runtime/frame_tests.rs`), and the unmodified captured challenge produces a token.
2. With a token, the live request still gets `302` to the CAPTCHA page. The challenge stores the token in a script cookie and, when it cannot, puts it in the URL; Metis takes the second path because page scripts get no cookies. A one-off broker patch that sent the same token as the `SG_SS` cookie got the same 429, so script cookies would not have changed the answer in that run.

**Unknown.** Whether Google rejects this client or this network address. Several automated queries, some with the broken token, had been sent from the same address that day, and no control query from another browser on that address was made. The CAPTCHA was not attempted, and the browser identifies itself as Metis; neither should change. To tell the two apart, run `tests/live_pages.py google` from an address with no recent automated queries, or compare with an ordinary browser on the same one. Results pages have not been reached, so their layout and link following are unverified.

### Forms with one field, 2026-12-26

In the box layout a form whose only field is one line of text is opened by the
number in front of that field, without the words "open form" on a row of their
own. Forms with more fields, or whose field is not drawn, keep those words.

The "Pricing" link in GitHub's header sat one row above the menu buttons beside
it. The buttons take a negative vertical margin that cancels their own padding,
and only the padding was applied. See "Negative margins" below.

### Scripts of other origins, 2026-12-26

The user approved loading cross-origin classic scripts as other browsers do, which
lifts the limit recorded above for pages whose scripts come from a content network.
Kept: no cookies or Origin on those requests, no plain HTTP on an HTTPS page, no
private address from a public page (checked at every redirect), the content security
policy, `Cross-Origin-Resource-Policy`, the JavaScript MIME type, and muted errors.
Scripts from advertising and telemetry hosts of another origin are now skipped at
discovery, so they take none of the 32 places. `tests/foreign_scripts.py` covers
scripts named in the page and added by a script, redirects, refusals and muting;
`src/network/private_tests.rs` covers the private, plain HTTP and tracker refusals,
which two local servers cannot show. Not changed: the limits on files, requests and
modules per page.

### Unbound listeners, unclaimed rejections and `fetch`, 2026-12-26

Found by following why one shopping page stayed blank once its scripts ran:

- `addEventListener`, `removeEventListener` and `dispatchEvent` threw when called with
  no object. They now act on the window, as Web IDL says.
- A promise rejection that nobody handled was recorded nowhere. It is written to the
  console, so it shows in F8 and `--trace`.
- `fetch` called the page's `XMLHttpRequest.prototype`, so a page that wraps those
  methods saw its own wrappers run from inside `fetch` and fail. It now takes the
  originals before any page script runs.

The page draws its header after these. The rest waits behind the site's own bot
check, which Metis does not try to pass.

### An intermittently blank page and the file limit, 2026-12-26

`pinterest.com` in Expanded mode: 1 of 4 loads showed text with the limit of 32 files a
page. The page names 70 to 77 files. In a throwaway build allowing 128, all 6 loads
showed the same 424 words, with no missing script, after 8 to 13 seconds and 11 to
13 MB. Peak memory was not measured. The limit is unchanged.

### Negative margins, 2026-12-26

A negative top or bottom margin now takes back that many rows of the same box's
padding (new layout only); it still never draws one box over another. On the saved
pages the mean stays 88.3; GitHub goes from 89.4 to 92.4, docs.rs from 91.1 to 93.8,
the YouTube results from 84.6 to 88.0, and no page drops more than 0.6.

### Boxes pinned to a side of a bar, 2026-12-26

An absolutely positioned link or button with neither `top` nor `bottom` now stays in
its row, and a short one is not squeezed by the columns beside it (new layout). The
"Log in" and "Apply" pair of one saved header is level with its menu again, as in
Chromium; the page goes from 89.3 to 89.6 and the mean stays 88.3.

### More files a page in Expanded mode, 2026-12-26

The user approved raising the limit of 32 script and style files a page. Expanded mode
now loads 128; Standard keeps 32, and the byte and memory ceilings are unchanged. A
saved Expanded profile that still carries 32 is read as 128. A page that names more
files than its mode loads says so.

Measured on the live sites in Expanded mode: `pinterest.com` showed its 424 words in 5
of 5 loads (1 of 4 before), after 10 to 18 seconds with 11 to 13 MB of files. Peak
resident memory of the whole process tree was 229 MB there, 197 MB on `theverge.com`
(12 s), 107 MB on a DigitalOcean listing and 94 MB on `vnexpress.net`.
`tests/memory.py` passes with its 256,000 KiB limit.

Still at their old values: 64 script requests and 128 modules a document.

### Large CSS blocks, 2026-12-26

A block of CSS was read only up to its first 512 declarations. Design systems put
thousands of variables in one `:root` block (2,712 on `pinterest.com`), so rules that
used later ones lost their sizes and colours; a hidden-for-sight label there was drawn
on every page load. A block is now read up to 8,192 declarations and nested rules. On
the saved pages the box layout keeps its mean of 88.3; `theverge` goes from 86.6 to 85.2
(84.6 in the default layout, from 86.7), the lowest change being 1.4 to 2.1 points.

Fixed the same day: applying those variables gave the overlays of YouTube's buttons a
visible border colour. A box with `opacity: 0` now draws no frame and no fill, and takes no
rows for them (its words are still shown, for text that fades in). An empty box of the
colour already under it no longer holds a row either. The saved page is back to 82.8 in
the default layout (78.0 before, baseline 82.6); no saved page dropped in either layout.

### Reopening a page that does not fit, 2026-12-26

- `metis --dump` now does what the terminal does when no `--resource-mode` is given: a
  blank page that was over the Standard budget is loaded once more in Expanded mode.
- A blank page that names more files than Standard loads is reopened the same way, in the
  terminal and in `--dump`. A page with something to read is left as it is.
- Seen on the live sites: `x.com/i/flow/login` showed nothing from `--dump` and now shows
  its sign-in form. `discord.com/login` is reopened and still blank: it needs WebAssembly.
  Covered by `tests/blank_reasons.py`.

- Alt text that is only the file name of an icon (`icon`, `icon-search`,
  `header_icon_location`, all seen on `tiki.vn`) is drawn as `▪`, and a link that holds
  nothing else is named by its other attributes or address.
