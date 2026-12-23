"""Poly Haven（CC0）から、岸に置く岩の立体スキャンを取得する。取得元は assets/LICENSES.md に記録。
使い方: python tools/fetch_scans.py のあと sh tools/blender/run.sh scans.py
元の立体は assets_src/scans/（リポジトリに入れない）に、絵は assets/textures/scan_*.jpg に置く。"""
import json, os, subprocess, urllib.request
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
UA = {"User-Agent": "texture-fetch/1.0"}
# 名前と、絵の細かさ。並びは crates/game/src/textures.rs の SCANS と同じ
SCANS = [("rock_face_01", 2048), ("rock_face_02", 2048), ("mountainside", 2048), ("namaqualand_cliff_02", 2048), ("boulder_01", 1024),
         ("namaqualand_boulder_03", 1024), ("namaqualand_boulder_04", 1024), ("namaqualand_boulder_06", 1024), ("rock_moss_set_01", 2048), ("rock_moss_set_02", 2048)]

def get(url): return urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=180).read()

def one(a):
    name, size = a; g = json.loads(get(f"https://api.polyhaven.com/files/{name}"))["gltf"]["2k"]["gltf"]
    out = os.path.join(ROOT, "assets_src", "scans", name); got = []
    for rel, url in {name + ".gltf": g["url"], **{k: v["url"] for k, v in g["include"].items()}}.items():
        dst = os.path.normpath(os.path.join(out, rel)); assert dst.startswith(out); os.makedirs(os.path.dirname(dst), exist_ok=True); got.append(dst)
        if not os.path.exists(dst): open(dst, "wb").write(get(url))
    for f in got:
        low = os.path.basename(f).lower()
        for key, short, q in (("_diff", "diff", 4), ("_nor_gl", "nor", 4), ("_arm", "arm", 6), ("_rough", "rough", 6)):
            if key in low and low.endswith((".jpg", ".png")):
                subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", f, "-vf", f"scale={size}:{size}:flags=lanczos", "-pix_fmt", "yuvj420p", "-q:v", str(q), os.path.join(ROOT, "assets", "textures", f"scan_{name}_{short}.jpg")], check=True)
    return name, [os.path.basename(f) for f in got]

if __name__ == "__main__":
    with ThreadPoolExecutor(5) as ex:
        for r in ex.map(one, SCANS): print(*r)
