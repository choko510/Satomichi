//! 依頼の作業の一覧。できる所から、好きな順に進められる。
//!
//! 道筋は決めつけない。どこを通っても、起点から終点まで「車が走れる」ことだけを調べる。
//! 進み具合は全員で一致させるものなので、判定は整数と刻み番号だけで行う。

use crate::cliff::Cliff;
use crate::machines::{Kind, Machines};
use crate::finish::{Cart, Cue, Dir2Bits, Finish, Sfx};
use crate::player::{Notice, Players, Site};
use crate::props::{Models, VillageLight};
use crate::sim::{Sim, feature_point, len_g, to_g};
use crate::sky::Sky;
use bevy::{light::VolumetricLight, prelude::*};
use serde::{Deserialize, Serialize};
use sim_core::worldgen::SiteKind;
use sim_core::{CELL, EditKind, METER, Shape, SimEvent, Sink, World};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::cmp::Reverse;

/// 作業。並びは、おすすめの順。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    /// 山側を切る
    Cut,
    /// 古い石積みをはがす
    Peel,
    Portal,
    Through,
    Shape,
    /// 浮いた石を落とす
    Scale,
    /// 法面を守る
    Slope,
    Spray,
    Pave,
    Form,
    Lamp,
    /// 締め固める
    Roll,
    /// ガードレール
    Rail,
    /// カーブミラー
    Mirror,
    Line,
    Bus,
    Done,
}
impl Stage {
    pub const TUNNEL: [Stage; 9] =
        [Stage::Portal, Stage::Through, Stage::Shape, Stage::Spray, Stage::Pave, Stage::Form, Stage::Lamp, Stage::Line, Stage::Bus];
    pub const CLIFF: [Stage; 9] =
        [Stage::Cut, Stage::Shape, Stage::Scale, Stage::Slope, Stage::Pave, Stage::Roll, Stage::Rail, Stage::Line, Stage::Bus];
    pub const DEEP: [Stage; 14] = [
        Stage::Cut, Stage::Portal, Stage::Through, Stage::Shape, Stage::Scale, Stage::Slope, Stage::Spray, Stage::Pave, Stage::Roll, Stage::Form, Stage::Lamp, Stage::Rail, Stage::Line, Stage::Bus,
    ];
    /// 古い隧道には、もう穴が通っている。貫通のかわりに、切り広げる
    pub const OLD: [Stage; 14] = [
        Stage::Cut, Stage::Peel, Stage::Through, Stage::Shape, Stage::Scale, Stage::Slope, Stage::Spray, Stage::Pave, Stage::Roll, Stage::Form, Stage::Lamp, Stage::Rail, Stage::Line, Stage::Bus,
    ];
    pub const BENDS: [Stage; 10] =
        [Stage::Cut, Stage::Shape, Stage::Scale, Stage::Slope, Stage::Pave, Stage::Roll, Stage::Rail, Stage::Mirror, Stage::Line, Stage::Bus];
    /// (見出し、一覧での短い名前、やること)
    const fn words(self, kind: SiteKind) -> (&'static str, &'static str, &'static str) {
        match (self, kind) {
            (Stage::Cut, SiteKind::Old) => return ("狭い旧道を広げる", "旧道を広げる", "掘削機で道筋に沿って進む。山側が切れて、進んだ所から広い道になる"),
            (Stage::Cut, SiteKind::Bends) => return ("つづら折りを広げる", "切り開く", "掘削機で道筋に沿って登る。折り返しでは、大きく回りながら両側を切る"),
            (Stage::Through, SiteKind::Old) => return ("隧道を切り広げる", "切り広げ", "掘削機で、光の線まで削る。曲がった所は、内側を多めに"),
            (Stage::Rail, SiteKind::Bends) => return ("ガードレールを立てる", "ガードレール", "折り返しの外側の印に、支柱を打ち込む（6キー）"),
            _ => {}
        }
        match self {
            Stage::Peel => ("石積みをはがす", "石積み", "手持ちの削岩機（1キー）で、両側の古い石積みを突く。両側が崩れると、天井の石も落ちる"),
            Stage::Mirror => ("カーブミラーを立てる", "ミラー", "折り返しの外側の印に、柱を打ち込む（6キー）"),
            Stage::Cut => ("山側を切る", "切り開く", "掘削機で道筋に沿って進む。上の岩は勾配どおりに切れ、土は谷側へ落ちる"),
            Stage::Scale => ("浮いた石を落とす", "浮石", "手持ちの削岩機（1キー）で突く。高い所は高所作業車から"),
            Stage::Slope => ("法面を守る", "法面", "高所作業車で網を垂らして留めるか、吹き付ける。混ぜてもいい"),
            Stage::Roll => ("路面を締める", "転圧", "ローラーで、舗装の端から端まで走る"),
            Stage::Rail => ("ガードレールを立てる", "ガードレール", "谷側の印に、支柱を打ち込む（6キー）"),
            Stage::Portal => ("坑口をあける", "坑口", "掘削機に乗り、旗の立つ岩壁を掘り始める"),
            Stage::Through => ("山を貫く", "貫通", "向こう側まで掘り抜く。光の線に沿って掘ると、きれいな形になる"),
            Stage::Shape => ("道の形にする", "道の形", "土を低い所へ押してならし、端から端まで走れる道にする"),
            Stage::Spray => ("岩肌を吹き付ける", "吹き付け", "坑内の壁と天井を、灰色に塗りつぶす"),
            Stage::Pave => ("舗装する", "舗装", "舗装機で、起点から終点の道までつなぐ"),
            Stage::Form => ("壁を作る", "型枠", "型枠台車を押し、コンクリートを流して外す"),
            Stage::Lamp => ("照明を付ける", "照明", "天井の赤い印に、照明を取り付ける（6キー）"),
            Stage::Line => ("白線を引く", "白線", "ラインマーカーを押して、目安の赤い線をなぞる"),
            Stage::Bus => ("最初の車を迎える", "開通", "つながった道を、最初の車がやって来る"),
            Stage::Done => ("開通", "開通", "道がつながった。このまま好きに掘ってもいい"),
        }
    }
    pub fn title(self, kind: SiteKind) -> &'static str {
        self.words(kind).0
    }
    pub fn short(self, kind: SiteKind) -> &'static str {
        self.words(kind).1
    }
    pub fn detail(self, kind: SiteKind) -> &'static str {
        self.words(kind).2
    }
    /// これより先に終えておく作業。
    fn after(self, kind: SiteKind) -> &'static [Stage] {
        match self {
            Stage::Portal if kind.cliff() => &[Stage::Cut],
            Stage::Through if kind == SiteKind::Old => &[Stage::Peel],
            // 口のまわりの石を落とす前に、手前の道を広げておく
            Stage::Peel => &[Stage::Cut],
            Stage::Through => &[Stage::Portal],
            Stage::Shape | Stage::Spray | Stage::Pave if kind.bore() => &[Stage::Through],
            Stage::Scale if kind.bore() => &[Stage::Shape],
            Stage::Shape | Stage::Pave | Stage::Scale => &[Stage::Cut],
            Stage::Slope => &[Stage::Scale],
            _ => &[],
        }
    }
}

