# Metis

Experimental Rust terminal browser for Linux without a desktop. The alpha implements a deliberately limited web platform; see the compatibility contract and acceptance evidence below.

## Development upgrade

The current development branch improves rendering and TUI behavior, including width-based screen media queries, inherited CSS variables and padded block backgrounds. Google and YouTube compatibility is still being developed; the published alpha does not establish those capabilities. Downloads are available in the development TUI via F7 (`d` saves a link, `D` saves the page), with per-profile storage and progress/cancel. Direct raster image URLs open a preview, drawn with [real pixels](#sharp-pictures) where the terminal can show them and with characters elsewhere; `i` lists images in an HTML page for preview. PNG/JPEG/GIF/WebP/BMP/ICO decode inside the sandbox, with ASCII fallback on monochrome terminals. With the optional system `ffmpeg` package, direct video URLs open a silent character preview; `v` lists embedded videos, Space pauses/plays and Left/Right seeks. Previews cover the first 30 seconds at 15 fps, within a 16 MiB input limit. HLS/DASH/MSE/DRM and YouTube playback are not supported. Online search suggestions can be enabled in Settings; they use a configurable OpenSearch JSON endpoint, defaulting to DuckDuckGo, and send search text without profile cookies. See [the active acceptance ledger](docs/EXPERIENCE_UPGRADE.md). Run the current source with `cargo run --locked`.

### Sharp pictures

Pictures appear inside the page. **Pictures in pages** in Settings turns them off. Terminals without a desktop can still show real pixels. Metis asks the terminal at startup and uses the Kitty graphics protocol (Kitty, Ghostty, WezTerm) or Sixel (Windows Terminal 1.22 or later, foot, xterm with Sixel enabled, tmux built with Sixel) for pictures and videos. Other color terminals get quarter blocks, twice as fine across as before; the Linux console gets half blocks and monochrome terminals ASCII. A smaller terminal font makes both sharper. ASCII borders or the Monochrome theme in Settings turn pixels off. If the terminal is misjudged, set `METIS_GRAPHICS` to `kitty`, `sixel` or `none`. `sextants` is finer still if your font has those characters.

### Playing videos in mpv

Video tools are optional, need no desktop, and are never installed by the running browser. `metis doctor` says which ones are missing and how to install them on this distribution. With FFmpeg, Enter on a `▶` player shows a silent preview in its place in the page. Without FFmpeg, Enter there or in the `v` list plays the video in mpv instead of previewing it.

Metis cannot play YouTube and similar sites itself. With `mpv` installed, `p` opens the current page, or the video selected in the `v` list, in mpv; `P` opens the selected link. With a desktop, mpv opens a window. Without one, such as over SSH or on a server, the video plays in the terminal, with real pixels if both the terminal and this mpv support the same protocol and as colored Unicode half blocks otherwise, with sound if the machine has audio; `t` always plays there. Space pauses, Left/Right seek and `q` returns to Metis. Terminals without color get a rough ASCII picture. Over SSH the sound plays on the remote machine. Sites such as YouTube also need a recent `yt-dlp`. mpv connects on its own, without the profile's cookies, so videos that need a sign-in do not play.

If YouTube refuses the stream (HTTP 403), prefer its HLS streams in `~/.config/mpv/mpv.conf`:

```
ytdl-format=bv*[protocol^=m3u8][height<=1080]+ba[protocol^=m3u8]/b[protocol^=m3u8]/bv*[height<=1080]+ba/b
```

yt-dlp also wants a JavaScript runtime for YouTube; with Node.js installed, put `--js-runtimes node` in `~/.config/yt-dlp/config`.

## Run

The normal entry point is **`metis` with no arguments**:

```text
metis → choose or create a profile → browser TUI → enter a website address
```

The browser stays open while you follow links, switch tabs, and open other websites from its address bar.

Install Rust stable and Bubblewrap using your distribution's package manager.

```sh
cargo build --locked
cargo run -- doctor
cargo run
# Or, once installed:
metis
cargo run -- profile create work
cargo run -- profile list
```

Launching `metis` opens the profile picker. Use Up/Down and Enter to select a profile, or `n` to create one. On first launch the create-profile form is open automatically. After selecting a profile, type a domain such as `github.com` directly in the address bar and press Enter; HTTPS is added automatically. No URL argument is required.

`--profile NAME` is an optional shortcut to skip the picker. A URL argument remains optional.

For experimental larger pages and scripts, start a session with:

```sh
cargo run --locked -- --resource-mode expanded
```

This still opens the profile picker and browser TUI. The flag applies only to this session. To save a preset, open Settings (`s`), select Resource preset, press Enter and reopen the profile.

With the default profile settings, Metis can give a site the Expanded budget when a GET page's resources exceed Standard and the system and its cgroup have enough memory. It can retry resource discovery before page scripts start. Later script failures can mark a GET site for Expanded on its next visit. F8 shows the current document's budget. Use `--resource-mode standard` to keep that session on Standard, or turn off Larger budget when needed in Settings to keep automatic expansion off for the profile.

| Default budget | Standard | Expanded |
|---|---:|---:|
| HTML / shared scripts and CSS | 2 MB / 2 MB | 4 MB / 24 MB |
| Script and style files of one page | 32 | 128 |
| Same-origin Fetch or XHR response | 1 MiB | 4 MiB |
| JS heap / stack | 24 MiB / 256 KiB | 192 MiB / 1 MiB |
| JS startup / ordinary callback | 500 ms / 500 ms | 5 s / 2 s |
| Large application startup | 500 ms | 15 s |
| Worker address space / lifetime CPU | 192 MiB / 60 s | 384 MiB / 600 s |
| Initial IPC deadline / maximum wait | 6 s / 6 s | 10 s / 30 s |
| Request / reply frame | 8 MB / 8 MB | 40 MB / 8 MB |

JS allowances count thread CPU time. The worker loads its built-in parsers and factories in separately timed stages before starting the document budget. Expanded mode grants additional time for over 256 KiB of admitted startup scripts, early dynamic scripts, and module evaluation. Extensions require measurable worker progress. See [the exact rules](SECURITY.md). Expanded mode remains experimental. Google Search and YouTube compatibility are unverified.

Numbered inputs outside forms support script-driven pages. Follow the number or Tab to the input and press Enter. Type or choose with the arrows, press Enter to apply, or Esc to discard. A checkbox toggles directly. Use `f` for ordinary forms.

Keys: `?` or F1 shows every key. `Ctrl+L`, `o` or a click on the address box edits the address: it shows the page's own address, selected, and typing replaces it (Backspace or Delete clears it; Left, Right, Home and End keep it and move the caret, which edits by whole characters including emoji and combined accents); the shown address is never looked up or sent to the suggestion provider unless you edit it, Enter loads/follows a link, `L` opens a plain link directly in this tab and `O` opens it in a new tab. Both keys accept a link number first and skip the page's click handlers (forms, buttons, downloads and `javascript:` targets are refused), Tab selects links (the selected link is drawn in reverse video), `j/k` scrolls a line, Space/PageDown and PageUp scroll a page, `Ctrl+D`/`Ctrl+U` half a page, `g`/Home and `G`/End jump to the top and bottom, Left/Right scrolls code horizontally up to the last column, `H` opens the home page, Alt+Left/Right goes back/forward (and `r` reloads) to the row where the page was left, Ctrl+T opens a tab, Ctrl+W closes it, F6 and Shift+F6 switch to the next and previous tab (or click a tab), the tab strip keeps the active tab in view and cuts long titles, `/` finds text, highlights every match on screen and reports `(3 of 11)` matching rows, `n` and `N` move to the next and previous matching row in the current tab even when the whole page fits, Esc clears the highlight, `y` copies the page address to the clipboard through the terminal (OSC 52, if the terminal allows it), `E` reopens the page in Expanded mode when Standard's script/style budget was exceeded (the status line says so; it restarts Metis in the same profile with this page, so it needs a single tab and all downloads must finish or be cancelled in F7), `b` saves a bookmark, `h` opens history, `B` opens bookmarks, `s` opens settings, `f` opens forms, `q` or Ctrl-C quits (with unfinished downloads it asks for the same key again), F9 restores the tabs of the last session, each loaded when first shown; pressing it again brings back an earlier session that a short visit had replaced. `:` or `Ctrl+P` opens a filterable command list. `m` jumps to the page's main content past its menus, `u` reopens the last closed tab, `S` saves the page text and its links as Markdown in the downloads folder, `e` renames the selected bookmark and `x` or Delete removes it, and `Ctrl+U` clears a text field. The mouse wheel scrolls and a click follows a link or opens the address bar; while mouse reporting is on, hold Shift to select text, or turn it off in Settings. The terminal's title bar shows the page title (control and direction-changing characters removed; the earlier title is restored on exit where the terminal supports the xterm title stack; skipped for `TERM=linux` and `dumb`). A page that cannot be reached says why in a sentence (server name not found, connection refused, secure connection failed, too slow) with the technical cause under it, and offers `r` to retry. The page never scrolls past its last row, so `G`, paging and `j` stop with the end of the page at the bottom of the screen instead of leaving blank rows below the footer. A short control fixed to the bottom-right corner (a chat launcher with its invitation bubble) is pinned: it stays at the bottom of the screen, right-aligned, while the page scrolls above it (Tab and a click reach it; it needs a screen at least twice its height, up to eight rows, otherwise it sits at the end of the page). The status line shows the reading position (`Top`, a percentage or `Bot`). Profile data is in `$XDG_DATA_HOME/metis` or `~/.local/share/metis`. A profile can only be opened by one process.

Press `]` or `[` to jump between visible headings, including headings in tables. `Y` sends the rendered page text to the terminal clipboard over OSC 52, up to 48 KiB. Clipboard access depends on terminal settings. `y` copies the address. `R` switches between the full page and a reader view of the visible `main` landmark or single article, without navigation, sidebars and fixed overlays; pages with neither keep the full view. Back, forward and reload return in the view the page was left in; a newly entered address starts with the full page. If the landmark disappears, for example after a resize, the full page is shown with a status message and the reader view returns when the landmark does.

### Language, per-site budget and crashes

Settings (`s`) switches menus and messages between English and Vietnamese. Messages that carry details, such as network errors, stay in English. `X` renders the current site with the Expanded budget from then on (`expanded_sites` in the profile's `config.toml`) and reloads it; `X` again undoes it. If the renderer dies while loading a page with scripts, Metis loads it once more without them and says why under F8.

A page with scripts can usually be read and its ordinary links followed before the scripts finish. Keys typed while a page is still loading and nothing is shown yet are dropped together: after the first ignored character the rest of the word is ignored too.

### Private sessions

`metis --private`, or `p` in the profile picker, browses with an empty throwaway profile. History, cookies, site data, cache and settings go to a temporary directory that is removed when Metis ends; only a crash of the machine or `kill -9` can leave it behind. Files you download or save stay in `~/.local/share/metis-private-downloads`.

### Signing in, bookmarks and search keywords

- A site that asks for HTTP Basic authentication opens a name and password form. The answer is kept in memory for that site only. If a POST form needs authentication, Metis asks before sending the form again. Press Enter to confirm or Esc to cancel.
- `W` writes all bookmarks to `bookmarks.html` in the profile's download directory, in the format other browsers import. `I` adds the links of such a file; the sandboxed renderer reads it.
- `c` copies the selected link's address. Alt+1 to Alt+8 go to a tab, Alt+9 to the last one. `Not secure` marks pages loaded over plain HTTP.
- Settings can clear cookies with stored site data, or the browsing history. At the history prompt, Enter also forgets earlier sessions and `h` keeps them. Both choices keep open tabs and bookmarks.
- A search keyword sends the words after it to a search of its own: with the lines below, `w rust` searches Wikipedia.

```toml
# ~/.config/metis/profiles/NAME/config.toml
[search_keywords]
w = "https://en.wikipedia.org/w/index.php?search={query}"
```

### Administrator policy

`/etc/metis/policy.toml` restricts every profile on a machine: `allowed_hosts`, `blocked_hosts`, and `javascript`, `downloads`, `search_suggestions`, `external_player` set to `false`. `METIS_POLICY` may name one more file, which can only add restrictions. A policy that cannot be read stops Metis. See [the man page](docs/metis.1).

### Debian package

```sh
cargo build --release --locked
python3 scripts/deb.py --binary target/release/metis
```

Install it with `sudo apt install ./dist/metis_*.deb`. That also installs the recommended video tools (mpv, yt-dlp and FFmpeg); on one Ubuntu 24.04 machine they came to about 130 MB of downloads, and `--no-install-recommends` leaves them out.

Build the binary on the oldest release you support (see [release instructions](docs/RELEASE.md)); the package declares glibc 2.36 or newer.

### Own keys

A profile can map a typed character to another command in reading mode. Text fields are not affected.

```toml
# ~/.config/metis/profiles/NAME/config.toml
[keys]
J = "G"
```

### Printing a page

```sh
metis --dump https://example.com --width 100
```

`--dump` prints the page text and its link list, then exits. It uses the same broker and sandbox as the browser with a throwaway profile. A page with timers or requests still pending gets up to 5 seconds to finish.

Add `--trace` to see on standard error where the time went, which downloads and requests failed, script errors and what the page wrote to its console:

```sh
metis --dump --trace https://example.com
```

Those lines contain the addresses the page asked for, query strings included, so read them before pasting them anywhere. In the browser, F8 shows the page's warnings and console.

### Certificates

HTTPS trusts the bundled Mozilla roots and the system's certificate store, so a company's own certificate authority works once it is installed on the machine.

When a page's stylesheets do not fit the resource budget, Metis opens it at its main content, because the menus above are no longer closed; scroll up to reach them.

The usual `http_proxy`, `https_proxy`, `all_proxy` and `no_proxy` variables are honoured. A proxy may be on a private address; a public page still cannot request the proxy host itself. With a proxy, host names are resolved by the proxy, so the check against public names that point at private addresses is the proxy's job.

## Current implementation

- Profile picker and creation form, followed by a browser home screen and address bar.
- Terminal interface, HTTP/HTTPS with certificate verification and bounded responses.
- Metis-owned terminal layout over an html5ever DOM, with Unicode wrapping, preserved code whitespace, table separators and numbered navigable links.
- Bounded embedded CSS cascade for display/visibility, whitespace, colors and font weight; unsupported layout falls back to readable document flow.
- Five tabs, background loading with stale-response isolation, back/forward, find, history/bookmark viewers. Home (`H`) and Bookmarks (`B`) clear the address. Alt+Left returns to the page and reading position you left.
- On pages with an active JavaScript runtime, select a numbered `[n]+` summary with Tab and press Enter or click it to expand the section. Use `[n]-` to collapse it again. With JavaScript off, ordinary answers remain visible and floating menus stay closed.
- Development history: F4 opens a filterable title/URL overlay; Enter opens a result, Delete removes its recorded visits, and Esc clears the filter then closes. Bookmarks and the current page's JavaScript state are preserved.
- Per-profile TOML settings and TUI editor for homepage, search, theme, ASCII borders and JavaScript. Config lives in `$XDG_CONFIG_HOME/metis/profiles/NAME/config.toml` (or `~/.config/metis/profiles/NAME/config.toml`).
- Bubblewrap namespaces with no host home directory or network visible to the renderer. Rendering refuses to proceed if sandbox launch fails.
- Profile-separated SQLite history/bookmarks/cookies and process locks. Persistent cookies survive restart; session cookies stay in memory. Cookie policy enforces public suffix rejection, Secure prefixes and schemeful SameSite context.
- Development builds support one file in a same-origin multipart POST. Submit the form with `f`, type an absolute path, press Enter to review the destination and size, then `y` to send or Esc to cancel. The maximum file size is 4 MiB.
- URL-encoded GET/POST forms, also to another site, via a TUI editor: text/password inputs, hidden tokens, checkboxes/radio and single selects. Enter a form link or press `f`; fields marked `*` are required, and each submit button has its own row. Password values are masked.

## Web platform and limits

- QuickJS runs classic inline and external scripts (those of other origins as in other browsers, without cookies), and ES modules with import maps, with a bounded DOM, live click/input/change/submit events, Promise jobs and monotonic timers. An idle tab can keep its VM while a second tab is at Home. In Standard mode up to three small pages from the same origin can share one worker with separate VMs. Switching tabs also keeps unfinished field edits in memory. Evicted tabs retain source and UI state and recreate their VM on activation. Scripts from another origin (module entries, module preloads and classic scripts marked `crossorigin=anonymous`) load without cookies and only with an explicit CORS grant; see [the compatibility contract](docs/COMPATIBILITY.md).
- The development runtime exposes Metis's HTTP identity and Linux platform through `navigator`. HTTP and `navigator.languages` share an `en-US` default; configurable language preferences remain future work. Classic scripts opt into strict mode with their own `"use strict"` directive.
- Basic CSS cascade, spacing/sizing, code and aligned tables are supported. Unsupported layouts fall back to readable document flow. Resize reflows the page.
- Development block borders support solid/dashed/dotted/double lines, per-side colors/widths and live CSS variables, with terminal-cell limits and ASCII fallback. Inline borders and full CSS box sizing remain incomplete.
- Supported CSP directives, script/style nonces and hashes, eval restrictions, form-action/base-uri and SRI are enforced. The development branch also supports bounded CSS imports, module loading and brokered fetch/XHR. Cross-origin forms, uploads and full SPA support remain outside v0.1.
- Default limits: five tabs, 2 MB HTML, 32 script and style files / 2 MB total (128 files / 24 MB in Expanded), 192 MiB worker address space, six-second IPC deadline, 24 MiB JS heap and 500 ms per JS operation. Advanced per-profile TOML settings configure validated resource budgets; JS heap accepts 4–32 MiB. JavaScript can be disabled in settings.
- The broker can fetch main documents in parallel across tabs. Background documents wait for their tab to become active before rendering. Metis keeps one active sandbox worker. Per-operation failures recover without terminating the browser. No telemetry or automatic updates.

See [the compatibility contract](docs/COMPATIBILITY.md), [security model](SECURITY.md), [completion evidence](docs/IMPLEMENTATION.md) and [release instructions](docs/RELEASE.md). This alpha does not imply compatibility with every modern website.

## Architecture and development

See [the architecture guide](docs/ARCHITECTURE.md) for the browser flow and trust boundaries.

The Cargo workspace contains the `metis` executable (TUI, profiles, storage, network broker and sandbox process control) and `crates/metis-engine` (HTML/CSS layout, form model, QuickJS/DOM, limits and framed protocol). Untrusted document processing stays in the sandboxed worker.

```sh
cargo build --locked
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --locked --all-targets -- -D warnings
python3 tests/startup.py
python3 tests/browsing.py
python3 tests/security_browser.py
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the remaining deterministic, online, distro and no-GUI acceptance checks.
