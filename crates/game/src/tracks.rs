//! 履帯の跡。土に残る板の模様を、見た目だけの表に書く。地形には何も返さない。
//!
//! 1マス（25cm）ごとに「進む向き、板の位相、跡の中心からの横の距離、濃さ」を持つ。
//! シェーダーが画素ごとに計算し直すので、輪郭はマスの形にならない。

use crate::ground::{GroundMaterials, Uploads};
use crate::machines::{Kind, Machines, Pose, SHOE, wrap};
use crate::sim::Sim;
use bevy::prelude::*;
use std::f32::consts::TAU;

pub struct TracksPlugin;
impl Plugin for TracksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Tracks>().add_systems(Update, press.run_if(resource_exists::<Sim>).run_if(resource_exists::<GroundMaterials>));
    }
}

/// 跡を書き込む範囲の、中心からの横幅（m）。跡の幅より1マスぶん広い
const REACH: f32 = 0.5;

#[derive(Resource, Default)]
struct Tracks {
    n: usize,
    epoch: u32,
    data: Vec<[u8; 4]>,
    /// 重機ごとの、最後に書いた姿勢
    last: Vec<Pose>,
}

/// 変わった範囲（マス）
#[derive(Clone, Copy)]
struct Area([usize; 4]);
impl Area {
    const NONE: Self = Self([usize::MAX, usize::MAX, 0, 0]);
    fn add(&mut self, x: usize, z: usize) {
        let a = &mut self.0;
        *a = [a[0].min(x), a[1].min(z), a[2].max(x), a[3].max(z)];
    }
}

impl Tracks {
    /// `at` を中心とする円の中のマスを順に渡す。
    fn around(&mut self, at: Vec2, r: f32, area: &mut Area, mut f: impl FnMut(Vec2, &mut [u8; 4]) -> bool) {
        let top = Vec2::splat(self.n as f32 - 1.0);
        let lo = ((at - r) * 4.0).clamp(Vec2::ZERO, top).as_uvec2();
        let hi = ((at + r) * 4.0).clamp(Vec2::ZERO, top).as_uvec2();
        for z in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                if f(Vec2::new(x as f32, z as f32) / 4.0 - at, &mut self.data[z as usize * self.n + x as usize]) {
                    area.add(x as usize, z as usize);
                }
            }
        }
    }
}

fn press(sim: Res<Sim>, machines: Res<Machines>, ground: Res<GroundMaterials>, mut t: ResMut<Tracks>, mut up: ResMut<Uploads>) {
    let n = sim.world.terrain.size;
    if t.n != n || t.epoch != sim.epoch {
        *t = Tracks { n, epoch: sim.epoch, data: vec![[0; 4]; n * n], last: vec![] };
        up.push(&ground.tracks, [0; 3], [n as u32, n as u32, 1], n as u32 * 4, vec![0; n * n * 4]);
    }
    if t.last.len() != machines.0.len() {
        t.last = machines.0.iter().map(|m| m.pose).collect();
    }
    for (i, m) in machines.0.iter().enumerate() {
        let from = t.last[i];
        let go = m.pose.pos.distance(from.pos);
        // 置き直されたときは、間をつながない
        if go > 4.0 {
            t.last[i] = m.pose;
            continue;
        }
        if go < 0.04 && wrap(m.pose.yaw - from.yaw).abs() < 0.02 {
            continue;
        }
        t.last[i] = m.pose;
        let mut area = Area::NONE;
        // 刃や爪が動かした土の上の跡は消える
        if let Some(c) = m.contact {
            let r = match m.kind {
                Kind::Dozer => 2.0,
                Kind::Paver => 2.7,
                _ => 0.9,
            };
            t.around(c.xz(), r, &mut area, |q, v| {
                let hit = v[3] > 0 && q.length() < r;
                if hit {
                    v[3] = 0;
                }
                hit
            });
        }
        let f = (Quat::from_rotation_y(m.pose.yaw) * Vec3::NEG_Z).xz();
        let r = Vec2::new(-f.y, f.x);
        let [gauge, half, _] = m.track();
        let turn = (f.y.atan2(f.x) / TAU).rem_euclid(1.0);
        for (k, s) in [-1.0, 1.0].into_iter().enumerate() {
            let at = m.pose.pos.xz() + r * s * gauge / 2.0;
            let y = m.pose.pos.y;
            // 宙に浮いている側は跡を付けない
            if (sim.ground(Vec3::new(at.x, y + 0.8, at.y)) - y).abs() > 0.5 {
                continue;
            }
            let gone = m.j.track[k];
            t.around(at, half + REACH, &mut area, |q, v| {
                let (along, side) = (q.dot(f), q.dot(r));
                if along.abs() > half || side.abs() > REACH {
                    return false;
                }
                let phase = ((gone + along) / SHOE).rem_euclid(1.0);
                *v = [(turn * 256.0) as u8, (phase * 256.0) as u8, ((side / REACH * 0.5 + 0.5) * 255.0).round() as u8, 255];
                true
            });
        }
        let [x0, z0, x1, z1] = area.0;
        if x0 <= x1 {
            let w = x1 - x0 + 1;
            let bytes = (z0..=z1).flat_map(|z| t.data[z * n + x0..=z * n + x1].iter().flatten().copied()).collect();
            up.push(&ground.tracks, [x0 as u32, z0 as u32, 0], [w as u32, (z1 - z0 + 1) as u32, 1], w as u32 * 4, bytes);
        }
    }
}
