"""遠くの影に使う木の輪郭を、板の木の絵から測る。結果は foliage.rs の HULL に貼る。
出力：木の高さを1としたときの、下から順の (高さ, 半径)。葉のすき間から光が漏れる分、実際より細くする。"""
import numpy as np
from PIL import Image
for n in ["cedar", "cedar_tall", "broad", "cedar_old", "hinoki", "konara", "maple", "pine", "bamboo"]:
    a = np.asarray(Image.open(f"assets/foliage/imp_{n}_color.png").convert("RGBA"))[..., 3] > 127
    S = a.shape[0]; out = []
    fill = a.sum(1) / 2 / S                      # 行ごとの、葉のある幅の半分
    ys = [i for i in range(S) if a[i].any()]; top = ys[0]
    base = next((i for i in range(S - 40, 0, -1) if fill[max(0, i - 24):i + 1].mean() > 0.03), S // 2)  # 枝が始まるところ
    trunk = max(fill[(base + S) // 2 - 10:(base + S) // 2 + 10].mean(), 0.004)
    out += [(0.0, trunk), (1 - base / S - 0.005, trunk)]
    for t in np.linspace(0.04, 0.93, 5):
        y = int(base + (top - base) * t); out.append((1 - y / S, fill[max(0, y - 20):y + 20].mean() * 1.0))
    out.append((1 - top / S, 0.002))
    print(f'    ("{n}", [' + ", ".join(f"({y:.3f}, {r:.3f})" for y, r in out) + "]),")
