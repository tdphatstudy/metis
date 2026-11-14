# Browser experience upgrade

The previous alpha's narrow acceptance tests did not establish the browsing experience the user expects. This work keeps the profile-picker → browser TUI workflow and the owned/sandboxed engine, while expanding rendering and browser features. The goal remains open until all requirements below have working behavior and direct evidence. The published alpha and its evidence remain historical snapshots.

## User acceptance targets

| Requirement | Current development state | Completion evidence still required |
|---|---|---|
| Google opens and search is usable | Baseline reproduced malformed legacy-encoded text and narrow form columns; charset decoding and control widths improved | Live page, usable form/search, readable multilingual results |
| YouTube opens with meaningful rendered content | Baseline reproduced blank body and failed classic scripts; F8 diagnostics now exposes actual errors | Implement the necessary general DOM/runtime/resource APIs and verify actual navigation; do not substitute a site API client |
| HTML/CSS layout and available colors | Basic responsive grid/flex columns, gaps, page canvas, named/hex/RGB/HSL colors added | Broader real-site layouts, CSS variables/media queries and block styling; visual inspection at multiple terminal sizes |
| JavaScript works visibly | Existing DOM events/timers retained, error messages exposed | General browser APIs needed by the live target sites; no silent no-op shims that pretend compatibility |
| Multilingual Unicode | UTF-8 graphemes retained; HTTP charsets decoded with encoding_rs; Windows-1252 and Shift-JIS PTY checks added | RTL/bidi/shaping behavior, combining-mark editing and pasted/IME input; test terminal/font limits explicitly |
| TUI identity and loading | Text/block logo in picker and home; animated spinner with ASCII fallback | Review contrast, small terminals and selected-link affordances on actual TUI |
| History | F4 history, grouped URLs, titles, visit counts and UTC timestamps; keyboard navigation | Visible filtering/management and persistence workflows as needed for a complete history experience |
| Search suggestions | Address dropdown from history titles/URLs and bookmarks, arrow selection/Tab completion | Asynchronous online provider suggestions, debounce/stale-response isolation and clear settings |
| Downloads | Not implemented; old code still rejects attachments | Background streamed download, progress/cancel, safe names/paths, persisted list, failures and size/disk bounds |
| Image preview with terminal characters | Not implemented; only alt text | Sandboxed decode, bounded resize, colored half-block/braille or ASCII rendering, linked/inline image access and tests |
| Video preview with terminal characters | Not implemented | Sandboxed codec decoding, bounded frame stream, playback controls/timing, direct video URLs and embedded media; document actual site/codec support |

## Evidence and current work

- `tests/experience.py` checks logo, multiple loading frames, CSS page background/grid, live DOM mutation, Windows-1252/Shift-JIS text, history title suggestions and the history page through a real PTY.
- Engine regression tests check responsive columns, Unicode widths, link/style coordinates, background cascade and CSS color parsing. Existing startup/browser/security/terminal checks remain required.
- Live Google and YouTube baseline captures are under ignored `.validation-cache/site-diagnostics/`. They are diagnostic captures, not completion evidence.
- The PTY screen decoder now counts wide CJK characters and combining marks; its former one-codepoint/one-cell assumption itself corrupted the observed screen. Erase-line/display commands are also honored now, preventing old content from falsely satisfying UI assertions. `tests/terminal_decoder.py` covers those observations.
- Do not update the published release or claim this upgrade complete from a passing subset. Resource/sandbox/terminal/distro gates apply again to the eventual release artifact.

## Development checkpoint

42 Rust unit tests, formatting and Clippy passed after the first rendering/UI changes. Startup, browsing, security, terminal modes, 300 malformed-document cases, the new experience PTY test and terminal-decoder tests passed during this checkpoint. Dependency audit found no vulnerabilities or warnings for the updated lockfile. The new experience and terminal-decoder gates are included in CI; future distro/release collection also requires the experience test. These results do not establish YouTube, downloads, media previews, online suggestions or full multilingual/modern-web support.
