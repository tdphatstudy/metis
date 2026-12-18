#!/usr/bin/env python3
"""Pull verified OCI layers and validate Linux userspaces with rootless Bubblewrap.
No Docker daemon, host-root package install, or privileged container is required.
"""
import argparse
import base64
import email.utils
import re
import sys
import tempfile
import time
import hashlib
import json
import os
from pathlib import Path,PurePosixPath
import shutil
import subprocess
import tarfile
import urllib.request
import urllib.parse
import urllib.error

REPO=Path(__file__).resolve().parents[1]
CACHE=Path(os.environ.get('METIS_LINUX_CACHE',str(REPO/'.validation-cache/linux')))
PINS=Path(__file__).with_name('linux-images.json')
IMAGES={'debian':'library/debian:bookworm-slim','ubuntu':'library/ubuntu:24.04','fedora':'library/fedora:latest','arch':'library/archlinux:base'}
ACCEPT=', '.join(['application/vnd.oci.image.index.v1+json','application/vnd.docker.distribution.manifest.list.v2+json','application/vnd.oci.image.manifest.v1+json','application/vnd.docker.distribution.manifest.v2+json'])
class RegistryRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,req,fp,code,msg,headers,newurl):
        before=urllib.parse.urlsplit(req.full_url);after=urllib.parse.urlsplit(newurl)
        if before.scheme=='https' and after.scheme!='https':
            raise urllib.error.HTTPError(req.full_url,code,'HTTPS redirect downgrade refused',headers,fp)
        redirected=super().redirect_request(req,fp,code,msg,headers,newurl)
        if redirected is not None and (before.scheme,before.netloc.lower())!=(after.scheme,after.netloc.lower()):
            for name,_ in redirected.header_items():
                if name.lower() in ['authorization','proxy-authorization','cookie']:redirected.remove_header(name)
        return redirected

def get(url,headers=None):
    request=urllib.request.Request(url,headers={'User-Agent':'metis-validation/0.1','Cache-Control':'no-cache',**(headers or {})})
    opener = urllib.request.build_opener(RegistryRedirect())
    for attempt in range(5):
        try:
            return opener.open(request, timeout=60)
        except urllib.error.HTTPError as error:
            if attempt == 4 or error.code not in (408, 429, 500, 502, 503, 504):
                raise
            delay = 2 ** (attempt + 1)
            retry = error.headers.get('Retry-After', '')
            if retry.isdigit():
                delay = int(retry)
            elif retry:
                try:
                    delay = max(0, email.utils.parsedate_to_datetime(retry).timestamp() - time.time())
                except (TypeError, ValueError, OverflowError):
                    pass
            if delay > 120:
                raise
            error.close()
            print(f'Registry returned HTTP {error.code}, retrying in {delay:.1f}s', file=sys.stderr)
        except (urllib.error.URLError, TimeoutError):
            if attempt == 4:
                raise
            delay = 2 ** (attempt + 1)
        time.sleep(delay)

def remove(path):
    if path.is_symlink() or path.is_file():path.unlink()
    elif path.exists():shutil.rmtree(path)

def extract_layer(archive,root):
    root=root.resolve()
    def safe(name):
        parts=PurePosixPath(name).parts
        if name.startswith('/') or '..' in parts:raise ValueError('Unsafe OCI member path')
        path=root.joinpath(*parts)
        if path==root:return path
        if not path.parent.resolve().is_relative_to(root):raise ValueError('Unsafe OCI parent symlink')
        return path
    with tarfile.open(archive,'r:*') as tar:
        members=tar.getmembers()
        # Apply whiteouts before upper-layer members, independent of tar order.
        for member in members:
            path=safe(member.name)
            if path.name=='.wh..wh..opq':
                if path.parent.is_dir():
                    for child in path.parent.iterdir():remove(child)
            elif path.name.startswith('.wh.'):remove(path.parent/path.name[4:])
        hardlinks=[]
        for member in members:
            path=safe(member.name)
            if path.name.startswith('.wh.'):continue
            if path==root:continue
            path.parent.mkdir(parents=True,exist_ok=True)
            if member.isdir():
                if path.is_symlink() or path.is_file():remove(path)
                path.mkdir(exist_ok=True);path.chmod(member.mode & 0o777 | 0o700)
            elif member.issym():
                target=member.linkname
                if target.startswith('/'):target=os.path.relpath(root/target.lstrip('/'),path.parent)
                if not (path.parent/target).resolve().is_relative_to(root):raise ValueError('Escaping OCI symlink')
                remove(path);path.symlink_to(target)
            elif member.islnk():hardlinks.append((path,safe(member.linkname)))
            elif member.isfile():
                remove(path)
                with tar.extractfile(member) as source,path.open('wb') as dest:shutil.copyfileobj(source,dest)
                path.chmod(member.mode & 0o777)
            # Device nodes belong to the new /dev supplied by Bubblewrap.
        for path,target in hardlinks:
            remove(path);os.link(target,path)

