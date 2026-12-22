"""Bevy の trace_chrome の記録から、処理ごとの1コマあたりの時間を出す。
使い方: python tools/trace.py 記録.json [後ろから何秒を見るか]"""
import json, sys, collections
raw = open(sys.argv[1], encoding="utf8").read().rstrip().rstrip(",")
if not raw.endswith("]"): raw += "]"
ev = json.loads(raw)
end = max(e.get("ts", 0) for e in ev); lo = end - float(sys.argv[2] if len(sys.argv) > 2 else 3) * 1e6
names = {e["tid"]: e["args"]["name"] for e in ev if e.get("ph") == "M" and e.get("name") == "thread_name"}
st = collections.defaultdict(list); tot = collections.defaultdict(lambda: [0.0, 0.0, 0]); frames = 0
for e in ev:
    ph = e.get("ph")
    if ph == "B": st[e["tid"]].append([e, 0.0])
    elif ph == "E" and st[e["tid"]]:
        b, child = st[e["tid"]].pop(); d = e["ts"] - b["ts"]
        if st[e["tid"]]: st[e["tid"]][-1][1] += d
        if b["ts"] < lo: continue
        n = b["name"]; a = b.get("args") or {}
        if "name" in a: n += " " + str(a["name"]).strip('"')
        t = tot[n]; t[0] += d; t[1] += d - child; t[2] += 1
        if b["name"] == "frame": frames += 1
frames = max(frames, 1); print("コマ数", frames)
for k in (0, 1):
    print("== 合計（子を含む）" if k == 0 else "== 自分だけ")
    for n, t in sorted(tot.items(), key=lambda x: -x[1][k])[:45]: print(f"{t[k]/1000/frames:7.2f} ms  {t[2]/frames:6.1f}回  {n[:130]}")
