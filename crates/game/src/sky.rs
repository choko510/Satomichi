//! 空、太陽、霧、カメラの設定。光の強さはすべて物理単位（lux、lumen）。

use bevy::{
    asset::io::embedded::EmbeddedAssetRegistry,
    anti_alias::taa::TemporalAntiAliasing,
    camera::Exposure,
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfigBuilder, DirectionalLightShadowMap, FogVolume,
        ShadowFilteringMethod, SunDisk, VolumetricFog, VolumetricLight,
        atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm},
        light_consts::lux,
    },
    pbr::{AtmosphereSettings, ContactShadows, ScreenSpaceTransmission, ScreenSpaceTransmissionQuality, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
    post_process::bloom::Bloom,
    prelude::*,
    render::{
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::PipelineCache,
        view::{Msaa, NoIndirectDrawing},
    },
};

/// 画面に映すカメラ。画面分割や観戦で増えることがある。
#[derive(Component)]
pub struct MainCamera;
#[derive(Component)]
pub struct Sun;
/// 満月。いつも太陽の反対側にある
#[derive(Component)]
struct Moon;
/// カメラのまわりの霧
#[derive(Component)]
struct ValleyFog;

/// 時刻と天気。見た目だけに使う。
#[derive(Resource, Clone)]
pub struct Sky {
    /// 時刻（0〜24）
    pub hour: f32,
    /// 1秒あたりに進む時間
    pub speed: f32,
    /// 霧の濃さ（0〜1）
    pub mist: f32,
    pub rain: f32,
    /// 露出の好み（EV。0 が標準）
    pub ev: f32,
    /// 目の慣れを待たず、すぐに合わせる（撮影用）
    pub instant: bool,
}
impl Default for Sky {
    fn default() -> Self {
        Self { hour: 13.6, speed: 0.0, mist: 0.35, rain: 0.0, ev: 0.0, instant: false }
    }
}

pub struct SkyPlugin;
impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        app.world().resource::<EmbeddedAssetRegistry>().insert_asset(
            "render_sky.wesl".into(),
            std::path::Path::new("bevy_pbr/atmosphere/render_sky.wesl"),
            include_bytes!("../../../assets/shaders/bevy_render_sky.wesl").as_slice(),
        );
        app.world().resource::<EmbeddedAssetRegistry>().insert_asset(
            "environment.wesl".into(),
            std::path::Path::new("bevy_pbr/atmosphere/environment.wesl"),
            include_bytes!("../../../assets/shaders/bevy_environment.wesl").as_slice(),
        );
        app.world().resource::<EmbeddedAssetRegistry>().insert_asset(
            "volumetric_fog.wesl".into(),
            std::path::Path::new("bevy_pbr/volumetric_fog/volumetric_fog.wesl"),
            include_bytes!("../../../assets/shaders/bevy_volumetric_fog.wesl").as_slice(),
        );
        app.init_resource::<Sky>()
            .init_resource::<ProbeKey>()
            .add_plugins(ExtractResourcePlugin::<ProbeKey>::default())
            .insert_resource(GlobalAmbientLight::NONE)
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            .insert_resource(ClearColor(Color::BLACK))
            .add_systems(Startup, setup)
            .add_systems(Update, (advance, fog_follow));
    }
    fn finish(&self, app: &mut App) {
        if let Some(r) = app.get_sub_app_mut(bevy::render::RenderApp) {
            use bevy::render::{Render, RenderSystems};
            // 形を置く場所は、足りなくなるたびに1.5倍、最大512MBまで広がり、余りがそのままVRAMを食う。小さく刻んで余りを減らす
            use bevy::render::{mesh::allocator::MeshAllocatorSettings, slab_allocator::SlabAllocatorSettings};
            r.insert_resource(MeshAllocatorSettings {
                slab_allocator_settings: SlabAllocatorSettings { max_slab_size: 128 << 20, large_threshold: 64 << 20, growth_factor: 1.25, ..default() },
                ..default()
            });
            r.add_systems(
                Render,
                rest_probe
                    .after(RenderSystems::PrepareBindGroups)
                    .before(bevy::pbr::generate::downsampling_system)
                    .before(RenderSystems::Render),
            );
        }
    }
}

