//! 依頼の一周：坑口をあける → 貫く → 道の形にする → 舗装する → バスが通る。
//!
//! 道筋は決めつけない。どこを通っても、起点から終点まで「車が走れる」ことだけを調べる。
//! 進み具合は全員で一致させるものなので、判定は整数と刻み番号だけで行う。

use crate::player::Notice;
use crate::props::{Models, VillageLight};
use crate::sim::{Sim, feature_point};
use crate::sky::Sky;
use bevy::{light::VolumetricLight, prelude::*};
use serde::{Deserialize, Serialize};
use sim_core::{CELL, METER, World};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::cmp::Reverse;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Portal,
    Through,
    Shape,
    Pave,
    Bus,
    Done,
}
impl Stage {
    pub const ALL: [Stage; 6] = [Stage::Portal, Stage::Through, Stage::Shape, Stage::Pave, Stage::Bus, Stage::Done];
    pub fn title(self) -> &'static str {
        ["坑口をあける", "山を貫く", "道の形にする", "舗装する", "一番バスを迎える", "開通"][self as usize]
    }
    pub fn detail(self) -> &'static str {
        [
            "掘削機に乗り、旗の立つ岩壁を掘り始める",
            "集落の側まで掘り抜く。もろい岩は吹き付けで支える",
            "ずりを谷に盛り、ならして、端から端まで走れる坂にする",
            "舗装機で、起点から集落の道までつなぐ",
            "峠の向こうから、最初のバスがやって来る",
            "道がつながった。このまま好きに掘ってもいい",
        ][self as usize]
    }
}

#[derive(Resource, Default, Clone, Serialize, Deserialize)]
pub struct Mission {
    pub stage: Stage,
    /// 開通した道筋（m）
    pub route: Vec<Vec3>,
    /// 貫通した2つの口
    pub mouths: Vec<Vec3>,
    /// 道が途切れているところ
    #[serde(skip)]
    pub gap: Option<Vec3>,
    #[serde(skip)]
    search: Option<Search>,
    #[serde(skip)]
    wait: u32,
    /// バスが走った距離
    pub bus: f32,
    /// この依頼にかかった刻み
    pub ticks: u32,
}

/// 1m 間隔の点をたどる、少しずつ進める道探し。
#[derive(Clone)]
struct Search {
    paved: bool,
    goal: [i32; 2],
    open: BinaryHeap<Reverse<(u32, u32, Node)>>,
    from: BTreeMap<Node, (Node, u32)>,
    done: BTreeSet<Node>,
    best: (i32, Node),
    lo: [i32; 2],
    hi: [i32; 2],
}
/// 位置（m）と、階層（トンネルと山の上を区別する）、高さ（0.01mm）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Node {
    x: i16,
    z: i16,
    level: i16,
    y: i32,
}

/// バスが走れる勾配の上限（1m あたりの高さ、0.01mm）と、見逃す凹凸。
const MAX_GRADE: i32 = METER * 16 / 100;
const BUMP: i32 = METER * 4 / 100;
/// 左右 1.25m での高さの差の上限。片勾配の山肌を道とみなさないため
const MAX_TILT: i32 = METER * 36 / 100;

fn cell(v: i16) -> i32 {
    v as i32 * 4 + 2
}

/// その点に車が立てるなら、床の高さを返す。
fn stand(w: &World, x: i16, z: i16, y_ref: i32, paved: bool) -> Option<i32> {
    let (cx, cz) = (cell(x), cell(z));
    let y = w.ground(cx, cz, y_ref + METER * 6 / 10);
    if (y - y_ref).abs() > METER {
        return None;
    }
    let free = |dx: i32, dz: i32, up: i32| {
        let c = (y + up).div_euclid(CELL);
        w.voxels.get(cx + dx, c, cz + dz) < 0 || w.terrain.height_clamped(cx + dx, cz + dz) <= y + up
    };
    if !free(0, 0, METER * 31 / 10) {
        return None;
    }
    for (dx, dz) in [(5, 0), (-5, 0), (0, 5), (0, -5)] {
        if !free(dx, dz, METER * 13 / 10) {
            return None;
        }
    }
    for (dx, dz) in [(5, 0), (0, 5)] {
        let (a, b) = (w.ground(cx + dx, cz + dz, y + METER / 2), w.ground(cx - dx, cz - dz, y + METER / 2));
        if (a - y).abs() > MAX_TILT || (b - y).abs() > MAX_TILT {
            return None;
        }
    }
    if paved {
        for (dx, dz) in [(0, 0), (3, 0), (-3, 0), (0, 3), (0, -3)] {
            let i = w.terrain.idx(cx + dx, cz + dz) as u32;
            if w.paved.get(&i).is_none_or(|h| (h - y).abs() > METER * 3 / 10) {
                return None;
            }
        }
    }
    Some(y)
}

