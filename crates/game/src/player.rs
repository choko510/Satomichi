//! 遊ぶ人。歩き、手持ちの道具、重機の乗り降り、カメラ。
//!
//! 操作は「入力 → [`Input`] → 60Hz の刻み」の順に流す。人が何人いても同じ処理で済み、
//! 記録や自動操作（撮影、計測）も [`Input`] を書くだけで動く。

use crate::cavelight::smooth;
use crate::finish::{Cart, Cue};
use crate::ground::GroundLook;
use crate::machines::{DT, KINDS, Kind, Machines, drive, ray, wrap};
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
    /// 1回だけ効くボタン：乗り降り、出口の切り替え、灯り、自動ならし
    pub board: bool,
    pub belt: bool,
    pub lamp: bool,
    pub level: bool,
    /// 小物の道具：向きや間隔を変える（押している間、-1〜1）、直角に回す、消す、やめる、取り消す
    pub turn: f32,
    pub flip: bool,
    pub remove: bool,
    pub cancel: bool,
    pub undo: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Tool {
    #[default]
    Drill,
    Spray,
    Lamp,
    Outlet,
    /// 現場の小物を置く、動かす、消す
    Prop,
    /// トンネルの照明を取り付ける。崖の道では、ガードレールの支柱を打つ
    Fit,
}
impl Tool {
    pub const ALL: [Tool; 6] = [Tool::Drill, Tool::Spray, Tool::Lamp, Tool::Outlet, Tool::Prop, Tool::Fit];
    pub fn name(self) -> &'static str {
        ["削岩機", "吹き付け", "作業灯", "ベルトの出口", "現場の小物", "照明と支柱"][self as usize]
    }
}

/// 上から見て、画面の印で指している所。体の視線（重機の腕が追うもの）とは分けておく。
#[derive(Clone, Copy, Debug, Default)]
pub struct Sky {
    pub eye: Vec3,
    pub look: Vec3,
    pub at: Option<Vec3>,
    /// 左ボタンを押した
    pub tap: bool,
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
    pub outside: [bool; KINDS],
    /// 歩いた距離（足音と揺れに使う）
    pub walked: f32,
    /// 作業中か（音と粉じんに使う）
    pub working: f32,
    pub spraying: Option<Vec3>,
    pub drilling: Option<Vec3>,
    pub lamp_on: bool,
    /// 上から見て小物を置いているときの、目の位置と指している所
    pub sky: Option<Sky>,
    /// 目の前にある、乗れる重機
    pub near: Option<usize>,
    pub hand: crate::yard::Hand,
    /// 押しているもの（型枠台車、ラインマーカー）と、手の届くもの
    pub push: Option<Cart>,
    pub near_cart: Option<Cart>,
    /// ラインマーカーが、道の目安の線に乗っている。道に沿って進み、縁の岩には引っかからない
    pub guided: bool,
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
            radius: 0.35,
            input: Input::default(),
            // 外からのほうが、まわりと工具の先が見やすい
            outside: Kind::ALL.map(|k| k != Kind::Lift),
            walked: 0.0,
            working: 0.0,
            spraying: None,
            drilling: None,
            lamp_on: false,
            sky: None,
            near: None,
            hand: default(),
            push: None,
            near_cart: None,
            guided: false,
        }
    }
    pub fn teleport(&mut self, pos: Vec3) {
        self.pos = pos;
        self.prev = pos;
        self.vel = Vec3::ZERO;
    }
    /// 世界を入れ替えたとき。押しているもの、つかんでいるもの、していることを残さない。
    pub fn reset(&mut self, pos: Vec3, yaw: f32) {
        *self = Self { outside: self.outside, ..Self::new(self.id, pos, yaw) };
    }
    /// 押しているものに合わせて動く。
    pub fn shift_to(&mut self, pos: Vec3) {
        self.walked += (pos - self.pos).with_y(0.0).length();
        self.pos = pos;
        self.grounded = true;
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
                Kind::Lift => return Transform::from_translation(m.basket(&pose, &j)).with_rotation(rot),
                Kind::Roller => Vec3::new(0.0, 2.5, 0.4),
                Kind::Truck => Vec3::new(0.32, 1.5, -0.84),
            };
            return Transform::from_translation(pose.at().transform_point(eye)).with_rotation(rot);
        }
        // 外からの視点。車体の右上の後ろから、工具の先を見る。壁にめり込まないよう、当たる手前で止める
        let (up, right) = [(3.3, 1.9), (3.3, 2.1), (3.6, 0.0), (3.4, 0.0), (4.6, 2.0), (3.2, 0.0), (2.7, 0.0)][m.kind as usize];
        let base = pose.pos + Vec3::Y * 2.0;
        let clear = |from: Vec3, to: Vec3| {
            let d = to - from;
            let l = d.length();
            ray(sim, from, d / l, l + 0.5).map_or(to, |p| from + d / l * (p.distance(from) - 0.5).max(0.0))
        };
        let pivot = clear(base, base + Vec3::Y * (up - 2.0) + rot * Vec3::X * right);
        Transform::from_translation(clear(pivot, pivot + rot * Vec3::Z * 8.2)).with_rotation(rot)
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
    /// 上から見る視点。見るだけで、歩いたり掘ったりはできない
    pub fly: Option<Fly>,
    /// 切羽に、トンネルの形の光の線を映すか
    pub laser: bool,
    /// 上から見ているときに、画面の真ん中にある場所と、選んだ場所
    pub pick: Option<usize>,
    pub go: Option<usize>,
    /// 上から見ながら、小物を置いているか
    pub build: bool,
    /// 小物の一覧の上に、マウスの印があるか
    pub over: bool,
    /// 右ボタンを押してから、マウスが動いた量。小さければ「やめる」とみなす
    pub drag: Option<f32>,
    /// 視点の切り替えの途中：始まりの位置と、進み（0〜1）
    pub blend: Option<(Transform, f32)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Fly {
    pub pos: Vec3,
    vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}
