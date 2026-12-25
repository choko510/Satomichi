//! 道の仕上げの作業：吹き付けの塗り具合、型枠台車、照明、白線。
//!
//! どれも地形の計算には戻さない。進み具合は [`Finish`] に入れ、依頼と一緒に保存する。
//! 60Hz の刻みだけで進むので、画面の速さで結果は変わらない。

use crate::machines::Machines;
use crate::mission::{Mission, Stage};
use crate::player::{Notice, Player, Players, Tool};
use crate::sim::{Sim, len_g, to_g};
use crate::works::{SPAN, SPRING, Sta, WALL};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use sim_core::{BLOCK, CELL, EditKind, METER, METER_G, Shape, Sink, voxel::Key, voxel::surf};
use std::collections::{BTreeMap, BTreeSet};

const DT: f32 = 1.0 / 60.0;
/// 型枠台車の押し手（真ん中から後ろへ、m）と、押す人の立つ所
pub const HANDLE: f32 = SPAN / 2.0 + 0.5;
const STAND: f32 = HANDLE + 0.55;
/// ラインマーカーを押す人から、線の出る口まで
const REACH: f32 = 1.25;
/// 照明の間隔
const LAMP_GAP: f32 = 9.0;
/// 白線の1目盛り（m）。地面のマスと同じ
pub const TICK: f32 = 0.25;
/// これだけできたら、残りは自動で仕上がる
pub const ENOUGH: f32 = 0.9;

/// 手で押すもの。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cart {
    Form,
    Marker,
}

/// 音や粒を出す合図。
#[derive(Message, Clone, Copy, Debug)]
pub struct Cue(pub Sfx, pub Vec3);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    /// 金具がはまる
    Clunk,
    /// 流し込みが天井まで届いた
    Full,
    /// 型枠が外れる
    Pop,
    /// 照明を付けた
    Fit,
    /// 照明が灯った
    Relay,
    /// 杭を打った、留め具を打った
    Drive,
    /// 浮いた石が落ちた
    Drop,
    /// 貫通した。向きは外の側
    Breach(Dir2Bits),
}
/// 水平の向き（1/127 刻み）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Dir2Bits(pub i8, pub i8);
impl Dir2Bits {
    pub fn new(v: Vec3) -> Self {
        let v = v.with_y(0.0).normalize_or(Vec3::X) * 127.0;
        Self(v.x as i8, v.z as i8)
    }
    pub fn dir(self) -> Vec3 {
        Vec3::new(self.0 as f32, 0.0, self.1 as f32).normalize_or(Vec3::X)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Phase {
    /// 押して運ぶ
    #[default]
    Roll,
    /// 面を岩のほうへ張り出す
    Set,
    /// コンクリートを流し込む
    Pour,
    /// 固まるのを待つ
    Cure,
    /// 外せる
    Ready,
}

/// 型枠台車。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Form {
    /// 真ん中の、道の始まりからの距離。0 なら、まだ来ていない
    pub s: f32,
    pub phase: Phase,
    /// 今の段階の進み（0〜1）。[`Phase::Roll`] では、外してからの秒数
    pub t: f32,
    #[serde(skip)]
    pub v: f32,
    #[serde(skip)]
    pub was: f32,
}
impl Form {
    /// 面の張り出し（0 = 縮んでいる、1 = 岩のほうへ張っている）
    pub fn grip(&self) -> f32 {
        let s = |t: f32| crate::cavelight::smooth(0.0, 1.0, t);
        match self.phase {
            Phase::Roll => 1.0 - s(self.t / 0.35),
            Phase::Set => s(self.t),
            _ => 1.0,
        }
    }
    /// 流し込んだ割合
    pub fn fill(&self) -> f32 {
        match self.phase {
            Phase::Pour => self.t,
            Phase::Cure | Phase::Ready => 1.0,
            _ => 0.0,
        }
    }
}

/// 吹き付けの塗り具合。坑内の壁を、少しずつ順に調べる。
#[derive(Clone, Debug, Default)]
pub struct Coat {
    at: Option<Key>,
    raw: u32,
    done: u32,
    found: Vec<Vec3>,
    /// 塗れている割合。まだ1周していなければ `None`
    pub share: Option<f32>,
    /// 塗り残しの場所（まばらに）
    pub spots: Vec<Vec3>,
}

/// 目盛りごとに、塗ったかどうか。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Bits(Vec<u64>);
impl Bits {
    pub fn get(&self, i: usize) -> bool {
        self.0.get(i / 64).is_some_and(|w| w >> (i % 64) & 1 == 1)
    }
    pub fn set(&mut self, i: usize) {
        if self.0.len() <= i / 64 {
            self.0.resize(i / 64 + 1, 0);
        }
        self.0[i / 64] |= 1 << (i % 64);
    }
    pub fn count(&self, n: usize) -> usize {
        (0..n).filter(|i| self.get(*i)).count()
    }
    pub fn last(&self) -> usize {
        (0..self.0.len() * 64).rev().find(|i| self.get(*i)).map_or(0, |i| i + 1)
    }
}

/// 覆工の1区間。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub s0: f32,
    pub s1: f32,
    /// この山の区間の始まり
    pub from: f32,
    /// 口の側か（坑門が付く）
    pub first: bool,
    pub last: bool,
}
impl Block {
    /// 台車を止める所。最後の短い区間では、仕上がった壁に重ねる。
    pub fn stop(&self) -> f32 {
        if self.s1 - self.s0 < SPAN - 0.01 { self.s1 - SPAN / 2.0 } else { (self.s0 + self.s1) / 2.0 }
    }
}

