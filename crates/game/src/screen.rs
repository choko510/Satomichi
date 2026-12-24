//! 画面の組み立て。3D は小さめの画像へ描き、輪郭に沿って拡大してから、文字を等倍で重ねる。
//!
//! Bevy の `MainPassResolutionOverride` を使わないのは、霧、SSAO、接触影が対応していないため。
//! 3D のカメラを丸ごと別の画像へ向ければ、どれもそのまま正しく動く。
//! DLSS と FSR 3.1 は、規約の確認が済んだらここに足す（PROGRESS.md）。

use crate::Args;
use crate::sky::MainCamera;
use crate::ui::Settings;
use bevy::{
    anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening,
    camera::{RenderTarget, visibility::RenderLayers},
    light::{DirectionalLightShadowMap, VolumetricFog},
    pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
    prelude::*,
    render::{
        camera::MipBias,
        render_resource::{AsBindGroup, TextureFormat},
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
        1 => Grade { pixels: 1920.0 * 1080.0, scale: 0.75, over: 1.0, fog: 16, shadow: 2048, ao: Medium },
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

#[derive(Component)]
struct Canvas;
#[derive(Component)]
struct ScreenCamera;

const LAYER: RenderLayers = RenderLayers::layer(1);

pub struct ScreenPlugin;
impl Plugin for ScreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<Upscale>::default()).add_systems(Startup, setup).add_systems(PreUpdate, fit);
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.spawn((Camera2d, ScreenCamera, IsDefaultUiCamera, Msaa::Off, LAYER, ContrastAdaptiveSharpening::default()));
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
    mut cams: Query<(Entity, &mut VolumetricFog, &mut ScreenSpaceAmbientOcclusion), With<MainCamera>>,
    mut sharp: Query<&mut ContrastAdaptiveSharpening, With<ScreenCamera>>,
    mut canvas: Query<(Entity, &mut Transform), With<Canvas>>,
    mut last: Local<(UVec2, UVec2, u8, f32)>,
) {
    let Some(mut w) = windows.iter_mut().next() else { return };
    // 表示倍率が 100% でない画面でも、撮影と計測はいつも同じ大きさにする
    let want = UVec2::new(2560, 1440);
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
    let size = (full.as_vec2() * s).round().as_uvec2().max(UVec2::splat(16));
    // 表示倍率だけが変わっても、絵を貼る板の大きさは変わる
    let now = (full, size, quality, w.scale_factor());
    if *last == now {
        return;
    }
    *last = now;
    info!("画面 {}×{} を {}×{} で描く", full.x, full.y, size.x, size.y);
    let image = images.add(Image::new_target_texture(size.x, size.y, TextureFormat::Rgba16Float, None));
    commands.insert_resource(DirectionalLightShadowMap { size: g.shadow });
    for (e, mut fog, mut ao) in &mut cams {
        // 素材は、拡大したあとの細かさに合わせて読む。何コマも重ねてならすので、さらに少し細かくできる
        commands.entity(e).insert((RenderTarget::Image(image.clone().into()), MipBias(s.log2() - 0.5)));
        fog.step_count = g.fog;
        ao.quality_level = g.ao;
    }
    for mut c in &mut sharp {
        c.enabled = s < 0.99;
        c.sharpening_strength = 0.45;
    }
    for (e, mut t) in &mut canvas {
        t.scale = Vec3::new(w.width(), w.height(), 1.0);
        commands.entity(e).insert(MeshMaterial2d(mats.add(Upscale { screen: image.clone() })));
    }
}
