# 素材の入手元と規約

| 素材 | 入手元 | 規約 | 加工 |
|---|---|---|---|
| `textures/*.jpg` | [Poly Haven](https://polyhaven.com/textures)（ファイル名の先頭が素材の名前） | CC0 1.0 | 2K の JPG に再圧縮 |
| `textures/asphalt_plain_*.jpg` | 上の `asphalt_02`（Poly Haven） | CC0 1.0 | ひびの写っていない所だけを継ぎ合わせた（`tools/plain_asphalt.py`） |
| `textures/scan_*.jpg`、`models/scans.glb` | [Poly Haven](https://polyhaven.com/models) の岩の立体スキャン10種（rock_face_01、rock_face_02、mountainside、namaqualand_cliff_02、boulder_01、namaqualand_boulder_03 / 04 / 06、rock_moss_set_01 / 02） | CC0 1.0 | 近・中・遠の3段階に軽くし、切り口を斜面に隠れる形へ曲げた（`tools/blender/scans.py`）。絵は、谷の岩の色に平均をそろえる |

- 取得の手順は `tools/fetch_assets.py` と `tools/fetch_scans.py` に残してある。
- `assets/baked/` は、ゲームが初回に作るGPU用のデータ。リポジトリには入れない。
- 実在メーカーの名称、ロゴ、固有デザインは使っていない。例外は、DLSS を入れた版に載せる NVIDIA の表記（文字だけ。規約で必要）。

## 自作
| 場所 | 内容 | 作り方 |
|---|---|---|
| `models/*.glb` | 重機、木、下草、建物、小物、古い隧道の石積みとカーブミラー（`oldroad.glb`、`atlas_oldroad.jpg`）、工事現場の道具と看板（`site.glb`。文字は下の書体から起こした）。`scans.glb` は別（上の表） | `tools/blender/` のスクリプトで作成。外部の素材は使っていない |
| `foliage/*` | 枝葉の絵（色、法線）と、遠くの木と草むらの絵（`imp_*`。色と、光の当たり方） | `tools/blender/foliage.py` と `trees.py` で作成 |
| `shaders/bevy_render_sky.wesl` | 空の描画 | Bevy 0.20.1 の同名ファイル（MIT / Apache-2.0）を一部変更 |
| `shaders/bevy_environment.wesl` | 空からの光の画像 | 同上 |
| `shaders/upscale.wesl` | 画面の拡大（標準） | 自作。考え方は AMD FidelityFX Super Resolution 1 の EASU と CAS（どちらも MIT）。元のコードは含まない |
| 音 | エンジン、掘削、水、虫、合図など | 実行中に合成（`crates/game/src/audio.rs`）。録音は使っていない |

## 部品
| 場所 | 内容 | 規約 |
|---|---|---|
| `vendor/sp-fidelity` | FSR 3.1。AMD FidelityFX SDK を Rust と WGSL に移したもの（1か所だけ修正） | MIT（`vendor/sp-fidelity/LICENSE.txt`） |
| `vendor/dlss_wgpu` | DLSS の呼び出し（モデルを選ぶ口を足した）。NVIDIA の SDK は含まない | MIT または Apache-2.0（同じフォルダーの LICENSE） |
| `nvngx_dlss.dll`（配布版だけ。リポジトリには入れない） | NVIDIA DLSS 310.9.16 | NVIDIA RTX SDKs LICENSE。表記は配布版の `THIRD_PARTY.txt` |

## 書体
| 場所 | 名前 | 規約 | 入手元 |
|---|---|---|---|
| `fonts/ZenKakuGothicNew-*.ttf` | Zen Kaku Gothic New | SIL Open Font License 1.1（`fonts/OFL.txt`） | https://github.com/google/fonts/tree/main/ofl/zenkakugothicnew |
