# 里道 -SATOMICHI-

好きな形で山をぶち抜いて、日本の山里に道をつなぐゲーム。Rust + Bevy 0.20、PC専用（Windows、Vulkan）。

![坑内](shots/tunnel.jpg)
![里](shots/village.jpg)
![夕暮れ](shots/dusk.jpg)

依頼は1つ。沢の向こうの道から、山の反対側の集落まで道を通す（自動操作の実測で約15分）。

1. 掘削機で岩壁に坑口をあける
2. 掘り進めて、集落の側へ貫通させる。出た岩はベルトが谷へ運び、盛土になる
3. ブルドーザーでならし、道の形にする
4. 舗装機で路面を敷く
5. 最初のバスが通り、集落に明かりがつく

## 動かす
```
cargo run --release -p game
```
初回だけ、素材をGPU用に作り直すので数十秒かかる。目安の環境は RTX 4060 Ti（8GB）、Ryzen 7 7700X。

| 操作 | |
|---|---|
| W A S D / マウス | 歩く、走らせる / 見る、工具を向ける |
| 左ボタン / 右ボタン | 掘る、刃を下ろす、舗装する / 掘削機は吹き付け、ショベルは土をあける |
| ホイール | 掘る大きさ、床の勾配、刃の高さ |
| Tab | 上から見る（見るだけ。W A S D で移動、Space / Ctrl で上下、ホイールで近づく、Shift で速く） |
| E / V / L | 乗り降り / 運転席と外の視点 / 灯り |
| 1 2 3 4 5 / B | 削岩機、吹き付け、作業灯、ベルトの出口、現場の小物 / 盛土と捨て場の切り替え |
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
cargo run --release -p game -- --bot all --speed 4   # 自動操作で依頼を最後まで通す確認
```
