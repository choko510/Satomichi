#!/bin/sh
# clippy と全部のテスト。組み立ては1回だけにし、軽いテストは同時に動かす。
# ゲーム側は1つごとに山を丸ごと作ってメモリを使うので、同時に2つまで。使い方: tools/test.sh
cd "$(dirname "$0")/.."
(cargo clippy --workspace --all-targets -- -D warnings > target/clippy.txt 2>&1; echo "clippy $?") &
cargo test --release --workspace --no-run > target/tbuild.txt 2>&1 || { grep -aE "^error" -A9 target/tbuild.txt | head -60; wait; exit 1; }
rm -f target/t_*.txt
for e in $(grep -aoE "target.release.deps.[a-z_]+-[0-9a-f]+\.exe" target/tbuild.txt | tr '\\' /); do
  n=$(basename "$e" | sed 's/-.*//'); d=sim_core; case $n in game) d=game ;; parity|sim_gpu) d=sim_gpu ;; esac
  CARGO_MANIFEST_DIR="$PWD/crates/$d" timeout 280 "./$e" --test-threads=2 > "target/t_$n.txt" 2>&1 || echo "失敗 $n" &
done
wait
grep -aE "^error" -A9 target/clippy.txt | head -60
grep -aE "^test result|FAILED|panicked" target/t_*.txt
