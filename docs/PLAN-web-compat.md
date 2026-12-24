# Web compatibility fix plan

> Superseded by [PLAN-v0.2.md](PLAN-v0.2.md). Kept as history; do not take new tasks from this file.

Goal: make Metis dependable on a fixed set of real sites at many terminal sizes,
instead of chasing "every page". Each phase ends with measurable evidence; do not
mark a requirement done in docs/IMPLEMENTATION.md from narrower tests.

## Current state

- See [implementation evidence](IMPLEMENTATION.md) for measured results and remaining acceptance work. The phases below record the original plan.
- The broker caches static subresources, limits stalls to 10 seconds and bounds a document's subresource downloads to 120 seconds. The sandbox owns CSS import parsing and expansion.
- The worker measures JS thread CPU. Standard and expanded profiles have separate IPC and CPU limits documented in [SECURITY.md](../SECURITY.md).
- Layout supports a subset of flex alignment, reverse order and grid auto-placement. Site coverage and precise cell geometry remain ongoing work.
- Use `python3 tests/benchmark.py` for synthetic worker costs and `tests/render_quality.py` for offline corpus comparisons.
- Live Google Search and YouTube acceptance remain open. Direct video preview does not implement MediaSource.

## Phase 0 — Benchmark set (first, small)

1. User supplies 5–10 URLs they actually use (Google Search, Wikipedia, news,
   GitHub, docs, forum, uctalent.io/jobs, YouTube home/watch).
2. For each: record a saved HTML+asset snapshot (scratchpad-style replay proxy,
   kept out of source control) and an "expected" description.
3. Add `tests/sites.py`: loads each snapshot offline at 80x24, 120x36, 200x50 and
   asserts (a) title, (b) key text present, (c) no text cell whose fg equals its
   bg, (d) no "Renderer closed"/deadline status. This is the regression gate for
   every later phase.

## Phase 1 — Reliability on slow/repeat loads

1. Persistent on-disk cache in the broker for static subresources (scripts,
   stylesheets, fonts) keyed by URL, honoring `Cache-Control`/`ETag`
   (revalidate, never serve stale past max-age). Lives in the profile dir;
   cleared with profile data. Broker-only: the worker never sees the disk.
2. Replace the single 20 s wall-clock document deadline with progress-based
   deadline: extend while bytes keep arriving; fail only after a stall.
3. Make the 10 s worker IPC timeout CPU-aware like the JS deadlines.
4. Raise/redesign the 60 s lifetime `RLIMIT_CPU` (e.g. per-navigation budget
   reset by the broker) so long-lived animating pages do not die.
Tests: broker unit tests for cache hit/miss/revalidate/expiry, throttled-server
test for the progress deadline, failure case (cache corruption fails closed to
network fetch).

## Phase 2 — Layout correctness (CSS)

Order by what the benchmark set actually breaks:
1. Flex: `align-items`/`align-self` (cross-axis), `row-reverse`/`column-reverse`,
   `flex-wrap` + `gap`, `justify-content` space-* variants.
2. Grid: auto-placement (row/column flow, `auto-fit`/`auto-fill` with `minmax`),
   `grid-area`/named lines, `gap`.
3. `var()` fallback and custom-property resolution gaps found by the YouTube
   colorless-text case (text colors currently unresolved).
4. `prefers-color-scheme` (follow terminal background when detectable).
Tests: engine layout tests per feature with expected cell geometry, plus a
failure case (invalid values ignored, not panicking).

## Phase 3 — JS startup and cost

1. Measure cold-start per benchmark site (worker CPU, wall, RSS).
2. Cache compiled QuickJS bytecode in the broker cache for versioned scripts
   (same integrity rules as Phase 1).
3. Keep the idle-tick snapshot reuse; add a test for animated pages.
Gate: `tests/capacity.py` made deterministic (CPU-time based or retry with
variance report) before it is used as a release gate.

## Phase 4 — Video (decision required)

Pick one; do not start without sign-off:
- A. Direct media only (current FFmpeg worker); YouTube stays read-only.
- B. External helper (`mpv`/`yt-dlp`) launched by the broker on explicit user
  action. Conflicts with "no Chromium/service wrapper" spirit; needs an
  explicit AGENTS.md carve-out and a sandbox story.
- C. In-engine MediaSource + streaming decoder + terminal frame output. Multi-
  session effort; needs FFmpeg dependency decision.

## Phase 5 — Release gates

Run `cargo fmt --check`, `cargo test --locked`, `cargo clippy --locked
--all-targets -- -D warnings`, `tests/startup.py`, `tests/browsing.py`,
`tests/security_browser.py`, plus `memory.py`, `terminals.py` and distro checks.
Record evidence in docs/IMPLEMENTATION.md.

## Order of work

0 → 1 → 2 → 3 → 5, with 4 decided in parallel by the user. Each phase is its
own commit series; no phase starts until the previous gate passes on the
benchmark set.
