//! 重機と軽トラ。60Hz の刻みで動かし、描画のときに前後の刻みを補間する。
//!
//! 車体の物理は自作。地面の高さと「そこが岩か」だけを聞けばよく、
//! 掘った直後の形にそのまま追従できるため、剛体エンジンは使わない（PROGRESS.md に理由）。

use crate::player::{Input, Players};
use crate::props::{Models, Parts};
use crate::sim::{Sim, Solid, dir_g, dir2_g, len_g, to_g};
use bevy::{light::VolumetricLight, prelude::*};
use sim_core::world::BUCKET_CAP;
use sim_core::{METER, EditKind, Shape, Sink};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// 走ったときに土を締める強さ（機種ごと）。排土板の重機は接地面が広く、沈みにくい
const PACK: [u8; KINDS] = [12, 12, 6, 0, 8, 60, 0];
/// 乗れるものの種類の数
pub const KINDS: usize = 7;

/// 計算の刻み（秒）。
pub const DT: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Digger,
    Shovel,
    Dozer,
    Paver,
    /// 高所作業車
    Lift,
    /// 振動ローラー
    Roller,
    /// 軽トラ
    Truck,
}
impl Kind {
    pub const ALL: [Kind; KINDS] = [Kind::Digger, Kind::Shovel, Kind::Dozer, Kind::Paver, Kind::Lift, Kind::Roller, Kind::Truck];
    pub fn model(self) -> &'static str {
        ["digger", "shovel", "dozer", "paver", "lift", "roller", "truck"][self as usize]
    }
    pub fn name(self) -> &'static str {
        ["掘削機", "ショベル", "ブルドーザー", "舗装機", "高所作業車", "ローラー", "軽トラ"][self as usize]
    }
    /// 前後の長さの半分、左右の幅の半分、高さ（ぶつかりの判定に使う）
    pub fn body(self) -> Vec3 {
        [
            Vec3::new(1.26, 2.75, 2.1),
            Vec3::new(1.32, 2.6, 1.9),
            Vec3::new(1.26, 2.75, 1.7),
            Vec3::new(1.3, 2.9, 1.9),
            Vec3::new(1.05, 1.6, 1.7),
            Vec3::new(1.0, 1.6, 1.8),
            Vec3::new(0.76, 1.65, 1.5),
        ][self as usize]
    }
    fn speed(self) -> f32 {
        [2.4, 3.0, 3.4, 2.2, 2.6, 2.4, 14.0][self as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}
impl Pose {
    pub fn rot(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, self.roll)
    }
    pub fn at(&self) -> Transform {
        Transform::from_translation(self.pos).with_rotation(self.rot())
    }
    fn mix(&self, o: &Pose, t: f32) -> Pose {
        Pose {
            pos: self.pos.lerp(o.pos, t),
            yaw: self.yaw + wrap(o.yaw - self.yaw) * t,
            pitch: self.pitch + (o.pitch - self.pitch) * t,
            roll: self.roll + (o.roll - self.roll) * t,
        }
    }
}
pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}
fn approach(v: f32, to: f32, step: f32) -> f32 {
    v + (to - v).clamp(-step, step)
}

/// 関節など、1刻みごとに変わる値。前の刻みの分も持って補間する。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Joints {
    /// 旋回、ブーム、アーム、バケット（機種ごとに使うものだけ）
    pub a: [f32; 4],
    /// ドラムやかき寄せの回転
    pub spin: f32,
    /// 左右の履帯が進んだ距離
    pub track: [f32; 2],
}
impl Joints {
    fn mix(&self, o: &Joints, t: f32) -> Joints {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Joints {
            a: std::array::from_fn(|k| m(self.a[k], o.a[k])),
            spin: m(self.spin, o.spin),
            track: [m(self.track[0], o.track[0]), m(self.track[1], o.track[1])],
        }
    }
}

pub struct Machine {
    pub kind: Kind,
    pub driver: Option<u8>,
    pub pose: Pose,
    pub prev: Pose,
    pub j: Joints,
    prev_j: Joints,
    pub speed: f32,
    turn: f32,
    fall: f32,
    /// 履帯：左右の間隔、前後の半分、半径
    track: [f32; 3],
    /// 刃先の高さと勾配（ブルドーザー、舗装機、掘削機の床）
    pub cut_y: f32,
    pub grade: f32,
    pub auto_level: bool,
    /// ショベルの動作の進み（0〜1）と、始めた位置
    stroke: f32,
    stroke_at: Vec3,
    /// 作業中か（音と粉じんに使う）
    pub working: f32,
    /// 直前の刻みで動かした土の量（m³）
    pub moved: f32,
    /// 手応え（0〜1）。重いほど遅く、低い音になる
    pub load: f32,
    /// 工具が当たっているところ
    pub contact: Option<Vec3>,
    pub spraying: Option<Vec3>,
    pub lights: bool,
    since: f32,
    since_pack: f32,
    goal: Option<(Pose, [f32; 4])>,
    /// 最後に、どこにもめり込んでいなかった姿勢
    safe: Pose,
}

#[derive(Resource, Default)]
pub struct Machines(pub Vec<Machine>);

/// 掘削機のドラムの大きさと、腕の長さ。
pub const CUT_R: f32 = 1.5;
const BOOM: f32 = 3.4;
const DIGGER_TURRET: Vec3 = Vec3::new(0.0, 1.5, -1.35);
const DIGGER_BOOM: Vec3 = Vec3::new(0.0, 0.34, -0.27);
/// ショベルの腕。
const SH_TURRET: f32 = 1.02;
const SH_BOOM: Vec3 = Vec3::new(0.1, 0.54, -1.1);
const L1: f32 = 4.3;
const L2: f32 = 2.2;
const TIP: Vec2 = Vec2::new(1.13, -0.85); // 前、上
const EDGE: Vec3 = Vec3::new(0.0, 0.0, -2.74);
pub const PAVE_HALF: f32 = 2.75;
/// 高所作業車の腕の付け根から、かごまで（縮めたとき）
const BASKET: f32 = 5.38;

