"""開いている Blender（MCP アドオン、localhost:9876）でスクリプトを実行する。
使い方: python tools/blender/send.py tools/blender/machines.py [引数...]"""
import json, os, socket, sys
path = os.path.abspath(sys.argv[1]).replace("\\", "/")
code = f"import sys\nARGS={sys.argv[2:]!r}\nexec(compile(open({path!r},encoding='utf8').read(),{path!r},'exec'),{{'ARGS':ARGS,'__file__':{path!r},'__name__':'__main__'}})"
s = socket.create_connection(("localhost", 9876), timeout=10)
s.settimeout(600)
s.sendall(json.dumps({"type": "execute_code", "params": {"code": code}}).encode())
buf = b""
while True:
    d = s.recv(65536)
    if not d: break
    buf += d
    try:
        r = json.loads(buf); break
    except ValueError: continue
print(r.get("status"), (r.get("result") or {}).get("result", "") if isinstance(r.get("result"), dict) else r.get("result"), r.get("message", ""))
sys.exit(r.get("status") != "success")
