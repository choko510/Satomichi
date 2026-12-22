#!/bin/sh
# 前（shots/work/a）と今の画像を並べ、色の差を出す。使い方: tools/lookcmp.sh 視点
cd "$(dirname "$0")/.."
python - "$1" <<'P'
import sys
from PIL import Image; import numpy as np
v=sys.argv[1]
a,b=[Image.open(f"shots/work/{d}{v}.png").convert("RGB") for d in("a/","")]
x,y=[np.asarray(i).astype(float) for i in(a,b)]
print(v,"平均色",x.mean((0,1)).round(1),"→",y.mean((0,1)).round(1),"画素の差",abs(x-y).mean().round(2))
s=Image.new("RGB",(1280,1440))
for i,m in enumerate((a,b)): s.paste(m.resize((1280,720)),(0,720*i))
s.save("shots/work/cmp.jpg",quality=90)
P