impl Machine {
    /// 履帯：左右の間隔、前後の半分、半径（m）
    pub fn track(&self) -> [f32; 3] {
        self.track
    }
    pub fn new(kind: Kind, pos: Vec3, yaw: f32) -> Self {
        let pose = Pose { pos, yaw, ..default() };
        let a = match kind {
            Kind::Digger => [0.0, 0.05, 0.0, 0.0],
            Kind::Shovel => [0.0, 0.75, -2.0, -0.6],
            Kind::Dozer => [0.0, 0.16, 0.0, 0.0],
            Kind::Paver => [0.0, 0.07, 0.0, 0.0],
            Kind::Lift => [0.0, -0.2, 0.0, 0.0],
            Kind::Roller | Kind::Truck => [0.0; 4],
        };
        let track = [[1.95, 1.52, 0.43], [2.05, 1.43, 0.42], [1.9, 1.18, 0.47], [1.75, 1.07, 0.38], [1.9, 1.1, 0.4], [1.4, 1.12, 0.46], [1.24, 0.985, 0.272]][kind as usize];
        let j = Joints { a, ..default() };
        Self {
            kind,
            driver: None,
            pose,
            prev: pose,
            j,
            prev_j: j,
            speed: 0.0,
            turn: 0.0,
            fall: 0.0,
            track,
            cut_y: pos.y,
            grade: 0.0,
            auto_level: kind != Kind::Lift,
            stroke: 0.0,
            stroke_at: Vec3::ZERO,
            working: 0.0,
            moved: 0.0,
            load: 0.0,
            contact: None,
            spraying: None,
            lights: true,
            since: 0.0,
            since_pack: 0.0,
            goal: None,
            safe: pose,
        }
    }
    pub fn seen(&self, t: f32) -> (Pose, Joints) {
        (self.prev.mix(&self.pose, t), self.prev_j.mix(&self.j, t))
    }
    pub fn place(&mut self, pos: Vec3, yaw: f32) {
        self.pose = Pose { pos, yaw, ..default() };
        self.prev = self.pose;
        self.safe = self.pose;
        (self.speed, self.turn, self.fall) = (0.0, 0.0, 0.0);
        // 横転の途中や、すくう途中を引きずらない
        self.stroke = 0.0;
        self.cut_y = pos.y;
    }
    /// 保存したときの場所と関節に戻す。
    pub fn restore(&mut self, pos: Vec3, yaw: f32, a: [f32; 4]) {
        self.place(pos, yaw);
        self.j.a = a;
        self.prev_j = self.j;
        if self.kind == Kind::Lift {
            // 腕は、ホイールで決めた高さへ動く。合わせておかないと、乗ったとたんに下がる
            self.stroke_at.y = ((a[1] + 0.2) / 1.28).clamp(0.0, 1.0);
        }
    }
    /// 記録に残す姿勢。位置はcm、角度は1/1000ラジアン。
    pub fn snap(&self) -> ([i32; 6], [i16; 4]) {
        let p = &self.pose;
        let r = |v: f32, k: f32| (v * k).round() as i32;
        (
            [r(p.pos.x, 100.0), r(p.pos.y, 100.0), r(p.pos.z, 100.0), r(p.yaw, 1000.0), r(p.pitch, 1000.0), r(p.roll, 1000.0)],
            self.j.a.map(|a| (a * 1000.0).round() as i16),
        )
    }
    /// 再生：次の姿勢を受け取る。[`Self::glide`] で少しずつ近づく。
    pub fn follow(&mut self, p: [i32; 6], a: [i16; 4]) {
        let v = p.map(|v| v as f32);
        let pose = Pose { pos: Vec3::new(v[0], v[1], v[2]) / 100.0, yaw: v[3] / 1000.0, pitch: v[4] / 1000.0, roll: v[5] / 1000.0 };
        self.goal = Some((pose, a.map(|a| a as f32 / 1000.0)));
    }
    pub fn glide(&mut self) {
        self.prev = self.pose;
        self.prev_j = self.j;
        let Some((g, a)) = self.goal else { return };
        let k = 0.3;
        let d = (g.pos - self.pose.pos) * k;
        self.pose.pos += d;
        self.pose.yaw = wrap(self.pose.yaw + wrap(g.yaw - self.pose.yaw) * k);
        self.pose.pitch += (g.pitch - self.pose.pitch) * k;
        self.pose.roll += (g.roll - self.pose.roll) * k;
        for (j, a) in self.j.a.iter_mut().zip(a) {
            *j += wrap(a - *j) * k;
        }
        let along = d.dot(self.forward());
        self.j.track.iter_mut().for_each(|t| *t += along);
    }
    pub fn forward(&self) -> Vec3 {
        Quat::from_rotation_y(self.pose.yaw) * Vec3::NEG_Z
    }
    /// ドラムの中心（掘削機）。
    pub fn cutter(&self) -> Vec3 {
        let t = self.pose.at()
            * Transform::from_translation(DIGGER_TURRET).with_rotation(Quat::from_rotation_y(self.j.a[0]))
            * Transform::from_translation(DIGGER_BOOM).with_rotation(Quat::from_rotation_x(self.j.a[1]));
        t.transform_point(Vec3::NEG_Z * BOOM)
    }
    /// バケットの刃先（ショベル）。
    pub fn tip(&self) -> Vec3 {
        let [s, b, k, c] = self.j.a;
        let t = self.pose.at()
            * Transform::from_xyz(0.0, SH_TURRET, 0.0).with_rotation(Quat::from_rotation_y(s))
            * Transform::from_translation(SH_BOOM).with_rotation(Quat::from_rotation_x(b))
            * Transform::from_xyz(0.0, 0.0, -L1).with_rotation(Quat::from_rotation_x(k))
            * Transform::from_xyz(0.0, 0.0, -L2).with_rotation(Quat::from_rotation_x(c));
        t.transform_point(Vec3::new(0.0, TIP.y, -TIP.x))
    }
    /// 排土板の刃先。
    pub fn edge(&self) -> Vec3 {
        let t = self.pose.at() * Transform::from_xyz(0.0, 0.5, 0.1).with_rotation(Quat::from_rotation_x(self.j.a[1]));
        t.transform_point(EDGE + Vec3::new(0.0, -0.5, -0.1))
    }
    /// かごに乗った人の目の位置（高所作業車）。
    pub fn basket(&self, pose: &Pose, j: &Joints) -> Vec3 {
        let turn = Quat::from_rotation_y(j.a[0]);
        let t = pose.at() * Transform::from_xyz(0.0, 0.98, 0.0).with_rotation(turn) * Transform::from_xyz(0.0, 0.88, 0.72).with_rotation(Quat::from_rotation_x(j.a[1]));
        t.transform_point(Vec3::NEG_Z * (BASKET + j.a[2])) + pose.rot() * turn * Vec3::new(0.0, 1.16, -0.7)
    }
    /// 舗装機の仕上げ板。
    pub fn screed(&self) -> Vec3 {
        self.pose.at().transform_point(Vec3::new(0.0, 0.0, 2.1))
    }
    /// 調べもの用：動けない理由。
    pub fn why(&self, sim: &Sim) -> String {
        let b = self.kind.body();
        let t = self.pose.at();
        let mut s = format!("{:?} 向き{:.2} 傾き{:.2},{:.2}", self.pose.pos, self.pose.yaw, self.pose.pitch, self.pose.roll);
        for y in [1.05, (b.z + 1.0) / 2.0, b.z] {
            for x in [-b.x, 0.0, b.x] {
                for z in [-b.y, -b.y * 0.4, b.y * 0.4, b.y] {
                    if sim.world.solid(to_g(t.transform_point(Vec3::new(x, y, z)))) {
                        s += &format!(" 当たり({x:.1},{y:.1},{z:.1})");
                    }
                }
            }
        }
        if let Some(h) = bumped(sim, &self.pose, b.xy()).next() {
            s += &format!(" 物{h:?}");
        }
        s += &format!(" 速さ{:.2} 旋回{:.2} 手応え{:.2} 木{}", self.speed, self.turn, self.load, sim.trees.near(self.pose.pos, b.y).count());
        let f = self.forward();
        // 少し進む、少し下がる、少し回る、のどれが当たるか
        for (name, d, turn) in [("前", 0.1, 0.0), ("後", -0.1, 0.0), ("左", 0.0, 0.03), ("右", 0.0, -0.03)] {
            let p = Pose { pos: self.pose.pos + f * d, yaw: self.pose.yaw + turn, ..self.pose };
            if self.blocked(sim, &p) {
                let t = p.at();
                let at: Vec<String> = (0..36)
                    .map(|k| Vec3::new([-b.x, 0.0, b.x][k % 3], [1.05, (b.z + 1.0) / 2.0, b.z][k / 3 % 3], [-b.y, -b.y * 0.4, b.y * 0.4, b.y][k / 9]))
                    .filter(|q| firm(sim, t.transform_point(*q)))
                    .map(|q| {
                        let w = t.transform_point(q);
                        format!("({:.1},{:.1},{:.1})地表{:.1}", w.x, w.y, w.z, sim.surface(w.x, w.z))
                    })
                    .collect();
                s += &format!(" {name}に当たる{}", at.join(""));
            }
        }
        for k in [-1.0, 1.0] {
            let q = self.pose.pos + f * (self.track[1] + self.track[2]) + f.cross(Vec3::Y) * k * self.track[0] / 2.0;
            let b = self.pose.pos - f * (self.track[1] + self.track[2]) + f.cross(Vec3::Y) * k * self.track[0] / 2.0;
            s += &format!(" 前{:+.2} 後{:+.2}", sim.ground(q + Vec3::Y * 0.8) - self.pose.pos.y, sim.ground(b + Vec3::Y * 0.8) - self.pose.pos.y);
        }
        s
    }
    fn blocked(&self, sim: &Sim, p: &Pose) -> bool {
        self.buried(sim, p, 1) > 0
    }
    /// 車体のうち、壁や建物に入っている点の数。`most` まで数えたらやめる。
    fn buried(&self, sim: &Sim, p: &Pose, most: u32) -> u32 {
        let b = self.kind.body();
        let t = Transform::from_translation(p.pos).with_rotation(p.rot());
        let hit = |x: f32, y: f32, z: f32| firm(sim, t.transform_point(Vec3::new(x, y, z)));
        // 深くめり込むほど、大きく数える
        let mut n = bumped(sim, p, b.xy()).map(|(_, d)| 1 + (d * 20.0) as u32).sum::<u32>();
        if n >= most {
            return n;
        }
        for y in [1.05, (b.z + 1.0) / 2.0, b.z] {
            for x in [-b.x, 0.0, b.x] {
                for z in [-b.y, -b.y * 0.4, b.y * 0.4, b.y] {
                    n += hit(x, y, z) as u32;
                    if n >= most {
                        return n;
                    }
                }
            }
        }
        n
    }
    /// 壁にめり込んでいるとき：それより深くは入れず、近くの空いた所へ少しずつ押し戻す。空きがなければ、最後に無事だった所へ戻す。
    fn free(&mut self, sim: &Sim, next: Pose) -> Pose {
        let now = self.buried(sim, &self.pose, 99);
        if now == 0 {
            self.safe = self.pose;
            return next;
        }
        let mut to = next;
        if self.buried(sim, &to, 99) > now {
            to = self.pose;
            self.speed *= 0.3;
        }
        let f = Quat::from_rotation_y(to.yaw) * Vec3::NEG_Z;
        let r = f.cross(Vec3::Y);
        let mut out = None;
        'far: for d in [0.12, 0.25, 0.5, 0.9, 1.4] {
            for v in [r, -r, f, -f, (f + r) * 0.7, (f - r) * 0.7, (r - f) * 0.7, (-f - r) * 0.7] {
                let q = Pose { pos: to.pos + v * d, ..to };
                // 低い所へ合わせ直した姿勢で調べる。壁ごしの、つながっていない空洞へは出さない
                if !self.blocked(sim, &q) && !sim.world.solid(to_g(to.pos.lerp(q.pos, 0.5) + Vec3::Y * 1.2)) {
                    out = Some(v * d);
                    break 'far;
                }
            }
        }
        match out {
            Some(v) => to.pos += v.clamp_length_max(0.05),
            None => {
                let v = self.safe.pos - to.pos;
                to.pos += v.clamp_length_max(0.05);
                to.yaw = wrap(to.yaw + wrap(self.safe.yaw - to.yaw).clamp(-0.02, 0.02));
            }
        }
        to
    }
}

