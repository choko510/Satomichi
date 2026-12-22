#!/bin/sh
# ビルドして、通ったときだけ撮影する。使い方: tools/go.sh 視点,視点...
cd "$(dirname "$0")/.."
cargo build --release -p game > target/build.txt 2>&1 || { grep -E "^error" -A12 target/build.txt | head -90; exit 1; }
case "$1" in "") ;; mat*) tools/mat.sh "$1" ;; *) tools/shots.sh "$1" ;; esac