/// 1つの場所の依頼。
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Job {
    /// 場所の番号と種類
    pub place: usize,
    pub kind: SiteKind,
    pub cliff: Cliff,
    #[serde(default)]
    pub old: crate::old::Old,
    /// 写真を撮ったか（着工前、開通後）
    #[serde(default)]
    pub photo: [bool; 2],
    /// 着工前の写真を撮った時刻。開通後も同じ光で撮る
    #[serde(default)]
    pub light: Option<f32>,
    /// 今のおすすめの作業。ほかの作業も、できる所から進めてよい
    pub stage: Stage,
    pub done: BTreeSet<Stage>,
    /// 走れるようになった道筋（m）
    pub route: Vec<Vec3>,
    /// 坑口。はじめに開いた口と、貫通した口
    pub mouths: Vec<Vec3>,
    pub fin: Finish,
    /// 道が途切れているところ（走れるか、舗装できているか）
    #[serde(skip)]
    pub gaps: [Option<Vec3>; 2],
    #[serde(skip)]
    search: [Option<Search>; 2],
    #[serde(skip)]
    wait: [u32; 2],
    /// 貫通を調べる予約
    #[serde(skip)]
    opened: Option<u32>,
    /// バスが走った距離
    pub bus: f32,
    /// 最初の車が着いたとみなす距離
    #[serde(skip)]
    arrive: Option<f32>,
    /// この依頼にかかった刻み
    pub ticks: u32,
}
impl Job {
    pub fn list(&self) -> &'static [Stage] {
        match self.kind {
            SiteKind::Tunnel => &Stage::TUNNEL,
            SiteKind::Cliff => &Stage::CLIFF,
            SiteKind::Deep => &Stage::DEEP,
            SiteKind::Old => &Stage::OLD,
            SiteKind::Bends => &Stage::BENDS,
        }
    }
    pub fn did(&self, s: Stage) -> bool {
        self.done.contains(&s)
    }
    /// 今できる作業か。
    pub fn can(&self, s: Stage) -> bool {
        !self.did(s)
            && s.after(self.kind).iter().all(|a| self.did(*a))
            && match s {
                Stage::Form => !self.fin.blocks().is_empty(),
                Stage::Lamp => self.fin.blocks > 0,
                Stage::Line | Stage::Roll | Stage::Rail => self.fin.len() > 6.0,
                Stage::Mirror => !self.cliff.mirror_slots(&self.fin).is_empty(),
                Stage::Bus => self.list().iter().all(|a| *a == Stage::Bus || self.did(*a)),
                _ => true,
            }
    }
    /// できていない理由。一覧に出す。
    pub fn needs(&self, s: Stage) -> Option<&'static str> {
        if self.did(s) || self.can(s) {
            return None;
        }
        Some(match s {
            Stage::Through if self.kind == SiteKind::Old => "石積みの後",
            Stage::Through => "坑口の後",
            Stage::Peel => "旧道の後",
            Stage::Scale if self.kind.bore() => "道の形の後",
            Stage::Portal | Stage::Scale => "切り開いた後",
            Stage::Slope => "浮石の後",
            Stage::Shape | Stage::Spray | Stage::Pave => if self.kind == SiteKind::Old { "切り広げの後" } else if self.kind.bore() { "貫通の後" } else { "切り開いた後" },
            Stage::Form | Stage::Line | Stage::Roll | Stage::Rail | Stage::Mirror => "舗装した所から",
            Stage::Lamp => "壁ができた所から",
            _ => "全部の後",
        })
    }
    /// 途切れている所。
    pub fn gap(&self, s: Stage) -> Option<Vec3> {
        self.gaps[usize::from(s == Stage::Pave)]
    }
    /// 進み具合（0〜1）。
    pub fn part(&self, s: Stage) -> f32 {
        if self.did(s) {
            return 1.0;
        }
        let (f, c) = (&self.fin, &self.cliff);
        let whole = if f.whole { 1.0 } else { 0.5 };
        let near = |v: f32| (v / crate::finish::ENOUGH).min(0.99);
        match s {
            Stage::Cut => {
                let from = c.from.unwrap_or(0.0).min(0.9);
                ((c.cut - from) / (cut_enough(self.kind) - from)).clamp(0.0, 0.99)
            }
            Stage::Scale if !c.rocks.is_empty() => c.rocks.iter().filter(|r| r.fell).count() as f32 / c.rocks.len() as f32,
            Stage::Peel => self.old.peeled().min(0.99),
            Stage::Through if self.kind == SiteKind::Old => near(self.old.wide),
            Stage::Slope => near(c.slope_part()),
            Stage::Roll => near(c.rolled_part(f)) * whole,
            Stage::Mirror => (c.mirrors() as f32 / c.bends.len().max(1) as f32).min(0.99),
            Stage::Rail => (c.rails() as f32 / c.slots(f).len().max(1) as f32).min(0.99) * whole,
            Stage::Shape | Stage::Pave => self.gap(s).map_or(0.0, |g| {
                let p = &self.cliff.plan;
                crate::finish::project(p, g).map_or(0.0, |(s, _)| s / p[p.len() - 1].s).clamp(0.0, 0.99)
            }),
            Stage::Spray => (f.coat.share.unwrap_or(0.0) / crate::finish::ENOUGH).min(0.99),
            Stage::Form => f.blocks as f32 / f.blocks().len().max(1) as f32 * if f.whole { 1.0 } else { 0.5 },
            Stage::Lamp => f.lamps.len() as f32 / f.slots(&f.blocks()).len().max(1) as f32 * if f.whole { 1.0 } else { 0.5 },
            Stage::Line => (f.painted() / crate::finish::ENOUGH).min(0.99) * if f.whole { 1.0 } else { 0.5 },
            _ => 0.0,
        }
    }
    fn finish(&mut self, s: Stage, say: &mut MessageWriter<Notice>) {
        if self.done.insert(s) {
            say.write(Notice(format!("{}：できた", s.title(self.kind))));
        }
        self.refresh();
    }
    /// 場所の計画を読み込む。始めるときと、保存を読んだとき。
    pub fn adopt(&mut self, sim: &Sim) {
        self.cliff.adopt(sim, self.place);
        self.old.adopt(sim, self.place);
    }
    /// おすすめの作業を決め直す。
    pub fn refresh(&mut self) {
        let left = |s: &&Stage| !self.did(**s);
        self.stage = self.list().iter().filter(left).find(|s| self.can(**s)).or(self.list().iter().find(left)).copied().unwrap_or(Stage::Done);
    }
}

