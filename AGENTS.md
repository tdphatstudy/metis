# Metis development

- Preserve the startup workflow: `metis` opens a TUI profile picker/create form, then a browser home/address bar. URL/profile flags are optional shortcuts.
- This project owns terminal DOM/layout behavior. Do not replace it with curl output, a service-specific API client, or a Chromium wrapper.
- Keep untrusted HTML/CSS/JS parsing in the sandboxed worker; all networking and profile data stay in the broker.
- Sandbox failure must fail closed. Do not add no-sandbox fallbacks or native JS bindings.
- Preserve the v0.1 contract in docs/COMPATIBILITY.md and track missing acceptance evidence in docs/IMPLEMENTATION.md. Do not mark requirements done from narrower tests.
- Changes affecting the DOM/layout/runtime/network/protocol need behavior tests, including failure cases where relevant.
- Run cargo fmt --check, cargo test --locked and cargo clippy --locked --all-targets -- -D warnings. TUI changes require tests/startup.py and tests/browsing.py. Security changes require tests/security_browser.py.
- Release artifacts must pass the memory, terminal and distro checks. Keep generated caches and dist files out of source control.
- Current work follows docs/PLAN-v0.2.md (Vietnamese). Read its rules (sections 2 and 3) and take one task at a time.
