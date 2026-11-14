"""Actual serial-console + 1024 MiB guest acceptance, not TERM emulation."""
import datetime
import json
import pathlib
import re
import sys
import tempfile
import startup
repo=pathlib.Path(__file__).resolve().parents[1]
wrapper=repo/'.validation-cache/run-console-vm'
wrapper.write_text('#!'+sys.executable+'\nimport os,sys\nos.execv('+repr(sys.executable)+',['+repr(sys.executable)+','+repr(str(repo/'scripts/console_vm.py'))+',"run"])\n')
wrapper.chmod(0o755);startup.BINARY=wrapper
with tempfile.TemporaryDirectory(prefix='metis-console-driver-') as data:
    session=startup.Session(data,term='linux')
    try:
        session.wait_for('Create profile',timeout=180)
        session.send(b'console\r');session.wait_for('Welcome to Metis',timeout=30)
        for index in range(5):
            if index:session.send(b'\x14')
            address=f'http://127.0.0.1:8080/{index}.html'
            session.send((address+'\r').encode());session.wait_loaded(address,timeout=60)
            session.wait_for('VM JavaScript ready',timeout=30)
        for round in range(25):
            address=f'http://127.0.0.1:8080/{round%5}.html?round={round}'
            session.send(('\x0c'+address+'\r').encode());session.wait_loaded(address,timeout=60)
            session.wait_for('VM JavaScript ready',timeout=30)
        session.send(b'q')
        session.wait_until(lambda:b'METIS_VM_EXIT=0' in session.screen_bytes,timeout=60,label='guest clean exit')
        assert session.process.wait(timeout=30)==0
        text=session.screen_bytes.decode(errors='replace')
        total=int(re.search(r'METIS_VM_MEMTOTAL_KIB=(\d+)',text).group(1))
        peak=int(re.search(r'METIS_VM_PEAK_RSS_KIB=(\d+)',text).group(1))
        processes=int(re.search(r'METIS_VM_MAX_METIS_PROCESSES=(\d+)',text).group(1))
        assert 850_000<total<=1024*1024,total
        assert 0<peak<=250*1024,peak
        assert processes==2,processes
        report={**json.loads((repo/'.validation-cache/console.json').read_text()),'timestamp_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'console':'ttyS0','acceleration':'TCG','tabs':5,'navigation_rounds':25,'guest_memtotal_kib':total,'peak_total_browser_rss_kib':peak,'max_live_workers':processes-1,'exit_status':0}
        (repo/'.validation-cache/reports/console-vm.json').write_text(json.dumps(report,indent=2)+'\n')
        print(json.dumps(report,indent=2))
    finally:session.close()
