//! 田のまわりの用水路。溝の形は地形（`sim_core` の `Canal`）が持ち、ここではコンクリートの壁、堰、暗渠の口、水門を置く。
//! 見た目だけで、土の計算には関わらない。

use crate::props::Models;
use crate::sim::{Sim, feature_point};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim_core::{METER, METER_G, worldgen::Canal};

pub struct CanalPlugin;
impl Plugin for CanalPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, setup.run_if(resource_added::<Models>));
    }
}

/// 壁の目地の間隔（m）
const JOINT: f32 = 5.0;

/// 中心線の1点。
#[derive(Clone, Copy)]
struct Spot {
    /// 水面の高さの位置
    p: Vec3,
    /// 右と、始まりからの距離、壁の上端の高さ
    r: Vec3,
    s: f32,
    top: f32,
}
fn spots(c: &Canal) -> Vec<Spot> {
    let p: Vec<Vec3> = c.points.iter().map(|q| feature_point(*q)).collect();
    let n = p.len();
    let mut s = 0.0;
    (0..n)
        .map(|i| {
            s += if i > 0 { p[i].xz().distance(p[i - 1].xz()) } else { 0.0 };
            let d = (p[(i + 1).min(n - 1)] - p[i.saturating_sub(1)]).with_y(0.0).normalize();
            Spot { p: p[i], r: d.cross(Vec3::Y), s, top: c.top[i] as f32 / METER as f32 }
        })
        .collect()
}
/// 距離 `s` の所。
fn along(line: &[Spot], s: f32) -> Spot {
    let i = line.partition_point(|q| q.s <= s).clamp(1, line.len() - 1);
    let (a, b) = (line[i - 1], line[i]);
    let t = ((s - a.s) / (b.s - a.s).max(1e-4)).clamp(0.0, 1.0);
    Spot { p: a.p.lerp(b.p, t), r: a.r.lerp(b.r, t).normalize(), s, top: a.top.lerp(b.top, t) }
}

