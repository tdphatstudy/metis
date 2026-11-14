"""Exercise real tmux and an authenticated loopback SSH session, not TERM aliases."""
import datetime
import importlib.util
import json
import os
from pathlib import Path
import shlex
import socket
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
import startup

REPO=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('linux_validation',REPO/'scripts/linux_validation.py');linux=importlib.util.module_from_spec(spec);spec.loader.exec_module(linux)
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        body=b"<h1>Transport fixture</h1><p id='count'>Counter 0</p><a id='link' href='/not-followed'>Increment</a><script>let count=0;document.getElementById('link').addEventListener('click',e=>{e.preventDefault();document.getElementById('count').textContent='Counter '+(++count);});</script>"
        self.send_response(200);self.send_header('Content-Type','text/html');self.end_headers();self.wfile.write(body)
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()

def tmux_test(data):
    sock=str(data/'tmux.sock')
    command=shlex.join(['env',f'XDG_DATA_HOME={data}/profiles',f'XDG_CONFIG_HOME={data}/config','TERM=tmux-256color',str(REPO/'dist/metis')])
    prefix=['tmux','-S',sock]
    def capture():return subprocess.check_output(prefix+['capture-pane','-p','-t','browser'],text=True)
    def wait(text):
        end=time.monotonic()+15
        while text not in capture():
            if time.monotonic()>end:raise AssertionError(capture())
            time.sleep(.05)
    def send(keys,literal=False):subprocess.run(prefix+['send-keys','-t','browser']+(['-l']if literal else[])+keys,check=True)
    try:
        subprocess.run(prefix+['new-session','-d','-x','110','-y','30','-s','browser',command],check=True)
        wait('Create profile');send(['tmux'],True);send(['Enter']);wait('Welcome to Metis')
        send([f'http://127.0.0.1:{server.server_port}/'],True);send(['Enter']);wait('Transport fixture')
        send(['Enter']);wait('Counter 1')
        send(['C-t']);wait('Welcome to Metis')
        send(['C-w']);wait('Counter 1')
        send(['q'])
        end=time.monotonic()+5
        while subprocess.run(prefix+['has-session','-t','browser'],capture_output=True).returncode==0:
            if time.monotonic()>end:raise AssertionError('tmux browser did not exit')
            time.sleep(.05)
    finally:subprocess.run(prefix+['kill-server'],capture_output=True)

def ssh_test(data):
    root=linux.CACHE/'debian/root'
    for file,entry in [('passwd','metis:x:1000:1000:Metis validation:/home/metis:/bin/sh'),('group','metis:x:1000:'),('shadow','metis:NP:20000:0:99999:7:::')]:
        path=root/'etc'/file;text=path.read_text()
        if not any(line.startswith('metis:')for line in text.splitlines()):path.write_text(text.rstrip()+'\n'+entry+'\n')
    group=root/'etc/group';rows=[]
    for row in group.read_text().splitlines():
        fields=row.split(':')
        if fields[0]=='tty':fields[2]='1000';row=':'.join(fields)
        rows.append(row)
    group.write_text('\n'.join(rows)+'\n')
    (root/'home/metis').mkdir(parents=True,exist_ok=True)
    (root/'run/sshd').mkdir(parents=True,exist_ok=True)
    for name in ['host','client']:
        subprocess.run(['ssh-keygen','-q','-t','ed25519','-N','','-f',str(data/name)],check=True)
    data.joinpath('authorized_keys').write_text(data.joinpath('client.pub').read_text());data.joinpath('authorized_keys').chmod(0o600)
    with socket.socket() as sock:sock.bind(('127.0.0.1',0));port=sock.getsockname()[1]
    fields=data.joinpath('host.pub').read_text().split()
    data.joinpath('known_hosts').write_text(f'[127.0.0.1]:{port} {fields[0]} {fields[1]}\n')
    config=data/'sshd_config'
    config.write_text(f'Port {port}\nListenAddress 127.0.0.1\nHostKey {data}/host\nAuthorizedKeysFile {data}/authorized_keys\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\nStrictModes yes\nPidFile {data}/sshd.pid\nLogLevel DEBUG1\nPrintMotd no\nPrintLastLog no\nAllowUsers metis\n')
    previous=os.environ.get('XDG_DATA_HOME');os.environ['XDG_DATA_HOME']=str(data)
    try:args=linux.command('debian',['/usr/sbin/sshd','-D','-e','-f',str(config)])
    finally:
        if previous is None:os.environ.pop('XDG_DATA_HOME',None)
        else:os.environ['XDG_DATA_HOME']=previous
    log=(data/'sshd.log').open('w+')
    daemon=subprocess.Popen(args,stdout=log,stderr=log)
    try:
        end=time.monotonic()+10
        while True:
            if daemon.poll()is not None:log.seek(0);raise AssertionError(log.read())
            try:
                with socket.create_connection(('127.0.0.1',port),timeout=.2):break
            except OSError:
                if time.monotonic()>end:raise AssertionError('SSH listener timeout')
                time.sleep(.05)
        wrapper=data/'ssh-browser'
        ssh=['/usr/bin/ssh','-F','/dev/null','-tt','-p',str(port),'-i',str(data/'client'),'-o','BatchMode=yes','-o','IdentitiesOnly=yes','-o','StrictHostKeyChecking=yes','-o',f'UserKnownHostsFile={data}/known_hosts','metis@127.0.0.1']
        wrapper.write_text('#!'+sys.executable+'\nimport os,shlex,sys\nremote=shlex.join(["env","XDG_DATA_HOME="+os.environ["XDG_DATA_HOME"],"XDG_CONFIG_HOME="+os.environ["XDG_CONFIG_HOME"],"/app/dist/metis"]+sys.argv[1:])\nos.execv("/usr/bin/ssh",'+repr(ssh)+'+[remote])\n');wrapper.chmod(0o755)
        original=startup.BINARY;startup.BINARY=wrapper
        profiles=data/'profiles';profiles.mkdir()
        session=startup.Session(str(profiles))
        try:
            session.wait_for('Create profile');session.send(b'ssh\r');session.wait_for('Welcome to Metis')
            session.send(f'http://127.0.0.1:{server.server_port}/\r'.encode());session.wait_for('Transport fixture')
            session.send(b'\r');session.wait_for('Counter 1')
            session.send(b'\x14');session.wait_for('Welcome to Metis')
            session.send(b'\x17');session.wait_for('Counter 1')
            session.send(b'q');assert session.process.wait(timeout=5)==0
        finally:session.close();startup.BINARY=original
    except BaseException:
        log.flush();log.seek(0);print(log.read()[-5000:],file=sys.stderr);raise
    finally:daemon.terminate();daemon.wait(timeout=5);log.close()

try:
    with tempfile.TemporaryDirectory(prefix='metis-tmux-')as temp:tmux_test(Path(temp))
    print('PASS: real tmux session, profile, page, live click and tabs',flush=True)
    with tempfile.TemporaryDirectory(prefix='metis-ssh-')as temp:ssh_test(Path(temp))
    print('PASS: public-key authenticated loopback SSH PTY, profile, page, live click and tabs',flush=True)
    report={'timestamp_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'tmux':True,'ssh':True,'scope':'local tmux server and loopback SSH to Debian userspace','binary_sha256':__import__('hashlib').sha256((REPO/'dist/metis').read_bytes()).hexdigest()}
    (REPO/'.validation-cache/reports/transports.json').write_text(json.dumps(report,indent=2)+'\n')
finally:server.shutdown();server.server_close()
