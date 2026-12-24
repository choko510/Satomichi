//! 工事現場の小物。事務所、足場、看板、バリケードなど。
//! 遊ぶ人が、選んで置く、つかんで動かす、消すことができる。地形には影響しない。
//! 足元の土が動いたら、一緒に下がったり傾いたりする。
//! 上から見る視点では、画面のどこにでも置ける。柵やコーンは、端につなげたり、線に沿って並べたりできる。

use crate::machines::{Machines, wrap};
use crate::mission::{Mission, Stage};
use crate::player::{Notice, Player, Players, Tool};
use crate::props::Models;
use crate::sim::{Sim, Solid, feature_point};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI};

/// ぶつかり方。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Touch {
    /// 上を通れる
    Pass,
    /// 人は止まる。車や重機に当たると、倒れて押される
    Light,
    /// 人も車も止まる
    Heavy,
}
use Touch::*;

/// 傾いた地面への置き方。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Foot {
    /// 地面にぴったり沿う
    Lay,
    /// 横に長いもの。長さの向きだけ傾き、立てた面はまっすぐ立つ
    Rail,
    /// 建物。水平のまま、低い側に合わせて置く
    Level,
}
use Foot::*;

/// 小物の種類。
pub struct Kind {
    /// モデルの名前。保存にも使う
    pub model: &'static str,
    pub label: &'static str,
    /// つかむときと、ぶつかる判定に使う大きさの半分
    pub half: [f32; 3],
    pub touch: Touch,
    pub foot: Foot,
    /// 並べるときの間隔（m）。`joint` なら、これが1つの長さで、端と端がつながる
    pub gap: f32,
    pub joint: bool,
}
const fn kind(model: &'static str, label: &'static str, half: [f32; 3], touch: Touch, foot: Foot, gap: f32, joint: bool) -> Kind {
    Kind { model, label, half, touch, foot, gap, joint }
}

/// 選べる小物。ホイールで選ぶ順。
pub const KINDS: [Kind; 30] = [
    kind("cone", "カラーコーン", [0.2, 0.37, 0.2], Light, Lay, 2.0, false),
    kind("barricade", "バリケード", [0.6, 0.41, 0.27], Light, Rail, 1.24, true),
    kind("pipe_guard", "単管バリケード", [0.9, 0.42, 0.28], Light, Rail, 1.84, true),
    kind("drum_guard", "クッションドラム", [0.31, 0.43, 0.31], Light, Lay, 1.5, false),
    kind("animal", "タヌキのバリケード", [0.25, 0.47, 0.27], Light, Rail, 1.6, false),
    kind("barpipe", "バリケードの単管", [0.8, 0.3, 0.1], Light, Rail, 1.6, true),
    kind("conebar", "コーンバー", [0.99, 0.36, 0.12], Light, Rail, 1.86, true),
    kind("fence_safety", "安全フェンス", [0.96, 0.9, 0.3], Light, Rail, 1.84, true),
    kind("wall_panel", "仮囲い", [1.5, 1.5, 0.12], Heavy, Rail, 3.0, true),
    kind("gate", "ゲート", [2.26, 0.8, 0.1], Light, Rail, 4.5, true),
    kind("sign_work", "お知らせの看板", [0.55, 0.87, 0.25], Light, Rail, 4.0, false),
    kind("sign_keepout", "立入禁止の看板", [0.29, 0.8, 0.28], Light, Rail, 4.0, false),
    kind("sign_vehicle", "工事用車両出入口の看板", [0.29, 0.8, 0.28], Light, Rail, 4.0, false),
    kind("sign_slow", "徐行の看板", [0.29, 0.8, 0.28], Light, Rail, 4.0, false),
    kind("arrow_red", "矢印板（赤）", [0.4, 0.24, 0.24], Light, Rail, 2.0, false),
    kind("arrow_yellow", "矢印板（黄）", [0.4, 0.24, 0.24], Light, Rail, 2.0, false),
    kind("sign_stop", "通行止めの看板", [0.35, 0.85, 0.15], Light, Rail, 3.0, false),
    kind("sign_arrow", "矢印の看板", [0.4, 0.62, 0.25], Light, Rail, 3.0, false),
    kind("sign_permit", "許可票", [0.52, 0.88, 0.15], Light, Rail, 3.0, false),
    kind("office", "現場事務所", [2.7, 1.5, 1.4], Heavy, Level, 5.6, false),
    kind("toilet", "仮設トイレ", [0.45, 1.2, 0.55], Heavy, Level, 1.2, false),
    kind("scaffold", "足場", [2.8, 3.0, 0.55], Heavy, Level, 5.4, true),
    kind("tank", "水タンク", [0.55, 0.6, 0.55], Heavy, Lay, 1.6, false),
    kind("generator", "発電機", [0.75, 0.55, 0.36], Heavy, Lay, 2.0, false),
    kind("hbeams", "H形鋼の山", [0.9, 0.5, 2.5], Heavy, Lay, 2.4, false),
    kind("pipes", "鋼管の束", [0.5, 0.22, 2.05], Heavy, Lay, 1.5, false),
    kind("bags", "土のう", [1.27, 0.25, 0.41], Heavy, Lay, 2.4, true),
    kind("bigbag", "大型土のう", [0.57, 0.63, 0.57], Heavy, Lay, 1.2, false),
    kind("tools", "道具置き", [0.65, 0.54, 0.3], Light, Rail, 2.0, false),
    kind("plate_road", PLATE, [0.76, 0.05, 3.0], Pass, Lay, 1.54, true),
];
/// 選んでは置けないが、はじめから置いてあるもの
const OTHERS: [Kind; 1] = [kind("bucket_lamp", "回転灯", [0.12, 0.13, 0.12], Pass, Lay, 1.0, false)];
/// 地面と同じように扱うので、敷鉄板を選んでいるときだけつかめる。ほかの小物は上に置ける
const PLATE: &str = "敷鉄板";

