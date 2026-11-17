# v0.1 completion ledger

Development HTML-fragment checkpoint: Element.innerHTML now parses strings into actual worker-owned nodes and serializes live edits, including table/select/RCDATA/foreign contexts and inert nested template content. The embedded pure-JavaScript parser uses no native bindings or runtime module loader. Parsing is bounded before replacement; inserted scripts remain inert and event attributes stay uncompiled pending CSP admission. Source checks pass 234 Rust tests; affected TUI, security, memory and real-site evidence is tracked separately in the experience ledger. XML fragments, wider DOM/runtime APIs, Google/YouTube acceptance and release certification remain open.

Development viewport checkpoint: trusted terminal columns now initialize JavaScript's innerWidth and bounded matchMedia lists using the same eight-pixel column model as CSS. Resizing updates all query states before delivering typed, trusted change events and promise checkpoints. The real TUI responsive fixture passes without resetting its counter or refetching stylesheets. Cached YouTube main-script tracing advances past matchMedia to missing HTMLDivElement; this is diagnostic evidence, not live-site acceptance. Height/orientation, wider media features and full CSSOM query serialization remain open; see the experience ledger for scope and verification.

Development message checkpoint: realm-local MessageChannel/MessagePort now deliver bounded copied payloads asynchronously, with MessageEvent metadata, start/close, quota recovery and promise checkpoints. Worker pending-state replies stop idle ticking even without DOM changes. Source checks pass 224 Rust tests; affected TUI/security/memory evidence is tracked in the experience ledger. YouTube still has no usable content: current cached main-script tracing identifies window.matchMedia as the next missing call, while Image/canvas/XHR and wider DOM/layout gates remain open.

Development template checkpoint: HTMLTemplateElement now owns a separate inert content fragment with nested owner-document, clone/import/adopt, traversal and observation behavior. Initial template scripts/styles/resources/metadata and controls stay outside the active document. The layout projection omits associated content while validating the full snapshot tree, preventing namespace/prefix changes from activating it. Native link focus now preserves visible viewport context. Final source verification passes 212 Rust tests and the 21 Python fixture scripts. YouTube initialization advances from HTMLTemplateElement to missing MessageChannel, but still has no usable content and can hit its unchanged CPU budget. innerHTML/fragment parsing, Shadow DOM and real Google/YouTube acceptance remain open; see the experience ledger for measured evidence and limits.

Development note: resource byte-limit failures now report the remaining shared script/CSS budget, configured total and active mode. Empty standard-mode pages show the explicit expanded-mode restart command. This improves failure recovery guidance; live YouTube rendering and Google Search compatibility remain unaccepted (see [experience upgrade evidence](EXPERIENCE_UPGRADE.md)).

Development DOM checkpoint: separate document/namespace/character-data interfaces, inert HTML documents, recursive node ownership and clone/import/adoption now have behavior and adversarial tests. These foundations advance webcomponents bootstrap to missing MutationObserver; they do not close the live-site or modern browser gates tracked in [EXPERIENCE_UPGRADE.md](EXPERIENCE_UPGRADE.md).

Development observer checkpoint: attribute/text/tree mutations now deliver bounded native-microtask observer records, with transient subtree semantics, quota diagnostics and TUI behavior tests. Classic-script checkpoints and phase-specific deadline errors improve runtime diagnosis. Cached YouTube replay advances to NodeFilter/TreeWalker and HTMLTemplateElement gaps; actual YouTube initialization can still hit the unchanged CPU budget. The live-site gates remain open.

Development traversal checkpoint: sandbox-local NodeFilter/TreeWalker now traverse actual live nodes with masks, callback filters, pruning, bidirectional navigation and mutation-aware sibling caches. Batch child replacement and lazy observer/event allocations remove unnecessary work without increasing execution budgets. Cached webcomponents replay now passes the previous NodeFilter initialization and stops at a missing CDATASection interface; canvas, templates, other Web APIs and actual Google/YouTube usability remain open. Validation scope is recorded in the experience ledger.

Development character-data/realm checkpoint: CDATASection nodes now support real Text/CharacterData behavior, ownership, clone/import/adopt, traversal and observation, with literal snapshot/style protection. The active global has the Window/EventTarget prototype chain while inert documents retain no defaultView. All 201 Rust tests and the 21 Python fixture scripts pass on the recorded development binary. Fresh YouTube navigation no longer reports the previous script-9 bootstrap failure, but still has no usable content and reports HTMLTemplateElement and other missing APIs. Cached standalone webcomponents replay also exposes native ParentNode descriptor/getter gaps. Both named live-site gates and release certification remain open.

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