/// 空の映り込みの画像のもとになるもの：太陽の向き、日光、月明かり、目の高さ。
#[derive(Resource, ExtractResource, Clone, Copy, Default)]
#[extract_app(bevy::render::RenderApp)]
struct ProbeKey {
    sun: Vec3,
    light: f32,
    moon: f32,
    eye: f32,
}
impl ProbeKey {
    /// 作り直しても見分けがつかないほど近いか。
    fn near(&self, o: &Self) -> bool {
        let same = |a: f32, b: f32| (a - b).abs() <= a.abs().max(b.abs()) * 0.004;
        self.sun.distance(o.sun) < 0.0008 && same(self.light, o.light) && same(self.moon, o.moon) && (self.eye - o.eye).abs() < 0.4
    }
}

/// 空の映り込みの画像と大気のLUTは、もとが変わったときだけ作り直す。
/// 毎回作ると映り込みだけで約0.6ms、大気LUTで約0.28msかかる。
/// ビューごと・ビューポート解像度・高度・アクティブビュー数ごとに準備状態を管理し、カメラ追加やリサイズによる再割当でも未初期化を防ぐ。
#[allow(clippy::too_many_arguments)]
fn rest_probe(
    mut commands: Commands,
    key: Res<ProbeKey>,
    pipes: Res<PipelineCache>,
    probes: Query<Entity, With<bevy::pbr::generate::GeneratorBindGroups>>,
    mut atmo_luts: Query<(Entity, &mut bevy::pbr::GpuAtmosphereSettings, Option<&bevy::render::view::ExtractedView>)>,
    mut n: Local<u32>,
    mut made: Local<(u32, ProbeKey, u8)>,
    // (前回ビュー数, ビューEntity -> (静的LUT準備コマ数, viewportサイズ, 前回高度, sky_view再焼き残りコマ数))
    mut lut_state: Local<(usize, std::collections::HashMap<Entity, (u8, UVec2, f32, u8)>)>,
) {
    *n = n.wrapping_add(1);
    let waiting = pipes.waiting_pipelines().next().is_some();
    let changed = !key.near(&made.1);
    if changed || waiting {
        // もとになる空の表は遅れて新しくなるので、変わったあとも何回か作り直す。
        // シェーダーの準備が終わる前に作ると真っ黒になるので、待ちがあるあいだも続ける
        (made.1, made.2) = (*key, 4);
    }
    let need_sky_global = changed || made.2 > 0;
    let count = atmo_luts.iter().len();
    // ビュー数が変わると TextureCache の割当順が変わりうるため全ビューを再焼きする
    if lut_state.0 != count {
        lut_state.0 = count;
        lut_state.1.clear();
    }
    let mut alive: Vec<Entity> = Vec::with_capacity(count);
    for (e, mut s, view) in &mut atmo_luts {
        alive.push(e);
        let (vp, eye_y) = view.map_or((UVec2::ZERO, 0.0), |v| (v.viewport.zw(), v.world_from_view.translation().y));
        let entry = lut_state.1.entry(e).or_insert((0, UVec2::ZERO, eye_y, 4));
        // 新規カメラやリサイズ時は必ず再焼きする
        if entry.1 != vp || vp == UVec2::ZERO {
            *entry = (0, vp, eye_y, 4);
        } else {
            if !waiting {
                entry.0 = entry.0.saturating_add(1);
            }
            // 複数カメラ時でも各ビュー自身の高度変化で sky_view_lut を確実に更新する
            if (entry.2 - eye_y).abs() >= 0.4 {
                entry.2 = eye_y;
                entry.3 = 4;
            }
        }
        let need_sky = need_sky_global || entry.3 > 0;
        if !waiting {
            entry.3 = entry.3.saturating_sub(1);
        }
        let static_done = entry.0 > 8;
        if static_done {
            s.transmittance_lut_size = UVec2::ZERO;
            s.multiscattering_lut_size = UVec2::ZERO;
            if !need_sky {
                s.sky_view_lut_size = UVec2::ZERO;
            }
        }
    }
    lut_state.1.retain(|e, _| alive.contains(e));
    let since = n.wrapping_sub(made.0);
    // 始めのうちと、もとが変わった直後だけ作り直す（変化がないのに定期再焼きしない）
    if *n <= 30 || waiting || (since >= 4 && made.2 > 0) {
        made.0 = *n;
        made.2 = made.2.saturating_sub(1);
        return;
    }
    for e in &probes {
        commands.entity(e).remove::<bevy::pbr::generate::GeneratorBindGroups>();
    }
}

