# Browser experience upgrade

The previous alpha's narrow acceptance tests did not establish the browsing experience the user expects. This work keeps the profile-picker → browser TUI workflow and the owned/sandboxed engine, while expanding rendering and browser features. The goal remains open until all requirements below have working behavior and direct evidence. The published alpha and its evidence remain historical snapshots.

## User acceptance targets

| Requirement | Current development state | Completion evidence still required |
|---|---|---|
| Google opens and search is usable | Baseline reproduced malformed legacy-encoded text and narrow form columns; charset decoding and control widths improved | Live page, usable form/search, readable multilingual results |
| YouTube opens with meaningful rendered content | Baseline reproduced blank body and failed classic scripts; F8 diagnostics now exposes actual errors | Implement the necessary general DOM/runtime/resource APIs and verify actual navigation; do not substitute a site API client |
| HTML/CSS layout and available colors | Basic responsive grid/flex columns, width-based screen media queries, inherited custom properties/var(), gaps, page canvas, named/hex/RGB/HSL colors added | Broader real-site layouts, borders/decoration and broader media features and visual inspection at multiple terminal sizes |
| JavaScript works visibly | Existing DOM events/timers retained, error messages exposed | General browser APIs needed by the live target sites; no silent no-op shims that pretend compatibility |
| Multilingual Unicode | UTF-8 layout, legacy HTTP charsets, grapheme backspace and bounded bracketed paste in address/form/profile editors; wide address edit tail | RTL/bidi/shaping and terminal/IME/font behavior still require broader implementation and evidence |
| TUI identity and loading | Text/block logo in picker and home; animated spinner with ASCII fallback | Review contrast, small terminals and selected-link affordances on actual TUI |
| History | F4 history, grouped URLs, titles, visit counts and UTC timestamps; keyboard navigation | Visible filtering/management and persistence workflows as needed for a complete history experience |
| Search suggestions | Local history/bookmark dropdown plus opt-in asynchronous OpenSearch JSON suggestions, 250 ms debounce, stale isolation, provider settings | Local-provider PTY and failure checks pass; eventual distro/release evidence still required |
| Downloads | F7 manager, background HTTP/attachment/POST/HTML-download handling, progress/cancel, Unicode names and persisted state implemented | Tests cover those flows, interrupted restart, disk/byte bounds and atomic files; final release/distro validation still required |
| Image preview with terminal characters | Sandboxed PNG/JPEG/GIF/WebP/BMP/ICO decode; direct URLs and `i` page gallery, colored half-blocks or ASCII, responsive resize | Development PTY checks cover six codecs, inline data, preserved JS state, CSP, redirect denial, byte limits and recovery; eventual release/distro evidence still required |
| Video preview with terminal characters | Not implemented | Sandboxed codec decoding, bounded frame stream, playback controls/timing, direct video URLs and embedded media; document actual site/codec support |

## Evidence and current work

- `tests/experience.py` checks logo, multiple loading frames, CSS page background/grid, live DOM mutation, Windows-1252/Shift-JIS text, history title suggestions and the history page through a real PTY.
- Engine regression tests check responsive columns, Unicode widths, link/style coordinates, background cascade and CSS color parsing. Existing startup/browser/security/terminal checks remain required.
- Live Google and YouTube baseline captures are under ignored `.validation-cache/site-diagnostics/`. They are diagnostic captures, not completion evidence.
- The PTY screen decoder now counts wide CJK characters and combining marks; its former one-codepoint/one-cell assumption itself corrupted the observed screen. Erase-line/display commands are also honored now, preventing old content from falsely satisfying UI assertions. `tests/terminal_decoder.py` covers those observations.
- Do not update the published release or claim this upgrade complete from a passing subset. Resource/sandbox/terminal/distro gates apply again to the eventual release artifact.

## Development checkpoint

42 Rust unit tests, formatting and Clippy passed after the first rendering/UI changes. Startup, browsing, security, terminal modes, 300 malformed-document cases, the new experience PTY test and terminal-decoder tests passed during this checkpoint. Dependency audit found no vulnerabilities or warnings for the updated lockfile. The new experience and terminal-decoder gates are included in CI; future distro/release collection also requires the experience test. These results do not establish YouTube, downloads, media previews, online suggestions or full multilingual/modern-web support.

## Download checkpoint