/// 調べもの用：点のまわりの高さと、立てるかどうか。
pub fn explain(sim: &Sim, at: Vec3) -> String {
    let w = &sim.world;
    let mut s = String::new();
    for z in -4..=4 {
        for x in -3..=6 {
            let (i, j) = (at.x as i16 + x, at.z as i16 + z);
            let y = w.ground(cell(i), cell(j), (at.y * METER as f32) as i32 + METER);
            let ok = stand(w, i, j, y, false).is_some();
            s += &format!("{:7.2}{}", y as f32 / METER as f32 - at.y, if ok { ' ' } else { 'x' });
        }
        s += "\n";
    }
    s
}

impl Search {
    fn new(sim: &Sim, paved: bool) -> Option<Self> {
        let m = |p: [i64; 3]| [(p[0] / 1024) as i32, (p[1] / 1024) as i32];
        let (a, b) = (m(sim.feat.start), m(sim.feat.goal));
        // 起点の少し手前（すでにある道の上）から始める
        let y0 = sim.feat.start[2] as i32;
        let mut first = None;
        'find: for r in 0..6 {
            for dz in -r..=r {
                for dx in -r..=r {
                    let (x, z) = ((a[0] - 2 + dx) as i16, (a[1] + dz) as i16);
                    if let Some(y) = stand(&sim.world, x, z, y0, paved) {
                        first = Some(Node { x, z, level: (y / (METER * 2)) as i16, y });
                        break 'find;
                    }
                }
            }
        }
        let n = first?;
        let lo = [a[0].min(b[0]) - 40, a[1].min(b[1]) - 45];
        let hi = [a[0].max(b[0]) + 30, a[1].max(b[1]) + 45];
        let mut s = Search {
            paved,
            goal: b,
            open: BinaryHeap::new(),
            from: BTreeMap::new(),
            done: BTreeSet::new(),
            best: (i32::MAX, n),
            lo,
            hi,
        };
        s.from.insert(n, (n, 0));
        s.open.push(Reverse((s.guess(n), 0, n)));
        Some(s)
    }
    fn guess(&self, n: Node) -> u32 {
        let (dx, dz) = ((n.x as i32 - self.goal[0]).unsigned_abs(), (n.z as i32 - self.goal[1]).unsigned_abs());
        10 * dx.max(dz) + 4 * dx.min(dz)
    }
    /// `n` 点だけ進める。終わったら、道筋（なければ空）を返す。
    fn run(&mut self, w: &World, n: usize) -> Option<Vec<Vec3>> {
        for _ in 0..n {
            let Some(Reverse((_, cost, at))) = self.open.pop() else { return Some(vec![]) };
            if !self.done.insert(at) {
                continue;
            }
            let left = self.guess(at) as i32;
            if left < self.best.0 {
                self.best = (left, at);
            }
            if left <= 20 {
                let mut out = vec![at];
                let mut k = at;
                while let Some((p, _)) = self.from.get(&k).filter(|(p, _)| *p != k) {
                    out.push(*p);
                    k = *p;
                }
                out.reverse();
                return Some(out.into_iter().map(|n| n.pos()).collect());
            }
            for (dx, dz, d) in [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10), (1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)] {
                let (x, z) = (at.x + dx, at.z + dz);
                let q = [x as i32, z as i32];
                if q[0] < self.lo[0] || q[1] < self.lo[1] || q[0] > self.hi[0] || q[1] > self.hi[1] {
                    continue;
                }
                let Some(y) = stand(w, x, z, at.y, self.paved) else { continue };
                if (y - at.y).abs() > MAX_GRADE / 10 * d + BUMP {
                    continue;
                }
                let to = Node { x, z, level: (y / (METER * 2)) as i16, y };
                let c = cost + d as u32 + ((y - at.y).unsigned_abs() / (METER as u32 / 20));
                if self.from.get(&to).is_none_or(|(_, o)| c < *o) {
                    self.from.insert(to, (at, c));
                    self.open.push(Reverse((c + self.guess(to), c, to)));
                }
            }
        }
        None
    }
}
impl Node {
    fn pos(self) -> Vec3 {
        Vec3::new(self.x as f32 + 0.625, self.y as f32 / METER as f32, self.z as f32 + 0.625)
    }
}

