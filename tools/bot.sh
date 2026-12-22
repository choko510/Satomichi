#!/bin/sh
# 自動で遊ばせ、途中の画面を shots/work/bot_*.jpg に縮めて置く。使い方: tools/bot.sh 範囲 速さ [追加の引数]
cd "$(dirname "$0")/.."
rm -f shots/work/bot_*
if grep -q "^error" target/build.txt; then echo "ビルドが失敗したまま。先に tools/go.sh"; exit 1; fi
a=$1; s=$2; shift 2
timeout ${T:-90} ./target/release/${EXE:-game}.exe --bot $a --speed $s "$@" > shots/work/bot.log 2>&1
sed 's/\x1b\[[0-9;]*m//g' shots/work/bot.log | grep -aE "game::|ERROR|panic|WARN game" | grep -v "素材\|Screenshot" | cut -c12-260 | tail -${N:-40}
python - <<'P'
import glob
from PIL import Image
for f in glob.glob("shots/work/bot_*.png"): Image.open(f).convert("RGB").resize((1280, 720), Image.LANCZOS).save(f[:-3] + "jpg", quality=88)
P
