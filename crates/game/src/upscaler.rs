//! 時間方向の拡大（FSR 3.1 と DLSS）。小さく描いた絵を、過去のコマと重ねて画面の細かさへ組み直す。
//!
//! 3D のカメラは、これまでどおり小さい画像へ描く（screen.rs）。TAA の代わりに、描き終えた絵、深さ、動きの情報から
//! 画面と同じ大きさの絵を作る。光のにじみは小さい絵に掛けたいので、できた絵を縮めてカメラへ戻し、
//! にじみが足した分だけを、画面の側で重ねる（present.wesl）。

use crate::sky::MainCamera;
use bevy::{
    camera::Camera3d,
    core_pipeline::{
        FullscreenShader,
        prepass::ViewPrepassTextures,
        schedule::{Core3d, Core3dSystems},
    },
    diagnostic::FrameCount,
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems, diagnostic::RecordDiagnostics,
        camera::TemporalJitter,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{sampler, texture_2d},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::GpuImage,
        view::{ExtractedView, ViewTarget},
    },
};
use sp_fidelity::{fsr3upscaler as fsr, types::*};
use sp_fidelity_wgpu::FfxWgpuBackend;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

/// 描画の側で、使えないとわかったもの（FSR、DLSS）。
static DEAD: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];

/// 拡大のしかた。設定の番号と同じ並び。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Way {
    /// TAA と、輪郭に沿った拡大（upscale.wesl）。どの環境でも動く
    #[default]
    Plain,
    Fsr,
    /// NVIDIA の GPU だけ（dlss.rs）
    Dlss,
}
impl Way {
    const ALL: [Way; 3] = [Way::Plain, Way::Fsr, Way::Dlss];
    pub fn of(k: u8) -> Self {
        Self::ALL.get(k as usize).copied().unwrap_or_default()
    }
    /// 設定で、使えるものの間を1つ動く。
    pub fn step(self, d: i32) -> Self {
        let able: Vec<Way> = Self::ALL.into_iter().filter(|w| w.works()).collect();
        let k = able.iter().position(|w| *w == self.usable()).unwrap_or(0) as i32;
        able[(k + d).clamp(0, able.len() as i32 - 1) as usize]
    }
    fn works(self) -> bool {
        match self {
            Way::Plain => true,
            Way::Fsr => !DEAD[0].load(Relaxed),
            #[cfg(feature = "dlss")]
            Way::Dlss => crate::dlss::READY.load(Relaxed) && !DEAD[1].load(Relaxed),
            #[cfg(not(feature = "dlss"))]
            Way::Dlss => false,
        }
    }
    /// 窓の大きさが変わった。前の大きさで失敗したものを、もう一度試す。
    pub fn retry() {
        DEAD.iter().for_each(|d| d.store(false, Relaxed));
    }
    fn give_up(self) {
        match self {
            Way::Plain => {}
            Way::Fsr => DEAD[0].store(true, Relaxed),
            Way::Dlss => DEAD[1].store(true, Relaxed),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Way::Plain => "標準",
            Way::Fsr => "FSR 3.1",
            Way::Dlss => "DLSS",
        }
    }
    /// この環境で使えないものは、次に良いものへ替える。
    pub fn usable(self) -> Self {
        [self, Way::Fsr].into_iter().find(|w| w.works()).filter(|_| self != Way::Plain).unwrap_or_default()
    }
}

/// DLSS で選べるモデル：名前と、SDK の番号（`NVSDK_NGX_DLSS_Hint_Render_Preset`）。どれも Transformer 方式。
/// K は SDK の既定で、いちばん軽い。L と M は、動いているときの地面や葉がくっきりし、点も少ないが、1440p で約1.5〜2ms重い。
/// L と M は見分けがつかず、M のほうが軽い。E と F はずっと軽いが、廃止が決まっているので使わない
pub const MODELS: [(&str, u32); 3] = [("K", 11), ("L", 12), ("M", 13)];

/// 3D のカメラに付けると、TAA の代わりに働く。
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Upscaler {
    pub way: Way,
    /// DLSS のモデル（[`MODELS`] の番号）
    #[cfg_attr(not(feature = "dlss"), allow(dead_code))]
    pub model: u8,
    /// できあがりの絵（画面と同じ大きさ）
    pub full: Handle<Image>,
    /// それを、描く大きさへ縮めたもの。光のにじみを掛ける前の絵
    pub small: Handle<Image>,
    pub near: f32,
    pub fov: f32,
    /// 直前のコマからの時間（ミリ秒）
    pub dt: f32,
    /// 世界が入れ替わるたびに変わる。変わったら過去のコマを捨てる
    pub epoch: u32,
}
impl Upscaler {
    pub fn new(way: Way, model: u8, full: Handle<Image>, small: Handle<Image>) -> Self {
        Self { way, model, full, small, near: 0.1, fov: 1.0, dt: 16.7, epoch: 0 }
    }
}

