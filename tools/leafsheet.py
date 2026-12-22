"""枝葉と遠景の木の絵を一覧にする。"""
import os, sys
from PIL import Image
D = "assets/foliage"; n = [f[:-10] for f in sorted(os.listdir(D)) if f.endswith("_color.png")]
s = Image.new("RGB", (8 * 187, (len(n) + 7) // 8 * 187), (200, 205, 215))
for i, k in enumerate(n):
    im = Image.open(f"{D}/{k}_color.png").convert("RGBA").resize((187, 187), Image.LANCZOS); s.paste(im.convert("RGB"), (i % 8 * 187, i // 8 * 187), im.getchannel("A"))
s.save("shots/work/leaf.jpg", quality=90); print(n)
