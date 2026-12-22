#!/bin/sh
# Blender を画面なしで動かして、モデルを作る。使い方: tools/blender/run.sh props.py [引数...]
cd "$(dirname "$0")/../.."
B=${BLENDER:-$(ls -d "/c/Program Files/Blender Foundation/"*/blender.exe | tail -1)}
f=$1; shift
o=$("$B" -b --factory-startup --python-exit-code 1 --python tools/blender/headless.py -- "$(pwd -W 2>/dev/null || pwd)/tools/blender/$f" "$@" 2>&1); r=$?
printf "%s\n" "$o" | grep -vE "^(Blender|Read|Info|Warning: |INFO|$)" | tail -${N:-15}
[ $r = 0 ] || echo "Blender が途中で落ちた: $r"
exit $r
