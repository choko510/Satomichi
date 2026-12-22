"""画面なしの Blender で、モデル作りのスクリプトを動かす（tools/blender/run.sh から使う）。"""
import sys
a = sys.argv[sys.argv.index("--") + 1:]
exec(compile(open(a[0], encoding="utf8").read(), a[0], "exec"), {"ARGS": a[1:], "__file__": a[0], "__name__": "__main__"})
