#!/usr/bin/env python3
"""Record deterministic/online acceptance against one exact release binary."""
import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from package import fingerprint

repo=Path(__file__).resolve().parents[1]
binary=repo/'dist/metis'
report={'timestamp_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'binary_sha256':hashlib.sha256(binary.read_bytes()).hexdigest(),'source_fingerprint_sha256':fingerprint(),'tests':[]}
env={**os.environ,'METIS_TEST_BINARY':str(binary)}
subprocess.run([str(binary),'doctor'],check=True)
for name in ['startup.py','browsing.py','security_browser.py','terminals.py','limits.py','resources.py','script_http.py','player.py','navigation.py','resize_input.py','notices.py','capacity.py','events.py','borders.py','experience.py','history.py','cookies.py','downloads.py','images.py','videos.py','suggestions.py','unicode_input.py','fuzz_worker.py','memory.py','github_smoke.py']:
    result=subprocess.run([sys.executable,str(repo/'tests'/name)],env=env,text=True,capture_output=True)
    print(result.stdout,end='',flush=True)
    if result.returncode:
        print(result.stderr,file=sys.stderr);raise SystemExit(result.returncode)
    report['tests'].append({'test':name,'output':result.stdout.strip()})
    (repo/'.validation-cache/reports/release.json').write_text(json.dumps(report,indent=2)+'\n')
