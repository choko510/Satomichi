//! 支えと崩落。
//!
//! 構造計算はしない。天井の各点から最も近い壁か吹き付けまでの距離を調べ、
//! 岩の種類ごとの限界をこえた場所が、予告のあとに崩れる。

use crate::geology::Rock;
use crate::shape::Shape;
use crate::soil::Kind;
use crate::units::*;
use crate::voxel::{C_CELL, Key, air, split, surf};
use crate::world::{CollapseMode, SimEvent, World};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// 調べる間隔（刻み）。
const EVERY: u32 = 30;
/// 予告から崩落までの長さ（刻み）。
pub const WARNING: u16 = 360;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Ceiling {
    /// 調べ直すブロック
    pub check: BTreeSet<Key>,
    /// 限界をこえた場所（1m単位）と、こえてからの刻み
    pub weak: BTreeMap<[i32; 3], u16>,
}

impl Ceiling {
    pub(crate) fn touch(&mut self, x: i32, y: i32, z: i32) {
        self.check.insert(split(x, y, z).0);
    }
}

impl World {
    pub(crate) fn step_ceiling(&mut self) {
        if self.cfg.collapse == CollapseMode::Sandbox
            || !self.tick.is_multiple_of(EVERY)
            || self.ceiling.check.is_empty()
        {
            return;
        }
        let weak = self.find_weak();
        let mut next = BTreeMap::new();
        let mut fall = Vec::new();
        let mut keep = BTreeSet::new();
        for cell in weak {
            let t = self.ceiling.weak.get(&cell).copied().unwrap_or(0) + EVERY as u16;
            let at = cell.map(|v| (v * 4 + 2) * G);
            if t == EVERY as u16 {
                self.events.push(SimEvent::Warn { at });
            }
            if t >= WARNING {
                fall.push(at);
            } else {
                next.insert(cell, t);
            }
            keep.insert(split(cell[0] * 4, cell[1] * 4, cell[2] * 4).0);
        }
        self.ceiling.weak = next;
        self.ceiling.check = keep;
        // 1回に落とす数をしぼり、一気に全部が崩れないようにする
        for at in fall.into_iter().take(3) {
            self.fall(at);
        }
    }

