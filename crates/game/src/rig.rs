//! 掘っている間の坑内にある仮の設備：鋼の支保工、岩を縫うロックボルト、送風管、電線と裸電球、排水管。
//! 見た目だけで、掘削機が進んだ跡に沿って、岩の面を調べながら置く。覆工が始まると片付く。

use crate::machines::{Kind, Machines, ray};
use crate::mission::{Mission, Stage};
use crate::props::{Models, PropMat};
use crate::sim::Sim;
use crate::site::Belt;
use crate::works::{Frame, Shape};
use bevy::{light::NotShadowCaster, prelude::*};

pub struct RigPlugin;
impl Plugin for RigPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Rig>().add_systems(Update, rig.run_if(resource_exists::<Models>).run_if(resource_exists::<Sim>));
    }
}

const RAYS: usize = 19;
const LOW: f32 = -0.42;
fn angle(k: usize) -> f32 {
    LOW + (std::f32::consts::PI - 2.0 * LOW) * k as f32 / (RAYS - 1) as f32
}

/// 1か所の断面。岩までの距離を、右下から天井を回って左下まで調べたもの。
#[derive(Clone, Copy)]
struct Section {
    at: Vec3,
    dir: Vec3,
    far: [f32; RAYS],
}
impl Section {
    fn new(sim: &Sim, floor: Vec3, dir: Vec3) -> Option<Self> {
        let at = floor + Vec3::Y * 1.7;
        if sim.surface(at.x, at.z) < floor.y + 5.0 {
            return None;
        }
        let mut s = Self { at, dir, far: [0.0; RAYS] };
        for k in 0..RAYS {
            s.far[k] = ray(sim, at, s.out(angle(k)), 7.5)?.distance(at);
        }
        Some(s)
    }
    fn right(&self) -> Vec3 {
        self.dir.cross(Vec3::Y)
    }
    fn out(&self, a: f32) -> Vec3 {
        self.right() * a.cos() + Vec3::Y * a.sin()
    }
    /// 向き `a` の岩の面から、`gap` だけ手前。でこぼこはならす。
    fn wall(&self, a: f32, gap: f32) -> Vec3 {
        let k = ((a - LOW) / (std::f32::consts::PI - 2.0 * LOW) * (RAYS - 1) as f32).clamp(0.0, (RAYS - 1) as f32);
        let i = (k as usize).min(RAYS - 2);
        let f = |i: usize| {
            let (p, q) = (self.far[i.saturating_sub(1)], self.far[(i + 1).min(RAYS - 1)]);
            ((p + q) / 2.0).min(self.far[i])
        };
        self.at + self.out(a) * (f(i) + (f(i + 1) - f(i)) * (k - i as f32) - gap)
    }
}

#[derive(Resource, Default)]
struct Rig {
    epoch: u32,
    spots: Vec<(Vec3, Option<Section>)>,
    turn: usize,
    stale: bool,
    wait: f32,
    parts: Vec<Entity>,
    /// 鋼、送風管、電線、管、電球
    mats: Option<([Handle<PropMat>; 4], Handle<StandardMaterial>)>,
}