/// 2つを組にして並べるもの：呼び名、立てるもの、あいだに渡すもの、間隔（m）。上から見る視点で、線を引いて置く。
pub const PAIRS: [(&str, &str, &str, f32); 2] = [("コーンとバーの列", "cone", "conebar", 1.86), ("タヌキと単管の列", "animal", "barpipe", 1.6)];

fn number(model: &str) -> usize {
    KINDS.iter().position(|k| k.model == model).unwrap_or(0)
}
fn kind_of(model: &str) -> &'static Kind {
    KINDS.iter().chain(&OTHERS).find(|k| k.model == model).unwrap_or(&KINDS[0])
}
/// 選べるものの呼び名。[`KINDS`] の後ろに [`PAIRS`] が続く。
pub fn label(pick: usize) -> &'static str {
    KINDS.get(pick).map_or_else(|| PAIRS[(pick - KINDS.len()).min(PAIRS.len() - 1)].0, |k| k.label)
}
pub const CHOICES: usize = KINDS.len() + PAIRS.len();

/// 置ける数。描く負担に上限を付ける
pub const MAX: usize = 400;
/// 手が届く距離（m）
pub const REACH: f32 = 14.0;
/// 上から見る視点で、置ける距離（m）
const SKY_REACH: f32 = 420.0;
/// 一度に引ける線の長さ（m）
const LINE: f32 = 160.0;

/// 開通したら片づけるもの
const UNTIL_OPEN: u8 = 1;
/// 土が動いたら無くなるもの（敷鉄板）
const FLAT: u8 = 2;

/// 置いてある小物1つ。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Thing {
    pub model: String,
    pub pos: Vec3,
    pub yaw: f32,
    /// 人が手を付けたものは 0 になり、ひとりでに片づくことがない
    flag: u8,
    /// 車に倒された向き
    #[serde(default)]
    down: Option<f32>,
}
impl Thing {
    pub fn kind(&self) -> &'static Kind {
        kind_of(&self.model)
    }
    /// 今の地面に合わせた、位置と傾き。
    fn stand(&self, sim: &Sim) -> Transform {
        let k = self.kind();
        let Some(d) = self.down else { return stand(sim, k, self.pos, self.yaw) };
        // 倒れたもの：倒れた側の面が、地面に付く
        let mut t = stand(sim, &Kind { foot: Lay, half: [0.4, k.half[1], 0.4], ..*k }, self.pos, 0.0);
        let to = Quat::from_rotation_y(d) * Vec3::Z;
        let turn = Quat::from_rotation_y(self.yaw);
        let side = (to.dot(turn * Vec3::X) * k.half[0]).abs() + (to.dot(turn * Vec3::Z) * k.half[2]).abs();
        t.translation += t.rotation * Vec3::Y * side * 0.9;
        t.rotation *= Quat::from_axis_angle(Vec3::Y.cross(to), FRAC_PI_2 + 0.1) * turn;
        t
    }
    pub fn solid(&self, sim: &Sim) -> Solid {
        let t = self.stand(sim);
        let k = self.kind();
        match self.down {
            None => solid_at(k, t.translation, self.yaw),
            Some(d) => {
                let r = k.half[0].min(k.half[2]).max(0.15);
                Solid { at: t.translation + Quat::from_rotation_y(d) * Vec3::Z * k.half[1], yaw: d, half: Vec3::new(k.half[0], r, k.half[1]) }
            }
        }
    }
}
fn solid_at(k: &Kind, at: Vec3, yaw: f32) -> Solid {
    Solid { at: at + Vec3::Y * k.half[1], yaw, half: Vec3::from_array(k.half) }
}

/// 地面に合わせた、小物の位置と傾き。足の下の高さを調べ、どの足も浮かないように決める。
pub fn stand(sim: &Sim, k: &Kind, at: Vec3, yaw: f32) -> Transform {
    let turn = Quat::from_rotation_y(yaw);
    let (x, z) = (turn * Vec3::X, turn * Vec3::Z);
    let (hx, hz) = (k.half[0].max(0.18), k.half[2].max(0.18));
    let spots: [(f32, f32); 15] = std::array::from_fn(|i| ((i % 5) as f32 * 0.5 - 1.0, (i / 5) as f32 - 1.0)).map(|(u, v): (f32, f32)| (u * hx, v * hz));
    let h = spots.map(|(u, v)| {
        let q = at + x * u + z * v;
        sim.surface(q.x, q.z)
    });
    // 高さの並びに、いちばん合う平らな面
    let mean = h.iter().sum::<f32>() / 15.0;
    let slope = |f: fn(&(f32, f32)) -> f32| spots.iter().zip(&h).map(|(s, h)| f(s) * h).sum::<f32>() / spots.iter().map(|s| f(s) * f(s)).sum::<f32>();
    const STEEP: f32 = 0.9;
    let sx = if k.foot == Level { 0.0 } else { slope(|s| s.0).clamp(-STEEP, STEEP) };
    let sz = if k.foot == Lay { slope(|s| s.1).clamp(-STEEP, STEEP) } else { 0.0 };
    // 面より低い所があれば、その分だけ下げる。でこぼこに埋まりすぎないよう、上限を付ける
    let low = spots.iter().zip(&h).map(|((u, v), h)| h - (sx * u + sz * v)).fold(f32::MAX, f32::min);
    let most = match k.foot {
        // 背の高い物は少し埋めてよい。薄い鉄板は、埋めると見えなくなる
        Lay => (k.half[1] * 0.7).clamp(0.12, 0.5),
        Rail => 0.35,
        Level => 1.2,
    };
    let up = (Vec3::Y - x * sx - z * sz).normalize();
    Transform::from_translation(at.with_y(low.max(mean - most))).with_rotation(Quat::from_rotation_arc(Vec3::Y, up) * turn)
}