pub struct UpscalerPlugin;
impl Plugin for UpscalerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ExtractComponentPlugin::<Upscaler>::default()).add_systems(PostUpdate, follow);
        app.sub_app_mut(RenderApp)
            .init_resource::<Engine>()
            .add_systems(RenderStartup, init_shrink)
            .add_systems(Render, jitter.in_set(RenderSystems::PrepareViews))
            .add_systems(Core3d, upscale.in_set(Core3dSystems::EarlyPostProcess));
    }
    #[cfg(feature = "dlss")]
    fn finish(&self, app: &mut App) {
        crate::dlss::open(app);
    }
}

fn follow(time: Res<Time<Real>>, sim: Option<Res<crate::sim::Sim>>, mut cams: Query<(&mut Upscaler, &Projection), With<MainCamera>>) {
    for (mut u, p) in &mut cams {
        if let Projection::Perspective(p) = p {
            (u.near, u.fov) = (p.near, p.fov);
        }
        u.dt = (time.delta_secs() * 1000.0).clamp(1.0, 100.0);
        u.epoch = sim.as_ref().map_or(0, |s| s.epoch);
    }
}

/// 描く位置を、コマごとに1画素より小さくずらす。
fn jitter(frame: Res<FrameCount>, images: Res<RenderAssets<GpuImage>>, mut q: Query<(&Upscaler, &mut TemporalJitter), With<Camera3d>>) {
    for (u, mut j) in &mut q {
        let (Some(a), Some(b)) = (images.get(&u.small), images.get(&u.full)) else { continue };
        let n = fsr::ffx_fsr3_upscaler_get_jitter_phase_count(a.texture.width() as i32, b.texture.width() as i32).max(if u.way == Way::Dlss { 32 } else { 8 });
        if let Ok((x, y)) = fsr::ffx_fsr3_upscaler_get_jitter_offset((frame.0 % n as u32) as i32, n) {
            j.offset = Vec2::new(x, y);
        }
    }
}

/// FSR の本体。1つの大きさの組に1つ。
struct Fsr {
    backend: Rc<RefCell<FfxWgpuBackend>>,
    context: fsr::FfxFsr3UpscalerContext,
    /// 段の間で受け渡す絵：近い側の深さ、近い側の動き、前のコマの深さ
    shared: [(Texture, FfxResourceDescription); 3],
    size: [UVec2; 2],
}

/// 1コマ分の材料。
pub struct Inputs<'a> {
    pub color: &'a TextureView,
    pub depth: &'a TextureView,
    pub motion: &'a TextureView,
    pub out: &'a TextureView,
    pub jitter: Vec2,
}

/// GPU への命令を組み立てる側。中身は1つの描画スレッドからしか触らないよう、鍵を掛けて持つ。
#[derive(Resource, Default)]
struct Engine(Mutex<Slot>);
#[derive(Default)]
struct Slot {
    fsr: Option<Fsr>,
    #[cfg(feature = "dlss")]
    dlss: Option<crate::dlss::Dlss>,
    /// `shrink` 用のバインドグループキャッシュ（出力 TextureViewId が変わったときだけ作り直す）
    shrink_bg: Option<(TextureViewId, BindGroup)>,
    /// 直前のコマの、世界の番号と目の位置
    last: Option<(u32, Vec3)>,
}
// SAFETY: `Fsr` の中の `Rc` は、どれも同じ `Fsr` の中だけで共有していて、外へは渡さない。
// `Slot` は `Mutex` の中にあり、触るのはいつも1つのスレッドだけなので、数え上げが同時に動くことはない。
#[allow(unsafe_code)]
unsafe impl Send for Slot {}

