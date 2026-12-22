//! 遊ぶ人。歩き、手持ちの道具、重機の乗り降り、カメラ。
//!
//! 操作は「入力 → [`Input`] → 60Hz の刻み」の順に流す。人が何人いても同じ処理で済み、
//! 記録や自動操作（撮影、計測）も [`Input`] を書くだけで動く。

use crate::cavelight::smooth;
use crate::ground::GroundLook;
use crate::machines::{DT, Kind, Machines, drive, ray, wrap};
use crate::sim::{Sim, len_g, to_g};
use crate::sky::MainCamera;
use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use serde::{Deserialize, Serialize};
use sim_core::{EditKind, Shape, Sink};

/// 1刻み分の操作。
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// x = 右、y = 前
    pub go: Vec2,
    pub run: bool,
    pub jump: bool,
    pub primary: bool,
    pub secondary: bool,
    /// この刻みで primary を押し始めた
    pub pressed: bool,
    pub wheel: f32,
    /// 目の位置と見ている向き
    pub eye: Vec3,
    pub look: Vec3,
    /// 見ている先にある地面や壁
    pub aim: Vec3,
    pub hit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Tool {
    #[default]
    Drill,
    Spray,
    Lamp,
    Outlet,
}
impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Drill, Tool::Spray, Tool::Lamp, Tool::Outlet];
    pub fn name(self) -> &'static str {
        ["削岩機", "吹き付け", "作業灯", "ベルトの出口"][self as usize]
    }
}

pub struct Player {
    pub id: u8,
    pub pos: Vec3,
    prev: Vec3,
    vel: Vec3,
    /// 見ている向き。重機に乗っている間は車体からの角度
    pub yaw: f32,
    pub pitch: f32,
    pub on: Option<usize>,
    pub grounded: bool,
    pub tool: Tool,
    pub radius: f32,
    pub input: Input,
    /// 機種ごとに、外から見るか
    pub outside: [bool; 4],
    /// 歩いた距離（足音と揺れに使う）
    pub walked: f32,
    /// 作業中か（音と粉じんに使う）
    pub working: f32,
    pub spraying: Option<Vec3>,
    pub drilling: Option<Vec3>,
    pub lamp_on: bool,
    /// 目の前にある、乗れる重機
    pub near: Option<usize>,
}

pub const EYE: f32 = 1.62;

impl Player {
    pub fn new(id: u8, pos: Vec3, yaw: f32) -> Self {
        Self {
            id,
            pos,
            prev: pos,
            vel: Vec3::ZERO,
            yaw,
            pitch: 0.0,
            on: None,
            grounded: true,
            tool: Tool::Drill,
            radius: 0.7,
            input: Input::default(),
            outside: [false, false, true, true],
            walked: 0.0,
            working: 0.0,
            spraying: None,
            drilling: None,
            lamp_on: false,
            near: None,
        }
    }
    pub fn teleport(&mut self, pos: Vec3) {
        self.pos = pos;
        self.prev = pos;
        self.vel = Vec3::ZERO;
    }
    /// 刻みの途中 `t` での、目の位置と向き。
    pub fn view(&self, sim: &Sim, machines: &Machines, t: f32) -> Transform {
        let Some((m, i)) = self.on.and_then(|i| Some((machines.0.get(i)?, i))) else {
            let rot = Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0);
            let bob = (self.walked * 3.6).sin().abs() * 0.028 * smooth(0.5, 3.0, self.vel.xz().length());
            return Transform::from_translation(self.prev.lerp(self.pos, t) + Vec3::Y * (EYE + bob)).with_rotation(rot);
        };
        let _ = i;
        let (pose, j) = m.seen(t);
        let rot = Quat::from_euler(EulerRot::YXZ, pose.yaw + self.yaw, self.pitch, 0.0);
        if !self.outside[m.kind as usize] {
            let eye = match m.kind {
                Kind::Digger => Vec3::new(-0.66, 2.24, 0.12),
                Kind::Shovel => Vec3::Y * 1.02 + Quat::from_rotation_y(j.a[0]) * Vec3::new(-0.72, 1.32, -0.5),
                Kind::Dozer => Vec3::new(0.0, 2.38, 0.4),
                Kind::Paver => Vec3::new(-0.62, 2.98, 0.42),
            };
            return Transform::from_translation(pose.at().transform_point(eye)).with_rotation(rot);
        }
        // 外からの視点。壁にめり込まないよう、当たる手前で止める
        let pivot = pose.pos + Vec3::Y * 2.5;
        let back = rot * Vec3::Z;
        let far = 8.6;
        let d = ray(sim, pivot, back, far + 0.5).map_or(far, |p| (p.distance(pivot) - 0.5).max(0.6));
        Transform::from_translation(pivot + back * d + rot * Vec3::X * 0.0).with_rotation(rot)
    }
}