    fn find_weak(&self) -> BTreeSet<[i32; 3]> {
        // 調べるブロックと、水平に隣り合うブロック
        let mut region = BTreeSet::new();
        for k in &self.ceiling.check {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        region.insert([k[0] + dx, k[1] + dy, k[2] + dz]);
                    }
                }
            }
        }
        // 天井の点（すぐ下が空間で、自分は岩）
        let mut pts: Vec<[i32; 3]> = Vec::new();
        for k in &region {
            let Some(b) = self.voxels.blocks.get(k) else {
                continue;
            };
            let base = k.map(|v| v as i32 * BLOCK);
            // 調べる範囲のほとんどは、空間のない岩。1行ずつまとめて飛ばす
            for (k, row) in b.c.as_chunks::<{ BLOCK as usize }>().0.iter().enumerate().filter(|(_, r)| r.iter().fold(0, |m, c| m | *c) < 0) {
                let (y, z) = (k as i32 / BLOCK, k as i32 % BLOCK);
                for x in (0..BLOCK).filter(|x| row[*x as usize] < 0) {
                    let p = [base[0] + x, base[1] + y + 1, base[2] + z];
                    if self.voxels.get(p[0], p[1], p[2]) >= 0 && p[1] * CELL < self.terrain.height_clamped(p[0], p[2]) {
                        pts.push([p[2], p[0], p[1]]); // z, x, y の順に並べて探しやすくする
                    }
                }
            }
        }
        pts.sort_unstable();
        let find = |z: i32, x: i32, y: i32| -> Option<usize> {
            let i = pts.partition_point(|p| *p < [z, x, y - 3]);
            (i < pts.len() && pts[i][0] == z && pts[i][1] == x && pts[i][2] <= y + 3).then_some(i)
        };
        let mut dist = vec![u32::MAX; pts.len()];
        let mut queue = VecDeque::new();
        let side = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        for (i, &[z, x, y]) in pts.iter().enumerate() {
            let supported = self.voxels.get_surf(x, y, z) == surf::SHOTCRETE
                || self.voxels.get_surf(x, y - 1, z) == surf::SHOTCRETE;
            let wall = side.iter().any(|(dx, dz)| {
                find(z + dz, x + dx, y).is_none()
                    && self.voxels.get(x + dx, y - 1, z + dz) >= 0
                    && (y - 1) * CELL < self.terrain.height_clamped(x + dx, z + dz)
            });
            if supported || wall {
                dist[i] = u32::from(!supported);
                queue.push_back(i);
            }
        }
        queue.make_contiguous().sort_by_key(|i| (dist[*i], *i));
        while let Some(i) = queue.pop_front() {
            let [z, x, y] = pts[i];
            for (dx, dz) in side {
                if let Some(j) = find(z + dz, x + dx, y).filter(|j| dist[*j] > dist[i] + 1) {
                    dist[j] = dist[i] + 1;
                    queue.push_back(j);
                }
            }
        }
        let scale = if self.cfg.collapse == CollapseMode::Craftsman { 3 } else { 4 };
        let mut out: BTreeMap<[i32; 3], u32> = BTreeMap::new();
        for (i, &[z, x, y]) in pts.iter().enumerate() {
            let limit = self.geology.rock(x, y, z).span_limit() * scale / 4;
            if dist[i] > limit {
                *out.entry([x.div_euclid(4), y.div_euclid(4), z.div_euclid(4)]).or_default() += 1;
            }
        }
        // 1か所だけの点は、形のゆらぎなので数えない
        out.into_iter().filter(|(_, n)| *n >= 4).map(|(k, _)| k).collect()
    }

    /// 天井の一部を落とし、床に積もらせる。
    fn fall(&mut self, at: [i32; 3]) {
        let shape = Shape::sphere([at[0], at[1] + G, at[2]], (METER_G * 5 / 4) as u16);
        let ay = shape.ay();
        let r = shape.reach() / G + 1;
        let c0 = shape.center.map(|v| v.div_euclid(G));
        let (mut rock, mut again) = (0i64, 0i64);
        for z in c0[2] - r..=c0[2] + r {
            for x in c0[0] - r..=c0[0] + r {
                for y in c0[1] - r..=c0[1] + r {
                    if (y + 3) * CELL > self.terrain.height_clamped(x, z) {
                        continue;
                    }
                    let p = [x * G - shape.center[0], y * G - shape.center[1], z * G - shape.center[2]];
                    let v = shape.sdf(p, ay) / (G / C_CELL);
                    let c = self.voxels.get(x, y, z) as i32;
                    if v < c && v < 2 * C_CELL {
                        let n = (air(v) - air(c)) as i64;
                        if self.voxels.get_surf(x, y, z) == surf::RUBBLE {
                            let n = n.min(self.ledger.rubble);
                            self.ledger.rubble -= n;
                            again += n;
                        } else {
                            rock += n;
                        }
                        // 球の中心は i8 に収まらない。丸めずに直すと、あふれて岩に化ける
                        self.voxels.set(x, y, z, v.max(-127) as i8, surf::RAW);
                        self.ceiling.touch(x, y, z);
                    }
                }
            }
        }
        let volume = self.swell(rock) + again;
        self.ledger.pending += volume;
        self.pile_rubble(at);
        self.events.push(SimEvent::Collapse { at, volume });
    }

    /// 置けていない崩れた土を、真下の床へ山形に積む。
    fn pile_rubble(&mut self, at: [i32; 3]) {
        let (cx, cy, cz) = (at[0].div_euclid(G), at[1].div_euclid(G) - 1, at[2].div_euclid(G));
        const R: i32 = 8;
        let mut cells = Vec::new();
        let mut weight = 0i64;
        for dz in -R..=R {
            for dx in -R..=R {
                let w = R + 1 - isqrt((dx * dx + dz * dz) as u32) as i32;
                if w <= 0 {
                    continue;
                }
                let (x, z) = (cx + dx, cz + dz);
                let floor = (cy - 3..=cy + 2).rev().find_map(|y| self.voxels.floor_below(x, y, z, 80));
                if let Some(f) = floor {
                    cells.push((x, z, f, w as i64));
                    weight += w as i64;
                }
            }
        }
        if cells.is_empty() {
            let n = self.ledger.pending.max(0);
            self.ledger.pending -= n;
            self.deposit(
                [at[0], h_to_g(self.terrain.height_clamped(cx, cz)) + G, at[2]],
                METER_G * 3 / 2,
                n as u64,
                Kind::Muck,
            );
            return;
        }
        let total = self.ledger.pending;
        for (x, z, floor, w) in cells {
            let top = floor + (total * w / weight) as i32;
            for y in floor.div_euclid(CELL) - 1..=top.div_euclid(CELL) + 2 {
                let c = self.voxels.get(x, y, z) as i32;
                let v = ((top - y * CELL) / (CELL / C_CELL)).clamp(-127, 127);
                if v > c {
                    let n = (air(c) - air(v)) as i64;
                    self.ledger.rubble += n;
                    self.ledger.pending -= n;
                    // もとから岩で埋まっていたマスは、岩のまま
                    let sf = if n > 0 { surf::RUBBLE } else { self.voxels.get_surf(x, y, z) };
                    self.voxels.set(x, y, z, v as i8, sf);
                    self.ceiling.touch(x, y, z);
                }
            }
        }
    }

    /// 天井の強さの目安。描画と画面表示に使う（1.0 = 限界）。
    pub fn rock_at(&self, p: [i32; 3]) -> Rock {
        let q = p.map(|v| v.div_euclid(G));
        self.geology.rock(q[0], q[1], q[2])
    }
}