/// 坑内のつながりを調べる。返すのは、いちばん大きい空洞の大きさ（m³）と、外への口。
pub fn cavity(w: &World) -> (usize, Vec<Vec3>) {
    let void = |p: [i32; 3]| {
        w.voxels.get(p[0], p[1], p[2]) < 0 && w.terrain.height_clamped(p[0], p[2]) > p[1] * CELL
    };
    let mut left: BTreeSet<[i32; 3]> = BTreeSet::new();
    for k in w.voxels.blocks.keys() {
        for i in 0..512 {
            let o = [i & 7, (i >> 3) & 7, i >> 6];
            let p = [0, 1, 2].map(|a| k[a] as i32 * 32 + o[a] * 4 + 2);
            if void(p) {
                left.insert(p);
            }
        }
    }
    let mut best = (0, vec![]);
    while let Some(s) = left.pop_first() {
        let (mut n, mut mouths) = (0, Vec::<Vec3>::new());
        let mut stack = vec![s];
        while let Some(p) = stack.pop() {
            n += 1;
            for d in [[4, 0, 0], [-4, 0, 0], [0, 4, 0], [0, -4, 0], [0, 0, 4], [0, 0, -4]] {
                let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                if left.remove(&q) {
                    stack.push(q);
                } else if d[1] >= 0 && w.terrain.height_clamped(q[0], q[2]) <= q[1] * CELL {
                    let m = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 4.0;
                    // 近い口はひとつにまとめ、低いほうを残す
                    match mouths.iter_mut().find(|o| o.distance(m) < 14.0) {
                        Some(o) if m.y < o.y => *o = m,
                        Some(_) => {}
                        None => mouths.push(m),
                    }
                }
            }
        }
        if n > best.0 {
            best = (n, mouths);
        }
    }
    best
}

/// 起点と終点を結ぶ直線が、山に入るところと出るところ。
pub fn markers(sim: &Sim) -> (Vec3, Vec3) {
    let (a, b) = (feature_point(sim.feat.start), feature_point(sim.feat.goal));
    let n = a.distance(b) as i32 * 2;
    let deep = |k: i32| {
        let p = a.lerp(b, k as f32 / n as f32);
        let size = sim.base_height(p.x, p.z);
        size > p.y + 4.0
    };
    let first = (0..n).find(|k| deep(*k)).unwrap_or(0);
    let last = (0..n).rev().find(|k| deep(*k)).unwrap_or(n);
    (a.lerp(b, first as f32 / n as f32), a.lerp(b, last as f32 / n as f32))
}

pub struct MissionPlugin;
impl Plugin for MissionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Mission>()
            .init_resource::<VillageLight>()
            .add_systems(FixedPostUpdate, progress.run_if(resource_exists::<Sim>))
            .add_systems(
                Update,
                (flags, rings, bus, village_life).run_if(resource_exists::<Sim>).run_if(resource_exists::<Models>),
            );
    }
}

fn progress(sim: Res<Sim>, mut m: ResMut<Mission>, mut say: MessageWriter<Notice>, time: Res<Time>) {
    let w = &sim.world;
    if sim.paused {
        return;
    }
    let mut next = |m: &mut Mission, s: Stage| {
        say.write(Notice(format!("{}：できた", m.stage.title())));
        m.stage = s;
        m.search = None;
        m.gap = None;
        m.wait = 60;
    };
    if m.stage < Stage::Bus {
        m.ticks += 1;
    }
    match m.stage {
        Stage::Portal | Stage::Through if w.tick % 90 == 0 => {
            let (n, mouths) = cavity(w);
            if m.stage == Stage::Portal && n >= 90 && !mouths.is_empty() {
                next(&mut m, Stage::Through);
            }
            let far = mouths.iter().any(|a| mouths.iter().any(|b| a.distance(*b) > 20.0));
            if far && n > 300 {
                m.mouths = mouths;
                next(&mut m, Stage::Shape);
            }
        }
        Stage::Shape | Stage::Pave => {
            if m.wait > 0 {
                m.wait -= 1;
                return;
            }
            let paved = m.stage == Stage::Pave;
            let Some(mut s) = m.search.take().or_else(|| Search::new(&sim, paved)) else {
                m.wait = 60;
                return;
            };
            match s.run(w, 700) {
                None => m.search = Some(s),
                Some(p) if p.is_empty() => {
                    m.gap = Some(s.best.1.pos());
                    m.wait = 90;
                }
                Some(p) => {
                    m.route = p;
                    if paved {
                        m.bus = 0.0;
                    }
                    next(&mut m, if paved { Stage::Bus } else { Stage::Pave });
                }
            }
        }
        Stage::Bus => {
            m.bus += bus_speed(m.bus) * time.delta_secs();
        }
        _ => {}
    }
}

