"""Poly Haven（CC0）から素材を取得する。取得元は assets/LICENSES.md に記録。
使い方: python tools/fetch_assets.py
テクスチャは assets/textures/ に軽い JPG で置き、モデルは assets_src/ に置く（Blender で加工してから使う）。"""
import json, os, subprocess, urllib.request
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
UA = {"User-Agent": "texture-fetch/1.0"}
# 並びは crates/game/src/textures.rs の LAYERS と同じ
TEXTURES = ["rock_face", "rock_face_03", "dark_rock", "river_small_rocks", "forest_leaves_03", "leafy_grass",
            "brown_mud_02", "gray_rocks", "gravel_floor_02", "brown_mud_03", "ganges_river_pebbles", "asphalt_02",
            "rough_concrete", "forrest_ground_01", "japanese_cedar_bark", "wood_planks_grey", "white_plaster_rough_01", "japanese_stone_wall",
            "concrete_wall_007", "dry_decay_leaves"]
MODELS = ["fir_tree_01", "fern_02", "grass_medium_01", "grass_medium_02", "shrub_04", "shrub_03", "rock_moss_set_01", "boulder_01", "tree_small_02", "weed_plant_02"]

def get(url):
    for k in range(4):
        try:
            return urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=90).read()
        except Exception as e:
            err = e
    raise err

def texture(name):
    d = json.loads(get(f"https://api.polyhaven.com/files/{name}"))
    out = os.path.join(ROOT, "assets", "textures"); os.makedirs(out, exist_ok=True)
    tmp = os.path.join(ROOT, "assets_src", "tex"); os.makedirs(tmp, exist_ok=True)
    for key, short, q in [("Diffuse", "diff", 3), ("nor_gl", "nor", 3), ("arm", "arm", 5), ("Displacement", "disp", 5)]:
        dst = os.path.join(out, f"{name}_{short}.jpg")
        if os.path.exists(dst): continue
        if key not in d: print("なし:", name, key, list(d)); continue
        raw = os.path.join(tmp, f"{name}_{short}.jpg")
        open(raw, "wb").write(get(d[key]["2k"]["jpg"]["url"]))
        extra = ["-pix_fmt", "gray"] if short == "disp" else []
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", raw, *extra, "-q:v", str(q), dst], check=True)
    return name

def model(name):
    d = json.loads(get(f"https://api.polyhaven.com/files/{name}"))
    g = d["gltf"]["1k"]["gltf"]
    out = os.path.join(ROOT, "assets_src", "models", name); os.makedirs(out, exist_ok=True)
    files = {name + ".gltf": g["url"], **{k: v["url"] for k, v in g["include"].items()}}
    for rel, url in files.items():
        dst = os.path.normpath(os.path.join(out, rel))
        assert dst.startswith(out)
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        if not os.path.exists(dst): open(dst, "wb").write(get(url))
    return name

with ThreadPoolExecutor(8) as ex:
    for n in ex.map(texture, TEXTURES): print("tex", n)
    for n in ex.map(model, MODELS): print("model", n)