impl Default for Local {
    fn default() -> Self {
        Self { id: 0, captured: false, auto: false, sensitivity: 1.0, fov: 66.0, fly: None, laser: true, pick: None, go: None, build: false, over: false, drag: None, blend: None }
    }
}

/// 手で置いたもの。
#[derive(Resource, Default, Clone, Serialize, Deserialize)]
pub struct Placed {
    /// 作業灯の位置と向き
    pub lamps: Vec<(Vec3, f32)>,
    /// ベルトの出口。0 = 盛土、1 = 捨て場
    pub outlets: [Vec3; 2],
    /// 盛土の出口が、道に沿って伸びていく向き
    pub swing: Vec3,
    pub outlet: usize,
    /// 盛土の出口が、始まりからどこまで進んだか（m）
    #[serde(default)]
    pub gone: f32,
    /// 最後に出口を決めた人
    #[serde(default)]
    pub by: u8,
    /// 沢が埋まったと知らせたか
    #[serde(default)]
    pub told: bool,
}
impl Placed {
    pub const NAMES: [&'static str; 2] = ["盛土", "捨て場"];
    /// 起点のそばの、いちばん低いところ（沢）と、その横の広い斜面を選んでおく。
    /// 崖の道では、谷の側を選ぶ。掘削機が進むと、出口も一緒に動く（cliff.rs）
    pub fn new(sim: &Sim, k: usize) -> Self {
        let place = &sim.feat.places[k];
        let a = crate::sim::feature_point(place.start);
        if place.kind.cliff() {
            let d = (crate::sim::feature_point(place.line[1]) - a).with_y(0.0).normalize_or(Vec3::NEG_Z);
            let q = a + d * 4.0 - d.cross(Vec3::Y) * 7.0;
            return Self { outlets: [q + Vec3::Y * 1.5, q + Vec3::Y * 3.0], told: true, ..default() };
        }
        let mut low = (f32::MAX, a);
        for i in 4..24 {
            let p = a + Vec3::X * i as f32;
            let y = sim.base_height(p.x, p.z);
            if y < low.0 {
                low = (y, p);
            }
        }
        // 沢の、置き場に近い側から始め、道の高さまで積もるたびに起点のほうへ伸びる
        let fill = low.1.with_y(a.y + Self::OVER) + Vec3::X * Self::REACH;
        let dump = low.1 + Vec3::Z * 27.0;
        let dump = dump.with_y(sim.base_height(dump.x, dump.z) + 7.0);
        Self { outlets: [fill, dump], swing: Vec3::NEG_X, ..default() }
    }
    /// 盛土の出口が伸びる長さの半分（m）
    const REACH: f32 = 7.5;
    /// 出口は、仕上げたい高さよりこれだけ上に置く（m）
    const OVER: f32 = 3.6;
    /// 今の出口。盛土の側は、下が積もるにつれて先へ伸びる。
    pub fn outlet_now(&self) -> Vec3 {
        self.outlets[self.outlet] + if self.outlet == 0 { self.swing * self.gone } else { Vec3::ZERO }
    }
}
pub const MAX_LAMPS: usize = 40;
/// 手持ちの削岩機の強さ。土で毎秒およそ1m、舗装を抜くのに3秒ほど
const HAND_DRILL: u16 = 20;

/// 画面に短く出す知らせ。
#[derive(Message, Clone)]
pub struct Notice(pub String);

pub struct PlayerPlugin;
impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        steps(app);
        app.init_resource::<Local>()
            .add_systems(PreUpdate, read_input.after(bevy::input::InputSystems).run_if(resource_exists::<Sim>))
            // 目の位置は、ほかの表示の処理より必ず先に決める。あとから書くと、草や木が古い位置に合わせて作り直される
            .add_systems(
                RunFixedMainLoop,
                camera
                    .in_set(RunFixedMainLoopSystems::AfterFixedMainLoop)
                    .run_if(resource_exists::<Sim>)
                    .run_if(|ui: Res<crate::ui::Ui>| !ui.over_title()),
            )
            .add_systems(Update, (fly, travel.run_if(resource_exists::<crate::mission::Mission>), cursor, laser, grab).run_if(resource_exists::<Sim>));
    }
}

