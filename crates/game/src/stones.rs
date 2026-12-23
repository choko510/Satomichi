//! 岩の形と、川の石。どちらも見た目だけで、地形の計算には関わらない。

use crate::props::{Models, PropMat};
use crate::sim::Sim;
use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology, VertexAttributeValues}, prelude::*};
use sim_core::{METER, METER_G};
use std::collections::BTreeMap;

pub struct StonesPlugin;
impl Plugin for StonesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, river.run_if(resource_added::<Models>).run_if(resource_exists::<Sim>));
    }
}

fn rnd(a: i32, b: i32) -> f32 {
    crate::foliage::rnd(a, b, 4099)
}
fn dir(a: i32, b: i32) -> Vec3 {
    let (z, t) = (rnd(a, b) * 2.0 - 1.0, rnd(a, b + 1) * std::f32::consts::TAU);
    let r = (1.0 - z * z).sqrt();
    Vec3::new(r * t.cos(), z, r * t.sin())
}

/// 岩1つ分の形。球をいろいろな向きの平面で切り落とす。`round` が大きいほど、角が水に洗われて丸い。
/// 頂点色は、R くぼみの暗さ、G 角。
pub struct Rock {
    pub pos: Vec<Vec3>,
    pub nor: Vec<Vec3>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}
pub fn rock(seed: i32, detail: u32, round: f32) -> Rock {
    let ball = Sphere::new(1.0).mesh().ico(detail).expect("球");
    let Some(VertexAttributeValues::Float32x3(p)) = ball.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("球の位置") };
    let idx: Vec<u32> = ball.indices().expect("球の面").iter().map(|i| i as u32).collect();
    let planes: Vec<(Vec3, f32)> = (0..15).map(|k| (dir(seed * 31 + k, 1), 0.34 + 0.16 * rnd(seed * 31 + k, 5))).collect();
    let far = |d: Vec3| {
        // いちばん近い平面までの距離。`round` の分だけ、平面どうしの継ぎ目をなめらかにする
        let k = 26.0 - round * 19.0;
        let s: f32 = planes.iter().map(|(n, h)| (-k * h / d.dot(*n).max(0.05)).exp()).sum();
        let r = -s.ln() / k;
        let g = |v: f32| (v * sim_core::METER_G as f32) as i64;
        let q = d * 3.0 + seed as f32 * 5.0;
        let lump = sim_core::noise::fbm(g(q.x) + g(q.z) * 3, g(q.y) + g(q.z), sim_core::METER_G as i64, 3, seed as u32) as f32 / 65536.0;
        r * (1.0 + lump * 0.1)
    };
    let squash = Vec3::new(1.0, 0.62 + 0.25 * rnd(seed, 71), 0.74 + 0.26 * rnd(seed, 72));
    let pos: Vec<Vec3> = p.iter().map(|v| Vec3::from(*v)).map(|d| d * far(d) * squash).collect();
    let mut nor = vec![Vec3::ZERO; pos.len()];
    // 同じ位置の頂点（球の継ぎ目）でも向きがそろうよう、位置でまとめる
    let key = |v: Vec3| (v * 8192.0).round().as_ivec3().to_array();
    let mut sum: BTreeMap<[i32; 3], Vec3> = BTreeMap::new();
    for t in idx.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let n = (b - a).cross(c - a);
        for v in [a, b, c] {
            *sum.entry(key(v)).or_default() += n;
        }
    }
    for (n, p) in nor.iter_mut().zip(&pos) {
        *n = sum[&key(*p)].normalize_or(Vec3::Y);
    }
    // 角：まわりの面との向きの差
    let mut bend = vec![0.0f32; pos.len()];
    for t in idx.as_chunks::<3>().0 {
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (t[i] as usize, t[j] as usize);
            let d = 1.0 - nor[a].dot(nor[b]);
            bend[a] = bend[a].max(d);
            bend[b] = bend[b].max(d);
        }
    }
    let col: Vec<_> = bend.iter().map(|b| [1.0, (b * 6.0).min(1.0), 0.0, 1.0]).collect();
    if round > 0.3 {
        return Rock { pos, nor, col, idx };
    }
    // 割れたばかりの岩は、面ごとに向きをそろえて角を立てる
    let mut out = Rock { pos: vec![], nor: vec![], col: vec![], idx: (0..idx.len() as u32).collect() };
    for t in idx.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let n = (b - a).cross(c - a).normalize_or(Vec3::Y);
        for i in t.map(|i| i as usize) {
            out.pos.push(pos[i]);
            out.nor.push((n + nor[i] * 0.25).normalize_or(n));
            out.col.push(col[i]);
        }
    }
    out
}

