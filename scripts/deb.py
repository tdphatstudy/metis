#!/usr/bin/env python3
"""Build a Debian package from a release binary. Fixed owners and times keep it reproducible."""
import argparse
import gzip
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

from package import REPO, notices


def write(root, name, data, mode=0o644):
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    path.chmod(mode)


def build(binary, output):
    data = binary.read_bytes()
    # ELF64 little endian for x86-64: the only architecture the renderer sandbox supports.
    if not data.startswith(b'\x7fELF\x02\x01') or data[18:20] != b'\x3e\x00':
        raise ValueError('Expected an x86-64 Linux ELF binary')
    version = tomllib.loads((REPO / 'Cargo.toml').read_text())['package']['version']
    # `~` sorts a pre-release before the release itself.
    debian_version = version.replace('-', '~')
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp) / 'root'
        write(root, 'usr/bin/metis', data, 0o755)
        write(root, 'usr/share/man/man1/metis.1.gz',
              gzip.compress((REPO / 'docs/metis.1').read_bytes(), 9, mtime=0))
        write(root, 'usr/share/doc/metis/copyright', (REPO / 'LICENSE').read_bytes())
        for name, body, mode in notices():
            write(root, 'usr/share/doc/metis/' + name, body, mode)
        size = sum(p.stat().st_size for p in root.rglob('*') if p.is_file()) // 1024
        write(root, 'DEBIAN/control', f'''Package: metis
Version: {debian_version}
Architecture: amd64
Maintainer: Metis contributors <noreply@metis.invalid>
Installed-Size: {size}
Depends: libc6 (>= 2.36), bubblewrap
Recommends: mpv, yt-dlp, ffmpeg
Section: web
Priority: optional
Homepage: https://github.com/tdphatstudy/metis
Description: terminal browser with a sandboxed renderer
 Reads web pages in a terminal, with tabs, profiles, bookmarks and a bounded
 JavaScript runtime. Needs no desktop.
'''.encode())
        for path in [root, *root.rglob('*')]:
            if path.is_dir():
                path.chmod(0o755)
        output.mkdir(parents=True, exist_ok=True)
        package = output / f'metis_{debian_version}_amd64.deb'
        subprocess.run(['dpkg-deb', '--root-owner-group', '--build', str(root), str(package)],
                       check=True, env={**os.environ, 'SOURCE_DATE_EPOCH': '0'})
        return package


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--output', type=Path, default=REPO / 'dist')
    args = parser.parse_args()
    if not shutil.which('dpkg-deb'):
        raise SystemExit('dpkg-deb is required')
    print(build(args.binary.resolve(), args.output))