/// 車体に重なっている、動かせないもの（家、事務所、土のうなど）と、その深さ（m）。
fn bumped<'a>(sim: &'a Sim, p: &Pose, half: Vec2) -> impl Iterator<Item = (&'a Solid, f32)> {
    let (at, yaw) = (p.pos, p.yaw);
    sim.solids
        .iter()
        .filter(move |s| at.y + 0.25 < s.at.y + s.half.y && at.y + 2.4 > s.at.y - s.half.y && s.at.xz().distance_squared(at.xz()) < (s.half.xz().length() + half.length()).powi(2))
        .filter_map(move |s| Some((s, s.depth(at, yaw, half)?)))
}

/// 車体が止められる硬さか。やわらかい土の浅いところは、崩しながら進める。
fn firm(sim: &Sim, p: Vec3) -> bool {
    /// これより深く土に埋まると、押し分けられない（m）
    const DEEP: f32 = 0.8;
    if !sim.world.solid(to_g(p)) {
        return false;
    }
    let t = &sim.world.terrain;
    let at = |v: f32| ((v * 4.0).round().max(0.0) as usize).min(t.size - 1);
    let i = at(p.z) * t.size + at(p.x);
    p.y < t.bedrock[i] as f32 / METER as f32 || p.y < t.height(i) as f32 / METER as f32 - DEEP
}

/// 60Hz の刻みで、重機を動かして命令を積む。
pub fn drive(mut sim: ResMut<Sim>, mut machines: ResMut<Machines>, players: Res<Players>) {
    let sim = &mut *sim;
    if sim.replay.is_some() {
        return; // 再生中は記録のとおりに動かす
    }
    let spots: Vec<(Pose, Kind)> = machines.0.iter().map(|m| (m.pose, m.kind)).collect();
    for (i, m) in machines.0.iter_mut().enumerate() {
        m.prev = m.pose;
        m.prev_j = m.j;
        m.moved = 0.0;
        m.spraying = None;
        let idle = Input::default();
        let who = m.driver.unwrap_or(255);
        let input = players.0.iter().find(|p| Some(p.id) == m.driver).map_or(&idle, |p| &p.input);
        {
            // 直前の刻みで命令がどれだけ土を動かしたか
            if let Some(f) = sim.world.feedback.get(&(who, i as u8)) {
                m.moved = (f.dug + f.pushed) as f32 / 1.6e6 + f.paved as f32 * 0.001;
            }
        }
        if m.kind == Kind::Truck {
            truck(sim, m, input, &spots, i);
        } else {
            travel(sim, m, input, &spots, i);
        }
        if m.driver.is_some() {
            match m.kind {
                Kind::Digger => digger(sim, m, input, who, i as u8),
                Kind::Shovel => shovel(sim, m, input, who, i as u8),
                Kind::Dozer => dozer(sim, m, input, who, i as u8),
                Kind::Paver => paver(sim, m, input, who, i as u8),
                Kind::Lift => lift(sim, m, input),
                Kind::Roller => {
                    // 走っている間、鉄の輪が細かくふるえる
                    m.working = approach(m.working, (m.speed.abs() / 1.2).min(1.0), DT * 2.5);
                    m.contact = (m.working > 0.3).then(|| m.pose.at().transform_point(Vec3::Z * 1.12 * m.speed.signum()));
                }
                Kind::Truck => m.working = 0.0,
            }
        } else {
            m.working = 0.0;
            m.contact = None;
        }
        m.load += ((m.moved * [3.0, 4.0, 0.8, 1.0, 0.0, 0.0, 0.0][m.kind as usize]).min(1.0) - m.load) * 0.12;
    }
}

/// 重機どうしの、いちばん近いところのすき間。車体を、前後に並べた2つの丸とみなす。
fn apart(a: &Pose, ka: Kind, b: &Pose, kb: Kind) -> f32 {
    let rounds = |p: &Pose, k: Kind| {
        let b = k.body();
        let r = b.x + 0.12;
        let f = Quat::from_rotation_y(p.yaw) * Vec3::NEG_Z * (b.y - r).max(0.0);
        [(p.pos + f, r), (p.pos - f, r)]
    };
    let other = rounds(b, kb);
    rounds(a, ka).iter().flat_map(|(p, r)| other.iter().map(move |(q, s)| (*p - *q).with_y(0.0).length() - r - s)).fold(f32::MAX, f32::min)
}

/// 車体の四角から、大岩までのすき間。重なると負になる。
fn rock_gap(kind: Kind, p: &Pose, c: Vec3, r: f32) -> f32 {
    let b = kind.body();
    let q = (Quat::from_rotation_y(-p.yaw) * (c - p.pos)).abs() - Vec3::new(b.x, 0.0, b.y);
    // 中心が車体の中にあるときも、深いほど小さくなるようにする
    q.with_y(0.0).max(Vec3::ZERO).length() + q.x.max(q.z).min(0.0) - r
}

/// 大岩に、今より深く当たるか。
fn into_rock(sim: &Sim, kind: Kind, to: &Pose, now: &Pose) -> bool {
    sim.rocks.iter().any(|(c, r)| (c.y - to.pos.y).abs() < r + 1.0 && {
        let d = rock_gap(kind, to, *c, *r);
        d < 0.0 && d < rock_gap(kind, now, *c, *r)
    })
}