/// 置いてある小物の一覧。番号は使い回さない。
#[derive(Resource, Clone, Default)]
pub struct Yard {
    pub things: BTreeMap<u32, Thing>,
    /// 変わるたびに増える
    pub rev: u32,
}
impl Yard {
    pub fn new(sim: &Sim) -> Self {
        Self { things: layout(sim).into_iter().enumerate().map(|(i, t)| (i as u32, t)).collect(), rev: 0 }
    }
    pub fn swap(&mut self, things: BTreeMap<u32, Thing>) {
        self.things = things;
        self.rev += 1;
    }
    fn add(&mut self, w: Want) -> u32 {
        let k = self.things.last_key_value().map_or(0, |(k, _)| k + 1);
        self.put(k, w);
        k
    }
    fn put(&mut self, k: u32, w: Want) {
        self.things.insert(k, Thing { model: KINDS[w.kind].model.into(), pos: w.pos, yaw: w.yaw, flag: 0, down: None });
        self.rev += 1;
    }
}

/// これから置く1つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Want {
    /// [`KINDS`] の番号
    pub kind: usize,
    pub pos: Vec3,
    pub yaw: f32,
}

/// 人が小物の道具で今していること。
#[derive(Clone, Debug, Default)]
pub struct Hand {
    /// 選んでいる種類（[`KINDS`]、その後ろに [`PAIRS`] の番号）
    pub pick: usize,
    /// 見ている向きに対する、小物の向き。上から見る視点では、地図の上での向き
    pub turn: f32,
    /// 線で並べるときの向き。線に対して 90 度ずつ
    pub side: u8,
    /// つかんでいる小物
    pub held: Option<u32>,
    /// 指している小物
    pub point: Option<u32>,
    /// 置く場所と向き
    pub spot: Option<(Vec3, f32)>,
    /// 置けない理由
    pub snag: Option<&'static str>,
    /// 線で並べるか、道に沿わせるか
    pub line: bool,
    pub along: bool,
    /// 線の始まり。前に置いたものの続きなら、そこにはもう置かない
    pub from: Option<(Vec3, bool)>,
    /// 並べる間隔（m）。0 なら、種類ごとの決まった間隔
    pub gap: f32,
    /// 端に吸い付いたか
    pub snapped: bool,
    /// 置いたらこうなる、という見本
    pub plan: Vec<Want>,
    /// 直前に置いたもの。取り消すときに使う
    pub last: Vec<u32>,
}
impl Hand {
    /// していることをやめる。選んだ種類や並べ方は残す。
    pub fn rest(&self) -> Self {
        Self { pick: self.pick, side: self.side, line: self.line, along: self.along, gap: self.gap, last: self.last.clone(), ..default() }
    }
    pub fn pair(&self) -> Option<&'static (&'static str, &'static str, &'static str, f32)> {
        self.pick.checked_sub(KINDS.len()).and_then(|k| PAIRS.get(k))
    }
    /// 今の間隔（m）と、変えられるか。
    pub fn spacing(&self) -> (f32, bool) {
        match (self.pair(), KINDS.get(self.pick)) {
            (Some(p), _) => (p.3, false),
            (_, Some(k)) if k.joint => (k.gap, false),
            (_, Some(k)) => (if self.gap > 0.0 { self.gap } else { k.gap }, true),
            _ => (2.0, false),
        }
    }
}

/// 視線と箱の、手前の交点までの距離。
fn hit(s: &Solid, from: Vec3, dir: Vec3, least: f32) -> Option<f32> {
    let q = Quat::from_rotation_y(-s.yaw);
    let (o, d) = (q * (from - s.at), q * dir);
    let inv = d.map(|v| if v.abs() < 1e-6 { 1e6 } else { 1.0 / v });
    let half = s.half.max(Vec3::splat(least));
    let (a, b) = ((-half - o) * inv, (half - o) * inv);
    let (near, far) = (a.min(b).max_element(), a.max(b).min_element());
    (near <= far && far > 0.0).then_some(near.max(0.0))
}

/// 長さの向き（x）が `d` を向くときの角度。
fn facing(d: Vec3) -> f32 {
    f32::atan2(-d.z, d.x)
}

/// 端と端をつなげて置く場所。近くの小物の空いた端に吸い付き、そこを軸に、15度ずつ向きを変えられる。
fn join(yard: &Yard, skip: Option<u32>, k: &Kind, aim: Vec3, near: f32) -> Option<(Vec3, f32)> {
    if !k.joint {
        return None;
    }
    let (e, d, yaw) = end(yard, skip, aim, near)?;
    let v = (aim - e).with_y(0.0);
    let base = facing(d);
    let turn = if v.length() < (k.gap * 0.3).max(0.35) { 0.0 } else { (wrap(facing(v) - base) / (PI / 12.0)).round() * (PI / 12.0) };
    // 逆向きに折り返して重ねない
    let to = base + turn.clamp(-PI * 0.67, PI * 0.67);
    // 表と裏は、となりに合わせる
    let face = if wrap(to - yaw).abs() > FRAC_PI_2 { wrap(to + PI) } else { wrap(to) };
    Some((e + Quat::from_rotation_y(to) * Vec3::X * k.gap / 2.0, face))
}

/// `aim` のそばにある、つながる小物の空いた端：位置、外向き、その小物の向き。
fn end(yard: &Yard, skip: Option<u32>, aim: Vec3, near: f32) -> Option<(Vec3, Vec3, f32)> {
    let list: Vec<(&u32, &Thing)> = yard.things.iter().filter(|(k, t)| Some(**k) != skip && t.kind().joint && t.down.is_none() && t.pos.xz().distance(aim.xz()) < near + 4.0).collect();
    let ends = |t: &Thing| [1.0, -1.0].map(|s| (t.pos + Quat::from_rotation_y(t.yaw) * Vec3::X * s * t.kind().gap / 2.0, Quat::from_rotation_y(t.yaw) * Vec3::X * s));
    let mut best = (near, None);
    for (k, t) in &list {
        for (e, d) in ends(t) {
            let taken = list.iter().any(|(j, o)| j != k && ends(o).iter().any(|(q, _)| q.xz().distance(e.xz()) < 0.35));
            let far = e.xz().distance(aim.xz());
            if !taken && far < best.0 {
                best = (far, Some((e, d, t.yaw)));
            }
        }
    }
    best.1
}

