//! 田のまわりの用水路。溝の形は地形（`sim_core` の `Canal`）が持ち、ここではコンクリートの壁、堰、暗渠の口、水門を置く。
//! 見た目だけで、土の計算には関わらない。

use crate::foliage::{Forest, WEEDS, rnd};
use crate::props::Models;
use crate::sim::{Sim, feature_point};
use crate::stones::{Heap, rock};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::VisibilityRange,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim_core::{METER, METER_G, worldgen::Canal};

pub struct CanalPlugin;
impl Plugin for CanalPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (setup.run_if(resource_added::<Models>), grow.run_if(resource_added::<Forest>)));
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

/// 壁の形をためる。
#[derive(Default)]
struct Wall {
    pos: Vec<Vec3>,
    nor: Vec<Vec3>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
/// 断面の1点：位置、明るさ、角、湿り、上端から下がった長さ（m）。
#[derive(Clone, Copy)]
struct Cut(Vec3, f32, f32, f32, f32);
impl Wall {
    /// 流れに沿って並ぶ断面を、なめらかな面でつなぐ。角は断面のほうで丸めてある。
    fn skin(&mut self, rows: &[(f32, Vec<Cut>)]) {
        let (base, w, n) = (self.pos.len() as u32, rows[0].1.len(), rows.len());
        for (i, (s, row)) in rows.iter().enumerate() {
            for (k, c) in row.iter().enumerate() {
                let along = rows[(i + 1).min(n - 1)].1[k].0 - rows[i.saturating_sub(1)].1[k].0;
                let over = row[(k + 1).min(w - 1)].0 - row[k.saturating_sub(1)].0;
                self.pos.push(c.0);
                self.nor.push(along.cross(over).normalize_or(Vec3::Y));
                // prop.wesl は、x が 50 より大きければ壁とみなす
                self.uv.push([100.0 + *s, c.4]);
                self.col.push([c.1, c.2, c.3, 1.0]);
            }
        }
        let w = w as u32;
        for i in 0..n as u32 - 1 {
            for k in 0..w - 1 {
                let q = base + i * w + k;
                self.idx.extend([q, q + w + 1, q + 1, q, q + w, q + w + 1]);
            }
        }
    }
    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// なめらかにつながる乱れ（-1〜1）。
fn wave(s: f32, key: i32) -> f32 {
    let i = s.floor();
    let f = s - i;
    let r = |k: i32| rnd(i as i32 + k, key, 611) * 2.0 - 1.0;
    let u = f * f * (3.0 - 2.0 * f);
    r(0) + (r(1) - r(0)) * u
}

fn setup(mut commands: Commands, sim: Res<Sim>, models: Res<Models>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<crate::props::PropMat>>) {
    let g = METER_G as f32;
    let (half, wall, deep) = (Canal::HALF as f32 / g, Canal::WALL as f32 / g, Canal::DEEP as f32 / METER as f32);
    let concrete = models.made(Color::srgb_u8(128, 123, 111), 0.0, 0.92, "flume", &mut mats);
    for (no, c) in sim.feat.canals.iter().enumerate() {
        let line = spots(c);
        let end = line[line.len() - 1].s;
        // 5m ごとに分けて打った壁。目地はくぼみ、となりとは少しずれている
        let n = (end / JOINT).round().max(1.0) as usize;
        let size = end / n as f32;
        for panels in (0..n).collect::<Vec<_>>().chunks(5) {
            let base = along(&line, panels[0] as f32 * size).p - Vec3::Y * deep;
            let mut m = Wall::default();
            for k in panels {
                let (a, b) = (*k as f32 * size, (k + 1) as f32 * size);
                let steps = (size / 0.16).ceil() as usize;
                // 継ぎ目のくぼみ
                let mut at: Vec<(f32, f32)> = vec![(a, 0.02), (a + 0.012, 0.005)];
                at.extend((1..steps).map(|i| (a + size * i as f32 / steps as f32, 0.0)));
                at.extend([(b - 0.012, 0.005), (b, 0.02)]);
                for side in [1.0f32, -1.0] {
                    let key = (no * 1000 + k * 2) as i32 + i32::from(side > 0.0);
                    let u = |c: i32| rnd(key, c, 617) * 2.0 - 1.0;
                    let (sink, lean, out) = (u(1) * 0.009, u(2) * 0.012, u(3) * 0.006);
                    // 欠けた所：位置、幅、深さ
                    let chips: Vec<[f32; 4]> = (0..5).filter(|j| rnd(key, *j, 619) < 0.55).map(|j| [a + 0.2 + rnd(key, j, 621) * (size - 0.4), 0.05 + 0.11 * rnd(key, j, 622), 0.02 + 0.045 * rnd(key, j, 623).powi(2), rnd(key, j, 624)]).collect();
                    let rows: Vec<(f32, Vec<Cut>)> = at
                        .iter()
                        .map(|(s, dent)| {
                            let q = along(&line, *s);
                            let t = (s - a) / size - 0.5;
                            let top = q.top + sink + lean * t - dent + wave(s * 1.9, key) * 0.003;
                            let near = half + out + dent + wave(s * 0.8, key + 7) * 0.004;
                            let far = half + wall + wave(s * 0.9, key + 9) * 0.008 - dent;
                            let water = q.p.y;
                            // 丸くすり減った角。ところどころ大きく欠ける
                            let round = |inner: bool, w: i32| {
                                let c: f32 = chips.iter().filter(|c| (c[3] < 0.6) == inner).map(|c| c[2] * (1.0 - ((s - c[0]) / c[1]).powi(2)).max(0.0).sqrt()).fold(0.0, f32::max);
                                0.013 + 0.008 * wave(s * 3.7, key + w).abs() + c
                            };
                            let (r0, r1) = (round(true, 11), round(false, 13));
                            let ao = |y: f32| (0.55 + (y - water) * 1.6).clamp(0.4, 1.0) * if *dent > 0.01 { 0.35 } else { 1.0 };
                            let wet = |y: f32| (1.0 - (y - water) / 0.3).clamp(0.0, 1.0);
                            let shade = if *dent > 0.01 { 0.35 } else { 1.0 };
                            let mut cut: Vec<(f32, f32, f32, f32)> = [water - deep - 0.12, water - 0.03, water + 0.05, water + 0.12, water + 0.2, (water + 0.3).min(top - r0 - 0.05), top - r0 - 0.03]
                                .into_iter()
                                .map(|y| (near, y, ao(y), 0.0))
                                .collect();
                            for d in [0.0f32, 30.0, 60.0, 90.0] {
                                let d = d.to_radians();
                                cut.push((near + r0 * (1.0 - d.cos()), top - r0 * (1.0 - d.sin()), shade, 1.0));
                            }
                            let mid = near + (far - near) * 0.5;
                            cut.extend([(near + r0 + 0.045, top, shade, 0.25), (mid, top + 0.004, shade, 0.0), (far - r1 - 0.045, top, shade, 0.25)]);
                            for d in [90.0f32, 60.0, 30.0, 0.0] {
                                let d = d.to_radians();
                                cut.push((far - r1 * (1.0 - d.cos()), top - r1 * (1.0 - d.sin()), shade * 0.9, 1.0));
                            }
                            cut.extend([(far, top - r1 - 0.06, 0.6, 0.3), (far, top - 0.4, 0.4, 0.0)]);
                            let mut row: Vec<Cut> = cut
                                .iter()
                                .map(|(x, y, ao, e)| Cut((q.p + q.r * (x * side)).with_y(*y) - base, *ao, *e, if *x < half + 0.03 { wet(*y) } else { 0.0 }, (top - y).max(0.0)))
                                .collect();
                            if side > 0.0 {
                                row.reverse();
                            }
                            (*s, row)
                        })
                        .collect();
                    m.skin(&rows);
                }
                // 底
                let floor: Vec<_> = at.iter().map(|(s, _)| {
                    let q = along(&line, *s);
                    (*s, [half + 0.02, -half - 0.02].map(|x| Cut((q.p + q.r * x) - Vec3::Y * (deep - 0.05) - base, 0.35, 0.0, 1.0, 1.0)).to_vec())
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
            // 板の上を、水が薄くこえていく
            models.spawn(&mut commands, "weir", Transform::from_translation(w[0].p - Vec3::Y * (crate::water::LIP + 0.01)).looking_to(d, Vec3::Y));
        }
    }
    furnish(&mut commands, &sim, &models);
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

/// 水路のまわりの道具。どれも水路の中心線からの位置で決める。
fn furnish(commands: &mut Commands, sim: &Sim, models: &Models) {
    let g = METER_G as f32;
    let half = Canal::HALF as f32 / g;
    // 東を南へ下る水路。z がその所の点と、田の側（西）への向き
    let at = |z: f32| -> Option<(Spot, Vec3)> {
        sim.feat.canals.iter().find_map(|c| {
            let l = spots(c);
            let q = (0..(l[l.len() - 1].s * 4.0) as i32).map(|s| along(&l, s as f32 / 4.0)).filter(|q| q.p.x > 374.0).min_by(|a, b| (a.p.z - z).abs().total_cmp(&(b.p.z - z).abs()))?;
            ((q.p.z - z).abs() < 0.3).then(|| (q, q.r * q.r.dot(Vec3::NEG_X).signum()))
        })
    };
    let ground = |p: Vec3| p.with_y(sim.surface(p.x, p.z));
    let mut put = |name: &str, p: Vec3, face: Vec3| {
        models.spawn(commands, name, Transform::from_translation(p).looking_to(face, Vec3::Y));
    };
    // 足場板の橋。手すりは下流の側
    for z in [815.0, 858.0, 894.5, 915.0] {
        if let Some((q, _)) = at(z) {
            put("plank_bridge", q.p.with_y(q.top), Vec3::NEG_Z);
        }
    }
    // 足掛け、量水標、田の水を落とす管
    for (name, z, west, drop) in [
        ("rungs", 813.9, true, 0.0), ("rungs", 834.0, false, 0.0), ("rungs", 856.6, true, 0.0), ("rungs", 876.6, true, 0.0), ("rungs", 893.2, false, 0.0), ("rungs", 913.0, true, 0.0),
        ("gauge", 804.0, false, 0.0), ("gauge", 879.2, true, 0.0), ("gauge", 920.0, false, 0.0),
        ("drain_pipe", 811.0, true, 0.2), ("drain_pipe", 832.2, true, 0.2), ("drain_pipe", 855.0, true, 0.2), ("drain_pipe", 874.4, true, 0.2), ("drain_pipe", 901.5, true, 0.2), ("drain_pipe", 923.5, true, 0.2),
    ] {
        if let Some((q, w)) = at(z) {
            let to = if west { w } else { -w };
            put(name, (q.p + to * half).with_y(q.top - drop), -to);
        }
    }
    // 水尻のます。田の畔ぎわで、管のわき
    for p in sim.feat.paddies.iter().skip(1).step_by(2) {
        let e = feature_point([p.at[0] + p.half[0] - METER_G as i64 / 5, p.at[1] + p.half[1] - 9 * METER_G as i64 / 10, p.level]);
        put("drain_box", ground(e), Vec3::NEG_X);
    }
    // 農作業の道具。農道の、草の短い所に置く
    for (name, z, off, face) in [("crates", 901.6, 2.35, Vec3::new(0.2, 0.0, 1.0)), ("barrow", 899.6, 2.9, Vec3::new(-0.35, 0.0, 1.0)), ("crates", 838.4, 2.6, Vec3::X), ("barrow", 818.0, 2.7, Vec3::new(0.4, 0.0, -1.0))] {
        if let Some((q, w)) = at(z) {
            put(name, ground(q.p - w * off), face);
        }
    }
    // 農道に止めた軽トラック
    if let Some((q, w)) = at(907.0) {
        put("kei", ground(q.p - w * 2.75), Vec3::new(0.034, 0.0, 1.0));
    }
}

/// 水路の両岸の草と小石。25m ごとに1つにまとめ、離れたら軽い形に替える。
fn grow(mut commands: Commands, sim: Res<Sim>, forest: Res<Forest>, models: Res<Models>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<crate::props::PropMat>>) {
    const LONG: f32 = 25.0;
    let g = METER_G as f32;
    let (half, wall) = (Canal::HALF as f32 / g, Canal::WALL as f32 / g);
    let kind = |n: &str| WEEDS.iter().position(|w| *w == n).expect("草の名前");
    let [grass, tall, mugwort, fleabane, horsetail, plantain, clover, seri, fern] = ["grass_0", "grass_1", "mugwort_0", "fleabane_0", "horsetail_0", "plantain_0", "clover_0", "seri_0", "fern_0"].map(kind);
    let pebbles: Vec<_> = (0..4).map(|k| rock(k + 21, 2, 0.8)).collect();
    let grey = models.tinted("loose_rock", Color::linear_rgb(0.24, 0.23, 0.205), &mut mats);
    for (no, c) in sim.feat.canals.iter().enumerate() {
        let line = spots(c);
        let end = line[line.len() - 1].s;
        for part in 0..(end / LONG).ceil() as i32 {
            let from = part as f32 * LONG;
            let base = along(&line, from).p;
            let mut plants: Vec<(usize, Transform)> = Vec::new();
            let mut stones = Heap::default();
            for (step, side) in (0..(LONG * 8.0) as i32).flat_map(|k| [(k, 1.0f32), (k, -1.0)]) {
                let s = from + step as f32 / 8.0;
                if s > end - 0.2 {
                    continue;
                }
                let key = (no as i32 * 40 + part) * 400 + step * 2 + i32::from(side > 0.0);
                let r = |k: i32| rnd(key, k, 631);
                let q = along(&line, s + (r(0) - 0.5) * 0.125);
                let out = q.r * side;
                let turn = |k: i32| Quat::from_rotation_y(r(k) * std::f32::consts::TAU);
                // 傾けて、壁の上へ少しかぶせる
                let lean = |a: f32| Quat::from_rotation_arc(Vec3::Y, (Vec3::Y - out * a).normalize());
                let on = |off: f32| {
                    let p = q.p + out * off;
                    p.with_y(sim.surface(p.x, p.z).min(q.top + 0.03)) - base
                };
                let mut add = |k: usize, p: Vec3, rot: Quat, size: f32| plants.push((k, Transform::from_translation(p).with_rotation(rot).with_scale(Vec3::splat(size))));
                // よく茂る所と、まばらな所がある
                let lush = wave(s * 0.35, no as i32 * 2 + side as i32) * 0.5 + 0.5;
                let edge = half + wall + 0.03;
                if r(1) < 0.45 + 0.5 * lush {
                    add(if r(2) < 0.72 { grass } else { tall }, on(edge + 0.1 * r(3)), lean(0.15 + 0.5 * r(4) * lush) * turn(5), 0.45 + 0.4 * r(6) + 0.25 * lush);
                }
                // 種類ごとに、群れて生える
                let patch = |k: i32, wide: f32| wave(s * wide, 90 + k * 7 + no as i32 * 31 + side as i32);
                let spot = on(edge + 0.06 + 0.75 * r(7) * r(7));
                let size = 0.75 + 0.5 * r(8);
                if patch(0, 0.23) > 0.15 && r(9) < 0.2 {
                    add(mugwort, spot, lean(0.12) * turn(10), size);
                } else if patch(1, 0.19) > 0.2 && r(9) < 0.17 {
                    add(fleabane, spot, lean(0.05) * turn(10), size * 0.9);
                } else if patch(2, 0.27) > 0.1 && r(9) < 0.28 {
                    add(horsetail, spot, turn(10), size);
                } else if patch(3, 0.21) > 0.0 && r(9) < 0.3 {
                    add(clover, spot, turn(10), size);
                } else if r(9) < 0.03 {
                    add(fern, on(edge + 0.05), lean(0.4) * turn(10), 0.45 + 0.3 * r(8));
                }
                // 農道の、わだちのわきのおおばこ
                if side * q.r.x > 0.0 && q.p.x > 374.5 && r(11) < 0.3 {
                    add(plantain, on(2.75 + [-0.95, -0.38, 0.38, 0.95][(r(12) * 3.99) as usize] + 0.16 * (r(13) - 0.5)), turn(14), 0.45 + 0.4 * r(15));
                }
                // 流れのよどんだ壁ぎわに、せりが根を張る
                if patch(4, 0.31) > 0.5 && r(16) < 0.3 {
                    add(seri, (q.p + out * (half - 0.05 - 0.12 * r(17))).with_y(q.p.y - 0.1) - base, lean(0.25) * turn(18), 0.7 + 0.5 * r(19));
                }
                // 壁の外のすそにたまった小石
                if r(20) < 0.5 {
                    let size = 0.018 + 0.035 * r(21) * r(21);
                    let t = Transform::from_translation(on(edge + 0.3 * r(22)) + Vec3::Y * size * 0.3).with_rotation(turn(23)).with_scale(Vec3::new(1.0, 0.7, 0.85) * size);
                    stones.add(&pebbles[(r(24) * 3.99) as usize], t, -9.0);
                }
            }
            // 目地の土に生えた、小さな草
            let n = (end / JOINT).round().max(1.0);
            for (k, side) in (0..=n as i32).flat_map(|k| [(k, 1.0f32), (k, -1.0)]) {
                let s = k as f32 * end / n;
                let r = |c: i32| rnd(no as i32 * 100 + k * 2 + i32::from(side > 0.0), c, 641);
                if s < from || s >= from + LONG || r(0) > 0.7 {
                    continue;
                }
                let q = along(&line, s);
                for j in 0..1 + (r(1) * 3.0) as i32 {
                    let p = (q.p + q.r * side * (half + 0.05 + 0.22 * r(2 + j))).with_y(q.top - 0.03) - base;
                    let size = 0.2 + 0.18 * r(6 + j);
                    plants.push((if r(10 + j) < 0.75 { grass } else { clover }, Transform::from_translation(p).with_rotation(Quat::from_rotation_y(r(14 + j) * 6.3)).with_scale(Vec3::splat(size))));
                }
            }
            if plants.is_empty() {
                continue;
            }
            let (near, mat) = forest.weeds(plants.iter().copied());
            let far = forest.weeds_far(plants.iter().copied());
            let at = Transform::from_translation(base);
            // 範囲の真ん中から測るので、区画の長さの分だけ遠くまで残す
            for (m, range) in [
                (near, VisibilityRange { start_margin: 0.0..0.0, end_margin: 34.0..42.0, use_aabb: true }),
                (far, VisibilityRange { start_margin: 34.0..42.0, end_margin: 105.0..125.0, use_aabb: true }),
            ] {
                commands.spawn((Name::new("用水路の草"), Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), at, range, NotShadowCaster));
            }
            if !stones.is_empty() {
                commands.spawn((Name::new("用水路の小石"), Mesh3d(meshes.add(stones.mesh())), MeshMaterial3d(grey.clone()), at, VisibilityRange { start_margin: 0.0..0.0, end_margin: 40.0..50.0, use_aabb: true }, NotShadowCaster));
            }
        }
    }
}
