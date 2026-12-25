//! 工事現場に置くもの。作業灯と、自動で伸びるコンベア。

use crate::machines::{Kind, Machines};
use crate::mission::{Mission, Stage};
use crate::player::{Notice, Placed};
use crate::props::Models;
use crate::sim::{Sim, from_g};
use bevy::prelude::*;
use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};
use sim_core::{EditKind, worldgen::SiteKind};

pub struct SitePlugin;
impl Plugin for SitePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Belt>()
            .add_systems(Update, (lamps, head_lamps, near_shadows, belt).run_if(resource_exists::<Models>).run_if(resource_exists::<Sim>));
    }
}

/// 作業灯（`Placed::lamps` の番号）
#[derive(Component)]
struct WorkLamp(usize);
/// 歩いている人のヘッドランプ（プレイヤー番号）
#[derive(Component)]
struct HeadLamp(u8);

fn head_lamps(
    mut commands: Commands,
    players: Res<crate::player::Players>,
    machines: Res<crate::machines::Machines>,
    sim: Res<Sim>,
    fixed: Res<Time<Fixed>>,
    mut lamps: Query<(Entity, &HeadLamp, &mut Transform)>,
) {
    let lit = |id: u8| players.0.iter().find(|p| p.id == id && p.lamp_on && p.on.is_none());
    for (e, l, mut t) in &mut lamps {
        match lit(l.0) {
            Some(p) => *t = at_brow(p.view(&sim, &machines, fixed.overstep_fraction())),
            None => commands.entity(e).despawn(),
        }
    }
    for p in players.0.iter().filter(|p| lit(p.id).is_some() && !lamps.iter().any(|(_, l, _)| l.0 == p.id)) {
        commands.spawn((
            HeadLamp(p.id),
            SpotLight {
                intensity: 6_000.0,
                color: Color::srgb(1.0, 0.95, 0.87),
                range: 45.0,
                radius: 0.03,
                inner_angle: 0.2,
                outer_angle: 0.7,
                // 目のすぐ上にあるので、影はほとんど見えない
                shadow_maps_enabled: false,
                ..default()
            },
            at_brow(p.view(&sim, &machines, fixed.overstep_fraction())),
        ));
    }
}

fn at_brow(eye: Transform) -> Transform {
    Transform { translation: eye.translation + eye.up() * 0.12, ..eye }
}

/// 影を付けられる灯り。影は1つごとに場面全体を描き直すので重く（CPUだけで約1ms）、
/// 暗い場所にあって、カメラに近いものだけに付ける。数が小さいほど優先する。
#[derive(Component)]
pub struct Beam(pub u8);

const SHADOWED: usize = 2;
fn near_shadows(
    mut commands: Commands,
    sim: Res<Sim>,
    sky: Res<crate::sky::Sky>,
    cams: Query<&GlobalTransform, With<crate::sky::MainCamera>>,
    mut beams: Query<(Entity, &GlobalTransform, &Beam, &InheritedVisibility, &mut SpotLight)>,
    mut near: Local<Vec<(u8, u32, Entity)>>,
) {
    let Some(eye) = cams.iter().next().map(|c| c.translation()) else { return };
    let day = sky.is_day();
    near.clear();
    for (e, t, b, v, _) in &beams {
        let p = t.translation();
        let d = p.distance_squared(eye);
        // 昼の屋外では、日光に負けて影が見えない
        let dark = !day || sim.surface(p.x, p.z) > p.y + 1.5;
        if v.get() && dark && d < 45.0 * 45.0 {
            near.push((b.0, d as u32, e));
        }
    }
    near.sort_unstable();
    near.truncate(SHADOWED);
    for (e, _, _, _, mut l) in &mut beams {
        let on = near.iter().any(|n| n.2 == e);
        if l.shadow_maps_enabled != on {
            l.shadow_maps_enabled = on;
            // 木の影は、影だけの層にある
            commands.entity(e).insert(bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::foliage::SHADOW_LAYER]));
        }
    }
}