/// 道のりを、`step` ずつに区切った点。坂では斜めの長さで測るので、つなげてもすき間があかない。
fn steps(sim: &Sim, path: &dyn Fn(f32) -> Vec3, len: f32, step: f32) -> Vec<Vec3> {
    let on = |p: Vec3| p.with_y(sim.surface(p.x, p.z));
    let mut out = vec![on(path(0.0))];
    let (mut t, fine) = (0.0, 0.04);
    while t < len + step * 0.5 && out.len() < 130 {
        t += fine;
        let q = on(path(t));
        if q.distance(out[out.len() - 1]) >= step {
            out.push(q);
        }
    }
    out
}

/// 2点が同じ道のそばにあれば、その道に沿う道のり（位置を返す関数の元になる点の並び）。
fn along(sim: &Sim, a: Vec3, b: Vec3) -> Option<Vec<Vec3>> {
    let project = |line: &[Vec3], p: Vec3| {
        let (mut s, mut best) = (0.0, (f32::MAX, 0.0, 0.0));
        for w in line.windows(2) {
            let d = (w[1] - w[0]).with_y(0.0);
            let l = d.length().max(1e-3);
            let u = ((p - w[0]).with_y(0.0).dot(d) / (l * l)).clamp(0.0, 1.0);
            let q = (p - (w[0] + d * u)).with_y(0.0);
            if q.length() < best.0 {
                best = (q.length(), s + l * u, q.dot(d.cross(Vec3::Y) / l));
            }
            s += l;
        }
        best
    };
    let at = |line: &[Vec3], s: f32, side: f32| {
        let mut s = s;
        for (i, w) in line.windows(2).enumerate() {
            let d = (w[1] - w[0]).with_y(0.0);
            let l = d.length().max(1e-3);
            if s <= l || i + 2 == line.len() {
                return w[0] + d * (s / l) + d.cross(Vec3::Y) / l * side;
            }
            s -= l;
        }
        line[0]
    };
    let lines = sim.feat.roads.iter().map(|r| r.points.iter().map(|p| feature_point(*p)).collect::<Vec<_>>());
    let (line, p, q) = lines
        .map(|l| {
            let (p, q) = (project(&l, a), project(&l, b));
            (l, p, q)
        })
        .filter(|(l, p, q)| l.len() > 1 && p.0.max(q.0) < 12.0)
        .min_by(|x, y| (x.1.0 + x.2.0).total_cmp(&(y.1.0 + y.2.0)))?;
    let n = ((q.1 - p.1).abs() / 0.5).ceil().max(1.0) as usize;
    Some((0..=n).map(|i| i as f32 / n as f32).map(|t| at(&line, p.1 + (q.1 - p.1) * t, p.2 + (q.2 - p.2) * t)).collect())
}

/// `a` から `b` までの線に並べたもの。続きを引くときの始まりも返す。
fn line(sim: &Sim, h: &Hand, a: Vec3, had: bool, b: Vec3) -> (Vec<Want>, Vec3) {
    let b = a + (b - a).with_y(0.0).clamp_length_max(LINE);
    let track = if h.along { along(sim, a, b) } else { None }.unwrap_or_else(|| vec![a, b]);
    let len: f32 = track.windows(2).map(|w| w[0].xz().distance(w[1].xz())).sum();
    let path = |t: f32| {
        let mut t = t;
        for (i, w) in track.windows(2).enumerate() {
            let d = (w[1] - w[0]).with_y(0.0);
            let l = d.length().max(1e-4);
            if t <= l || i + 2 == track.len() {
                return w[0] + d / l * t;
            }
            t -= l;
        }
        a
    };
    let (step, _) = h.spacing();
    let nodes = steps(sim, &path, len, step);
    // つながるものは、表と裏だけを変えられる
    let mid = |w: &[Vec3], kind: usize| Want { kind, pos: (w[0] + w[1]) / 2.0, yaw: wrap(facing(w[1] - w[0]) + PI * (h.side % 2) as f32) };
    let posts = |kind: usize| {
        let n = nodes.len();
        nodes.iter().enumerate().skip(had as usize).map(move |(i, p)| (i, p, n)).map(move |(i, p, n)| (kind, i, *p, n))
    };
    let post = |(kind, i, p, n): (usize, usize, Vec3, usize)| {
        let d = if n < 2 { b - a } else { nodes[(i + 1).min(n - 1)] - nodes[i.saturating_sub(1)] };
        Want { kind, pos: p, yaw: wrap(facing(d) + FRAC_PI_2 * h.side as f32) }
    };
    let mut out: Vec<Want> = Vec::new();
    match h.pair() {
        Some((_, p, l, _)) => {
            out.extend(posts(number(p)).map(post));
            out.extend(nodes.windows(2).map(|w| mid(w, number(l))));
        }
        None if KINDS[h.pick].joint => out.extend(nodes.windows(2).map(|w| mid(w, h.pick))),
        None => out.extend(posts(h.pick).map(post)),
    }
    (out, nodes[nodes.len() - 1])
}