fn bus_speed(s: f32) -> f32 {
    (1.0 + s * 0.35).min(8.5)
}

/// 目標の杭と旗。
fn flags(mut commands: Commands, sim: Res<Sim>, models: Res<Models>, mut done: Local<bool>) {
    if *done {
        return;
    }
    *done = true;
    let (a, b) = markers(&sim);
    for (p, s) in [(a, -1.0), (b, 1.0)] {
        for side in [-4.6, 4.6] {
            let q = p + Vec3::new(s * 1.5, 0.0, side);
            models.spawn(&mut commands, "stake", Transform::from_xyz(q.x, sim.surface(q.x, q.z), q.z));
        }
    }
}

#[derive(Component)]
struct Ring;

/// 開通した坑口に、コンクリートの縁を付ける。
fn rings(mut commands: Commands, m: Res<Mission>, sim: Res<Sim>, models: Res<Models>, old: Query<Entity, With<Ring>>) {
    let want = if m.stage >= Stage::Bus { m.mouths.len().min(2) } else { 0 };
    if old.iter().count() == want {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    if want == 0 {
        return;
    }
    // 道筋が空から山に入る点と、山から空へ出る点に置く
    let covered = |p: Vec3| sim.surface(p.x, p.z) > p.y + 3.0;
    let mut n = 0;
    for w in m.route.windows(7) {
        let (a, b) = (covered(w[3]), covered(w[4]));
        if a != b && n < want {
            let (inner, outer) = if b { (w[6], w[0]) } else { (w[0], w[6]) };
            let d = (outer - inner).with_y(0.0).normalize_or(Vec3::X);
            let p = if b { w[4] } else { w[3] };
            let t = Transform::from_translation(p.with_y(sim.ground(p + Vec3::Y))).looking_to(d, Vec3::Y);
            let e = models.spawn(&mut commands, "portal_ring", t);
            commands.entity(e).insert(Ring);
            n += 1;
        }
    }
    for _ in n..want {
        commands.spawn((Ring, Transform::default(), Visibility::Hidden));
    }
}

/// バスの通り道。本道 → 起点 → 新しい道 → 集落のバス停。
fn bus_line(sim: &Sim, m: &Mission) -> Vec<Vec3> {
    let road = |i: usize| sim.feat.roads[i].points.iter().map(|p| feature_point(*p)).collect::<Vec<_>>();
    let (main, branch, village) = (road(0), road(1), road(2));
    let join = branch[0];
    let mut line: Vec<Vec3> = main.into_iter().filter(|p| p.z < join.z - 3.0 && p.z > 4.0).collect();
    line.extend(branch);
    line.extend(m.route.iter().copied());
    let end = m.route.last().copied().unwrap_or(village[0]);
    let k = (0..village.len()).min_by(|a, b| village[*a].distance(end).total_cmp(&village[*b].distance(end))).unwrap_or(0);
    line.extend(village.into_iter().skip(k + 1).take(26));
    // 角をならす
    let mut even = vec![line[0]];
    for p in &line[1..] {
        while even[even.len() - 1].with_y(0.0).distance(p.with_y(0.0)) >= 1.0 {
            let a = even[even.len() - 1];
            let t = 1.0 / a.with_y(0.0).distance(p.with_y(0.0));
            even.push(a.lerp(*p, t));
        }
    }
    for _ in 0..14 {
        let o = even.clone();
        for i in 1..even.len() - 1 {
            even[i] = (o[i - 1] + o[i] * 2.0 + o[i + 1]) / 4.0;
        }
    }
    even
}

#[derive(Component)]
struct Bus {
    line: Vec<Vec3>,
}

fn bus(
    mut commands: Commands,
    mut m: ResMut<Mission>,
    sim: Res<Sim>,
    models: Res<Models>,
    mut buses: Query<(Entity, &Bus, &crate::props::Parts, &mut Transform)>,
    mut parts: Query<&mut Transform, Without<Bus>>,
    mut say: MessageWriter<Notice>,
) {
    if m.stage < Stage::Bus {
        for (e, ..) in &buses {
            commands.entity(e).despawn();
        }
        return;
    }
    if buses.is_empty() {
        let line = bus_line(&sim, &m);
        let e = models.spawn(&mut commands, "bus", Transform::from_translation(line[0]));
        for x in [-0.82, 0.82] {
            let mut l = commands.spawn((
                SpotLight {
                    intensity: 90_000.0,
                    color: Color::srgb(1.0, 0.93, 0.8),
                    range: 55.0,
                    inner_angle: 0.15,
                    outer_angle: 0.6,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(x, 0.86, -3.7).looking_to(Vec3::new(0.0, -0.07, -1.0), Vec3::Y),
                ChildOf(e),
            ));
            if x < 0.0 {
                l.insert((VolumetricLight, crate::site::Beam(2)));
            }
        }
        commands.entity(e).insert(Bus { line });
        return;
    }
    for (_, b, p, mut t) in &mut buses {
        let last = b.line.len() as f32 - 3.0;
        let s = m.bus.min(last);
        let at = |s: f32| {
            let s = s.clamp(0.0, last + 1.0);
            let k = s as usize;
            let q = b.line[k].lerp(b.line[k + 1], s.fract());
            // 路面のわずかな凹凸を拾いすぎないよう、道の高さと地面の高さをまぜる
            q.with_y(sim.ground(q + Vec3::Y * 0.8))
        };
        let side = |a: Vec3, c: Vec3| (a - c).with_y(0.0).normalize_or(Vec3::NEG_Z).cross(Vec3::Y) * -1.2;
        let (front, rear) = (at(s + 2.3), at(s - 2.1));
        let off = side(front, rear);
        let (front, rear) = (front + off, rear + off);
        let mid = rear.lerp(front, 0.477);
        let want = Transform::from_translation(mid).looking_at(front + (front - rear), Vec3::Y);
        t.translation = if t.translation.distance(want.translation) > 3.0 {
            want.translation
        } else {
            Vec3::new(want.translation.x, t.translation.y + (want.translation.y - t.translation.y) * 0.2, want.translation.z)
        };
        t.rotation = t.rotation.slerp(want.rotation, 0.2);
        for (n, e) in p.0.iter().filter(|(n, _)| n.starts_with("wheel_")) {
            if let Ok(mut w) = parts.get_mut(*e) {
                let steer = if n.starts_with("wheel_0") {
                    let f = at(s + 5.0) - at(s + 2.3);
                    let b = at(s + 2.3) - at(s - 2.1);
                    crate::machines::wrap(f32::atan2(-f.x, -f.z) - f32::atan2(-b.x, -b.z)) * 0.8
                } else {
                    0.0
                };
                w.rotation = Quat::from_rotation_y(steer) * Quat::from_rotation_x(-s / 0.42);
            }
        }
        if m.stage == Stage::Bus && s >= last {
            m.stage = Stage::Done;
            say.write(Notice("開通。集落に、明かりがともりました".into()));
        }
    }
}

/// 開通したら夕方になり、灯りが増える。
fn village_life(m: Res<Mission>, mut life: ResMut<VillageLight>, mut sky: ResMut<Sky>, time: Res<Time>, mut evening: Local<bool>) {
    let want = if m.stage >= Stage::Done { 1.2 } else { 0.4 };
    life.life += (want - life.life) * (time.delta_secs() * 0.4).min(1.0);
    if m.stage == Stage::Bus && !*evening {
        *evening = true;
        sky.hour = 17.7;
        sky.speed = 0.75 / 60.0;
    }
    if *evening && sky.hour >= 18.75 {
        sky.speed = 0.0;
    }
    if m.stage < Stage::Bus {
        *evening = false;
    }
}