#[derive(Resource, Default)]
pub struct Players(pub Vec<Player>);

/// この PC で操作している人の番号と、画面の状態。
#[derive(Resource)]
pub struct Local {
    pub id: u8,
    /// マウスを取り込んでいるか。メニューを開いている間は外す
    pub captured: bool,
    /// 自動操作（撮影、計測）。人の入力を読まない
    pub auto: bool,
    pub sensitivity: f32,
    pub fov: f32,
}
impl Default for Local {
    fn default() -> Self {
        Self { id: 0, captured: false, auto: false, sensitivity: 1.0, fov: 66.0 }
    }
}

/// 手で置いたもの。
#[derive(Resource, Default, Clone, Serialize, Deserialize)]
pub struct Placed {
    /// 作業灯の位置と向き
    pub lamps: Vec<(Vec3, f32)>,
    /// ベルトの出口。0 = 盛土、1 = 捨て場
    pub outlets: [Vec3; 2],
    /// 盛土の出口が首を振る向き
    pub swing: Vec3,
    pub outlet: usize,
    /// 沢が埋まったと知らせたか
    #[serde(default)]
    pub told: bool,
}
impl Placed {
    pub const NAMES: [&'static str; 2] = ["盛土", "捨て場"];
    /// 起点のそばの、いちばん低いところ（沢）と、その横の広い斜面を選んでおく。
    pub fn new(sim: &Sim) -> Self {
        let a = crate::sim::feature_point(sim.feat.start);
        let mut low = (f32::MAX, a);
        for i in 4..24 {
            let p = a + Vec3::X * i as f32;
            let y = sim.base_height(p.x, p.z);
            if y < low.0 {
                low = (y, p);
            }
        }
        let fill = low.1.with_y(low.1.y + 4.2);
        let dump = low.1 + Vec3::Z * 27.0;
        let dump = dump.with_y(sim.base_height(dump.x, dump.z) + 7.0);
        Self { outlets: [fill, dump], swing: Vec3::X, ..default() }
    }
    /// 盛土の出口が首を振る幅の半分（m）
    const REACH: f32 = 7.5;
    /// 刻み `tick` での出口。盛土の側は、道に沿ってゆっくり往復する。
    pub fn outlet_at(&self, tick: u32) -> Vec3 {
        let at = self.outlets[self.outlet];
        if self.outlet == 1 {
            return at;
        }
        // 24秒で1往復。0.5m ずつ動かす
        let u = (tick % 1440) as f32 / 720.0;
        let s = if u < 1.0 { u * 2.0 - 1.0 } else { 3.0 - u * 2.0 };
        at + self.swing * (s * Self::REACH * 2.0).round() * 0.5
    }
    fn filled(&self, sim: &Sim) -> bool {
        let at = self.outlets[0];
        [-1.0, -0.5, 0.0, 0.5, 1.0].iter().all(|k| {
            let p = at + self.swing * *k * Self::REACH;
            sim.surface(p.x, p.z) > at.y - 1.7
        })
    }
}
pub const MAX_LAMPS: usize = 40;

/// 画面に短く出す知らせ。
#[derive(Message, Clone)]
pub struct Notice(pub String);

pub struct PlayerPlugin;
impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        steps(app);
        app.init_resource::<Local>()
            .add_systems(PreUpdate, read_input.after(bevy::input::InputSystems).run_if(resource_exists::<Sim>))
            .add_systems(Update, (camera, cursor, grab).run_if(resource_exists::<Sim>));
    }
}