/// 置けない理由。
fn snag(sim: &Sim, machines: &Machines, feet: &[Vec3], w: &Want) -> Option<&'static str> {
    let k = &KINDS[w.kind];
    let r = Vec2::new(k.half[0], k.half[2]).length();
    let s = solid_at(k, w.pos, w.yaw);
    let edge = sim.world.terrain.size as f32 / 4.0 - 4.0;
    if w.pos.x < 4.0 || w.pos.z < 4.0 || w.pos.x > edge || w.pos.z > edge {
        Some("ここには置けません")
    } else if sim.solids[..sim.houses].iter().any(|o| o.depth(s.at, w.yaw, Vec2::new(k.half[0], k.half[2])).is_some()) {
        Some("建物に重なっています")
    } else if k.touch == Heavy && machines.0.iter().any(|m| m.pose.pos.distance(w.pos) < r + 3.4 && s.depth(m.pose.pos, m.pose.yaw, m.kind.body().xy() + 0.3).is_some()) {
        Some("重機に近すぎます")
    } else if k.touch == Heavy && feet.iter().any(|f| s.hits(*f + Vec3::Y * 0.3, 0.4)) {
        Some("人に近すぎます")
    } else {
        None
    }
}

/// 小物の道具。置く、つかむ、向きを変える、消す。60Hz の刻みで動く。
pub fn handle(mut sim: ResMut<Sim>, mut yard: ResMut<Yard>, machines: Res<Machines>, mut players: ResMut<Players>, m: Option<Res<Mission>>, mut say: MessageWriter<Notice>, mut done: Local<Option<(u32, u32)>>) {
    let feet: Vec<Vec3> = players.0.iter().filter(|p| p.on.is_none()).map(|p| p.pos).collect();
    let taken: Vec<u32> = players.0.iter().filter_map(|p| p.hand.held).collect();
    for p in &mut players.0 {
        let mut i = p.input;
        let sky = p.sky.is_some();
        if let Some(s) = p.sky {
            (i.eye, i.look, i.hit, i.aim, i.pressed) = (s.eye, s.look, s.at.is_some(), s.at.unwrap_or(s.eye), s.tap);
        }
        if (p.tool != Tool::Prop || p.on.is_some()) && !sky {
            // 道具を持ち替えたら、つかんでいたものは元の場所に残る
            if p.hand.held.is_some() || p.hand.spot.is_some() || p.hand.point.is_some() || p.hand.from.is_some() || !p.hand.plan.is_empty() {
                p.hand = p.hand.rest();
            }
            continue;
        }
        let h = &mut p.hand;
        if h.held.is_some_and(|k| !yard.things.contains_key(&k)) {
            h.held = None;
        }
        if !sky {
            // 手で置くときは1つずつ。組で並べるのは、上から見る視点だけ
            h.from = None;
            h.pick = h.pick.min(KINDS.len() - 1);
            if i.wheel != 0.0 && h.held.is_none() {
                h.pick = (h.pick as i32 - i.wheel.signum() as i32).rem_euclid(KINDS.len() as i32) as usize;
            }
        }
        let row = sky && h.held.is_none() && (h.line || h.pair().is_some());
        if !row {
            h.from = None;
        }
        if i.flip {
            if row {
                h.side = (h.side + 1) % 4;
            } else {
                h.turn = wrap(h.turn + FRAC_PI_2);
            }
        }
        if i.turn != 0.0 {
            match h.spacing() {
                (gap, true) if row => h.gap = (gap + i.turn * 2.0 / 60.0).clamp(0.6, 12.0),
                _ => h.turn = wrap(h.turn + i.turn * 1.6 / 60.0),
            }
        }
        let reach = if sky { SKY_REACH } else { REACH };
        let ground = if i.hit { i.eye.distance(i.aim) } else { f32::MAX };
        // 遠くから見下ろすときほど、大まかに指せるようにする
        let ease = if sky { (ground * 0.014).clamp(0.14, 0.9) } else { 0.14 };
        h.point = None;
        if h.held.is_none() && h.from.is_none() {
            let mut best = ground.min(reach) + 0.3 + ease * 2.0;
            let plate = KINDS.get(h.pick).is_some_and(|k| k.label == PLATE);
            for (k, t) in yard.things.iter().filter(|(k, t)| !taken.contains(k) && (t.kind().label != PLATE || plate) && t.pos.distance(i.eye) < reach + 6.0) {
                if let Some(d) = hit(&t.solid(&sim), i.eye, i.look, ease).filter(|d| *d < best) {
                    (best, h.point) = (d, Some(*k));
                }
            }
        }
        // つかんでいるものは、遠くを見ていても手の届くところに出す
        let at = if ground < reach { Some(i.aim) } else { h.held.filter(|_| !sky).map(|_| p.pos + i.look.with_y(0.0).normalize_or(Vec3::NEG_Z) * 5.0) };
        let at = at.filter(|_| h.point.is_none());
        // 坑内では、山の表面ではなく床に置くことになるので受け付けない
        let deep = at.is_some_and(|q| ground < reach && (i.aim.y - sim.surface(q.x, q.z)).abs() > 1.2);
        let near = (ground.min(reach) * 0.03).clamp(1.3, 3.0);
        h.snapped = false;
        h.plan.clear();
        h.spot = None;
        let mut next = None;
        if let Some(q) = at {
            let q = q.with_y(sim.surface(q.x, q.z));
            if let Some((a, had)) = h.from.filter(|_| row) {
                let (list, end) = line(&sim, h, a, had, q);
                h.plan = list;
                next = Some(end);
                h.spot = Some((q, 0.0));
            } else {
                let kind = h.held.map_or(h.pick, |k| number(&yard.things[&k].model));
                let first = PAIRS.get(kind.wrapping_sub(KINDS.len())).map_or(kind, |p| number(p.1));
                let yaw = if sky { h.turn } else { wrap(p.yaw + h.turn) };
                let fit = join(&yard, h.held, &KINDS[first], q, near);
                h.snapped = fit.is_some();
                let (pos, yaw) = fit.unwrap_or((q, yaw));
                let pos = pos.with_y(sim.surface(pos.x, pos.z));
                h.spot = Some((pos, yaw));
                h.plan.push(Want { kind: first, pos, yaw });
            }
        }
        h.snag = if deep {
            h.plan.clear();
            Some("坑内や壁には置けません")
        } else if h.held.is_none() && at.is_some() && yard.things.len() + h.plan.len() > MAX {
            h.plan.truncate(MAX.saturating_sub(yard.things.len()));
            h.plan.is_empty().then_some("これ以上は置けません")
        } else {
            // 線で並べるときは、置けない所だけを抜かす
            let why = h.plan.iter().find_map(|w| snag(&sim, &machines, &feet, w));
            h.plan.retain(|w| snag(&sim, &machines, &feet, w).is_none());
            why.filter(|_| h.plan.is_empty())
        };
        if i.remove
            && let Some(t) = h.held.or(h.point).and_then(|k| yard.things.remove(&k))
        {
            yard.rev += 1;
            (h.held, h.point) = (None, None);
            say.write(Notice(format!("{}を片づけました", t.kind().label)));
        } else if i.undo {
            let n = h.last.drain(..).filter(|k| yard.things.remove(k).is_some()).count();
            if n > 0 {
                yard.rev += 1;
                (h.held, h.from) = (None, None);
                say.write(Notice(format!("{n}個を取り消しました")));
            }
        } else if i.cancel {
            (h.held, h.from) = (None, None);
        } else if i.pressed {
            if let Some(k) = h.point {
                // 今の向きのまま持ち上げる
                h.held = Some(k);
                h.turn = wrap(yard.things[&k].yaw - if sky { 0.0 } else { p.yaw });
            } else if let Some(why) = h.snag {
                say.write(Notice(why.into()));
            } else if row && h.from.is_none() {
                // 線の始まり。つながる小物の端や、前の列の最後のコーンから続けられる
                if let Some((q, _)) = h.spot {
                    let k = h.plan.first().map(|w| w.kind);
                    let old = k.filter(|k| !KINDS[*k].joint).and_then(|k| {
                        yard.things.values().filter(|t| t.model == KINDS[k].model && t.down.is_none()).map(|t| (t.pos.xz().distance(i.aim.xz()), t.pos)).filter(|t| t.0 < near).min_by(|a, b| a.0.total_cmp(&b.0))
                    });
                    h.from = Some(match (old, k.is_some_and(|k| KINDS[k].joint).then(|| end(&yard, None, i.aim, near)).flatten()) {
                        (Some((_, p)), _) => (p, true),
                        (_, Some((e, _, _))) => (e, true),
                        _ => (if h.snapped { i.aim } else { q }, false),
                    });
                }
            } else if let Some(k) = h.held.take() {
                if let Some(w) = h.plan.first().copied() {
                    yard.put(k, w);
                }
            } else if !h.plan.is_empty() {
                h.last = std::mem::take(&mut h.plan).into_iter().map(|w| yard.add(w)).collect();
                if let Some(end) = next {
                    h.from = Some((end, true));
                }
            }
        }
    }
    let held: Vec<u32> = players.0.iter().filter_map(|p| p.hand.held).collect();
    knock(&mut yard, &machines, &held);
    // 開通したら、工事の囲いは片づく。足元の土が動いた敷鉄板も無くなる
    let open = m.is_some_and(|m| m.jobs[0].stage >= Stage::Bus);
    let n = yard.things.len();
    if yard.things.values().any(|t| t.flag != 0) {
        yard.things.retain(|k, t| {
            let moved = t.flag & FLAT != 0 && !held.contains(k) && (sim.surface(t.pos.x, t.pos.z) - t.pos.y).abs() > 0.06;
            !(moved || open && t.flag & UNTIL_OPEN != 0)
        });
        yard.rev += u32::from(yard.things.len() != n);
    }
    // ぶつかる判定に反映する。足元の土が動いたときのために、ときどき測り直す
    let now = (sim.epoch, yard.rev);
    if *done != Some(now) || sim.world.tick.is_multiple_of(60) {
        *done = Some(now);
        let of = |sim: &Sim, touch: Touch| yard.things.iter().filter(|(k, t)| t.kind().touch == touch && !(held.contains(k) && touch == Light)).map(|(_, t)| t.solid(sim)).collect::<Vec<_>>();
        let (heavy, light) = (of(&sim, Heavy), of(&sim, Light));
        let n = sim.houses;
        sim.solids.truncate(n);
        sim.solids.extend(heavy);
        sim.light = light;
    }
}

