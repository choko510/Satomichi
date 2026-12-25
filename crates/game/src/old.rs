//! 古い隧道：口のまわりの石積み。突くと組ごとに崩れ、裏の岩を切り広げられるようになる。
//! 石は見た目だけで、土の計算には入れない。何が落ちたかだけを、刻みの中で決める。

use crate::finish::{Cue, Sfx, at, project};
use crate::machines::{CUT_R, Kind, Machines};
use crate::mission::{Mission, Stage};
use crate::player::{Placed, Players, Tool};
use crate::props::Models;
use crate::sim::{Sim, dir_g, feature_point, len_g, to_g};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sim_core::pass::STONE;
use sim_core::{EditKind, Shape, Sink};
use sim_core::worldgen::SiteKind;
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::PI;

const DT: f32 = 1.0 / 60.0;
/// 石積みの内側：幅の半分（上は同じ半径の半円）と、側壁の高さ（m）
const HALF: f32 = 1.5;
const WALL: f32 = 1.75;
/// 1組の長さ（m）と、突いて崩れるまでの秒数
const RING: f32 = 2.5;
const POKE: f32 = 0.6;
/// 坑門を、岩の面から手前へ出す長さ（m）
const FRONT: f32 = 0.8;

/// 石1つ。
#[derive(Clone, Copy, Debug)]
pub struct Stone {
    pub model: &'static str,
    pub at: Transform,
    pub group: u16,
    /// 崩れたときに飛び出す向き
    pub out: Vec3,
}

/// 組の番号は、口（0 = 南、1 = 北）× 100 ＋ 奥への順番 × 3 ＋ 部分（0 左、1 右、2 天井）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Old {
    /// 崩れた組
    pub fell: BTreeSet<u16>,
    /// 計画の広さまで削れた割合
    #[serde(default)]
    pub wide: f32,
    #[serde(skip)]
    pub poke: BTreeMap<u16, f32>,
    #[serde(skip)]
    pub stones: Vec<Stone>,
    #[serde(skip)]
    pub groups: BTreeSet<u16>,
    /// まだ削り足りない所
    #[serde(skip)]
    pub todo: Option<Vec3>,
    /// 道の中心線（広げる前）と、口の位置
    #[serde(skip)]
    pub line: Vec<Vec3>,
    #[serde(skip)]
    pub mouths: [usize; 2],
    /// 坑内で削った土を積む谷。道に積もらない所を1度だけ選ぶ
    #[serde(default)]
    pub dump: Option<Vec3>,
    /// 削り足りない理由ごとの数（左の下、右の下、左の上、右の上、天井、外）
    #[serde(skip)]
    pub short: [u32; 6],
}

/// 計画の断面のうち、まだ岩の残っている所（左の下、右の下、左の上、右の上、天井）。
pub fn shut(sim: &Sim, q: &crate::works::Sta) -> [bool; 5] {
    [(-2.5, 1.1), (2.5, 1.1), (-2.4, 2.5), (2.4, 2.5), (0.0, 4.3)].map(|(x, y)| sim.world.solid(to_g(q.p + q.right() * x + Vec3::Y * y)))
}

/// 積もった土の勾配。安息角より少しゆるく見ておく
const FALL: f32 = 0.62;

/// 土をかぶせてはいけない所：道、置き場、川、家。
fn keep(sim: &Sim, place: usize, line: &[Vec3]) -> Vec<Vec3> {
    let q = &sim.feat.places[place];
    let yard = feature_point(q.yard);
    let half = Vec2::new(q.yard_half[0] as f32, q.yard_half[1] as f32) / 1024.0;
    let house = |h: &sim_core::worldgen::Site| { let (x, z) = (h.x as f32 / 1024.0, h.z as f32 / 1024.0); Vec3::new(x, sim.base_height(x, z), z) };
    let mut all: Vec<Vec3> = sim.feat.roads.iter().flat_map(|r| r.points.iter()).chain(sim.feat.places.iter().flat_map(|p| p.line.iter())).map(|p| feature_point(*p)).chain(line.iter().copied()).collect();
    all.extend(sim.feat.river.iter().chain(&sim.feat.stream).map(|p| feature_point(*p) + Vec3::Y).chain(sim.feat.houses.iter().map(house)));
    all.retain(|p| p.xz().distance(line[0].xz()) < 130.0);
    all.extend([-1.0, 0.0, 1.0].iter().flat_map(|x| [-1.0, 0.0, 1.0].map(|z| yard + Vec3::new(half.x * x, 0.0, half.y * z))));
    all
}
/// そこを頂にして土を積んでも、道にかからない高さ。
fn top(keep: &[Vec3], c: Vec2) -> f32 {
    keep.iter().map(|p| p.y - 0.4 + (p.xz().distance(c) - 5.0) * FALL).fold(f32::MAX, f32::min)
}

