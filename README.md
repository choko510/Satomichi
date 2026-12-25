# 里道 -SATOMICHI-

好きな形で山をぶち抜いて、日本の山里に道をつなぐゲーム。Rust + Bevy 0.20、PC専用（Windows、Vulkan）。

![坑内](shots/tunnel.jpg)
![里](shots/village.jpg)
![川沿いの崖の道](shots/cliff.jpg)
![崖の道の作業場](shots/site.jpg)
![奥の集落への道](shots/inner.jpg)
![古い峠の隧道（着工前と開通後）](shots/old.jpg)
![つづら折り](shots/bends.jpg)
![夕暮れ](shots/dusk.jpg)

1km四方の谷に、道を作る場所が5つある。どこからでも始められ、作った道は消えずに残る。

| 場所 | やること |
|---|---|
| 峠のトンネル | 掘り抜く → ならす → 吹き付け → 舗装 → 型枠で壁を作る → 照明 → 白線 → 最初のバス |
| 川沿いの崖の道 | 山側を切る → 土を谷側へ押す → 浮いた石を落とす → 金網か吹き付けで守る → 舗装と転圧 → ガードレール → 白線 → 対岸から見送る |
| 奥の集落への道 | 崖 → 短いトンネル → 崖。上の2つで覚えたことを全部使う |
| 古い峠の隧道 | 車1台分の旧道を広げる → 明治の石積みを削岩機ではがす → 曲がった隧道を光の線まで切り広げる → 仕上げは奥の集落への道と同じ |
| つづら折り | 折り返し4か所の旧道を、山側を切って広げる → 法面 → 舗装と転圧 → 折り返しの外側にガードレールとカーブミラー → 白線 |

旧道の2か所は、着工前と開通後の写真を同じ所から撮り、開通したときに並べて見せる。

工程の順番は、理由のある前後だけを守れば自由。開通した道は、軽トラで走れる。

## 動かす
```
cargo run --release -p game
```
初回だけ、素材をGPU用に作り直すので数十秒かかる。目安の環境は RTX 4060 Ti（8GB）、Ryzen 7 7700X。

2回目からは3秒ほどで始まる。

### 他のPCへ渡す
```
python tools/pack.py
```
`dist/SATOMICHI.zip` ができる。Rust も Visual C++ ランタイムも要らない。`target/release/game.exe` だけを渡しても、素材がないので動かない。

### DLSS を入れる
拡大の方式は、初めて遊ぶときに DLSS、FSR 3.1、標準の順で使えるものが選ばれ、設定の「拡大」でいつでも替えられる。DLSS は、NVIDIA の SDK をリポジトリに置けないので、入れたい人が自分で足す。
1. [NVIDIA RTX SDKs の規約](https://github.com/NVIDIA/DLSS/blob/v310.9.16/LICENSE.txt)を読み、同意できるか確かめる（成人だけが同意できる）
2. `sdk/DLSS` に [DLSS SDK 310.9.16](https://github.com/NVIDIA/DLSS/tree/v310.9.16) を、`sdk/vulkan` に [Vulkan-Headers](https://github.com/KhronosGroup/Vulkan-Headers) を置き、`sdk/clang` に PyPI の `libclang` 18.1.1 を展開する。場所は `.cargo/config.toml` に書いてある
3. `nvngx_dlss.dll` を `target/release/` に写し、`cargo run --release -p game --features dlss`

`sdk/DLSS` があると、`tools/pack.py` は DLSS 入りの配布版を作る（`--no-dlss` で外せる）。`sdk/dlss_third_party.txt` に、SDK の手引きの9.6節を文字で写しておく。

| 操作 | |
|---|---|
| W A S D / マウス | 歩く、走らせる / 見る、工具を向ける |
| 左ボタン / 右ボタン | 掘る、刃を下ろす、舗装する、網を垂らす、支柱を打つ / 掘削機は吹き付け、ショベルは土をあける、高所作業車は腕を回す |
| ホイール | 掘る大きさ、床の勾配、刃の高さ、かごの高さ |
| R / G | ブルドーザーの自動ならし、高所作業車の金網と吹き付け / 掘削機の光の線 |
| Tab | 上から見る（W A S D で移動、Space / Ctrl で上下、ホイールで近づく、Shift で速く）。旗を選ぶか 1〜5 で、その場所へ移る |
| E / V / L | 乗り降り、押す道具をつかむ / 運転席と外の視点 / 灯り |
| 1 2 3 4 5 6 / B | 削岩機、吹き付け、作業灯、ベルトの出口、現場の小物、照明と支柱 / 盛土と捨て場の切り替え |
| 小物（5）のとき | 左 置く・つかむ、右 やめる、ホイール 種類、R 向き、X 片づける |
| H / F5 / Esc | 案内を消す / 保存 / 一休み（設定、操作の説明） |

## 作る人へ
| 文書 | 内容 |
|---|---|
| [DESIGN.md](DESIGN.md) | 何を、なぜ作るか |
| [CLAUDE.md](CLAUDE.md) | 作業の決まり |
| [PROGRESS.md](PROGRESS.md) | 今できていること、設計から変えたところ、確かめていないこと、人が決めること |
| [assets/LICENSES.md](assets/LICENSES.md) | 素材の入手元と規約 |

```
cargo test --workspace --release                     # 計算、CPUとGPUの一致、記録の再現
cargo run --release -p game -- --shots               # 固定の視点を撮影（shots/work）
cargo run --release -p game -- --bench               # 視点ごとの処理時間（bench/latest.md）
cargo run --release -p game -- --replay replays/tunnel.ron
cargo run --release -p game -- --bot every --speed 8 # 自動操作で最初の3つの道を最後まで通す確認（all / cliff / deep / old / bends で1つずつ）
```
