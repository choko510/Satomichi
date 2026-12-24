"""遠くの影に使う木の輪郭を、遠景の絵（tools/blender/trees.py が撮ったもの）から測り、foliage.rs の HULL を書き換える。
値は、枠の高さを1としたときの、下から順の [高さ, 半径]。葉のすき間から光が漏れる分、実際より細くする。"""
import re, numpy as np
from PIL import Image
P, F = 10, "crates/game/src/foliage.rs"
size = {n: (float(h), float(w)) for n, h, w in re.findall(r'"(\w+)": \(lambda.*?\), ([\d.]+), ([\d.]+)\)(?=}|,\s*["\n])', open("tools/blender/trees.py", encoding="utf8").read().split("\nCARDS")[0])}
out = []
for n, (H, W) in size.items():
    im = np.asarray(Image.open(f"assets/foliage/imp_{n}_color.png").convert("RGBA"))[..., 3] > 127
    S = 256 - 2 * P; a = np.mean([im[P:P + S, k * 256 + P:k * 256 + P + S] for k in range(4)], 0)  # 真横から見た4枚の平均
    fill = a.sum(1) / 2 / S * W / H; ys = np.nonzero(fill > 0.002)[0]; top = ys[0]
    base = next((i for i in range(S - 10, 0, -1) if fill[max(0, i - 6):i + 1].mean() > 0.035 * 10 / H), S // 2)  # 枝が始まるところ
    trunk = 0.004 if n == "bush" else max(fill[(base + S) // 2 - 3:(base + S) // 2 + 3].mean(), 0.004)
    q = [(0.0, trunk), (max(1 - base / S - 0.005, 0.005), trunk)] + [(1 - (base + (top - base) * t) / S, fill[max(0, int(base + (top - base) * t) - 5):int(base + (top - base) * t) + 5].mean()) for t in np.linspace(0.04, 0.93, 5)] + [(1 - top / S, 0.002)]
    out.append(f'    ("{n}", {H:.1f}, [' + ", ".join(f"[{y:.3f}, {r:.3f}]" for y, r in q) + "]),\n")
s = open(F, encoding="utf8").read()
s, k = re.subn(r"(const HULL: \[\(&str, f32, \[\[f32; 2\]; 8\]\); )\d+(\] = \[\n).*?(\n\];)", lambda m: m[1] + str(len(out)) + m[2] + "".join(out).rstrip("\n") + m[3], s, flags=re.S)
assert k == 1; open(F, "w", encoding="utf8", newline="\n").write(s); print("".join(out))