/// 道と置き場にかぶらずに、いちばん多く土を積める所。安息角の円すいを置いてみて、体積を比べる。
pub fn valley(sim: &Sim, place: usize, line: &[Vec3], need: f32) -> Option<Vec3> {
    let from = *line.first()?;
    let keep = keep(sim, place, line);
    let mut best: Option<(f32, Vec3)> = None;
    for i in -18..=18 {
        for j in -18..=18 {
            let c = from + Vec3::new(i as f32, 0.0, j as f32) * 4.0;
            let ground = sim.base_height(c.x, c.z);
            let top = top(&keep, c.xz()).min(ground + 16.0);
            if top < ground + 2.0 {
                continue;
            }
            let mut room = 0.0;
            for x in -9..=9 {
                for z in -9..=9 {
                    let q = c.xz() + Vec2::new(x as f32, z as f32) * 3.0;
                    room += (top - q.distance(c.xz()) * FALL - sim.base_height(q.x, q.y)).max(0.0) * 9.0;
                }
            }
            // 足りるなら、近い所ほどよい。道より高い山は目立つので、谷に沈む所を選ぶ
            let score = room.min(need) - c.xz().distance(from.xz()) * 25.0 - (top - from.y).max(0.0) * 160.0;
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, c.with_y(top + 1.0)));
            }
        }
    }
    best.map(|b| b.1)
}

/// 土を長い台の形に積む所。出口を片端から反対の端へ動かしながら積むと、高い山にならない。
pub fn terrace(sim: &Sim, place: usize, line: &[Vec3], long: f32, high: f32) -> Option<[Vec3; 2]> {
    let from = *line.first()?;
    let keep = keep(sim, place, line);
    let mut best: Option<(f32, [Vec3; 2])> = None;
    for i in -20..=20 {
        for j in -20..=20 {
            let c = from + Vec3::new(i as f32, 0.0, j as f32) * 5.0;
            for k in 0..8 {
                let d = Quat::from_rotation_y(k as f32 * PI / 8.0) * Vec3::X;
                let pts = [-0.5, -0.25, 0.0, 0.25, 0.5].map(|t| { let p = c + d * long * t; p.with_y(sim.base_height(p.x, p.z)) });
                let room = pts.iter().map(|p| top(&keep, p.xz()) - p.y).fold(f32::MAX, f32::min).min(high);
                let tilt = pts.iter().map(|p| p.y).fold(f32::MIN, f32::max) - pts.iter().map(|p| p.y).fold(f32::MAX, f32::min);
                let score = room * 30.0 - tilt * 6.0 - c.xz().distance(from.xz());
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, [pts[0], pts[4]].map(|p| p + Vec3::Y * (high + 1.0))));
                }
            }
        }
    }
    best.map(|b| b.1)
}

fn rnd(a: i32, b: i32) -> f32 {
    crate::foliage::rnd(a, 313, b)
}

/// 口からの距離 `s`（奥が正）の、床の真ん中と、奥へ向かう向き。
fn frame(line: &[Vec3], mouth: usize, north: bool, s: f32) -> (Vec3, Vec3) {
    let k = if north { mouth as f32 - s } else { mouth as f32 + s }.clamp(0.0, line.len() as f32 - 1.001);
    let i = k as usize;
    let p = line[i].lerp(line[i + 1], k.fract());
    let d = (line[(i + 2).min(line.len() - 1)] - line[i.saturating_sub(1)]).with_y(0.0).normalize_or(Vec3::NEG_Z);
    (p, if north { -d } else { d })
}