/// 日本の梅雨明けごろの、湿った山の空気。
fn humid_air() -> ScatteringMedium {
    let earth = ScatteringMedium::earth(256, 256);
    let mut terms: Vec<ScatteringTerm> = earth.terms.into_iter().collect();
    // もや。低いところほど濃い
    terms.push(ScatteringTerm {
        absorption: Vec3::splat(2.0e-6),
        scattering: Vec3::new(2.4e-5, 2.6e-5, 3.0e-5),
        falloff: Falloff::Exponential { scale: 1.0 / 60.0 },
        phase: PhaseFunction::Mie { asymmetry: 0.6 },
    });
    ScatteringMedium::new(256, 256, terms).with_label("humid_air")
}

pub fn camera_bundle() -> impl Bundle {
    (
        MainCamera,
        // 間接描画（見える物をGPUで選ぶ仕組み）は使わない。この場面は種類が多くて1種類の数が少ないので、
        // 影の視点ごとの下ごしらえのほうが重い。外すと1コマ約4ms、遅い1%は約10ms縮んだ
        NoIndirectDrawing,
        Camera3d::default(),
        // 画面用のカメラ（screen.rs）より先に描く
        Camera { order: -1, ..default() },
        Projection::Perspective(PerspectiveProjection {
            fov: 62f32.to_radians(),
            near: 0.08,
            far: 6000.0,
            ..default()
        }),
        AtmosphereSettings { aerial_view_lut_max_distance: 4000.0, sky_max_samples: 0, ..default() },
        AtmosphereEnvironmentMapLight::default(),
        Exposure { ev100: 13.0 },
        // 光の強さのまま画像に描き、階調は拡大するときに付ける（upscale.wesl）
        Tonemapping::None,
        DebandDither::Disabled,
        Bloom::NATURAL,
        Msaa::Off,
        (
            TemporalAntiAliasing::default(),
            ScreenSpaceAmbientOcclusion {
                quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium,
                constant_object_thickness: 0.5,
                ..default()
            },
            ContactShadows { length: 0.35, linear_steps: 8, ..default() },
            ShadowFilteringMethod::Temporal,
            // 水面が、うしろに描いた絵を読むため（water.wesl）
            ScreenSpaceTransmission { steps: 1, quality: ScreenSpaceTransmissionQuality::Low },
            VolumetricFog { ambient_intensity: 0.0, step_count: 48, jitter: 0.6, ..default() },
        ),
    )
}

fn setup(mut commands: Commands, mut media: ResMut<Assets<ScatteringMedium>>) {
    let mut air = Atmosphere::earth(media.add(humid_air()));
    // 森におおわれた地面は、地球の平均より暗い
    air.ground_albedo = Vec3::new(0.09, 0.12, 0.06);
    commands.spawn(air);
    commands.spawn((
        Sun,
        bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::foliage::SHADOW_LAYER]),
        DirectionalLight {
            illuminance: lux::RAW_SUNLIGHT,
            shadow_maps_enabled: true,
            contact_shadows_enabled: true,
            shadow_depth_bias: 0.04,
            shadow_normal_bias: 1.4,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.1,
            maximum_distance: 420.0,
            first_cascade_far_bound: 14.0,
            overlap_proportion: 0.15,
        }
        .build(),
        VolumetricLight,
        // 実物の2.2倍。実物どおりだと、画面では点のように小さく見える
        SunDisk { angular_size: SunDisk::EARTH.angular_size * 2.2, intensity: 1.0 },
        Transform::default(),
    ));
    commands.spawn((
        Moon,
        bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::foliage::SHADOW_LAYER]),
        DirectionalLight {
            illuminance: 0.0,
            color: Color::srgb(0.86, 0.91, 1.0),
            shadow_maps_enabled: true,
            shadow_depth_bias: 0.04,
            shadow_normal_bias: 1.4,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.1,
            maximum_distance: 260.0,
            first_cascade_far_bound: 16.0,
            overlap_proportion: 0.15,
        }
        .build(),
        VolumetricLight,
        SunDisk::EARTH,
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((ValleyFog, FogVolume { density_factor: 0.0, scattering: 0.6, absorption: 0.02, scattering_asymmetry: 0.55, ..default() }, Transform::default()));
}

