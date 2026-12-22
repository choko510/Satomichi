#!/bin/sh
# 素材の接写を6か所まとめて撮り、shots/work/mat.jpg にする。使い方: tools/mat.sh [名前]
cd "$(dirname "$0")/.."
V="gravel:199:56.5:242:201.5:55:244.5:14.6,edge:187:56.6:246:184:54.6:248:14.6,muck:181:56.0:256:178:54.4:256:14.6,road_old:126.3:51.9:180:126:50:176:14.6,river:62:49.6:200:59:47.6:203:14.6,dirt:357:56.0:240:354.5:54:238:14.6"
for n in gravel edge muck road_old river dirt; do rm -f shots/work/$n.png; done
tools/mem.sh 2.3 || exit 1
timeout 60 ./target/release/game.exe --shots "$V" > shots/work/log.txt 2>&1 || echo "撮影が途中で終わった: $? $(tail -n 2 shots/work/log.txt)"
grep -aiE "error|panic|warn.*shader" shots/work/log.txt | cut -c1-500 | sort -u | head -12
python - "${1:-mat}" <<'P'
import sys
from PIL import Image
s = Image.new("RGB", (1500, 1266))
for i, n in enumerate("gravel edge muck road_old river dirt".split()):
    s.paste(Image.open(f"shots/work/{n}.png").convert("RGB").resize((750, 422), Image.LANCZOS), (i % 2 * 750, i // 2 * 422))
s.save(f"shots/work/{sys.argv[1]}.jpg", quality=90)
P
