"""Blender が描いた枝葉の絵を、ゲームが読む形（assets/foliage/、色と法線。遠くの木は色と光の当たり方）にまとめる。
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

PAD = 10  # 小さく縮めたとき隣の絵がにじまないための、絵のまわりの余白（1枚は 256 画素）。foliage.wesl の PAD と合わせる
def sheet(n, k):
    """遠くの木を16方向から撮った絵を、4×4 に並べる。横が向き、縦が見下ろす角度。"""
    out = Image.new("RGBA", (1024, 1024))
    for e in range(4):
        for a in range(4): im = np.asarray(Image.open(os.path.join(S, "views", f"{n}_{e}{a}_{k}.png")).convert("RGBA")).astype(np.float32) / 255; im = np.concatenate([im[..., :3] * im[..., 3:], im[..., 3:]], -1); w = 256 - 2 * PAD; t = np.stack([np.asarray(Image.fromarray(im[..., c]).resize((w, w), Image.LANCZOS)) for c in range(4)], -1).clip(0, 1); t[..., :3] = np.where(t[..., 3:] > 0.01, t[..., :3] / np.maximum(t[..., 3:], 0.01), 0).clip(0, 1); out.paste(Image.fromarray((t * 255 + 0.5).astype(np.uint8), "RGBA"), (a * 256 + PAD, e * 256 + PAD))
    return out

def pack(n):
    far = n.startswith("imp_"); lights = []
    for k in ("color", "light", "light2") if far else ("color", "normal"):
        im = np.asarray(sheet(n, k) if far else Image.open(os.path.join(S, f"{n}_{k}.png")).convert("RGBA").resize((1024, 1024), Image.LANCZOS)).astype(np.float32) / 255
        a = im[..., 3:]; c = im[..., :3]; c = np.where(a > 0.02, c, 0); w = (a > 0.3).astype(np.float32); acc = c * w; tot = w.copy(); out = c * w; have = w.copy()
        for r in (2, 6, 18, 60, 200):
            bc, bw = blur(acc, r), blur(tot, r); f = np.where(bw > 1e-4, bc / np.maximum(bw, 1e-4), 0); new = (have < 0.5) & (bw > 1e-4); out = np.where(new, f, out); have = np.maximum(have, new.astype(np.float32))
        if k == "color": out = np.clip(out, 0, 1) ** (1 / 2.2); Image.fromarray((np.concatenate([out, a], -1) * 255 + 0.5).astype(np.uint8)).save(os.path.join(D, f"{n}_color.png"), optimize=True)
        elif far: lights.append((np.where(have > 0.5, out, 0.3) * 255 + 0.5).astype(np.uint8))
        else: Image.fromarray((np.where(have > 0.5, out, (0.5, 0.5, 1)) * 255 + 0.5).astype(np.uint8)).save(os.path.join(D, f"{n}_normal.jpg"), quality=90)
    # 上半分が右、左、上からの光、下半分が手前、奥、空からの光。3色は別々の値なので、色の間引きはしない
    if far: Image.fromarray(np.concatenate(lights, 0)).save(os.path.join(D, f"{n}_light.jpg"), quality=90, subsampling=0)

if __name__ == "__main__":
    names = sys.argv[1:] or sorted(f[:-10] for f in os.listdir(S) if f.endswith("_color.png")) + sorted({f[:-13] for f in os.listdir(os.path.join(S, "views")) if f.endswith("_color.png")})
    with Pool(2) as p: p.map(pack, names)
