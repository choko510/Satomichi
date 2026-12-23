//! 描く準備（シェーダーの組み立て）が終わったかを見張る。
//! 終わる前に見せると、地面が真っ黒に抜けて見えるため、読み込みの画面をそのまま続ける。

use bevy::{
    prelude::*,
    render::{Render, RenderApp, render_resource::PipelineCache},
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

/// 起動した時刻。
pub static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// 準備を待っている数。描画側の世界と共有する。
#[derive(Resource, Clone, Default)]
struct Left(Arc<AtomicUsize>);

#[derive(Resource, Default)]
pub struct Warm {
    calm: u32,
    /// 続けて何コマも待ちがなく、描ける
    pub ready: bool,
    /// 準備ができたら開く画面
    pub next: Option<crate::ui::Page>,
    waited: f32,
}

pub struct WarmPlugin;
impl Plugin for WarmPlugin {
    fn build(&self, app: &mut App) {
        let left = Left::default();
        app.insert_resource(left.clone()).init_resource::<Warm>().add_systems(Update, watch);
        if let Some(r) = app.get_sub_app_mut(RenderApp) {
            r.insert_resource(left).add_systems(Render, |c: Res<PipelineCache>, l: Res<Left>| l.0.store(c.waiting_pipelines().count(), Relaxed));
        }
    }
}

fn watch(left: Res<Left>, forest: Option<Res<crate::foliage::Forest>>, mut w: ResMut<Warm>, mut ui: ResMut<crate::ui::Ui>, time: Res<Time<Real>>) {
    let Some(forest) = forest else { return };
    let done = forest.ready && left.0.load(Relaxed) == 0;
    w.calm = if done { w.calm + 1 } else { 0 };
    w.ready = w.calm > 12;
    w.waited += time.delta_secs().min(0.1);
    // 何かの理由で終わらないときも、1分で始める
    if (w.ready || w.waited > 60.0)
        && let Some(p) = w.next.take()
    {
        info!("描く準備 {:.2}秒 起動から {:.2}秒", w.waited, START.get().map_or(0.0, |t| t.elapsed().as_secs_f32()));
        ui.page = p;
    }
}