/// 地形の結果に関わる部分。60Hz の刻みだけで進み、画面や素材がなくても動く。
pub fn steps(app: &mut App) {
    app.init_resource::<Players>()
        .init_resource::<Placed>()
        .add_message::<Notice>()
        .add_message::<Site>()
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .add_systems(FixedUpdate, (sense, walk, use_tool, drive, tick).chain().run_if(resource_exists::<Sim>));
}

/// マウスとキーを読む。向きは毎フレーム、ボタンは次の刻みまでためておく。
fn read_input(
    local: Res<Local>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    mut players: ResMut<Players>,
    mut machines: ResMut<Machines>,
    sim: Res<Sim>,
    mut placed: ResMut<Placed>,
    mut notice: MessageWriter<Notice>,
) {
    if local.auto {
        return;
    }
    let Some(p) = players.0.iter_mut().find(|p| p.id == local.id) else { return };
    if !local.captured {
        p.input = Input { eye: p.input.eye, look: p.input.look, aim: p.input.aim, ..default() };
        return;
    }
    let k = 0.0021 * local.sensitivity;
    p.yaw = wrap(p.yaw - motion.delta.x * k);
    p.pitch = (p.pitch - motion.delta.y * k).clamp(-1.5, 1.5);
    let axis = |a: KeyCode, b: KeyCode| keys.pressed(b) as i32 as f32 - keys.pressed(a) as i32 as f32;
    p.input.go = Vec2::new(axis(KeyCode::KeyA, KeyCode::KeyD), axis(KeyCode::KeyS, KeyCode::KeyW));
    p.input.run = keys.pressed(KeyCode::ShiftLeft);
    p.input.jump = keys.pressed(KeyCode::Space);
    p.input.primary = mouse.pressed(MouseButton::Left);
    p.input.secondary = mouse.pressed(MouseButton::Right);
    p.input.pressed |= mouse.just_pressed(MouseButton::Left);
    p.input.wheel += scroll.delta.y.clamp(-3.0, 3.0);
    if keys.just_pressed(KeyCode::KeyE) {
        board(p, &mut machines, &sim, &mut |s| {
            notice.write(Notice(s));
        });
    }
    for (key, t) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4].into_iter().zip(Tool::ALL) {
        if keys.just_pressed(key) {
            p.tool = t;
        }
    }
    let machine = p.on.and_then(|i| machines.0.get_mut(i));
    if keys.just_pressed(KeyCode::KeyL) {
        match &machine {
            Some(_) => {}
            None => p.lamp_on = !p.lamp_on,
        }
    }
    if keys.just_pressed(KeyCode::KeyB) {
        placed.outlet ^= 1;
        notice.write(Notice(format!("ベルトの出口：{}", Placed::NAMES[placed.outlet])));
    }
    if let Some(m) = machine {
        if keys.just_pressed(KeyCode::KeyV) {
            p.outside[m.kind as usize] ^= true;
        }
        if keys.just_pressed(KeyCode::KeyL) {
            m.lights = !m.lights;
        }
        if keys.just_pressed(KeyCode::KeyR) && m.kind == Kind::Dozer {
            m.auto_level = !m.auto_level;
            notice.write(Notice(if m.auto_level { "自動ならし：入" } else { "自動ならし：切" }.into()));
        }
    }
}

/// 乗る、降りる。
pub fn board(p: &mut Player, machines: &mut Machines, sim: &Sim, say: &mut dyn FnMut(String)) {
    if let Some(i) = p.on {
        let Some(m) = machines.0.get_mut(i) else { return };
        let f = m.forward();
        let r = f.cross(Vec3::Y);
        // 立てるところを順に探す
        for d in [-r * 2.3, r * 2.3, -f * 4.0, f * 4.6, -r * 2.3 - f * 2.5, r * 2.3 - f * 2.5] {
            let mut q = m.pose.pos + d + Vec3::Y * 1.0;
            q.y = sim.ground(q);
            if (q.y - m.pose.pos.y).abs() < 2.4 && !stuck(sim, q) {
                p.teleport(q);
                p.yaw = wrap(p.yaw + m.pose.yaw);
                p.on = None;
                m.driver = None;
                return;
            }
        }
        say("降りる場所がありません".into());
    } else if let Some(i) = p.near
        && let Some(m) = machines.0.get_mut(i)
        && m.driver.is_none()
    {
        m.driver = Some(p.id);
        p.on = Some(i);
        p.yaw = 0.0;
        p.pitch = -0.08;
        say(m.kind.name().into());
    }
}

