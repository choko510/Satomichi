#!/bin/sh
# 下見の画像を4枚まとめる
python - <<'P'
from PIL import Image
s=Image.new("RGB",(1125,1063))
P=[(0,0,1125,638),(0,638,1125,425)]
import os
f=[Image.open(f"shots/work/v{i}.png").convert("RGB") for i in range(1,5) if os.path.exists(f"shots/work/v{i}.png")]
s=Image.new("RGB",(1500,425*((len(f)+1)//2)))
for i,m in enumerate(f): s.paste(m.resize((750,425),Image.LANCZOS),((i%2)*750,i//2*425))
s.save("shots/work/v.jpg",quality=90)
P
