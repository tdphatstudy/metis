#!/usr/bin/env python3
"""Fail closed on missing/stale evidence before copying reports into the source tree."""
import hashlib
import json
from pathlib import Path
import shutil
from package import fingerprint

repo=Path(__file__).resolve().parents[1]
source=repo/'.validation-cache/reports';dest=repo/'docs/validation'
build=json.loads((repo/'dist/build-info.json').read_text())
sha=hashlib.sha256((repo/'dist/metis').read_bytes()).hexdigest()
assert build['binary_sha256']==sha and build['source_fingerprint_sha256']==fingerprint()
required=['release','linux-debian','linux-ubuntu','linux-fedora','linux-arch','transports','console-vm','package']
reports={name:json.loads((source/(name+'.json')).read_text()) for name in required}
for name,report in reports.items():assert report['binary_sha256']==sha, f'{name}: stale binary'
release=reports['release']
assert release['source_fingerprint_sha256']==fingerprint()
expected={'startup.py','browsing.py','security_browser.py','terminals.py','limits.py','resources.py','script_http.py','player.py','navigation.py','resize_input.py','notices.py','capacity.py','events.py','borders.py','experience.py','history.py','cookies.py','downloads.py','images.py','videos.py','suggestions.py','unicode_input.py','fuzz_worker.py','memory.py','github_smoke.py'}
assert {r['test']for r in release['tests']}==expected
memory=json.loads(next(r['output']for r in release['tests']if r['test']=='memory.py'))
assert memory['fixture_pages']==5 and memory['navigation_rounds']==25 and memory['max_live_workers']==1
assert memory['peak_total_rss_kib']*1024<=250_000_000
for name in required:
    if name.startswith('linux-'):
        assert {r['test']for r in reports[name]['tests']}=={'startup.py','browsing.py','security_browser.py','terminals.py','limits.py','resources.py','script_http.py','player.py','navigation.py','resize_input.py','notices.py','capacity.py','events.py','borders.py','experience.py','history.py','cookies.py','downloads.py','images.py','videos.py','suggestions.py','unicode_input.py'}
console=reports['console-vm']
assert console['ram_mib']==1024 and console['tabs']==5 and console['navigation_rounds']==25 and console['exit_status']==0
assert console['peak_total_browser_rss_kib']*1024<=250_000_000 and console['max_live_workers']==1
transports=reports['transports'];assert transports['tmux'] and transports['ssh']
package=reports['package']
assert package['source_fingerprint_sha256']==fingerprint()
assert all(package[key] for key in ['checksums','safe_archive_contents','dependency_notices','extracted_tui','source_workspace_build'])
audit=json.loads((source/'audit.json').read_text())
assert not audit['vulnerabilities']['found']and not audit['warnings']
assert audit['database']['last-commit'],'audit database provenance missing'
context=json.loads((source/'audit-context.json').read_text())
assert context['lockfile_sha256']==build['lockfile_sha256']
assert context['advisory_commit']==audit['database']['last-commit']
dest.mkdir(parents=True,exist_ok=True)
for name in required+['audit']:shutil.copy2(source/(name+'.json'),dest/(name+'.json'))
(dest/'audit-context.json').write_text(json.dumps(context,indent=2)+'\n')
shutil.copy2(repo/'dist/build-info.json',dest/'build-info.json')
print(json.dumps({'binary_sha256':sha,'host_peak_rss_kib':memory['peak_total_rss_kib'],'vm_peak_rss_kib':console['peak_total_browser_rss_kib'],'evidence_reports':len(required)+3},indent=2))
