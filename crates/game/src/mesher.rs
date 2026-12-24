//! ボクセルから面を作る（マーチングキューブ法）。
//!
//! 岩があるかどうかは `f = max(y - 地表, -掘った空間までの距離)` の正負で決まる。
//! 坑口のまわりでは地表もこの式で描く。地表を1マスごとの直線でつなぐ形は、
//! ハイトマップの辺と同じ線になるので、2つの描き方の境目に隙間ができない。

use sim_core::voxel::{C_CELL, Key, surf};
use sim_core::{BLOCK, CELL, World};
use std::sync::OnceLock;

const N: usize = BLOCK as usize;
/// 法線のために前後1マスずつ余分に読む。
const P: usize = N + 3;

#[derive(Default, Clone)]
pub struct VoxelMesh {
    pub pos: Vec<[f32; 3]>,
    pub normal: Vec<[f32; 3]>,
    /// 吹き付け、崩れた土、舗装、地表そのもの
    pub color: Vec<[f32; 4]>,
    pub index: Vec<u32>,
}

const CORNER: [[usize; 3]; 8] =
    [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1], [0, 1, 0], [1, 1, 0], [1, 1, 1], [0, 1, 1]];
const EDGE: [[usize; 2]; 12] =
    [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]];
/// 立方体の6面。角を外から見て反時計回りに並べたもの
const FACE: [[usize; 4]; 6] = [[0, 1, 2, 3], [4, 7, 6, 5], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]];

/// 256通りの三角形の表。面ごとに「岩を左に見て進む線」を引き、輪になるまでつなぐ。
/// 隣の立方体とは同じ面を必ず同じ線で区切るので、穴があかない。
fn table() -> &'static [Vec<u8>; 256] {
    static T: OnceLock<[Vec<u8>; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let edge_of = |a: usize, b: usize| EDGE.iter().position(|e| *e == [a, b] || *e == [b, a]).unwrap() as u8;
        std::array::from_fn(|case| {
            let solid = |c: usize| case >> c & 1 == 1;
            let mut next = [255u8; 12];
            for f in FACE {
                // 面をひとまわりし、岩→空間の辺から、直前の空間→岩の辺へ線を引く。
                // 岩の角が対角に2つあるときも、角ごとに切り離すので向きがそろう
                for i in 0..4 {
                    let (a, b) = (f[i], f[(i + 1) % 4]);
                    if solid(a) && !solid(b) {
                        let mut j = i;
                        while solid(f[j]) {
                            j = (j + 3) % 4;
                        }
                        next[edge_of(a, b) as usize] = edge_of(f[j], f[(j + 1) % 4]);
                    }
                }
            }
            let mut tris = Vec::new();
            let mut used = [false; 12];
            for start in 0..12 {
                if next[start] == 255 || used[start] {
                    continue;
                }
                let mut ring = vec![];
                let mut e = start;
                while !used[e] {
                    used[e] = true;
                    ring.push(e as u8);
                    e = next[e] as usize;
                }
                for k in 1..ring.len() - 1 {
                    tris.extend([ring[0], ring[k + 1], ring[k]]);
                }
            }
            tris
        })
    })
}

/// 1ブロック分の値を、計算しやすい形に取り出したもの。
pub struct Field {
    key: Key,
    /// 岩なら負（マス単位）
    f: Vec<f32>,
    surf: Vec<u8>,
    /// 地表の方が近いか
    top: Vec<bool>,
}

#[inline]
fn at(x: usize, y: usize, z: usize) -> usize {
    (y * P + z) * P + x
}

impl Field {
    /// `with_ground` のとき、地表の面もここで描く。
    pub fn read(w: &World, key: Key, with_ground: bool) -> Option<Field> {
        let base = key.map(|k| k as i32 * BLOCK);
        let mut out = Field { key, f: vec![0.0; P * P * P], surf: vec![0; P * P * P], top: vec![false; P * P * P] };
        // 27個の隣のブロックを先に引いておく
        let near: Vec<_> = (0..27i16)
            .map(|i| w.voxels.blocks.get(&[key[0] + i % 3 - 1, key[1] + i / 9 - 1, key[2] + i / 3 % 3 - 1]))
            .collect();
        if !with_ground && near.iter().all(|b| b.is_none()) {
            return None;
        }
        let split = |i: usize| {
            let v = i as i32 - 1;
            ((v.div_euclid(BLOCK) + 1) as usize, v.rem_euclid(BLOCK) as usize)
        };
        let (mut neg, mut pos) = (false, false);
        for z in 0..P {
            let (bz, lz) = split(z);
            for x in 0..P {
                let (bx, lx) = split(x);
                let h = w.terrain.height_clamped(base[0] + x as i32 - 1, base[2] + z as i32 - 1);
                for y in 0..P {
                    let (by, ly) = split(y);
                    let (c, s) = match near[(by * 3 + bz) * 3 + bx] {
                        Some(b) => {
                            let i = (ly * N + lz) * N + lx;
                            (b.c[i], b.surf[i])
                        }
                        None => (127, 0),
                    };
                    let cave = -(c as f32) / C_CELL as f32;
                    let i = at(x, y, z);
                    let mut f = cave;
                    if with_ground {
                        // 差は整数で求める。地表の線がハイトマップとずれないようにするため
                        let up = ((base[1] + y as i32 - 1) * CELL - h) as f32 / CELL as f32;
                        if up > cave {
                            f = up;
                        }
                        // 近くに空間のない岩は、急な斜面で地表まで遠く見えても、地表の側とみなす
                        out.top[i] = up > cave || c == 127;
                    }
                    // ちょうど 0 だと面が決まらないので、岩の側に寄せる
                    let f = if f == 0.0 { -1e-6 } else { f };
                    neg |= f < 0.0;
                    pos |= f > 0.0;
                    out.f[i] = f;
                    out.surf[i] = s;
                }
            }
        }
        (neg && pos).then_some(out)
    }

