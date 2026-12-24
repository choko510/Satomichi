//! 地面の素材。JPG を GPU 用の BC7 配列に変換し、`assets/baked/` に置いて使い回す。

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDataOrder, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
};
use std::path::PathBuf;

/// 並びはシェーダー（`ground_common.wesl`）の番号と同じ。
pub const LAYERS: [&str; 20] = [
    "rock_face",              // 0 硬い岩
    "rock_face_03",           // 1 砂岩
    "dark_rock",              // 2 泥岩
    "river_small_rocks",      // 3 断層
    "forest_leaves_03",       // 4 森の地面
    "leafy_grass",            // 5 草地
    "brown_mud_02",           // 6 土
    "gray_rocks",             // 7 ずり
    "gravel_floor_02",        // 8 砂利
    "brown_mud_03",           // 9 泥
    "ganges_river_pebbles",   // 10 川
    "asphalt_plain",          // 11 舗装（asphalt_02 のひびのない所。tools/plain_asphalt.py）
    "rough_concrete",         // 12 吹き付け
    "forrest_ground_01",      // 13 苔の地面
    "japanese_cedar_bark",    // 14 杉の幹
    "wood_planks_grey",       // 15 板
    "white_plaster_rough_01", // 16 しっくい
    "japanese_stone_wall",    // 17 石垣
    "concrete_wall_007",      // 18 型枠で打ったコンクリート
    "dry_decay_leaves",       // 19 枯れ葉
];
/// 岸の岩の立体スキャン。並びは `tools/fetch_scans.py` と `tools/blender/scans.py` の SCANS と同じ。
pub const SCANS: [&str; 10] = [
    "rock_face_01", "rock_face_02", "mountainside", "namaqualand_cliff_02", "boulder_01",
    "namaqualand_boulder_03", "namaqualand_boulder_04", "namaqualand_boulder_06", "rock_moss_set_01", "rock_moss_set_02",
];
/// 枝葉の絵。並びは `tools/blender/trees.py` の LAYER と同じ。
pub const FOLIAGE: [&str; 28] = [
    "cedar_a", "cedar_b", "broad_a", "broad_b", "bush", "imp_cedar", "imp_cedar_tall", "imp_broad", "fern", "blades", "maple", "pine",
    "bamboo", "herb", "susuki", "imp_cedar_old", "imp_hinoki", "imp_konara", "imp_maple", "imp_pine", "imp_bamboo", "imp_shii", "imp_bush",
    "imp_meadow", "imp_susuki", "weed_a", "weed_b", "weed_c",
];
const SIZE: usize = 2048;
const FOLIAGE_SIZE: usize = 1024;
const VERSION: u32 = 18;

/// 素材のフォルダ。配布したものは実行ファイルの隣、開発中はその親をたどった先（リポジトリ）にある。
pub fn find_assets() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().skip(1).map(|d| d.join("assets")).find(|d| d.join("models").is_dir())
}

pub fn asset_dir() -> PathBuf {
    find_assets().unwrap_or_else(|| PathBuf::from("assets"))
}

fn mips(size: usize) -> u32 {
    size.ilog2() - 1 // 4x4 が最後
}

/// 変換済みの地面の素材。0 = 色と高さ、1 = 法線・粗さ・遮蔽。
pub fn load_or_bake() -> [Vec<u8>; 2] {
    cached("ground", SIZE, &LAYERS, bake_layer)
}

/// 変換済みの枝葉。0 = 色と透明、1 = 法線（遠くの木は、光の当たり方）。
pub fn load_foliage() -> [Vec<u8>; 2] {
    cached("foliage", FOLIAGE_SIZE, &FOLIAGE, bake_foliage)
}

/// 変換済みの岩の絵。0 = 色、1 = 法線・粗さ・遮蔽。
pub fn load_scans() -> [Vec<u8>; 2] {
    cached("scan", SIZE, &SCANS, bake_scan)
}

