"""asphalt_02（Poly Haven、CC0）から、ひびの写っていない所だけを継ぎ合わせて、ひびのない舗装 asphalt_plain を作る。
使い方: python tools/plain_asphalt.py"""
import os
import numpy as np
from PIL import Image, ImageFilter
D = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets", "textures")
rnd = np.random.default_rng(7)
src = {k: np.asarray(Image.open(os.path.join(D, f"asphalt_02_{k}.jpg")), np.float32) for k in ("diff", "nor", "arm", "disp")}
S = src["diff"].shape[0]
# 広い明るさのむらを除いてから継ぐ。継ぎ目が見えなくなり、並べても繰り返しが目立たない
for k in ("diff", "arm", "disp"):
    im = Image.fromarray(src[k].astype(np.uint8)); r = S // 24
    wide = np.asarray(im.filter(ImageFilter.GaussianBlur(r)), np.float32); src[k] = src[k] - wide + wide.mean((0, 1))
# ひびのない範囲（全体を1とした割合）：左上の x, y、右下の x, y
CLEAN = (0.17, 0.08, 0.5, 0.82)
P, F = S // 8, S // 64  # 継ぐ1枚の大きさと、重ねる幅
W = P + F
ramp = np.minimum(1, np.minimum(np.arange(W) + 1, W - np.arange(W)) / F); m = np.outer(ramp, ramp)
out = {k: np.zeros_like(v) for k, v in src.items()}; acc = np.zeros((S, S), np.float32)
for j in range(8):
    for i in range(8):
        x0, y0, x1, y1 = CLEAN; x = int(rnd.uniform(x0 * S, x1 * S - W)); y = int(rnd.uniform(y0 * S, y1 * S - W))
        ys, xs = (np.arange(W) + j * P) % S, (np.arange(W) + i * P) % S; at = np.ix_(ys, xs); acc[at] += m
        for k, v in src.items(): out[k][at] += v[y:y + W, x:x + W] * (m[..., None] if v.ndim == 3 else m)
for k, v in out.items():
    v = v / (acc[..., None] if v.ndim == 3 else acc)
    Image.fromarray(np.clip(v + 0.5, 0, 255).astype(np.uint8)).save(os.path.join(D, f"asphalt_plain_{k}.jpg"), quality=93)
