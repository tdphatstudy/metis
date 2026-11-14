#!/usr/bin/env python3
"""Bind dependency audit output to the exact lockfile and advisory revision."""
import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess

repo=Path(__file__).resolve().parents[1]
lock_hash=hashlib.sha256((repo/'Cargo.lock').read_bytes()).hexdigest()
dest=repo/'.validation-cache/reports';dest.mkdir(parents=True,exist_ok=True)
command=[os.environ.get('METIS_CARGO_AUDIT','cargo-audit'),'audit','--json','--db',str(repo/'.validation-cache/advisory-db')]
result=subprocess.run(command,cwd=repo,text=True,capture_output=True)
if result.stderr:print(result.stderr,end='')
if result.returncode:raise SystemExit(result.returncode)
audit=json.loads(result.stdout)
assert lock_hash==hashlib.sha256((repo/'Cargo.lock').read_bytes()).hexdigest(),'lockfile changed during audit'
assert not audit['vulnerabilities']['found']and not audit['warnings'],audit
context={'timestamp_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'lockfile_sha256':lock_hash,'advisory_commit':audit['database']['last-commit'],'audit_command':'cargo-audit audit --json --db .validation-cache/advisory-db'}
(dest/'audit.json').write_text(json.dumps(audit,indent=2)+'\n')
(dest/'audit-context.json').write_text(json.dumps(context,indent=2)+'\n')
print(json.dumps(context,indent=2))