fn cached(set: &str, size: usize, names: &[&str], bake: fn(&str) -> [Vec<u8>; 2]) -> [Vec<u8>; 2] {
    let dir = asset_dir().join("baked");
    let file = |k: usize| dir.join(format!("{set}_{k}_v{VERSION}.bc7"));
    let expect: usize = (0..mips(size)).map(|m| (size >> m) * (size >> m)).sum::<usize>() * names.len();
    let read = |k: usize| std::fs::read(file(k)).ok().filter(|d| d.len() == expect);
    if let (Some(a), Some(b)) = (read(0), read(1)) {
        return [a, b];
    }
    info!("素材をGPU用に変換しています（初回だけ）");
    let t = std::time::Instant::now();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(vec![None; names.len()]);
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= names.len() {
                        break;
                    }
                    let r = bake(names[i]);
                    done.lock().unwrap()[i] = Some(r);
                }
            });
        }
    });
    let mut out = [Vec::with_capacity(expect), Vec::with_capacity(expect)];
    for layer in done.into_inner().unwrap() {
        let [a, b] = layer.expect("素材の変換");
        out[0].extend(a);
        out[1].extend(b);
    }
    let _ = std::fs::create_dir_all(&dir);
    for (k, d) in out.iter().enumerate() {
        if let Err(e) = std::fs::write(file(k), d) {
            warn!("変換した素材を保存できません: {e}");
        }
    }
    info!("素材の変換 {:.1}秒", t.elapsed().as_secs_f32());
    out
}