- F7 opens downloads; `d` saves the selected link, `D` saves the current page. File attachments and same-origin HTML `download` links start downloads without replacing the live page or its VM. Link events can prevent the default download action. POST attachments consume the original response, without resubmitting the form.
- Files live in the selected profile's private `downloads/` directory. The manager streams 64 KiB buffers, limits files to 100 MiB and the directory to 512 MiB, caps pending jobs at four and metadata history at 200. No file is executed. Partial files use exclusive/no-follow creation and final names are allocated atomically without overwriting existing paths. RFC 5987 UTF-8 names are supported and path/bidi control characters are sanitized.
- Cookie contexts for simultaneous navigation/downloads share profile storage but retain separate SameSite decisions. Progress/cancel writes carry revisions so an older SQLite update cannot replace a terminal state. Startup marks unfinished transfers Interrupted and removes their owned partial files; resumable HTTP ranges are not implemented. Site-initiated downloads obey the document sandbox policy; explicit saves through the browser UI remain user actions.
- `tests/downloads.py` exercises native TUI/HTTP flows, POST once-only behavior, HTML download hints, preventDefault, cookies, background responsiveness/cancel, safe names, no overwrite/symlink traversal, unknown-length stream size limits, profile quota, less than 32 MiB RSS growth during a 100+ MiB transfer, truncated responses, persisted list and interrupted recovery. 45 Rust unit tests, formatter/Clippy, startup/browser/security/terminal/experience/limits/fuzz checks passed at this checkpoint. The five-page debug benchmark peaked at 40,264 KiB process-tree RSS. This is development evidence; no upgraded release artifact is certified yet.

## Image preview checkpoint

- Direct raster image URLs open a native character preview. `i` lists images from the current HTML DOM; Enter previews one, Esc returns. The broker handles network/cookies and validates policy on the initial URL and each redirect, including explicit `data:` permission. Newly observed meta policies tighten subsequent broker image requests. Image fetch cookies persist in the selected profile.
- Image bytes are limited to 4 MiB, inline data URLs to 128 KiB. Only the sandbox worker runs image codecs. Dimensions are limited to 4096 per side, 12 million pixels and 48 MiB decoded samples, with decoder allocation limits and the existing OS/deadline limits. IPC carries a validated RGBA sample of at most 240 × 160 pixels. Ordinary malformed-image errors preserve the HTML VM; transport/deadline/invalid-frame failures terminate the worker.
- PNG, JPEG, GIF (first frame), WebP, BMP and ICO are supported; SVG and animated playback are not. The TUI uses two pixels per half-block cell, terminal color quantization, transparency checkerboards and ASCII luminance fallback. It does not execute or automatically save images. Explicit downloads remain available.
- `tests/images.py` uses six synthetic encoded fixtures through the real network broker, Bubblewrap worker and PTY. It covers direct/inline/gallery images, terminal modes, resize, continued JavaScript state after valid and corrupt previews, CSP headers and script-inserted meta policy, blocked cross-origin redirects, encoded limits and recovery. This is development evidence, not real-site compatibility or release certification.

- At this checkpoint, 51 Rust unit tests, formatting/Clippy, startup/browser/security/terminal/experience/download/image/limits/fuzz checks passed. The five-tab debug process-tree RSS benchmark peaked at 43,720 KiB with one live worker. The refreshed image-dependency lockfile audit reported no vulnerabilities or warnings.

## Online suggestions checkpoint

- Settings includes an online suggestions toggle (off by default) and provider URL. The default endpoint is DuckDuckGo's OpenSearch JSON autocomplete endpoint. Search text of 2–128 characters is eligible; address/email-shaped input is excluded. The provider gets no profile cookies, and its Set-Cookie headers are not stored. Remote providers require HTTPS; loopback HTTP supports local providers.
- A separate bounded worker waits for a 250 ms typing pause. Input, mode and provider changes invalidate pending results. Only one request and one queued query can exist, requests time out after 1.5 seconds, response bodies are capped at 64 KiB, redirects stay on the provider origin, and six validated, deduplicated phrases can be added. Provider failure leaves local suggestions usable. Existing highlighted rows retain their positions when online results arrive.
- `tests/suggestions.py` checks default-off behavior, settings persistence, debounce, Unicode, keyboard selection/search, old-query isolation, cookie separation, wrong query/MIME, oversized responses, cross-origin redirects, timeouts and recovery. It uses a local HTTP provider through the actual TUI; no live third-party availability is assumed by CI.

## Live site follow-up (2026-11-14)

Google's home page and its native search form render with decoded Vietnamese text and centered controls. An actual form submission reached `/search`, but Google returned a JavaScript enablement/challenge document; results did not render. This is explicitly **not** a passing Google search acceptance result. YouTube remains unverified beyond the previously captured blank/skeleton body and missing general web APIs. These targets remain open; character image previews and suggestion fixtures do not satisfy them.

## Unicode input checkpoint

- Backspace removes a Unicode grapheme cluster, preserving combining sequences, joined family emoji and flags as one edit unit. Address, form and profile text entry use shared UTF-8 byte bounds. The address editor keeps the trailing graphemes and cursor visible when text exceeds its width.
- The terminal enables bracketed paste and disables it on exit. Paste appends text to an active editor without sending Enter or browser commands; newline/tab whitespace becomes spaces in these single-line editors, and control bytes are removed. Paste outside editors is ignored. Multiline textarea editing and a dedicated IME integration are not implemented.
- `tests/unicode_input.py` checks profile creation by paste, combining/emoji deletion, Vietnamese and Japanese search/form submission, multiline paste and long wide-character input. The independent PTY observer now handles the tested emoji/flag clusters and clears a wide cell's partner on overwrite, avoiding stale continuation cells in screenshots. It remains a small fixture observer, not a complete Unicode terminal emulator.