def registry_headers(repository):
    headers = {}
    user, password = os.environ.get('METIS_REGISTRY_USER'), os.environ.get('METIS_REGISTRY_TOKEN')
    if user and password:
        encoded = base64.b64encode(f'{user}:{password}'.encode()).decode('ascii')
        headers['Authorization'] = 'Basic ' + encoded
    url = 'https://auth.docker.io/token?service=registry.docker.io&scope=repository:' + repository + ':pull'
    with get(url, headers) as response:
        token = json.load(response)['token']
    return {'Authorization': 'Bearer ' + token, 'Accept': ACCEPT}


def resolve(name):
    """Refresh an image pin explicitly. Ordinary pulls need only the layer digests."""
    reference = IMAGES[name]
    repository, tag = reference.rsplit(':', 1)
    headers = registry_headers(repository)

    def manifest(reference):
        with get(f'https://registry-1.docker.io/v2/{repository}/manifests/{reference}', headers) as response:
            raw = response.read()
        digest = 'sha256:' + hashlib.sha256(raw).hexdigest()
        if reference.startswith('sha256:') and digest != reference:
            raise ValueError('OCI manifest digest mismatch')
        return json.loads(raw), digest

    index, index_digest = manifest(tag)
    if 'manifests' in index:
        platform = next(m for m in index['manifests']
                        if m.get('platform', {}).get('architecture') == 'amd64'
                        and m.get('platform', {}).get('os') == 'linux')
        image, digest = manifest(platform['digest'])
    else:
        image, digest = index, index_digest
    return {'reference': reference, 'index_digest': index_digest, 'manifest_digest': digest,
            'layers': [layer['digest'] for layer in image['layers']]}


def pin(name):
    metadata = json.loads(PINS.read_text())[name]
    if metadata['reference'] != IMAGES[name] or not metadata['layers']:
        raise ValueError(f'Invalid pinned image for {name}')
    for digest in [metadata['manifest_digest'], metadata['index_digest'], *metadata['layers']]:
        if not re.fullmatch('sha256:[0-9a-f]{64}', digest):
            raise ValueError('Invalid digest in image pin')
    return metadata


def layer_files(name, metadata):
    repository = IMAGES[name].rsplit(':', 1)[0]
    blobs = CACHE / 'blobs'
    blobs.mkdir(parents=True, exist_ok=True)
    headers = None
    for expected in metadata['layers']:
        hex_digest = expected.split(':')[1]
        archive = blobs / hex_digest
        if archive.is_symlink():
            raise ValueError('Refusing symlink in layer cache')
        if archive.exists():
            with archive.open('rb') as source:
                digest = hashlib.file_digest(source, 'sha256').hexdigest()
            if digest != hex_digest:
                raise ValueError('Cached layer digest mismatch')
        else:
            if headers is None:
                headers = registry_headers(repository)
            print(f'{name}: downloading {expected}', flush=True)
            with tempfile.TemporaryDirectory(dir=blobs) as directory:
                temporary = Path(directory) / 'layer'
                hasher = hashlib.sha256()
                url = f'https://registry-1.docker.io/v2/{repository}/blobs/{expected}'
                with get(url, headers) as source, temporary.open('wb') as dest:
                    while chunk := source.read(1024 * 1024):
                        hasher.update(chunk)
                        dest.write(chunk)
                if hasher.hexdigest() != hex_digest:
                    raise ValueError('OCI layer digest mismatch')
                temporary.replace(archive)
        yield archive


def pull(name):
    root = CACHE / name / 'root'
    record = CACHE / name / 'image.json'
    metadata = pin(name)
    if record.exists() and root.is_dir():
        existing = json.loads(record.read_text())
        if existing != metadata:
            print(f'{name}: using previously prepared image {existing["manifest_digest"]}. '
                  'Set METIS_LINUX_CACHE to a fresh directory to use the current pin.', file=sys.stderr)
        return existing
    archives = list(layer_files(name, metadata))
    remove(root)
    root.mkdir(parents=True)
    for archive in archives:
        extract_layer(archive, root)
    (root/'etc').mkdir(exist_ok=True)
    remove(root/'etc/resolv.conf');shutil.copyfile('/etc/resolv.conf',root/'etc/resolv.conf')
    (root/'etc/hosts').write_text('127.0.0.1 localhost\n::1 localhost\n')
    for path in ['dev','proc','tmp','app','toolchain','cargo','buildtarget']: (root/path).mkdir(exist_ok=True)
    record.write_text(json.dumps(metadata,indent=2)+'\n')
    return metadata

