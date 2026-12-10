# v0.1 compatibility contract

Metis is a browser with its own terminal layout engine and a deliberately limited web platform. Its first acceptance workflow is reading a public GitHub repository, navigating into a directory, opening a code file and finding text. Gmail, Google Calendar, video playback, extensions and full SPA compatibility are future work.

## Terminal and Linux

The x86_64 release is built against Debian 12's glibc baseline. Runtime requires glibc 2.36 or newer, Bubblewrap, Linux user namespaces and seccomp BPF. No desktop, display server or GPU is required. Debian 12, Ubuntu 24.04, Fedora and Arch userspace validation is tracked separately from host-kernel validation.

Linux console/VT modes use ASCII borders and limited colors; modern terminals can use 256 colors or true color. `NO_COLOR` suppresses color. Unicode text wraps by grapheme width; preformatted code remains horizontally scrollable. TERM capability tests do not by themselves prove a physical console, SSH or tmux session; the release ledger records those checks separately.

## HTML and layout

Supported: headings, paragraphs, lists, links, code/pre, block/inline flow, image alt text, basic tables, and forms. Simple tables align and wrap columns; rowspan/colspan and more than 16 columns fall back to document flow. Images are not decoded.

CSS supports type/class/id/descendant selectors through the selector library, cascade and specificity for the documented basic selectors, inheritance, display/visibility, whitespace, colors, font weight, margins/padding and bounded width/min-width/max-width/height. Flex/grid, animation, complex positioning and full CSS sizing semantics fall back to readable flow.

Terminal units: `ch` maps to one character cell; horizontal pixels map at 10 px/cell (the viewport width, media queries and `innerWidth` use the same 10 px/cell) and vertical pixels at 16 px/line. `em` and `rem` are one cell for spacing (padding, margins, gaps) and 1.6 cells (a 16 px em) for widths, `max-width` and grid tracks; in media queries an `em`/`rem` is 16 px and a `ch` is 10 px. (Earlier builds used 8 px/cell; this was changed on purpose so that the same width in `px`, `em` and the viewport agree.) Spacing and heights are bounded. Negative spacing and percentage spacing are unsupported. This is terminal layout rather than pixel fidelity.

HTML and scripts are decoded as UTF-8 with replacement for invalid sequences. Other text MIME types are shown as literal preformatted text, never executed as HTML. Download attachments are not opened.

## JavaScript and DOM

QuickJS executes classic inline and same-origin external scripts. Each active document keeps one VM for click/input/change/submit events, Promise jobs, timeouts and intervals. Timers use elapsed monotonic time, pause when a tab is suspended and may be reset when its VM is recreated. Background tabs keep bounded source/resource snapshots and UI state; JavaScript heap state is not preserved across suspension.

DOM subset: documentElement/head/body/title, document.scripts/images/forms/embeds (snapshot lists, like getElementsByTagName), Node.isEqualNode/isSameNode (spec equality: type, name, attributes in any order, data and children; iterative and bounded), history.pushState/replaceState (state is cloned, bounded and traversable; a same-origin URL argument is accepted but `location` stays at the broker-committed address, an unparsable or cross-origin one throws SecurityError), NodeList/HTMLCollection (constructors for instanceof and prototype polyfills; query results stay arrays), screen (the window size), IntersectionObserver (every observed element reports as visible once, asynchronously, because a terminal page has no scrolled-away regions; at most 256 targets per observer) and ResizeObserver (never fires), document.cookie (always empty, writes ignored: cookies stay in the broker and page script cannot read or set them), localStorage/sessionStorage (in memory for the lifetime of the document only: never persisted or shared, 1024 keys and 1 MiB of text per store, QuotaExceededError beyond that), getElementById, basic tag/class/id/descendant queries, createElement/createTextNode, textContent/innerText, attributes, classList, style, node insertion/removal, form values and bubbling events with preventDefault. Unsupported APIs fail in the script without granting native capabilities. `<script type=module>` scripts run, strict and in order, and a page that ships a `nomodule` script keeps using that fallback instead. Static `import` and `import()` resolve by absolute address with relative specifiers against the importing module. Imports the page preloaded (`script[src]`, `<link rel=modulepreload>`) are served from the document; any other import is fetched on demand through the broker in CORS mode under the page CSP and the document's script byte budget, one request per address, at most 128 module requests per document (request ids 65..=192, separate from the 64 XHR/fetch/script ids). Bare specifiers resolve only through the page's first inline `<script type=importmap>` (top-level `imports` only: exact keys and `prefix/` keys, targets resolved against the document and restricted to http(s), at most 64 KiB and 512 entries, subject to the page script CSP; `scopes`, external maps, maps after the first module and URL-like keys are not supported) and fail closed with no entry; non-http(s) schemes, cross-origin modules without `Access-Control-Allow-Origin`, refused or failed loads and anything over the cap fail closed: the importing module does not run and a warning is recorded. Cycles work. A module waiting for imports runs when they arrive, which can be after `DOMContentLoaded`. The worker installs no file or network loader. WebSocket, workers, iframe execution and WebAssembly are not exposed.

There are no Node.js, filesystem, shell or native networking bindings. Resource requests are handled by the broker under policy and byte limits.

## Forms and storage

The form editor supports URL-encoded GET/POST, text/password fields, hidden tokens, checkbox/radio, textarea and single-select controls. Disabled controls are omitted. Passwords are masked. Required fields receive basic validation. File upload, multipart forms, full HTML constraint validation and custom widgets are unsupported.

Profile history, bookmarks and persistent cookies are stored in SQLite. Session cookies remain in memory. Secure, HttpOnly isolation from scripts, schemeful SameSite, cookie prefixes, public suffix rejection and cookie quotas are enforced. Data is protected by the profile directory's permissions, not encrypted on disk.

## CSP and subresources

The supported platform enforces conjunctive header/meta CSP for script/style element and attribute directives, default-src fallback, source origins/schemes/hosts/paths, nonces, SHA-256/384/512 inline hashes, unsafe-inline/unsafe-hashes, eval restrictions, form-action and base-uri. Unsupported sandbox origin modes fail closed. External SRI uses the strongest supported SHA algorithm. Dynamic script insertion, cross-origin subresource loading, CSP reporting and external module execution are unsupported.

This contract is intentionally narrower than the complete HTML/CSS/DOM/CSP standards. A passing GitHub workflow does not imply general modern-web compatibility.
