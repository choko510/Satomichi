//! 地面の素材。JPG を GPU 用の BC7 配列に変換し、`assets/baked/` に置いて使い回す。

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDataOrder, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
};
use std::path::{Path, PathBuf};

/// 並びはシェーダー（`ground_common.wesl`）の番号と同じ。
pub const LAYERS: [&str; 18] = [
    "rock_boulder_dry",       // 0 硬い岩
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
    "asphalt_02",             // 11 舗装
    "rough_concrete",         // 12 吹き付け
    "forrest_ground_01",      // 13 苔の地面
    "japanese_cedar_bark",    // 14 杉の幹
    "wood_planks_grey",       // 15 板
    "white_plaster_rough_01", // 16 しっくい
    "japanese_stone_wall",    // 17 石垣
];
const SIZE: usize = 2048;
const VERSION: u32 = 3;

pub fn asset_dir() -> PathBuf {
    // 配布時は実行ファイルの隣、開発中はリポジトリの assets を使う
    let near = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("assets")));
    match near {
        Some(p) if p.exists() => p,
        _ => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    }
}

fn mips() -> u32 {
    SIZE.ilog2() - 1 // 4x4 が最後
}

/// 変換済みのデータ。0 = 色と高さ、1 = 法線・粗さ・遮蔽。
pub fn load_or_bake() -> [Vec<u8>; 2] {
    let dir = asset_dir().join("baked");
    let file = |k: usize| dir.join(format!("ground_{k}_v{VERSION}.bc7"));
    let expect: usize = (0..mips()).map(|m| (SIZE >> m) * (SIZE >> m)).sum::<usize>() * LAYERS.len();
    let read = |k: usize| std::fs::read(file(k)).ok().filter(|d| d.len() == expect);
    if let (Some(a), Some(b)) = (read(0), read(1)) {
        return [a, b];
    }
    info!("素材をGPU用に変換しています（初回だけ）");
    let t = std::time::Instant::now();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(vec![None; LAYERS.len()]);
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= LAYERS.len() {
                        break;
                    }
                    let r = bake_layer(LAYERS[i]);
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
    [compress(a, true), compress(b, false)]
}

fn compress(mut px: Vec<[f32; 4]>, srgb: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut s = SIZE;
    for _ in 0..mips() {
        let bytes: Vec<u8> = px
            .iter()
            .flat_map(|p| {
                let e = |v: f32| ((if srgb { v.powf(1.0 / 2.2) } else { v }) * 255.0 + 0.5) as u8;
                [e(p[0]), e(p[1]), e(p[2]), (p[3] * 255.0 + 0.5) as u8]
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

pub fn to_image(data: Vec<u8>, srgb: bool) -> Image {
    let mut img = Image::new_uninit(
        Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: LAYERS.len() as u32 },
        TextureDimension::D2,
        if srgb { TextureFormat::Bc7RgbaUnormSrgb } else { TextureFormat::Bc7RgbaUnorm },
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.mip_level_count = mips();
    img.data_order = TextureDataOrder::LayerMajor;
    img.data = Some(data);
    img.texture_view_descriptor =
        Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    img.sampler = repeat_sampler(8);
    img
}
