//! NVIDIA DLSS での拡大。`--features dlss` を付けて組み立てたときだけ入る。
//!
//! Bevy にも DLSS の部品があるが、カメラの絵の片隅へ描く方式で、霧、SSAO、接触影が対応していない。
//! ここでは FSR と同じ差し込み口（upscaler.rs）から直接呼ぶ。
//! NVIDIA の GPU でないとき、ドライバーや DLL が無いときは、`READY` が立たず、選べないだけで済む。

use crate::upscaler::{Inputs, MODELS, Upscaler};
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    render::{
        RenderApp,
        renderer::{
            RenderAdapter, RenderContext, RenderDevice, RenderQueue,
            raw_vulkan_init::{AdditionalVulkanFeatures, RawVulkanInitSettings},
        },
    },
};
use dlss_wgpu::{
    DlssFeatureFlags, DlssPerfQualityMode, DlssSdk, FeatureSupport,
    super_resolution::{DlssSuperResolution, DlssSuperResolutionExposure, DlssSuperResolutionRenderParameters},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};

/// この環境で DLSS が使えるとわかった。
pub static READY: AtomicBool = AtomicBool::new(false);

/// DLSS に名乗る、このゲームの番号。
const ID: uuid::Uuid = uuid::uuid!("e020c693-3117-40db-8ac0-1f43afc63dc0");

/// 使えることの目印。
struct Able;

/// 描画の準備より先に入れて、DLSS が要る Vulkan の拡張を足す。
pub struct InitPlugin;
impl Plugin for InitPlugin {
    fn build(&self, app: &mut App) {
        let mut set = app.world_mut().get_resource_or_init::<RawVulkanInitSettings>();
        // SAFETY: 拡張を足すだけで、減らさない。足すのは、その環境が持っていると確かめられたものだけ
        #[allow(unsafe_code)]
        unsafe {
            set.add_create_instance_callback(|args, found| {
                let mut s = FeatureSupport::default();
                if dlss_wgpu::register_instance_extensions(ID, args, &mut s).is_ok() && s.super_resolution_supported {
                    found.insert::<Able>();
                }
            });
            set.add_create_device_callback(|args, adapter, found| {
                let mut s = FeatureSupport::default();
                if dlss_wgpu::register_device_extensions(ID, args, adapter, &mut s).is_err() || !s.super_resolution_supported {
                    found.remove::<Able>();
                }
            });
        }
    }
}

#[derive(Resource)]
struct Sdk(Arc<Mutex<DlssSdk>>);

/// 描画の装置ができたあとに呼ぶ。
pub fn open(app: &mut App) {
    let world = app.sub_app_mut(RenderApp).world_mut();
    if !world.get_resource::<AdditionalVulkanFeatures>().is_some_and(|f| f.has::<Able>()) {
        info!("DLSS：この GPU とドライバーでは使えません");
        return;
    }
    let device = world.resource::<RenderDevice>().wgpu_device().clone();
    match DlssSdk::new(ID, device.clone()) {
        Ok(sdk) => {
            world.insert_resource(Sdk(sdk));
            READY.store(true, Relaxed);
        }
        Err(e) => {
            info!("DLSS：用意できません（{e}）");
            // dlss_wgpu 6.0.1 は、失敗したとき NVIDIA 側の後始末をしない。先に装置が消えると終了のときに落ちるので、最後まで残す
            std::mem::forget(device);
        }
    }
}

/// 描画の段が DLSS を呼ぶのに要るもの。
#[derive(SystemParam)]
pub struct Kit<'w> {
    sdk: Option<Res<'w, Sdk>>,
    adapter: Res<'w, RenderAdapter>,
    queue: Res<'w, RenderQueue>,
}

/// DLSS の本体。大きさの組とモデルが変わったら作り直す。
pub struct Dlss {
    context: DlssSuperResolution,
    pub size: [UVec2; 2],
    pub model: u8,
}
impl Dlss {
    pub fn new(kit: &Kit, device: &RenderDevice, size: [UVec2; 2], model: u8) -> Result<Self, String> {
        let sdk = kit.sdk.as_ref().ok_or("DLSS が用意できていません")?;
        // 描く大きさの比率に最も近いモードを選ぶ（速さ優先の 0.5 倍などでも最適な内部設定になる）
        let ratio = size[0].x as f32 / size[1].x.max(1) as f32;
        let mode = if size[0] == size[1] {
            DlssPerfQualityMode::Dlaa
        } else if ratio >= 0.62 {
            DlssPerfQualityMode::Quality
        } else if ratio >= 0.54 {
            DlssPerfQualityMode::Balanced
        } else {
            DlssPerfQualityMode::Performance
        };
        let flags = DlssFeatureFlags::LowResolutionMotionVectors | DlssFeatureFlags::InvertedDepth | DlssFeatureFlags::HighDynamicRange | DlssFeatureFlags::AutoExposure;
        let (name, preset) = MODELS[model as usize % MODELS.len()];
        sdk.0.lock().unwrap_or_else(|e| e.into_inner()).set_render_preset(preset);
        let context = DlssSuperResolution::new(size[1].to_array(), mode, flags, Arc::clone(&sdk.0), device.wgpu_device(), &kit.queue).map_err(|e| e.to_string())?;
        let range = context.render_resolution_range();
        let (lo, hi) = (UVec2::from(*range.start()), UVec2::from(*range.end()));
        info!("DLSS：{}→{}、モデル {name}（受け取れる大きさ {lo}〜{hi}）", size[0], size[1]);
        if size[0].cmplt(lo).any() || size[0].cmpgt(hi).any() {
            return Err(format!("{} は DLSS が受け取れる大きさの外です", size[0]));
        }
        Ok(Self { context, size, model })
    }

    pub fn run(&mut self, kit: &Kit, ctx: &mut RenderContext, _: &Upscaler, i: &Inputs, reset: bool) -> Result<(), String> {
        let small = self.size[0];
        let done = self
            .context
            .render(
                DlssSuperResolutionRenderParameters {
                    color: i.color,
                    depth: i.depth,
                    motion_vectors: i.motion,
                    exposure: DlssSuperResolutionExposure::Automatic,
                    bias: None,
                    dlss_output: i.out,
                    reset,
                    // 向きの約束は FSR と同じ（upscaler.rs）
                    jitter_offset: (-i.jitter).to_array(),
                    partial_texture_size: Some(small.to_array()),
                    motion_vector_scale: Some((-small.as_vec2()).to_array()),
                },
                ctx.command_encoder(),
                &kit.adapter,
            )
            .map_err(|e| e.to_string())?;
        ctx.add_command_buffer(done);
        Ok(())
    }
}
