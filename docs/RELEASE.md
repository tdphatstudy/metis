# Building and validating a release

The normal entry point is `metis`, which opens the profile picker and then the browser TUI. URL and profile arguments are optional shortcuts.

## Install the Linux archive

Verify the downloaded files with `sha256sum -c SHA256SUMS`, extract `metis-VERSION-linux-x86_64.tar.gz`, and put its `metis` executable in a directory on your PATH, for example `~/.local/bin`. Keep the bundled notices alongside the extracted distribution. The archive includes Metis's MIT license, dependency notices, Rust library notices and unmodified `selectors` source.

Install Bubblewrap using the distribution package manager. Runtime needs x86_64 Linux, glibc 2.36 or newer, enabled unprivileged user namespaces and seccomp. Run `metis doctor` to verify sandbox startup, then `metis`. A failed sandbox probe must be fixed before browsing.

The source archive contains the workspace, lockfile, tests, scripts and documentation. Building requires Rust stable and a C compiler for bundled SQLite/QuickJS. Cargo downloads the locked dependencies on the first build. Dependencies retain their own licenses; the project's MIT license covers Metis source.

## Reproduce the baseline build

```sh
cargo fetch --locked
python3 scripts/linux_validation.py prepare debian
python3 scripts/linux_validation.py build debian
python3 scripts/package.py --binary .validation-cache/linux/debian/target/release/metis
```

Fresh userspaces use the reviewed linux/amd64 manifests and layer hashes in `scripts/linux-images.json`. Run `python3 scripts/linux_validation.py resolve fedora` (or another image name) to look up a new pin before updating the file. A prepared directory keeps its recorded image. Set `METIS_LINUX_CACHE` to a fresh directory to test a new pin. CI caches compressed layers only. A cache hit rechecks each SHA-256 without a registry request. A cold pull downloads by digest, with bounded retries for rate limiting and transient errors. The optional `METIS_REGISTRY_USER` and `METIS_REGISTRY_TOKEN` secrets authenticate the Docker Hub token request. Public pulls work without credentials.

The rootless helper verifies OCI layer digests and uses the Debian 12 compiler userspace with the host Rust toolchain. It requires Bubblewrap and working nested user namespaces. Package construction records the binary hash, source fingerprint, lockfile hash and compiler. Its source allowlist excludes profiles, temporary SSH keys, caches and build outputs. Packaging alone does not establish release readiness.

## Acceptance gates

```sh
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --locked --all-targets -- -D warnings
python3 scripts/validate_release.py
python3 scripts/test_distros.py
python3 tests/transports.py
python3 scripts/console_vm.py refresh
python3 tests/console_vm.py
python3 scripts/audit.py
python3 tests/package.py
python3 scripts/collect_evidence.py
```

`validate_release.py` includes an online GitHub check; the deterministic fixture suite remains independently runnable. Run `python3 scripts/linux_validation.py prepare IMAGE` for each of `debian`, `ubuntu`, `fedora` and `arch` before testing the distros, including when reusing older caches. The player test uses Python 3 inside the image so its fake mpv and process checks share the browser’s PID namespace. The remaining tests run from the host through the distro wrapper. The runners and the evidence checker share the required test list in `scripts/acceptance.py`. Transport checks require tmux, OpenSSH client and an OpenSSH server installed only in the isolated Debian userspace. The console check needs the Debian cloud kernel, busybox-static and QEMU installed there, and a root image created once with `python3 scripts/console_vm.py build`. It boots a no-GUI serial console with exactly 1024 MiB guest RAM and runs five distinct fixtures plus 25 navigations. No VM network adapter is exposed; fixtures are served over guest loopback. Run this benchmark separately from local compilation or other CPU-intensive validation: under host contention QEMU TCG can exceed the same 500 ms JS deadline, which correctly triggers HTML fallback but fails the benchmark’s timer assertions.

Install `cargo-audit` with `cargo install cargo-audit --locked` before the audit step. `audit.py` binds its result to the exact lockfile and advisory revision; `collect_evidence.py` rejects missing or mismatched binary/source reports.

Archive the reports under `docs/validation/` only after checking that all binary hashes match `dist/build-info.json`. Record dependency audit output separately, including its lockfile hash. Re-run `package.py` after documentation/report updates, and verify the resulting checksums. Public publishing needs a repository and release destination chosen by the maintainer.