fn travel(sim: &mut Sim, m: &mut Machine, input: &Input, others: &[(Pose, Kind)], me: usize) {
    let busy = 1.0 - m.load * if m.kind == Kind::Dozer { 0.55 } else { 0.3 };
    let slow = if m.kind == Kind::Digger && input.primary { 0.42 } else if m.kind == Kind::Paver && input.primary { 0.6 } else { 1.0 };
    let fast = if input.run && !input.primary { 2.0 } else { 1.0 };
    let want = input.go.y * m.kind.speed() * busy * slow * fast;
    // 履帯なので、止まるのも動き出すのも早い
    m.speed = approach(m.speed, want, DT * if want.abs() > m.speed.abs() { 3.2 } else { 6.0 });
    m.turn = approach(m.turn, -input.go.x * 0.75 * busy, DT * 3.5);

    let climb = m.pose.pitch * m.speed.signum();
    let grip = 1.0 - crate::cavelight::smooth(0.52, 0.72, climb);
    let fwd = m.forward();
    let mut next = m.pose;
    next.yaw = wrap(next.yaw + m.turn * DT);
    let step = fwd * m.speed * grip * DT;
    next.pos += Vec3::new(step.x, 0.0, step.z);
    let edge = sim.world.terrain.size as f32 / 4.0 - 6.0;
    next.pos.x = next.pos.x.clamp(6.0, edge);
    next.pos.z = next.pos.z.clamp(6.0, edge);
    let rocks = &*sim;
    let bump = |p: &Pose, now: &Pose| {
        into_rock(rocks, m.kind, p, now) || others.iter().enumerate().any(|(k, (q, kind))| {
            k != me && (p.pos.y - q.pos.y).abs() < 4.0 && {
                let d = apart(p, m.kind, q, *kind);
                d < 0.0 && d < apart(now, m.kind, q, *kind)
            }
        })
    };
    // 前の履帯の足元が急に高ければ、壁とみなす
    let wall = |sim: &Sim, p: &Pose| {
        let s = m.speed.signum();
        let f = Quat::from_rotation_y(p.yaw) * Vec3::NEG_Z * s;
        [-1.0, 1.0].iter().any(|k| {
            let q = p.pos + f * (m.track[1] + m.track[2]) + f.cross(Vec3::Y) * *k * m.track[0] / 2.0;
            sim.ground(q + Vec3::Y * 0.8) > p.pos.y + 1.25 + (m.pose.pitch * s).max(0.0) * 2.0
        })
    };
    // すでに段へ寄りかかっているときは、壁とみなさない。前も後ろも段だと、どちらへも動けなくなるため
    let leaning = m.speed != 0.0 && wall(sim, &m.pose);
    let bad = |sim: &Sim, p: &Pose| m.blocked(sim, p) || bump(p, &m.pose) || (m.speed != 0.0 && !leaning && wall(sim, p));
    if bad(sim, &next) && !m.blocked(sim, &m.pose) {
        // 回るだけ、進むだけ、を順に試す
        let turn = Pose { pos: m.pose.pos, ..next };
        let go = Pose { yaw: m.pose.yaw, ..next };
        // 壁に触れたら、少し横へずれて滑る
        let slide = |p: &Pose| {
            let f = Quat::from_rotation_y(p.yaw) * Vec3::NEG_Z;
            let r = f.cross(Vec3::Y);
            [r, -r, f + r, f - r, -f + r, -f - r, f, -f]
                .into_iter()
                .map(|d| Pose { pos: p.pos + d.normalize() * 0.035, ..*p })
                .find(|q| !bad(sim, q))
        };
        // それでも通れないときは、どちらへ寄れば通れるかを4マス先まで探し、そちらへ少しずつ寄る。
        // 岩の表面は25cm単位なので、少しずれただけでは通れるかどうかが分からない
        let lean = |p: &Pose| {
            let r = (Quat::from_rotation_y(p.yaw) * Vec3::NEG_Z).cross(Vec3::Y);
            let to = |from: &Pose, d: f32| Pose { pos: from.pos + r * d, ..*from };
            [0.12, -0.12, 0.25, -0.25, 0.4, -0.4, 0.6, -0.6]
                .into_iter()
                .find(|d| !bad(sim, &to(p, *d)) && !bad(sim, &to(&m.pose, d.signum() * 0.03)))
                .map(|d| to(&m.pose, d.signum() * 0.03))
        };
        if let Some(q) = if m.speed != 0.0 { lean(&next) } else { None } {
            next = Pose { yaw: if bad(sim, &Pose { yaw: next.yaw, ..q }) { q.yaw } else { next.yaw }, ..q };
            m.speed *= 0.9;
        } else if m.turn != 0.0 && !bad(sim, &turn) {
            next = turn;
            m.speed *= 0.5;
        } else if let Some(q) = slide(&next) {
            next = q;
            m.speed *= 0.97;
        } else if let Some(q) = if m.turn != 0.0 { slide(&turn) } else { None } {
            next = q;
            m.speed *= 0.7;
        } else if m.speed != 0.0 && !bad(sim, &go) {
            next = go;
        } else {
            next = m.pose;
            m.speed *= 0.3;
        }
    }
    next = m.free(sim, next);
    // 立ち木は押し倒しながら進む。手応えの分だけ遅くなる
    if m.speed.abs() > 0.3 {
        let b = m.kind.body();
        let f = m.forward() * m.speed.signum();
        let hit: Vec<u32> = sim
            .trees
            .near(next.pos, b.y)
            .filter(|(_, t)| {
                let d = Quat::from_rotation_y(-next.yaw) * (Vec3::new(t.at.x, 0.0, t.at.y) - next.pos).with_y(0.0);
                d.x.abs() < b.x + t.r && d.z.abs() < b.y + t.r
            })
            .map(|(i, _)| i)
            .collect();
        for i in hit {
            sim.trees.push_over(i, f.xz());
            m.speed *= 0.35;
        }
    }
    // 足まわり：左右3点ずつの地面から、傾きと高さを決める
    let f = Quat::from_rotation_y(next.yaw) * Vec3::NEG_Z;
    let r = f.cross(Vec3::Y);
    let (g, h) = (m.track[0] / 2.0, m.track[1]);
    let y = |a: f32, b: f32| sim.footing((next.pos + f * a * h + r * b * g).with_y(next.pos.y), 0.8).unwrap_or(next.pos.y);
    let (fl, fr, ml, mr, bl, br) = (y(1.0, -1.0), y(1.0, 1.0), y(0.0, -1.0), y(0.0, 1.0), y(-1.0, -1.0), y(-1.0, 1.0));
    let front = (fl + fr) / 2.0;
    let back = (bl + br) / 2.0;
    let mid = (ml + mr) / 2.0;
    let pitch = ((front - back) / (2.0 * h)).atan().clamp(-0.75, 0.75);
    let roll = (((fl + ml + bl) - (fr + mr + br)) / 3.0 / m.track[0]).atan().clamp(-0.6, 0.6);
    let target = ((front + back) / 2.0).max(mid - 0.03);
    let k = 1.0 - (-9.0 * DT).exp();
    next.pitch += (pitch - next.pitch) * k;
    next.roll += (-roll - next.roll) * k;
    if target < next.pos.y - 0.12 {
        m.fall += 9.8 * DT;
        next.pos.y = (next.pos.y - m.fall * DT).max(target);
    } else {
        m.fall = 0.0;
        next.pos.y += (target - next.pos.y) * (1.0 - (-14.0 * DT).exp());
    }
    let moved = (next.pos - m.pose.pos).dot(f);
    let spun = wrap(next.yaw - m.pose.yaw) * g;
    m.j.track[0] += moved - spun;
    m.j.track[1] += moved + spun;
    m.pose = next;
    m.since += moved.abs();
    m.since_pack += moved.abs() + spun.abs();
    // 履帯が土を踏み固める
    if m.since_pack > 0.3 && m.driver.is_some() && m.kind != Kind::Paver {
        m.since_pack = 0.0;
        for s in [-1.0, 1.0] {
            let p = m.pose.pos + r * s * g;
            if (sim.surface(p.x, p.z) - p.y).abs() < 0.6 {
                let at = to_g(p);
                sim.push(
                    m.driver.unwrap_or(255),
                    me as u8,
                    EditKind::Compact { at: [at[0], at[2]], dir: dir2_g(Vec2::new(f.x, f.z)), half: [len_g(0.32), len_g(h)], amount: PACK[m.kind as usize] },
                );
            }
        }
    }
}

/// 高所作業車の腕。ホイールで上げ下げし、右ボタンの間は見ている方へ回す。
fn lift(sim: &Sim, m: &mut Machine, input: &Input) {
    m.stroke_at.y = (m.stroke_at.y + input.wheel * 0.075).clamp(0.0, 1.0);
    let want = -0.2 + m.stroke_at.y * 1.28;
    let was = m.j;
    m.j.a[1] = approach(m.j.a[1], want, DT * 0.42);
    m.j.a[2] = approach(m.j.a[2], crate::cavelight::smooth(0.1, 1.0, m.stroke_at.y) * 3.5, DT * 1.5);
    if input.secondary {
        let d = m.pose.rot().inverse() * input.look;
        let turn = wrap(f32::atan2(-d.x, -d.z) - m.j.a[0]);
        m.j.a[0] = wrap(m.j.a[0] + turn.clamp(-DT * 0.8, DT * 0.8));
    }
    // かごが岩に当たる手前で止める
    let near = |m: &Machine| {
        let e = m.basket(&m.pose, &m.j);
        [Vec3::ZERO, Vec3::NEG_Y * 1.0, m.forward() * 0.8].iter().any(|d| sim.world.solid(to_g(e + *d)))
    };
    if near(m) {
        let now = m.j;
        m.j = was;
        if near(m) {
            m.j = now; // はじめから当たっているなら、動けるようにする
        }
    }
    let moved = (m.j.a[0] - was.a[0]).abs() + (m.j.a[1] - was.a[1]).abs();
    m.working = approach(m.working, if moved > 1e-4 || input.primary { 0.6 } else { 0.0 }, DT * 3.0);
    m.contact = None;
}

