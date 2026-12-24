#!/usr/bin/env python3
"""Test the same baseline release artifact in each prepared rootless userspace."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from linux_validation import CACHE,REPO,command
from acceptance import DISTRO_TESTS

parser=argparse.ArgumentParser()
parser.add_argument('images',nargs='*',default=['debian','ubuntu','fedora','arch'])
args=parser.parse_args()
wrappers=REPO/'.validation-cache/wrappers';wrappers.mkdir(parents=True,exist_ok=True)
reports=REPO/'.validation-cache/reports';reports.mkdir(exist_ok=True)
binary=REPO/'dist/metis'
sha=hashlib.sha256(binary.read_bytes()).hexdigest()
for name in args.images:
    wrapper=wrappers/name
    script=REPO/'scripts/linux_validation.py'
    wrapper.write_text('#!'+sys.executable+'\nimport os,sys\nos.execv('+repr(sys.executable)+', ['+repr(sys.executable)+','+repr(str(script))+',"run",'+repr(name)+',"--","/app/dist/metis"]+sys.argv[1:])\n')
    wrapper.chmod(0o755)
    env={**os.environ,'METIS_TEST_BINARY':str(wrapper)}
    probe=subprocess.run(command(name,['/app/dist/metis','doctor']),text=True,capture_output=True,check=True)
    assert 'sandbox probe: true' in probe.stdout,(name,probe.stdout,probe.stderr)
    version=subprocess.check_output(command(name,['/usr/bin/getconf','GNU_LIBC_VERSION']),text=True).strip()
    release=subprocess.check_output(command(name,['/bin/cat','/etc/os-release']),text=True)
    tests=[]
    for test in DISTRO_TESTS:
        # The player fixture launches its own fake mpv and checks process groups,
        # liveness after Metis exits and terminal handoff. Keep the observer and
        # child in the same PID namespace, with the same Python, PATH and DISPLAY.
        # The graphics tests choose a protocol through the environment, which the wrapper clears.
        if test in ('player.py', 'graphics.py', 'pictures.py', 'videos.py'):
            invocation = command(name, ['/usr/bin/env', 'METIS_TEST_BINARY=/app/dist/metis',
                                        '/usr/bin/python3', f'/app/tests/{test}'])
        else:
            invocation = [sys.executable, str(REPO/'tests'/test)]
        result=subprocess.run(invocation,env=env,text=True,capture_output=True)
        if result.returncode:
            print(result.stdout);print(result.stderr,file=sys.stderr);raise SystemExit(result.returncode)
        tests.append({'test':test,'output':result.stdout.strip()})
        print(f'{name}: PASS {test}',flush=True)
    report={'timestamp_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'binary_sha256':sha,'glibc':version,'os_release':release,'image':json.loads((CACHE/name/'image.json').read_text()),'doctor':probe.stdout.strip(),'tests':tests}
    (reports/f'linux-{name}.json').write_text(json.dumps(report,indent=2)+'\n')
    print(f'{name}: validated {version}, sha256={sha}',flush=True)