/// 走っている車や重機に当たった軽い小物を、倒して押しのける。
fn knock(yard: &mut Yard, machines: &Machines, held: &[u32]) {
    let mut moved = false;
    for m in machines.0.iter().filter(|m| m.pose.pos.distance_squared(m.prev.pos) > 1e-6 || (m.pose.yaw - m.prev.yaw).abs() > 1e-4) {
        let b = m.kind.body();
        let (rot, back) = (Quat::from_rotation_y(m.pose.yaw), Quat::from_rotation_y(-m.pose.yaw));
        for t in yard.things.iter_mut().filter(|(k, _)| !held.contains(k)).map(|(_, t)| t).filter(|t| t.kind().touch == Light && t.pos.distance_squared(m.pose.pos) < 36.0) {
            let k = t.kind();
            if (t.pos.y - m.pose.pos.y).abs() > 1.8 {
                continue;
            }
            let x = Quat::from_rotation_y(t.yaw) * Vec3::X;
            let (long, r) = ((k.half[0] - k.half[2]).max(0.0), k.half[2].min(k.half[0]) * 0.8);
            // 長いものは、3か所で確かめる
            let deep = [0.0, 1.0, -1.0].iter().filter_map(|s| {
                let q = back * (t.pos + x * long * *s - m.pose.pos);
                let (px, pz) = (b.x + r - q.x.abs(), b.y + r - q.z.abs());
                (px > 0.0 && pz > 0.0).then(|| if px < pz { Vec3::X * px.copysign(q.x) } else { Vec3::Z * pz.copysign(q.z) })
            });
            let Some(v) = deep.max_by(|a, b| a.length().total_cmp(&b.length())) else { continue };
            let w = rot * v;
            t.pos += w.clamp_length_max(0.4);
            if t.down.is_none() && w.length() > 1e-4 {
                t.down = Some(f32::atan2(w.x, w.z));
            }
            moved = true;
        }
    }
    yard.rev += u32::from(moved);
}

