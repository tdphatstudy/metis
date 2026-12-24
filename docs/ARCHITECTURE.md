# Metis architecture

Running `metis` opens the profile picker. Selecting or creating a profile acquires its exclusive lock, opens its storage and starts the browser TUI. The lock guard explicitly releases the profile lock on drop, even if a concurrently spawning process briefly inherits a duplicate file descriptor. The address bar accepts domains, HTTP(S) URLs and configured search queries. The Expanded shortcut restarts Metis in the same profile. It requires one tab and an idle download queue. The restart check and download admission share a lock so a late attachment cannot start a transfer between the check and the restart.

The TUI uses the page area drawn by Ratatui. `browser/viewport.rs` maps its rows to the scrolling article and the pinned controls. Drawing and click handling use the same two regions. Page keys use the height available to the article. Each tab keeps its own query and matching row in `browser/search.rs`, since several matches can share a scroll offset.

```mermaid
flowchart LR
    User[Terminal input] --> TUI[Browser TUI]
    TUI --> Broker[Network and storage broker]
    Broker --> HTTP[HTTP/HTTPS]
    Broker --> Profile[Profile SQLite and TOML]
    Broker <-->|Bounded numbered JSON frames| Worker[Sandboxed worker]
    Worker --> Engine[HTML/CSS terminal layout]
    Worker --> JS[QuickJS and DOM subset]
    Worker --> Page[Validated page snapshot]
    Page --> TUI
```

The executable owns trusted operations. `main.rs` selects a profile and sets up the terminal; `profiles.rs` manages creation and locks; `browser.rs` manages UI modes and tab state. `browser/loader.rs` schedules document transfers and tab activation, `network.rs` owns broker state, `network/document.rs` validates and fetches main documents, `network/exchange.rs` sends one HTTP exchange over shared connections, `network/script_http.rs` admits script requests and runs them on their own threads, `network/sockets.rs` does the same for WebSockets, `cookies.rs` applies cookie policy, `config.rs` manages TOML settings, and `forms.rs` presents form controls. `worker.rs` owns child lifetime and IPC; `security.rs` applies syscall restrictions. The `terminal.rs` module selects color capability independently of page content.

The `metis-engine` library owns document processing. `engine.rs` walks the parsed tree and produces bounded lines, style runs, links and form metadata; `engine/document.rs` parses a document and lays it out for one viewport, `engine/page.rs` defines and validates the page snapshot, `engine/fixed.rs` places fixed bars and `engine/reader.rs` selects the reader view. `css.rs` implements the supported cascade and layout properties. `runtime/` holds the persistent QuickJS VM and its JavaScript DOM bridge. `csp.rs` evaluates the supported policy subset. `limits.rs` validates resource budgets and `protocol.rs` defines messages and frame limits. This library has no profile, network client or terminal backend dependency.

## Navigation and document lifetime

The TUI sends requests to the broker on a background thread, so slow requests do not block keyboard handling. Each tab has a stable ID and navigation generation. Responses update a tab only when both still match, preventing an old request from replacing a newer page.

For user navigation the broker checks the target, form policy and redirect rules before dispatching HTTP work. Each exchange has a private SameSite context and shares the profile cookie store. A successful cookie clear advances the store generation under its lock. Older exchanges cannot set cookies or read newly created cookies on redirects.

The loader permits eight concurrent main-document transfers, including superseded requests still in blocking I/O. A tab may retain one completed response until activation. Superseding a navigation or closing a tab discards that result. A cancelled transfer checks the flag before following a redirect or accepting new headers and between body reads. A slow background transfer cannot replace the foreground VM. Subresource discovery, rendering, preview decoding and script-driven navigation still use the serial broker path.

The broker first renders HTML without JavaScript to discover supported subresources and document policies. It plans resource requests under the document policy and downloads them concurrently. It charges results in admission order and drops completed bodies that cannot fit the remaining shared byte budget. Identical static requests can share a download while each script element still executes separately.

With a fresh worker, the broker starts the active document worker before stylesheet discovery. In Standard mode the broker also starts a second script worker after discovery and sends it `Prepare`, so the built-in libraries compile while subresources download; the worker keeps one such runtime and a render uses it only under equal limits. A `ScanStylesheet` command returns up to 32 URL references. Only the broker resolves network requests and applies origin, CSP, MIME, count, byte and time limits. Imported CSS travels separately from script sources in the render request. The worker expands up to four levels once per document. Layout and computed styles use the same expanded sheets and check integrity against the original source. The broker borrows cached documents during IPC serialization, including when resuming a tab.

