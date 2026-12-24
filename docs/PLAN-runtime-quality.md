# Runtime and web quality follow-up

> Superseded by [PLAN-v0.2.md](PLAN-v0.2.md). Kept as history; do not take new tasks from this file.

The starting point is `cc7c93f` on `fix/runtime-and-web-quality`. The existing
compatibility contract and published alpha evidence stay in force. Keep changes
independently testable and record results and open checks in
[the implementation ledger](IMPLEMENTATION.md).

| Priority | Work | How to verify |
| --- | --- | --- |
| 1 | Capture Location, Fetch and XHR addresses at the operation that selects them. Preserve an admitted relative base across route changes and use the captured document address when policy denies a base. | Test the three failures in the review, a control, request clones, delayed sends, and invalid or cross-origin metadata. Assert the actual HTTP paths in a sandboxed PTY. |
| 1 | Trace script-driven navigation from an intercepted click through the response and DOM update. Keep a deterministic local reproduction for defects found on live sites. | Run both YouTube actions separately, GitHub and all eight TodoMVC workflows. Stop the Google test on a traffic challenge. Record any external refusal separately from successful rendering. |
| 1 | Check compact, normal and wide terminal layouts. Fix reproducible CSS and readability defects. | Run the offline corpus in both modes, retain the 120-column reference, add exact cell and failure assertions, inspect regressions at other widths. |
| 2 | Separate document URL, browser and resource behavior from DOM tree operations. Check QuickJS scheduling, callback failures and responsiveness. | Exercise real page scripts, repeated events and failed jobs. Compare CPU, elapsed time and process memory against the original build. |
| 2 | Improve tab restoration within the process and memory bounds. Preserve the foreground lifecycle and isolate pending transfers. | Check state and timers across tab switches, eviction, cancelled loads and close. Keep the five-tab memory workload. |
| 3 | Verify video preview and explicit external playback, including the missing local codec test. | Use the isolated FFmpeg runtime, player tests and a real media fixture. A watch URL or a video tag alone cannot establish playback. |
| 3 | Validate the resulting source and a single development binary. | Run formatting, Rust tests, Clippy, PTY, sandbox, protocol and resource tests. Check memory, terminals, four Linux userspaces, SSH, tmux and the 1 GB console VM. Keep generated artifacts out of Git. |

Features that require a new platform surface, such as streaming, additional
JavaScript runtimes or background networking, need a bounded design and direct
tests before being advertised. No service-specific browser behavior or challenge
bypass is part of this work.