    fn gradient(&self, x: usize, y: usize, z: usize) -> [f32; 3] {
        let g = |a: usize, b: usize| (self.f[a] - self.f[b]).clamp(-4.0, 4.0);
        let (x0, x1) = (x.max(1) - 1, (x + 1).min(P - 1));
        let (y0, y1) = (y.max(1) - 1, (y + 1).min(P - 1));
        let (z0, z1) = (z.max(1) - 1, (z + 1).min(P - 1));
        [g(at(x1, y, z), at(x0, y, z)), g(at(x, y1, z), at(x, y0, z)), g(at(x, y, z1), at(x, y, z0))]
    }

    pub fn mesh(&self) -> VoxelMesh {
        let tab = table();
        let mut m = VoxelMesh::default();
        // 辺ごとに頂点を1つだけ作り、隣の立方体と共有する。辺は「小さい方の角＋向き」で数える
        let mut ids = vec![u32::MAX; P * P * P * 3];
        for y in 1..=N {
            for z in 1..=N {
                for x in 1..=N {
                    let mut case = 0;
                    for (k, c) in CORNER.iter().enumerate() {
                        if self.f[at(x + c[0], y + c[1], z + c[2])] < 0.0 {
                            case |= 1 << k;
                        }
                    }
                    let tris = &tab[case];
                    for e in tris {
                        let [a, b] = EDGE[*e as usize].map(|c| CORNER[c]);
                        // 計算の向きをそろえ、どの立方体から見ても同じ値にする
                        let (a, b) = if a < b { (a, b) } else { (b, a) };
                        let axis = (0..3).find(|k| a[*k] != b[*k]).unwrap();
                        let (pa, pb) = ([x + a[0], y + a[1], z + a[2]], [x + b[0], y + b[1], z + b[2]]);
                        let slot = at(pa[0], pa[1], pa[2]) * 3 + axis;
                        if ids[slot] == u32::MAX {
                            ids[slot] = self.vertex(&mut m, pa, pb, axis);
                        }
                        m.index.push(ids[slot]);
                    }
                }
            }
        }
        m
    }