#[derive(Component)]
struct Item {
    id: u32,
    model: &'static str,
    /// 地面に合わせた置き方と、それを測ったときの位置
    goal: Transform,
    from: (Vec3, f32, bool),
}
/// これから置く小物の見本（プレイヤー番号、並びの番号、モデル）
#[derive(Component)]
struct Ghost(u8, usize, &'static str);

pub struct YardPlugin;
impl Plugin for YardPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (place, follow, ghost).chain().run_if(resource_exists::<Sim>).run_if(resource_exists::<Yard>).run_if(resource_exists::<Models>));
    }
}

/// はじめの並べ方。
fn layout(sim: &Sim) -> Vec<Thing> {
    let mut out = Vec::new();
    // 高さは工事前の地形から決め、読み込んだときも同じに扱う
    let mut put = |name: &str, at: Vec3, yaw: f32, flag: u8| out.push(Thing { model: name.into(), pos: at.with_y(sim.base_height(at.x, at.z)), yaw, flag, down: None });
    let yard = feature_point(sim.feat.places[0].yard);
    let y = |x: f32, z: f32| yard + Vec3::new(x, 0.0, z);
    for (name, x, z, yaw) in [("office", -1.5, 17.0, 0.0), ("toilet", 3.4, 17.2, 0.0), ("scaffold", 11.6, 12.2, FRAC_PI_2), ("hbeams", 6.6, -15.0, FRAC_PI_2), ("tank", 5.2, 17.0, 0.4), ("generator", 8.0, 16.8, PI)] {
        put(name, y(x, z), yaw, 0);
    }
    // 置き場の道具
    put("sign_permit", y(-5.4, 16.2), 0.15, 0);
    put("tools", y(1.6, 15.8), 0.0, 0);
    put("bucket_lamp", y(8.0, 16.0), 0.0, 0);
    put("pipes", y(6.4, -12.8), FRAC_PI_2 + 0.05, 0);
    put("bags", y(10.6, -11.0), 0.8, 0);
    for (x, z) in [(-12.4, -14.6), (-11.2, -14.8), (-12.3, -13.4)] {
        put("bigbag", y(x, z), x, 0);
    }
    // 沢へ落ちるふち。土を押す真ん中は空けておく
    for (z, k) in [(-13.6, 0), (-11.8, 0), (-10.0, 0), (9.4, 1), (11.0, 1), (12.6, 1), (14.2, 1)] {
        let at = y(-12.6, z);
        if k == 0 {
            put("fence_safety", at, FRAC_PI_2, 0);
        } else {
            put("animal", at, FRAC_PI_2, 0);
            if z < 14.0 {
                put("barpipe", at + Vec3::Z * 0.8, FRAC_PI_2, 0);
            }
        }
    }
    // 工事用の入口：本道からの分かれ道
    let branch: Vec<Vec3> = sim.feat.roads[1].points.iter().map(|p| feature_point(*p)).collect();
    let on = |k: usize, side: f32| {
        let d = (branch[k + 1] - branch[k]).with_y(0.0).normalize();
        (branch[k] + d.cross(Vec3::Y) * side, f32::atan2(d.x, d.z))
    };
    for (k, side, name) in [(6, 4.6, "sign_work"), (6, -4.3, "sign_stop"), (7, 5.4, "wall_panel"), (7, -5.4, "wall_panel"), (4, 4.4, "sign_vehicle"), (6, -3.4, "sign_keepout"), (3, -4.0, "sign_slow"), (8, 4.3, "drum_guard"), (8, -1.0, "drum_guard")] {
        let (p, a) = on(k, side);
        put(name, p, a, UNTIL_OPEN);
    }
    let (p, a) = on(7, 1.7);
    put("gate", p, a, UNTIL_OPEN);
    for k in 0..4 {
        let (p, a) = on(9 + k * 2, 3.3);
        put("cone", p, a, UNTIL_OPEN);
        let (q, _) = on(9 + k * 2, -3.3);
        put("cone", q, a, UNTIL_OPEN);
    }
    for (k, side) in [(19, 3.5), (19, -3.5)] {
        let (p, a) = on(k, side);
        put("barricade", p, a, UNTIL_OPEN);
    }
    let (p, a) = on(1, 6.0);
    put("sign_arrow", p, a + 0.3, UNTIL_OPEN);
    for (k, side, name) in [(10, -4.6, "pipe_guard"), (12, -4.6, "pipe_guard")] {
        let (p, a) = on(k, side);
        put(name, p, a + FRAC_PI_2, UNTIL_OPEN);
    }
    // 重機が通る道に敷いた鉄板
    for (x, z) in [(-9.0, 2.0), (-9.0, 3.6), (-2.9, 2.0), (-2.9, 3.6)] {
        put("plate_road", y(x, z), FRAC_PI_2, FLAT);
    }
    // 集落の側の行き止まり
    let goal = feature_point(sim.feat.places[0].goal);
    let v: Vec<Vec3> = sim.feat.roads[2].points.iter().map(|p| feature_point(*p)).collect();
    let d = (v[1] - v[0]).with_y(0.0).normalize();
    let (r, back) = (d.cross(Vec3::Y), f32::atan2(-d.x, -d.z));
    for (s, side, name) in [(5.0, -1.7, "barricade"), (5.0, 0.0, "barricade"), (5.0, 1.7, "barricade"), (4.2, 3.1, "sign_stop"), (4.0, -3.6, "sign_work"), (6.2, -2.3, "cone"), (6.2, 2.3, "cone"), (6.2, 0.0, "cone"), (5.6, -0.85, "arrow_red"), (5.6, 0.85, "arrow_yellow"), (4.4, 4.2, "sign_keepout")] {
        put(name, goal + d * s + r * side, back + PI * f32::from(name == "none"), UNTIL_OPEN);
    }
    // 崖の2か所の置き場。奥の壁ぎわに、小さくまとめる
    for (k, p) in sim.feat.places.iter().enumerate().filter(|(_, p)| p.kind.cliff()) {
        let c = feature_point(p.yard);
        let (w, l) = (p.yard_half[0] as f32 / 1024.0, p.yard_half[1] as f32 / 1024.0);
        let y = |x: f32, z: f32| c + Vec3::new(x, 0.0, z);
        for (name, x, z, yaw) in [("office", w - 3.2, l - 1.8, 0.0), ("toilet", w - 7.2, l - 1.4, 0.0), ("sign_permit", w - 8.6, l - 1.6, 0.1), ("bigbag", -w + 1.0, l - 1.4, 0.3), ("bigbag", -w + 2.3, l - 1.2, 1.1), ("tools", 0.2 - k as f32 * 0.6, l - 1.0, 0.0)] {
            put(name, y(x, z), yaw, 0);
        }
    }
    out
}

