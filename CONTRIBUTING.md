# Development workflow

`rust-toolchain.toml` pins the Rust toolchain; rustup installs it on first use. Keep Cargo.lock committed. Run `git config core.hooksPath .githooks` once per clone so that formatting, Clippy and the Rust tests run before every push. Start with a small behavior change and a reproducible test. Separate changes to sandbox/protocol/network/storage for review and describe what they allow, what they reject, and how failures recover.

```sh
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo build --locked
python3 tests/startup.py
python3 tests/browsing.py
python3 tests/continuity.py
python3 tests/recovery.py
python3 tests/navigation.py
python3 tests/resize_input.py
python3 tests/notices.py
python3 tests/capacity.py
python3 tests/events.py
python3 tests/modern_web.py
python3 tests/borders.py
python3 tests/experience.py
python3 tests/ux.py
python3 tests/prepare.py
python3 tests/history.py
python3 tests/cookies.py
python3 tests/page_cookies.py
python3 tests/sso.py
python3 tests/websocket.py
python3 tests/downloads.py
python3 tests/images.py
python3 tests/graphics.py
python3 tests/videos.py
python3 tests/suggestions.py
python3 tests/unicode_input.py
python3 tests/security_browser.py
python3 tests/worker_clock.py
python3 tests/terminals.py
python3 tests/limits.py
python3 tests/resources.py
python3 tests/script_http.py
python3 tests/player.py
python3 tests/css_import.py
python3 tests/modules.py
python3 tests/resource_cache.py
python3 tests/oci_transport.py
python3 tests/fuzz_worker.py
python3 tests/memory.py
```

`tests/github_smoke.py` is an optional online check of current GitHub HTML. It is not a deterministic CI fixture. `scripts/linux_validation.py` prepares isolated userspaces without host-root package installs. See the release ledger before treating a build as ready for distribution.

For AI-assisted work, give each change a concrete trigger, expected behavior, scope and verification command. Read the diff and test results before accepting a change. Passing unit tests alone does not establish sandbox safety, distro compatibility or real-site usability.

The reusable engine crate is under `crates/metis-engine`; the executable owns TUI/network/storage/sandbox process control. Release validation, license notices, archive construction, distro and real SSH/tmux/serial-console commands are documented in [docs/RELEASE.md](docs/RELEASE.md). CI definitions are provided; a workflow file is not evidence of a successful hosted run.

Video acceptance requires the optional system `ffmpeg` package. The standard Rust unit suite does not run external codecs automatically; `tests/videos.py` does so through the TUI, and `cargo test --locked --bin metis video::tests::sandbox_decodes_actual_webm_and_mp4 -- --ignored` runs the direct codec check. `METIS_VIDEO_RUNTIME` can select a trusted installed runtime root (containing `usr/bin/ffmpeg` and its libraries); the default is `/`.

## Development helpers

```sh
scripts/dev.sh build                              # optimized metis and dump_dom in target/fast
scripts/dev.sh corpus                             # offline render scores, static and scripted
scripts/dev.sh shot /tmp/page.png https://example.com 5   # screenshot of a live session
```

`corpus` reads pages saved outside the repository (`~/.cache/metis-render-corpus`). On a new machine, fill it once with `python3 tests/render_quality.py fetch` and `fetch-js`, with `METIS_DUMP_BINARY=target/fast/examples/dump_dom`. It compares with the committed baseline, so run it before changing code and compare the two results. `shot` needs Pillow; it does not draw Sixel or Kitty pictures.

The current work plan is [docs/PLAN-v0.2.md](docs/PLAN-v0.2.md).

[tools/reference](tools/reference/README.md) records what Chrome shows for the
same sites, as the reference for layout work. `python3 tests/layout_score.py run`
scores Metis against it (`show SITE` for the two side by side).

## Live compatibility

Use `python3 tests/live_pages.py todos --report /tmp/todomvc.json` to exercise eight live TodoMVC implementations through the TUI. The runner reports every site, including failures, then exits nonzero if any check failed. The separate Live web compatibility workflow runs this suite weekly on the default branch and supports manual dispatch. It uploads only the result names, status and elapsed time. Network availability and site changes can affect these results.

Use `python3 tests/live_pages.py search` for the Standard profile workflow from the default search provider to the Rust article on Wikipedia, in-page find and Back. Search rankings and article text can change.

Run `python3 tests/live_pages.py youtube-direct youtube-watch youtube-enter` to check the same-tab direct action, a new tab and the normal page click separately. Each requires a watch address and a visible video element. The direct case also checks Back in the same tab. These checks do not verify playback. Run `google` separately and stop if the network receives a traffic challenge.

Run `python3 tests/live_sites.py` after `cargo build --locked` to load the sites of the v0.2 plan once each with `metis --dump`, three at a time. Name sites to run only those. `tests/sites.toml` holds the address, the required text, the fewest links, the time limit and what the server is expected to give: the page, a sign-in form or a bot challenge. The exit status is nonzero only when a site expected to load failed. It is not part of CI and does not gate a merge. It does not check layout or interaction.

## Worker measurements

Run `python3 tests/benchmark.py` after building. Use `METIS_TEST_BINARY` to select a release ELF. The probe sends a synthetic 200-row document through Bubblewrap, checks the rendered output, and reports median sandbox CPU, wall time, frame sizes and settled process-tree PSS over five runs after warm-up. Each row is a complete request including IPC. The measurements exclude network and TUI work. For release memory checks use `tests/memory.py`.

## Offline render checks

Build the diagnostic tool and test it locally.

```sh
cargo build --locked --release --example dump_dom
python3 tests/render_gate.py
python3 tests/render_quality.py run
python3 tests/render_quality.py run --js
```

The last two commands need the saved corpus in `~/.cache/metis-render-corpus` or `METIS_RENDER_CORPUS`. The baseline measures 120 columns. A missing reference page, missing interactive view, worker error or exhausted deadline fails the check, including during `--update`. Review changes to scores before committing them. Use `show [--js] SITE` for individual pages. The no-flag run uses the stylesheet cache, so inline scripts in the HTML can still execute. The JS run also supplies recorded external resources and more timer ticks.

The optional `fetch [SITE]` and `fetch-js [SITE]` commands collect a new dataset. Live content and its scripts change. Keep new captures separate when comparing two builds. The tool reads no profile. Its broker makes anonymous public HTTPS GETs, validates redirects and address resolution and has a finite request budget. A sandboxed worker discovers resources, expands CSS and renders each replay. Cached responses can include dynamic requests, with up to 512 entries within the Expanded byte and memory limits. The replay has no live network, original response headers, user events or browser cache timing. Treat these layout scores as complementary to the real broker and terminal tests.