/// 仕上げの進み具合。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Finish {
    /// 舗装した道の中心線。舗装が進むと伸びる。仕上げた所は動かない
    pub road: Vec<Sta>,
    /// 端から端まで舗装できたか
    pub whole: bool,
    /// せまい道。真ん中の線は引かない
    #[serde(default)]
    pub narrow: bool,
    pub form: Form,
    /// 仕上がった覆工の区間の数
    pub blocks: usize,
    pub lamps: BTreeSet<u32>,
    /// 灯った照明の数
    pub lit: f32,
    /// ラインマーカーの位置と向き
    pub marker: Option<(Vec3, f32)>,
    /// 左の端、中央、右の端
    pub lines: [Bits; 3],
    /// 道が変わるたびに増える
    #[serde(skip)]
    pub rev: u32,
    #[serde(skip)]
    pub coat: Coat,
    #[serde(skip)]
    pub marker_was: Option<(Vec3, f32)>,
    /// 線を引いている所（車線の番号、距離）
    #[serde(skip)]
    pub painting: Option<(usize, f32)>,
    /// 引き直す範囲。表示が読む
    #[serde(skip)]
    pub touched: Vec<(f32, f32)>,
}

/// 道の途中の点。
pub fn at(road: &[Sta], s: f32) -> Option<Sta> {
    let (a, b) = (road.first()?, road.last()?);
    if s <= a.s {
        return Some(Sta { p: a.p + a.d * (s - a.s), s, ..*a });
    }
    if s >= b.s {
        return Some(Sta { p: b.p + b.d * (s - b.s), s, ..*b });
    }
    let k = road.partition_point(|q| q.s <= s);
    let (a, b) = (road[k - 1], road[k]);
    let t = (s - a.s) / (b.s - a.s).max(1e-4);
    Some(Sta { p: a.p.lerp(b.p, t), d: a.d.lerp(b.d, t).normalize_or(a.d), half: a.half + (b.half - a.half) * t, s, covered: a.covered, side: a.side })
}

/// いちばん近い所の、距離と横のずれ（右が正）。
pub fn project(road: &[Sta], p: Vec3) -> Option<(f32, f32)> {
    let q = road.iter().min_by(|a, b| a.p.distance_squared(p).total_cmp(&b.p.distance_squared(p)))?;
    let v = p - q.p;
    let s = q.s + v.dot(q.d);
    let q = at(road, s)?;
    Some((s, (p - q.p).dot(q.right())))
}

