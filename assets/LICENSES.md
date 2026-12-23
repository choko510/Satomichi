# 素材の入手元と規約

| 素材 | 入手元 | 規約 | 加工 |
|---|---|---|---|
| `textures/*.jpg` | [Poly Haven](https://polyhaven.com/textures)（ファイル名の先頭が素材の名前） | CC0 1.0 | 2K の JPG に再圧縮 |
| `textures/asphalt_plain_*.jpg` | 上の `asphalt_02`（Poly Haven） | CC0 1.0 | ひびの写っていない所だけを継ぎ合わせた（`tools/plain_asphalt.py`） |

- 取得の手順は `tools/fetch_assets.py` に残してある。
- `assets/baked/` は、ゲームが初回に作るGPU用のデータ。リポジトリには入れない。
- 実在メーカーの名称、ロゴ、固有デザインは使っていない。

## 自作
| 場所 | 内容 | 作り方 |
|---|---|---|
| `models/*.glb` | 重機、木、下草、建物、小物、工事現場の道具と看板（`site.glb`。文字は下の書体から起こした） | `tools/blender/` のスクリプトで作成。外部の素材は使っていない |
| `foliage/*` | 枝葉の絵（色、法線） | `tools/blender/foliage.py` と `trees.py` で作成 |
| `shaders/bevy_render_sky.wesl` | 空の描画 | Bevy 0.20.1 の同名ファイル（MIT / Apache-2.0）を一部変更 |
| `shaders/bevy_environment.wesl` | 空からの光の画像 | 同上 |
| `shaders/upscale.wesl` | 画面の拡大と鮮鋭化 | 自作。考え方は AMD FidelityFX Super Resolution 1 の EASU と CAS（どちらも MIT）。元のコードは含まない |
| 音 | エンジン、掘削、水、虫、合図など | 実行中に合成（`crates/game/src/audio.rs`）。録音は使っていない |

## 書体
| 場所 | 名前 | 規約 | 入手元 |
|---|---|---|---|
| `fonts/ZenKakuGothicNew-*.ttf` | Zen Kaku Gothic New | SIL Open Font License 1.1（`fonts/OFL.txt`） | https://github.com/google/fonts/tree/main/ofl/zenkakugothicnew |