impl Sky {
    /// 日光が灯りよりずっと明るい時間か。
    pub fn is_day(&self) -> bool {
        sun_direction(self.hour).y > 0.12
    }
}

/// 太陽の影を描く下限の高さ。月はこれより後に出す。影と霧の光はどちらも重いので、同時には描かない。
const SUN_GONE: f32 = -0.05;

/// 月明かりの強さ（lux、大気に入る前）。満月で、日が沈みきるにつれて現れる。
pub fn moonlight(sun_up: f32) -> f32 {
    0.4 * crate::cavelight::smooth(SUN_GONE, -0.15, sun_up)
}

/// 時刻から太陽の向きを求める。北緯35度、7月ごろ。z は南。
pub fn sun_direction(hour: f32) -> Vec3 {
    let lat = 35f32.to_radians();
    let dec = 20f32.to_radians();
    let ha = (hour - 12.0) * 15f32.to_radians();
    let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * ha.cos();
    let east = -dec.cos() * ha.sin();
    let north = dec.sin() * lat.cos() - dec.cos() * lat.sin() * ha.cos();
    Vec3::new(east, up, -north).normalize()
}

fn advance(
    time: Res<Time>,
    mut sky: ResMut<Sky>,
    mut suns: Query<(&mut Transform, &mut DirectionalLight, &mut Visibility), (With<Sun>, Without<Moon>)>,
    mut moons: Query<(&mut Transform, &mut DirectionalLight, &mut Visibility), With<Moon>>,
    cams: Query<&GlobalTransform, With<MainCamera>>,
    mut key: ResMut<ProbeKey>,
) {
    if sky.speed != 0.0 {
        sky.hour = (sky.hour + sky.speed * time.delta_secs()).rem_euclid(24.0);
    }
    let d = sun_direction(sky.hour);
    let light = lux::RAW_SUNLIGHT * (1.0 - sky.rain * 0.85);
    let moon = moonlight(d.y) * (1.0 - sky.rain * 0.9);
    *key = ProbeKey { sun: d, light, moon, eye: cams.iter().next().map_or(0.0, |c| c.translation().y) };
    for (mut t, mut l, mut v) in &mut suns {
        t.set_if_neq(Transform::default().looking_to(-d, Vec3::Y));
        if l.illuminance != light || l.shadow_maps_enabled != (d.y > SUN_GONE) {
            l.illuminance = light;
            l.shadow_maps_enabled = d.y > SUN_GONE;
        }
        // 空の残照も消えたら、計算から外す
        v.set_if_neq(if d.y > -0.3 { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (mut t, mut l, mut v) in &mut moons {
        t.set_if_neq(Transform::default().looking_to(-sun_direction(sky.hour + 12.0), Vec3::Y));
        if l.illuminance != moon {
            l.illuminance = moon;
        }
        v.set_if_neq(if moon > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// 谷にたまる霧。カメラのまわりの箱の中だけを計算する。
fn fog_follow(
    sky: Res<Sky>,
    cams: Query<&Transform, With<MainCamera>>,
    mut fogs: Query<(&mut Transform, &mut FogVolume), (With<ValleyFog>, Without<MainCamera>)>,
) {
    let Some(eye) = cams.iter().next() else { return };
    for (mut t, mut f) in &mut fogs {
        t.set_if_neq(Transform::from_xyz(eye.translation.x, 60.0, eye.translation.z).with_scale(Vec3::new(260.0, 130.0, 260.0)));
        // 薄いところは控えめに。昼の山がかすまず、近くの林の葉の陰がはっきり見える
        let thick = 0.00002 + sky.mist.powi(4) * 0.006;
        if f.density_factor != thick {
            f.density_factor = thick;
        }
    }
}
