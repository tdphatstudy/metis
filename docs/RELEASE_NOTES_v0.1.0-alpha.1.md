Metis opens a profile picker/create form, then a persistent browser TUI with an address bar. Run `metis` without a URL; enter a domain inside the browser to start browsing.

This first Linux alpha includes five tabs, link/back/forward navigation, history, bookmarks, find, TOML/TUI settings, profile-separated cookies and URL-encoded forms. Its own terminal engine handles HTML, basic CSS, code and tables; a sandboxed QuickJS runtime provides the documented DOM/event/timer subset.

Acceptance on the bundled executable:

- Debian 12, Ubuntu 24.04, Fedora and Arch userspaces; verified TLS and mandatory Bubblewrap/seccomp sandbox.
- Live GitHub repository → directory → code file → find; real SSH and tmux sessions.
- Five distinct fixture pages and 25 navigations: total browser-tree RSS peaked at 22.2 MiB on the host and 18.6 MiB in a no-GUI 1024 MiB serial-console VM.
- 38 unit tests, browser/security/terminal/resource tests, 300 malformed documents and dependency audit with no reported vulnerabilities or warnings.
- Source archive compilation, extracted binary startup, dependency notices and SHA-256 checksums verified locally. All seven hosted CI jobs also passed for the release source fingerprint.

Runtime: x86_64 Linux, glibc 2.36+, Bubblewrap, enabled user namespaces and seccomp. Extract the Linux archive, put `metis` on PATH, run `metis doctor`, then `metis`. Keep the bundled dependency notices with the distribution. See the source archive's `docs/COMPATIBILITY.md`, `docs/IMPLEMENTATION.md` and `docs/RELEASE.md` for scope and evidence.

The web platform is limited: full SPA compatibility, Gmail/Calendar, video, extensions, cross-origin subresources/forms and file uploads are outside this version. Background tab JavaScript heaps are recreated on activation. Unsupported or over-budget scripts fall back to readable HTML.
