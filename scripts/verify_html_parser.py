#!/usr/bin/env python3
"""Verify pinned embedded dependency source; builds never need network access."""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import tarfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
VENDOR = ROOT / 'crates/metis-engine/src/runtime/vendor'


def verify(upstream=False):
    manifest = json.loads((VENDOR / 'SOURCES.json').read_text())
    packages = {package['name']: package for package in manifest['packages']}
    archives = {}
    for name, package in packages.items():
        assert json.loads((VENDOR / name / 'provenance.json').read_text()) == package
        assert (VENDOR / name / 'LICENSE').is_file()
        if upstream:
            with urllib.request.urlopen(package['url'], timeout=30) as response:
                body = response.read(2_000_001)
            assert len(body) <= 2_000_000, 'Oversized dependency archive'
            actual = 'sha512-' + base64.b64encode(hashlib.sha512(body).digest()).decode()
            assert actual == package['integrity'], f'Upstream integrity mismatch: {name}'
            archives[name] = tarfile.open(fileobj=io.BytesIO(body), mode='r:gz')
    try:
        if upstream:
            for name, archive in archives.items():
                source = archive.extractfile(packages[name].get('upstream_license', 'package/LICENSE'))
                assert source is not None and source.read() == (VENDOR / name / 'LICENSE').read_bytes(), f'Upstream license differs: {name}'
        paths = set()
        for module in manifest['modules']:
            relative = Path(module['path'])
            assert not relative.is_absolute() and '..' not in relative.parts
            path = VENDOR / relative
            assert not path.is_symlink()
            data = path.read_bytes()
            assert hashlib.sha256(data).hexdigest() == module['sha256'], f'Source changed: {relative}'
            paths.add(path)
            if upstream:
                source = archives[relative.parts[0]].extractfile(module['upstream_path'])
                assert source is not None and source.read() == data, f'Upstream source differs: {relative}'
        assert {path for path in paths if path.suffix == '.js'} == set(VENDOR.rglob('*.js')), 'Unlisted JavaScript source'
        for module in manifest['modules']:
            declarations = (VENDOR.parent / module.get('bootstrap', 'fragment_parser.rs')).read_text()
            assert f'{module["module"]}' in declarations
            assert f'"vendor/{module["path"]}"' in declarations
    finally:
        for archive in archives.values():
            archive.close()
    print(f'PASS: {len(paths)} pinned embedded JavaScript source modules' + (' match verified upstream tarballs' if upstream else ' match recorded integrity'))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--upstream', action='store_true')
    verify(parser.parse_args().upstream)