impl Old {
    pub fn adopt(&mut self, sim: &Sim, place: usize) {
        let q = &sim.feat.places[place];
        (self.stones, self.groups) = Default::default();
        self.line = q.old.iter().map(|p| feature_point(*p)).collect();
        let Some(mouths) = q.mouths.filter(|_| q.kind == SiteKind::Old) else { return };
        self.mouths = mouths;
        for (end, len) in [(0, STONE[0]), (1, STONE[1])] {
            self.lining(end, len as f32);
            self.portal(sim, end);
        }
        self.groups = self.stones.iter().map(|s| s.group).collect();
    }
    /// 坑内の石積み。床から天井を回って反対の床まで、段ごとに目地をずらして並べる。
    fn lining(&mut self, end: usize, len: f32) {
        const WALLS: usize = 5;
        const ARCH: usize = 13;
        let rings = (len / RING).round() as i32;
        for row in 0..WALLS * 2 + ARCH {
            let mut s = -FRONT - 0.1 + rnd(row as i32, 1) * -0.4;
            let mut k = 0;
            while s < len {
                let id = end as i32 * 7919 + row as i32 * 131 + k;
                let long = (0.5 + rnd(id, 2) * 0.32).min(len + 0.05 - s).max(0.2);
                let mid = s + long / 2.0;
                (s, k) = (s + long, k + 1);
                if mid < 0.05 - FRONT {
                    continue;
                }
                let (p, d) = frame(&self.line, self.mouths[end], end == 1, mid);
                let r = d.cross(Vec3::Y);
                // 面の真ん中、道の側への向き、段の上がる向き
                let (at, inward, up, high) = if !(WALLS..WALLS + ARCH).contains(&row) {
                    let (side, j) = if row < WALLS { (-1.0, row) } else { (1.0, row - WALLS - ARCH) };
                    let h = WALL / WALLS as f32;
                    (r * side * HALF + Vec3::Y * (h * (j as f32 + 0.5)), -r * side, Vec3::Y, h)
                } else {
                    let a = PI - PI * ((row - WALLS) as f32 + 0.5) / ARCH as f32;
                    let o = r * a.cos() + Vec3::Y * a.sin();
                    (o * HALF + Vec3::Y * WALL, -o, d.cross(o), PI * HALF / ARCH as f32)
                };
                let lat = at.dot(r);
                let part = if lat < -0.85 { 0 } else if lat > 0.85 { 1 } else { 2 };
                let ring = ((mid.max(0.0) / RING) as i32).min(rings - 1);
                let deep = 0.9 + rnd(id, 3) * 0.12;
                let t = Transform::from_translation(p + at - inward * (0.2 * deep + (rnd(id, 4) - 0.5) * 0.035)).looking_to(inward, up).with_scale(Vec3::new((long - 0.008) / 0.62, (high - 0.006) / 0.34, deep));
                let model = ["old_stone_0", "old_stone_1", "old_stone_2", "old_stone_3", "old_stone_4", "old_stone_5"][(rnd(id, 5) * 5.99) as usize];
                self.stones.push(Stone { model, at: t, group: (end as i32 * 100 + ring * 3 + part) as u16, out: inward });
            }
        }
    }
    /// 坑門。迫石のまわりに切り石を積み、両わきの柱と笠石、要石の上に扁額。
    fn portal(&mut self, sim: &Sim, end: usize) {
        const WIDE: f32 = 3.7;
        const TOP: f32 = 5.0;
        const ROW: f32 = 0.36;
        let (p, d) = frame(&self.line, self.mouths[end], end == 1, 0.0);
        let r = d.cross(Vec3::Y);
        let face = Transform::default().looking_to(-d, Vec3::Y).rotation;
        let mut add = |model: &'static str, x: f32, y: f32, ahead: f32, rot: Quat, scale: Vec3, lat: f32| {
            let part = if lat < -0.95 { 0 } else if lat > 0.95 { 1 } else { 2 };
            self.stones.push(Stone { model, at: Transform { translation: p + r * x + Vec3::Y * y - d * (ahead + FRONT), rotation: rot, scale }, group: (end * 100 + part) as u16, out: -d });
        };
        // 坑門の後ろに山がない所には積まない
        let back = |x: f32, y: f32| {
            let q = p + r * x + d * 1.6;
            sim.base_height(q.x, q.z) > p.y + y - 1.6
        };
        for k in 0..13 {
            let a = (k as f32 - 6.0) * PI / 13.0;
            // 模型は円の中心を原点にして、真上へ向いている
            let turn = Quat::from_axis_angle(-d, -a);
            let model = if k == 6 { "old_key" } else { ["old_arch_0", "old_arch_1", "old_arch_2"][k % 3] };
            add(model, 0.0, WALL, 0.12 + if k == 6 { 0.03 } else { rnd(k as i32, 21) * 0.02 }, turn * face, Vec3::ONE, a.sin() * 1.75);
        }
        let stone = |id: i32| ["old_stone_0", "old_stone_1", "old_stone_2", "old_stone_3", "old_stone_4", "old_stone_5"][(rnd(id, 6) * 5.99) as usize];
        let size = |w: f32, h: f32| Vec3::new((w - 0.01) / 0.62, (h - 0.008) / 0.34, 1.0);
        let n = ((TOP + 0.72) / ROW) as i32;
        for j in 0..n {
            let y = -0.72 + ROW * (j as f32 + 0.5);
            for side in [-1.0f32, 1.0] {
                let id = end as i32 * 977 + j * 53 + side as i32 * 11;
                // 開口の縁の石と、両わきの柱
                let jamb = if y < WALL { if j % 2 == 0 { 0.56 } else { 0.4 } } else { 0.0 };
                if jamb > 0.0 {
                    add(stone(id), side * (HALF - 0.015 + jamb / 2.0), y, 0.16, face, size(jamb, ROW), side * 2.0);
                }
                let pier = if j % 2 == 0 { 0.72 } else { 0.6 };
                if back(side * WIDE, y) {
                    add(stone(id + 1), side * (WIDE - pier / 2.0), y, 0.2, face, size(pier, ROW), side * 3.0);
                }
                let dy = y - WALL;
                let x0 = if y < WALL { HALF + jamb } else if dy < 1.98 { (1.98f32 * 1.98 - dy * dy).sqrt().max(0.0) - 0.06 } else { 0.0 };
                let x1 = WIDE - pier;
                let m = ((x1 - x0) / 0.62).round().max(1.0) as i32;
                for i in 0..m {
                    let w = (x1 - x0) / m as f32;
                    let x = x0 + w * (i as f32 + 0.5);
                    if back(side * x, y) {
                        add(stone(id + 3 + i), side * x, y, rnd(id + i, 7) * 0.03, face, size(w, ROW), side * x);
                    }
                }
            }
        }
        for (row, y, ahead, half) in [(0, TOP + 0.1, 0.12, WIDE + 0.15), (1, TOP + 0.31, 0.04, WIDE)] {
            let n = 8 - row;
            for k in 0..n {
                let w = half * 2.0 / n as f32;
                let x = -half + w * (k as f32 + 0.5);
                if back(x, y) {
                    add(["old_cap_0", "old_cap_1"][k as usize % 2], x, y, ahead, face, Vec3::new((w - 0.008) / 0.92, 0.95, 1.0), x);
                }
            }
        }
        add("old_plaque", 0.0, 4.42, 0.27, face, Vec3::ONE, 0.0);
    }
    /// 坑門の壁の上の点。ここには、斜面の大岩を出さない。
    pub fn face(&self) -> impl Iterator<Item = Vec3> {
        let on = |end: usize| {
            let (p, d) = frame(&self.line, self.mouths[end], end == 1, 0.0);
            (0..15).map(move |k| p - d + d.cross(Vec3::Y) * ((k % 5) as f32 - 2.0) * 1.9 + Vec3::Y * (1.0 + (k / 5) as f32 * 2.2)).collect::<Vec<_>>()
        };
        if self.stones.is_empty() { vec![] } else { [on(0), on(1)].concat() }.into_iter()
    }
    /// 崩した割合。
    pub fn peeled(&self) -> f32 {
        if self.groups.is_empty() { 0.0 } else { self.fell.len() as f32 / self.groups.len() as f32 }
    }
    /// 計画の広さまで削れているかを調べる。口から先の、北の外の道も含める。
    fn measure(&mut self, sim: &Sim, plan: &[crate::works::Sta]) {
        let from = plan.iter().find(|q| q.covered).map_or(0.0, |q| q.s - 3.0);
        let end = plan.last().map_or(0.0, |q| q.s) - 2.0;
        let (mut all, mut ok, mut left) = (0, 0, None);
        self.short = [0; 6];
        for q in plan.iter().filter(|q| q.s >= from && q.s < end) {
            all += 1;
            let good = if q.covered {
                let shut = shut(sim, q);
                for (n, s) in self.short.iter_mut().zip(shut) {
                    *n += u32::from(s);
                }
                shut == [false; 5]
            } else {
                let good = [0.4, 2.0, 3.0].iter().all(|k| { let v = q.p + q.up() * *k; sim.surface(v.x, v.z) < q.p.y + 0.75 });
                self.short[5] += u32::from(!good);
                good
            };
            if good {
                ok += 1;
            } else if left.is_none() {
                left = Some(q.p);
            }
        }
        self.wide = if all == 0 { 0.0 } else { ok as f32 / all as f32 };
        self.todo = left;
    }
    /// 今の作業で、向かうべき所。
    pub fn target(&self, s: Stage, eye: Vec3) -> Option<(Vec3, &'static str)> {
        match s {
            Stage::Peel => self.stones.iter().filter(|s| !self.fell.contains(&s.group) && s.group % 100 % 3 < 2 && s.at.translation.y > self.line[self.mouths[0]].y + 1.0).map(|s| s.at.translation).min_by(|a, b| a.distance_squared(eye).total_cmp(&b.distance_squared(eye))).map(|p| (p, "古い石積み")),
            Stage::Through => self.todo.map(|p| (p + Vec3::Y * 1.6, "削り足りない所")),
            _ => None,
        }
    }
    /// 照準の先の石の組。
    fn aimed(&self, eye: Vec3, look: Vec3) -> Option<(u16, Vec3)> {
        self.stones
            .iter()
            .filter(|s| !self.fell.contains(&s.group))
            .filter_map(|s| {
                let v = s.at.translation - eye;
                let t = v.dot(look);
                ((v - look * t).length() < 0.36 && t > 0.2 && t < 4.6).then_some((t, s))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, s)| (s.group, s.at.translation + s.out * 0.24))
    }
}