/// 立っている人が、壁や建物に重なるか。
fn stuck(sim: &Sim, p: Vec3) -> bool {
    const R: f32 = 0.28;
    let dirs = [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y, Vec2::splat(0.7), Vec2::splat(-0.7), Vec2::new(0.7, -0.7), Vec2::new(-0.7, 0.7)];
    [0.75, 1.25, 1.75].iter().any(|y| dirs.iter().any(|d| sim.world.solid(to_g(p + Vec3::new(d.x * R, *y, d.y * R)))))
        || sim.solids.iter().any(|s| s.hits(p + Vec3::Y, R))
}

/// 目の位置と、見ている先を求める。
fn sense(sim: Res<Sim>, machines: Res<Machines>, mut players: ResMut<Players>) {
    for p in &mut players.0 {
        let t = p.view(&sim, &machines, 1.0);
        let look = t.forward().as_vec3();
        let outside = p.on.and_then(|i| machines.0.get(i)).is_some_and(|m| p.outside[m.kind as usize]);
        // 外からの視点では、重機より手前の壁を拾わない
        let skip = if outside { 7.0f32.min(t.translation.distance(machines.0[p.on.unwrap_or(0)].pose.pos)) } else { 0.0 };
        let from = t.translation + look * skip;
        let hit = ray(&sim, from, look, 60.0);
        p.input.eye = t.translation;
        p.input.look = look;
        p.input.hit = hit.is_some();
        p.input.aim = hit.unwrap_or(from + look * 9.0);
        p.near = if p.on.is_some() {
            None
        } else {
            let at = |m: &crate::machines::Machine| {
                let q = m.pose.at().compute_affine().inverse().transform_point3(p.pos + Vec3::Y * 0.5);
                (q.abs() - Vec3::new(1.4, 2.5, 2.9)).max(Vec3::ZERO).length()
            };
            machines
                .0
                .iter()
                .enumerate()
                .filter(|(_, m)| m.driver.is_none())
                .map(|(i, m)| (at(m), i))
                .filter(|(d, _)| *d < 1.6)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, i)| i)
        };
    }
}

fn walk(sim: Res<Sim>, machines: Res<Machines>, mut players: ResMut<Players>) {
    for p in &mut players.0 {
        p.prev = p.pos;
        if let Some(m) = p.on.and_then(|i| machines.0.get(i)) {
            p.pos = m.pose.pos;
            p.prev = p.pos;
            p.vel = Vec3::ZERO;
            continue;
        }
        let rot = Quat::from_rotation_y(p.yaw);
        let go = p.input.go.clamp_length_max(1.0);
        let want = rot * Vec3::new(go.x, 0.0, -go.y) * if p.input.run { 7.2 } else { 3.6 };
        let k = 1.0 - (-DT * if p.grounded { 11.0 } else { 2.0 }).exp();
        let flat = p.vel.with_y(0.0).lerp(want, k);
        p.vel = Vec3::new(flat.x, p.vel.y - 9.8 * DT, flat.z);
        if p.grounded && p.input.jump {
            p.vel.y = 4.2;
            p.grounded = false;
        }
        let here = p.pos;
        let hit_machine = |q: Vec3| {
            machines.0.iter().any(|m| {
                let l = m.pose.at().compute_affine().inverse().transform_point3(q + Vec3::Y * 0.9);
                let inside = |v: Vec3| v.x.abs() < 1.55 && v.y > 0.0 && v.y < 2.6 && v.z.abs() < 2.8;
                let was = m.pose.at().compute_affine().inverse().transform_point3(here + Vec3::Y * 0.9);
                inside(l) && !inside(was)
            })
        };
        let inside = stuck(&sim, p.pos);
        let edge = sim.world.terrain.size as f32 / 4.0 - 4.0;
        // 縦と横を分けて動かすと、壁に沿って滑る
        for step in [Vec3::new(p.vel.x * DT, 0.0, 0.0), Vec3::new(0.0, 0.0, p.vel.z * DT)] {
            let mut q = p.pos + step;
            q.x = q.x.clamp(4.0, edge);
            q.z = q.z.clamp(4.0, edge);
            let y = sim.ground(q + Vec3::Y * 0.7);
            let up = y - p.pos.y;
            // 急な坂は登れない。低い段は乗り越える
            let slope = (sim.ground(q + step.normalize_or_zero() * 0.5 + Vec3::Y * 1.2) - y) / 0.5;
            if up > 0.55 || (up > 0.02 && slope > 1.75) || hit_machine(q) || (!inside && stuck(&sim, q.with_y(q.y.max(y)))) {
                p.vel -= step / DT;
            } else {
                p.pos = q;
            }
        }
        let y = sim.ground(p.pos + Vec3::Y * 0.9);
        p.pos.y += p.vel.y * DT;
        if p.pos.y <= y || (p.grounded && p.vel.y <= 0.0 && p.pos.y - y < 0.35) {
            // 段差で視点が跳ねないよう、少しずつ合わせる
            let gap = y - p.pos.y;
            p.pos.y = if p.grounded { p.pos.y + gap * (1.0 - (-DT * 22.0).exp()) } else { y };
            p.vel.y = p.vel.y.max(0.0);
            p.grounded = true;
        } else {
            p.grounded = false;
        }
        if p.vel.y > 0.0 && sim.world.solid(to_g(p.pos + Vec3::Y * 1.85)) {
            p.vel.y = 0.0;
        }
        if p.grounded {
            p.walked += (p.pos - p.prev).with_y(0.0).length();
        }
    }
}