/// 模型の陰、角のすり減り、すき間の汚れを焼いた絵（`tools/blender/kit.py` の atlas）。無い模型もある。
pub fn atlas(name: &str) -> Option<Image> {
    let from = asset_dir().join("models").join(format!("atlas_{name}.jpg"));
    let raw = std::fs::read(&from).ok()?;
    // 模型を作り直すと絵の大きさ（バイト数）が変わるので、変換し直す
    let file = asset_dir().join("baked").join(format!("atlas_{name}_{}_v{VERSION}.bc7", raw.len()));
    let (w, _) = image::image_dimensions(&from).ok()?;
    let size = w as usize;
    let expect: usize = (0..mips(size)).map(|m| (size >> m) * (size >> m)).sum();
    let data = std::fs::read(&file).ok().filter(|d| d.len() == expect).unwrap_or_else(|| {
        let px = image::load_from_memory(&raw).unwrap_or_else(|e| panic!("素材を読めません {}: {e}", from.display())).to_rgba8().into_raw();
        let out = compress_plain(px, size);
        let _ = std::fs::create_dir_all(asset_dir().join("baked"));
        if let Err(e) = std::fs::write(&file, &out) {
            warn!("変換した素材を保存できません: {e}");
        }
        out
    });
    let mut img = Image::new_uninit(
        Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Bc7RgbaUnorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.mip_level_count = mips(size);
    img.data = Some(data);
    Some(img)
}

/// 数の絵（色ではないもの）を、縮小画像を作りながら BC7 に圧縮する。
fn compress_plain(mut px: Vec<u8>, size: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut s = size;
    for _ in 0..mips(size) {
        let surf = intel_tex_2::RgbaSurface { data: &px, width: s as u32, height: s as u32, stride: s as u32 * 4 };
        out.extend(intel_tex_2::bc7::compress_blocks(&intel_tex_2::bc7::opaque_very_fast_settings(), &surf));
        let half = s / 2;
        px = (0..half * half * 4)
            .map(|i| {
                let (x, y, k) = (i / 4 % half * 2, i / 4 / half * 2, i % 4);
                let sum: u32 = [y * s + x, y * s + x + 1, (y + 1) * s + x, (y + 1) * s + x + 1].iter().map(|j| px[j * 4 + k] as u32).sum();
                ((sum + 2) / 4) as u8
            })
            .collect();
        s = half;
    }
    out
}

fn open(name: &str, map: &str) -> image::RgbImage {
    let p = asset_dir().join("textures").join(format!("{name}_{map}.jpg"));
    let img = image::open(&p).unwrap_or_else(|e| panic!("素材を読めません {}: {e}", p.display())).to_rgb8();
    if img.dimensions() == (SIZE as u32, SIZE as u32) {
        img
    } else {
        image::imageops::resize(&img, SIZE as u32, SIZE as u32, image::imageops::FilterType::Triangle)
    }
}

fn bake_layer(name: &str) -> [Vec<u8>; 2] {
    let (diff, disp, nor, arm) = (open(name, "diff"), open(name, "disp"), open(name, "nor"), open(name, "arm"));
    let n = SIZE * SIZE;
    // 高さは素材ごとに幅が違うので、0〜1 に広げてそろえる
    let mut hist = [0usize; 256];
    for p in disp.pixels() {
        hist[p[0] as usize] += 1;
    }
    let pick = |q: usize| {
        let mut sum = 0;
        hist.iter().position(|c| {
            sum += c;
            sum >= q
        })
    };
    let lo = pick(n / 100).unwrap_or(0) as f32;
    let hi = pick(n - n / 100).unwrap_or(255) as f32;
    let mut a = vec![[0f32; 4]; n];
    let mut b = vec![[0f32; 4]; n];
    for i in 0..n {
        let (x, y) = ((i % SIZE) as u32, (i / SIZE) as u32);
        let (d, h, m, r) =
            (diff.get_pixel(x, y), disp.get_pixel(x, y)[0] as f32, nor.get_pixel(x, y), arm.get_pixel(x, y));
        let lin = |v: u8| (v as f32 / 255.0).powf(2.2);
        a[i] = [lin(d[0]), lin(d[1]), lin(d[2]), ((h - lo) / (hi - lo).max(1.0)).clamp(0.0, 1.0)];
        b[i] = [m[0] as f32 / 255.0, m[1] as f32 / 255.0, r[1] as f32 / 255.0, r[0] as f32 / 255.0];
    }
    [compress(a, SIZE, true, false), compress(b, SIZE, false, false)]
}

/// 産地の違う岩を、この谷の岩の色にそろえる。絵の平均の色だけを入れ替えるので、苔や割れ目の色の差は残る。
fn bake_scan(name: &str) -> [Vec<u8>; 2] {
    let name = format!("scan_{name}");
    let has = asset_dir().join("textures").join(format!("{name}_arm.jpg")).exists();
    let (diff, nor, arm) = (open(&name, "diff"), open(&name, "nor"), open(&name, if has { "arm" } else { "rough" }));
    let lin = |v: u8| (v as f32 / 255.0).powf(2.2);
    let n = (SIZE * SIZE) as f32;
    let mean = diff.pixels().fold([0.0f64; 3], |m, p| [0, 1, 2].map(|k| m[k] + lin(p[k]) as f64)).map(|v| (v as f32 / n).max(1e-3));
    const HERE: [f32; 3] = [0.088, 0.083, 0.075];
    let a = diff
        .pixels()
        .map(|p| {
            let c = [0, 1, 2].map(|k| lin(p[k]) / mean[k] * HERE[k]);
            let g = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
            let [r, g, b] = c.map(|v| (g + (v - g) * 0.8).clamp(0.0, 1.0));
            [r, g, b, 1.0]
        })
        .collect();
    let v = |p: u8| p as f32 / 255.0;
    let b = nor.pixels().zip(arm.pixels()).map(|(m, r)| [v(m[0]), v(m[1]), v(r[1]), if has { v(r[0]) } else { 1.0 }]).collect();
    [compress(a, SIZE, true, false), compress(b, SIZE, false, false)]
}

/// 遠くの木の絵。色には空からの光の届き方を掛けておき、もう1枚に、右、左、上、手前から日が当たったときの明るさを入れる。
/// 日の明るさは空の明るさで割って持つ。色と掛けると、もとの明るさに戻る。`foliage.wesl` の `far_tree_light` と合わせる。
fn bake_far_tree(name: &str) -> [Vec<u8>; 2] {
    const SCALE: f32 = 0.25;
    let dir = asset_dir().join("foliage");
    let load = |f: String| image::open(dir.join(&f)).unwrap_or_else(|e| panic!("素材を読めません {f}: {e}")).to_rgba8();
    let (c, l) = (load(format!("{name}_color.png")), load(format!("{name}_light.jpg")));
    let lin = |p: u8| (p as f32 / 255.0).powf(2.2);
    // 撮った絵には、葉から葉へはね返る光が入っていない。暗い所ほど多く足して、枝の奥が真っ黒にならないようにする
    let sky_at = |x: u32, y: u32| (lin(l.get_pixel(x, y + FOLIAGE_SIZE as u32)[2]) + 0.06).powf(0.75);
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for (x, y, p) in c.enumerate_pixels() {
        let (side, front) = (l.get_pixel(x, y), l.get_pixel(x, y + FOLIAGE_SIZE as u32));
        let sky = sky_at(x, y);
        a.push([lin(p[0]) * sky, lin(p[1]) * sky, lin(p[2]) * sky, p[3] as f32 / 255.0]);
        b.push([side[0], side[1], side[2], front[0]].map(|v| ((lin(v) + 0.02).powf(0.85) / sky * SCALE).min(1.0)));
    }
    [compress(a, FOLIAGE_SIZE, true, true), compress(b, FOLIAGE_SIZE, true, false)]
}

fn bake_foliage(name: &str) -> [Vec<u8>; 2] {
    if name.starts_with("imp_") {
        return bake_far_tree(name);
    }
    let dir = asset_dir().join("foliage");
    let load = |f: String| image::open(dir.join(&f)).unwrap_or_else(|e| panic!("素材を読めません {f}: {e}")).to_rgba8();
    let (c, n) = (load(format!("{name}_color.png")), load(format!("{name}_normal.jpg")));
    let v = |p: u8| p as f32 / 255.0;
    let a = c.pixels().map(|p| [v(p[0]).powf(2.2), v(p[1]).powf(2.2), v(p[2]).powf(2.2), v(p[3])]).collect();
    let b = n.pixels().map(|p| [v(p[0]), v(p[1]), v(p[2]), 1.0]).collect();
    [compress(a, FOLIAGE_SIZE, true, true), compress(b, FOLIAGE_SIZE, false, false)]
}

/// 縮小画像を作りながら BC7 に圧縮する。
/// `cutout` のとき、縮小しても抜きの面積が変わらないよう透明度を直す。遠くの葉がやせるのを防ぐ。
fn compress(mut px: Vec<[f32; 4]>, size: usize, srgb: bool, cutout: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut s = size;
    let cover = |px: &[[f32; 4]], k: f32| px.iter().filter(|p| p[3] * k > 0.5).count() as f32 / px.len() as f32;
    let want = cover(&px, 1.0);
    for _ in 0..mips(size) {
        let gain = if cutout && s < size {
            let (mut lo, mut hi) = (0.5, 6.0);
            for _ in 0..12 {
                let m = (lo + hi) / 2.0;
                if cover(&px, m) < want { lo = m } else { hi = m }
            }
            hi
        } else {
            1.0
        };
        let bytes: Vec<u8> = px
            .iter()
            .flat_map(|p| {
                let e = |v: f32| ((if srgb { v.powf(1.0 / 2.2) } else { v }) * 255.0 + 0.5) as u8;
                [e(p[0]), e(p[1]), e(p[2]), ((p[3] * gain).min(1.0) * 255.0 + 0.5) as u8]
            })
            .collect();
        let surf = intel_tex_2::RgbaSurface { data: &bytes, width: s as u32, height: s as u32, stride: s as u32 * 4 };
        out.extend(intel_tex_2::bc7::compress_blocks(&intel_tex_2::bc7::alpha_very_fast_settings(), &surf));
        let half = s / 2;
        px = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                let mut v = [0.0; 4];
                for j in [y * s + x, y * s + x + 1, (y + 1) * s + x, (y + 1) * s + x + 1] {
                    for k in 0..4 {
                        v[k] += px[j][k] * 0.25;
                    }
                }
                v
            })
            .collect();
        s = half;
    }
    out
}

pub fn repeat_sampler(aniso: u16) -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: aniso,
        ..default()
    })
}

pub fn to_image(data: Vec<u8>, foliage: bool, srgb: bool) -> Image {
    let (size, layers) = if foliage { (FOLIAGE_SIZE, FOLIAGE.len()) } else { (SIZE, LAYERS.len()) };
    array_image(data, size, layers, srgb, if foliage { 4 } else { 8 })
}
pub fn scan_image(data: Vec<u8>, srgb: bool) -> Image {
    array_image(data, SIZE, SCANS.len(), srgb, 8)
}
fn array_image(data: Vec<u8>, size: usize, layers: usize, srgb: bool, aniso: u16) -> Image {
    let mut img = Image::new_uninit(
        Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: layers as u32 },
        TextureDimension::D2,
        if srgb { TextureFormat::Bc7RgbaUnormSrgb } else { TextureFormat::Bc7RgbaUnorm },
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.mip_level_count = mips(size);
    img.data_order = TextureDataOrder::LayerMajor;
    img.data = Some(data);
    img.texture_view_descriptor =
        Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    img.sampler = repeat_sampler(aniso);
    img
}