/// 60Hz の刻みで進める。突く、崩れる、削れた広さを測る。
pub fn work(mut sim: ResMut<Sim>, mut mission: ResMut<Mission>, mut players: ResMut<Players>, mut machines: ResMut<Machines>, mut placed: ResMut<Placed>, mut cue: MessageWriter<Cue>) {
    if sim.paused {
        return;
    }
    let now = mission.now;
    let job = &mut mission.jobs[now];
    if job.kind != SiteKind::Old {
        return;
    }
    let place = job.place;
    if job.old.stones.is_empty() {
        job.old.adopt(&sim, place);
    }
    let through = job.did(Stage::Through);
    let (o, plan) = (&mut job.old, &job.cliff.plan);
    if !through && sim.world.tick.is_multiple_of(30) {
        o.measure(&sim, plan);
    }
    // 古い穴のまわりの岩はゆるんでいる。刃を当てると、計画の線の内側がまとまって崩れる
    if !through && o.peeled() >= 1.0 && sim.world.tick.is_multiple_of(2) {
        for p in &players.0 {
            let Some((id, m)) = p.on.and_then(|i| Some((i, machines.0.get(i)?))).filter(|(_, m)| m.kind == Kind::Digger && m.working > 0.4 && p.input.primary) else { continue };
            let c = m.cutter();
            let Some((s, lat)) = project(plan, c) else { continue };
            let Some(q) = at(plan, s).filter(|q| lat.abs() < 4.0 && plan.iter().any(|p| p.covered && (p.s - q.s).abs() < 0.6)) else { continue };
            let next = at(plan, s + 1.0).map_or(q.p, |n| n.p);
            // 床から刃の少し上まで、縦にまとめて。床に段が残ると、車が通れない
            let (lo, hi) = (0.03, (c.y - q.p.y + 1.2).clamp(3.2, 4.55));
            let mid = q.p + q.right() * lat.clamp(-1.35, 1.35) + Vec3::Y * (lo + hi) / 2.0;
            sim.push(p.id, id as u8, EditKind::Dig {
                shape: Shape { center: to_g(mid), ax: dir_g(q.right()), az: dir_g((next - q.p).try_normalize().unwrap_or(q.d)), half: [1.05, (hi - lo) / 2.0 - 0.4, 0.6].map(len_g), round: len_g(0.4) },
                power: 2400,
                sink: Sink::Conveyor,
            });
        }
    }
    // もとの床が通っているので、床の勾配は計画にひとりでに合う
    if !through {
        for m in machines.0.iter_mut().filter(|m| m.kind == Kind::Digger && m.driver.is_some()) {
            if let Some((s, lat)) = project(plan, m.pose.pos) && lat.abs() < 4.0 && let (Some(q), Some(n)) = (at(plan, s), at(plan, s + 4.0)) {
                m.grade = ((n.p.y - q.p.y) / 4.0 + ((q.p.y - m.pose.pos.y) * 0.1).clamp(-0.06, 0.06)).clamp(-0.18, 0.18);
            }
        }
    }
    // 坑内で削った土は、ベルトで谷へ送る。遊ぶ人が離れた所に決めた出口は、そのまま使う
    if let Some(m) = machines.0.iter().find(|m| m.kind == Kind::Digger && m.working > 0.3)
        && placed.outlet == 0
        && project(plan, m.pose.pos).and_then(|v| at(plan, v.0)).is_some_and(|q| q.covered)
        && project(plan, placed.outlets[0]).is_some_and(|(_, lat)| lat.abs() < 16.0)
    {
        if o.dump.is_none() {
            o.dump = valley(&sim, place, &plan.iter().map(|q| q.p).collect::<Vec<_>>(), 4800.0);
        }
        if let Some(d) = o.dump {
            (placed.outlets[0], placed.gone, placed.told, placed.swing) = (d, 0.0, true, Vec3::ZERO);
        }
    }
    if o.peeled() >= 1.0 {
        return;
    }
    let mut hits: Vec<u16> = Vec::new();
    for p in players.0.iter_mut().filter(|p| p.on.is_none() && p.push.is_none()) {
        // 石の面より外へは出られない
        for (end, len) in [(0, STONE[0]), (1, STONE[1])] {
            let m = o.line[o.mouths[end]];
            if m.distance(p.pos) > 22.0 {
                continue;
            }
            let (q, d) = frame(&o.line, o.mouths[end], end == 1, 0.0);
            let s = (p.pos - q).dot(d);
            if !(-FRONT..len as f32).contains(&s) || (p.pos.y - q.y).abs() > 2.5 {
                continue;
            }
            let (q, d) = frame(&o.line, o.mouths[end], end == 1, s);
            let r = d.cross(Vec3::Y);
            let lat = (p.pos - q).dot(r);
            let side = u16::from(lat > 0.0);
            let id = end as u16 * 100 + ((s.max(0.0) / RING) as u16).min((len as f32 / RING).round() as u16 - 1) * 3 + side;
            if lat.abs() > HALF - 0.38 && lat.abs() < HALF + 0.8 && !o.fell.contains(&id) {
                p.pos -= r * lat.signum() * (lat.abs() - (HALF - 0.38));
            }
        }
        let i = p.input;
        if i.primary && p.tool == Tool::Drill && let Some((g, at)) = o.aimed(i.eye, i.look) {
            p.drilling = Some(at);
            *o.poke.entry(g).or_default() += DT / POKE;
            hits.push(g);
        }
    }
    // 両側が崩れると、支えのない天井も落ちる
    let roofs: Vec<u16> = o.groups.iter().copied().filter(|g| g % 100 % 3 == 2 && !o.fell.contains(g) && o.fell.contains(&(g - 1)) && o.fell.contains(&(g - 2))).collect();
    for g in roofs {
        *o.poke.entry(g).or_default() += DT / 0.45;
    }
    // 掘削機の刃が触れた所
    if let Some(m) = machines.0.iter().find(|m| m.kind == Kind::Digger && m.working > 0.3) {
        let c = m.cutter();
        for s in o.stones.iter().filter(|s| !o.fell.contains(&s.group) && s.at.translation.distance(c) < CUT_R + 0.3) {
            o.poke.insert(s.group, 1.0);
        }
        // 明かりの所は、上から勾配どおりに切り落とすので、その下の石も残らない
        if let Some((s, _)) = project(plan, m.pose.pos + m.forward() * 1.6) && let Some(q) = at(plan, s).filter(|q| !q.covered) {
            for t in o.stones.iter().filter(|t| !o.fell.contains(&t.group) && (t.at.translation - q.p).dot(q.d).abs() < 1.4 && t.at.translation.distance(q.p) < 7.0) {
                o.poke.insert(t.group, 1.0);
            }
        }
    }
    let down: Vec<u16> = o.poke.iter().filter(|(_, t)| **t >= 1.0).map(|(g, _)| *g).collect();
    for g in down {
        o.poke.remove(&g);
        if o.fell.insert(g) && let Some(s) = o.stones.iter().find(|s| s.group == g) {
            cue.write(Cue(Sfx::Drop, s.at.translation));
        }
    }
}