/// 地形の結果に関わる部分。60Hz の刻みだけで進み、画面や素材がなくても動く。
pub fn steps(app: &mut App) {
    app.init_resource::<Players>()
        .init_resource::<Placed>()
        .add_message::<Notice>()
        .add_message::<Site>()
        .add_message::<Cue>()
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .add_systems(FixedUpdate, (switches, sense, walk, use_tool, crate::cliff::work.run_if(resource_exists::<crate::mission::Mission>), crate::old::work.run_if(resource_exists::<crate::mission::Mission>), crate::finish::work.run_if(resource_exists::<crate::mission::Mission>), crate::yard::handle.run_if(resource_exists::<crate::yard::Yard>), drive, crate::site::trail.run_if(resource_exists::<crate::mission::Mission>).run_if(resource_exists::<crate::site::Belt>), tick).chain().run_if(resource_exists::<Sim>));
}

/// マウスとキーを読む。向きは毎フレーム、ボタンは次の刻みまでためておく。
fn read_input(
    mut local: ResMut<Local>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    mut players: ResMut<Players>,
    machines: Res<Machines>,
    sim: Res<Sim>,
    fixed: Res<Time<Fixed>>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    if local.auto {
        return;
    }
    let Some(p) = players.0.iter_mut().find(|p| p.id == local.id) else { return };
    if local.fly.is_none() {
        local.build = false;
    }
    if !local.build && p.sky.is_some() {
        p.sky = None;
        p.hand = p.hand.rest();
        p.hand.turn = 0.0;
    }
    if !local.captured {
        p.input = Input { eye: p.input.eye, look: p.input.look, aim: p.input.aim, ..default() };
        return;
    }
    let k = 0.0021 * local.sensitivity;
    if keys.just_pressed(KeyCode::Tab) {
        let now = p.view(&sim, &machines, fixed.overstep_fraction());
        local.blend = Some((local.fly.map_or(now, |f| f.view()), 0.0));
        local.fly = match local.fly {
            Some(_) => None,
            None => Some(Fly::above(&sim, now)),
        };
    }
    let Local { fly, build, over, drag, fov, pick, go, .. } = &mut *local;
    if let Some(f) = fly {
        if keys.just_pressed(KeyCode::KeyF) {
            *build = !*build;
            if *build {
                p.hand = p.hand.rest();
            }
        }
        // 小物を置くあいだは、マウスの印で指す。右ボタンを押しながら動かすと、見まわせる
        if mouse.just_pressed(MouseButton::Right) {
            *drag = Some(0.0);
        }
        if let Some(d) = drag {
            *d += motion.delta.length();
        }
        if !*build || drag.is_some_and(|d| d > 4.0) {
            f.yaw = wrap(f.yaw - motion.delta.x * k);
            f.pitch = (f.pitch - motion.delta.y * k).clamp(-1.55, 1.3);
        }
        if *build {
            let view = f.view();
            let look = windows.iter().next().and_then(|w| Some((w.cursor_position()?, w.size()))).map_or(view.forward().as_vec3(), |(c, size)| {
                let t = (fov.to_radians() / 2.0).tan();
                let n = (c / size * 2.0 - 1.0) * Vec2::new(size.x / size.y, -1.0) * t;
                (view.rotation * n.extend(-1.0)).normalize()
            });
            let old = p.sky.unwrap_or_default();
            p.sky = Some(Sky { eye: view.translation, look, tap: old.tap || mouse.just_pressed(MouseButton::Left) && !*over, ..old });
            let i = &mut p.input;
            let axis = |a: KeyCode, b: KeyCode| keys.pressed(b) as i32 as f32 - keys.pressed(a) as i32 as f32;
            i.go = Vec2::ZERO;
            (i.run, i.jump, i.primary, i.secondary) = (false, false, false, false);
            i.pressed = false;
            i.turn = axis(KeyCode::KeyE, KeyCode::KeyQ);
            i.flip |= keys.just_pressed(KeyCode::KeyR);
            i.remove |= keys.just_pressed(KeyCode::KeyX);
            i.undo |= keys.just_pressed(KeyCode::KeyZ);
            i.cancel |= mouse.just_released(MouseButton::Right) && drag.is_some_and(|d| d <= 4.0);
            if keys.just_pressed(KeyCode::KeyC) {
                p.hand.line = !p.hand.line;
                p.hand.from = None;
            }
            if keys.just_pressed(KeyCode::KeyG) {
                p.hand.along = !p.hand.along;
            }
        }
        if !mouse.pressed(MouseButton::Right) {
            *drag = None;
        }
        if *build {
            return;
        }
        // 見ているあいだ、体と重機は止めておく
        p.input = Input { eye: p.input.eye, look: p.input.look, aim: p.input.aim, ..default() };
        // 旗を選ぶと、その場所へ移る
        if mouse.just_pressed(MouseButton::Left) {
            *go = *pick;
        }
        for (k, key) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5].into_iter().enumerate() {
            if keys.just_pressed(key) {
                *go = Some(k);
            }
        }
        return;
    }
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
    p.input.board |= keys.just_pressed(KeyCode::KeyE);
    p.input.belt |= keys.just_pressed(KeyCode::KeyB);
    p.input.lamp |= keys.just_pressed(KeyCode::KeyL);
    p.input.level |= keys.just_pressed(KeyCode::KeyR);
    p.input.turn = keys.pressed(KeyCode::KeyR) as u8 as f32;
    p.input.remove |= keys.just_pressed(KeyCode::KeyX);
    p.input.cancel |= mouse.just_pressed(MouseButton::Right);
    for (key, t) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6].into_iter().zip(Tool::ALL) {
        if keys.just_pressed(key) {
            p.tool = t;
        }
    }
    if keys.just_pressed(KeyCode::KeyG) {
        local.laser = !local.laser;
    }
    if keys.just_pressed(KeyCode::KeyV)
        && let Some(m) = p.on.and_then(|i| machines.0.get(i))
    {
        p.outside[m.kind as usize] ^= true;
    }
}

