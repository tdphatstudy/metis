"""Deterministic malformed-HTML/CSS corpus against the sandboxed actor protocol.
This is a bounded regression fuzz run, not a claim of exhaustive fuzz coverage.
"""
import json
import os
from pathlib import Path
import random
import select
import subprocess
import time
from startup import BINARY

def spawn():
    args=['bwrap','--unshare-all','--die-with-parent','--new-session','--clearenv','--ro-bind','/usr','/usr']
    for p in ['/lib','/lib64']:
        if Path(p).exists():args+=['--ro-bind',p,p]
    args+=['--proc','/proc','--dev','/dev','--tmpfs','/tmp','--ro-bind',str(BINARY.resolve()),'/metis','--','/metis','--worker']
    return subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)

def reply(process,timeout=6):
    end=time.monotonic()+timeout;data=b''
    while not data.endswith(b'\n'):
        if time.monotonic()>end:raise AssertionError('worker frame timeout')
        if select.select([process.stdout],[],[],.1)[0]:
            chunk=os.read(process.stdout.fileno(),1)
            if not chunk:raise AssertionError('worker exited: '+process.stderr.read(1000).decode(errors='replace'))
            data+=chunk
        assert len(data)<=8_000_000
    return json.loads(data)

def send(process,index,html,javascript=False):
    request={'version':1,'html':html,'width':10+index%111,'javascript':javascript,'resources':{},'base_url':'https://fixture.invalid/','csp':[]}
    process.stdin.write((json.dumps({'id':index,'payload':{'command':'render','request':request}})+'\n').encode());process.stdin.flush()
    result=reply(process);assert result['id']==index
    return result

randomizer=random.Random(20261114)
tokens=['text ','世界','e\u0301','👨‍👩‍👧‍👦','&amp;','&#27;','<!--','-->','<p>','</p>','<b>','</b>','<div>','</div>','<pre>','</pre>','\n\t','<table>','</table>','<tr>','</tr>','<td>','</td>',"<a href='/next'>",'</a>',"<span style='color:red; padding:1ch; width:10ch'>",'</span>',"<form action='/submit'>",'</form>',"<input name='test' value='x'>",'<style>p {color: #12ab34;}</style>','<br>']
tokens += ["<div style='border:1ch solid red;padding:1ch'>", "<span style='display:block;border:double blue'>", "<div style='border-width:120ch 0 2px;border-style:dotted dashed solid hidden;border-color:transparent red currentColor'>"]
process=spawn()
try:
    for index in range(1,301):
        html=''.join(randomizer.choice(tokens)for _ in range(randomizer.randrange(10,120)))
        result=send(process,index,html)
        assert result.get('error') is None,(index,html,result.get('error'))
        page=result['page'];assert page['version']==1 and len(page['lines'])<=30_000
        assert all(not any(ord(c)<32 or 127<=ord(c)<160 for c in line)for line in page['lines'])
    # A rejected document must not poison the next well-formed request.
    assert send(process,301,'<div>'*300+'deep')['error'] is not None
    assert send(process,302,'<p>Recovered after rejected input</p>')['page']['lines']==['Recovered after rejected input']
    alphabet='abcXYZ019_-.#[]:(),*+~>=|^$/'+chr(92)+' '+chr(34)+chr(39)+'\n\t日本語😀'+chr(27)
    selectors=[''.join(randomizer.choice(alphabet)for _ in range(randomizer.randrange(0,80)))for _ in range(300)]
    encoded=json.dumps(selectors).replace('<',r'\u003c')
    html='''<!doctype html><section><p class="a" data-key="text">Seeded selector fixture</p><a href="/next">link</a></section><p id="result">pending</p><script>
        for(const source of '''+encoded+'''){
            try{document.querySelectorAll(source);}catch(error){if(!(error instanceof DOMException) && !(error instanceof RangeError))throw error;}
        }
        document.getElementById('result').textContent='Selector corpus completed';</script>'''
    result=send(process,303,html,True)
    assert result.get('error')is None and result['page']['warnings']==[],result
    assert 'Selector corpus completed'in result['page']['lines']
    assert send(process,304,'<p>Recovered after selector corpus</p>')['page']['lines']==['Recovered after selector corpus']
finally:process.kill();process.wait(timeout=5)
# Framing is rejected before an unbounded line can be allocated or parsed.
process=spawn()
try:
    process.stdin.write(b'{"id":1');process.stdin.close()
    assert process.wait(timeout=5)!=0
finally:
    if process.poll()is None:process.kill();process.wait()
print('PASS: 300 seeded malformed HTML/CSS documents, 300 selector inputs in the sandboxed VM, limits, recovery and truncated framing')