/// 一覧に合わせて、モデルを出したり消したりする。
fn place(mut commands: Commands, sim: Res<Sim>, models: Res<Models>, yard: Res<Yard>, old: Query<(Entity, &Item)>, mut made: Local<Option<(u32, u32)>>) {
    let now = (sim.epoch, yard.rev);
    if *made == Some(now) {
        return;
    }
    let fresh = made.is_none_or(|m| m.0 != sim.epoch);
    *made = Some(now);
    let mut have = Vec::new();
    for (e, i) in &old {
        if !fresh && yard.things.get(&i.id).is_some_and(|t| t.kind().model == i.model) {
            have.push(i.id);
        } else {
            commands.entity(e).despawn();
        }
    }
    for (id, t) in yard.things.iter().filter(|(id, _)| !have.contains(id)) {
        let at = t.stand(&sim);
        let e = models.spawn(&mut commands, t.kind().model, at);
        commands.entity(e).insert(Item { id: *id, model: t.kind().model, goal: at, from: (t.pos, t.yaw, t.down.is_some()) });
    }
}

/// 足元の土に合わせる。つかんでいるものは、置く場所へ動かす。
fn follow(sim: Res<Sim>, time: Res<Time>, players: Res<Players>, yard: Res<Yard>, mut items: Query<(&mut Item, &mut Transform)>, mut frame: Local<u32>) {
    let k = 1.0 - (-time.delta_secs() * 10.0).exp();
    *frame = frame.wrapping_add(1);
    for (mut i, mut t) in &mut items {
        let Some(thing) = yard.things.get(&i.id) else { continue };
        let held = players.0.iter().find(|p| p.hand.held == Some(i.id)).and_then(|p| p.hand.spot);
        if let Some((at, yaw)) = held {
            // 持ち上げている間は、少し浮かせる
            let q = 1.0 - (-time.delta_secs() * 18.0).exp();
            let to = stand(&sim, thing.kind(), at, yaw);
            t.translation = t.translation.lerp(to.translation + Vec3::Y * 0.12, q);
            t.rotation = t.rotation.slerp(to.rotation, q);
            i.from.2 = !i.from.2;
            continue;
        }
        // 地面を測るのは、動いたときと、ときどきでよい
        let now = (thing.pos, thing.yaw, thing.down.is_some());
        if i.from != now || (frame.wrapping_add(i.id)).is_multiple_of(12) {
            let goal = thing.stand(&sim);
            i.goal = goal;
            i.from = now;
        }
        let to = i.goal;
        if t.translation.distance(to.translation) > 0.003 || t.rotation.angle_between(to.rotation) > 0.004 {
            t.translation = t.translation.lerp(to.translation, k);
            t.rotation = t.rotation.slerp(to.rotation, k);
        }
    }
}

/// 置く前の見本を、置く場所に出す。
fn ghost(mut commands: Commands, sim: Res<Sim>, models: Res<Models>, time: Res<Time>, players: Res<Players>, mut old: Query<(Entity, &Ghost, &mut Transform)>) {
    let want = |p: &Player| if p.hand.held.is_none() { p.hand.plan.clone() } else { Vec::new() };
    let mut need: BTreeMap<(u8, usize), Want> = players.0.iter().flat_map(|p| want(p).into_iter().enumerate().map(|(i, w)| ((p.id, i), w))).collect();
    let up = Vec3::Y * 0.1;
    for (e, g, mut t) in &mut old {
        match need.get(&(g.0, g.1)).copied() {
            Some(w) if KINDS[w.kind].model == g.2 => {
                let to = stand(&sim, &KINDS[w.kind], w.pos, w.yaw);
                // 並びが変わって遠くへ移るものは、滑らせずにすぐ出す
                let q = if t.translation.distance(to.translation) > 6.0 { 1.0 } else { 1.0 - (-time.delta_secs() * 25.0).exp() };
                t.translation = t.translation.lerp(to.translation + up, q);
                t.rotation = t.rotation.slerp(to.rotation, q);
                need.remove(&(g.0, g.1));
            }
            _ => commands.entity(e).despawn(),
        }
    }
    for ((id, i), w) in need {
        let model = KINDS[w.kind].model;
        let mut at = stand(&sim, &KINDS[w.kind], w.pos, w.yaw);
        at.translation += up;
        let e = models.spawn(&mut commands, model, at);
        commands.entity(e).insert(Ghost(id, i, model));
    }
}