/// 軽トラ。タイヤで走り、曲がり、横転しても少したつと起き上がる。
fn truck(sim: &mut Sim, m: &mut Machine, input: &Input, others: &[(Pose, Kind)], me: usize) {
    const BASE: f32 = 1.97;
    let v = m.speed;
    // 横転の残り時間。その間は何もできない
    let tipped = m.stroke > 0.0;
    let go = if tipped || m.driver.is_none() { Vec2::ZERO } else { input.go };
    let top = if input.run { 19.0 } else { 12.5 };
    let push = if go.y > 0.05 {
        if v < -0.2 { 8.0 } else { 3.9 * (1.0 - (v / top).max(0.0).powi(2)) }
    } else if go.y < -0.05 {
        if v > 0.2 { -8.5 } else { -2.6 * (1.0 + (v / 4.5).min(0.0)) }
    } else {
        -v.signum() * (0.9f32).min(v.abs() / DT) - if input.jump { v.signum() * 7.0f32.min(v.abs() / DT) } else { 0.0 }
    };
    // 道を外れると、タイヤが取られる
    let g = &sim.world.terrain;
    let c = |v: f32| ((v * 4.0).round().max(0.0) as usize).min(g.size - 1);
    let i = c(m.pose.pos.z) * g.size + c(m.pose.pos.x);
    let hard = matches!(g.kind(i), sim_core::Kind::Asphalt | sim_core::Kind::Gravel) || m.pose.pos.y < g.height(i) as f32 / METER as f32 - 2.0;
    let drag = if hard { 0.006 } else { 0.05 } * v * v.abs() + if hard { 0.0 } else { v * 0.35 };
    let hill = if v.abs() > 0.15 || go.y != 0.0 { -m.pose.pitch.sin() * 7.0 } else { 0.0 };
    m.speed = v + (push - drag + hill) * DT;
    if go.y == 0.0 && m.speed.abs() < 0.12 {
        m.speed = 0.0;
    }
    let sharp = 0.56 / (1.0 + (v.abs() / 7.5).powi(2));
    m.j.a[0] = approach(m.j.a[0], -go.x * sharp, DT * if go.x == 0.0 { 2.4 } else { 1.5 });
    let grip = if hard { 7.5 } else { 4.2 };
    let rate = (m.speed * m.j.a[0].tan() / BASE).clamp(-grip / v.abs().max(1.0), grip / v.abs().max(1.0));
    m.turn += (rate - m.turn) * 0.25;
    let mut next = m.pose;
    next.yaw = wrap(next.yaw + m.turn * DT);
    let f = Quat::from_rotation_y(next.yaw) * Vec3::NEG_Z;
    next.pos += f * m.speed * DT;
    let edge = sim.world.terrain.size as f32 / 4.0 - 5.0;
    next.pos.x = next.pos.x.clamp(5.0, edge);
    next.pos.z = next.pos.z.clamp(5.0, edge);
    let rocks = &*sim;
    let bump = |p: &Pose| {
        into_rock(rocks, m.kind, p, &m.pose) || others.iter().enumerate().any(|(k, (q, kind))| k != me && (p.pos.y - q.pos.y).abs() < 3.0 && apart(p, m.kind, q, *kind) < apart(&m.pose, m.kind, q, *kind).min(0.0))
            || sim.trees.near(p.pos, 0.95).any(|(_, t)| (Vec2::new(p.pos.x, p.pos.z) - t.at).length() < (m.pose.pos.xz() - t.at).length())
    };
    // すぐ先が急に高ければ、乗り越えられない段
    let step = |p: &Pose| {
        let ahead = p.pos + f * (BASE / 2.0 + 0.6) * m.speed.signum();
        m.speed != 0.0 && sim.ground(ahead + Vec3::Y * 0.9) > p.pos.y + 0.75 + (m.pose.pitch * m.speed.signum()).max(0.0) * 1.8
    };
    if (m.blocked(sim, &next) || bump(&next) || step(&next)) && !m.blocked(sim, &m.pose) {
        // こすれるだけなら、壁に沿ってすべる
        let r = f.cross(Vec3::Y);
        let slide = [r, -r].into_iter().map(|d| Pose { pos: next.pos + d * 0.05, ..next }).find(|q| !m.blocked(sim, q) && !bump(q) && !step(q));
        match slide {
            Some(q) => {
                next = q;
                m.speed *= 0.98;
            }
            None => {
                m.load = (m.speed.abs() / 6.0).min(1.0);
                next = m.pose;
                m.speed *= -0.22;
            }
        }
    }
    next = m.free(sim, next);
    let r = f.cross(Vec3::Y);
    let (w, h) = (0.62, BASE / 2.0);
    let y = |a: f32, b: f32| sim.footing((next.pos + f * a * h + r * b * w).with_y(next.pos.y), 0.7).unwrap_or(next.pos.y);
    let (fl, fr, bl, br) = (y(1.0, -1.0), y(1.0, 1.0), y(-1.0, -1.0), y(-1.0, 1.0));
    let lean = ((fl + bl - fr - br) / 2.0 / (2.0 * w)).atan();
    let side = m.speed * m.turn;
    if !tipped && m.driver.is_some() && (lean.abs() > 0.72 || (side.abs() > 6.8 && lean.abs() > 0.2 && lean.signum() == side.signum())) {
        m.stroke = 1.9;
        m.stroke_at.x = lean.signum();
    }
    let pitch = ((fl + fr - bl - br) / 2.0 / (2.0 * h)).atan().clamp(-0.8, 0.8) + (push * 0.007).clamp(-0.05, 0.05);
    let mut roll = -lean.clamp(-0.7, 0.7) - side * 0.011;
    let mut soft = 11.0;
    if tipped {
        m.stroke = (m.stroke - DT).max(0.0);
        m.speed *= 0.97;
        if m.stroke > 0.7 {
            roll = -m.stroke_at.x * 1.45;
            soft = 5.0;
        }
    }
    let k = 1.0 - (-soft * DT).exp();
    next.pitch += (pitch - next.pitch) * k;
    next.roll += (roll - next.roll) * k;
    let target = (fl + fr + bl + br) / 4.0 + next.roll.sin().abs() * 0.55;
    if target < next.pos.y - 0.1 {
        m.fall += 9.8 * DT;
        next.pos.y = (next.pos.y - m.fall * DT).max(target);
    } else {
        if m.fall > 2.5 {
            m.load = (m.fall / 7.0).min(1.0); // 着地の衝撃
        }
        m.fall = 0.0;
        next.pos.y += (target - next.pos.y) * (1.0 - (-20.0 * DT).exp());
    }
    let moved = (next.pos - m.pose.pos).dot(f);
    m.j.track[0] += moved;
    m.j.track[1] += moved;
    m.pose = next;
    // 川に落ちたら、いちばん近い置き場のそばへ引き上げる
    if sim.world.tick.is_multiple_of(20) && sim.water(m.pose.pos).is_some_and(|y| y > m.pose.pos.y + 0.75) {
        let near = sim.feat.places.iter().map(|p| crate::sim::feature_point(p.start)).min_by(|a, b| a.distance_squared(m.pose.pos).total_cmp(&b.distance_squared(m.pose.pos)));
        if let Some(p) = near {
            m.place(p.with_y(sim.surface(p.x, p.z)), m.pose.yaw);
            m.stroke = 0.0;
        }
    }
    m.contact = (!hard && m.speed.abs() > 3.0).then(|| m.pose.pos - f * 1.1);
}

/// 車体から見た方向に直す。返すのは左右の角度と上下の角度。
fn aim_angles(m: &Machine, pivot: Vec3, at: Vec3) -> (f32, f32) {
    let d = m.pose.rot().inverse() * (at - m.pose.at().transform_point(pivot));
    (f32::atan2(-d.x, -d.z), d.y.atan2(d.xz().length()))
}

fn digger(sim: &mut Sim, m: &mut Machine, input: &Input, who: u8, id: u8) {
    let pivot = DIGGER_TURRET + DIGGER_BOOM;
    // 見ている方向の、腕が届く距離の点へドラムを向ける。外から見るときは、画面の真ん中にある壁へ向ける
    let o = m.pose.at().transform_point(pivot);
    let ahead = (input.aim - o).dot(m.forward());
    let at = if input.eye.distance(o) < 3.0 {
        input.eye + input.look * (BOOM + 2.2)
    } else if input.hit && ahead > 1.5 && ahead < 16.0 {
        input.aim
    } else {
        o + input.look * (BOOM + 2.2)
    };
    let (yaw, pitch) = aim_angles(m, pivot, at);
    let rate = DT * if m.load > 0.05 { 1.5 } else { 2.2 };
    m.j.a[0] = approach(m.j.a[0], yaw.clamp(-1.0, 1.0), rate);
    m.j.a[1] = approach(m.j.a[1], pitch.clamp(-0.5, 0.92), rate);
    m.grade = (m.grade + input.wheel * 0.005).clamp(-0.18, 0.18);
    m.working = approach(m.working, if input.primary { 1.0 } else { 0.0 }, DT * 3.0);
    m.j.spin += m.working * DT * 9.0;
    let c = m.cutter();
    m.contact = None;
    if input.primary && m.working > 0.4 {
        let sink = Sink::Conveyor;
        sim.push(who, id, EditKind::Dig { shape: Shape::sphere(to_g(c), len_g(CUT_R)), power: 1300, sink });
        // 車体の前の床を、勾配どおり平らに切りそろえる
        let f = m.forward();
        let (s0, s1) = (m.track[1] - 0.4, m.track[1] + 3.0);
        let base = m.pose.pos + Vec3::Y * 0.02;
        let mid = base + f * (s0 + s1) / 2.0 + Vec3::Y * ((s0 + s1) / 2.0 * m.grade + 1.1);
        let az = Vec3::new(f.x, m.grade, f.z).normalize();
        sim.push(
            who,
            id,
            EditKind::Dig {
                shape: Shape {
                    center: to_g(mid),
                    ax: dir_g(f.cross(Vec3::Y).normalize()),
                    az: dir_g(az),
                    half: [len_g(1.65), len_g(1.0), len_g((s1 - s0) / 2.0 - 0.1)],
                    round: len_g(0.1),
                },
                power: 700,
                sink,
            },
        );
        if m.moved > 0.0005 {
            let tip = c + (c - m.pose.at().transform_point(pivot)).normalize() * CUT_R * 0.8;
            m.contact = Some(tip);
        }
    }
    if input.secondary {
        let d = (c - o).normalize();
        if let Some(p) = ray(sim, c, d, 9.0) {
            m.spraying = Some(p);
            if sim.world.tick.is_multiple_of(3) {
                sim.push(who, id, EditKind::Shotcrete { at: to_g(p), radius: len_g(1.7) });
            }
        }
    }
}