impl Finish {
    pub fn len(&self) -> f32 {
        self.road.last().map_or(0.0, |s| s.s)
    }
    /// 山の中の区間。(始まり, 終わり, 終わりが決まっているか)
    fn runs(&self) -> Vec<(f32, f32, bool)> {
        let mut out = Vec::new();
        let r = &self.road;
        let mut i = 0;
        while i < r.len() {
            let n = r[i..].iter().take_while(|s| s.covered).count();
            if n >= 8 {
                let end = i + n - 1;
                out.push((r[i].s, r[end].s, self.whole || end + 1 < r.len()));
            }
            i += n.max(1);
        }
        out
    }
    /// 覆工の区間。まだ舗装が足りない所は入らない。
    pub fn blocks(&self) -> Vec<Block> {
        let mut out = Vec::new();
        for (a, b, closed) in self.runs() {
            let n = ((b - a) / SPAN).ceil().max(1.0) as usize;
            for k in 0..n {
                let (s0, s1) = (a + k as f32 * SPAN, (a + (k + 1) as f32 * SPAN).min(b));
                if !closed && (s1 - s0 < SPAN - 0.01 || s1 + 3.0 > b) {
                    break;
                }
                out.push(Block { s0, s1, from: a, first: k == 0, last: closed && k + 1 == n });
            }
        }
        out
    }
    /// 照明を付ける所：距離と、天井のどちら側か。
    pub fn slots(&self, blocks: &[Block]) -> Vec<(f32, f32)> {
        let mut out = Vec::new();
        for run in blocks.chunk_by(|a, b| a.from == b.from) {
            let end = run[run.len() - 1].s1 - 1.5;
            let mut s = run[0].s0 + 4.0;
            let mut side = 1.0;
            while s < end {
                out.push((s, side));
                s += LAMP_GAP;
                side = -side;
            }
        }
        out
    }
    /// 照明の取り付け面の位置と、内向きの法線。
    pub fn slot_at(&self, (s, side): (f32, f32)) -> Option<(Vec3, Vec3, Vec3)> {
        let q = at(&self.road, s)?;
        let a = std::f32::consts::FRAC_PI_2 - side * 0.44;
        let n = q.right() * a.cos() + Vec3::Y * a.sin();
        Some((q.p + Vec3::Y * SPRING + n * (WALL - 0.02), n, q.d))
    }
    /// 線を引く横の位置。左、中央、右。
    pub fn lane(&self, k: usize, s: f32) -> f32 {
        if k == 1 {
            return 0.0;
        }
        // 坑口で線が折れないよう、前後をならす
        let e = (-4..=4).filter_map(|i| at(&self.road, (s + i as f32).clamp(0.0, self.len()))).map(|q| edge(&q)).sum::<f32>() / 9.0;
        if k == 0 { -e } else { e }
    }
    /// 引く線の番号。
    pub fn used(&self) -> &'static [usize] {
        if self.narrow { &[0, 2] } else { &[0, 1, 2] }
    }
    /// 線の目盛りの数。
    pub fn ticks(&self) -> usize {
        (self.len() / TICK) as usize
    }
    pub fn painted(&self) -> f32 {
        let n = self.ticks();
        let used = self.used();
        if n == 0 { 0.0 } else { used.iter().map(|k| self.lines[*k].count(n)).sum::<usize>() as f32 / (n * used.len()) as f32 }
    }
    /// 仕上げた所の終わり。ここまでの道の形は変えない。
    fn locked(&self) -> f32 {
        let b = self.blocks();
        let mut s = b.get(..self.blocks.min(b.len())).and_then(|b| b.last()).map_or(0.0, |b| b.s1 + 0.6);
        if self.form.phase != Phase::Roll {
            s = s.max(self.form.s + SPAN / 2.0 + 0.6);
        }
        s.max(self.lines.iter().map(|l| l.last()).max().unwrap_or(0) as f32 * TICK)
    }
    /// 新しく分かった道の形につなぎ替える。
    pub fn grow(&mut self, new: Vec<Sta>, whole: bool) {
        if new.len() < 6 {
            return;
        }
        let lock = self.locked();
        if lock <= 0.0 || self.road.is_empty() {
            self.road = new;
        } else {
            let mut out: Vec<Sta> = self.road.iter().copied().take_while(|s| s.s <= lock).collect();
            let Some(tip) = out.last().copied() else { return };
            let k = (0..new.len()).min_by(|a, b| new[*a].p.distance_squared(tip.p).total_cmp(&new[*b].p.distance_squared(tip.p))).unwrap_or(0);
            let off = tip.p - new[k].p;
            if off.with_y(0.0).length() > 2.5 {
                return; // 別の道をたどった。仕上げた所を優先する
            }
            let mut last = tip;
            for q in new.iter().skip(k + 1).filter(|q| (q.p - tip.p).dot(tip.d) > 0.4 || q.p.distance(tip.p) > 6.0) {
                // 継ぎ目の横ずれは、少しずつ戻す
                let left = (1.0 - last.p.distance(tip.p) / 8.0).max(0.0);
                let p = q.p + off * left;
                let s = last.s + (p - last.p).with_y(0.0).length();
                last = Sta { p, s, half: q.half + (tip.half - q.half) * left, ..*q };
                out.push(last);
            }
            if out.last().is_some_and(|a| a.s + 1.0 < self.len()) && !whole {
                return; // 前より短い
            }
            self.road = out;
        }
        self.whole = whole;
        self.rev += 1;
    }
    /// 途中まで仕上がった記録を、最後まで仕上がった形にそろえる。
    fn complete(&mut self, did: &BTreeSet<Stage>) {
        let b = self.blocks();
        if did.contains(&Stage::Form) {
            self.blocks = b.len();
        }
        if did.contains(&Stage::Lamp) {
            self.lamps.extend(0..self.slots(&b).len() as u32);
        }
        if did.contains(&Stage::Line) {
            // 塗り残しは、道に沿って自然に埋まっていく
            for l in self.used().iter().copied() {
                if let Some(i) = (0..self.ticks()).find(|i| !self.lines[l].get(*i)) {
                    for j in i..(i + 3).min(self.ticks()) {
                        self.lines[l].set(j);
                    }
                    self.touched.push((i as f32 * TICK, (i + 3) as f32 * TICK));
                }
            }
        }
    }
}

/// 端の線の、中心からの距離。坑内では側溝のふたを避ける。
fn edge(q: &Sta) -> f32 {
    q.half.clamp(1.5, 3.2) - if q.covered { 0.6 } else { 0.22 }
}