/// 丸い管を、点の列に沿って通す。`r` は進んだ距離ごとの太さ。
fn tube(s: &mut Shape, path: &[Vec3], sides: usize, fine: usize, r: impl Fn(usize) -> f32) {
    let n = path.len();
    if n < 2 {
        return;
    }
    let mut far = 0.0;
    let mut frames = Vec::new();
    for i in 0..n - 1 {
        let at = |k: i32| path[(i as i32 + k).clamp(0, n as i32 - 1) as usize];
        for j in 0..fine {
            let t = j as f32 / fine as f32;
            let p = at(-1).catmull(at(0), at(1), at(2), t);
            far += frames.last().map_or(0.0, |f: &Frame| f.0.distance(p));
            frames.push(Frame(p, Vec3::X, Vec3::Y, far));
        }
    }
    frames.push(Frame(path[n - 1], Vec3::X, Vec3::Y, far));
    for i in 0..frames.len() {
        let d = (frames[(i + 1).min(frames.len() - 1)].0 - frames[i.saturating_sub(1)].0).normalize_or(Vec3::Z);
        let side = d.cross(Vec3::Y).normalize_or(Vec3::X);
        let k = r(i);
        (frames[i].1, frames[i].2) = (side * k, side.cross(d) * k);
    }
    let ring: Vec<_> = (0..=sides).map(|k| Vec2::from_angle(-(k as f32) * std::f32::consts::TAU / sides as f32)).map(|v| (v, v, v.x)).collect();
    s.smooth(&frames, &ring, [1.0, 0.0, 0.0, 1.0]);
}
trait Catmull {
    fn catmull(self, b: Self, c: Self, d: Self, t: f32) -> Self;
}
impl Catmull for Vec3 {
    fn catmull(self, b: Self, c: Self, d: Self, t: f32) -> Self {
        0.5 * (2.0 * b + (c - self) * t + (2.0 * self - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - self - 3.0 * c + d) * t * t * t)
    }
}

