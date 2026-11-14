# Release validation evidence

Reports refer to the executable hash and source fingerprint in `build-info.json`. They were produced by the scripts in `scripts/` and `tests/`; see `docs/RELEASE.md` for prerequisites and commands. `collect_evidence.py` checks binary hashes, test coverage, workload counts, RAM budget, worker count and the audit lockfile before copying reports here.

Runtime and package reports are local acceptance results. `hosted-ci.json` records the successful GitHub Actions run and its tested source fingerprint. Published release state remains authoritative on the versioned GitHub release page linked from the completion ledger.