/// 押す、流し込む、付ける、引く。
#[allow(clippy::too_many_arguments)]
pub fn work(mut sim: ResMut<Sim>, mut mission: ResMut<Mission>, mut players: ResMut<Players>, machines: Res<Machines>, mut say: MessageWriter<Notice>, mut cue: MessageWriter<Cue>) {
    if sim.paused {
        return;
    }
    let now = mission.now;
    let job = &mut mission.jobs[now];
    let done = job.done.clone();
    let bore = job.kind.bore();
    let f = &mut job.fin;
    let blocks = if bore { f.blocks() } else { vec![] };
    f.form.was = f.form.s;
    f.marker_was = f.marker;
    let has_form = !blocks.is_empty() && !done.contains(&Stage::Form);
    if has_form && f.form.s == 0.0 {
        f.form.s = (blocks[0].s0 - SPAN / 2.0 - 2.2).max(SPAN / 2.0 + 0.5);
        f.form.was = f.form.s;
        f.form.t = 9.0;
    }
    if f.marker.is_none()
        && f.len() > 6.0
        && let Some(q) = at(&f.road, 1.5)
    {
        f.marker = Some((q.p + q.right() * f.lane(0, 1.5), f32::atan2(-q.d.x, -q.d.z)));
        f.marker_was = f.marker;
    }
    // どれに手が届くか。E でつかむ、放す
    let handle = has_form.then(|| at(&f.road, f.form.s - HANDLE)).flatten();
    for p in &mut players.0 {
        p.near_cart = None;
        if p.on.is_some() {
            p.push = None;
            continue;
        }
        if p.push == Some(Cart::Form) && !has_form {
            p.push = None;
        }
        if p.push.is_some() {
            if p.input.board {
                p.push = None;
            }
            continue;
        }
        let near = |q: Vec3, r: f32| (q - p.pos).with_y(0.0).length() < r && (q.y - p.pos.y).abs() < 1.5;
        if handle.is_some_and(|h| near(h.p, 1.9)) {
            p.near_cart = Some(Cart::Form);
        } else if f.marker.is_some_and(|m| near(m.0 - Quat::from_rotation_y(m.1) * Vec3::NEG_Z * 0.7, 1.6)) {
            p.near_cart = Some(Cart::Marker);
        }
        // 重機と並んでいるときは、押す道具のほうを先につかむ
        if p.near_cart.is_some() {
            p.near = None;
        }
        if p.input.board && p.near.is_none() {
            p.push = p.near_cart.take();
            p.input.board = false;
            if let Some(h) = handle.filter(|_| p.push == Some(Cart::Form)) {
                p.yaw = f32::atan2(-h.d.x, -h.d.z);
                p.pitch = 0.12;
            }
            if let Some(m) = f.marker.filter(|_| p.push == Some(Cart::Marker)) {
                p.yaw = m.1;
                p.pitch = -0.42;
                let q = m.0 - Quat::from_rotation_y(m.1) * Vec3::NEG_Z * REACH;
                p.pos = q.with_y(sim.ground(q + Vec3::Y));
            }
        }
    }
    if has_form && f.form.phase == Phase::Set
        && let Some(b) = blocks.get(f.blocks)
    {
        trim(&mut sim, &f.road, b);
    }
    if has_form {
        roll(f, &blocks, &sim, &mut players.0, &machines, &mut say, &mut cue);
    }
    paint(f, &sim, &mut players.0);
    fit(f, &blocks, &mut players.0, &mut cue);
    // 全部付いたら、入口から順に灯る
    if done.contains(&Stage::Lamp) {
        let slots = f.slots(&blocks);
        let next = (f.lit + DT / 0.42).min(slots.len() as f32);
        if next as usize > f.lit as usize
            && let Some((p, ..)) = slots.get(f.lit as usize).and_then(|s| f.slot_at(*s))
        {
            cue.write(Cue(Sfx::Relay, p));
        }
        f.lit = next;
    }
    f.complete(&done);
}

/// 型枠を張り出す間に、型枠に当たる岩の出っぱりを削る。口の外は、奥行きに合わせて少しずつせまくする。
fn trim(sim: &mut Sim, road: &[Sta], b: &Block) {
    let mut cut = |s: f32, long: f32, wide: f32, top: f32| {
        let Some(q) = at(road, s) else { return };
        const ROUND: f32 = 0.3;
        let low = 0.14;
        let axis = |v: Vec3| [v.x, v.y, v.z].map(|c| (c * 1024.0).round() as i16);
        let shape = Shape {
            center: to_g(q.p + Vec3::Y * (low + top) / 2.0),
            ax: axis(q.right()),
            az: axis(q.d),
            half: [wide, (top - low) / 2.0, long / 2.0].map(|v| len_g((v - ROUND).max(0.01))),
            round: len_g(ROUND),
        };
        sim.push(0, 203, EditKind::Dig { shape, power: 6000, sink: Sink::Conveyor });
    };
    let mut s = b.s0 + 1.0;
    while s < b.s1 {
        cut(s, 2.4, WALL + 0.1, SPRING + 0.6);
        cut(s, 2.4, 2.5, SPRING + WALL * 0.72);
        s += 2.0;
    }
    for (on, end, out) in [(b.first, b.s0, -1.0), (b.last, b.s1, 1.0)] {
        if on {
            for (k, wide) in [(0.6, WALL + 0.15), (1.5, WALL - 0.3), (2.4, WALL - 0.75), (3.3, WALL - 1.1)] {
                cut(end + out * k, 1.4, wide, 5.6 - k * 0.5);
            }
        }
    }
}

