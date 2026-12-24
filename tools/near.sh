#!/bin/sh
# 模型の接写を撮って1枚に並べる。使い方: tools/near.sh 出力の名前 m1a,m1e,…（m 重機、h 家。番号の後ろは向き a〜f。shots.rs の close_up）
cd "$(dirname "$0")/.."; tasklist | grep -iE '^game.exe' && exit 1
X="--way 0" N=${N:-3} T=100 sh tools/shots.sh "$2"; python tools/six.py shots/work/$1.jpg $(echo "$2" | tr , '\n' | cut -d: -f1)
