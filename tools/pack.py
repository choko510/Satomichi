"""他のPCへそのまま渡せる形にまとめる。使い方: python tools/pack.py  →  dist/SATOMICHI.zip

ふだんの target/release/game.exe は、素材のフォルダと Visual C++ ランタイムがないPCでは動かない。
ここでは、ランタイムを実行ファイルに含め、変換済みの素材だけを添える。"""
import json, os, re, shutil, subprocess, sys, zipfile
from pathlib import Path

root = Path(__file__).resolve().parent.parent
os.chdir(root)
out = root / "dist" / "SATOMICHI"
zip_ = out.with_suffix(".zip")
# 試しに遊んだ保存が入っていることがある。そのフォルダは触らず、別の場所で組み立てて、zip だけを新しくする
if (out / "saves").exists():
    out = root / "dist" / "new" / "SATOMICHI"

# 開発PCのフォルダ名が実行ファイルに残らないよう、置き換える
home = Path.home()
flags = ["-Ctarget-feature=+crt-static", f"--remap-path-prefix={home}=~", f"--remap-path-prefix={root}=."]
env = {**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)}
# DLSS は、SDK を手元に置いた人（規約に同意した人）の配布版にだけ入る
sdk = root / "sdk/DLSS"
dlss = (sdk / "lib/Windows_x86_64/rel/nvngx_dlss.dll").exists() and "--no-dlss" not in sys.argv
subprocess.run(["cargo", "build", "--profile", "dist", "-p", "game", "--target-dir", "target/pack", *(["--features", "dlss"] if dlss else [])], env=env, check=True)

version = re.search(r"const VERSION: u32 = (\d+)", (root / "crates/game/src/textures.rs").read_text("utf-8"))[1]
baked = [f"{s}_{k}_v{version}.bc7" for s in ("ground", "foliage", "scan") for k in (0, 1)]
# 模型ごとに焼いた絵。名前には、元の絵の大きさ（バイト数）が入る
baked += [f"{j.stem}_{j.stat().st_size}_v{version}.bc7" for j in sorted((root / "assets/models").glob("atlas_*.jpg"))]
for b in baked:
    if not (root / "assets/baked" / b).exists():
        sys.exit(f"{b} がありません。先にゲームを1回起動して、素材を作ってください")

if out.exists():
    if (out / "saves").exists():
        sys.exit(f"{out / 'saves'} に保存があります。要るものを移して、フォルダを消してからやり直してください")
    shutil.rmtree(out)
(out / "assets/baked").mkdir(parents=True)
shutil.copy2(root / "target/pack/dist/game.exe", out)
if dlss:
    shutil.copy2(sdk / "lib/Windows_x86_64/rel/nvngx_dlss.dll", out)
for d in ("models", "shaders", "fonts", "ui"):
    shutil.copytree(root / "assets" / d, out / "assets" / d)
shutil.copy2(root / "assets/LICENSES.md", out / "assets")
for b in baked:
    shutil.copy2(root / "assets/baked" / b, out / "assets/baked")
# 地形は、今の計算で作ったものでないと使われない。毎回作る
subprocess.run(["cargo", "run", "--release", "-p", "sim_core", "--example", "gen", "--", str(out / "assets/baked/world.bin")], check=True)

# 使っているライブラリの規約。配るときに添える必要がある
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"], capture_output=True, check=True).stdout)
with open(out / "THIRD_PARTY.txt", "w", encoding="utf-8") as f:
    for p in sorted((p for p in meta["packages"] if p["source"]), key=lambda p: p["name"]):
        f.write(f"\n{'=' * 70}\n{p['name']} {p['version']}  {p['license'] or ''}  {p['repository'] or ''}\n")
        for t in sorted(Path(p["manifest_path"]).parent.iterdir()):
            if t.is_file() and re.match(r"(?i)(licen[sc]e|copying|notice)", t.name):
                f.write(f"\n--- {t.name}\n{t.read_text('utf-8', 'replace')}\n")

    f.write(f"\n{'=' * 70}\nsp-fidelity 0.3.8（vendor/sp-fidelity）  MIT  https://github.com/stevepryde/sp-fidelity\n\n")
    f.write((root / "vendor/sp-fidelity/LICENSE.txt").read_text("utf-8"))
    if dlss:
        f.write(f"\n{'=' * 70}\ndlss_wgpu 6.0.1（vendor/dlss_wgpu）  MIT OR Apache-2.0  https://github.com/bevyengine/dlss_wgpu\n\n")
        f.write((root / "vendor/dlss_wgpu/LICENSE-MIT").read_text("utf-8"))
        # DLSS Programming Guide 9.5節の表記。DLL を配るときに添える決まり
        f.write(f"\n{'=' * 70}\nNVIDIA DLSS SDK 310.9.16（nvngx_dlss.dll）  https://github.com/NVIDIA/DLSS\n\n"
                "NVIDIA and the NVIDIA logo are trademarks and/or registered trademarks of NVIDIA Corporation in the U.S. and other countries. "
                "Other company and product names may be trademarks of the respective companies with which they are associated.\n"
                "© 2018-2020 NVIDIA Corporation. All rights reserved. www.nvidia.com\n\n"
                "This DLL may be used only as part of this game.\n\n")
        guide = root / "sdk/dlss_third_party.txt"
        if not guide.exists():
            sys.exit(f"{guide} がありません。DLSS Programming Guide の9.6節（中で使われている部品の規約）を、文字で写して置いてください")
        f.write(guide.read_text("utf-8"))

(out / "はじめに.txt").write_text(
    "里道 -SATOMICHI-\n\n"
    "1. zip を右クリックして「すべて展開」を選ぶ（zip の中から直接は開けません）\n"
    "2. 展開したフォルダの game.exe を開く\n\n"
    "game.exe と assets フォルダは、いつも同じ場所に置いてください。\n"
    "保存は、同じ場所の saves フォルダに入ります。\n"
    "落ちたときは、同じ場所の error.txt に理由が残ります。\n\n"
    "目安の環境：Windows 10 / 11（64bit）、RTX 4060 Ti（8GB）くらいのGPU。GPUのドライバーは新しいものにしてください。\n"
    "画面が粗い、または重いときは、設定の「拡大」と「描く細かさ」を切り替えてください"
    + ("（DLSS は NVIDIA RTX のGPUだけで選べます）。\n" if dlss else "。\n"),
    encoding="utf-8-sig")

files = [p for p in out.rglob("*") if p.is_file()]
with zipfile.ZipFile(zip_, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
    for p in files:
        z.write(p, p.relative_to(out.parent))
print(f"{zip_} {zip_.stat().st_size >> 20}MB（展開後 {sum(p.stat().st_size for p in files) >> 20}MB）")