- At this checkpoint, 53 Rust unit tests, formatting/Clippy, the input PTY test and startup/browser/security/experience/suggestion/image/terminal regression checks passed. The lockfile audit remains free of reported vulnerabilities and warnings. RTL shaping and video/real-site acceptance are still open.

## CSS media checkpoint

- Stylesheet rule and declaration boundaries now use cssparser tokens, including nested blocks, quoted delimiters, comments and `!important`. Unknown at-rule blocks are skipped as complete units. Selector lists preserve nested function commas. This replaces the former string split that could discard or misread rules after braces/comments.
- Supported media types are `screen`, `all`, `print` and their `not`/`only` forms, with `and` and comma alternatives for `width`, `min-width` and `max-width`. CSS pixels use the existing eight-pixels-per-terminal-column mapping; `ch`/`em`/`rem` use one column. Height, orientation, color-scheme, range syntax, other media features and CSS variables remain unsupported. Unknown features do not become true merely through negation.
- Inline `<style media>` and external `<link media>` apply at the current width. External stylesheet references remain fetchable within existing resource/CSP limits even when their media condition currently fails, so later resize can apply cached bytes without refetching. Media nesting stops at 16 levels, with existing stylesheet/rule limits and a 512-declaration/4-KiB-value parser bound.
- Unit tests cover nested media, quoted braces, comments, unknown at-rules/features and external stylesheet activation. `tests/experience.py` resizes the real terminal from 70 to 110 columns and back, observes visible layout/color changes, confirms one stylesheet fetch and continued JavaScript counter state. 57 Rust unit tests, formatter and Clippy pass at this checkpoint. This establishes the documented subset, not Google/YouTube acceptance.

## CSS variables checkpoint

- Custom properties retain case-sensitive names and values, cascade with `!important` and inline policy, and inherit their computed values. `var()` supports nested and empty fallback values; dependency cycles include references inside unused fallbacks. A child override cannot retroactively change a parent's computed alias. The implementation follows these parts of [CSS Custom Properties Level 1](https://www.w3.org/TR/css-variables-1/); this is not a claim of full CSS conformance.
- Supported shorthands (`padding`, `margin`, `gap`, background color) retain pending substitution until computation. Their longhands compete in declaration order, so a later invalid variable does not silently reveal an earlier longhand. Substitution preserves token boundaries: `var(--number)px` cannot become a dimension by concatenation. CSS values outside the supported property grammar, CSS math and broader background painting remain open.
- Custom-property environments are shared until an element defines an override. The current cap is 128 inherited/own property names per element, 4 KiB per input/expanded value and 16 nested function/block levels. Exceeding the property-name cap invalidates that element's custom-property environment deterministically; excessive expansion makes the affected variable invalid. Worker memory/time/sandbox limits remain in force.
- Unit tests cover inherited aliases, case, `!important`, inline CSP, shorthand order, malformed var syntax, fallback cycles, token boundaries and expansion/count bounds. `tests/experience.py` now uses variables from a width-conditioned external stylesheet and changes `--Tone` with a live JavaScript click; the TUI visibly changes from blue to lime while preserving counters through resize. The JavaScript style bridge preserves custom-property casing.

- At this checkpoint, 63 Rust unit tests, formatting/Clippy, startup/browser/security/experience and malformed-input tests passed. The five-tab process-tree RSS benchmark peaked at 43,408 KiB with one live worker. No upgraded release artifact has been certified.

## Block background checkpoint

- The worker emits background rectangles for the supported block boxes, including padding and explicit height, with margins excluded. Rectangles retain parent/child paint order and are remapped when cells compose into grid/flex/table columns. They paint blank space independently of text runs.
- The broker validates rectangle counts (10,000), nonzero extents, document row bounds, bounded horizontal extents and safe color strings. The TUI clips rectangles to the current vertical/horizontal viewport and applies terminal color quantization; monochrome modes skip background color. Foreground text renders after the background layer.
- Engine tests check nested padding/margins, column remapping and malformed/extreme IPC rectangles. Native buffer tests check clipping, layering, text preservation and monochrome behavior. The real PTY experience fixture renders two padded cards with distinct backgrounds side by side. Borders, outlines, full box-model sizing, backgrounds as images and alpha compositing remain outside this checkpoint.

- At this checkpoint, 66 Rust unit tests, formatting/Clippy, startup/browser/security/terminal/image/input/experience and malformed-input checks passed. The five-tab debug process-tree RSS peak was 44,736 KiB with one live worker. This remains development evidence; real-site and release gates are open.
