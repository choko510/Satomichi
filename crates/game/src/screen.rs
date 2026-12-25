//! 画面の組み立て。3D は小さめの画像へ描き、輪郭に沿って拡大してから、文字を等倍で重ねる。
//!
//! Bevy の `MainPassResolutionOverride` を使わないのは、霧、SSAO、接触影が対応していないため。
//! 3D のカメラを丸ごと別の画像へ向ければ、どれもそのまま正しく動く。
//! FSR 3.1 か DLSS を選ぶと、TAA と輪郭に沿った拡大の代わりに、過去のコマから画面の細かさの絵を組み直す（upscaler.rs）。

use crate::Args;
use crate::sky::MainCamera;
use crate::ui::Settings;
use crate::upscaler::{Upscaler, Way};
use bevy::{
    anti_alias::{contrast_adaptive_sharpening::ContrastAdaptiveSharpening, taa::TemporalAntiAliasing},
    camera::{RenderTarget, visibility::RenderLayers},
    light::{DirectionalLightShadowMap, VolumetricFog},
    post_process::bloom::Bloom,
    pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
    prelude::*,
    render::{
        camera::MipBias,
        render_resource::{AsBindGroup, TextureFormat, TextureUsages},
    },
    shader::ShaderRef,
    sprite_render::{Material2d, Material2dPlugin},
    window::PrimaryWindow,
};

/// 画質ごとの重さ。描く画素の上限と、画面に対する割合の上限。
struct Grade {
    pixels: f32,
    scale: f32,
    /// 上限より細かい画面では、さらにこの割合まで減らす
    over: f32,
    fog: u32,
    shadow: usize,
    ao: ScreenSpaceAmbientOcclusionQualityLevel,
}
fn grade(quality: u8) -> Grade {
    use ScreenSpaceAmbientOcclusionQualityLevel::*;
    match quality {
        0 => Grade { pixels: 1440.0 * 810.0, scale: 0.75, over: 1.0, fog: 16, shadow: 1536, ao: Low },
        // 1440p の画面では 1920×1080、4K の画面では 2200×1238。4K で縦横半分より小さく描くと、どの拡大でもぼやける
        1 => Grade { pixels: 2200.0 * 1238.0, scale: 0.75, over: 1.0, fog: 16, shadow: 2048, ao: Medium },
        // 1440p の画面ではそのままの細かさ、4K の画面では6割あまりで描いて引き伸ばす。4K の全画素を塗ると、この環境では30fps前後に落ちる
        _ => Grade { pixels: 2560.0 * 1440.0, scale: 1.0, over: 0.88, fog: 20, shadow: 2048, ao: Medium },
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Upscale {
    #[texture(0, filterable = false, sample_type = "float")]
    screen: Handle<Image>,
}
impl Material2d for Upscale {
    fn fragment_shader() -> ShaderRef {
        "shaders/upscale.wesl".into()
    }
}

/// FSR が組み直した絵を、画面へ出す。
#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Present {
    #[texture(0, filterable = false, sample_type = "float")]
    #[sampler(1)]
    full: Handle<Image>,
    #[texture(2)]
    lit: Handle<Image>,
    #[texture(3)]
    keep: Handle<Image>,
    /// にじみの強さ（Bloom の intensity）と、鮮鋭化の強さ
    #[uniform(4)]
    look: Vec4,
}
impl Material2d for Present {
    fn fragment_shader() -> ShaderRef {
        "shaders/present.wesl".into()
    }
}

// 小さく描いて引き伸ばすと、そのままでは甘い。DLSS の絵と、隣どうしの画素の差が同じくらいになる強さにする。
// これ以上強くすると、輪郭がぎらついて目に刺さる
/// FSR の絵を締める強さ（0〜1）
const SHARP: f32 = 0.5;
/// 標準の拡大（TAA と upscale.wesl）の絵を締める強さ（0〜1）
const SHARP_PLAIN: f32 = 0.9;

#[derive(Component)]
struct Canvas;
#[derive(Component)]
struct ScreenCamera;

const LAYER: RenderLayers = RenderLayers::layer(1);

pub struct ScreenPlugin;
impl Plugin for ScreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((Material2dPlugin::<Upscale>::default(), Material2dPlugin::<Present>::default(), crate::upscaler::UpscalerPlugin)).add_systems(Startup, setup).add_systems(PreUpdate, fit);
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.spawn((Camera2d, ScreenCamera, IsDefaultUiCamera, Msaa::Off, LAYER));
    commands.spawn((Canvas, Mesh2d(meshes.add(Rectangle::default())), Transform::default(), LAYER));
}