// ---- 表示 ----

#[derive(Default)]
struct Falling {
    e: Option<Entity>,
    v: Vec3,
    spin: Vec3,
    wait: f32,
    age: f32,
    size: f32,
}

#[derive(Resource, Default)]
struct Shown {
    epoch: Option<u32>,
    /// 組ごとの、石のエンティティと番号
    groups: BTreeMap<(usize, u16), Vec<(Entity, usize)>>,
    falling: Vec<Falling>,
    plaque: Option<Entity>,
    drops: Vec<(Entity, Vec3, f32, f32)>,
}

pub struct OldPlugin;
impl Plugin for OldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shown>().add_systems(Update, (show, fall, drip).chain().run_if(resource_exists::<Sim>).run_if(resource_exists::<Models>));
    }
}

fn show(mut commands: Commands, mut shown: ResMut<Shown>, sim: Res<Sim>, mission: Res<Mission>, models: Res<Models>, mut pos: Query<&mut Transform>) {
    let sh = &mut *shown;
    if sh.epoch != Some(sim.epoch) {
        for e in std::mem::take(&mut sh.groups).into_values().flatten().map(|s| s.0).chain(sh.falling.drain(..).filter_map(|f| f.e)).chain(sh.plaque.take()).chain(sh.drops.drain(..).map(|d| d.0)) {
            commands.entity(e).despawn();
        }
        sh.epoch = Some(sim.epoch);
        for (j, job) in mission.jobs.iter().enumerate() {
            for (i, s) in job.old.stones.iter().enumerate().filter(|(_, s)| !job.old.fell.contains(&s.group)) {
                let e = models.spawn(&mut commands, s.model, s.at);
                sh.groups.entry((j, s.group)).or_default().push((e, i));
            }
        }
    }
    let t = sim.world.tick as f32 / 60.0;
    for (j, job) in mission.jobs.iter().enumerate().filter(|(_, j)| j.kind == SiteKind::Old) {
        let o = &job.old;
        for g in &o.fell {
            for (n, (e, i)) in sh.groups.remove(&(j, *g)).into_iter().flatten().enumerate() {
                let s = &o.stones[i];
                let r = |k: i32| rnd(i as i32 + n as i32 * 31, k) - 0.5;
                // 下の石から順に、ばらけて落ちる
                let high = s.at.translation.y - o.line[o.mouths[usize::from(*g >= 100)]].y;
                let part = g % 100 % 3;
                let push = if part == 2 { 0.25 } else { 0.9 + r(1) * 0.9 };
                sh.falling.push(Falling { e: Some(e), v: s.out * push + Vec3::new(r(2), r(3) * 0.4, r(4)) * 0.8, spin: Vec3::new(r(5), r(6), r(7)) * 5.0, wait: (high * if part == 2 { 0.02 } else { 0.06 }).max(0.0) + (r(8) + 0.5) * 0.16, age: 0.0, size: s.at.scale.y.min(s.at.scale.x) * 0.3 });
            }
        }
        // 突いている組は、がたつく
        for (g, k) in &o.poke {
            for (e, i) in sh.groups.get(&(j, *g)).into_iter().flatten() {
                if let Ok(mut q) = pos.get_mut(*e) {
                    let s = &o.stones[*i];
                    let w = (t * 47.0 + *i as f32 * 2.1).sin() * 0.012 * k;
                    q.translation = s.at.translation + s.out * (w + 0.03 * k);
                }
            }
        }
        // 開通した道の脇に、古い扁額を残す
        if job.did(Stage::Pave) && sh.plaque.is_none() && let Some(q) = job.cliff.plan.iter().find(|q| q.covered).and_then(|c| at(&job.cliff.plan, c.s - 13.0)) {
            let p = q.p - q.right() * 4.6;
            let p = p.with_y(sim.surface(p.x, p.z) + 0.3);
            sh.plaque = Some(models.spawn(&mut commands, "old_plaque", Transform::from_translation(p).looking_to((q.right() * 0.8 - q.d * 0.6 + Vec3::Y * 0.12).normalize(), Vec3::Y)));
        }
    }
}

