# Security model

Metis separates the trusted TUI/network/storage broker from untrusted HTML/CSS/JavaScript processing. The renderer runs under Bubblewrap with a separate user/PID/network namespace, minimal read-only runtime mounts, temporary storage and no profile directory. It cannot run without the sandbox.

After renderer startup, a seccomp allowlist denies file opens, sockets, process creation and execution. JavaScript has no native bindings. Renderer requests/replies use numbered, bounded frames; page ranges and metadata are validated before rendering. Terminal control characters are removed from website text.

The worker address space is capped at 192 MiB. A worker has a 60-second lifetime CPU cap, and each IPC operation has a six-second parent-observed wall deadline, including blocked stdin. JavaScript gets a default 24 MiB heap (configurable within 4–32 MiB), bounded stack and a 500 ms execution deadline per operation. DOM, source, resource, output and timer counts are bounded. Advanced per-profile TOML limits stay within validated hard ceilings. A failed worker is killed; the TUI can navigate again.

TLS certificates are verified. Cookie storage is isolated per profile and scripts do not receive cookie/database access. Plain text content and attachments are not executed as HTML. CSP/SRI checks are described in docs/COMPATIBILITY.md. No claim of complete web standards support or independent security certification is made.

Security checks include syscall denials, hostile scripts, CSP nonces/hashes/eval/meta/forms, SRI mismatch, terminal escape sequences, source/depth limits and navigation after failure. Fuzzing and release evidence are recorded in docs/IMPLEMENTATION.md and the validation reports.

Video preview uses a separate optional FFmpeg process in a new Bubblewrap namespace. The decoder receives a sealed, read-only input file and can see only the decoder executable, shared libraries/loader metadata and isolated devices. It receives no host binaries, home/profile directory, environment secrets or network namespace connectivity. Its pre-exec seccomp filter permits the read-only opens needed by dynamic loading, plus the initial exec, and denies writable opens, sockets, process creation and namespace/mount changes. Standard same-process thread flags are allowed through `clone`; `clone3` returns ENOSYS so libc can use that inspectable path. The broker samples thread count with a cap of 16 per process. This policy is distinct from the stricter post-start renderer policy. No unsandboxed codec fallback is provided.

Video input is limited to 16 MiB, selected container demuxers and one video stream; audio/subtitles are disabled. The worker has a 1 GiB virtual-address ceiling (for shared-library mappings), 12 CPU seconds, a 15-second broker deadline, a sampled 112 MiB process-tree RSS ceiling, allocation/pixel limits, and single-thread codec/filter configuration. At most 180 PAM RGBA samples of 160 × 96 pixels leave it. The broker bounds and validates every header, dimension, pixel buffer and frame count. RSS is sampled, not a kernel-enforced cgroup limit. HLS/DASH/MSE/DRM and arbitrary secondary resources are unsupported. The installed FFmpeg version/codecs remain a separate system dependency.

Media and image preview requests obey CSP source/redirect checks in the broker and persist profile cookies there. Until opaque-origin request contexts are implemented, a document sandbox without `allow-same-origin` fails closed for these previews.

Report suspected issues privately to the project maintainer with a minimal reproduction and affected version. Do not include real credentials, session cookies or personal profile data.
