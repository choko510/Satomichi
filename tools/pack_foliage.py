"""Blender が描いた枝葉の絵を、ゲームが読む形（assets/foliage/、色と法線）にまとめる。
透明なところへ近くの色を広げ、遠くで縁が黒くなるのを防ぐ。"""
import os, sys, numpy as np
from multiprocessing import Pool
from PIL import Image
R = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); S = os.path.join(R, "assets_src", "foliage"); D = os.path.join(R, "assets", "foliage"); os.makedirs(D, exist_ok=True)
def blur(x, r):
    """箱型のぼかし。累積和で計算する。"""
    for ax in (0, 1):
        n = x.shape[ax]; c = np.cumsum(np.concatenate([np.zeros_like(np.take(x, [0], ax)), x], ax).astype(np.float64), ax)
        i = np.arange(n); x = ((np.take(c, np.minimum(i + r + 1, n), ax) - np.take(c, np.maximum(i - r, 0), ax)) / (2 * r + 1)).astype(np.float32)
    return x

def pack(n):
    for k in ("color", "normal"):
        im = np.asarray(Image.open(os.path.join(S, f"{n}_{k}.png")).convert("RGBA")).astype(np.float32) / 255
        a = im[..., 3:]; c = im[..., :3]; c = np.where(a > 0.02, c, 0); w = (a > 0.3).astype(np.float32); acc = c * w; tot = w.copy(); out = c * w; have = w.copy()
        for r in (2, 6, 18, 60, 200):
            bc, bw = blur(acc, r), blur(tot, r); f = np.where(bw > 1e-4, bc / np.maximum(bw, 1e-4), 0); new = (have < 0.5) & (bw > 1e-4); out = np.where(new, f, out); have = np.maximum(have, new.astype(np.float32))
        if k == "color": out = np.clip(out, 0, 1) ** (1 / 2.2); Image.fromarray((np.concatenate([out, a], -1) * 255 + 0.5).astype(np.uint8)).save(os.path.join(D, f"{n}_color.png"), optimize=True)
        else: Image.fromarray((np.where(have > 0.5, out, (0.5, 0.5, 1)) * 255 + 0.5).astype(np.uint8)).save(os.path.join(D, f"{n}_normal.jpg"), quality=90)

if __name__ == "__main__":
    names = sys.argv[1:] or ["cedar_a", "cedar_b", "broad_a", "broad_b", "bush", "imp_cedar", "imp_cedar_tall", "imp_broad", "fern", "blades"]
    with Pool(5) as p: p.map(pack, names)