impl Fsr {
    fn new(device: &RenderDevice, size: [UVec2; 2]) -> Result<Self, String> {
        let d = device.wgpu_device();
        let (backend, interface) = sp_fidelity_wgpu::ffx_get_interface_wgpu(d);
        let dim = |v: UVec2| FfxDimensions2D { width: v.x, height: v.y };
        let mut context = fsr::FfxFsr3UpscalerContext::default();
        let e = |e| format!("{e:?}");
        fsr::ffx_fsr3_upscaler_context_create(
            &mut context,
            &fsr::FfxFsr3UpscalerContextDescription {
                flags: fsr::FFX_FSR3UPSCALER_ENABLE_HIGH_DYNAMIC_RANGE | fsr::FFX_FSR3UPSCALER_ENABLE_DEPTH_INVERTED | fsr::FFX_FSR3UPSCALER_ENABLE_DEPTH_INFINITE,
                max_render_size: dim(size[0]),
                max_upscale_size: dim(size[1]),
                fp_message: None,
                backend_interface: interface,
            },
        )
        .map_err(e)?;
        let s = fsr::ffx_fsr3_upscaler_get_shared_resource_descriptions(&context).map_err(e)?;
        let make = |r: &FfxCreateResourceDescription<'_>| Ok::<_, String>((Texture::from(backend.borrow().ffx_create_texture_wgpu(FfxEffect::Fsr3Upscaler, r).map_err(e)?), r.resource_description));
        let shared = [make(&s.dilated_depth)?, make(&s.dilated_motion_vectors)?, make(&s.reconstructed_prev_nearest_depth)?];
        Ok(Self { backend, context, shared, size })
    }

    fn run(&mut self, ctx: &mut RenderContext, u: &Upscaler, i: &Inputs, reset: bool) -> Result<(), String> {
        let encoder = ctx.render_device().wgpu_device().create_command_encoder(&CommandEncoderDescriptor { label: Some("fsr") });
        let (list, input) = {
            let mut b = self.backend.borrow_mut();
            let list = b.ffx_get_command_list_wgpu(encoder);
            let mut tex = |t: &TextureView, name, state| b.ffx_get_resource_wgpu(t.texture(), name, state);
            let input = [
                tex(i.color, "color", FFX_RESOURCE_STATE_COMPUTE_READ),
                tex(i.depth, "depth", FFX_RESOURCE_STATE_COMPUTE_READ),
                tex(i.motion, "motion", FFX_RESOURCE_STATE_COMPUTE_READ),
                tex(i.out, "output", FFX_RESOURCE_STATE_UNORDERED_ACCESS),
            ];
            (list, input)
        };
        let [dilated_depth, dilated_motion_vectors, reconstructed_prev_nearest_depth] =
            self.shared.each_ref().map(|(t, d)| self.backend.borrow_mut().ffx_get_described_resource_wgpu(t, *d, "shared", FFX_RESOURCE_STATE_UNORDERED_ACCESS));
        let [color, depth, motion_vectors, output] = input;
        let [small, full] = self.size;
        let r = fsr::ffx_fsr3_upscaler_context_dispatch(
            &mut self.context,
            &fsr::FfxFsr3UpscalerDispatchDescription {
                command_list: list,
                color,
                depth,
                motion_vectors,
                dilated_depth,
                dilated_motion_vectors,
                reconstructed_prev_nearest_depth,
                output,
                // Bevy は奥行きの列へ足すので、画面での向きが逆になる
                jitter_offset: FfxFloatCoords2D { x: -i.jitter.x, y: -i.jitter.y },
                // 動きの情報は「今 − 前」の画面の割合。FSR は「前 − 今」の画素数を待っている
                motion_vector_scale: FfxFloatCoords2D { x: -(small.x as f32), y: -(small.y as f32) },
                render_size: FfxDimensions2D { width: small.x, height: small.y },
                upscale_size: FfxDimensions2D { width: full.x, height: full.y },
                // 輪郭は、画面へ出すときに締める（present.wesl）
                enable_sharpening: false,
                frame_time_delta: u.dt,
                pre_exposure: 1.0,
                reset,
                camera_near: f32::MAX,
                camera_far: u.near,
                camera_fov_angle_vertical: u.fov,
                view_space_to_meters_factor: 1.0,
                ..default()
            },
        );
        let mut b = self.backend.borrow_mut();
        let encoder = b.ffx_take_command_list_wgpu(list).ok_or("命令の列が戻りません")?;
        r.map_err(|e| format!("{e:?}"))?;
        match b.take_job_error() {
            Some(e) => Err(format!("{e:?}")),
            None => {
                ctx.add_command_buffer(encoder.finish());
                Ok(())
            }
        }
    }
}

/// できた絵を縮めて、カメラの絵と、にじみを掛ける前の控えの、2枚へ書く。
#[derive(Resource)]
struct Shrink {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    pipeline: CachedRenderPipelineId,
}