/// 崩れた石。はずんで転がり、しばらく床に残ってから、土に沈んで消える。
fn fall(mut commands: Commands, mut shown: ResMut<Shown>, sim: Res<Sim>, time: Res<Time>, mut pos: Query<&mut Transform>, mut fx: ResMut<crate::fx::Fx>) {
    let dt = time.delta_secs().min(0.05);
    let mut dust = 0;
    shown.falling.retain_mut(|f| {
        let Some((e, mut t)) = f.e.and_then(|e| Some((e, pos.get_mut(e).ok()?))) else { return false };
        if f.wait > 0.0 {
            f.wait -= dt;
            return true;
        }
        f.age += dt;
        if f.age > 6.0 {
            t.translation.y -= dt * 0.28;
            if f.age > 7.6 {
                commands.entity(e).despawn();
                return false;
            }
            return true;
        }
        f.v.y -= 9.8 * dt;
        t.translation += f.v * dt;
        t.rotate(Quat::from_scaled_axis(f.spin * dt));
        let floor = sim.ground(t.translation + Vec3::Y * 0.5) + f.size * 0.55;
        if t.translation.y < floor {
            t.translation.y = floor;
            if f.v.y < -1.8 {
                dust += 1;
                if dust < 8 {
                    fx.dust(t.translation, Vec3::new(f.v.x, 0.6, f.v.z) * 0.5, 1.1);
                }
            }
            f.v.y = if f.v.y < -1.5 { -f.v.y * 0.18 } else { 0.0 };
            let hold = (-dt * 7.0).exp();
            f.v.x *= hold;
            f.v.z *= hold;
            f.spin *= hold;
        }
        true
    });
}

