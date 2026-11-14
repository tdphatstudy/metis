# Security model

Metis separates the trusted TUI/network/storage broker from untrusted HTML/CSS/JavaScript processing. The renderer runs under Bubblewrap with a separate user/PID/network namespace, minimal read-only runtime mounts, temporary storage and no profile directory. It cannot run without the sandbox.

After startup, a seccomp allowlist denies file opens, sockets, process creation and execution. JavaScript has no native bindings. Renderer requests/replies use numbered, bounded frames; page ranges and metadata are validated before rendering. Terminal control characters are removed from website text.

The worker address space is capped at 192 MiB. A worker has a 60-second lifetime CPU cap, and each IPC operation has a six-second parent-observed wall deadline, including blocked stdin. JavaScript gets a default 24 MiB heap (configurable within 4–32 MiB), bounded stack and a 500 ms execution deadline per operation. DOM, source, resource, output and timer counts are bounded. Advanced per-profile TOML limits stay within validated hard ceilings. A failed worker is killed; the TUI can navigate again.

TLS certificates are verified. Cookie storage is isolated per profile and scripts do not receive cookie/database access. Plain text content and attachments are not executed as HTML. CSP/SRI checks are described in docs/COMPATIBILITY.md. No claim of complete web standards support or independent security certification is made.

Security checks include syscall denials, hostile scripts, CSP nonces/hashes/eval/meta/forms, SRI mismatch, terminal escape sequences, source/depth limits and navigation after failure. Fuzzing and release evidence are recorded in docs/IMPLEMENTATION.md and the validation reports.

Report suspected issues privately to the project maintainer with a minimal reproduction and affected version. Do not include real credentials, session cookies or personal profile data.