/// 刃先を `at`（旋回台から見た前方と高さ）へ、向き `psi` で置くための関節の角度。
fn reach(at: Vec2, psi: f32) -> [f32; 3] {
    let tip = Vec2::from_angle(psi).rotate(TIP);
    let p = at - tip;
    let d = p.length().clamp(L1 - L2 + 0.15, L1 + L2 - 0.02);
    let up = p.y.atan2(p.x) + ((L1 * L1 + d * d - L2 * L2) / (2.0 * L1 * d)).clamp(-1.0, 1.0).acos();
    let k = ((L1 * L1 + L2 * L2 - d * d) / (2.0 * L1 * L2)).clamp(-1.0, 1.0).acos() - PI;
    let up = up.clamp(-0.75, 1.15);
    [up, k, (psi - up - k).clamp(-2.6, 0.75)]
}

fn shovel(sim: &mut Sim, m: &mut Machine, input: &Input, who: u8, id: u8) {
    let have = sim.world.buckets.get(&id).copied().unwrap_or(0);
    let full = have as f32 / BUCKET_CAP as f32;
    // 掘る動作：刃を入れて、手前へ引きながら巻き込む
    let mut aim = input.aim;
    let mut psi = if full > 0.02 { -2.15 } else { -0.55 };
    m.contact = None;
    let dig = input.primary || (m.stroke > 0.0 && m.stroke < 1.0);
    if dig && full < 0.985 {
        if m.stroke == 0.0 || (m.stroke >= 1.0 && input.primary) {
            m.stroke = 0.0001;
            m.stroke_at = aim;
        }
        m.stroke = (m.stroke + DT / 1.5 * (1.0 - m.load * 0.4)).min(1.0);
    } else {
        m.stroke = 0.0;
    }
    let turret = m.pose.at().transform_point(Vec3::new(0.0, SH_TURRET, 0.0));
    let s = m.stroke;
    if s > 0.0 {
        let back = (turret - m.stroke_at).with_y(0.0).normalize_or_zero();
        let near = (m.stroke_at - turret).with_y(0.0).length();
        let pull = (near - 2.9).clamp(0.4, 2.6);
        let u = crate::cavelight::smooth(0.18, 1.0, s);
        let deep = crate::cavelight::smooth(0.0, 0.25, s) * (1.0 - crate::cavelight::smooth(0.7, 1.0, s) * 1.6);
        aim = m.stroke_at + back * pull * u - Vec3::Y * 0.55 * deep;
        psi = -0.45 - 1.65 * crate::cavelight::smooth(0.1, 0.95, s);
    } else if input.secondary {
        aim += Vec3::Y * 1.7;
        psi = if full > 0.0 { 0.15 } else { -0.4 };
    } else {
        aim += Vec3::Y * if full > 0.02 { 1.5 } else { 0.7 };
    }
    let local = m.pose.rot().inverse() * (aim - turret);
    let yaw = f32::atan2(-local.x, -local.z);
    let d = wrap(yaw - m.j.a[0]);
    m.j.a[0] += d.clamp(-DT * 1.5, DT * 1.5);
    let f = (local.xz().length() + SH_BOOM.z).clamp(1.2, 7.3);
    let want = reach(Vec2::new(f, (local.y - SH_BOOM.y).clamp(-4.6, 6.0)), psi);
    let swing = if d.abs() > 0.35 { 0.45 } else { 1.0 };
    for (k, w) in want.into_iter().enumerate() {
        m.j.a[k + 1] = approach(m.j.a[k + 1], w, DT * [1.5, 2.1, 3.2][k] * swing);
    }
    let tip = m.tip();
    m.working = approach(m.working, if s > 0.0 || input.secondary || d.abs() > 0.02 { 1.0 } else { 0.0 }, DT * 4.0);
    if s > 0.05 && s < 0.97 && full < 0.99 {
        let b = Quat::from_rotation_y(m.pose.yaw + m.j.a[0]);
        let shape = Shape {
            center: to_g(tip + b * Vec3::Z * 0.25 + Vec3::Y * 0.3),
            ax: dir_g(b * Vec3::X),
            az: dir_g(b * Vec3::Z),
            half: [len_g(0.42), len_g(0.12), len_g(0.2)],
            round: len_g(0.42),
        };
        sim.push(who, id, EditKind::Dig { shape, power: 1100, sink: Sink::Bucket });
        if m.moved > 0.0002 {
            m.contact = Some(tip);
        }
    }
    if input.secondary && full > 0.0 && m.j.a[3] + m.j.a[1] + m.j.a[2] > -0.45 {
        let n = (BUCKET_CAP as f32 * DT / 0.9) as u32;
        sim.push(who, id, EditKind::Dump { at: to_g(tip + Vec3::Y * 0.3), radius: len_g(0.8), amount: n });
        m.contact = Some(tip);
    }
}

fn dozer(sim: &mut Sim, m: &mut Machine, input: &Input, who: u8, id: u8) {
    let f = m.forward();
    let level = |m: &Machine| m.pose.pos.y;
    if input.pressed {
        m.cut_y = level(m);
        m.grade = if m.auto_level { (m.pose.pitch.tan() * 50.0).round() / 50.0 } else { m.pose.pitch.tan() };
    }
    if input.run {
        m.grade = (m.grade + input.wheel * 0.01).clamp(-0.3, 0.3);
    } else {
        m.cut_y += input.wheel * 0.04;
    }
    let mut angle = 0.17;
    if input.primary {
        if m.auto_level {
            m.cut_y += m.grade * m.speed * DT;
        } else {
            m.cut_y = level(m) + (m.cut_y - level(m)).clamp(-0.5, 1.0);
        }
        m.cut_y = m.cut_y.clamp(level(m) - 0.7, level(m) + 1.1);
        let local = m.pose.rot().inverse() * (Vec3::new(m.pose.pos.x, m.cut_y, m.pose.pos.z) + f * 2.74 + Vec3::Y * m.grade * 2.7 - m.pose.pos);
        angle = (local.y / 2.84).clamp(-0.26, 0.36);
    } else if input.secondary {
        angle = 0.34;
    }
    m.j.a[1] = approach(m.j.a[1], angle, DT * 0.9);
    m.working = approach(m.working, if input.primary && m.speed > 0.05 { 1.0 } else { 0.0 }, DT * 4.0);
    m.contact = None;
    let e = m.edge();
    if input.primary && m.speed > 0.04 && (m.j.a[1] - angle).abs() < 0.12 {
        let y = m.cut_y + m.grade * 2.74;
        sim.push(
            who,
            id,
            EditKind::Blade {
                at: to_g(Vec3::new(e.x, y, e.z)),
                dir: dir2_g(Vec2::new(f.x, f.z)),
                half_width: len_g(1.95),
                grade: (m.grade * 1024.0).round() as i16,
                cut: 260,
            },
        );
        if m.moved > 0.002 {
            m.contact = Some(e + f * 0.4);
        }
    }
}

fn paver(sim: &mut Sim, m: &mut Machine, input: &Input, who: u8, id: u8) {
    let f = m.forward();
    let s = m.screed();
    let want = m.pose.pos.y - m.pose.pitch.tan() * 2.1;
    if input.pressed {
        m.cut_y = s.y;
        m.grade = m.pose.pitch.tan();
        m.since = 1.0;
    }
    // 凹凸を拾わないよう、勾配と高さをゆっくり追わせる
    let k = (m.speed.abs() * DT / 3.0).min(1.0);
    m.grade += (m.pose.pitch.tan().clamp(-0.25, 0.25) - m.grade) * k;
    m.cut_y += m.grade * m.speed * DT;
    m.cut_y += (want - m.cut_y) * k + input.wheel * 0.02;
    m.j.a[1] = approach(m.j.a[1], if input.primary { 0.0 } else { 0.09 }, DT * 0.3);
    m.working = approach(m.working, if input.primary { 1.0 } else { 0.0 }, DT * 2.0);
    m.j.spin += m.working * DT * 5.0;
    m.contact = None;
    if input.primary && m.speed > 0.03 && m.since > 0.22 {
        m.since = 0.0;
        sim.push(
            who,
            id,
            EditKind::Pave {
                at: to_g(Vec3::new(s.x, m.cut_y + 0.06, s.z)),
                dir: dir2_g(Vec2::new(f.x, f.z)),
                half: [len_g(PAVE_HALF), len_g(0.5)],
                grade: (m.grade * 1024.0).round() as i16,
            },
        );
        m.contact = Some(s);
    }
}

/// 岩や土に当たるところまで線を伸ばす。
pub fn ray(sim: &Sim, from: Vec3, dir: Vec3, max: f32) -> Option<Vec3> {
    let mut t = 0.0;
    let mut step = 0.25;
    while t < max {
        let p = from + dir * t;
        if sim.world.solid(to_g(p)) {
            let (mut a, mut b) = ((t - step).max(0.0), t);
            for _ in 0..6 {
                let c = (a + b) / 2.0;
                if sim.world.solid(to_g(from + dir * c)) { b = c } else { a = c }
            }
            return Some(from + dir * b);
        }
        // 遠くは地表との差だけ見れば足りるので、歩幅を広げる
        step = if t > 25.0 { 0.8 } else { 0.25 };
        t += step;
    }
    None
}