fn roll(f: &mut Finish, blocks: &[Block], sim: &Sim, players: &mut [Player], machines: &Machines, say: &mut MessageWriter<Notice>, cue: &mut MessageWriter<Cue>) {
    let next = blocks.get(f.blocks).copied();
    let who = players.iter().position(|p| p.push == Some(Cart::Form));
    let (go, run, hold, press) = who.map_or((0.0, false, false, false), |k| {
        let i = players[k].input;
        (i.go.y, i.run, i.primary, i.pressed)
    });
    let here = at(&f.road, f.form.s).map_or(Vec3::ZERO, |q| q.p + Vec3::Y * 2.0);
    let m = &mut f.form;
    match m.phase {
        Phase::Roll => {
            m.t = (m.t + DT).min(9.0);
            let stop = next.map_or(m.s, |b| b.stop());
            let mut want = if m.t > 0.45 { go.clamp(-1.0, 1.0) * if run { 3.6 } else { 2.3 } } else { 0.0 };
            // 止める所の手前では、ひとりでにゆっくりになる
            want = want.min(((stop - m.s).max(0.0) * 3.0).sqrt() + 0.12);
            let k = if want.abs() > m.v.abs() { 2.2 } else { 5.0 };
            m.v += (want - m.v) * (DT * k).min(1.0);
            let to = (m.s + m.v * DT).clamp(SPAN / 2.0 + 0.5, stop.max(m.s));
            // 通り道に重機があれば止まる
            let lead = at(&f.road, to + (SPAN / 2.0 + 1.8) * m.v.signum());
            let hit = lead.is_some_and(|q| machines.0.iter().any(|c| m.v > 0.05 && (c.pose.pos - q.p).with_y(0.0).length() < 3.4));
            if hit {
                if go > 0.0 && press {
                    say.write(Notice("先に重機をどかしてください".into()));
                }
                m.v = 0.0;
            } else {
                m.s = to;
            }
            if let Some(b) = next
                && (m.s - b.stop()).abs() < 0.03
                && m.t > 0.45
            {
                m.s = b.stop();
                (m.phase, m.t, m.v) = (Phase::Set, 0.0, 0.0);
                cue.write(Cue(Sfx::Clunk, here));
            }
        }
        Phase::Set => {
            m.t += DT / 0.9;
            if m.t >= 1.0 {
                (m.phase, m.t) = (Phase::Pour, 0.0);
                cue.write(Cue(Sfx::Clunk, here));
            }
        }
        Phase::Pour => {
            if hold {
                m.t += DT / 4.6;
            }
            if m.t >= 1.0 {
                (m.phase, m.t) = (Phase::Cure, 0.0);
                cue.write(Cue(Sfx::Full, here));
            }
        }
        Phase::Cure => {
            m.t += DT / 1.3;
            if m.t >= 1.0 {
                (m.phase, m.t) = (Phase::Ready, 0.0);
            }
        }
        Phase::Ready => {
            if press {
                (m.phase, m.t) = (Phase::Roll, 0.0);
                f.blocks += 1;
                cue.write(Cue(Sfx::Pop, here));
            }
        }
    }
    if let Some(p) = who.map(|k| &mut players[k])
        && let Some(q) = at(&f.road, f.form.s - STAND)
    {
        p.shift_to(q.p.with_y(sim.ground(q.p + Vec3::Y)));
    }
}