/// 置いた作業灯の一覧と、画面の作業灯を合わせる。
/// 足元の土が動いたら、灯りも一緒に下がり、坂では傾く。
fn lamps(
    mut commands: Commands,
    mut placed: ResMut<Placed>,
    models: Res<Models>,
    sim: Res<Sim>,
    time: Res<Time>,
    mut old: Query<(Entity, &WorkLamp, &mut Transform)>,
) {
    let tilt = |p: Vec3| {
        let h = |dx: f32, dz: f32| sim.ground(p + Vec3::new(dx, 0.7, dz));
        let n = Vec3::new(h(-0.5, 0.0) - h(0.5, 0.0), 1.0, h(0.0, -0.5) - h(0.0, 0.5)).normalize();
        // 三脚で水平に直せる分をのぞく。急な坂でも倒れるほどには傾けない
        Quat::from_rotation_arc(Vec3::Y, Vec3::Y.lerp(n, 0.45).normalize())
    };
    let k = 1.0 - (-time.delta_secs() * 9.0).exp();
    for i in 0..placed.lamps.len() {
        let p = placed.lamps[i].0;
        let d = sim.ground(p + Vec3::Y * 0.7) - p.y;
        if d.abs() > 0.004 {
            placed.lamps[i].0.y += d * k;
        }
    }
    let mut have = 0;
    for (e, l, mut t) in &mut old {
        match placed.lamps.get(l.0) {
            Some((p, yaw)) => {
                have += 1;
                t.set_if_neq(Transform::from_translation(*p).with_rotation(tilt(*p) * Quat::from_rotation_y(*yaw)));
            }
            None => commands.entity(e).despawn(),
        }
    }
    let head = models.point("worklight", "lamp_0").translation;
    for (i, (p, yaw)) in placed.lamps.iter().enumerate().skip(have) {
        let e = models.spawn(&mut commands, "worklight", Transform::from_translation(*p).with_rotation(tilt(*p) * Quat::from_rotation_y(*yaw)));
        commands.entity(e).insert(WorkLamp(i)).with_child((
            Beam(1),
            SpotLight {
                intensity: 420_000.0,
                color: Color::srgb(1.0, 0.93, 0.8),
                range: 45.0,
                radius: 0.15,
                inner_angle: 0.6,
                outer_angle: 1.25,
                shadow_maps_enabled: false,
                shadow_depth_bias: 0.05,
                shadow_normal_bias: 5.0,
                shadow_map_near_z: 0.5,
                ..default()
            },
            Transform::from_translation(head + Vec3::NEG_Z * 0.12).looking_to(Vec3::new(0.0, -0.1, -1.0), Vec3::Y),
        ));
    }
}

