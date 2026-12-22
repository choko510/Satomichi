//! 操作の記録の再生（`--replay 道`）。命令から同じ地形を作り直し、記録したときの値と照らし合わせる。

use crate::Args;
use crate::machines::Machines;
use crate::player::Notice;
use crate::sim::{Replay, Sim, from_g};
use crate::sky::MainCamera;
use bevy::prelude::*;
use sim_core::EditKind;

pub struct ReplayPlugin;
impl Plugin for ReplayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Watch>()
            .add_systems(Update, begin.run_if(resource_added::<Sim>))
            .add_systems(FixedPreUpdate, act_out.run_if(resource_exists::<Sim>))
            .add_systems(PostUpdate, (watch, finish).before(TransformSystems::Propagate).run_if(resource_exists::<Sim>));
    }
}

#[derive(Resource, Default)]
struct Watch {
    at: Vec3,
    eye: Vec3,
    done: bool,
}

fn begin(args: Res<Args>, mut sim: ResMut<Sim>, mut time: ResMut<Time<Virtual>>) {
    let Some(path) = &args.replay else { return };
    match Replay::load(std::path::Path::new(path)) {
        // 地形は最初の設定で作ってある。別の設定の記録では、命令が別の山に当たってしまう
        Ok(r) if (r.config.seed, r.config.size) != (sim.world.cfg.seed, sim.world.cfg.size) => {
            error!("{path}：この記録は別の地形（種 {}、広さ {}）のものなので、再生できません", r.config.seed, r.config.size);
        }
        Ok(r) => {
            info!("再生 {path}：{}刻み 命令{}個", r.ticks, r.edits.len());
            sim.world.cfg = r.config;
            sim.replay = Some((r, 0));
        }
        Err(e) => error!("{e}"),
    }
    if args.speed > 0.0 {
        time.set_relative_speed(args.speed);
        time.set_max_delta(std::time::Duration::from_secs_f32(0.25 * args.speed.max(1.0)));
    }
}

/// 記録にある重機の動きをなぞる。見た目だけで、地形には影響しない。
fn act_out(sim: Res<Sim>, mut machines: ResMut<Machines>, mut next: Local<usize>) {
    let Some((r, _)) = &sim.replay else { return };
    while let Some(m) = r.moves.get(*next).filter(|m| m.0 <= sim.world.tick) {
        *next += 1;
        if let Some(q) = machines.0.get_mut(m.1 as usize) {
            q.follow(m.2, m.3);
        }
    }
    for m in &mut machines.0 {
        m.glide();
    }
}

/// 作業しているところを、少し離れて追いかける。
fn watch(sim: Res<Sim>, time: Res<Time>, mut w: ResMut<Watch>, mut cams: Query<&mut Transform, With<MainCamera>>) {
    let Some((r, next)) = &sim.replay else { return };
    let at = r.edits[..*next].iter().rev().take(40).find_map(|e| match e.kind {
        EditKind::Dig { shape, .. } => Some(shape.center),
        EditKind::Blade { at, .. } | EditKind::Pave { at, .. } | EditKind::Dump { at, .. } => Some(at),
        _ => None,
    });
    let at = at.map_or_else(|| crate::sim::feature_point(sim.feat.places[0].yard), from_g);
    let first = w.at == Vec3::ZERO;
    let k = if first { 1.0 } else { 1.0 - (-time.delta_secs() * 1.5).exp() };
    let d = at - w.at;
    w.at += d * k;
    // 来た側へ下がった位置から見る。壁の中に入るときは近づける
    let back = (crate::sim::feature_point(sim.feat.places[0].start) - crate::sim::feature_point(sim.feat.places[0].goal)).normalize();
    let from = w.at + Vec3::Y * 0.6;
    let want = back * 13.0 + Vec3::Y * 2.4;
    let far = crate::machines::ray(&sim, from, want.normalize(), want.length()).map_or(want.length(), |p| (p.distance(from) - 0.6).max(1.0));
    let eye = from + want.normalize() * far;
    let e = eye - w.eye;
    w.eye += e * k;
    for mut t in &mut cams {
        *t = Transform::from_translation(w.eye).looking_at(w.at, Vec3::Y);
    }
}

fn finish(sim: Res<Sim>, args: Res<Args>, mut w: ResMut<Watch>, mut say: MessageWriter<Notice>, mut exit: MessageWriter<AppExit>) {
    if w.done || !sim.replay_done() {
        return;
    }
    w.done = true;
    let Some((r, _)) = &sim.replay else { return };
    let now = sim.world.checksum();
    let same = r.checksum.map(|c| c == now);
    info!("再生の終わり {}刻み 照合値 {now:016x} {}", sim.world.tick, match same {
        Some(true) => "記録と一致",
        Some(false) => "記録と違う",
        None => "（記録に照合値がない）",
    });
    say.write(Notice(if same == Some(false) { "再生の終わり：記録と地形が違います".into() } else { "再生の終わり：記録と同じ地形になりました".into() }));
    // 速さを指定したときは確かめが目的なので、そのまま閉じる
    if args.speed > 0.0 {
        exit.write(if same == Some(false) { AppExit::error() } else { AppExit::Success });
    }
}