fn paint(f: &mut Finish, sim: &Sim, players: &mut [Player]) {
    let was = f.painting.take();
    for p in players.iter_mut() {
        p.guided = false;
    }
    let Some(p) = players.iter_mut().find(|p| p.push == Some(Cart::Marker)) else { return };
    let fwd = Quat::from_rotation_y(p.yaw) * Vec3::NEG_Z;
    let mut pos = p.pos + fwd * REACH;
    let mut yaw = p.yaw;
    if let Some((s, lat)) = project(&f.road, pos)
        && let Some(q) = at(&f.road, s)
        && (-0.3..f.len() + 0.3).contains(&s)
    {
        let along = q.d.dot(fwd);
        // もう引いてある線には吸い付かない。次の線へ移りやすくなる
        let ahead = ((s + 0.75 * along.signum()) / TICK).max(0.0) as usize;
        let free = p.input.go.x.abs() < 0.3;
        let best = f.used().iter().copied().filter(|k| free && (!f.lines[*k].get(ahead) || was.is_some_and(|w| w.0 == *k))).map(|k| (k, f.lane(k, s) - lat)).min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        if let Some((k, off)) = best.filter(|(_, o)| o.abs() < 0.8 && along.abs() > 0.8) {
            // 目安の線に吸い付く。押す人は、端の線では少し内側を歩く（道の縁の岩や段差に当たらないように）
            let inner = [0.45, 0.0, -0.45][k];
            let slide = q.right() * (off + inner) * 0.2;
            p.pos += slide;
            p.guided = true;
            pos += q.right() * off;
            let d = q.d * along.signum();
            yaw = f32::atan2(-d.x, -d.z);
            if p.input.primary {
                let to = (s / TICK).max(0.0) as usize;
                let from = was.filter(|w| w.0 == k && (w.1 - s).abs() < 1.0).map_or(to, |w| (w.1 / TICK).max(0.0) as usize);
                let mut any = false;
                for i in from.min(to)..=from.max(to) {
                    if i < f.ticks() && !f.lines[k].get(i) {
                        f.lines[k].set(i);
                        any = true;
                    }
                }
                if any {
                    f.touched.push((from.min(to) as f32 * TICK, (from.max(to) + 1) as f32 * TICK));
                }
                f.painting = Some((k, s));
            }
        }
    }
    f.marker = Some((pos.with_y(sim.ground(pos + Vec3::Y)), yaw));
}