    fn vertex(&self, m: &mut VoxelMesh, a: [usize; 3], b: [usize; 3], axis: usize) -> u32 {
        let (ia, ib) = (at(a[0], a[1], a[2]), at(b[0], b[1], b[2]));
        let (fa, fb) = (self.f[ia], self.f[ib]);
        let t = (fa / (fa - fb)).clamp(0.0, 1.0);
        let mut p = [0, 1, 2].map(|k| (self.key[k] as i32 * BLOCK + a[k] as i32 - 1) as f32);
        p[axis] += t;
        let (ga, gb) = (self.gradient(a[0], a[1], a[2]), self.gradient(b[0], b[1], b[2]));
        let mut n = [0, 1, 2].map(|k| ga[k] + (gb[k] - ga[k]) * t);
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
        n = n.map(|v| v / l);
        let s = if fa < 0.0 { (self.surf[ia], self.surf[ib]) } else { (self.surf[ib], self.surf[ia]) };
        let is = |k: u8| f32::from(s.0 == k);
        // 吹き付けは、まわりの表面のマスのうち、付いている割合にする。1マスごとの有無のままだと、縁が菱形の格子に見える
        let coat = |p: [usize; 3]| {
            let r = |v: usize| v.max(1) - 1..=(v + 1).min(P - 1);
            let (mut on, mut all) = (0.0, 0.0);
            for y in r(p[1]) {
                for z in r(p[2]) {
                    for i in r(p[0]).map(|x| at(x, y, z)).filter(|i| self.f[*i].abs() < 1.1) {
                        all += 1.0;
                        on += f32::from(self.surf[i] == surf::SHOTCRETE);
                    }
                }
            }
            on / f32::max(all, 1.0)
        };
        let shot = coat(a) + (coat(b) - coat(a)) * t;
        // 岩と空間の両側に付くので、半分を超えれば一面とみなす
        let shot = (shot * 1.5).min(1.0);
        // 地表の面は、両端とも地表が近いか、「上が空、下が岩」の縦の辺で見分ける
        let top = f32::from((self.top[ia] && self.top[ib]) || (axis == 1 && fa < 0.0 && self.top[ib]));
        m.pos.push(p.map(|v| v * 0.25));
        m.normal.push(n);
        m.color.push([shot, f32::from(surf::is_rubble(s.0)), is(surf::ASPHALT), top]);
        m.pos.len() as u32 - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::*;
    use std::collections::HashMap;

    /// どの立方体の表も、輪が閉じて向きがそろっている。
    #[test]
    fn 三角形の表に穴がない() {
        // 岩と空間が入り混じった、でたらめな場。すべての辺がちょうど2枚の面に共有されること
        let mut f =
            Field { key: [0; 3], f: vec![1.0; P * P * P], surf: vec![0; P * P * P], top: vec![false; P * P * P] };
        for y in 3..N - 2 {
            for z in 3..N - 2 {
                for x in 3..N - 2 {
                    let h = noise::hash3(x as i32, y as i32, z as i32, 5);
                    f.f[at(x, y, z)] = (h % 1000) as f32 / 500.0 - 1.0005;
                }
            }
        }
        let m = f.mesh();
        assert!(m.index.len() > 10_000);
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in m.index.chunks(3) {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if a == b {
                    continue;
                }
                *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
        }
        assert!(edges.values().all(|v| *v == 0), "閉じていない辺がある");
    }

    fn tunnel_world() -> World {
        let mut t = Terrain::new(128);
        for z in 0..128 {
            for x in 0..128 {
                let i = t.idx(x, z);
                // でこぼこの斜面
                let n = noise::fbm(x as i64, z as i64, 20, 3, 3);
                t.bedrock[i] = 5 * METER + (x - 40).max(0) * 40_000 + (n * 2 * METER as i64 >> 16) as i32;
            }
        }
        let mut w = World::from_terrain(Config { seed: 1, size: 128, collapse: CollapseMode::Sandbox }, t);
        for k in 0..400 {
            let c = [(10 * METER_G) + k * 40, 7 * METER_G, 16 * METER_G];
            let kind = EditKind::Dig { shape: Shape::sphere(c, 1900), power: 4000, sink: Sink::Conveyor };
            w.step(&[TerrainEdit { tick: w.tick, player: 0, machine: 0, seq: 0, kind }]);
        }
        w
    }

    /// 坑口：ボクセルで描く範囲の端の頂点が、ハイトマップの辺の上にぴったり乗る。
    #[test]
    fn 坑口の境目に隙間がない() {
        let w = tunnel_world();
        let holes = crate::voxels::find_holes(&w);
        assert!(!holes.is_empty(), "坑口ができている");
        let mut checked = 0;
        for &[bx, bz] in &holes {
            for by in 0..8 {
                let Some(f) = Field::read(&w, [bx, by, bz], true) else { continue };
                let m = f.mesh();
                for (p, c) in m.pos.iter().zip(&m.color) {
                    let l = p.map(|v| v * 4.0);
                    for (axis, edge) in [
                        (0, bx as f32 * 32.0),
                        (0, bx as f32 * 32.0 + 32.0),
                        (2, bz as f32 * 32.0),
                        (2, bz as f32 * 32.0 + 32.0),
                    ] {
                        let side = [
                            bx + if axis == 0 { if edge > bx as f32 * 32.0 { 1 } else { -1 } } else { 0 },
                            bz + if axis == 2 { if edge > bz as f32 * 32.0 { 1 } else { -1 } } else { 0 },
                        ];
                        // 隣もボクセルで描くなら、境目は同じ立方体の面どうしなので確かめなくてよい
                        if l[axis] != edge || holes.contains(&side) || c[3] < 0.5 {
                            continue;
                        }
                        let o = 2 - axis;
                        let (a, t) = (l[o].floor(), l[o].fract());
                        let h = |v: f32| {
                            let q = if axis == 0 { [edge as i32, v as i32] } else { [v as i32, edge as i32] };
                            w.terrain.height_clamped(q[0], q[1]) as f32 / CELL as f32
                        };
                        let want = h(a) * (1.0 - t) + if t > 0.0 { h(a + 1.0) * t } else { 0.0 };
                        assert!((l[1] - want).abs() < 2e-4, "ずれ {} マス", l[1] - want);
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 40, "{checked}");
    }
}
