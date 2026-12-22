//! 見本の工事。撮影、計測、記録の見本に使う。遊ぶときと同じ命令だけで地形を変える。

use crate::sim::{Sim, dir_g, dir2_g, feature_point, len_g, to_g};
use bevy::prelude::*;
use sim_core::{EditKind, Shape, Sink, World};

/// 道の中心線を、起点から `s` m 進んだところ。
pub struct Line {
    pub a: Vec3,
    pub b: Vec3,
}
impl Line {
    pub fn new(sim: &Sim) -> Self {
        Self { a: feature_point(sim.feat.start), b: feature_point(sim.feat.goal) }
    }
    pub fn len(&self) -> f32 {
        self.a.distance(self.b)
    }
    pub fn at(&self, s: f32) -> Vec3 {
        self.a.lerp(self.b, s / self.len())
    }
    pub fn dir(&self) -> Vec3 {
        (self.b - self.a).normalize()
    }
}

/// トンネルの断面。幅 7m、高さ 5.6m の、上が丸い形。
pub fn bore(p: Vec3, dir: Vec3) -> Shape {
    let right = dir.cross(Vec3::Y).normalize();
    Shape {
        center: to_g(p + Vec3::Y * 2.75),
        ax: dir_g(right),
        az: dir_g(dir),
        half: [len_g(1.5), len_g(0.8), len_g(0.6)],
        round: len_g(2.0),
    }
}

/// コンベアの出口を、起点と置き場の間の沢でいちばん低いところへ動かす。埋まったら横の捨て場へ。
fn move_outlet(sim: &mut Sim) {
    let l = Line::new(sim);
    let mut best = (0.0, None);
    for i in 0..12 {
        for j in -3..=3 {
            let p = l.at(3.0 + i as f32 * 2.0) + Vec3::Z * j as f32 * 1.6;
            let d = p.y - 0.4 - sim.surface(p.x, p.z);
            if d > best.0 {
                best = (d, Some(p));
            }
        }
    }
    let p = best.1.unwrap_or(l.at(8.0) + Vec3::Z * 26.0);
    sim.push(0, 0, EditKind::Outlet { at: to_g(Vec3::new(p.x, sim.surface(p.x, p.z) + 3.0, p.z)) });
}

/// 起点から `to` m の割合まで掘り進める。
pub fn dig_tunnel(sim: &mut Sim, to: f32, shotcrete: bool) {
    let l = Line::new(sim);
    let d = l.dir();
    let end = l.len() * to;
    let mut s = 24.0;
    while s < end {
        let p = l.at(s);
        if sim.surface(p.x, p.z) > p.y + 0.3 {
            for _ in 0..7 {
                sim.push(0, 0, EditKind::Dig { shape: bore(p, d), power: 3000, sink: Sink::Conveyor });
                sim.step();
            }
            if shotcrete && s < end - 14.0 {
                for h in [1.5, 4.5] {
                    sim.push(0, 0, EditKind::Shotcrete { at: to_g(p - d * 5.0 + Vec3::Y * h), radius: len_g(4.6) });
                }
            }
        }
        move_outlet(sim);
        sim.step();
        s += 0.8;
    }
    // 残りのずりを出し切る
    while sim.world.conveyor.queue > 0 {
        if sim.world.tick % 20 == 0 {
            move_outlet(sim);
        }
        sim.step();
    }
}

/// 土を盛り、ならして、舗装する。
pub fn build_road(sim: &mut Sim) {
    let l = Line::new(sim);
    let d = l.dir();
    let dir = dir2_g(Vec2::new(d.x, d.z).normalize());
    let mut s = -2.0;
    while s < l.len() + 2.0 {
        let p = l.at(s);
        sim.push(
            0,
            3,
            EditKind::Pave { at: to_g(p), dir, half: [len_g(2.6), len_g(0.6)], grade: (d.y * 1024.0) as i16 },
        );
        sim.step();
        s += 0.5;
    }
}