impl Fly {
    /// 今いる所を見下ろす、後ろの空から始める。
    pub fn above(sim: &Sim, now: Transform) -> Self {
        let f = now.forward().with_y(0.0).normalize_or(Vec3::NEG_Z);
        let at = now.translation;
        let mut pos = at - f * 62.0;
        let edge = sim.world.terrain.size as f32 / 4.0;
        let q = pos.clamp(Vec3::ZERO, Vec3::splat(edge));
        pos.y = (at.y + 88.0).max(sim.surface(q.x, q.z) + 45.0);
        let d = at - pos;
        Self { pos, vel: Vec3::ZERO, yaw: f32::atan2(-f.x, -f.z), pitch: d.y.atan2(d.xz().length()) }
    }
    /// `at` に浮かんで `to` を見る。
    pub fn toward(at: Vec3, to: Vec3) -> Self {
        let d = to - at;
        Self { pos: at, vel: Vec3::ZERO, yaw: f32::atan2(-d.x, -d.z), pitch: d.y.atan2(d.xz().length()) }
    }
    pub fn view(&self) -> Transform {
        Transform::from_translation(self.pos).with_rotation(Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0))
    }
}

/// 選んだ場所へ移る。重機も、その場所の置き場にそろう。
#[allow(clippy::too_many_arguments)]
fn travel(mut sim: ResMut<Sim>, mut local: ResMut<Local>, mut mission: ResMut<crate::mission::Mission>, mut players: ResMut<Players>, mut machines: ResMut<Machines>, mut placed: ResMut<Placed>, mut belt: ResMut<crate::site::Belt>, mut say: MessageWriter<Notice>) {
    let Some(k) = local.go.take().filter(|k| *k < mission.jobs.len()) else { return };
    let now = local.fly.map(|f| f.view());
    local.fly = None;
    if k != mission.now {
        belt.change(&mut sim, &mut placed, mission.now, k);
    }
    mission.now = k;
    *machines = crate::machines::park(&sim, k);
    let (at, yaw) = crate::save::spawn_point(&sim, k);
    for (i, p) in players.0.iter_mut().enumerate() {
        (p.on, p.push) = (None, None);
        p.hand = p.hand.rest();
        p.teleport(at + Vec3::X * i as f32 * 1.2);
        (p.yaw, p.pitch) = (yaw, 0.0);
    }
    local.blend = now.map(|t| (t, 0.0));
    say.write(Notice(sim.feat.places[k].name.into()));
}