#[allow(clippy::too_many_arguments)]
fn rig(
    mut commands: Commands,
    mut rig: ResMut<Rig>,
    sim: Res<Sim>,
    belt: Res<Belt>,
    mission: Res<Mission>,
    machines: Res<Machines>,
    models: Res<Models>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<PropMat>>,
    mut plain: ResMut<Assets<StandardMaterial>>,

) {

    let rig = &mut *rig;
    if rig.epoch != sim.epoch {
        rig.epoch = sim.epoch;
        rig.spots.clear();
        rig.stale = true;
    }
    let on = mission.kind.bore() && !mission.did(Stage::Pave);
    let digger = machines.0.iter().find(|m| m.kind == Kind::Digger).map(|m| m.pose.pos);
    let floors: &[Vec3] = if on { belt.works() } else { &[] };
    // 道筋が短くなった所や、別の現場に替わった所からは、調べ直す
    let same = rig.spots.iter().zip(floors).take_while(|(s, p)| s.0 == **p).count();
    if rig.spots.len() > same {
        rig.spots.truncate(same);
        rig.stale = true;
    }
    let look = |i: usize| {
        let p = floors[i];
        let d = (floors[(i + 1).min(floors.len() - 1)] - floors[i.saturating_sub(1)]).with_y(0.0).normalize_or_zero();
        // 掘っている所のすぐ後ろには、まだ置けない
        if d == Vec3::ZERO || digger.is_some_and(|q| q.distance(p) < 9.0) {
            return None;
        }
        Section::new(&sim, p.with_y(sim.ground(p + Vec3::Y)), d)
    };
    // 新しい所は数か所ずつ、前に調べた所は1か所ずつ見直す。掘り広げたら、置き直す
    for _ in 0..6 {
        let i = rig.spots.len();
        if i >= floors.len() {
            break;
        }
        rig.spots.push((floors[i], look(i)));
        rig.stale = true;
    }
    if !rig.spots.is_empty() {
        rig.turn = (rig.turn + 1) % rig.spots.len();
        let (i, new) = (rig.turn, look(rig.turn));
        let same = match (&rig.spots[i].1, &new) {
            (Some(a), Some(b)) => a.at.distance(b.at) < 0.1 && a.far.iter().zip(&b.far).all(|(a, b)| (a - b).abs() < 0.1),
            (None, None) => true,
            _ => false,
        };
        if !same {
            rig.spots[i] = (floors[i], new);
            rig.stale = true;
        }
    }
    rig.wait -= time.delta_secs();
    if !rig.stale || rig.wait > 0.0 {
        return;
    }
    (rig.stale, rig.wait) = (false, 0.7);
    for e in rig.parts.drain(..) {
        commands.entity(e).despawn();
    }
    let (looks, glow) = rig
        .mats
        .get_or_insert_with(|| {
            let mut m = |c: [f32; 3], metal, rough, skin| models.made(Color::linear_rgb(c[0], c[1], c[2]), metal, rough, skin, &mut mats);
            let looks = [m([0.17, 0.13, 0.1], 0.6, 0.62, "steel"), m([0.42, 0.27, 0.06], 0.0, 0.55, "duct"), m([0.02, 0.02, 0.022], 0.0, 0.6, "rubber"), m([0.3, 0.31, 0.31], 0.7, 0.5, "galva")];
            // 布の管は、よごれのむらを弱く
            if let Some(mut duct) = mats.get_mut(&looks[1]) {
                duct.extension.dirt(0.3);
            }
            (
                looks,
                plain.add(StandardMaterial { base_color: Color::WHITE, emissive: LinearRgba::rgb(1.0, 0.86, 0.62) * 9000.0, ..default() }),
            )
        })
        .clone();
    let [mut steel, mut duct, mut wire, mut pipe, mut bulb] = [0; 5].map(|_| Shape::default());
    let mut lights = Vec::new();
    for run in rig.spots.chunk_by(|a, b| a.1.is_some() == b.1.is_some()).filter(|r| r[0].1.is_some()) {
        let run: Vec<Section> = run.iter().filter_map(|s| s.1).collect();
        // 支保工：壁に沿って曲げた H 形の鋼
        for s in &run {
            let mut arch: Vec<Frame> = (0..=36)
                .map(|k| angle(0) + (angle(RAYS - 1) - angle(0)) * k as f32 / 36.0)
                .map(|a| Frame(s.wall(a, 0.06), s.dir, -s.out(a), a * 3.0))
                .collect();
            // 足は、まっすぐ床まで下ろして踏み板に載せる
            for end in [0, arch.len() - 1] {
                let f = arch[end];
                let foot = f.0 - s.out(if end == 0 { angle(0) } else { angle(RAYS - 1) }).with_y(0.0) * 0.12;
                let Some(p) = ray(&sim, foot + Vec3::Y * 0.3, Vec3::NEG_Y, 2.5) else { continue };
                if p.y < f.0.y - 0.05 {
                    let q = Frame(p.with_y(p.y - 0.1), f.1, f.2.with_y(0.0).normalize_or(f.2), f.3 + if end == 0 { -1.0 } else { 1.0 });
                    arch.insert(if end == 0 { 0 } else { arch.len() }, q);
                }
                steel.block(p + Vec3::Y * 0.01, s.dir * 0.16, f.2.with_y(0.0).normalize_or(Vec3::X) * 0.14, Vec3::Y * 0.02, [0.9, 0.6, 0.0, 1.0]);
            }
            for cut in [vec![(-0.09, 0.0), (-0.09, 0.024), (0.09, 0.024), (0.09, 0.0)], vec![(-0.01, -0.3), (-0.01, 0.0)], vec![(0.01, 0.0), (0.01, -0.3)]] {
                let cut: Vec<Vec2> = cut.into_iter().map(Vec2::from).collect();
                steel.sweep(&arch, &cut, [1.0, 0.35, 0.0, 1.0]);
            }
            // つなぎの板とボルト
            for a in [0.55, 1.571, 2.59] {
                let (p, o, up) = (s.wall(a, 0.09), s.out(a), s.out(a).cross(s.dir));
                steel.block(p, s.dir * 0.11, up * 0.09, o * 0.012, [1.0, 0.6, 0.0, 1.0]);
                for (x, y) in [(-0.07, -0.05), (0.07, -0.05), (-0.07, 0.05), (0.07, 0.05)] {
                    steel.block(p - o * 0.02 + s.dir * x + up * y, s.dir * 0.014, up * 0.014, o * 0.014, [0.8, 1.0, 0.0, 1.0]);
                }
            }
        }
        // ロックボルト：支保工の間で、岩に縫い付けた四角い座金
        for w in run.windows(2) {
            for (j, a) in [0.32, 0.8, 1.28, 1.86, 2.34, 2.82].into_iter().enumerate() {
                let t = if j % 2 == 0 { 0.36 } else { 0.64 };
                let from = w[0].at.lerp(w[1].at, t);
                let o = w[0].out(a);
                let Some(p) = ray(&sim, from, o, 7.5) else { continue };
                let up = o.cross(w[0].dir).normalize_or(Vec3::Y);
                steel.block(p - o * 0.02, w[0].dir * 0.085, up * 0.085, o * 0.01, [1.0, 0.5, 0.0, 1.0]);
                steel.block(p - o * 0.07, w[0].dir * 0.02, up * 0.02, o * 0.05, [0.8, 1.0, 0.0, 1.0]);
            }
        }
        let line = |a: f32, gap: f32| -> Vec<Vec3> { run.iter().map(|s| s.wall(a, gap)).collect() };
        // 送風管：針金の輪が入った布の管。輪の間で少しふくらむ
        let way = line(2.2, 0.62);
        tube(&mut duct, &way, 18, 10, |i| if i % 5 == 0 { 0.405 } else { 0.435 });
        for (p, s) in way.iter().zip(&run) {
            // つり具
            let top = s.wall(2.2, 0.1);
            for k in [-0.16, 0.16] {
                tube(&mut wire, &[*p + s.out(2.2) * 0.3 + s.out(2.2 - 1.57) * k, top + s.out(2.2 - 1.57) * k * 0.4], 5, 1, |_| 0.008);
            }
        }
        // 電線：支保工に掛けて、間ではたるむ
        for (k, a) in [0.5, 0.54, 0.6].into_iter().enumerate() {
            let hooks = line(a, 0.14);
            let sag = 0.13 + 0.07 * k as f32;
            let way: Vec<Vec3> = hooks.windows(2).flat_map(|w| (0..4).map(move |j| { let t = j as f32 / 4.0; w[0].lerp(w[1], t) - Vec3::Y * sag * 4.0 * t * (1.0 - t) })).chain(hooks.last().copied()).collect();
            tube(&mut wire, &way, 6, 2, |_| [0.022, 0.016, 0.012][k]);
        }
        // 排水と圧縮空気の管
        tube(&mut pipe, &line(3.28, 0.16), 10, 2, |_| 0.055);
        tube(&mut pipe, &line(3.13, 0.13), 8, 2, |_| 0.034);
        // 電球：1つおき
        for s in run.iter().step_by(2) {
            let p = s.wall(0.68, 0.3);
            tube(&mut wire, &[p + Vec3::Y * 0.17, p + Vec3::Y * 0.05], 8, 1, |_| 0.035);
            tube(&mut bulb, &[p + Vec3::Y * 0.05, p, p - Vec3::Y * 0.05, p - Vec3::Y * 0.08], 10, 2, |i| [0.02, 0.036, 0.043, 0.044, 0.04, 0.03, 0.004][i.min(6)]);
            lights.push(p - s.out(0.68) * 0.1);
        }
    }
    let mut put = |s: Shape| Mesh3d(meshes.add(s.mesh()));
    if lights.is_empty() {
        return;
    }
    for (s, m) in [steel, duct, wire, pipe].into_iter().zip(looks) {
        let m3 = put(s);
        rig.parts.push(commands.spawn((Name::new("坑内の仮設備"), m3, MeshMaterial3d(m), Transform::default())).id());
    }
    let m3 = put(bulb);
    rig.parts.push(commands.spawn((m3, MeshMaterial3d(glow), Transform::default(), NotShadowCaster)).id());
    for p in lights {
        let light = PointLight { intensity: 5200.0, color: Color::srgb(1.0, 0.87, 0.66), range: 13.0, radius: 0.04, shadow_maps_enabled: false, ..default() };
        rig.parts.push(commands.spawn((light, Transform::from_translation(p))).id());
    }
}