fn init_shrink(mut commands: Commands, device: Res<RenderDevice>, cache: Res<PipelineCache>, full: Res<FullscreenShader>, assets: Res<AssetServer>) {
    let layout = BindGroupLayoutDescriptor::new(
        "shrink",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (texture_2d(TextureSampleType::Float { filterable: true }), sampler(SamplerBindingType::Filtering))),
    );
    let sampler = device.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() });
    let target = Some(ColorTargetState { format: TextureFormat::Rgba16Float, blend: None, write_mask: ColorWrites::ALL });
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("shrink".into()),
        layout: vec![layout.clone()],
        vertex: full.to_vertex_state(),
        fragment: Some(FragmentState { shader: assets.load("shaders/shrink.wesl"), targets: vec![target.clone(), target], ..default() }),
        ..default()
    });
    commands.insert_resource(Shrink { layout, sampler, pipeline });
}

fn upscale(
    view: ViewQuery<(&Upscaler, &TemporalJitter, &ExtractedView, &ViewTarget, &ViewPrepassTextures)>,
    images: Res<RenderAssets<GpuImage>>,
    engine: Res<Engine>,
    shrink: Option<Res<Shrink>>,
    cache: Res<PipelineCache>,
    #[cfg(feature = "dlss")] kit: crate::dlss::Kit,
    mut ctx: RenderContext,
) {
    let (u, jitter, at, target, pre) = view.into_inner();
    let (Some(full), Some(small), Some(shrink), Some(depth), Some(motion)) = (images.get(&u.full), images.get(&u.small), shrink, &pre.depth, &pre.motion_vectors) else { return };
    let Some(pipeline) = cache.get_render_pipeline(shrink.pipeline) else { return };
    let device = ctx.render_device().clone();
    let size = [small, full].map(|i| UVec2::new(i.texture.width(), i.texture.height()));
    if (pre.size.width, pre.size.height) != (size[0].x, size[0].y) {
        return; // 窓の大きさが変わった直後
    }
    let mut slot = engine.0.lock().unwrap_or_else(|e| e.into_inner());
    if !u.way.works() {
        return;
    }
    // 目が大きく飛んだときと、世界が入れ替わったときは、過去のコマを使わない
    let eye = at.world_from_view.translation();
    let reset = slot.last.replace((u.epoch, eye)).is_none_or(|(e, p)| e != u.epoch || p.distance(eye) > 6.0);
    let inputs = Inputs {
        color: target.main_texture_view(),
        depth: &depth.texture.default_view,
        motion: &motion.texture.default_view,
        out: &full.texture_view,
        jitter: jitter.offset,
    };
    let clock = ctx.diagnostic_recorder();
    let clock = clock.as_deref();
    let span = clock.time_span(ctx.command_encoder(), "upscale");
    let slot = &mut *slot;
    let done = match u.way {
        #[cfg(feature = "dlss")]
        Way::Dlss => {
            slot.fsr = None;
            if slot.dlss.as_ref().is_none_or(|d| d.size != size || d.model != u.model) {
                slot.dlss = None;
            }
            match &mut slot.dlss {
                Some(d) => Ok(d),
                none => crate::dlss::Dlss::new(&kit, &device, size, u.model).map(|d| none.insert(d)),
            }
            .and_then(|d| d.run(&kit, &mut ctx, u, &inputs, reset))
        }
        _ => {
            #[cfg(feature = "dlss")]
            {
                slot.dlss = None;
            }
            if slot.fsr.as_ref().is_none_or(|f| f.size != size) {
                slot.fsr = None;
            }
            match &mut slot.fsr {
                Some(f) => Ok(f),
                none => Fsr::new(&device, size).map(|f| none.insert(f)),
            }
            .and_then(|f| f.run(&mut ctx, u, &inputs, reset))
        }
    };
    span.end(ctx.command_encoder());
    if let Err(e) = done {
        error!("{} が使えません：{e}", u.way.name());
        u.way.give_up();
        return;
    }
    let write = target.post_process_write();
    let full_view_id = full.texture_view.id();
    let group = match &slot.shrink_bg {
        Some((id, bg)) if *id == full_view_id => bg,
        _ => {
            let bg = device.create_bind_group("shrink", &cache.get_bind_group_layout(&shrink.layout), &BindGroupEntries::sequential((&full.texture_view, &shrink.sampler)));
            &slot.shrink_bg.insert((full_view_id, bg)).1
        }
    };
    let to = |view| Some(RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: Operations::default() });
    let span = clock.time_span(ctx.command_encoder(), "shrink");
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor { label: Some("shrink"), color_attachments: &[to(write.destination), to(&small.texture_view)], ..default() });
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
    drop(pass);
    span.end(ctx.command_encoder());
}