/// 手持ちの道具。
fn use_tool(mut sim: ResMut<Sim>, mut players: ResMut<Players>, mut placed: ResMut<Placed>, mut notice: MessageWriter<Notice>) {
    for p in &mut players.0 {
        p.spraying = None;
        p.drilling = None;
        let i = p.input;
        let mut busy = false;
        if p.on.is_none() {
            let far = i.eye.distance(i.aim);
            p.radius = (p.radius + i.wheel * 0.08).clamp(0.4, 1.4);
            match p.tool {
                Tool::Drill if i.primary => {
                    busy = true;
                    if i.hit && far < 4.2 {
                        p.drilling = Some(i.aim);
                        let shape = Shape::sphere(to_g(i.aim + i.look * p.radius * 0.35), len_g(p.radius));
                        sim.push(p.id, 200, EditKind::Dig { shape, power: 900, sink: Sink::Ground });
                    }
                }
                Tool::Spray if i.primary => {
                    busy = true;
                    if i.hit && far < 9.0 {
                        p.spraying = Some(i.aim);
                        if sim.world.tick % 3 == 0 {
                            sim.push(p.id, 200, EditKind::Shotcrete { at: to_g(i.aim), radius: len_g(p.radius + 0.6) });
                        }
                    }
                }
                Tool::Lamp if i.pressed => {
                    // 足元の灯りを指していれば片づけ、そうでなければ置く
                    if let Some(k) = placed.lamps.iter().position(|(q, _)| q.distance(i.aim) < 0.9) {
                        placed.lamps.remove(k);
                    } else if !i.hit || far > 6.0 {
                        notice.write(Notice("もう少し近くの地面を指してください".into()));
                    } else if placed.lamps.len() >= MAX_LAMPS {
                        notice.write(Notice(format!("作業灯は{MAX_LAMPS}台までです")));
                    } else {
                        let y = sim.ground(i.aim + Vec3::Y * 0.6);
                        placed.lamps.push((i.aim.with_y(y), p.yaw));
                    }
                }
                Tool::Outlet if i.pressed => {
                    if i.hit && far < 45.0 {
                        let k = placed.outlet;
                        placed.outlets[k] = i.aim + Vec3::Y * [4.2, 7.0][k];
                        if k == 0 {
                            placed.swing = i.look.with_y(0.0).normalize_or(Vec3::X);
                            placed.told = false;
                        }
                        notice.write(Notice(format!("{}の出口を動かしました", Placed::NAMES[k])));
                    }
                }
                _ => {}
            }
        }
        let _ = &sim;
        p.working += (busy as u8 as f32 - p.working) * 0.2;
    }
}