/// コンベアの通り道。掘削機が進んだ跡をたどる。
#[derive(Resource, Default)]
pub struct Belt {
    pub path: Vec<Vec3>,
    /// 離れた場所で掘っている間だけある、もとの現場のベルト
    pub home: Option<Home>,
    /// 今いない現場の、ベルトと出口。戻ったときに、そのまま使う
    pub kept: BTreeMap<usize, Home>,
    /// 掘っていない間に、ベルトに残っていた土。移った先で掘り始めた分と区別する
    rest: u64,
    /// 描いたときの道と出口
    drawn: (Vec<Vec3>, Option<Vec3>),
    parts: Vec<(&'static str, Entity)>,
    /// 描いている出口の位置。計算の出口をなめらかに追う
    head: Option<Vec3>,
    /// 前に地面の高さを見てからの時間
    since: f32,
    /// 出口から掘削機までの、ベルト上面の折れ線
    line: Vec<Vec3>,
    phase: f32,
    lift: f32,
}
const PITCH: f32 = 3.0;
/// 出口からこれより離れた所には、地上ではベルトをつながない（m）。坑内では、掘った跡に沿ってどこまでも伸びる
const REACH: f32 = 60.0;

/// 離れた場所で掘っている間、残しておく現場のベルト。
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Home {
    pub path: Vec<Vec3>,
    /// 出口の決め方（灯りは入れない）
    placed: Placed,
}

/// ベルトの道筋と、離れた場所での出口を決める。出口は地形の結果に関わるので、刻みの中で動かす。
pub fn trail(mut belt: ResMut<Belt>, machines: Res<Machines>, mut sim: ResMut<Sim>, mission: Res<Mission>, mut placed: ResMut<Placed>, mut say: MessageWriter<Notice>) {
    let belt = &mut *belt;
    let open = |p: Vec3| mission.cliff.plan.iter().min_by(|a, b| a.p.distance_squared(p).total_cmp(&b.p.distance_squared(p))).is_none_or(|q| !q.covered);
    let Some(m) = machines.0.iter().find(|m| m.kind == Kind::Digger) else { return };
    let tail = m.pose.at().transform_point(Vec3::new(0.0, 0.0, 4.3));
    let tail = tail.with_y(sim.ground(tail + Vec3::Y * 1.0));
    let digging = m.working > 0.05 && m.load > 0.02;
    if m.working <= 0.05 {
        belt.rest = sim.world.conveyor.queue;
    }
    let flat = |a: Vec3, b: Vec3| a.xz().distance(b.xz());
    // 残しておいたベルトの所へ戻ったら、つなぎ直す
    if belt.home.as_ref().is_some_and(|h| flat(h.placed.outlet_now(), tail) < REACH * 0.8 || h.path.iter().any(|p| p.distance(tail) < PITCH)) {
        flush(&mut sim, placed.by);
        let h = belt.home.take().unwrap_or_default();
        *placed = Placed { lamps: std::mem::take(&mut placed.lamps), ..h.placed };
        belt.path = h.path;
    }
    let out = placed.outlet_now();
    // つづら折りでは、起点から掘削機まで、道に沿って伸ばす
    if mission.kind == SiteKind::Bends && belt.home.is_none() && placed.outlet == 0 && let Some((s, lat)) = crate::finish::project(&mission.cliff.plan, m.pose.pos) && lat.abs() < 6.0 && s > 1.0 {
        if digging {
            let n = ((s - 3.0).max(0.0) / PITCH) as usize;
            belt.path = (0..=n).filter_map(|k| crate::finish::at(&mission.cliff.plan, k as f32 * PITCH)).map(|q| q.p).collect();
        }
        return;
    }
    // 崖では、掘削機のすぐ後ろから谷側へ落とす短いベルトだけ
    let cliff = mission.kind.cliff() && open(m.pose.pos) && belt.home.is_none();
    if cliff && mission.cliff.plan.iter().any(|q| q.p.distance(m.pose.pos) < 6.0) {
        // 貫通した後は、坑内のベルトをそのまま残す
        if !(mission.kind.bore() && mission.did(Stage::Through)) && (belt.path.len() != 1 || belt.path[0].distance(tail) > 0.4) {
            belt.path = vec![tail];
        }
        return;
    }
    // 出口から届く所か、掘った坑道の続きにいるときだけ、つながっている
    let roofed = |sim: &Sim, p: Vec3| sim.surface(p.x, p.z) > p.y + 2.0;
    let next = belt.path.last().is_some_and(|p| p.distance(tail) <= PITCH * 8.0);
    let inside = roofed(&sim, tail);
    let near = flat(out, tail) < REACH || next && digging || inside && belt.path.iter().any(|p| p.distance(tail) <= PITCH * 8.0);
    // 貫通したら、もう伸ばさない
    let through = belt.home.is_none() && mission.kind.bore() && mission.did(Stage::Through) && !belt.path.is_empty();
    // ベルトのない坑内で掘ったときは、そばに落とすと埋まるので、もとの出口のままにする
    if !near && digging && !inside {
        // 離れた場所で掘り始めた。もとのベルトは現場に残し、土はすぐそばへ落とす
        if belt.rest > 0 {
            flush(&mut sim, placed.by);
        }
        if belt.home.is_none() {
            belt.home = Some(Home { path: std::mem::take(&mut belt.path), placed: Placed { lamps: Vec::new(), ..placed.clone() } });
        }
        let outlets = beside(&sim, tail, m.forward());
        *placed = Placed { lamps: std::mem::take(&mut placed.lamps), by: placed.by, outlets, told: true, ..default() };
        belt.path = vec![tail];
        say.write(Notice("ベルトの出口を、掘削機のそばに置きました（4 の道具で動かせます）".into()));
        return;
    }
    if through {
        return;
    }
    if sim.world.conveyor.outlet.is_none() || cliff {
        belt.path.clear();
        return;
    }
    if !digging && !inside {
        // 地上を走るだけでは伸ばさない。離れたら地上の分を片付け、届く所で止まれば、出口からまっすぐつなぐ
        if belt.path.last().is_none_or(|p| p.distance(tail) > PITCH * 2.5) {
            while belt.path.last().is_some_and(|p| !roofed(&sim, *p)) {
                belt.path.pop();
            }
            if near && belt.path.is_empty() && m.speed.abs() < 0.05 {
                belt.path.push(tail);
            }
        }
        return;
    }
    if !near {
        return;
    }
    // 戻ってきたら、その分だけ縮める
    let n = belt.path.len();
    if let Some(k) = belt.path.iter().take(n.saturating_sub(1)).position(|p| p.distance(tail) < PITCH * 0.8) {
        belt.path.truncate(k + 1);
        return;
    }
    match belt.path.last() {
        None => belt.path.push(tail),
        Some(p) if p.distance(tail) > PITCH * 8.0 => belt.path = vec![tail],
        Some(p) if p.distance(tail) >= PITCH => belt.path.push(tail),
        _ => {}
    }
}

/// ベルトに残った土を、今の出口に落とす。
fn flush(sim: &mut Sim, by: u8) {
    if sim.world.conveyor.queue > 0 {
        sim.push(by, 200, EditKind::Flush);
    }
}

/// 掘削機のそばの、土を落とせる低い所を2つ選ぶ。道、家、置いてある物は避ける。
fn beside(sim: &Sim, at: Vec3, forward: Vec3) -> [Vec3; 2] {
    let t = &sim.world.terrain;
    let clear = |p: Vec3| {
        let road = (-2..=2).flat_map(|x| (-2..=2).map(move |z| (x, z))).any(|(x, z)| {
            let (x, z) = ((p.x * 4.0) as i32 + x * 8, (p.z * 4.0) as i32 + z * 8);
            !t.inside(x, z) || t.kind(t.idx(x, z)) == sim_core::Kind::Asphalt
        });
        !road && sim.solids.iter().all(|h| h.at.xz().distance(p.xz()) > h.half.xz().length() + 5.0)
    };
    // 掘っていく前のほうは避ける
    let mut all: Vec<(bool, f32, Vec3)> = (4..=12)
        .flat_map(|k| [11.0, 14.0, 17.0].map(|r| (k, r)))
        .map(|(k, r)| {
            let p = at + Quat::from_rotation_y(k as f32 / 16.0 * std::f32::consts::TAU) * forward.with_y(0.0).normalize_or(Vec3::NEG_Z) * r;
            let y = sim.surface(p.x, p.z);
            (!clear(p), (y - at.y).max(-6.0) + r * 0.1, p.with_y(y + 3.0))
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let first = all[0].2;
    let other = all.iter().find(|p| p.2.distance(first) > 12.0).map_or(first, |p| p.2);
    [first, other]
}

fn belt(
    mut commands: Commands,
    mut belt: ResMut<Belt>,
    sim: Res<Sim>,
    models: Res<Models>,
    time: Res<Time>,
    mut at: Query<&mut Transform>,
    mission: Res<Mission>,
) {
    let belt = &mut *belt;
    // 舗装が始まれば、残りの土を流し終えたところで片付ける
    let gone = mission.did(if mission.kind == SiteKind::Bends { Stage::Cut } else { Stage::Shape }) && sim.world.conveyor.queue == 0 && belt.home.is_none();
    let outlet = sim.world.conveyor.outlet.filter(|_| !gone);
    let run = if sim.world.conveyor.queue > 0 || sim.world.conveyor.flowing > 0 { 1.0 } else { 0.0 };
    belt.lift += (run - belt.lift) * (time.delta_secs() * 3.0).min(1.0);
    belt.phase = (belt.phase + time.delta_secs() * 2.2 * belt.lift).rem_euclid(3000.0);
    // 出口が動いたときは、ベルトがゆっくり伸びて見えるように追う。遠くへ付け替えたときは、すぐに移す
    let to = outlet.map(from_g);
    belt.head = match (belt.head, to) {
        (Some(h), Some(t)) if h.distance(t) < 3.0 => Some(h + (t - h).clamp_length_max(time.delta_secs() * 0.6)),
        _ => to,
    };
    belt.since += time.delta_secs();
    if belt.drawn.0 == belt.path && belt.drawn.1 == belt.head && belt.since < 0.4 {
        return;
    }
    belt.since = 0.0;
    belt.drawn = (belt.path.clone(), belt.head);
    belt.line.clear();
    // 置くものの名前と位置。同じ並びなら、作り直さずに動かす
    let mut want: Vec<(&'static str, Transform)> = Vec::new();
    if let (Some(end), false) = (belt.head, belt.path.is_empty()) {
        // 道の右端に寄せて置く
        let mut line = vec![end];
        for (i, p) in belt.path.iter().enumerate() {
            let a = belt.path[i.saturating_sub(1)];
            let b = belt.path[(i + 1).min(belt.path.len() - 1)];
            let d = (b - a).with_y(0.0).normalize_or_zero();
            let q = *p + d.cross(Vec3::Y) * 2.35;
            line.push(q.with_y(sim.ground(q + Vec3::Y * 1.2) + 1.0));
        }
        // 出口までの長い区間も、およそ 3m ずつに分ける
        for w in line.windows(2) {
            let n = (w[0].distance(w[1]) / PITCH).round().max(1.0);
            for k in 0..n as usize {
                let a = w[0].lerp(w[1], k as f32 / n);
                let b = w[0].lerp(w[1], (k + 1) as f32 / n);
                if a.distance(b) < 0.05 {
                    continue;
                }
                let mut t = Transform::from_translation((a + b) / 2.0).looking_to(a - b, Vec3::Y);
                t.scale.z = a.distance(b) / PITCH;
                t.translation -= t.up() * 1.0;
                want.push(("conveyor", t));
                want.push(("conveyor_belt", t));
                // 脚は地面まで届かせる。高いところは、組んだ支柱になる
                let ground = sim.ground(b.with_y(b.y + 0.2));
                let h = b.y - 0.22 - ground;
                if h > 0.12 {
                    let f = (a - b).with_y(0.0).normalize_or(Vec3::NEG_Z);
                    let base = Transform::from_translation(b.with_y(ground)).looking_to(f, Vec3::Y);
                    want.push(("conveyor_foot", base));
                    let n = (h / 1.6).ceil().max(1.0);
                    for i in 0..n as usize {
                        let mut t = base;
                        t.translation.y += h / n * i as f32;
                        t.scale.y = h / n;
                        want.push((if h > 1.6 { "conveyor_tower" } else { "conveyor_leg" }, t));
                    }
                }
            }
        }
        if let Some(next) = line.get(1) {
            let d = (end - *next).with_y(0.0).normalize_or(Vec3::NEG_Z);
            want.push(("conveyor_head", Transform::from_translation(end - Vec3::Y).looking_to(d, Vec3::Y)));
        }
        belt.line = line;
    }
    if want.iter().map(|w| w.0).eq(belt.parts.iter().map(|p| p.0)) {
        for ((_, t), (_, e)) in want.iter().zip(&belt.parts) {
            if let Ok(mut q) = at.get_mut(*e) {
                q.set_if_neq(*t);
            }
        }
        return;
    }
    for (_, e) in belt.parts.drain(..) {
        commands.entity(e).despawn();
    }
    belt.parts = want.into_iter().map(|(n, t)| (n, models.spawn(&mut commands, n, t))).collect();
}

/// ベルトの上を流れる土の位置を求めるための、道の長さと進み。
impl Belt {
    /// どの現場にもつながっていない状態に戻す。
    pub fn clear(&mut self) {
        self.path.clear();
        self.home = None;
        self.kept.clear();
    }
    /// 今の現場を `from` から `to` に替える。ベルトに残った土は前の現場に落とし、前の現場の出口と坑内の道筋は取っておく。
    pub fn change(&mut self, sim: &mut Sim, placed: &mut Placed, from: usize, to: usize) {
        flush(sim, placed.by);
        let (lamps, by) = (std::mem::take(&mut placed.lamps), placed.by);
        let mut old = self.home.take().unwrap_or_else(|| Home { path: std::mem::take(&mut self.path), placed: placed.clone() });
        while old.path.last().is_some_and(|p| sim.surface(p.x, p.z) < p.y + 2.0) {
            old.path.pop();
        }
        self.kept.insert(from, old);
        let new = self.kept.remove(&to).unwrap_or_else(|| Home { path: Vec::new(), placed: Placed::new(sim, to) });
        *placed = Placed { lamps, by, ..new.placed };
        self.path = new.path;
    }
    /// 前の版の保存には、地上をどこまでも伸びたベルトが残っていることがある。先のほうの、出口から離れた地上の分を外す。
    pub fn tidy(&mut self, sim: &Sim) {
        let Some(out) = sim.world.conveyor.outlet.map(from_g) else { return };
        let far = |p: &Vec3| p.xz().distance(out.xz()) > REACH && sim.surface(p.x, p.z) < p.y + 2.0;
        while self.path.last().is_some_and(far) {
            self.path.pop();
        }
    }
    /// もとの現場に残っている分も含めた、坑内の道筋
    pub fn works(&self) -> &[Vec3] {
        self.home.as_ref().map_or(&self.path, |h| &h.path)
    }
    /// 0 = 止まっている、1 = 動いている
    pub fn moving(&self) -> f32 {
        self.lift
    }
    /// 動き始めてから流れた距離（m）
    pub fn travel(&self) -> f32 {
        self.phase
    }
    /// 描いている出口の位置
    pub fn end(&self) -> Option<Vec3> {
        self.line.first().copied()
    }
    /// 出口の向き
    pub fn end_dir(&self) -> Vec3 {
        match &self.line[..] {
            [a, b, ..] => (*a - *b).with_y(0.0).normalize_or(Vec3::NEG_Z),
            _ => Vec3::NEG_Z,
        }
    }
    /// 掘削機側から `s` m 進んだベルトの上と、横の向き
    pub fn along(&self, s: f32) -> Option<(Vec3, Vec3)> {
        let mut s = s;
        if s < 0.0 {
            return None;
        }
        for w in self.line.windows(2).rev() {
            let l = w[0].distance(w[1]);
            if s <= l {
                let d = (w[0] - w[1]) / l.max(1e-3);
                return Some((w[1] + d * s, d.cross(Vec3::Y).normalize_or_zero()));
            }
            s -= l;
        }
        None
    }
    /// いちばん近いところまでの、掘削機側からの距離
    pub fn nearest(&self, p: Vec3) -> f32 {
        let (mut best, mut at, mut s) = (f32::MAX, 0.0, 0.0);
        for w in self.line.windows(2).rev() {
            let l = w[0].distance(w[1]);
            let t = ((p - w[1]).dot(w[0] - w[1]) / (l * l).max(1e-4)).clamp(0.0, 1.0);
            let d = p.distance(w[1].lerp(w[0], t));
            if d < best {
                (best, at) = (d, s + t * l);
            }
            s += l;
        }
        at
    }
}