#[derive(Default)]
pub struct Heap {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
impl Heap {
    /// `water` は水面の高さ。それより下はぬれて暗い（頂点色の B）。
    pub fn add(&mut self, r: &Rock, t: Transform, water: f32) {
        let base = self.pos.len() as u32;
        for ((p, n), c) in r.pos.iter().zip(&r.nor).zip(&r.col) {
            let p = t.transform_point(*p);
            self.pos.push(p.to_array());
            self.nor.push((t.rotation * (*n / t.scale)).normalize_or(Vec3::Y).to_array());
            self.col.push([c[0], c[1], ((water + 0.16 - p.y) / 0.12).clamp(0.0, 1.0), 1.0]);
        }
        self.idx.extend(r.idx.iter().map(|i| i + base));
    }
    pub fn is_empty(&self) -> bool {
        self.idx.is_empty()
    }
    pub fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// 川と支流に、大小の石を並べる。大きい石のまわりに小さい石が集まる。
fn river(mut commands: Commands, sim: Res<Sim>, models: Res<Models>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<PropMat>>) {
    let grey = [Color::linear_rgb(0.21, 0.205, 0.19), Color::linear_rgb(0.29, 0.275, 0.25)].map(|c| models.tinted("loose_rock", c, &mut mats));
    let shapes: Vec<[Rock; 2]> = (0..7).map(|k| [rock(k + 3, 7, 0.75), rock(k + 3, 3, 0.75)]).collect();
    let g = METER_G as f32;
    let mut heaps: BTreeMap<(i32, i32, usize), Heap> = BTreeMap::new();
    for (i, (line, half)) in [(&sim.feat.river, sim.feat.river_half), (&sim.feat.stream, sim.feat.stream_half)].into_iter().enumerate() {
        let half = half as f32 / g;
        for (k, w) in line.windows(2).enumerate() {
            let p = |q: &[i64; 3]| Vec3::new(q[0] as f32 / g, q[2] as f32 / METER as f32, q[1] as f32 / g);
            let (a, b) = (p(&w[0]), p(&w[1]));
            let d = (b - a).with_y(0.0).normalize_or(Vec3::X);
            let r = Vec3::new(-d.z, 0.0, d.x);
            let key = (k as i32 + 1) * 97 + i as i32 * 100_003;
            for j in 0..26 {
                let u = |c: i32| rnd(key + j * 7, c);
                // 数個ごとに、かたまりの中心を選ぶ
                let c = |c: i32| rnd(key + j / 6 * 1009, 50 + c);
                let size = 0.16 + 1.7 * u(1).powi(5) * if j % 6 == 0 { 1.6 } else { 1.0 } + 0.3 * u(2);
                let near = if c(1) < 0.55 { (c(2) * 2.0 - 1.0).signum() * (0.62 + 0.55 * c(3)) } else { c(2) * 1.7 - 0.85 };
                let lat = near * half + (u(3) - 0.5) * 2.6;
                let q = a.lerp(b, c(4)) + d * (u(4) - 0.5) * 3.0 + r * lat;
                let ground = sim.surface(q.x, q.z);
                let water = a.y + (b.y - a.y) * c(4);
                if ground > water + 0.5 || ground < water - 1.3 || size < (water - ground) * 0.75 {
                    continue;
                }
                let t = Transform::from_translation(q.with_y(ground + size * 0.12))
                    .with_rotation(Quat::from_euler(EulerRot::YXZ, u(5) * 6.3, (u(6) - 0.5) * 0.7, (u(7) - 0.5) * 0.7))
                    .with_scale(Vec3::splat(size * 1.25));
                let shape = &shapes[(u(8) * 6.99) as usize][usize::from(size < 0.5)];
                heaps.entry(((q.x / 40.0) as i32, (q.z / 40.0) as i32, usize::from(u(9) < 0.35))).or_default().add(shape, t, water);
            }
        }
    }
    for ((.., tone), h) in heaps {
        if !h.is_empty() {
            commands.spawn((Name::new("川の石"), Mesh3d(meshes.add(h.mesh())), MeshMaterial3d(grey[tone].clone()), Transform::default()));
        }
    }
}