/// 切り開いたとみなす割合
const CUT_ENOUGH: f32 = 0.97;
/// つづら折りの土は切った後に少し崩れるので、少し甘くする
fn cut_enough(k: SiteKind) -> f32 {
    if k == SiteKind::Bends { 0.93 } else { CUT_ENOUGH }
}

/// すべての場所の依頼。`now` は、今いる場所の番号で、その依頼の中身は直接読み書きできる。
#[derive(Resource, Clone, Serialize, Deserialize)]
pub struct Mission {
    pub jobs: Vec<Job>,
    pub now: usize,
}
/// 山ができるまでの、仮の1件。
impl Default for Mission {
    fn default() -> Self {
        Self { jobs: vec![Job::default()], now: 0 }
    }
}
impl Mission {
    pub fn new(sim: &Sim) -> Self {
        let one = |(place, p): (usize, &sim_core::worldgen::Place)| {
            let mut j = Job { place, kind: p.kind, ..default() };
            j.fin.narrow = p.kind.cliff();
            j.adopt(sim);
            j.refresh();
            j
        };
        Self { jobs: sim.feat.places.iter().enumerate().map(one).collect(), now: 0 }
    }
    /// 開通した道の数。
    pub fn opened(&self) -> usize {
        self.jobs.iter().filter(|j| j.did(Stage::Bus)).count()
    }
}
impl std::ops::Deref for Mission {
    type Target = Job;
    fn deref(&self) -> &Job {
        &self.jobs[self.now]
    }
}
impl std::ops::DerefMut for Mission {
    fn deref_mut(&mut self) -> &mut Job {
        &mut self.jobs[self.now]
    }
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
    /// 通ってよい所。古い道を広げる場所では、計画の道のまわりだけ（m）
    near: Option<BTreeSet<(i16, i16)>>,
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
/// 調べる点は 1m おきなので、細い坑道の真ん中が点の間に来ることがある。だめなら半歩ずらして確かめる。
pub fn stand(w: &World, x: i16, z: i16, y_ref: i32, paved: bool) -> Option<i32> {
    [(0, 0), (0, 2), (0, -2), (2, 0), (-2, 0)].into_iter().find_map(|(dx, dz)| stand_at(w, cell(x) + dx, cell(z) + dz, y_ref, paved))
}

fn stand_at(w: &World, cx: i32, cz: i32, y_ref: i32, paved: bool) -> Option<i32> {
    if !w.terrain.inside(cx - 5, cz - 5) || !w.terrain.inside(cx + 5, cz + 5) {
        return None;
    }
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
            // 昔の舗装は、敷き直すまで数えない
            if w.terrain.kind(i as usize) == sim_core::Kind::Asphalt && sim_core::soil::compaction_of(w.terrain.meta[i as usize]) == sim_core::world::ANCIENT_ROAD {
                return None;
            }
            if w.paved.get(&i).is_none_or(|h| (h - y).abs() > METER * 3 / 10) {
                return None;
            }
        }
    }
    Some(y)
}