The active worker retains its VM between click, field-change, submit, timer and resize commands. A click or submit is dispatched before its default action; `preventDefault` suppresses navigation/submission. Dirty form fields remain pending until the corresponding response acknowledges them.

The optional expanded preset is selected in the broker before launching a worker; its mode and actual address-space budget cannot be increased by request JSON. The settings editor stores a preset for the next profile open; a CLI preset is session-only. Active commands borrow cached resource data instead of duplicating it for every event/tick.

There is one document worker process. Switching away pauses the clock of an idle document. A small same-origin navigation in a second or third tab can reuse the Standard worker. The broker parks the suspended document, runs scriptless discovery without installing a new document, and checks origin, policy and size again after fetching resources. The worker independently checks eligibility. Each document has its own QuickJS runtime and DOM. Restoring the parked document pauses the outgoing clock or discards the outgoing document if transfers are pending. The broker abandons its transfers before routing commands to the restored document. Two paused slots are ordered by last activation. The oldest paused document is evicted when a fourth eligible tab is admitted. Paused scripts do not run. The process limits stay unchanged. Other tabs keep bounded source/resource snapshots and UI state. Rebuilding a VM loses script state.

Each tab owns its form and standalone control editors. Switching tabs leaves their drafts in memory. The browser rechecks control identity on page updates and invalidates edits on document replacement. HTTP Basic retries use the method of the challenged hop. The broker passes a pending POST to the sign-in prompt once, and the user must confirm it for the same tab, generation and URL.

The addresses of the open tabs are kept in the profile database as they change (`browser/session.rs`), so they survive a crash or a killed terminal. A new session opens Home as usual and only offers them; F9 brings them back and loads the one in front. Tabs that do not fit beside the open ones stay stored after the open ones until there is room. A session that browses without restoring keeps the earlier one in a second or third table, which a second F9 brings back. Clearing history with previous sessions rewrites the restore list with only open tabs in the same transaction, then clears the in-memory F9 offers.

A frame is drawn after input and when the state it depends on changes (`App::fingerprint`); state that changes on its own must be part of it. With no transfer, timer, animation or download pending, the loop wakes four times a second.

`browser/draw.rs` draws the frame, `browser/theme.rs` holds the chrome styles and `browser/palette.rs` the command list. `dump.rs` is the headless `--dump` path through the same broker.

`signals.rs` records SIGTERM, SIGHUP and SIGINT for the event loops, which then leave through the ordinary path and give the terminal back. A second signal ends the process at once. A panic on the main thread restores the terminal before its message is printed.

## Trust boundaries

Only the broker accesses the network and profile storage. Website HTML/CSS/JavaScript runs in a separate Bubblewrap process with no profile mounts or network namespace access. After startup, seccomp blocks file opens, sockets and new processes. Sandbox failure fails closed.

Both directions of IPC are byte bounded and numbered. The broker validates returned page metadata, ranges and text before displaying it. The trusted launch mode chooses the inbound frame ceiling before JSON parsing (8 MB standard, 40 MB expanded); the broker also bounds frame serialization. Per-request JSON cannot upgrade a worker’s launch mode or actual address-space allocation. Resource limits bound HTML, DOM complexity, scripts, timers, memory and execution time. Errors kill or discard the affected worker/document state and leave the browser able to navigate again.

The worker tracks click listeners along each anchor's event path during snapshot traversal. Registering or removing a click listener invalidates the cached snapshot. The layout link index collects repeated labels and interactive destinations in one pass, keeping separate keyboard targets for anchors that share a URL but have independent actions.

The DOM ID index is rebuilt in tree order after element or ID mutations. Text changes retain the index, avoiding repeated selector scans for scripts that update many nodes. Tests cover duplicate IDs, literal IDs, reordering, removal, renaming and detached elements.

## Working on this project

Use the compatibility contract to decide whether a feature belongs to v0.1. Add a minimal local HTTP fixture for visible browser behavior, and use engine tests for pure layout/runtime policy behavior. Run hostile input tests when changing parsing, scripting or IPC. Release checks use one binary hash across host, distro, transport and console evidence; scripts and reports are described in `RELEASE.md` and `IMPLEMENTATION.md`.