pub fn settle(sim: &mut Sim, max: u32) {
    for _ in 0..max {
        sim.step();
        if sim.world.terrain.active_count() == 0 && sim.world.conveyor.queue == 0 {
            break;
        }
    }
}

/// 見本の工事を終えた世界。撮影のたびに計算しないよう、結果を保存しておく。
/// 計算を変えたときは `--fresh` で作り直す。
pub fn finished(world: World, feat: sim_core::worldgen::Features, fresh: bool) -> Sim {
    let path = std::path::Path::new("shots/work/demo.sav");
    let base = world.terrain.clone();
    let first = base.clone();
    if !fresh && let Ok(b) = std::fs::read(path) {
        match World::load(&b, base) {
            Ok(mut w) => {
                w.terrain.dirty.fill(true);
                let mut s = Sim::new(w, feat);
                s.base = first.into();
                return s;
            }
            Err(e) => warn!("見本を読めないので作り直します: {e}"),
        }
    }
    let mut s = Sim::new(world, feat);
    dig_tunnel(&mut s, 0.72, true);
    settle(&mut s, 3000);
    let _ = std::fs::create_dir_all("shots/work");
    let _ = std::fs::write(path, s.world.save());
    s
}

/// 撮影用に、重機と作業灯を並べる。
pub fn stage(sim: &Sim, fleet: &mut crate::machines::Machines) -> crate::player::Placed {
    let l = Line::new(sim);
    let d = l.dir();
    let r = d.cross(Vec3::Y);
    let yaw = f32::atan2(-d.x, -d.z);
    let floor = |p: Vec3| p.with_y(sim.ground(p + Vec3::Y * 1.2));
    let face = l.len() * 0.72;
    for m in &mut fleet.0 {
        m.driver = Some(100 + m.kind as u8);
        match m.kind {
            crate::machines::Kind::Digger => m.place(floor(l.at(face - 5.2)), yaw),
            crate::machines::Kind::Shovel => m.place(floor(l.at(33.0) + r * 5.5), yaw + 0.5),
            crate::machines::Kind::Dozer => m.place(floor(l.at(26.0) - r * 4.0), yaw + 2.9),
            crate::machines::Kind::Paver => m.place(floor(l.at(36.0) - r * 8.0), yaw + 0.3),
        }
    }
    let mut placed = crate::player::Placed::default();
    let mut s = 56.0;
    let mut side = 1.0;
    while s < face - 8.0 {
        placed.lamps.push((floor(l.at(s) + r * 2.7 * side), yaw + 0.25 * side));
        s += 13.0;
        side = -side;
    }
    placed
}

/// 撮影用の、コンベアの通り道。
pub fn belt(sim: &Sim) -> crate::site::Belt {
    let l = Line::new(sim);
    let mut path = Vec::new();
    let mut s = 20.0;
    while s < l.len() * 0.72 - 10.0 {
        let p = l.at(s);
        path.push(p.with_y(sim.ground(p + Vec3::Y * 1.2)));
        s += 3.0;
    }
    let mut b = crate::site::Belt::default();
    b.path = path;
    b
}

/// 撮影用に、掘削機を動かし続ける人。
pub fn operator(fleet: &crate::machines::Machines) -> crate::player::Player {
    let mut p = crate::player::Player::new(100, fleet.0[0].pose.pos, 0.0);
    p.on = Some(0);
    p.yaw = -0.35;
    p.pitch = 0.05;
    p.input.primary = true;
    p.input.go.y = 0.3;
    p
}

/// 切羽（いちばん奥の面）をなでるように、ドラムを動かし続ける。
pub fn sweep(mut players: ResMut<crate::player::Players>, sim: Option<Res<Sim>>) {
    let Some(sim) = sim else { return };
    let t = sim.world.tick as f32 / 60.0;
    for p in players.0.iter_mut().filter(|p| p.on == Some(0)) {
        p.yaw = (t * 0.55).sin() * 0.62;
        p.pitch = 0.16 + (t * 0.83).sin() * 0.34;
    }
}