/// 指している、まだ付いていない照明の場所。
pub fn aimed(f: &Finish, blocks: &[Block], eye: Vec3, look: Vec3) -> Option<u32> {
    let done = blocks.get(f.blocks.wrapping_sub(1)).map_or(-1.0, |b| b.s1);
    f.slots(blocks)
        .iter()
        .enumerate()
        .filter(|(i, s)| s.0 + 0.8 < done && !f.lamps.contains(&(*i as u32)))
        .filter_map(|(i, s)| {
            let v = f.slot_at(*s)?.0 - eye;
            let t = v.dot(look);
            let miss = (v - look * t).length();
            (t > 0.5 && t < 9.0 && miss < 0.95).then_some((miss, i as u32))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|v| v.1)
}

fn fit(f: &mut Finish, blocks: &[Block], players: &mut [Player], cue: &mut MessageWriter<Cue>) {
    for p in players.iter_mut().filter(|p| p.on.is_none() && p.push.is_none() && p.tool == Tool::Fit && p.input.primary) {
        if let Some(i) = aimed(f, blocks, p.input.eye, p.input.look) {
            f.lamps.insert(i);
            if let Some((at, ..)) = f.slots(blocks).get(i as usize).and_then(|s| f.slot_at(*s)) {
                cue.write(Cue(Sfx::Fit, at));
            }
        }
    }
}

/// 1刻みに調べるブロックの数。
const PER_TICK: usize = 2;

/// 壁の塗り具合を調べる。`fill` なら、塗り残しを見つけるそばから塗る。
pub fn inspect(sim: &mut Sim, f: &mut Finish, route: &[Vec3], fill: bool) {
    let lined: f32 = f.blocks().get(..f.blocks).and_then(|b| b.last()).map_or(-1.0, |b| b.s1);
    let mut spray = Vec::new();
    for _ in 0..PER_TICK {
        let c = &mut f.coat;
        let next = match c.at {
            None => sim.world.voxels.blocks.keys().next().copied(),
            Some(k) => sim.world.voxels.blocks.range((std::ops::Bound::Excluded(k), std::ops::Bound::Unbounded)).next().map(|v| *v.0),
        };
        let Some(key) = next else {
            let n = c.raw + c.done;
            c.share = Some(if n == 0 { 1.0 } else { c.done as f32 / n as f32 });
            c.spots = std::mem::take(&mut c.found);
            (c.at, c.raw, c.done) = (None, 0, 0);
            break;
        };
        c.at = Some(key);
        let mid = Vec3::new(key[0] as f32, key[1] as f32, key[2] as f32) * 8.0 + 4.0;
        let near: Vec<Vec3> = route.iter().copied().filter(|p| (*p - mid).with_y(0.0).length() < 14.0).collect();
        if !route.is_empty() && near.is_empty() {
            continue;
        }
        let w = &sim.world;
        let Some(b) = w.voxels.blocks.get(&key) else { continue };
        let base = key.map(|v| v as i32 * BLOCK);
        for (i, v) in b.c.iter().enumerate() {
            if !(0..32).contains(v) || !matches!(b.surf[i], surf::RAW | surf::SHOTCRETE) {
                continue;
            }
            let i = i as i32;
            let q = [base[0] + i % BLOCK, base[1] + i / (BLOCK * BLOCK), base[2] + i / BLOCK % BLOCK];
            let open = |dx: i32, dy: i32, dz: i32| w.voxels.get(q[0] + dx, q[1] + dy, q[2] + dz) < 0;
            // 床は数えない。壁と天井だけ
            if open(0, 1, 0) || !(open(1, 0, 0) || open(-1, 0, 0) || open(0, 0, 1) || open(0, 0, -1) || open(0, -1, 0)) {
                continue;
            }
            if w.terrain.height_clamped(q[0], q[2]) < q[1] * CELL + METER * 2 {
                continue;
            }
            let p = Vec3::new(q[0] as f32, q[1] as f32, q[2] as f32) / 4.0;
            if !near.is_empty() && !near.iter().any(|r| (*r - p).with_y(0.0).length_squared() < 42.0) {
                continue;
            }
            if lined > 0.0 && project(&f.road, p).is_some_and(|(s, l)| s < lined && l.abs() < 7.0) {
                continue;
            }
            if b.surf[i as usize] == surf::SHOTCRETE {
                c.done += 1;
            } else {
                c.raw += 1;
                if c.found.iter().all(|o| o.distance_squared(p) > 1.4) && c.found.len() < 400 {
                    c.found.push(p);
                    if fill {
                        spray.push(q);
                    }
                }
            }
        }
    }
    for q in spray {
        sim.push(0, 201, EditKind::Shotcrete { at: q.map(|v| v * (METER_G / 4)), radius: len_g(1.5) });
    }
}

// ---- 表示 ----

/// 型枠台車、ラインマーカー、照明の印。
#[derive(Resource, Default)]
pub struct Shown {
    epoch: (u32, usize),
    form: Option<Entity>,
    marker: Option<Entity>,
    fill: Option<(Entity, f32, usize)>,
    marks: BTreeMap<u32, Entity>,
}

pub fn show(
    mut commands: Commands,
    mut shown: ResMut<Shown>,
    sim: Res<Sim>,
    mission: Res<Mission>,
    models: Res<crate::props::Models>,
    ground: Res<crate::ground::GroundMaterials>,
    fixed: Res<Time<Fixed>>,
    mut meshes: ResMut<Assets<Mesh>>,
    parts: Query<&crate::props::Parts>,
    mut at_: Query<&mut Transform>,
) {
    let sh = &mut *shown;
    if sh.epoch != (sim.epoch, mission.now) {
        for e in [sh.form.take(), sh.marker.take(), sh.fill.take().map(|f| f.0)].into_iter().flatten().chain(std::mem::take(&mut sh.marks).into_values()) {
            commands.entity(e).despawn();
        }
        sh.epoch = (sim.epoch, mission.now);
    }
    let f = &mission.fin;
    let u = fixed.overstep_fraction();
    let blocks = f.blocks();
    let has_form = !blocks.is_empty() && !mission.did(Stage::Form) && f.form.s > 0.0;
    if has_form {
        let s = f.form.was + (f.form.s - f.form.was) * u;
        let (Some(a), Some(b)) = (at(&f.road, s - 4.0), at(&f.road, s + 4.0)) else { return };
        let t = Transform::from_translation((a.p + b.p) / 2.0 + Vec3::Y * 0.01).looking_at(b.p + Vec3::Y * 0.01, Vec3::Y);
        let e = *sh.form.get_or_insert_with(|| {
            let e = models.spawn(&mut commands, "form", t);
            for (x, y, z) in [(1.5, 3.4, HANDLE - 0.45), (-1.5, 3.4, HANDLE - 0.45), (1.5, 3.4, -SPAN / 2.0), (-1.5, 3.4, -SPAN / 2.0)] {
                commands.spawn((
                    SpotLight { intensity: 90_000.0, color: Color::srgb(1.0, 0.96, 0.88), range: 22.0, radius: 0.12, inner_angle: 0.5, outer_angle: 1.25, shadow_maps_enabled: false, ..default() },
                    Transform::from_xyz(x, y, z).looking_to(Vec3::new(0.0, -0.25, z.signum()), Vec3::Y),
                    ChildOf(e),
                ));
            }
            e
        });
        if let Ok(mut q) = at_.get_mut(e) {
            q.set_if_neq(t);
        }
        let g = 1.0 - f.form.grip();
        if let Ok(p) = parts.get(e) {
            for (n, to) in [("crown", Vec3::NEG_Y * 0.16), ("side_l", Vec3::new(0.17, -0.04, 0.0)), ("side_r", Vec3::new(-0.17, -0.04, 0.0))] {
                if let Some(mut q) = p.0.get(n).and_then(|e| at_.get_mut(*e).ok()) {
                    q.set_if_neq(Transform::from_translation(to * g));
                }
            }
        }
    } else if let Some(e) = sh.form.take() {
        commands.entity(e).despawn();
    }
    // 流し込んでいるコンクリート
    let level = if has_form { f.form.fill() } else { 0.0 };
    if sh.fill.is_some_and(|(_, l, b)| level == 0.0 || b != f.blocks || (l - level).abs() > 0.004) || (sh.fill.is_none() && level > 0.0) {
        if let Some((e, ..)) = sh.fill.take() {
            commands.entity(e).despawn();
        }
        if let Some(b) = blocks.get(f.blocks).filter(|_| level > 0.0) {
            let e = commands.spawn((Mesh3d(meshes.add(crate::works::pour_mesh(&f.road, b, level))), MeshMaterial3d(ground.lining.clone()), Transform::default())).id();
            sh.fill = Some((e, level, f.blocks));
        }
    }
    match (f.marker, f.marker_was) {
        (Some(m), Some(w)) => {
            let t = Transform::from_translation(w.0.lerp(m.0, u)).with_rotation(Quat::from_rotation_y(w.1).slerp(Quat::from_rotation_y(m.1), u));
            let e = *sh.marker.get_or_insert_with(|| models.spawn(&mut commands, "marker", t));
            if let Ok(mut q) = at_.get_mut(e) {
                q.set_if_neq(t);
            }
        }
        _ => {
            if let Some(e) = sh.marker.take() {
                commands.entity(e).despawn();
            }
        }
    }
    // 照明の印
    let ready = blocks.get(f.blocks.wrapping_sub(1)).map_or(-1.0, |b| b.s1);
    for (i, s) in f.slots(&blocks).iter().enumerate() {
        let i = i as u32;
        let want = s.0 + 0.8 < ready && !f.lamps.contains(&i);
        if want && !sh.marks.contains_key(&i) {
            if let Some((p, n, d)) = f.slot_at(*s) {
                sh.marks.insert(i, models.spawn(&mut commands, "lamp_mark", Transform::from_translation(p).looking_to(d, n)));
            }
        } else if !want && let Some(e) = sh.marks.remove(&i) {
            commands.entity(e).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn road(n: usize, cover: std::ops::Range<usize>) -> Vec<Sta> {
        (0..n).map(|i| Sta { p: Vec3::new(i as f32, 0.0, (i as f32 * 0.05).sin()), d: Vec3::X, half: 2.75, s: i as f32, side: 1.0, covered: cover.contains(&i) }).collect()
    }

    #[test]
    fn 覆工の区間は山の中を隙間なく埋める() {
        let f = Finish { road: road(120, 40..87), whole: true, ..default() };
        let b = f.blocks();
        assert_eq!(b.first().unwrap().s0, 40.0);
        assert_eq!(b.last().unwrap().s1, 86.0);
        assert!(b[0].first && b[b.len() - 1].last);
        for w in b.windows(2) {
            assert_eq!(w[0].s1, w[1].s0);
        }
        // 最後の短い区間でも、台車は山の外へ出ない
        assert!(b.iter().all(|b| b.stop() + SPAN / 2.0 <= 86.01));
    }

    #[test]
    fn 舗装が途中なら先の区間は出ず_仕上げた所は動かない() {
        let mut f = Finish { road: road(70, 40..200), ..default() };
        let early = f.blocks();
        assert!(!early.is_empty() && early.iter().all(|b| b.s1 + 3.0 <= 69.0 && !b.last));
        f.blocks = 1;
        f.lines[0].set(20);
        let keep: Vec<Vec3> = f.road.iter().filter(|s| s.s <= early[0].s1).map(|s| s.p).collect();
        // 少し横にずれた、長い道が見つかる
        let new = road(130, 40..90).into_iter().map(|s| Sta { p: s.p + Vec3::Z * 0.6, ..s }).collect();
        f.grow(new, true);
        assert_eq!(f.blocks()[0], early[0]);
        for (a, b) in keep.iter().zip(&f.road) {
            assert_eq!(*a, b.p);
        }
        assert!(f.len() > 120.0);
        // 継ぎ目で折れない
        for w in f.road.windows(2) {
            assert!((w[1].p - w[0].p).length() < 1.6 && (w[1].p.z - w[0].p.z).abs() < 0.3, "{:?}", w);
        }
    }

    #[test]
    fn 線は引いた分だけ数え_道の途中の点は端でも求まる() {
        let mut f = Finish { road: road(41, 0..0), whole: true, ..default() };
        assert_eq!(f.ticks(), 160);
        for i in 0..80 {
            f.lines[1].set(i);
        }
        assert!((f.painted() - 80.0 / 480.0).abs() < 1e-6);
        let (s, l) = project(&f.road, f.road[10].p + Vec3::Z * 0.4).unwrap();
        assert!((s - 10.0).abs() < 0.1 && (l - 0.4).abs() < 0.1, "{s} {l}");
        assert!((at(&f.road, 43.0).unwrap().p.x - 43.0).abs() < 1e-3);
    }
}