/// 計算からの知らせ（崩落の予告など）。音、粒子、画面表示が読む。
#[derive(Message, Clone, Copy)]
pub struct Site(pub sim_core::SimEvent);

/// 計算を1刻み進め、1回だけ効く入力を消す。
fn tick(
    mut sim: ResMut<Sim>,
    machines: Res<Machines>,
    mut players: ResMut<Players>,
    mut placed: ResMut<Placed>,
    mut out: MessageWriter<Site>,
    mut notice: MessageWriter<Notice>,
) {
    if !sim.paused && !sim.replay_done() {
        // 重機の動きも、見た目の再生用に残す
        let now = sim.world.tick;
        if now % 6 == 0
            && let Some(r) = &mut sim.record
        {
            for (i, m) in machines.0.iter().enumerate().filter(|(_, m)| m.driver.is_some()) {
                let (p, a) = m.snap();
                r.moves.push((now, i as u8, p, a));
            }
        }
        // 選んだ出口と、計算の中の出口を合わせる
        let at = placed.outlet_at(sim.world.tick);
        if at != Vec3::ZERO && sim.world.conveyor.outlet != Some(to_g(at)) {
            sim.push(players.0.first().map_or(0, |p| p.id), 200, EditKind::Outlet { at: to_g(at) });
        }
        if placed.outlet == 0 && !placed.told && at != Vec3::ZERO && sim.world.tick % 60 == 0 && placed.filled(&sim) {
            placed.told = true;
            notice.write(Notice("沢が埋まりました。B で、ベルトの出口を捨て場へ".into()));
        }
        sim.step();
    }
    for e in sim.events.drain(..) {
        out.write(Site(e));
    }
    for p in &mut players.0 {
        p.input.pressed = false;
        p.input.wheel = 0.0;
    }
}

fn camera(
    sim: Res<Sim>,
    machines: Res<Machines>,
    players: Res<Players>,
    local: Res<Local>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time>,
    mut cams: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    let Some(p) = players.0.iter().find(|p| p.id == local.id) else { return };
    let mut t = p.view(&sim, &machines, fixed.overstep_fraction());
    // 岩を掘っている間の、かすかな震え
    let shake = p.on.and_then(|i| machines.0.get(i)).map_or(p.drilling.is_some() as u8 as f32 * 0.35, |m| {
        m.working * (0.12 + m.load) * if m.kind == Kind::Digger { 1.0 } else { 0.35 }
    });
    let s = time.elapsed_secs();
    t.rotate_local_x((s * 71.0).sin() * (s * 23.0).cos() * 0.0016 * shake);
    t.rotate_local_y((s * 63.0).cos() * (s * 19.0).sin() * 0.0012 * shake);
    for (mut c, mut proj) in &mut cams {
        *c = t;
        if let Projection::Perspective(q) = &mut *proj
            && (q.fov - local.fov.to_radians()).abs() > 1e-4
        {
            q.fov = local.fov.to_radians();
        }
    }
}

/// 道具の当たる場所を、地面に輪で示す。
fn cursor(players: Res<Players>, local: Res<Local>, mut look: ResMut<GroundLook>) {
    let mut c = Vec4::ZERO;
    if let Some(p) = players.0.iter().find(|p| p.id == local.id)
        && p.on.is_none()
        && local.captured
        && p.input.hit
    {
        let far = p.input.eye.distance(p.input.aim);
        let (r, max) = match p.tool {
            Tool::Drill => (p.radius, 4.2),
            Tool::Spray => (p.radius + 0.6, 9.0),
            Tool::Lamp => (0.35, 6.0),
            Tool::Outlet => (1.6, 45.0),
        };
        if far < max {
            c = p.input.aim.extend(r);
        }
    }
    if look.cursor != c {
        look.cursor = c;
    }
}

fn grab(local: Res<Local>, mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    if local.auto {
        return;
    }
    for mut c in &mut windows {
        let mode = if local.captured { CursorGrabMode::Locked } else { CursorGrabMode::None };
        if c.grab_mode != mode {
            c.grab_mode = mode;
            c.visible = !local.captured;
        }
    }
}
