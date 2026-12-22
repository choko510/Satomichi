#!/bin/sh
# ビルドして、通ったときだけ撮影する。使い方: tools/go.sh 視点,視点...
cd "$(dirname "$0")/.."
tools/mem.sh 1.6 || exit 1
# 空きが少ないときは、並列数を減らしてメモリを節約する
f=$(powershell -NoProfile -c '[int]((Get-CimInstance Win32_OperatingSystem).FreeVirtualMemory/1MB)'); j=8; [ "$f" -lt 6 ] && j=4; [ "$f" -lt 3 ] && j=2
CARGO_BUILD_JOBS=$j cargo build --release -p game > target/build.txt 2>&1 || { grep -E "^error" -A12 target/build.txt | cut -c1-220 | head -90; exit 1; }
case "$1" in "") ;; mat*) tools/mat.sh "$1" ;; *) tools/shots.sh "$1" ;; esac
