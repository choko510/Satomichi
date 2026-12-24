//! 処理時間の計測（`--bench`）。固定の視点を順に回り、平均と、最も遅い1%のコマを記録する。
//! 掘削機は掘り続けているので、土の計算と作り直しの重さも含む。結果は `bench/latest.md`。

use crate::shots::{View, views};
use crate::sim::Sim;
use crate::sky::{MainCamera, Sky};
use crate::voxels::VoxelView;
use bevy::{
    diagnostic::DiagnosticsStore, prelude::*, render::diagnostic::RenderDiagnosticsPlugin, render::renderer::RenderAdapterInfo, window::PrimaryWindow,
};
use std::fmt::Write;

const SETTLE: f32 = 1.5;
const MEASURE: f32 = 4.0;
/// 時間ではなく、計算した頂点の数
const VERTS: &str = "頂点:";

pub struct BenchPlugin(pub Option<String>);
impl Plugin for BenchPlugin {
    fn build(&self, app: &mut App) {
        // 段ごとの内訳を取ると、それ自体が数ms重い。コマの時間を測るときは `--bench` だけで、内訳は BENCH_DETAIL=1 で見る
        if std::env::var_os("BENCH_DETAIL").is_some() {
            app.add_plugins(RenderDiagnosticsPlugin);
        }
        app.insert_resource(Bench { only: self.0.clone(), vram0: vram(), size: size(), ..default() })
            .add_systems(PostUpdate, run.before(TransformSystems::Propagate))
            .add_systems(FixedPreUpdate, crate::demo::sweep);
    }
}

#[derive(Resource, Default)]
struct Bench {
    only: Option<String>,
    views: Vec<View>,
    i: usize,
    t: f32,
    ready: bool,
    frames: Vec<f32>,
    steps: Vec<f32>,
    /// 描画の段ごとの GPU 時間の合計と回数
    passes: std::collections::BTreeMap<String, (f64, u32)>,
    rows: Vec<(String, [f32; 5])>,
    detail: String,
    all: std::collections::BTreeMap<String, (f64, u32)>,
    vram0: Option<u32>,
    size: UVec2,
}

/// 測る大きさ。`BENCH_SIZE=640x360` のように小さくすると、CPU 側の限界が分かる。
fn size() -> UVec2 {
    let v = std::env::var("BENCH_SIZE").ok();
    v.and_then(|v| v.split_once('x').and_then(|(a, b)| Some(UVec2::new(a.parse().ok()?, b.parse().ok()?)))).unwrap_or(UVec2::new(2560, 1440))
}

/// GPU の使用メモリ（MB）。ほかのソフトの分も含む。NVIDIA 以外では測らない。
fn vram() -> Option<u32> {
    let o = std::process::Command::new("nvidia-smi").args(["--query-gpu=memory.used", "--format=csv,noheader,nounits"]).output().ok()?;
    String::from_utf8_lossy(&o.stdout).lines().next()?.trim().parse().ok()
}