/// 窓の大きさと画質に合わせて、描く画像を作り直す。
#[allow(clippy::too_many_arguments)]
fn fit(
    mut commands: Commands,
    args: Res<Args>,
    set: Res<Settings>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<Upscale>>,
    mut shows: ResMut<Assets<Present>>,
    mut cams: Query<(Entity, &mut VolumetricFog, &mut ScreenSpaceAmbientOcclusion), With<MainCamera>>,
    screen_cams: Query<Entity, With<ScreenCamera>>,
    mut canvas: Query<(Entity, &mut Transform), With<Canvas>>,
    mut last: Local<(UVec2, UVec2, u8, f32, Way, u8)>,
) {
    let Some(mut w) = windows.iter_mut().next() else { return };
    // 表示倍率が 100% でない画面でも、撮影と計測はいつも同じ大きさにする
    // 調べもの用：`SHOT_SIZE=3840x2160` で撮る大きさ、`SHOT_SCALE=1.0` で描く画素の割合を変えられる
    let env = |k: &str| std::env::var(k).ok().filter(|_| args.auto());
    let want = env("SHOT_SIZE").and_then(|v| v.split_once('x').and_then(|(a, b)| Some(UVec2::new(a.parse().ok()?, b.parse().ok()?)))).unwrap_or(UVec2::new(2560, 1440));
    if args.auto() && args.bench.is_none() && w.physical_size() != want {
        w.resolution.set_physical_resolution(want.x, want.y);
        return;
    }
    let full = w.physical_size();
    if full.x < 16 || full.y < 16 || cams.is_empty() {
        return;
    }
    let quality = args.quality.unwrap_or(if args.auto() { 1 } else { set.quality });
    let g = grade(quality);
    let all = (full.x * full.y) as f32;
    let s = if all <= g.pixels { g.scale } else { g.scale.min((g.pixels * g.over / all).sqrt()) };
    if last.0 != full {
        Way::retry();
    }
    let way = Way::of(args.way.unwrap_or(if args.auto() { 0 } else { set.way })).usable();
    // 過去のコマから細かさを組み直せるので、描く画素は少なくてよい。拡大の手間の分が戻り、それでも標準より細かい。
    // DLSS が受け取れるのは、画面の半分の大きさまで
    // 速さ優先では、さらに描く画素を減らす。過去のコマを使わない標準は、減らすとすぐ粗く見えるので控えめに
    let s = match way {
        _ if !args.fast.unwrap_or(!args.auto() && set.fast) => s,
        Way::Plain => s * 0.8,
        _ => (s * 0.75).max(0.5),
    };
    let s = match way {
        Way::Fsr | Way::Dlss if s >= 0.99 => s,
        Way::Fsr => s * 8.0 / 9.0,
        Way::Dlss => (s * 8.0 / 9.0).max(0.5),
        Way::Plain => s,
    };
    let s = env("SHOT_SCALE").and_then(|v| v.parse().ok()).unwrap_or(s);
    let size = (full.as_vec2() * s).round().as_uvec2().max(UVec2::splat(16));
    // 表示倍率だけが変わっても、絵を貼る板の大きさは変わる
    let model = args.model.unwrap_or(set.model);
    let now = (full, size, quality, w.scale_factor(), way, model);
    if *last == now {
        return;
    }
    *last = now;
    info!("画面 {}×{} を {}×{} で描く（{}）", full.x, full.y, size.x, size.y, way.name());
    let mut new = |v: UVec2, storage: bool| {
        let mut i = Image::new_target_texture(v.x, v.y, TextureFormat::Rgba16Float, None);
        if storage {
            i.texture_descriptor.usage |= TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC;
        }
        images.add(i)
    };
    let image = new(size, false);
    let pair = (way != Way::Plain).then(|| (new(full, true), new(size, false)));
    commands.insert_resource(DirectionalLightShadowMap { size: g.shadow });
    for (e, mut fog, mut ao) in &mut cams {
        // 素材は、拡大したあとの細かさに合わせて読む。何コマも重ねてならすので、さらに少し細かくできる
        commands.entity(e).insert((RenderTarget::Image(image.clone().into()), MipBias(s.log2() - 0.5)));
        match &pair {
            Some((full, small)) => commands.entity(e).remove::<TemporalAntiAliasing>().insert(Upscaler::new(way, model, full.clone(), small.clone())),
            None => commands.entity(e).remove::<Upscaler>().insert(TemporalAntiAliasing::default()),
        };
        fog.step_count = g.fog;
        ao.quality_level = g.ao;
    }
    let use_cas = s < 0.99 && pair.is_none();
    for e in &screen_cams {
        // FSR は present.wesl で締め、DLSS は自分で締めるため、使わないときは CAS コンポーネントを外して余計なポストパスを省く
        if use_cas {
            commands.entity(e).insert(ContrastAdaptiveSharpening { enabled: true, sharpening_strength: SHARP_PLAIN, ..default() });
        } else {
            commands.entity(e).remove::<ContrastAdaptiveSharpening>();
        }
    }
    for (e, mut t) in &mut canvas {
        t.scale = Vec3::new(w.width(), w.height(), 1.0);
        match &pair {
            Some((full, keep)) => commands.entity(e).remove::<MeshMaterial2d<Upscale>>().insert(MeshMaterial2d(shows.add(Present { full: full.clone(), lit: image.clone(), keep: keep.clone(), look: Vec4::new(Bloom::NATURAL.intensity, if way == Way::Fsr { SHARP } else { 0.0 }, 0.0, 0.0) }))),
            None => commands.entity(e).remove::<MeshMaterial2d<Present>>().insert(MeshMaterial2d(mats.add(Upscale { screen: image.clone() }))),
        };
    }
}
