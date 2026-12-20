"""Exercise Chrome native messaging without using a real profile or network."""
import base64
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
from urllib.parse import parse_qs, urlparse

repo = Path(__file__).resolve().parents[1]
manifest = json.loads((repo / "chrome/manifest.json").read_text())
digest = hashlib.sha256(base64.b64decode(manifest["key"])).hexdigest()[:32]
origin = "chrome-extension://" + "".join(chr(97 + int(i, 16)) for i in digest) + "/"
binary = repo / "dist/SerpVista.app/Contents/MacOS/SerpVista"


def send(proc, value):
    body = json.dumps(value).encode()
    proc.stdin.write(struct.pack("=I", len(body)) + body)
    proc.stdin.flush()


def read(proc):
    size, = struct.unpack("=I", proc.stdout.read(4))
    return json.loads(proc.stdout.read(size))


with tempfile.TemporaryDirectory() as home:
    state = Path(home) / "Library/Application Support/SerpVista/monitor.json"
    state.parent.mkdir(parents=True)
    query = dict(domain="target.example", term="paper & crafts", market="en-CA", city="", mobile=False)
    data = dict(tracks=[dict(query=query, last=0, error="")], history=[], interval=60,
                heartbeat=0, paused=True, login_required=False, blocked=None)
    # A previous WebKit login block must retry in Chrome without another login.
    state.write_text(json.dumps(dict(data,login_required=True,blocked=query,next_at=4102444800)))
    with subprocess.Popen([binary,origin],env=dict(os.environ,HOME=home),
                          stdin=subprocess.PIPE,stdout=subprocess.PIPE) as proc:
        send(proc,dict(action="install"))
        result=read(proc)
        assert not result["paused"] and not result["login"]
        assert proc.wait(timeout=5)==0
    for i in [-1, 0, 1, 2, 3, 3, 4, 5, 6, 7, 8, 9]:
        data["next_at"] = 0  # Synthetic clock for this temporary profile only.
        state.write_text(json.dumps(data))
        with subprocess.Popen([binary, origin], env=dict(os.environ, HOME=home),
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            action = "install" if i < 0 else "signed-in" if data["paused"] else "tick"
            send(proc, dict(action=action))
            if i >= 0:
                job = read(proc)
                args = parse_qs(urlparse(job["url"]).query)
                assert args["q"] == ["paper & crafts"] and args["gl"] == ["ca"]
                assert int(args.get("start", ["0"])[0]) == i*10
                if i == 3 and not data["paused"]:
                    send(proc, dict(status="login", url=job["url"]))
                else:
                    hits = [dict(link=f"https://other.example/{n}",title=str(n))
                            for n in range(i*10, i*10+10)]
                    if i == 9:
                        hits[-1]["link"] = "https://target.example/"
                    send(proc,dict(url=job["url"],status="ok",page=dict(hits=hits,next=(i+1)*10)))
            result = read(proc)
            assert result["type"] == "done"
            assert proc.wait(timeout=5) == 0
            data = json.loads(state.read_text())
            if i == 3 and data["paused"]:
                assert result["login"] and result["count"] == 30
            if i == -1:
                assert data["chrome"] and result["paused"] and not result["login"]
                data["paused"]=False
    assert data["chrome_returned"] > 0
    assert len(data["history"]) == 1
    assert len(data["history"][0]["hits"]) == 100
    assert data["history"][0]["hits"][99]["link"] == "https://target.example/"
    print("Chrome native host OK: install, sign-in, page four pause, resume, rank 100")

    import time
    data.update(fast_until=int(time.time())+60,next_at=0)
    data['tracks'][0]['last']=0
    state.write_text(json.dumps(data))
    with subprocess.Popen([binary,origin],env=dict(os.environ,HOME=home),
                          stdin=subprocess.PIPE,stdout=subprocess.PIPE) as proc:
        send(proc,dict(action='tick'))
        first=read(proc)
        start=time.monotonic()
        send(proc,dict(url=first['url'],status='ok',page=dict(hits=[dict(link='https://other.example/',title='Example')],next=10)))
        second=read(proc)
        seconds=time.monotonic()-start
        assert 'start=10' in second['url'] and 4.9<=seconds<7,seconds
        send(proc,dict(url=second['url'],status='verify'))
        result=read(proc)
        assert result['paused'] and result['blocked'] and result['count']==1
        assert proc.wait(timeout=5)==0
        print(f'Fast mode: {seconds:.2f}s between jobs, paused on verification')

    # Keep the actual future cooldown from the challenge. No clock override.
    checkpoint=json.loads(state.read_text())
    assert checkpoint['next_at']>time.time()+290
    assert checkpoint['verification_level']==1 and checkpoint['clean_pages']==0
    with subprocess.Popen([binary,origin],env=dict(os.environ,HOME=home),
                          stdin=subprocess.PIPE,stdout=subprocess.PIPE) as proc:
        start=time.monotonic()
        send(proc,dict(action='resume'))
        retry=read(proc)
        elapsed=time.monotonic()-start
        assert retry['type']=='search' and retry['url']==second['url'] and elapsed<3
        send(proc,dict(url=retry['url'],status='ok',page=dict(hits=[dict(link='https://target.example/',title='Target')],next=20)))
        assert read(proc)['type']=='done' and proc.wait(timeout=5)==0
        saved=json.loads(state.read_text())
        assert not saved['paused'] and not saved['blocked'] and not saved['progress']
        assert saved['last_recovery']>=checkpoint['last_verification']
        assert saved['next_at']-saved['started']==30
        assert [h['title'] for h in saved['history'][-1]['hits']]==['Example','Target']
        print(f'Chrome resume: same page after {elapsed:.3f}s, prior results retained')