/// 上から見る視点を動かす。地面や岩の中には入らず、坑内には入れる。
fn fly(mut local: ResMut<Local>, sim: Res<Sim>, keys: Res<ButtonInput<KeyCode>>, scroll: Res<AccumulatedMouseScroll>, time: Res<Time<Real>>) {
    if !local.captured || local.auto {
        return;
    }
    // 小物を置くあいだ、Q と E は向きを変えるのに使う
    let turning = local.build;
    let over = local.over;
    let Some(f) = &mut local.fly else { return };
    let dt = time.delta_secs().min(0.05);
    let axis = |a: KeyCode, b: KeyCode| keys.pressed(b) as i32 as f32 - keys.pressed(a) as i32 as f32;
    let edge = sim.world.terrain.size as f32 / 4.0;
    let ground = |p: Vec3| sim.surface(p.x.clamp(0.0, edge), p.z.clamp(0.0, edge));
    // 高いところほど速く動く
    let high = (f.pos.y - ground(f.pos)).max(0.0);
    let speed = (9.0 + high * 0.55) * if keys.pressed(KeyCode::ShiftLeft) { 3.0 } else { 1.0 };
    let rot = Quat::from_rotation_y(f.yaw);
    let look = f.view().forward();
    let go = rot * Vec3::new(axis(KeyCode::KeyA, KeyCode::KeyD), 0.0, -axis(KeyCode::KeyS, KeyCode::KeyW))
        + Vec3::Y * axis(KeyCode::KeyQ, KeyCode::KeyE) * if turning { 0.0 } else { 0.8 }
        + Vec3::Y * axis(KeyCode::ControlLeft, KeyCode::Space) * 0.8;
    let want = go.clamp_length_max(1.0) * speed;
    f.vel = f.vel.lerp(want, 1.0 - (-dt * 7.0).exp());
    f.vel += look * scroll.delta.y.clamp(-3.0, 3.0) * speed * if over { 0.0 } else { 0.55 };
    let step = f.vel * dt;
    let free = |p: Vec3| {
        let inside = p.x > 1.0 && p.z > 1.0 && p.x < edge - 1.0 && p.z < edge - 1.0;
        let over = p.y > ground(p) + 0.8;
        over || inside && [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z].iter().all(|d| !sim.world.solid(to_g(p + *d * 0.45)))
    };
    let slide = [step, step.with_y(0.0), Vec3::new(step.x, step.y, 0.0), Vec3::new(0.0, step.y, step.z), Vec3::Y * step.y];
    if let Some(d) = slide.into_iter().find(|d| free(f.pos + *d)) {
        f.pos += d;
    } else if !free(f.pos) {
        // 土に埋まったら、上へ押し出す
        f.pos.y += dt * 12.0;
    }
    f.pos = f.pos.clamp(Vec3::new(-120.0, 0.0, -120.0), Vec3::new(edge + 120.0, 320.0, edge + 120.0));
}

