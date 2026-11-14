"""Process-tree RSS including children created by non-leader threads."""
import pathlib

def processes(root):
    pending=[root];result=[];seen=set()
    while pending:
        pid=pending.pop()
        if pid in seen:continue
        seen.add(pid);result.append(pid)
        try:
            # Child ownership belongs to the creating thread, not necessarily
            # the process leader; the loader spawns workers from its own thread.
            for task in pathlib.Path(f'/proc/{pid}/task').iterdir():
                try:pending.extend(map(int,(task/'children').read_text().split()))
                except (OSError,ValueError):pass
        except OSError:pass
    return result

def rss(root):
    total=workers=0
    for pid in processes(root):
        try:
            fields=pathlib.Path(f'/proc/{pid}/status').read_text().splitlines()
            total+=next((int(line.split()[1])for line in fields if line.startswith('VmRSS:')),0)
            cmd=pathlib.Path(f'/proc/{pid}/cmdline').read_bytes().split(b'\0')
            comm=pathlib.Path(f'/proc/{pid}/comm').read_text().strip()
            workers+=int(comm=='metis' and b'--worker' in cmd)
        except (OSError,ValueError):pass
    return total,workers
