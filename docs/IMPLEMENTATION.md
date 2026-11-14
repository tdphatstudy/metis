# v0.1 completion ledger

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
| Total process-tree RSS ≤250 MB with five tabs | `memory.py`, 25 navigations, all child threads/processes counted | Passed: host 22,724 KiB; 1 GB VM 19,216 KiB |
| Debian/Ubuntu/Fedora/Arch | One Debian-built binary; doctor + startup/browser/security/terminal/limits on all four | Passed on the final binary |
| No-GUI machine with 1 GB RAM | QEMU TCG, Debian kernel, ttyS0, five distinct fixtures / 25 navigations | Passed, including JavaScript fixture and clean exit |
| MIT source and Linux archive/checksums/notices | Allowlisted source package, dependency notices, extracted startup/source check | Passed: checksums, extracted TUI and source workspace build |
| Dependency audit and CI | Audit reports; `.github/workflows/ci.yml` | Audit passed; hosted CI execution pending |
| Public source and binary release | `tdphatstudy/metis`; release archives | Local Git and archives prepared; publication pending |

## Release evidence

The final executable SHA-256 is `78f18af0b7802dbb3569fc7fff3af88fa4e383ba08e5dc9f24a72503ad494525`. All reports below match that binary; source fingerprint and compiler/OCI provenance are in [build-info.json](validation/build-info.json).

- [Host/browser/security/fuzz/GitHub/memory](validation/release.json): five distinct fixtures, 25 navigations, peak total browser-tree RSS 22,724 KiB (22.2 MiB), one live worker. The GitHub workflow opens `rust-lang/mdBook`, `src`, `main.rs`, then finds the function.
- [Debian](validation/linux-debian.json), [Ubuntu](validation/linux-ubuntu.json), [Fedora](validation/linux-fedora.json), [Arch](validation/linux-arch.json): each runs doctor plus startup, browsing, security, terminal and configured-limit tests on the same executable. glibc versions: 2.36, 2.39, 2.44 and 2.44.
- [Actual SSH/tmux](validation/transports.json): profile selection, page navigation, live click and tab switching through a tmux server and authenticated loopback SSH PTY.
- [1 GB serial-console VM](validation/console-vm.json): QEMU TCG, Debian kernel 6.1.0-54, ttyS0, 1024 MiB guest RAM, five distinct fixture pages and 25 navigations. Peak total browser-tree RSS 19,216 KiB (18.8 MiB); one live worker; exit status zero.
- [Dependency audit](validation/audit.json) and [audit context](validation/audit-context.json): zero vulnerabilities and warnings, exact lockfile hash and RustSec advisory revision recorded. The database was refreshed for the release check.
- [Package checks](validation/package.json): checksums, safe archive members, dependency notices, extracted TUI startup and extracted source workspace build passed.
- Workspace checks: formatting, 37 unit tests and Clippy with warnings denied passed after the final runtime change. The DOM ID index has regression coverage for literal and duplicate IDs and tree mutation.

The host and VM peaks are below the 250,000,000-byte budget. These are measured workload results, not a guarantee for arbitrary websites. The distro checks exercise each userspace's own glibc/Bubblewrap on a shared host kernel; the separate VM adds a Debian kernel and real serial console. Neither certifies every Linux kernel configuration or physical terminal. Public GitHub compatibility is one workflow, not general modern-browser compatibility.

`collect_evidence.py` refuses missing or mismatched report hashes. The source fingerprint covers Cargo manifests/lockfile and both crates. Package checks separately verify checksums, safe archive contents, dependency notices, extracted TUI startup and source workspace compilation.

## Remaining release gates

Push the source, run hosted CI, and publish the versioned binary/source archives and checksums. Public publishing and hosted CI remain pending until their external results exist.
