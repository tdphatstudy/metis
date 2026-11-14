# Release validation evidence

Reports refer to the executable hash and source fingerprint in `build-info.json`. They were produced by the scripts in `scripts/` and `tests/`; see `docs/RELEASE.md` for prerequisites and commands. `collect_evidence.py` checks binary hashes, test coverage, workload counts, RAM budget, worker count and the audit lockfile before copying reports here.

These are local acceptance results. Hosted CI status and published GitHub release state are tracked separately in the completion ledger.