def command(name,args,build=False,root_user=False):
    root=CACHE/name/'root'
    if not root.is_dir():raise RuntimeError('Pull the image first')
    flags=['bwrap','--unshare-all','--share-net','--uid','0' if root_user else '1000','--gid','0' if root_user else '1000','--die-with-parent','--bind',str(root),'/', '--dev','/dev','--proc','/proc','--tmpfs','/tmp','--ro-bind',str(REPO),'/app','--chdir','/app','--clearenv','--setenv','PATH','/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin','--setenv','HOME','/root','--setenv','LANG','C.UTF-8','--setenv','TERM',os.environ.get('TERM','xterm-256color')]
    for variable in ['HTTP_PROXY','HTTPS_PROXY','ALL_PROXY','NO_PROXY','http_proxy','https_proxy','all_proxy','no_proxy','NO_COLOR','COLORTERM']:
        if variable in os.environ:flags+=['--setenv',variable,os.environ[variable]]
    if os.environ.get('XDG_DATA_HOME'):
        data=Path(os.environ['XDG_DATA_HOME']).resolve()
        if not data.is_dir():raise ValueError('Test data directory must exist')
        flags+=['--bind',str(data),str(data),'--setenv','XDG_DATA_HOME',str(data),'--setenv','XDG_CONFIG_HOME',os.environ.get('XDG_CONFIG_HOME',str(data/'config'))]
    if os.environ.get('METIS_VIDEO_RUNTIME'):
        runtime=Path(os.environ['METIS_VIDEO_RUNTIME']).resolve()
        if runtime!=Path('/'):
            if not runtime.is_dir():raise ValueError('Video runtime must exist')
            flags+=['--ro-bind',str(runtime),str(runtime)]
        flags+=['--setenv','METIS_VIDEO_RUNTIME',str(runtime)]
    if not build and 'METIS_TEST_INNER_PATH' in os.environ:
        flags+=['--setenv','PATH',os.environ['METIS_TEST_INNER_PATH']]
    if build:
        # The pinned toolchain from rust-toolchain.toml, not whatever `stable` is today.
        toolchain=Path(subprocess.check_output(['rustc','--print','sysroot'],cwd=REPO,text=True).strip())
        cargo=CACHE/name/'cargo';cargo.mkdir(exist_ok=True)
        target=CACHE/name/'target';target.mkdir(exist_ok=True)
        flags+=['--ro-bind',str(toolchain),'/toolchain','--bind',str(cargo),'/cargo','--ro-bind',str(Path.home()/'.cargo/registry'),'/cargo/registry','--bind',str(target),'/buildtarget','--setenv','CARGO_HOME','/cargo','--setenv','CARGO_TARGET_DIR','/buildtarget','--setenv','CARGO_BUILD_JOBS','2','--setenv','RUSTC','/toolchain/bin/rustc','--setenv','PATH','/toolchain/bin:/usr/bin:/bin']
    return flags+['--']+args

def prepare(name):
    pull(name)
    marker=CACHE/name/'prepared-media-v1'
    if marker.exists() and (CACHE/name/'root/usr/bin/python3').is_file():return
    if name in ('debian','ubuntu'):
        packages='bubblewrap ca-certificates python3 ffmpeg'
        if name=='debian':packages+=' build-essential pkg-config'
        script=f'export DEBIAN_FRONTEND=noninteractive; install -d -m 2775 /usr/local/share/fonts; apt-get update -o APT::Sandbox::User=root && apt-get install -y --no-install-recommends -o APT::Sandbox::User=root {packages}'
    elif name=='fedora':
        # Single-ID user namespaces cannot assign service users or file capabilities.
        # Emulate package ownership while retaining stock payloads and all scriptlets;
        # these userspace checks do not certify system-service startup/ownership.
        script='chmod u+rw /etc/shadow /etc/gshadow && dnf --setopt=install_weak_deps=False install -y fakeroot && fakeroot dnf --setopt=install_weak_deps=False install -y bubblewrap ca-certificates python3 ffmpeg-free && dnf check'
    else:script="sed -i '/^DownloadUser/s/^/#/' /etc/pacman.conf && pacman -Syu --noconfirm bubblewrap ca-certificates python ffmpeg"
    subprocess.run(command(name,['/bin/sh','-c',script],root_user=True),check=True)
    marker.write_text('prepared\n')

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action',choices=['resolve','pull','prepare','build','run'])
    parser.add_argument('image',choices=list(IMAGES))
    parser.add_argument('arguments',nargs=argparse.REMAINDER)
    args=parser.parse_args()
    if args.action=='resolve':print(json.dumps(resolve(args.image),indent=2));return
    if args.action=='pull':print(json.dumps(pull(args.image),indent=2));return
    if args.action=='prepare':prepare(args.image);return
    if args.action=='build':
        from package import fingerprint
        prepare(args.image)
        source_hash=fingerprint()
        subprocess.run(command(args.image,['/toolchain/bin/cargo','build','--release','--locked','--offline'],build=True),check=True)
        if fingerprint()!=source_hash:raise RuntimeError('Source changed during build; rebuild before packaging')
        binary=CACHE/args.image/'target/release/metis'
        record={'source_fingerprint_sha256':source_hash,'binary_sha256':hashlib.sha256(binary.read_bytes()).hexdigest(),'userspace':json.loads((CACHE/args.image/'image.json').read_text()),'rustc':subprocess.check_output(command(args.image,['/toolchain/bin/rustc','-Vv'],build=True),text=True).strip()}
        binary.with_suffix('.build.json').write_text(json.dumps(record,indent=2)+'\n')
        return
    arguments=args.arguments
    if arguments[:1]==['--']:arguments=arguments[1:]
    if not arguments:parser.error('run requires a command')
    os.execvp('bwrap',command(args.image,arguments))
if __name__=='__main__':main()
