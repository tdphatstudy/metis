#!/usr/bin/env python3
"""Build a no-GUI Debian serial-console VM with exactly 1024 MiB guest RAM.
Prerequisites are the isolated Debian packages described in linux_validation.py.
The root disk is disposable; the release binary lives on a separate read-only disk.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import runpy
import subprocess
from linux_validation import CACHE,REPO,command

INIT=r'''#!/bin/busybox sh
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
/bin/busybox mkdir -p /tmp/busybox-bin
/bin/busybox --install -s /tmp/busybox-bin
export PATH=/tmp/busybox-bin:$PATH
mount -t proc proc /proc 2>/dev/null || true
mount -t sysfs sysfs /sys 2>/dev/null || true
mount -t devtmpfs devtmpfs /dev 2>/dev/null || true
mkdir -p /dev/pts
mount -t devpts devpts /dev/pts 2>/dev/null || true
exec </dev/ttyS0 >/dev/ttyS0 2>&1
stty rows 30 cols 110
mount -o ro /dev/vdb /app || { echo METIS_VM_DISK_FAILED; poweroff -f; }
ip link set lo up
mkdir -p /data /data-config
chown 1000:1000 /data /data-config
MEMTOTAL=$(awk '/^MemTotal:/{print $2}' /proc/meminfo)
echo "METIS_VM_MEMTOTAL_KIB=$MEMTOTAL"
httpd -p 127.0.0.1:8080 -h /app/fixture
HOME=/data XDG_DATA_HOME=/data XDG_CONFIG_HOME=/data-config TERM=linux /usr/bin/setpriv --reuid 1000 --regid 1000 --clear-groups /app/metis </dev/ttyS0 >/dev/ttyS0 2>&1 &
APP_PID=$!
collect() {
    printf '%s ' "$1"
    for task in /proc/"$1"/task/*/children; do
        [ -r "$task" ] || continue
        for child in $(cat "$task" 2>/dev/null); do collect "$child"; done
    done
}
(
    peak=0
    workers=0
    while kill -0 "$APP_PID" 2>/dev/null; do
        files=""
        count=0
        for pid in $(collect "$APP_PID"); do
            [ -r /proc/"$pid"/status ] && files="$files /proc/$pid/status"
            [ "$(cat /proc/"$pid"/comm 2>/dev/null)" = metis ] && count=$((count+1))
        done
        rss=$(awk '/^VmRSS:/{sum+=$2} END{print sum+0}' $files 2>/dev/null)
        [ "$rss" -gt "$peak" ] && peak=$rss
        [ "$count" -gt "$workers" ] && workers=$count
        printf '%s %s\n' "$peak" "$workers" >/tmp/metis-rss
        usleep 100000
    done
) &
MONITOR=$!
wait "$APP_PID"
STATUS=$?
kill "$MONITOR" 2>/dev/null
set -- $(cat /tmp/metis-rss)
echo "METIS_VM_PEAK_RSS_KIB=$1 METIS_VM_MAX_METIS_PROCESSES=$2 METIS_VM_EXIT=$STATUS"
sync
poweroff -f
'''

def build(data_only=False):
    root=CACHE/'debian/root'
    if not data_only:
        init=root/'init-metis-console';init.write_text(INIT);init.chmod(0o755)
        image=REPO/'.validation-cache/console-root.img'
        with image.open('wb') as f:f.truncate(3*1024**3)
        subprocess.run(['mkfs.ext4','-q','-F','-d',str(root),str(image)],check=True)
    stage=REPO/'.validation-cache/console-data';stage.mkdir(exist_ok=True)
    shutil.copy2(REPO/'dist/metis',stage/'metis')
    fixture=stage/'fixture';fixture.mkdir(exist_ok=True)
    pages=runpy.run_path(str(REPO/'tests/memory_fixtures.py'))['PAGES']
    for index,page in enumerate(pages):
        fixture.joinpath(f'{index}.html').write_text(f"<h1>Memory fixture {index}</h1><p id='ready'>Waiting for JavaScript</p>"+page+"<script>setTimeout(()=>document.getElementById('ready').textContent='VM JavaScript ready',50);</script>")
    data=REPO/'.validation-cache/console-data.img'
    with data.open('wb') as f:f.truncate(64*1024**2)
    subprocess.run(['mkfs.ext4','-q','-F','-d',str(stage),str(data)],check=True)
    kernels=sorted((root/'boot').glob('vmlinuz-*'))
    if not kernels:raise RuntimeError('Install the isolated VM prerequisites first')
    version=kernels[-1].name.removeprefix('vmlinuz-')
    metadata={'kernel':version,'ram_mib':1024,'binary_sha256':hashlib.sha256((REPO/'dist/metis').read_bytes()).hexdigest()}
    (REPO/'.validation-cache/console.json').write_text(json.dumps(metadata,indent=2)+'\n')
    print(json.dumps(metadata),flush=True)

def run():
    data=json.loads((REPO/'.validation-cache/console.json').read_text())
    kernel='/boot/vmlinuz-'+data['kernel'];initrd='/boot/initrd.img-'+data['kernel']
    qemu=['/usr/bin/qemu-system-x86_64','-machine','accel=tcg','-m','1024','-smp','2','-display','none','-monitor','none','-chardev','stdio,id=console,signal=off','-serial','chardev:console','-no-reboot','-nic','none','-kernel',kernel,'-initrd',initrd,'-append','root=/dev/vda rootfstype=ext4 rootwait rw console=ttyS0,115200 init=/init-metis-console noresume quiet loglevel=3','-drive','file=/app/.validation-cache/console-root.img,format=raw,if=virtio,snapshot=on','-drive','file=/app/.validation-cache/console-data.img,format=raw,if=virtio,readonly=on']
    os.execvp('bwrap',command('debian',qemu))
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('action',choices=['build','refresh','run']);args=p.parse_args()
    run() if args.action=='run' else build(data_only=args.action=='refresh')