fn run(
    mut b: ResMut<Bench>,
    sim: Option<Res<Sim>>,
    voxels: Res<VoxelView>,
    forest: Option<Res<crate::foliage::Forest>>,
    mut sky: ResMut<Sky>,
    mut cams: Query<&mut Transform, With<MainCamera>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    time: Res<Time<Real>>,
    store: Res<DiagnosticsStore>,
    gpu: Res<RenderAdapterInfo>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(sim) = sim else { return };
    let b = &mut *b;
    for mut w in &mut windows {
        if w.resolution.physical_size() != b.size {
            w.resolution.set_physical_resolution(b.size.x, b.size.y);
        }
    }
    if b.views.is_empty() {
        b.views = views(&sim).into_iter().filter(|v| b.only.as_ref().is_none_or(|o| o.split(',').any(|p| p == v.name))).collect();
    }
    let Some(v) = b.views.get(b.i) else {
        let text = report(b, &gpu.name, windows.iter().next().map_or(b.size, |w| w.resolution.physical_size()));
        let _ = std::fs::create_dir_all("bench");
        let _ = std::fs::rename("bench/latest.md", "bench/before.md");
        if let Err(e) = std::fs::write("bench/latest.md", &text) {
            error!("計測の結果を書けません：{e}");
        }
        println!("{text}");
        exit.write(AppExit::Success);
        return;
    };
    let s = time.elapsed_secs();
    for mut t in &mut cams {
        // 残像の処理や影の作り直しも働くよう、ゆっくり見回しながら測る
        *t = Transform::from_translation(v.eye).looking_at(v.look, Vec3::Y);
        t.rotate_y((s * 1.3).sin() * 0.12);
        let side = t.right();
        t.translation += side * (s * 0.9).sin() * 0.3;
    }
    (sky.hour, sky.ev, sky.instant, sky.mist) = (v.hour, v.ev, true, v.mist);
    let dt = time.delta_secs();
    if !b.ready {
        // 掘り続けているあいだは作り直しが終わらないので、2秒で待つのをやめる
        b.t += dt;
        b.ready = forest.is_some_and(|f| f.ready) && (voxels.is_idle() || b.i > 0 && b.t > 2.0);
        if b.ready {
            b.t = 0.0;
        }
        return;
    }
    b.t += dt;
    // 最初の視点は、シェーダーの準備を待つ分だけ長くする
    let settle = if b.i == 0 { SETTLE + 5.0 } else { SETTLE };
    if b.t < settle {
        return;
    }
    b.frames.push(dt * 1000.0);
    b.steps.push(sim.step_ms);
    for d in store.iter() {
        let p = d.path().as_str();
        if let Some(name) = p.strip_prefix("render/").and_then(|p| p.strip_suffix("/elapsed_gpu").map(str::to_string).or_else(|| p.strip_suffix("/elapsed_cpu").map(|p| format!("cpu:{p}"))).or_else(|| p.strip_suffix("/vertex_shader_invocations").map(|p| format!("{VERTS}{p}"))))
            && let Some(m) = d.measurement()
        {
            for map in [&mut b.passes, &mut b.all] {
                let e = map.entry(name.clone()).or_default();
                e.0 += m.value;
                e.1 += 1;
            }
        }
    }
    if b.t > settle + MEASURE {
        let worst = |v: &mut Vec<f32>| {
            v.sort_by(|a, b| b.total_cmp(a));
            let n = (v.len() / 100).max(1);
            v[..n].iter().sum::<f32>() / n as f32
        };
        let mean = b.frames.iter().sum::<f32>() / b.frames.len() as f32;
        let step = b.steps.iter().sum::<f32>() / b.steps.len() as f32;
        let gpu = b.passes.iter().filter(|(n, _)| !n.starts_with("cpu:") && !n.starts_with(VERTS)).map(|(_, v)| v).map(|(s, n)| s / *n as f64).sum::<f64>().max(0.0) as f32;
        let row = [mean, worst(&mut b.frames), step, worst(&mut b.steps), gpu];
        info!("計測 {} 平均{:.1}ms 遅い1%{:.1}ms", v.name, row[0], row[1]);
        let mut top: Vec<_> = b.passes.iter().map(|(n, (s, c))| (s / *c as f64, n)).filter(|(v, n)| *v > if n.starts_with(VERTS) { 1e5 } else { 0.05 }).collect();
        top.sort_by(|a, b| b.0.total_cmp(&a.0));
        if !top.is_empty() {
            let list: Vec<String> = top.iter().map(|(v, n)| if n.starts_with(VERTS) { format!("{n} {:.1}M", v / 1e6) } else { format!("{n} {v:.2}") }).collect();
            b.detail += &format!("\n- {}: {}", v.name, list.join("、"));
        }
        b.rows.push((v.name.to_string(), row));
        b.frames.clear();
        b.steps.clear();
        b.passes.clear();
        b.i += 1;
        b.ready = false;
    }
}

fn report(b: &Bench, gpu: &str, size: UVec2) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# 計測\n\n- GPU: {gpu}\n- 描画の大きさ: {}×{}（フレーム生成なし、垂直同期なし）", size.x, size.y);
    if let (Some(a), Some(z)) = (b.vram0, vram()) {
        let _ = writeln!(s, "- VRAM: 起動前 {a}MB → 計測の終わり {z}MB（差 {}MB。ほかのソフトの増減も含む）", z as i32 - a as i32);
    }
    let _ = writeln!(s, "- 設計の上限: 16.7ms（60fps）\n\n| 視点 | 平均 ms | 遅い1% ms | fps | 土の計算 平均 | 同 遅い1% | GPU 計 |\n|---|---|---|---|---|---|---|");
    for (n, r) in &b.rows {
        let _ = writeln!(s, "| {n} | {:.1} | {:.1} | {:.0} | {:.2} | {:.2} | {:.1} |", r[0], r[1], 1000.0 / r[0], r[2], r[3], r[4]);
    }
    if b.all.is_empty() {
        return s;
    }
    let mut v: Vec<_> = b.all.iter().filter(|(n, _)| !n.starts_with(VERTS)).map(|(n, (s, c))| (n, s / (*c).max(1) as f64)).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    let _ = writeln!(s, "\n| 描画の段（全視点の平均） | ms |\n|---|---|");
    for (n, ms) in v.iter().take(24) {
        let _ = writeln!(s, "| {n} | {ms:.2} |");
    }
    s + "\n視点ごとの重い段（GPU ms）:\n" + &b.detail + "\n"
}