// ---- 見た目 ----

#[derive(Component)]
struct Body {
    index: usize,
    shoes: [Vec<Entity>; 2],
    /// 最後に描いた姿勢。同じなら触らない
    seen: Option<(Pose, Joints)>,
}
/// 重機の灯り。
#[derive(Component)]
pub struct Lamp {
    pub machine: usize,
}

pub struct MachinesPlugin;
impl Plugin for MachinesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Machines>()
            .add_systems(Update, (build_bodies, lamps))
            .add_systems(PostUpdate, pose_bodies.before(TransformSystems::Propagate));
    }
}

/// 履帯の板の間隔（m）。
pub const SHOE: f32 = 0.172;

fn loop_len(t: [f32; 3]) -> f32 {
    4.0 * t[1] + TAU * t[2]
}
/// 履帯に沿った距離 → 前後と上下の位置、向き。
fn loop_at(t: [f32; 3], s: f32) -> (Vec2, f32) {
    let [_, h, r] = t;
    let s = s.rem_euclid(loop_len(t));
    let arc = PI * r;
    if s < 2.0 * h {
        (Vec2::new(-h + s, 0.0), PI) // 下側：地面に付いて後ろから前へ数える
    } else if s < 2.0 * h + arc {
        let a = (s - 2.0 * h) / r;
        (Vec2::new(h + a.sin() * r, r - a.cos() * r), PI + a)
    } else if s < 4.0 * h + arc {
        (Vec2::new(h - (s - 2.0 * h - arc), 2.0 * r), 0.0)
    } else {
        let a = (s - 4.0 * h - arc) / r;
        (Vec2::new(-h - a.sin() * r, r + a.cos() * r), a)
    }
}

fn build_bodies(mut commands: Commands, models: Option<Res<Models>>, machines: Res<Machines>, have: Query<&Body>) {
    let Some(models) = models else { return };
    let n = have.iter().count();
    let (shoe, shoe_mat) = models.mesh("track_shoe");
    for (i, m) in machines.0.iter().enumerate().skip(n) {
        let e = models.spawn(&mut commands, m.kind.model(), m.pose.at());
        // 履帯のないものには、板を付けない
        let count = if matches!(m.kind, Kind::Roller | Kind::Truck) { 0 } else { (loop_len(m.track) / SHOE).round() as usize };
        let width = [0.52, 0.55, 0.56, 0.36, 0.4, 0.0, 0.0][m.kind as usize];
        let shoes = [0, 1].map(|_| {
            (0..count)
                .map(|_| {
                    commands
                        .spawn((
                            Mesh3d(shoe.clone()),
                            MeshMaterial3d(shoe_mat.clone()),
                            Transform::from_scale(Vec3::new(width, 1.0, 1.0)),
                            ChildOf(e),
                        ))
                        .id()
                })
                .collect()
        });
        commands.entity(e).insert(Body { index: i, shoes, seen: None });
        for name in models.names(m.kind.model()).filter(|n| n.starts_with("lamp_")).map(str::to_string).collect::<Vec<_>>() {
            let aim = models.aim(m.kind.model(), &name);
            commands.queue(move |w: &mut World| {
                let Some(part) = w.get::<Parts>(e).and_then(|p| p.0.get(&name).copied()) else { return };
                let first = name == "lamp_0";
                let mut l = w.spawn((
                    SpotLight {
                        intensity: 260_000.0,
                        color: Color::srgb(1.0, 0.95, 0.86),
                        range: 60.0,
                        radius: 0.09,
                        inner_angle: 0.35,
                        outer_angle: 0.95,
                        shadow_maps_enabled: false,
                        shadow_depth_bias: 0.05,
                        shadow_normal_bias: 5.0,
                        shadow_map_near_z: 0.6,
                        ..default()
                    },
                    Transform::default().looking_to(aim + Vec3::Y * -0.08, Vec3::Y),
                    Lamp { machine: i },
                    ChildOf(part),
                ));
                if first {
                    l.insert((VolumetricLight, crate::site::Beam(0)));
                }
            });
        }
    }
}

fn lamps(machines: Res<Machines>, mut lights: Query<(&Lamp, &mut Visibility)>) {
    for (l, mut v) in &mut lights {
        let on = machines.0.get(l.machine).is_some_and(|m| m.driver.is_some() && m.lights);
        v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
}

fn pose_bodies(
    machines: Res<Machines>,
    models: Option<Res<Models>>,
    fixed: Res<Time<Fixed>>,
    mut bodies: Query<(Entity, &mut Body, &Parts)>,
    mut at: Query<&mut Transform>,
) {
    let Some(models) = models else { return };
    let t = fixed.overstep_fraction();
    for (root, mut b, parts) in &mut bodies {
        let Some(m) = machines.0.get(b.index) else { continue };
        let (pose, j) = m.seen(t);
        if b.seen.replace((pose, j)) == Some((pose, j)) {
            continue;
        }
        if let Ok(mut r) = at.get_mut(root) {
            r.set_if_neq(pose.at());
        }
        let model = m.kind.model();
        let mut rot: BTreeMap<&str, Quat> = BTreeMap::new();
        let mut slip: Option<(&str, Vec3)> = None;
        let x = Quat::from_rotation_x;
        let y = Quat::from_rotation_y;
        match m.kind {
            Kind::Digger => {
                rot.insert("turret", y(j.a[0]));
                rot.insert("boom", x(j.a[1]));
                rot.insert("cutter", x(-j.spin));
                rot.insert("gather_L", y((j.spin * 0.5).sin() * 0.5));
                rot.insert("gather_R", y((j.spin * 0.5 + 1.6).sin() * 0.5));
            }
            Kind::Shovel => {
                rot.insert("turret", y(j.a[0]));
                rot.insert("boom", x(j.a[1]));
                rot.insert("stick", x(j.a[2]));
                rot.insert("bucket", x(j.a[3]));
            }
            Kind::Dozer => {
                rot.insert("arm", x(j.a[1]));
                rot.insert("blade", x(-j.a[1] * 0.4));
            }
            Kind::Paver => {
                rot.insert("screed", x(j.a[1]));
                let w = 0.1 + (j.spin * 0.13).sin().max(0.0) * 0.35;
                rot.insert("wing_L", Quat::from_rotation_z(-w));
                rot.insert("wing_R", Quat::from_rotation_z(w));
            }
            Kind::Lift => {
                rot.insert("turret", y(j.a[0]));
                rot.insert("boom", x(j.a[1]));
                rot.insert("basket", x(-j.a[1]));
                slip = Some(("tele", Vec3::NEG_Z * j.a[2]));
            }
            Kind::Roller => {
                let q = x(-j.track[0].midpoint(j.track[1]) / m.track[2]);
                rot.insert("drum_F", q);
                rot.insert("drum_B", q);
            }
            Kind::Truck => {
                let q = x(-j.track[0] / m.track[2]);
                for n in ["wheel_0L", "wheel_0R"] {
                    rot.insert(n, y(j.a[0]) * q);
                }
                for n in ["wheel_1L", "wheel_1R"] {
                    rot.insert(n, q);
                }
                rot.insert("handle", Quat::from_axis_angle(Vec3::new(0.0, 0.69, 0.72).normalize(), j.a[0] * 7.0));
            }
        }
        for (name, q) in &rot {
            if let Some(mut p) = parts.0.get(*name).and_then(|e| at.get_mut(*e).ok()) {
                p.rotation = *q;
            }
        }
        if let Some((n, to)) = slip
            && let Some(mut p) = parts.0.get(n).and_then(|e| at.get_mut(*e).ok())
        {
            p.translation = to;
        }
        // 油圧の筒と棒を、互いに向き合わせる
        let world = |part: &str| -> Transform {
            let mut chain = models.chain(model, part);
            chain.reverse();
            chain.into_iter().fold(Transform::default(), |acc, (n, mut l)| {
                if let Some(q) = rot.get(n) {
                    l.rotation = *q;
                }
                acc * l
            })
        };
        for a in parts.0.keys().filter(|n| n.starts_with("cylA_")) {
            let bname = a.replace("cylA_", "cylB_");
            let (pa, pb) = (world(a), world(&bname));
            for (n, me, other) in [(a.as_str(), pa, pb), (bname.as_str(), pb, pa)] {
                let base = me.rotation * at_rot(&rot, n).inverse();
                let d = base.inverse() * (other.translation - me.translation);
                if let Some(mut p) = parts.0.get(n).and_then(|e| at.get_mut(*e).ok()) {
                    p.rotation = Transform::default().looking_to(d, Vec3::X).rotation;
                }
            }
        }
        for (side, shoes) in b.shoes.iter().enumerate() {
            let sx = if side == 0 { -1.0 } else { 1.0 } * m.track[0] / 2.0;
            let gap = loop_len(m.track) / shoes.len() as f32;
            for (k, e) in shoes.iter().enumerate() {
                // 下側の板は地面に止まり、車体が前へ進む
                let (p, a) = loop_at(m.track, k as f32 * gap - j.track[side].rem_euclid(loop_len(m.track)));
                if let Ok(mut q) = at.get_mut(*e) {
                    q.translation = Vec3::new(sx, p.y + 0.02, -p.x);
                    q.rotation = x(a);
                }
            }
        }
    }
}

fn at_rot(rot: &BTreeMap<&str, Quat>, n: &str) -> Quat {
    rot.get(n).copied().unwrap_or(Quat::IDENTITY)
}

/// 場所 `k` の置き場に、全部を並べる。
pub fn park(sim: &Sim, k: usize) -> Machines {
    let place = &sim.feat.places[k];
    let y = crate::sim::feature_point(place.yard);
    // 乗ってすぐ前へ出られるよう、ほかの重機の正面には置かない
    let list: [(Kind, f32, f32); KINDS - 1] = if place.kind.cliff() {
        [(Kind::Digger, -1.8, -3.5), (Kind::Shovel, -8.2, 1.0), (Kind::Dozer, 1.9, 3.0), (Kind::Paver, -5.0, 6.0), (Kind::Lift, 5.2, -2.5), (Kind::Roller, 8.0, 3.0)]
    } else {
        [(Kind::Digger, 1.0, 0.0), (Kind::Shovel, -7.0, 10.0), (Kind::Dozer, -7.0, -7.5), (Kind::Paver, -1.0, -12.5), (Kind::Lift, -2.0, 13.8), (Kind::Roller, 2.0, 5.5)]
    };
    let yaw = if place.kind.cliff() { 0.0 } else { -FRAC_PI_2 };
    let mut all: Vec<Machine> = list
        .map(|(k, x, z)| {
            let p = Vec3::new(y.x + x, 0.0, y.z + z);
            Machine::new(k, p.with_y(sim.surface(p.x, p.z)), yaw)
        })
        .into();
    // 軽トラは、もとからある道の端に、工事の起点を向けて止める
    let (a, b) = (crate::sim::feature_point(place.line[0]), crate::sim::feature_point(place.line[1]));
    // 起点に近すぎると、そこに置いた道具や、出入りする重機のじゃまになる
    let road = sim.feat.roads.iter().flat_map(|r| r.points.windows(2)).flat_map(|w| {
        let (p, q) = (crate::sim::feature_point(w[0]), crate::sim::feature_point(w[1]));
        (0..8).map(move |k| p.lerp(q, k as f32 / 8.0))
    });
    let road = road.filter(|p| p.with_y(0.0).distance(a.with_y(0.0)) > 9.0);
    let back = (a - b).with_y(0.0).normalize_or(Vec3::NEG_X);
    let want = a + back * 11.0;
    let p = road.min_by(|p, q| p.distance_squared(want).total_cmp(&q.distance_squared(want))).unwrap_or(want);
    let d = (p - a).with_y(0.0).normalize_or(back);
    let p = p + d.cross(Vec3::Y) * 1.1;
    all.push(Machine::new(Kind::Truck, p.with_y(sim.surface(p.x, p.z)), f32::atan2(d.x, d.z)));
    Machines(all)
}

/// いろいろな場所と向きに重機を置き、前後左右のどの操作でも動けない姿勢を集める。返すのは、試した数と動けない姿勢。
#[cfg(test)]
pub fn stuck_poses(sim: &mut Sim, near: Vec3, step: f32) -> (usize, Vec<(Kind, Vec3, f32)>) {
    let (mut n, mut all) = (0, vec![]);
    let gos = [Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), Vec2::Y, Vec2::NEG_Y];
    for kind in [Kind::Digger, Kind::Shovel, Kind::Dozer, Kind::Paver, Kind::Lift, Kind::Roller] {
        for k in 0..13 * 13 * 12 {
            let (ix, iz, iy) = (k % 13 - 6, k / 13 % 13 - 6, k / 169);
            let at = near + Vec3::new(ix as f32, 0.0, iz as f32) * step;
            let mut m = Machine::new(kind, at.with_y(sim.surface(at.x, at.z)), iy as f32 * std::f32::consts::TAU / 12.0);
            for _ in 0..60 {
                travel(sim, &mut m, &Input::default(), &[], 9);
            }
            if m.blocked(sim, &m.pose) {
                continue; // はじめから埋まっている置き方は数えない
            }
            n += 1;
            let from = m.pose;
            let mut free = false;
            for go in gos {
                (m.pose, m.speed, m.turn, m.fall) = (from, 0.0, 0.0, 0.0);
                for _ in 0..90 {
                    travel(sim, &mut m, &Input { go, ..default() }, &[], 9);
                }
                free |= m.pose.pos.distance(from.pos) > 0.3 || wrap(m.pose.yaw - from.yaw).abs() > 0.2;
            }
            if !free {
                all.push((kind, from.pos, from.yaw));
            }
        }
    }
    (n, all)
}