impl Search {
    fn new(sim: &Sim, place: usize, paved: bool) -> Option<Self> {
        let m = |p: [i64; 3]| [(p[0] / 1024) as i32, (p[1] / 1024) as i32];
        let (a, b) = (m(sim.feat.places[place].start), m(sim.feat.places[place].goal));
        // 起点の少し手前（すでにある道の上）から始める
        let y0 = sim.feat.places[place].start[2] as i32;
        let mut first = None;
        let to = feature_point(sim.feat.places[place].line[1]) - feature_point(sim.feat.places[place].start);
        let back = to.with_y(0.0).normalize_or(Vec3::X) * -2.0;
        let back = [back.x.round() as i32, back.z.round() as i32];
        'find: for r in 0..6 {
            for dz in -r..=r {
                for dx in -r..=r {
                    let (x, z) = ((a[0] + back[0] + dx) as i16, (a[1] + back[1] + dz) as i16);
                    if let Some(y) = stand(&sim.world, x, z, y0, paved) {
                        first = Some(Node { x, z, level: (y / (METER * 2)) as i16, y });
                        break 'find;
                    }
                }
            }
        }
        let n = first?;
        let line: Vec<[i32; 2]> = sim.feat.places[place].line.iter().map(|p| m(*p)).collect();
        let edge = |k: usize, f: fn(i32, i32) -> i32| line.iter().map(|p| p[k]).reduce(f).unwrap_or(0);
        let lo = [edge(0, i32::min) - 40, edge(1, i32::min) - 45];
        let hi = [edge(0, i32::max) + 30, edge(1, i32::max) + 45];
        let mut s = Search {
            paved,
            goal: b,
            open: BinaryHeap::new(),
            from: BTreeMap::new(),
            done: BTreeSet::new(),
            best: (i32::MAX, n),
            lo,
            hi,
            near: sim.feat.places[place].kind.widen().then(|| {
                let r = 6i32;
                let around = |q: &[i32; 2]| { let q = *q; (-r..=r).flat_map(move |z| (-r..=r).filter(move |x| x * x + z * z <= r * r).map(move |x| ((q[0] + x) as i16, (q[1] + z) as i16))) };
                line.iter().flat_map(around).collect()
            }),
        };
        s.from.insert(n, (n, 0));
        s.open.push(Reverse((s.guess(n), 0, n)));
        Some(s)
    }
    fn guess(&self, n: Node) -> u32 {
        let (dx, dz) = ((n.x as i32 - self.goal[0]).unsigned_abs(), (n.z as i32 - self.goal[1]).unsigned_abs());
        10 * dx.max(dz) + 4 * dx.min(dz)
    }
    /// 起点から `k` までの道筋。
    fn trace(&self, mut k: Node) -> Vec<Vec3> {
        let mut out = vec![k.pos()];
        while let Some((p, _)) = self.from.get(&k).filter(|(p, _)| *p != k) {
            out.push(p.pos());
            k = *p;
        }
        out.reverse();
        out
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
                return Some(self.trace(at));
            }
            for (dx, dz, d) in [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10), (1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)] {
                let (x, z) = (at.x + dx, at.z + dz);
                let q = [x as i32, z as i32];
                if self.near.as_ref().is_some_and(|n| !n.contains(&(x, z))) || q[0] < self.lo[0] || q[1] < self.lo[1] || q[0] > self.hi[0] || q[1] > self.hi[1] {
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

/// 坑内のつながりを、道筋 `line` のまわりだけで調べる。返すのは、いちばん大きい空洞の大きさ（m³）と、外への口。
pub fn cavity(w: &World, line: &[crate::works::Sta]) -> (usize, Vec<Vec3>) {
    let void = |p: [i32; 3]| {
        w.voxels.get(p[0], p[1], p[2]) < 0 && w.terrain.height_clamped(p[0], p[2]) > p[1] * CELL
    };
    let mut left: BTreeSet<[i32; 3]> = BTreeSet::new();
    for k in w.voxels.blocks.keys() {
        let mid = Vec2::new(k[0] as f32, k[2] as f32) * 8.0 + 4.0;
        if !line.iter().step_by(4).any(|s| s.p.xz().distance_squared(mid) < 1600.0) {
            continue;
        }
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

/// 舗装されていない所か。`renew` なら、敷き直していない昔の舗装も含める。
pub fn unpaved(sim: &Sim, p: Vec3, renew: bool) -> bool {
    let t = &sim.world.terrain;
    let (x, z) = ((p.x * 4.0) as i32, (p.z * 4.0) as i32);
    if !t.inside(x, z) {
        return false;
    }
    let i = t.idx(x, z);
    t.kind(i) != sim_core::Kind::Asphalt || renew && sim_core::soil::compaction_of(t.meta[i]) == sim_core::world::ANCIENT_ROAD
}

/// 舗装が終点に着いたら、元の道の舗装に届くまで、残った砂利をすりつける。終点の手前 2m で「着いた」とみなすため、そこだけ残る。
pub fn join(sim: &mut Sim, plan: &[crate::works::Sta]) {
    let Some(end) = plan.last().map(|q| q.s) else { return };
    let bare = |s: &f32| crate::finish::at(plan, *s).is_some_and(|q| unpaved(sim, q.p, *s <= end));
    // 終点の前後で、舗装されていない区間。両側の舗装に少し重ねる
    let gap: Vec<f32> = (-16..32).map(|k| end + k as f32 / 4.0).filter(bare).collect();
    let (Some(a), Some(b)) = (gap.first().map(|s| s - 0.75), gap.last().map(|s| s + 0.75)) else { return };
    let top = |s: f32| crate::finish::at(plan, s).map_or(0.0, |q| sim.ground(q.p + Vec3::Y * 0.8));
    let (ya, yb) = (top(a), top(b));
    let n = ((b - a) / 0.5).ceil() as usize;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let Some(q) = crate::finish::at(plan, a + (b - a) * t) else { continue };
        let kind = EditKind::Pave {
            at: to_g(q.p.with_y(ya + (yb - ya) * t)),
            dir: crate::sim::dir2_g(q.d.xz()),
            half: [len_g(crate::machines::PAVE_HALF + (2.2 - crate::machines::PAVE_HALF) * t), len_g(0.35)],
            grade: ((yb - ya) / (b - a) * 1024.0).round() as i16,
        };
        sim.push(0, 204, kind);
    }
}

/// 道筋が、山に入るところと出るところ。
pub fn markers(sim: &Sim, j: &Job) -> (Vec3, Vec3) {
    let p = &j.cliff.plan;
    let deep = |s: &&crate::works::Sta| if j.kind.cliff() { s.covered } else { sim.base_height(s.p.x, s.p.z) > s.p.y + 4.0 };
    let end = |s: Option<&crate::works::Sta>, k: usize| s.or(p.get(k)).map_or(Vec3::ZERO, |s| s.p);
    (end(p.iter().find(deep), 0), end(p.iter().rev().find(deep), p.len().wrapping_sub(1)))
}

pub struct MissionPlugin;
impl Plugin for MissionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Mission>()
            .init_resource::<VillageLight>()
            .init_resource::<crate::finish::Shown>()
            .add_message::<Cue>()
            .add_systems(FixedPostUpdate, (nearest, progress, arrive).chain().run_if(resource_exists::<Sim>))
            .add_systems(
                Update,
                (flags, bus, traffic, village_life).run_if(resource_exists::<Sim>).run_if(resource_exists::<Models>),
            );
    }
}

/// ほかの場所へ歩いたり走ったりして行ったら、その場所の依頼と、ベルトの出口に切り替える。
/// 掘削機を運転して着いたときは、そこで工事を始めるとみなし、だれも乗っていない重機をその置き場へそろえる。
/// 進み具合は全員で一致させるので、どのPCでも同じ答えになるよう、全員が今の場所を離れたときだけ替える。
pub fn nearest(mut sim: ResMut<Sim>, mut m: ResMut<Mission>, players: Res<Players>, mut machines: ResMut<Machines>, mut placed: ResMut<crate::player::Placed>, mut belt: ResMut<crate::site::Belt>, mut say: MessageWriter<Notice>) {
    if !sim.world.tick.is_multiple_of(40) {
        return;
    }
    if players.0.is_empty() || players.0.iter().any(|p| p.push.is_some()) {
        return;
    }
    // 工事の道筋か、重機置き場までの近さ
    let yards: Vec<Vec3> = sim.feat.places.iter().map(|p| feature_point(p.yard)).collect();
    let far = |j: &Job| players.0.iter().flat_map(|p| j.cliff.plan.iter().map(|s| s.p).chain([yards[j.place]]).map(|q| q.distance(p.pos))).fold(f32::MAX, f32::min);
    let here = far(&m.jobs[m.now]);
    // つづら折りの上と峠道のように、すぐ隣り合う場所もある
    if here > 16.0
        && let Some((k, _)) = m.jobs.iter().enumerate().map(|(k, j)| (k, far(j))).filter(|(k, d)| *k != m.now && *d < if here > 70.0 { 35.0 } else { 6.0 }).min_by(|a, b| a.1.total_cmp(&b.1))
    {
        belt.change(&mut sim, &mut placed, m.now, k);
        m.now = k;
        let name = sim.feat.places[k].name;
        let came = machines.0.iter().find(|m| m.kind == Kind::Digger && m.driver.is_some()).map(|m| m.pose.pos);
        let Some(at) = came.filter(|_| !m.did(Stage::Bus)) else {
            say.write(Notice(name.into()));
            return;
        };
        let park = crate::machines::park(&sim, k).0;
        // 掘削機が止まっている所とは重ねない。空いている掘削機の場所か、少し離れた平らな所に置く
        let slots: Vec<Vec3> = park.iter().map(|p| p.pose.pos).collect();
        let mut taken: Vec<Vec3> = Vec::new();
        for (m, p) in machines.0.iter_mut().zip(&park) {
            // 先に運んであった重機は、そのまま
            if m.kind == Kind::Digger || m.driver.is_some() || m.pose.pos.distance(p.pose.pos) < 40.0 {
                continue;
            }
            let own = p.pose.pos;
            let clear = |q: &Vec3| {
                let (q, others) = (q.with_y(0.0), slots.iter().skip(1).filter(|s| **s != own).chain(&taken));
                q.distance(at.with_y(0.0)) > 7.0 && others.into_iter().all(|o| o.with_y(0.0).distance(q) > 5.5)
            };
            let ring = [8.0f32, 11.0, 14.0].into_iter().flat_map(|r| (0..8).map(move |k| Quat::from_rotation_y(k as f32 * std::f32::consts::FRAC_PI_4) * Vec3::X * r));
            let ring = ring.map(|d| own + d).map(|q| q.with_y(sim.surface(q.x, q.z)));
            let flat = |q: &Vec3| (q.y - own.y).abs() < 0.5 && sim.solids.iter().all(|s| s.at.xz().distance(q.xz()) > s.half.xz().length() + 3.0);
            let pos = if own.distance(at) > 7.0 { own } else { slots.iter().take(1).copied().chain(ring.filter(flat)).find(clear).unwrap_or(own) };
            taken.push(pos);
            m.place(pos, p.pose.yaw);
        }
        say.write(Notice(format!("{name}に着きました。ほかの重機も置き場へそろえました")));
    }
}

#[allow(clippy::too_many_arguments)]
fn progress(mut sim: ResMut<Sim>, mut m: ResMut<Mission>, mut say: MessageWriter<Notice>, mut cue: MessageWriter<Cue>, mut site: MessageReader<Site>, players: Res<Players>, time: Res<Time>) {
    if sim.paused {
        site.clear();
        return;
    }
    let tick = sim.world.tick;
    let m: &mut Job = &mut m;
    if !m.did(Stage::Bus) && m.stage != Stage::Bus {
        m.ticks += 1;
    }
    if m.kind.cliff() && !m.did(Stage::Cut) && m.cliff.cut >= cut_enough(m.kind) {
        m.finish(Stage::Cut, &mut say);
    }
    // 穴が外へ抜けたら、すぐに調べる
    if site.read().any(|Site(e)| matches!(e, SimEvent::Opened { .. })) {
        m.opened.get_or_insert(tick + 4);
    }
    let bore = m.kind.bore();
    if m.kind == SiteKind::Old {
        for (s, ok) in [(Stage::Peel, m.did(Stage::Cut) && m.old.peeled() >= 1.0), (Stage::Through, m.did(Stage::Peel) && m.old.wide >= crate::finish::ENOUGH)] {
            if ok && !m.did(s) {
                m.finish(s, &mut say);
            }
        }
    } else if bore && (!m.kind.cliff() || m.did(Stage::Cut)) && !m.did(Stage::Through) && (tick.is_multiple_of(90) || m.opened.is_some_and(|t| t <= tick)) {
        m.opened = None;
        let (n, mouths) = cavity(&sim.world, &m.cliff.plan);
        if !m.did(Stage::Portal) && n >= 90 && !mouths.is_empty() {
            m.mouths = mouths.clone();
            m.finish(Stage::Portal, &mut say);
        }
        let far = mouths.iter().any(|a| mouths.iter().any(|b| a.distance(*b) > 20.0));
        if far && n > 300 {
            // 新しく開いた口：はじめの口から、いちばん遠いもの
            let old = m.mouths.first().copied().unwrap_or(mouths[0]);
            if let Some(new) = mouths.iter().copied().max_by(|a, b| a.distance(old).total_cmp(&b.distance(old))) {
                let out = Dir2Bits::new(new - old);
                cue.write(Cue(Sfx::Breach(out), new));
                // 薄く残った最後の壁が、ひと息に崩れ落ちる
                for (up, r) in [(1.4, 1.9), (2.6, 1.5)] {
                    let at = new + Vec3::Y * up;
                    sim.push(0, 202, EditKind::Dig { shape: Shape::sphere(to_g(at), len_g(r)), power: 20_000, sink: Sink::Ground });
                }
            }
            m.mouths = mouths;
            m.finish(Stage::Through, &mut say);
        }
    }
    if !m.did(if bore { Stage::Through } else { Stage::Cut }) {
        return;
    }
    // 走れる道と、舗装した道を、交互に少しずつ探す
    let k = (tick % 2) as usize;
    if !m.did([Stage::Shape, Stage::Pave][k]) {
        look(&sim, m, k, &mut say);
        if k == 1 && m.did(Stage::Pave) {
            join(&mut sim, &m.cliff.plan);
        }
    }
    if !bore {
    } else if !m.did(Stage::Spray) {
        let route = if m.route.is_empty() { m.cliff.plan.iter().map(|s| s.p).collect() } else { m.route.clone() };
        crate::finish::inspect(&mut sim, &mut m.fin, &route, false);
        if m.fin.coat.share.is_some_and(|s| s >= crate::finish::ENOUGH) {
            m.finish(Stage::Spray, &mut say);
        }
    } else if !m.did(Stage::Bus) && m.fin.coat.share.is_none_or(|s| s < 0.995) {
        // 塗り残しは、ひとりでに仕上がる
        let route = m.route.clone();
        crate::finish::inspect(&mut sim, &mut m.fin, &route, true);
    }
    if m.kind.cliff() {
        let c = &m.cliff;
        let ok = [
            (Stage::Scale, !c.rocks.is_empty() && c.rocks.iter().all(|r| r.fell)),
            (Stage::Slope, m.did(Stage::Scale) && c.slope_part() >= crate::finish::ENOUGH),
            (Stage::Roll, m.fin.whole && c.rolled_part(&m.fin) >= crate::finish::ENOUGH),
            (Stage::Rail, m.fin.whole && !m.did(Stage::Rail) && c.slots(&m.fin).iter().all(|s| c.posts.contains(&s.0))),
            (Stage::Mirror, m.fin.whole && !c.bends.is_empty() && c.mirrors() >= c.bends.len()),
        ];
        for (s, _) in ok.into_iter().filter(|o| o.1) {
            if !m.did(s) {
                m.finish(s, &mut say);
            }
        }
    }
    if m.fin.whole {
        let n = m.fin.blocks().len();
        if bore && !m.did(Stage::Form) && m.fin.blocks >= n {
            m.finish(Stage::Form, &mut say);
        }
        if bore && !m.did(Stage::Lamp) && m.did(Stage::Form) && m.fin.lamps.len() >= m.fin.slots(&m.fin.blocks()).len() {
            m.finish(Stage::Lamp, &mut say);
        }
        if !m.did(Stage::Line) && m.fin.painted() >= crate::finish::ENOUGH {
            m.finish(Stage::Line, &mut say);
        }
    }
    let was = m.stage;
    m.refresh();
    if m.stage == Stage::Bus {
        // 照明が灯り終わり、押していたものを放してから、バスが来る
        let lit = m.fin.lit as usize >= m.fin.slots(&m.fin.blocks()).len();
        let busy = players.0.iter().any(|p| p.push == Some(Cart::Marker));
        if was == Stage::Bus && (m.bus > 0.0 || lit && !busy) {
            m.bus += bus_speed(m.bus) * time.delta_secs();
        }
    }
}

/// 最初の車が道の先に着いたら、開通とする。
pub fn arrive(sim: Res<Sim>, mut m: ResMut<Mission>, mut say: MessageWriter<Notice>) {
    for k in 0..m.jobs.len() {
        if m.jobs[k].did(Stage::Bus) {
            continue;
        }
        if m.jobs[k].bus <= 0.0 {
            if m.jobs[k].arrive.is_some() {
                m.jobs[k].arrive = None;
            }
            continue;
        }
        let end = match m.jobs[k].arrive {
            Some(s) => s,
            None => bus_line(&sim, &m, k).len() as f32 - 3.0,
        };
        let j = &mut m.jobs[k];
        j.arrive = Some(end);
        if j.bus >= end {
            j.done.insert(Stage::Bus);
            j.refresh();
            say.write(Notice(["開通。集落に、明かりがともりました", "開通。川沿いの道がつながりました", "開通。奥の集落に、車が来るようになりました", "開通。峠の隧道が、見通しのよい道に生まれ変わりました", "開通。里から峠まで、車で登れるようになりました"][k.min(4)].into()));
        }
    }
}

/// 道探しを進める。`k` = 0 は走れるか、1 は舗装できているか。
fn look(sim: &Sim, m: &mut Job, k: usize, say: &mut MessageWriter<Notice>) {
    if m.wait[k] > 0 {
        m.wait[k] -= 1;
        return;
    }
    let paved = k == 1;
    let Some(mut s) = m.search[k].take().or_else(|| Search::new(sim, m.place, paved)) else {
        m.wait[k] = 30;
        return;
    };
    match s.run(&sim.world, 1000) {
        None => m.search[k] = Some(s),
        Some(p) if p.is_empty() => {
            m.gaps[k] = Some(s.best.1.pos());
            m.wait[k] = 45;
            if paved {
                // 途中まででも、そこまでの道の形は決まる
                let mut road = crate::works::centre(sim, &s.trace(s.best.1));
                road.truncate(road.len().saturating_sub(2));
                m.cliff.sided(&mut road);
                m.fin.grow(road, false);
            }
        }
        Some(p) => {
            m.gaps[k] = None;
            if paved {
                let mut road = crate::works::centre(sim, &p);
                m.cliff.sided(&mut road);
                m.fin.grow(road, true);
                m.route = p;
                m.bus = 0.0;
                m.finish(Stage::Shape, say);
                m.finish(Stage::Pave, say);
            } else {
                m.route = p;
                m.finish(Stage::Shape, say);
            }
        }
    }
}

fn bus_speed(s: f32) -> f32 {
    (1.0 + s * 0.35).min(8.5)
}

/// 目標の杭と旗。山を貫く場所の、入口と出口に立てる。
fn flags(mut commands: Commands, sim: Res<Sim>, m: Res<Mission>, models: Res<Models>, mut done: Local<bool>) {
    if *done {
        return;
    }
    *done = true;
    for j in m.jobs.iter().filter(|j| j.kind.bore() && j.kind != SiteKind::Old) {
        let (a, b) = markers(&sim, j);
        let d = (b - a).with_y(0.0).normalize_or(Vec3::X);
        for (p, s) in [(a, -1.0), (b, 1.0)] {
            for side in [-4.6, 4.6] {
                // 切り立った面に張り付かないよう、足元の平らな所まで手前へ出す
                let at = |k: i32| p + d * s * (1.5 + k as f32 * 0.5) + d.cross(Vec3::Y) * side;
                let Some(q) = (0..16).map(at).find(|q| {
                    let y = |x: f32| sim.surface(q.x + d.x * x, q.z + d.z * x);
                    (y(0.6) - y(-0.6)).abs() < 0.5 && (y(0.0) - p.y).abs() < 2.5
                }) else {
                    continue;
                };
                models.spawn(&mut commands, "stake", Transform::from_xyz(q.x, sim.surface(q.x, q.z), q.z));
            }
        }
    }
}

/// 開通した道を通る車の道筋。もとの道 → 新しい道 → 先の集落。
fn bus_line(sim: &Sim, m: &Mission, k: usize) -> Vec<Vec3> {
    let road = |i: usize| sim.feat.roads[i].points.iter().map(|p| feature_point(*p)).collect::<Vec<_>>();
    let edge = sim.world.terrain.size as f32 / 4.0 - 4.0;
    let job = &m.jobs[k];
    let main = |z: f32| road(0).into_iter().rev().filter(move |p| p.z > z && p.z < edge);
    if job.kind.widen() {
        // 里 → つづら折り → 峠 → 奥の集落。まだ広げていない所は、細い旧道を通ってくる
        let one = |k: usize| if m.jobs[k].route.is_empty() { sim.feat.places[k].old.iter().map(|p| feature_point(*p)).collect::<Vec<_>>() } else { m.jobs[k].route.clone() };
        let village: Vec<Vec3> = road(2).into_iter().rev().filter(|p| p.z < 800.0).take_while(|p| p.distance(road(3)[0]) > 2.0).collect();
        let far: Vec<Vec3> = road(5).into_iter().rev().collect();
        let all: Vec<(usize, Vec<Vec3>)> = vec![(9, village), (9, road(3)), (4, one(4)), (9, road(7)), (3, one(3)), (9, road(10)), (9, far)];
        let me = all.iter().position(|p| p.0 == k).unwrap_or(0);
        // 近くから来て、すぐ先まで走る
        let flat = |v: &[(usize, Vec<Vec3>)]| v.iter().flat_map(|p| p.1.clone()).collect::<Vec<_>>();
        let (before, after) = (flat(&all[..me]), flat(&all[me + 1..]));
        let part = |v: &[Vec3], len: f32| { let mut s = 0.0; v.iter().enumerate().take_while(|(i, p)| { s += if *i > 0 { p.distance(v[i - 1]) } else { 0.0 }; s < len }).count() };
        let back: Vec<Vec3> = before.into_iter().rev().collect();
        let mut line: Vec<Vec3> = back[..part(&back, 90.0)].iter().rev().copied().collect();
        line.extend(&all[me].1);
        line.extend(&after[..part(&after, if k == 3 { 190.0 } else { 45.0 })]);
        return calm(line);
    }
    let mut line: Vec<Vec3> = match k {
        0 => {
            let branch = road(1);
            main(branch[0].z + 3.0).chain(branch).collect()
        }
        1 => main(0.0).collect(),
        // 手前の崖の道ができていれば、そこから続けて来る
        _ if m.jobs[1].did(Stage::Bus) => main(0.0).filter(|p| p.z < 620.0).chain(m.jobs[1].route.iter().copied()).chain(road(4)).collect(),
        _ => road(4),
    };
    line.extend(job.route.iter().copied());
    let far = road([2, 4, 5][k.min(2)]);
    let end = job.route.last().copied().unwrap_or(far[0]);
    let near = (0..far.len()).min_by(|a, b| far[*a].distance(end).total_cmp(&far[*b].distance(end))).unwrap_or(0);
    line.extend(far.into_iter().skip(near + 1).take([26, 99, 34][k.min(2)]));
    calm(line)
}

/// 角をならし、1m ごとの点にする。
fn calm(line: Vec<Vec3>) -> Vec<Vec3> {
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

/// 道を走る車。開通のときに来た車が、そのあとも行き来する。
#[derive(Component)]
struct Car {
    job: usize,
    line: Vec<Vec3>,
    /// 前輪、後輪の位置と、車輪の半径（m）
    axle: [f32; 3],
    /// 道の始まりから走った距離
    s: f32,
    v: f32,
    /// 終点の側から戻っているか
    back: bool,
    wait: f32,
    /// 開通のときの、初めての走りの途中か
    first: bool,
}

/// 開通のときの、最初の車。
fn bus(mut commands: Commands, m: Res<Mission>, sim: Res<Sim>, models: Res<Models>, mut cars: Query<(Entity, &mut Car)>, mut local: ResMut<crate::player::Local>, players: Res<Players>, machines: Res<crate::machines::Machines>, time: Res<Time>, mut say: MessageWriter<Notice>, mut epoch: Local<(u32, f32)>) {
    if epoch.0 != sim.epoch {
        *epoch = (sim.epoch, 0.0);
        for (e, _) in &cars {
            commands.entity(e).despawn();
        }
        return;
    }
    // 対岸からの眺めは、少し余韻を残してから戻す
    if epoch.1 > 0.0 {
        epoch.1 -= time.delta_secs();
        if epoch.1 <= 0.0
            && let Some(f) = local.fly.take()
        {
            local.blend = Some((f.view(), 0.0));
        }
    }
    for k in 0..m.jobs.len() {
        let (on, first) = (m.jobs[k].bus > 0.0 || m.jobs[k].did(Stage::Bus), !m.jobs[k].did(Stage::Bus));
        let mut have = cars.iter_mut().find(|c| c.1.job == k);
        if !on {
            if let Some((e, _)) = have {
                commands.entity(e).despawn();
            }
            continue;
        }
        if let Some((_, c)) = &mut have {
            if c.first {
                c.s = m.jobs[k].bus;
                c.v = bus_speed(c.s);
                if !first {
                    (c.first, c.wait) = (false, 14.0);
                    if matches!(m.jobs[k].kind, SiteKind::Cliff | SiteKind::Bends) {
                        epoch.1 = 3.0;
                    }
                }
            }
            continue;
        }
        let line = bus_line(&sim, &m, k);
        let small = m.jobs[k].kind == SiteKind::Cliff || m.jobs[k].kind.widen();
        let e = models.spawn(&mut commands, if small { "truck" } else { "bus" }, Transform::from_translation(line[0]));
        let (x, y, z) = if small { (0.54, 0.74, -1.75) } else { (0.82, 0.86, -3.7) };
        for x in [-x, x] {
            let mut l = commands.spawn((
                SpotLight { intensity: 90_000.0, color: Color::srgb(1.0, 0.93, 0.8), range: 55.0, inner_angle: 0.15, outer_angle: 0.6, shadow_maps_enabled: false, ..default() },
                Transform::from_xyz(x, y, z).looking_to(Vec3::new(0.0, -0.07, -1.0), Vec3::Y),
                ChildOf(e),
            ));
            if x < 0.0 {
                l.insert((VolumetricLight, crate::site::Beam(2)));
            }
        }
        let axle = if small { [0.985, 0.985, 0.272] } else { [2.3, 2.1, 0.42] };
        // 読み込んだときは、道の先で待っているところから始める
        let s = if first { 0.0 } else { line.len() as f32 - 3.0 };
        commands.entity(e).insert(Car { job: k, line, axle, s, v: 0.0, back: false, wait: 8.0 + k as f32 * 9.0, first });
        // 崖の道は、対岸から見渡す
        if first && small && k == m.now && m.jobs[k].kind != SiteKind::Old {
            let (at, to) = crate::photo::spot(&sim, &m.jobs[k]);
            if let Some(me) = players.0.iter().find(|p| p.id == local.id) {
                local.blend = Some((me.view(&sim, &machines, 1.0), 0.0));
                local.fly = Some(crate::player::Fly::toward(at, to));
                say.write(Notice(if m.jobs[k].kind == SiteKind::Bends { "里のほうから、最初の車を見送る。Tab で戻る" } else { "対岸から、最初の車を見送る。Tab で戻る" }.into()));
            }
        }
    }
}

/// 車を道に沿って動かす。
fn traffic(m: Res<Mission>, sim: Res<Sim>, time: Res<Time>, mut cars: Query<(&mut Car, &crate::props::Parts, &mut Transform)>, mut parts: Query<&mut Transform, Without<Car>>) {
    let dt = time.delta_secs().min(0.1);
    if sim.paused {
        return;
    }
    for (mut c, p, mut t) in &mut cars {
        let c = &mut *c;
        let last = c.line.len() as f32 - 3.0;
        if m.jobs.get(c.job).is_none_or(|j| j.did(Stage::Bus)) {
            // 開通のあと。端で少し休んでは、行ったり来たりする
            let left = if c.back { c.s } else { last - c.s };
            if c.wait > 0.0 {
                c.wait -= dt;
                c.v = 0.0;
                if c.wait <= 0.0 && left < 1.0 {
                    c.back = !c.back;
                }
            } else {
                c.v += (9.0f32.min((left * 2.4).sqrt() + 0.3) - c.v) * (dt * 0.9).min(1.0);
                c.s += c.v * dt * if c.back { -1.0 } else { 1.0 };
                if left < 0.6 {
                    c.wait = 18.0 + (c.s as i32 % 7) as f32 * 3.0;
                }
            }
        }
        let s = c.s.clamp(0.0, last);
        let way = if c.back { -1.0 } else { 1.0 };
        let at = |s: f32| {
            let s = s.clamp(0.0, last + 1.0);
            let k = s as usize;
            let q = c.line[k].lerp(c.line[k + 1], s.fract());
            // 路面のわずかな凹凸を拾いすぎないよう、道の高さと地面の高さをまぜる
            q.with_y(sim.ground(q + Vec3::Y * 0.8))
        };
        let [a, b, r] = c.axle;
        let (front, rear) = (at(s + a * way), at(s - b * way));
        // 左側を走る。せまい道では真ん中寄り
        let off = (front - rear).with_y(0.0).normalize_or(Vec3::NEG_Z).cross(Vec3::Y) * if m.jobs.get(c.job).is_some_and(|j| j.kind.cliff()) { -0.5 } else { -1.2 };
        let (front, rear) = (front + off, rear + off);
        let mid = rear.lerp(front, b / (a + b));
        let want = Transform::from_translation(mid).looking_at(front + (front - rear), Vec3::Y);
        t.translation = if t.translation.distance(want.translation) > 3.0 {
            want.translation
        } else {
            let flat = t.translation.lerp(want.translation, if c.wait > 0.0 { 0.03 } else { 1.0 });
            Vec3::new(flat.x, t.translation.y + (want.translation.y - t.translation.y) * 0.2, flat.z)
        };
        t.rotation = t.rotation.slerp(want.rotation, if c.wait > 0.0 { 0.03 } else { 0.2 });
        for (n, e) in p.0.iter().filter(|(n, _)| n.starts_with("wheel_")) {
            if let Ok(mut w) = parts.get_mut(*e) {
                let steer = if n.starts_with("wheel_0") {
                    let f = (at(s + (a + 2.7) * way) - at(s + a * way)) * way;
                    let b = (at(s + a * way) - at(s - b * way)) * way;
                    crate::machines::wrap(f32::atan2(-f.x, -f.z) - f32::atan2(-b.x, -b.z)) * 0.8
                } else {
                    0.0
                };
                w.rotation = Quat::from_rotation_y(steer) * Quat::from_rotation_x(-s * way / r);
            }
        }
    }
}

/// 開通したら夕方になり、道が増えるほど灯りも増える。
fn village_life(m: Res<Mission>, mut life: ResMut<VillageLight>, mut sky: ResMut<Sky>, time: Res<Time>, mut evening: Local<Option<usize>>) {
    let want = [0.4, 1.0, 1.25, 1.5, 1.6, 1.7][m.opened().min(5)];
    life.life += (want - life.life) * (time.delta_secs() * 0.4).min(1.0);
    // 川沿いの道は、対岸からよく見えるよう、まだ明るいうちに
    let (from, to) = if m.kind == SiteKind::Cliff { (15.6, 17.0) } else { (18.2, 19.2) };
    if m.stage == Stage::Bus && *evening != Some(m.now) {
        *evening = Some(m.now);
        sky.hour = from;
        sky.speed = 0.75 / 60.0;
    }
    if *evening == Some(m.now) && sky.hour >= to {
        sky.speed = 0.0;
    }
    if m.stage < Stage::Bus {
        *evening = None;
    }
}
