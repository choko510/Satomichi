#!/bin/sh
# 撮影して、縮小した一覧を作る。使い方: tools/shots.sh [視点,視点...]
cd "$(dirname "$0")/.."
rm -f shots/work/shot_*.jpg; for v in $(echo "$1" | tr , " "); do rm -f "shots/work/${v%%:*}.png"; done
tools/mem.sh 2.3 || exit 1
timeout ${T:-50} ./target/release/game.exe --shots $1 $X > shots/work/log.txt 2>&1 || echo "撮影が途中で終わった: $? $(tail -n 2 shots/work/log.txt)"
grep -aiE "error|panic|秒|warn.*shader" shots/work/log.txt | sed 's/\x1b\[[0-9;]*m//g' | cut -c1-600 | sort -u | head -${N:-20}
python - "${1%% *}" <<'P'
import sys, glob, os
from PIL import Image
names = [n.split(":")[0] for n in sys.argv[1].split(",")] if sys.argv[1] else ["tunnel", "tunnel_out", "portal", "valley", "rock", "forest", "village", "spoil"]
im = [Image.open(f"shots/work/{n}.png").convert("RGB").resize((1280, 720), Image.LANCZOS) for n in names if os.path.exists(f"shots/work/{n}.png")]
for k in range(0, len(im), 2):
    pair = im[k:k + 2]
    s = Image.new("RGB", (1280, 720 * len(pair)))
    for i, x in enumerate(pair): s.paste(x, (0, 720 * i))
    s.save(f"shots/work/shot_{k // 2}.jpg", quality=88)
P
