#!/usr/bin/env python3
"""Build reviewable source/binary archives from an explicitly supplied ELF artifact.
Only allowlisted project paths enter the source archive; profiles and caches never do.
"""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tomllib

REPO=Path(__file__).resolve().parents[1]
SOURCE=['Cargo.toml','Cargo.lock','LICENSE','README.md','AGENTS.md','SECURITY.md','CONTRIBUTING.md','rust-toolchain.toml','.gitignore','.github','.githooks','src','crates','tests','scripts','docs']

def source_files():
    for name in SOURCE:
        root=REPO/name
        for path in sorted(root.rglob('*')) if root.is_dir() else [root]:
            if path.is_symlink():raise ValueError(f'Source symlink refused: {path}')
            if path.is_file() and '__pycache__' not in path.parts and path.suffix!='.pyc':yield path

def fingerprint():
    hasher=hashlib.sha256()
    for path in source_files():
        relative=path.relative_to(REPO)
        if relative.parts[0] not in ['src','crates','Cargo.toml','Cargo.lock','rust-toolchain.toml']:continue
        hasher.update(str(relative).encode()+b'\0'+path.read_bytes()+b'\0')
    return hasher.hexdigest()

def archive(path,entries):
    # Fixed metadata and gzip timestamp keep archives reproducible.
    with path.open('wb') as dest,gzip.GzipFile(filename='',fileobj=dest,mode='wb',mtime=0) as compressed,tarfile.open(fileobj=compressed,mode='w') as tar:
        for name,data,mode in sorted(entries):
            member=tarfile.TarInfo(name);member.size=len(data);member.mode=mode
            tar.addfile(member,io.BytesIO(data))

def notices():
    metadata=json.loads(subprocess.check_output(['cargo','metadata','--locked','--format-version','1','--filter-platform','x86_64-unknown-linux-gnu'],cwd=REPO))
    selected={n['id'] for n in metadata['resolve']['nodes']}
    packages=[p for p in metadata['packages'] if p['id'] in selected and p['source']]
    sibling=next(Path(p['manifest_path']).parent/'LICENSE' for p in packages if p['name']=='rquickjs')
    entries=[];index=[]
    for package in sorted(packages,key=lambda p:(p['name'],p['version'])):
        root=Path(package['manifest_path']).parent
        prefix=f"third-party/{package['name']}-{package['version']}"
        files=[p for p in root.rglob('*') if p.is_file() and not p.is_symlink() and p.name.lower().startswith(('license','copying','notice','copyright'))]
        for path in sorted(files):entries.append((prefix+'/'+str(path.relative_to(root)),path.read_bytes(),0o644))
        if package['name']=='rquickjs-core':
            entries.append((prefix+'/LICENSE',sibling.read_bytes(),0o644))
        if package['name']=='selectors':
            # Ship the unmodified covered source, including original copyright headers.
            for path in sorted(root.rglob('*')):
                if path.is_file() and not path.is_symlink():entries.append((prefix+'/source/'+str(path.relative_to(root)),path.read_bytes(),0o644))
        if not files and package['name'] not in ['selectors','rquickjs-core']:raise ValueError('Missing notices: '+package['name'])
        index.append({'name':package['name'],'version':package['version'],'license':package['license'],'source':package['source'],'notices':prefix})
    toolchain=Path(subprocess.check_output(['rustc','--print','sysroot'],text=True).strip())
    for name in ['COPYRIGHT.html','COPYRIGHT-library.html']:
        path=toolchain/'share/doc/rust'/name
        entries.append(('third-party/rust/'+name,path.read_bytes(),0o644))
    vendor=REPO/'crates/metis-engine/src/runtime/vendor'
    for package in json.loads((vendor/'SOURCES.json').read_text())['packages']:
        prefix=f"third-party/{package['name']}-{package['version']}"
        for name in ['LICENSE','provenance.json']:
            entries.append((prefix+'/'+name,(vendor/package['name']/name).read_bytes(),0o644))
        index.append({'name':package['name'],'version':package['version'],'license':package['license'],'source':package['url'],'notices':prefix})
    entries.append(('third-party/index.json',(json.dumps(index,indent=2)+'\n').encode(),0o644))
    return entries

def main():
    parser=argparse.ArgumentParser();parser.add_argument('--binary',type=Path,required=True);args=parser.parse_args()
    binary=args.binary.resolve();data=binary.read_bytes()
    if not data.startswith(b'\x7fELF'):raise ValueError('Expected a Linux ELF artifact')
    provenance=json.loads(binary.with_suffix('.build.json').read_text())
    if subprocess.check_output(['rustc','-Vv'],text=True).strip()!=provenance['rustc']:
        raise ValueError('Use the build toolchain when collecting Rust notices')
    binary_hash=hashlib.sha256(data).hexdigest()
    if provenance['binary_sha256']!=binary_hash or provenance['source_fingerprint_sha256']!=fingerprint():
        raise ValueError('Build provenance does not match binary/source; rebuild first')
    versions=set(re.findall(r'GLIBC_(\d+\.\d+(?:\.\d+)?)',subprocess.check_output(['readelf','--version-info',str(binary)],text=True)))
    if not versions or any(tuple(map(int,v.split('.')))>(2,36) for v in versions):raise ValueError('Binary exceeds glibc 2.36 baseline')
    if data[4]!=2 or int.from_bytes(data[18:20],'little')!=62:raise ValueError('Expected x86_64 ELF64')
    out=REPO/'dist';out.mkdir(exist_ok=True)
    if binary!=out/'metis':shutil.copy2(binary,out/'metis')
    version=tomllib.loads((REPO/'Cargo.toml').read_text())['package']['version']
    name=f'metis-{version}'
    build={'version':version,'target':'x86_64-unknown-linux-gnu','binary_sha256':binary_hash,'source_fingerprint_sha256':fingerprint(),'lockfile_sha256':hashlib.sha256((REPO/'Cargo.lock').read_bytes()).hexdigest(),'rustc':provenance['rustc'],'build_userspace':provenance['userspace'],'max_glibc_symbol':max(versions,key=lambda v:tuple(map(int,v.split('.')))),'runtime_baseline':'glibc >= 2.36; Bubblewrap; Linux user namespaces and seccomp'}
    build_data=(json.dumps(build,indent=2)+'\n').encode();(out/'build-info.json').write_bytes(build_data)
    binary_entries=[(f'{name}/metis',data,0o755),(f'{name}/build-info.json',build_data,0o644)]
    for path in ['LICENSE','README.md','SECURITY.md','docs/COMPATIBILITY.md','docs/RELEASE.md']:
        binary_entries.append((f'{name}/{path}',(REPO/path).read_bytes(),0o644))
    binary_entries.extend((name+'/'+path,data,mode) for path,data,mode in notices())
    archive(out/f'{name}-linux-x86_64.tar.gz',binary_entries)
    source_entries=[(name+'/'+str(path.relative_to(REPO)),path.read_bytes(),0o755 if os.access(path,os.X_OK) else 0o644) for path in source_files()]
    archive(out/f'{name}-source.tar.gz',source_entries)
    artifacts=[out/'metis',out/'build-info.json',out/f'{name}-linux-x86_64.tar.gz',out/f'{name}-source.tar.gz']
    (out/'SHA256SUMS').write_text(''.join(hashlib.sha256(p.read_bytes()).hexdigest()+'  '+p.name+'\n' for p in artifacts))
    print(json.dumps(build,indent=2))

if __name__=='__main__':main()