#[derive(Default)]
struct Wall {
    pos: Vec<Vec3>,
    nor: Vec<Vec3>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
impl Wall {
    /// 断面の列（位置、明るさ、角）どうしを、面でつなぐ。`rows` は流れに沿った列。
    fn skin(&mut self, rows: &[Vec<(Vec3, f32, f32)>]) {
        for w in rows.windows(2) {
            for k in 0..w[0].len() - 1 {
                let q = [w[0][k], w[0][k + 1], w[1][k + 1], w[1][k]];
                let n = (q[3].0 - q[0].0).cross(q[1].0 - q[0].0).normalize_or_zero();
                if n == Vec3::ZERO {
                    continue;
                }
                let i = self.pos.len() as u32;
                for (p, ao, edge) in q {
                    self.pos.push(p);
                    self.nor.push(n);
                    self.col.push([ao, edge, 0.0, 1.0]);
                }
                self.idx.extend([i, i + 2, i + 1, i, i + 3, i + 2]);
            }
        }
    }
    fn mesh(self) -> Mesh {
        let n = self.pos.len();
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

fn setup(mut commands: Commands, sim: Res<Sim>, models: Res<Models>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<crate::props::PropMat>>) {
    let g = METER_G as f32;
    let (half, wall, deep) = (Canal::HALF as f32 / g, Canal::WALL as f32 / g, Canal::DEEP as f32 / METER as f32);
    let concrete = models.made(Color::srgb_u8(150, 147, 138), 0.0, 0.92, "concrete", &mut mats);
    for c in &sim.feat.canals {
        let line = spots(c);
        let end = line[line.len() - 1].s;
        // 5m ごとに分けて打った壁。目地は細くくぼむ
        let n = (end / JOINT).round().max(1.0) as usize;
        for panels in (0..n).collect::<Vec<_>>().chunks(5) {
            let base = along(&line, panels[0] as f32 * end / n as f32).p - Vec3::Y * deep;
            let mut m = Wall::default();
            for k in panels {
                let (a, b) = (*k as f32 * end / n as f32, (k + 1) as f32 * end / n as f32);
                let mut at: Vec<(f32, f32)> = vec![(a, 0.014), (a + 0.018, 0.0)];
                at.extend(line.iter().map(|q| q.s).filter(|s| *s > a + 0.1 && *s < b - 0.1).map(|s| (s, 0.0)));
                at.extend([(b - 0.018, 0.0), (b, 0.014)]);
                for side in [1.0f32, -1.0] {
                    let rows: Vec<Vec<(Vec3, f32, f32)>> = at
                        .iter()
                        .map(|(s, dent)| {
                            let q = along(&line, *s);
                            // 壁の内側を下から上へ、上端を外へ、外側を地面の中まで
                            let cut = [
                                (half + dent, q.p.y - deep - 0.12, 0.25, 0.0),
                                (half + dent, q.p.y - 0.02, 0.4, 0.0),
                                (half + dent, q.p.y + 0.09, 0.5, 0.0),
                                (half + dent, q.p.y + 0.16, 0.95, 0.0),
                                (half + dent, q.top - 0.02 - dent, 1.0, 0.8),
                                (half + dent + 0.02, q.top - dent, 1.0, 0.8),
                                (half + wall - 0.02, q.top - dent, 1.0, 0.5),
                                (half + wall, q.top - 0.02 - dent, 0.9, 0.5),
                                (half + wall, q.top - 0.3, 0.5, 0.0),
                            ];
                            let mut row: Vec<_> = cut.iter().map(|(x, y, ao, e)| ((q.p + q.r * (x * side)).with_y(*y) - base, *ao, *e)).collect();
                            if side > 0.0 {
                                row.reverse();
                            }
                            row
                        })
                        .collect();
                    m.skin(&rows);
                }
                // 底
                let floor: Vec<_> = at.iter().map(|(s, _)| {
                    let q = along(&line, *s);
                    [half + 0.02, -half - 0.02].map(|x| ((q.p + q.r * x) - Vec3::Y * (deep - 0.05) - base, 0.35, 0.0)).to_vec()
                }).collect();
                m.skin(&floor);
            }
            commands.spawn((Name::new("用水路"), Mesh3d(meshes.add(m.mesh())), MeshMaterial3d(concrete.clone()), Transform::from_translation(base)));
        }
        // 両端の暗渠の口。口は水路のほうを向く
        for (q, out) in [(line[0], -1.0), (line[line.len() - 1], 1.0)] {
            let d = Vec3::Y.cross(q.r) * out;
            models.spawn(&mut commands, if out > 0.0 { "culvert_grate" } else { "culvert" }, Transform::from_translation(q.p.with_y(q.top)).looking_to(d, Vec3::Y));
        }
        // 段の上に、水をせき止める角落とし
        for w in line.windows(2).filter(|w| w[0].p.y - w[1].p.y > 0.05) {
            let d = Vec3::Y.cross(w[0].r);
            models.spawn(&mut commands, "weir", Transform::from_translation(w[0].p).looking_to(d, Vec3::Y));
        }
    }
    // 田へ水を入れる水門。東の列の田ごとに1つ
    for q in sim.feat.paddies.iter().skip(1).step_by(2) {
        let p = feature_point([q.at[0] + q.half[0], q.at[1] - q.half[1] / 2, q.level]);
        let near = sim.feat.canals.iter().flat_map(|c| {
            let l = spots(c);
            (0..(l[l.len() - 1].s) as i32).map(move |s| along(&l, s as f32)).collect::<Vec<_>>()
        });
        if let Some(s) = near.min_by(|a, b| a.p.xz().distance_squared(p.xz()).total_cmp(&b.p.xz().distance_squared(p.xz()))) {
            let to = (p - s.p).with_y(0.0).normalize();
            let to = s.r * s.r.dot(to).signum();
            models.spawn(&mut commands, "sluice", Transform::from_translation((s.p + to * half).with_y(s.top)).looking_to(to, Vec3::Y));
        }
    }
    // 道に近い角には、落ちないように柵を立てる
    if let Some(c) = sim.feat.canals.last() {
        let line = spots(c);
        let road = &sim.feat.roads[2].points;
        let mut s = 1.5;
        while s < line[line.len() - 1].s {
            let q = along(&line, s);
            let (gap, r) = road
                .iter()
                .map(|p| feature_point(*p))
                .map(|p| (p.xz().distance(q.p.xz()), p))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            if gap < 9.0 {
                let to = q.r * q.r.dot(r - q.p).signum();
                let at = q.p + to * (half + wall + 0.18);
                models.spawn(&mut commands, "canal_rail", Transform::from_translation(at.with_y(sim.surface(at.x, at.z))).looking_to(to, Vec3::Y));
            }
            s += 2.0;
        }
    }
}