/// 置き場の `i` 番目の重機をまっすぐ走らせ、前へ進めた距離と、よけて横へそれた距離を返す。
#[cfg(test)]
pub fn drive_off(sim: &mut Sim, k: usize, i: usize) -> (f32, f32) {
    let mut all = park(sim, k).0;
    let spots: Vec<_> = all.iter().map(|m| (m.pose, m.kind)).collect();
    let (from, f) = (all[i].pose.pos, all[i].forward());
    for _ in 0..60 * 4 {
        travel(sim, &mut all[i], &Input { go: Vec2::Y, ..default() }, &spots, i);
    }
    let d = all[i].pose.pos - from;
    (d.dot(f), d.dot(f.cross(Vec3::Y)).abs())
}

/// `from` から `to` まで走らせる。5秒進めなくなったら、その場所と理由を返す。
#[cfg(test)]
pub fn run_through(sim: &mut Sim, kind: Kind, from: Vec3, to: Vec3) -> Result<(), String> {
    let d = (to - from).with_y(0.0);
    let mut m = Machine::new(kind, from.with_y(sim.ground(from + Vec3::Y)), f32::atan2(-d.x, -d.z));
    m.driver = Some(0);
    let (mut best, mut still) = (f32::MAX, 0);
    loop {
        let d = (to - m.pose.pos).with_y(0.0);
        if d.length() < 2.0 {
            return Ok(());
        }
        let turn = wrap(f32::atan2(-d.x, -d.z) - m.pose.yaw);
        let go = Vec2::new((-turn * 2.5).clamp(-1.0, 1.0), if turn.abs() > 0.5 { 0.0 } else { 1.0 });
        travel(sim, &mut m, &Input { go, ..default() }, &[], 9);
        sim.step();
        still += 1;
        if d.length() < best - 0.5 {
            (best, still) = (d.length(), 0);
        }
        if still > 300 {
            return Err(m.why(sim));
        }
    }
}

/// 坑内で、前後に動きながら左右へ切り返す。足元から大きく持ち上がるか、車体の真ん中が岩に入ったら理由を返す。
#[cfg(test)]
pub fn rampage(sim: &mut Sim, kind: Kind, at: Vec3, yaw: f32, seed: u32) -> Result<(), String> {
    let floor = at.y;
    let mut m = Machine::new(kind, at, yaw);
    m.driver = Some(0);
    for t in 0..420u32 {
        let k = (t / 70).wrapping_mul(2654435761).wrapping_add(seed.wrapping_mul(40503)) >> 7;
        let input = Input { go: Vec2::new([-1.0, 1.0, 0.0][k as usize % 3], [1.0, -1.0, 1.0, -1.0, 0.0][(k / 3) as usize % 5]), ..default() };
        if kind == Kind::Truck { truck(sim, &mut m, &input, &[], 9) } else { travel(sim, &mut m, &input, &[], 9) }
        let p = m.pose.pos;
        if p.y > floor + 2.0 {
            return Err(format!("{t} 刻みで {:.1}m 持ち上がった", p.y - floor));
        }
        if t > 200 && sim.world.solid(to_g(p + Vec3::Y * 1.2)) {
            return Err(format!("{t} 刻みで車体の真ん中が岩の中（床から {:+.1}m）", p.y - floor));
        }
    }
    Ok(())
}

/// 北（-Z）を向いて置き、4秒まっすぐ走らせる。動いた距離と、大岩とのいちばん狭いすき間（重なると負）を返す。
#[cfg(test)]
pub fn roll(sim: &mut Sim, kind: Kind, at: Vec3, go: f32) -> (f32, f32) {
    let mut m = Machine::new(kind, at, 0.0);
    m.driver = Some(0);
    let input = Input { go: Vec2::Y * go, ..default() };
    let mut gap = f32::MAX;
    for _ in 0..240 {
        if kind == Kind::Truck { truck(sim, &mut m, &input, &[], 9) } else { travel(sim, &mut m, &input, &[], 9) }
        gap = sim.rocks.iter().map(|(c, r)| rock_gap(kind, &m.pose, *c, *r)).fold(gap, f32::min);
    }
    (m.pose.pos.distance(at), gap)
}
