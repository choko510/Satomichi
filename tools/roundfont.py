"""看板の丸ゴシックを作る。角ばった書体の字を太らせて角を丸め、輪郭を tools/blender/round.json に書く。
使い方: python tools/roundfont.py"""
import json, pathlib
import cv2, numpy as np
from PIL import Image, ImageDraw, ImageFont
root = pathlib.Path(__file__).parents[1]
N = 512; PAD = 64
font = ImageFont.truetype(str(root / "assets/fonts/ZenKakuGothicNew-Bold.ttf"), N)
ball = lambda r: cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (2 * r + 1, 2 * r + 1))
out = {}
for ch in sorted(set("工事関係者以外立入禁止用車両出口徐行中につきご協力ください安全第一")):
    im = Image.new("L", (N + 2 * PAD, N + 2 * PAD)); d = ImageDraw.Draw(im)
    a, b, c, e = d.textbbox((0, 0), ch, font=font)
    # 仮名は字の枠の中の位置を残し、縦は字の見た目の中心にそろえる
    w = d.textlength(ch, font=font); d.text((PAD + (N - w) / 2, PAD + N / 2 - (b + e) / 2), ch, 255, font=font)
    k = np.array(im)
    # 画の多い字ほど、つぶれないように太らせ方を減らす
    dense = (k > 127).mean(); fat = int(np.interp(dense, (0.1, 0.24), (13, 4)))
    k = cv2.dilate(cv2.erode(k, ball(6)), ball(6 + fat))
    k = cv2.GaussianBlur(k, (0, 0), 5)
    cs, _ = cv2.findContours((k > 127).astype(np.uint8), cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    out[ch] = [[[round((x - PAD) / N - 0.5, 4), round(0.5 - (y - PAD) / N, 4)] for x, y in cv2.approxPolyDP(p, 0.9, True)[:, 0].tolist()] for p in cs if cv2.contourArea(p) > 60]
(root / "tools/blender/round.json").write_text(json.dumps(out, ensure_ascii=False, separators=(",", ":")), "utf-8")
print(len(out), "字", sum(len(p) for g in out.values() for p in g), "点")