/// 1回だけ効くボタン。結果に関わるので、画面の速さに関係なく刻みの中で処理する。
fn switches(sim: Res<Sim>, mut players: ResMut<Players>, mut machines: ResMut<Machines>, mut placed: ResMut<Placed>, mut notice: MessageWriter<Notice>) {
    for p in &mut players.0 {
        let i = p.input;
        if i.board && p.push.is_none() {
            board(p, &mut machines, &sim, &mut |s| {
                notice.write(Notice(s));
            });
        }
        if i.belt {
            placed.outlet ^= 1;
            placed.by = p.id;
            notice.write(Notice(format!("ベルトの出口：{}", Placed::NAMES[placed.outlet])));
        }
        let machine = p.on.and_then(|i| machines.0.get_mut(i));
        if i.lamp {
            match &machine {
                Some(_) => {}
                None => p.lamp_on = !p.lamp_on,
            }
        }
        if let Some(m) = machine {
            m.lights ^= i.lamp;
            if i.level && m.kind == Kind::Lift {
                m.auto_level = !m.auto_level;
                notice.write(Notice(if m.auto_level { "吹き付け" } else { "金網" }.into()));
            }
            if i.level && m.kind == Kind::Dozer {
                m.auto_level = !m.auto_level;
                notice.write(Notice(if m.auto_level { "自動ならし：入" } else { "自動ならし：切" }.into()));
            }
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
        || sim.solids.iter().chain(&sim.light).any(|s| s.blocks(p, R))
        || sim.trees.near(p, R).next().is_some()
        || sim.rocks.iter().any(|(c, r)| c.xz().distance(p.xz()) < r + R * 0.5 && p.y < c.y + r * 0.7 && p.y + 1.8 > c.y - r)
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
        // 上から小物を置くときは、画面の印の先も調べる
        if let Some(s) = &mut p.sky {
            s.at = ray(&sim, s.eye, s.look, 420.0);
        }
        let hit = ray(&sim, from, look, 60.0);
        p.input.eye = t.translation;
        p.input.look = look;
        p.input.hit = hit.is_some();
        p.input.aim = hit.unwrap_or(from + look * 9.0);
        p.near = if p.on.is_some() || p.push.is_some() {
            None
        } else {
            let at = |m: &crate::machines::Machine| {
                let q = m.pose.at().compute_affine().inverse().transform_point3(p.pos + Vec3::Y * 0.5);
                (q.abs() - Vec3::new(m.kind.body().x + 0.14, 2.5, m.kind.body().y + 0.15)).max(Vec3::ZERO).length()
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

pub(crate) fn walk(sim: Res<Sim>, machines: Res<Machines>, mut players: ResMut<Players>) {
    for p in &mut players.0 {
        p.prev = p.pos;
        if let Some(m) = p.on.and_then(|i| machines.0.get(i)) {
            p.pos = m.pose.pos;
            p.prev = p.pos;
            p.vel = Vec3::ZERO;
            continue;
        }
        if p.push == Some(Cart::Form) {
            // 台車と一緒に動く（finish.rs）
            p.vel = Vec3::ZERO;
            continue;
        }
        let rot = Quat::from_rotation_y(p.yaw);
        let go = p.input.go.clamp_length_max(1.0);
        let pushing = p.push.is_some();
        let speed = match (pushing, p.input.run) {
            (true, false) => 2.6,
            (true, true) => 4.6,
            (false, false) => 3.6,
            (false, true) => 7.2,
        };
        let want = rot * Vec3::new(go.x, 0.0, -go.y) * speed;
        let k = 1.0 - (-DT * if p.grounded { 11.0 } else { 2.0 }).exp();
        let flat = p.vel.with_y(0.0).lerp(want, k);
        p.vel = Vec3::new(flat.x, p.vel.y - 9.8 * DT, flat.z);
        if p.grounded && p.input.jump && !pushing {
            p.vel.y = 4.2;
            p.grounded = false;
        }
        let here = p.pos;
        let hit_machine = |q: Vec3| {
            machines.0.iter().any(|m| {
                let l = m.pose.at().compute_affine().inverse().transform_point3(q + Vec3::Y * 0.9);
                let b = m.kind.body();
                let inside = |v: Vec3| v.x.abs() < b.x + 0.28 && v.y > 0.0 && v.y < 2.6 && v.z.abs() < b.y + 0.1;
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
            let wall = up > 0.55 || (up > 0.02 && slope > 1.75) || (!inside && stuck(&sim, q.with_y(q.y.max(y))));
            if hit_machine(q) || (wall && !p.guided) {
                p.vel -= step / DT;
            } else {
                p.pos = q;
            }
        }
        let y = sim.footing(p.pos, 0.9).unwrap_or(p.pos.y);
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
        if p.on.is_none() && p.push.is_none() {
            let far = i.eye.distance(i.aim);
            p.radius = (p.radius + i.wheel * 0.05).clamp(0.2, 0.6);
            match p.tool {
                Tool::Drill if i.primary => {
                    busy = true;
                    if i.hit && far < 4.2 {
                        p.drilling = Some(i.aim);
                        let shape = Shape::sphere(to_g(i.aim + i.look * p.radius * 0.35), len_g(p.radius));
                        sim.push(p.id, 200, EditKind::Dig { shape, power: HAND_DRILL, sink: Sink::Ground });
                    }
                }
                Tool::Spray if i.primary => {
                    busy = true;
                    if i.hit && far < 9.0 {
                        p.spraying = Some(i.aim);
                        if sim.world.tick.is_multiple_of(3) {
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
                Tool::Outlet if i.pressed
                    && i.hit && far < 45.0 => {
                        let k = placed.outlet;
                        placed.outlets[k] = i.aim + Vec3::Y * [4.2, 7.0][k];
                        placed.by = p.id;
                        if k == 0 {
                            placed.swing = i.look.with_y(0.0).normalize_or(Vec3::X);
                            placed.told = false;
                            placed.gone = 0.0;
                        }
                        notice.write(Notice(format!("{}の出口を動かしました", Placed::NAMES[k])));
                    }
                _ => {}
            }
        }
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
        if now.is_multiple_of(6)
            && let Some(r) = &mut sim.record
        {
            for (i, m) in machines.0.iter().enumerate().filter(|(_, m)| m.driver.is_some()) {
                let (p, a) = m.snap();
                r.moves.push((now, i as u8, p, a));
            }
        }
        // 選んだ出口と、計算の中の出口を合わせる
        let at = placed.outlet_now();
        if at != Vec3::ZERO && sim.world.conveyor.outlet != Some(to_g(at)) {
            sim.push(placed.by, 200, EditKind::Outlet { at: to_g(at) });
        }
        // 道の幅いっぱいが道の高さまで積もったら、少し先へ伸ばす。縮むことはない。
        // 真下の高さだけで決めると、とがった山のまま進んでしまい、あとで崩れて道が低くなる
        let side = placed.swing.cross(Vec3::Y);
        let full = |sim: &Sim| [-2.8, 0.0, 2.8].iter().all(|k| { let q = at + side * *k; sim.surface(q.x, q.z) > at.y - Placed::OVER + 0.1 });
        if placed.outlet == 0 && !placed.told && at != Vec3::ZERO && sim.world.tick.is_multiple_of(20) && full(&sim) {
            if placed.gone < Placed::REACH * 2.0 {
                placed.gone += 0.5;
            } else {
                placed.told = true;
                notice.write(Notice("沢が埋まりました。B で、ベルトの出口を捨て場へ".into()));
            }
        }
        sim.step();
    }
    for e in sim.events.drain(..) {
        out.write(Site(e));
    }
    for p in &mut players.0 {
        p.input.pressed = false;
        p.input.wheel = 0.0;
        (p.input.board, p.input.belt, p.input.lamp, p.input.level) = (false, false, false, false);
        (p.input.remove, p.input.cancel, p.input.flip, p.input.undo) = (false, false, false, false);
        if let Some(s) = &mut p.sky {
            s.tap = false;
        }
    }
}

fn camera(
    sim: Res<Sim>,
    machines: Res<Machines>,
    players: Res<Players>,
    mut local: ResMut<Local>,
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
    if let Some(f) = local.fly {
        t = f.view();
    }
    // 視点を切り替えるときは、位置がつながって見えるように動かす
    if let Some((from, k)) = &mut local.blend {
        *k += time.delta_secs() / 0.7;
        let u = smooth(0.0, 1.0, *k);
        t = Transform { translation: from.translation.lerp(t.translation, u), rotation: from.rotation.slerp(t.rotation, u), ..t };
        if *k >= 1.0 {
            local.blend = None;
        }
    }
    for (mut c, mut proj) in &mut cams {
        *c = t;
        if let Projection::Perspective(q) = &mut *proj
            && (q.fov - local.fov.to_radians()).abs() > 1e-4
        {
            q.fov = local.fov.to_radians();
        }
    }
}

/// 掘削機に乗っている間、前の岩にトンネルの形の線を映す。
fn laser(sim: Res<Sim>, mission: Option<Res<crate::mission::Mission>>, players: Res<Players>, machines: Res<Machines>, local: Res<Local>, time: Res<Time<Fixed>>, mut look: ResMut<GroundLook>) {
    let on = players.0.iter().find(|p| p.id == local.id).and_then(|p| p.on).and_then(|i| machines.0.get(i)).filter(|m| m.kind == Kind::Digger && local.laser);
    let want = on.map_or([Vec4::ZERO; 2], |m| {
        let (pose, _) = m.seen(time.overstep_fraction());
        let f = Quat::from_rotation_y(pose.yaw) * Vec3::NEG_Z;
        let f = Vec3::new(f.x, m.grade, f.z).normalize();
        // 崖では、道の床と、切る斜面の形を映す
        let plan = mission.as_ref().filter(|m| m.kind.cliff()).map(|m| &m.cliff.plan).filter(|p| !p.is_empty());
        if let Some((s, _)) = plan.and_then(|p| crate::finish::project(p, pose.pos))
            && let Some(q) = plan.and_then(|p| crate::finish::at(p, s + 1.0)).filter(|_| plan.is_some_and(|p| p.iter().find(|q| q.s >= s + 3.0).is_some_and(|q| !q.covered)))
            && q.p.distance(pose.pos) < 14.0
        {
            let up = plan.and_then(|p| crate::finish::at(p, s + 6.0)).map_or(q.d, |n| (n.p - q.p).normalize_or(q.d));
            return [q.p.extend(2.0), up.extend(18.0)];
        }
        // 曲がった古い隧道では、向きに迷わないよう、計画の道の断面を映す
        if let Some(p) = plan.filter(|_| mission.as_ref().is_some_and(|m| m.kind == sim_core::worldgen::SiteKind::Old))
            && let Some((s, _)) = crate::finish::project(p, pose.pos)
            && let (Some(q), Some(n)) = (crate::finish::at(p, s + 3.0), crate::finish::at(p, s + 7.0))
            && q.p.distance(pose.pos) < 9.0
        {
            return [q.p.extend(1.0), (n.p - q.p).normalize_or(q.d).extend(9.0)];
        }
        let _ = &sim;
        [(pose.pos).extend(1.0), f.extend(22.0)]
    });
    if look.laser != want {
        look.laser = want;
    }
}

/// 道具の当たる場所を、地面に輪で示す。
fn cursor(players: Res<Players>, yard: Option<Res<crate::yard::Yard>>, local: Res<Local>, mut look: ResMut<GroundLook>) {
    let mut c = Vec4::ZERO;
    if let Some(p) = players.0.iter().find(|p| p.id == local.id)
        && (p.sky.is_some() || p.on.is_none() && p.push.is_none() && local.fly.is_none())
        && local.captured
        && (p.input.hit || p.tool == Tool::Prop || p.sky.is_some())
    {
        let tool = if p.sky.is_some() { Tool::Prop } else { p.tool };
        let far = p.input.eye.distance(p.input.aim);
        let (r, max) = match tool {
            Tool::Drill => (p.radius, 4.2),
            Tool::Spray => (p.radius + 0.6, 9.0),
            Tool::Lamp => (0.35, 6.0),
            Tool::Outlet => (1.6, 45.0),
            Tool::Prop | Tool::Fit => (0.0, 0.0),
        };
        if far < max {
            c = p.input.aim.extend(r);
        }
        // 小物は、指しているものか、置く場所を輪で囲む
        if tool == Tool::Prop
            && let Some((at, half)) = yard.as_ref().and_then(|y| {
                let thing = |k: u32| y.things.get(&k);
                match (p.hand.point.and_then(thing), p.hand.spot) {
                    (Some(t), _) => Some((t.pos, t.kind().half)),
                    (None, Some((at, _))) => Some((at, p.hand.held.and_then(thing).map(|t| t.kind()).or(crate::yard::KINDS.get(p.hand.pick)).map_or([0.3; 3], |k| k.half))),
                    _ => None,
                }
            })
        {
            c = at.extend(half[0].max(half[2]) + 0.15);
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
        // 小物を上から置くあいだは、マウスの印を出す。見まわすときだけ取り込む
        let free = local.build && local.drag.is_none_or(|d| d <= 4.0);
        let mode = if local.captured && !free { CursorGrabMode::Locked } else { CursorGrabMode::None };
        if c.grab_mode != mode {
            c.grab_mode = mode;
            c.visible = mode == CursorGrabMode::None;
        }
    }
}
