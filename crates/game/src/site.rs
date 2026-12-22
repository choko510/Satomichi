//! 工事現場に置くもの。作業灯と、自動で伸びるコンベア。

use crate::machines::{Kind, Machines};
use crate::mission::{Mission, Stage};
use crate::player::Placed;
use crate::props::Models;
use crate::sim::{Sim, from_g};
use bevy::prelude::*;

pub struct SitePlugin;
impl Plugin for SitePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Belt>()
            .add_systems(FixedUpdate, trail.run_if(resource_exists::<Sim>))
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

fn trail(mut belt: ResMut<Belt>, machines: Res<Machines>, sim: Res<Sim>, mission: Res<Mission>) {
    // 貫通したら、もう伸ばさない
    let open = |p: Vec3| mission.cliff.plan.iter().min_by(|a, b| a.p.distance_squared(p).total_cmp(&b.p.distance_squared(p))).is_none_or(|q| !q.covered);
    if mission.kind.bore() && mission.did(Stage::Through) && !belt.path.is_empty() {
        return;
    }
    let Some(m) = machines.0.iter().find(|m| m.kind == Kind::Digger) else { return };
    let tail = m.pose.at().transform_point(Vec3::new(0.0, 0.0, 4.3));
    let tail = tail.with_y(sim.ground(tail + Vec3::Y * 1.0));
    // 崖では、掘削機のすぐ後ろから谷側へ落とす短いベルトだけ
    if mission.kind.cliff() && open(m.pose.pos) && mission.cliff.plan.iter().any(|q| q.p.distance(m.pose.pos) < 6.0) {
        if belt.path.len() != 1 || belt.path[0].distance(tail) > 0.4 {
            belt.path = vec![tail];
        }
        return;
    }
    if sim.world.conveyor.outlet.is_none() || mission.kind.cliff() && open(m.pose.pos) {
        belt.path.clear();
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
    let gone = mission.did(Stage::Shape) && sim.world.conveyor.queue == 0;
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
