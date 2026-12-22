//! 見本の工事。撮影、計測、記録の見本に使う。遊ぶときと同じ命令だけで地形を変える。

use crate::sim::{Sim, dir_g, dir2_g, feature_point, from_g, len_g, to_g};
use bevy::prelude::*;
use sim_core::*;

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

/// 起点から `to` m の割合まで掘り進める。
pub fn dig_tunnel(sim: &mut Sim, to: f32, shotcrete: bool) {
    let l = Line::new(sim);
    let d = l.dir();
    let end = l.len() * to;
    // 出口は、起点の横の沢。掘った土で埋め立てる
    let side = feature_point(sim.feat.start) + Vec3::new(10.0, 0.0, 0.0);
    sim.push(0, 0, EditKind::Outlet { at: to_g(Vec3::new(side.x, sim.surface(side.x, side.z) + 6.0, side.z)) });
    let mut s = 4.0;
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
                sim.step();
            }
        }
        s += 0.8;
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

#[allow(unused)]
pub fn show(p: [i32; 3]) -> Vec3 {
    from_g(p)
}