/// 天井からしみ出して落ちる水のしずく。
fn drip(mut commands: Commands, mut shown: ResMut<Shown>, sim: Res<Sim>, mission: Res<Mission>, time: Res<Time>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut pos: Query<&mut Transform>, mut look: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>) {
    let Some(job) = mission.jobs.iter().find(|j| j.kind == SiteKind::Old && !j.old.line.is_empty() && !j.did(Stage::Spray)) else {
        for d in shown.drops.drain(..) {
            commands.entity(d.0).despawn();
        }
        return;
    };
    let o = &job.old;
    if shown.drops.is_empty() {
        let (m, k) = look.get_or_insert_with(|| {
            (meshes.add(Capsule3d::new(0.006, 0.05).mesh().longitudes(6).latitudes(4)), mats.add(StandardMaterial { base_color: Color::srgba(0.75, 0.82, 0.86, 0.75), perceptual_roughness: 0.05, alpha_mode: AlphaMode::Blend, ..default() }))
        });
        for k_ in 0..16 {
            let s = o.mouths[0] as f32 + 17.0 + (o.mouths[1] - o.mouths[0]) as f32 * 0.72 * ((k_ / 2) as f32 + rnd(k_, 41)) / 8.0;
            let i = (s as usize).min(o.line.len() - 1);
            let p = o.line[i] + Vec3::new(rnd(k_, 42) - 0.5, 0.0, rnd(k_, 43) - 0.5) * 1.8;
            let e = commands.spawn((Mesh3d(m.clone()), MeshMaterial3d(k.clone()), Transform::from_translation(p), bevy::light::NotShadowCaster)).id();
            shown.drops.push((e, p, 0.0, rnd(k_, 44) * 2.0));
        }
        return;
    }
    let dt = time.delta_secs().min(0.05);
    for (n, (e, p, v, wait)) in shown.drops.iter_mut().enumerate() {
        let Ok(mut t) = pos.get_mut(*e) else { continue };
        if *wait > 0.0 {
            *wait -= dt;
            if *wait <= 0.0 {
                // 天井を探す
                let top = (20..64).map(|k| k as f32 / 10.0).find(|y| sim.world.solid(to_g(*p + Vec3::Y * *y))).unwrap_or(3.2);
                t.translation = *p + Vec3::Y * (top - 0.04);
                *v = 0.0;
            }
            continue;
        }
        *v += 9.8 * dt;
        t.translation.y -= *v * dt;
        if t.translation.y < p.y {
            t.translation.y = p.y - 3.0;
            *wait = 0.4 + rnd(n as i32 + sim.world.tick as i32, 45) * 1.8;
        }
    }
}

