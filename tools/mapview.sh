#!/bin/sh
# 地形の確認画像を shots/work に作る
cd "$(dirname "$0")/.." && mkdir -p shots/work && cargo run --release -q -p sim_core --example mapdump -- shots/work &&
ffmpeg -loglevel error -y -i shots/work/map.ppm -vf scale=1000:-1 shots/work/map.png &&
ffmpeg -loglevel error -y -i shots/work/macro.ppm -vf scale=900:-1 shots/work/macro.png
