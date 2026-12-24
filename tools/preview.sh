#!/bin/sh
# モデルの下見を2つずつ同時に描き、縦に並べる。使い方: tools/preview.sh ファイル "only=a,b az=10" ["eye=x,y,z look=x,y,z lens=30"...]
cd "$(dirname "$0")/.."; f=$1; shift; i=0
for o in "$@"; do i=$((i+1)); rm -f shots/work/pv$i.png; (sh tools/blender/run.sh preview.py shots/work/pv$i.png $f $o > shots/work/pv$i.txt 2>&1 || tail -3 shots/work/pv$i.txt) & [ $((i % 2)) = 0 ] && wait; done; wait
python - $i <<'P'
import sys, os
from PIL import Image
im = [Image.open(f"shots/work/pv{i}.png").convert("RGB") for i in range(1, int(sys.argv[1]) + 1) if os.path.exists(f"shots/work/pv{i}.png")]
s = Image.new("RGB", (max(i.width for i in im), sum(i.height for i in im))); y = 0
for i in im: s.paste(i, (0, y)); y += i.height
s.save("shots/work/pv.jpg", quality=88)
P
