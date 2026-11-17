"""Verify release archive integrity, source completeness and extracted TUI startup."""
import hashlib
import datetime
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

repo=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(repo/'scripts'))
from package import fingerprint
info=json.loads((repo/'dist/build-info.json').read_text())
assert info['source_fingerprint_sha256']==fingerprint(),'source changed since packaging'
for line in (repo/'dist/SHA256SUMS').read_text().splitlines():
    expected,name=line.split('  ',1)
    assert '/'not in name and hashlib.sha256((repo/'dist'/name).read_bytes()).hexdigest()==expected,name
prefix='metis-'+info['version']
with tempfile.TemporaryDirectory(prefix='metis-package-')as temp:
    root=Path(temp)
    for kind in ['linux-x86_64','source']:
        destination=root/kind;destination.mkdir()
        with tarfile.open(repo/f'dist/{prefix}-{kind}.tar.gz')as tar:
            for member in tar.getmembers():
                path=Path(member.name)
                assert not path.is_absolute()and '..'not in path.parts and path.parts[0]==prefix
                assert member.isfile()and not member.issym()and not member.islnk()
                assert not any(p in ['.validation-cache','target','__pycache__','.git','dist']for p in path.parts)
            for member in tar.getmembers():
                path=destination/member.name
                path.parent.mkdir(parents=True,exist_ok=True)
                path.write_bytes(tar.extractfile(member).read())
                path.chmod(member.mode)
    binary=root/'linux-x86_64'/prefix/'metis'
    assert hashlib.sha256(binary.read_bytes()).hexdigest()==info['binary_sha256']
    env={**os.environ,'METIS_TEST_BINARY':str(binary)}
    subprocess.run([str(binary),'doctor'],env=env,check=True)
    subprocess.run([sys.executable,str(repo/'tests/startup.py')],env=env,check=True)
    notices=root/'linux-x86_64'/prefix/'third-party'
    dependencies={p['name']:p for p in json.loads((notices/'index.json').read_text())}
    assert (root/'linux-x86_64'/prefix/dependencies['selectors']['notices']/'source/lib.rs').is_file()
    assert (root/'linux-x86_64'/prefix/dependencies['rquickjs-core']['notices']/'LICENSE').is_file()
    assert (notices/'rust/COPYRIGHT-library.html').is_file()
    for name in ['parse5','entities']:
        assert (root/'linux-x86_64'/prefix/dependencies[name]['notices']/'LICENSE').is_file()
        assert (root/'linux-x86_64'/prefix/dependencies[name]['notices']/'provenance.json').is_file()
    source=root/'source'/prefix
    env={**os.environ,'CARGO_TARGET_DIR':str(repo/'target')}
    subprocess.run(['cargo','check','--workspace','--locked','--offline'],cwd=source,env=env,check=True)
print('PASS: checksums, safe archive contents, dependency notices, extracted TUI and source workspace build')
report={'timestamp_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'binary_sha256':info['binary_sha256'],'source_fingerprint_sha256':fingerprint(),'checksums':True,'safe_archive_contents':True,'dependency_notices':True,'extracted_tui':True,'source_workspace_build':True}
(repo/'.validation-cache/reports/package.json').write_text(json.dumps(report,indent=2)+'\n')
