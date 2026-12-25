//! 崖の道の仕事：山側を切る、浮いた石を落とす、法面を網や吹き付けで守る、転圧、ガードレールの杭。
//!
//! 進み具合は [`Cliff`] に入れ、依頼と一緒に保存する。地形を変えるのは、ほかと同じく命令だけ。

use crate::finish::{Bits, Cue, Finish, Sfx, TICK, at, project};
use crate::ground::{GroundMaterials, Sprayed};
use crate::machines::{Kind, Machines};
use crate::mission::{Mission, Stage};
use crate::player::{Placed, Player, Players, Tool};
use crate::props::{Models, PropMat};
use crate::sim::{Sim, dir_g, len_g, to_g};
use crate::works::{Frame, Shape as Form, Sta};
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use serde::{Deserialize, Serialize};
use sim_core::{EditKind, Shape, Sink, worldgen::SiteKind};
use std::collections::{BTreeMap, BTreeSet};

const DT: f32 = 1.0 / 60.0;
/// 道の中心から、切った斜面の足元まで（m）
pub const TOE: f32 = 3.35;
/// 斜面を 1m 上がるごとに、山へ入る長さ（m）
pub const LEAN: f32 = 0.32;
/// 法面の1列の幅（m）
pub const COL: f32 = 3.0;
/// 網を留める留め具の数
pub const PINS: u8 = 3;
/// ガードレールの支柱の間隔（m）
pub const POST: f32 = 3.0;
/// 道具が斜面に届く距離（m）
const FAR: f32 = 15.0;

/// 浮いた石。
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Rock {
    pub at: Vec3,
    pub yaw: f32,
    pub size: f32,
    /// 落ちたか
    pub fell: bool,
    #[serde(skip)]
    pub poke: f32,
}

/// 法面の1列。道に沿って [`COL`] の幅を持つ。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Col {
    /// 斜面の点。足元から上へ、およそ 1m ごと
    pub pts: Vec<Vec3>,
    /// 山から道へ向かう、水平の向き
    pub out: Vec3,
    /// 網の垂れ具合（0〜1）と、打った留め具
    pub net: f32,
    pub pins: u8,
    /// 吹き付けた段
    pub sprayed: u16,
}
impl Col {
    pub fn rows(&self) -> usize {
        self.pts.len().saturating_sub(1)
    }
    pub fn netted(&self) -> bool {
        self.net >= 1.0 && self.pins >= PINS
    }
    fn covered(&self) -> usize {
        if self.netted() { self.rows() } else { self.sprayed.count_ones() as usize }
    }
    /// 段の真ん中。
    pub fn mid(&self, k: usize) -> Vec3 {
        (self.pts[k] + self.pts[k + 1]) / 2.0
    }
    pub fn along(&self) -> Vec3 {
        Vec3::Y.cross(self.out)
    }
}

/// 折り返し。`s` は曲がりのいちばん奥の距離、`out` は外側（1 = 右）。
#[derive(Clone, Copy, Debug)]
pub struct Bend {
    pub s: f32,
    pub out: f32,
    /// カーブミラーを立てる所と、鏡の向き
    pub at: Vec3,
    pub look: Vec3,
}
/// カーブミラーの番号は、支柱と同じ集まりの中で、ここから始める
pub const MIRROR: u32 = 9000;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cliff {
    pub rocks: Vec<Rock>,
    pub cols: Vec<Col>,
    /// 転圧した所。左、中央、右
    pub rolled: [Bits; 3],
    pub posts: BTreeSet<u32>,
    /// 法面の列を決めたか。低い切り口ばかりなら、列はないこともある
    #[serde(default)]
    pub laid: bool,
    /// おすすめの道筋。1m ごと
    #[serde(skip)]
    pub plan: Vec<Sta>,
    /// つづら折りの折り返し。ほかの道では空
    #[serde(skip)]
    pub bends: Vec<Bend>,
    #[serde(skip)]
    pub kind: SiteKind,
    /// 切れた割合と、まだ切れていない所
    #[serde(skip)]
    pub cut: f32,
    /// 工事を始める前から開いていた割合
    #[serde(default)]
    pub from: Option<f32>,
    #[serde(skip)]
    pub uncut: Option<Vec3>,
    /// つづら折りで切った土を積む、ふもとの低い所
    #[serde(default)]
    pub dump: Option<[Vec3; 2]>,
    /// 打っている途中の杭
    #[serde(skip)]
    pub driving: Option<(u32, f32)>,
    #[serde(skip)]
    beat: f32,
}

/// おすすめの道筋。真ん中の高さと、山の中かどうか。
pub fn plan(sim: &Sim, place: usize) -> Vec<Sta> {
    let kind = sim.feat.places[place].kind;
    let line: Vec<Vec3> = sim.feat.places[place].line.iter().map(|p| crate::sim::feature_point(*p)).collect();
    // 粗い点のままならすと曲がりが山へ寄るので、先に 1m ごとに分ける
    let fine: Vec<Vec3> = line.windows(2).flat_map(|w| { let n = w[0].distance(w[1]).ceil().max(1.0) as usize; (0..n).map(move |k| w[0].lerp(w[1], k as f32 / n as f32)) }).chain(line.last().copied()).collect();
    let p = crate::works::even(&fine);
    let n = p.len();
    let mut s = 0.0;
    let mut out: Vec<Sta> = (0..n)
        .map(|i| {
            if i > 0 {
                s += (p[i] - p[i - 1]).with_y(0.0).length();
            }
            let d = (p[(i + 1).min(n - 1)] - p[i.saturating_sub(1)]).with_y(0.0).normalize_or(Vec3::X);
            Sta { p: p[i], d, half: 2.75, s, covered: kind != SiteKind::Bends && sim.base_height(p[i].x, p[i].z) > p[i].y + 8.5, side: 1.0 }
        })
        .collect();
    // 山の中の区間に開いた短い切れ目や、外の区間にある短い出っぱりは、まわりに合わせる
    let raw: Vec<bool> = out.iter().map(|s| s.covered).collect();
    for i in 0..n {
        let near = &raw[i.saturating_sub(6)..(i + 7).min(n)];
        out[i].covered = near.iter().filter(|c| **c).count() * 2 > near.len();
    }
    // つづら折りでは、段ごとに山の側が入れ替わる
    if kind == SiteKind::Bends {
        let lean: Vec<f32> = out.iter().map(|q| { let h = |k: f32| { let v = q.p + q.right() * k; sim.base_height(v.x, v.z) }; (h(7.0) + h(4.5) - h(-7.0) - h(-4.5)).clamp(-3.0, 3.0) }).collect();
        for i in 0..n {
            out[i].side = if lean[i.saturating_sub(7)..(i + 8).min(n)].iter().sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
        }
    }
    out
}

/// 道の曲がり。前後 5m の向きの変わりを、右回りを正とした角度で返す。
pub fn bend(road: &[Sta], s: f32) -> f32 {
    let (Some(a), Some(b)) = (at(road, s - 5.0), at(road, s + 5.0)) else { return 0.0 };
    b.d.dot(a.right()).atan2(b.d.dot(a.d))
}
/// 折り返しの途中か。
fn tight(road: &[Sta], s: f32) -> bool {
    bend(road, s).abs() > 0.62
}
/// 折り返しを探す。30m の間に向きがほとんど逆になる所。
fn hairpins(road: &[Sta]) -> Vec<Bend> {
    let len = road.last().map_or(0.0, |q| q.s);
    let turn = |s: f32| (-2..=2).map(|k| bend(road, s + k as f32 * 6.0)).sum::<f32>() * 0.6;
    let mut out: Vec<Bend> = Vec::new();
    let mut s = 14.0;
    while s < len - 14.0 {
        let t = turn(s);
        if t.abs() > 2.0 && (1..=12).all(|k| turn(s - k as f32).abs() <= t.abs() && turn(s + k as f32).abs() <= t.abs()) && out.last().is_none_or(|b| s - b.s > 20.0) {
            let Some(q) = at(road, s) else { break };
            let out_ = -t.signum();
            // 鏡は、折り返しの中を向く
            out.push(Bend { s, out: out_, at: q.p + q.right() * out_ * 3.7, look: -q.right() * out_ });
        }
        s += 1.0;
    }
    out
}

/// 対岸から道を見渡す、目と狙いの位置。
pub fn across(sim: &Sim, p: &[Sta]) -> (Vec3, Vec3) {
    let q = p[p.len() * 2 / 3];
    let far = |d: f32| q.p - q.up() * d + Vec3::Y * 9.0;
    let at = (30..60).step_by(4).map(|d| far(d as f32)).find(|v| sim.surface(v.x, v.z) > q.p.y - 2.0).unwrap_or(far(40.0));
    (at.with_y((sim.surface(at.x, at.z) + 9.0).max(q.p.y + 9.0)), q.p - Vec3::Y)
}

impl Cliff {
    /// 場所の計画を読み込む。
    pub fn adopt(&mut self, sim: &Sim, place: usize) {
        self.kind = sim.feat.places[place].kind;
        self.plan = plan(sim, place);
        self.bends = if self.kind == SiteKind::Bends { hairpins(&self.plan) } else { vec![] };
    }
    /// 舗装した道の点に、計画の山の側を写す。
    pub fn sided(&self, road: &mut [Sta]) {
        if self.kind == SiteKind::Bends {
            for q in road {
                q.side = self.plan.iter().min_by(|a, b| a.p.distance_squared(q.p).total_cmp(&b.p.distance_squared(q.p))).map_or(1.0, |p| p.side);
            }
        }
    }
    /// 立てたカーブミラーの数。
    pub fn mirrors(&self) -> usize {
        self.posts.range(MIRROR..).count()
    }
    /// 打ったガードレールの支柱の数。
    pub fn rails(&self) -> usize {
        self.posts.range(..MIRROR).count()
    }
    /// 切る所の点か。端は、もとの道につながっている。
    fn open(&self, q: &Sta) -> bool {
        !q.covered && q.s > 2.0 && self.plan.last().is_some_and(|l| q.s < l.s - 2.0)
    }
    /// どこまで切れたかを調べる。
    fn measure(&mut self, sim: &Sim) {
        let (mut all, mut ok, mut left) = (0, 0, None);
        // 山を貫く道では、坑口の手前まで。先は、掘り抜いてから続きを切る
        let end = self.plan.iter().find(|q| q.covered).map_or(f32::MAX, |q| q.s - 3.0);
        for q in self.plan.iter().filter(|q| self.open(q) && q.s < end) {
            all += 1;
            // 旧道は、もともと半分ほど開いている。広げた道の、山側の端まで調べる
            let to = if self.kind == SiteKind::Bends { [0.4, 1.6, 2.6] } else if self.kind.widen() { [0.4, 2.0, 3.0] } else { [-1.2, 0.4, 2.0] };
            if to.iter().all(|k| { let v = q.p + q.up() * *k; sim.surface(v.x, v.z) < q.p.y + 0.75 }) {
                ok += 1;
            } else if left.is_none() {
                left = Some(q.p);
            }
        }
        self.cut = if all == 0 { 1.0 } else { ok as f32 / all as f32 };
        self.from.get_or_insert(self.cut);
        self.uncut = left;
    }
    pub fn slope_part(&self) -> f32 {
        let all: usize = self.cols.iter().map(Col::rows).sum();
        if all == 0 { f32::from(self.laid) } else { self.cols.iter().map(Col::covered).sum::<usize>() as f32 / all as f32 }
    }
    pub fn rolled_part(&self, f: &Finish) -> f32 {
        let n = f.ticks();
        if n == 0 { 0.0 } else { self.rolled.iter().map(|l| l.count(n)).sum::<usize>() as f32 / (n * 3) as f32 }
    }
    /// 斜面の `x`（道の中心から山側へ）で、高さが `y` を超える所。
    fn face(sim: &Sim, q: &Sta, y: f32) -> Option<Vec3> {
        (0..90).map(|k| q.p + q.up() * (2.4 + k as f32 * 0.15)).find(|v| sim.surface(v.x, v.z) > y).map(|v| v.with_y(y))
    }
    /// 浮いた石の場所を決める。切り終えた斜面の上に置く。
    fn lay_rocks(&mut self, sim: &Sim) {
        let seed = sim.world.cfg.seed;
        let list: Vec<Sta> = self.plan.iter().copied().filter(|q| self.open(q) && q.s > 8.0 && !tight(&self.plan, q.s)).collect();
        // つづら折りの切り口は低い
        let low = self.kind == SiteKind::Bends;
        let r = |i: usize, k: i32| crate::foliage::rnd(i as i32, 77, seed as i32 ^ k);
        let n = (list.len() / if low { 26 } else { 11 }).clamp(4, 14);
        self.rocks = (0..n)
            .filter_map(|i| {
                let q = list[((i as f32 + 0.15 + r(i, 1) * 0.7) * list.len() as f32 / n as f32) as usize];
                let y = q.p.y + if low { 1.5 + r(i, 2) * 1.6 } else { 2.3 + r(i, 2) * 4.2 };
                // ゆるい斜面では、同じ高さでも道から遠い。道から突いて届く所まで下げる
                let at = [1.0, 0.75, 0.55, 0.4].iter().filter_map(|k| Self::face(sim, &q, q.p.y + (y - q.p.y) * k)).find(|v| v.distance(q.p) < 7.6)?;
                Some(Rock { at: at + q.up() * 0.24 * (0.8 + r(i, 4) * 0.7), yaw: r(i, 3) * 6.2, size: 0.8 + r(i, 4) * 0.7, fell: false, poke: 0.0 })
            })
            .collect();
    }
    /// 法面の列を決める。足元から、斜面がゆるくなる所か、10m ほど上まで。
    fn lay_cols(&mut self, sim: &Sim) {
        let len = self.plan.last().map_or(0.0, |s| s.s);
        let mut s = 2.0 + COL / 2.0;
        self.cols.clear();
        self.laid = true;
        while s < len - 2.0 {
            let Some(q) = at(&self.plan, s) else { break };
            s += COL;
            let near = self.plan.iter().find(|p| p.s >= q.s).is_some_and(|p| p.covered);
            if near || self.kind == SiteKind::Bends && tight(&self.plan, q.s) {
                continue;
            }
            let Some(foot) = Self::face(sim, &q, q.p.y + 0.7) else { continue };
            let up = |v: Vec3| v.with_y(sim.surface(v.x, v.z));
            let mut pts = vec![foot];
            let mut last = foot;
            for k in 1..160 {
                let v = up(foot + q.up() * k as f32 * 0.08);
                if v.distance(last) >= 1.0 {
                    // 上がり方がゆるくなったら、そこが法面の肩
                    let rise = (v.y - last.y) / v.distance(last);
                    // 旧道の山側はゆるい所がある。道から届かないほど奥までは守らない
                    let deep = self.kind.widen() && v.with_y(0.0).distance(q.p.with_y(0.0)) > 9.5;
                    if (rise < 0.5 && pts.len() > 2) || v.y > q.p.y + 10.5 || pts.len() > 13 || deep {
                        break;
                    }
                    // 一度に大きく上がったところは、段を分ける
                    let n = v.distance(last).round().max(1.0) as usize;
                    for i in 1..=n {
                        pts.push(last.lerp(v, i as f32 / n as f32));
                    }
                    last = v;
                }
            }
            pts.truncate(15);
            // つづら折りは長いので、低い切り口は守らなくてよい
            if pts.len() >= if self.kind == SiteKind::Bends { 5 } else { 3 } {
                self.cols.push(Col { pts, out: -q.up(), ..default() });
            }
        }
    }
    /// ガードレールの支柱を立てる所：番号、位置、道の側への向き。
    pub fn slots(&self, f: &Finish) -> Vec<(u32, Vec3, Vec3)> {
        let n = ((f.len() - 1.0) / POST).max(0.0) as u32;
        (0..n)
            .filter_map(|k| {
                let q = at(&f.road, 1.0 + k as f32 * POST)?;
                let near = f.road.iter().find(|p| p.s >= q.s).is_some_and(|p| p.covered);
                // つづら折りでは、折り返しの外側の、下りに面したほうだけ
                let side = if self.kind == SiteKind::Bends {
                    let (s, _) = project(&self.plan, q.p)?;
                    -self.bends.iter().find(|b| (-17.0..3.0).contains(&(s - b.s)))?.out
                } else {
                    q.side
                };
                (!near).then(|| (k, q.p - q.right() * side * (q.half.clamp(2.2, 3.0) + 0.28), q.right() * side))
            })
            .collect()
    }
}

impl Cliff {
    /// カーブミラーを立てる所。舗装がそこまで来ている分だけ。
    pub fn mirror_slots(&self, f: &Finish) -> Vec<(u32, Vec3, Vec3)> {
        let near = |b: &Bend| f.road.iter().any(|q| q.p.with_y(0.0).distance(b.at.with_y(0.0)) < 9.0);
        self.bends.iter().enumerate().filter(|(_, b)| near(b)).map(|(k, b)| (MIRROR + k as u32, b.at, b.look)).collect()
    }
}

/// 支柱の土台の天端。道の面からの高さ（m）
const CURB: f32 = -0.03;
/// 支柱の足元。外が谷になっている所では、土台の上に立つ。
fn foot(sim: &Sim, p: Vec3) -> Vec3 {
    p.with_y(sim.surface(p.x, p.z).max(p.y + CURB))
}

/// いちばん近づくところの、線からの離れと、線に沿った距離。
fn miss(eye: Vec3, look: Vec3, p: Vec3) -> (f32, f32) {
    let v = p - eye;
    let t = v.dot(look);
    ((v - look * t).length(), t)
}

/// 60Hz の刻みで進める。掘る、打つ、張る、締める。
#[allow(clippy::too_many_arguments)]
pub fn work(mut sim: ResMut<Sim>, mut mission: ResMut<Mission>, mut players: ResMut<Players>, mut machines: ResMut<Machines>, mut placed: ResMut<Placed>, mut cue: MessageWriter<Cue>) {
    if sim.paused {
        return;
    }
    let now = mission.now;
    let job = &mut mission.jobs[now];
    let place = job.place;
    let c = &mut job.cliff;
    if c.plan.is_empty() {
        c.adopt(&sim, place);
    }
    if !job.kind.cliff() {
        return;
    }
    let (did, f) = (&job.done, &mut job.fin);
    let tick = sim.world.tick;
    if !did.contains(&Stage::Cut) && tick.is_multiple_of(30) {
        c.measure(&sim);
    }
    if c.kind == SiteKind::Bends && c.dump.is_none() && !did.contains(&Stage::Cut) {
        c.dump = crate::old::terrace(&sim, place, &c.plan.iter().map(|q| q.p).collect::<Vec<_>>(), 44.0, 8.0);
    }
    if c.kind == SiteKind::Old && job.old.dump.is_none() && machines.0.iter().any(|m| m.kind == Kind::Digger && m.working > 0.3) {
        job.old.dump = crate::old::valley(&sim, place, &c.plan.iter().map(|q| q.p).collect::<Vec<_>>(), 4800.0);
    }
    bench(&mut sim, place, c, job.old.dump, &players, &machines, &mut placed);
    // 道の形ができたら、ベルトの出口を谷の下へ離す。型枠を張るときに削った岩が、できた道に積もらないように
    let digging = players.0.iter().filter_map(|p| machines.0.get(p.on?)).any(|m| m.kind == Kind::Digger);
    if did.contains(&Stage::Shape)
        && job.kind.bore()
        && !digging
        && tick.is_multiple_of(60)
        && let Some(q) = at(&c.plan, c.plan.iter().find(|q| q.covered).map_or(20.0, |q| q.s - 9.0))
    {
        let low = |v: &Vec3| sim.surface(v.x, v.z);
        let far = (11..19).map(|k| q.p - q.up() * k as f32).min_by(|a, b| low(a).total_cmp(&low(b))).unwrap_or(q.p);
        let to = far.with_y(low(&far).max(q.p.y - 4.0) + 1.5);
        // 道に近いときだけ動かす。プレイヤーが離れた所に決めた出口は、そのまま使う
        if placed.outlet == 0 && project(&c.plan, placed.outlets[0]).is_some_and(|(s, lat)| lat.abs() < 9.0 && s > -5.0) {
            placed.outlets[0] = to;
        }
    }
    if did.contains(if job.kind.bore() { &Stage::Shape } else { &Stage::Cut }) && c.rocks.is_empty() {
        c.lay_rocks(&sim);
    }
    if did.contains(&Stage::Scale) && !c.laid {
        c.lay_cols(&sim);
    }
    c.beat = (c.beat - DT).max(0.0);
    c.driving = c.driving.filter(|_| players.0.iter().any(|p| p.input.primary));
    let mut slots = if did.contains(&Stage::Rail) { vec![] } else { c.slots(f) };
    if !did.contains(&Stage::Mirror) {
        slots.extend(c.mirror_slots(f));
    }
    for p in players.0.iter_mut().filter(|p| p.push.is_none()) {
        let i = p.input;
        let lift = p.on.filter(|k| machines.0.get(*k).is_some_and(|m| m.kind == Kind::Lift));
        if p.on.is_some() && lift.is_none() {
            continue;
        }
        // 浮いた石を突く。手持ちでも、かごの上からでも
        if i.primary && (lift.is_some() || p.tool == Tool::Drill) {
            let hit = c.rocks.iter_mut().filter(|r| !r.fell).map(|r| (miss(i.eye, i.look, r.at), r)).filter(|((d, t), r)| *d < 0.4 + r.size * 0.5 && *t > 0.3 && *t < 10.0).min_by(|a, b| a.0.0.total_cmp(&b.0.0));
            if let Some((_, r)) = hit {
                r.poke += DT / 0.75;
                p.drilling = Some(r.at);
                if r.poke >= 1.0 {
                    r.fell = true;
                    cue.write(Cue(Sfx::Drop, r.at));
                }
                continue;
            }
        }
        // 法面
        let net = lift.is_some_and(|k| !machines.0[k].auto_level);
        // 外からの視点では、目がかごより後ろにある分だけ遠くまで届く
        let far = FAR + if lift.is_some() && p.outside[Kind::Lift as usize] { 9.0 } else { 0.0 };
        if i.primary && net {
            let best = c
                .cols
                .iter()
                .enumerate()
                .filter(|(_, q)| !q.netted() && !(q.net > 0.0 && q.net < 1.0))
                .filter_map(|(k, q)| q.pts.iter().map(|v| miss(i.eye, i.look, *v)).filter(|(_, t)| *t > 0.5 && *t < far).map(|m| m.0).min_by(f32::total_cmp).map(|m| (m, k)))
                .filter(|m| m.0 < 1.7)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, k)) = best {
                let q = &mut c.cols[k];
                if q.net == 0.0 {
                    q.net = 0.001;
                    cue.write(Cue(Sfx::Clunk, q.pts[q.pts.len() - 1]));
                } else if c.beat <= 0.0 {
                    q.pins += 1;
                    c.beat = 0.26;
                    let n = q.pts.len() - 1;
                    cue.write(Cue(Sfx::Drive, q.pts[[n, n / 2, 0][(q.pins as usize - 1).min(2)]]));
                }
            }
        }
        let wet = if let Some(k) = lift.filter(|_| i.primary && !net && i.hit && i.eye.distance(i.aim) < far) {
            machines.0[k].spraying = Some(i.aim);
            Some((i.aim, 1.7))
        } else if lift.is_none() {
            p.spraying.map(|a| (a, p.radius + 0.9))
        } else {
            None
        };
        if let Some((a, r)) = wet {
            for q in &mut c.cols {
                if q.pts[0].with_y(0.0).distance(a.with_y(0.0)) > 9.0 {
                    continue;
                }
                for k in 0..q.rows() {
                    let v = q.mid(k) - a;
                    if v.dot(q.along()).abs() < COL * 0.5 + r * 0.35 && (v - q.along() * v.dot(q.along())).length() < r {
                        q.sprayed |= 1 << k;
                    }
                }
            }
        }
        // 杭を打つ
        if i.primary && lift.is_none() && p.tool == Tool::Fit && !slots.is_empty() {
            let best = slots.iter().filter(|s| !c.posts.contains(&s.0)).map(|s| (miss(i.eye, i.look, s.1 + Vec3::Y * 0.4), s)).filter(|((d, t), _)| *d < 1.0 && *t > 0.3 && *t < 7.5).min_by(|a, b| a.0.0.total_cmp(&b.0.0));
            if let Some((_, s)) = best {
                let was = c.driving.filter(|d| d.0 == s.0).map_or(0.0, |d| d.1);
                let to = was + DT / 0.62;
                // 2回打って入れる
                if was < 0.5 && to >= 0.5 || to >= 1.0 {
                    cue.write(Cue(Sfx::Drive, s.1));
                }
                c.driving = Some((s.0, to));
                if to >= 1.0 {
                    c.posts.insert(s.0);
                    c.driving = None;
                }
            }
        }
    }
    for q in c.cols.iter_mut().filter(|q| q.net > 0.0 && q.net < 1.0) {
        q.net = (q.net + DT * (0.35 + q.net * 1.6)).min(1.0);
        if q.net >= 1.0 {
            cue.write(Cue(Sfx::Clunk, q.pts[0]));
        }
    }
    // 転圧
    for m in machines.0.iter().filter(|m| m.kind == Kind::Roller && m.driver.is_some() && m.speed.abs() > 0.1) {
        for z in [-1.12, 1.12] {
            let q = m.pose.at().transform_point(Vec3::new(0.0, 0.0, z));
            let Some((s, lat)) = project(&f.road, q).filter(|(s, l)| *s > -0.5 && *s < f.len() + 0.5 && l.abs() < 4.0) else { continue };
            for (k, mid) in [-1.75, 0.0, 1.75].iter().enumerate() {
                let i = (s / TICK).max(0.0) as usize;
                // 坑内は壁が近く、端まで寄れないので、その分だけ広く締まる
                let wide = if f.road.iter().find(|p| p.s >= s).is_some_and(|p| p.covered) { 1.45 } else { 0.98 };
                if (lat - mid).abs() < wide {
                    let fresh = (i.saturating_sub(1)..=i + 1).any(|i| i < f.ticks() && !c.rolled[k].get(i));
                    for i in i.saturating_sub(1)..=i + 1 {
                        c.rolled[k].set(i);
                    }
                    if fresh {
                        f.touched.push((s - 0.5, s + 0.5));
                    }
                }
            }
        }
    }
    // 9割できたら、残りはひとりでに仕上がる
    if did.contains(&Stage::Slope)
        && tick.is_multiple_of(8)
        && let Some(q) = c.cols.iter_mut().find(|q| q.covered() < q.rows())
    {
        let k = (0..q.rows()).find(|k| q.sprayed >> k & 1 == 0).unwrap_or(0);
        q.sprayed |= 1 << k;
    }
    if did.contains(&Stage::Roll) {
        for l in &mut c.rolled {
            if let Some(i) = (0..f.ticks()).find(|i| !l.get(*i)) {
                (i..(i + 3).min(f.ticks())).for_each(|j| l.set(j));
                f.touched.push((i as f32 * TICK, (i + 3) as f32 * TICK));
            }
        }
    }
}

/// 掘削機が崖を進む間、上の岩を勾配どおりに切りそろえ、出た土を谷側へ落とす。
fn bench(sim: &mut Sim, place: usize, c: &Cliff, valley: Option<Vec3>, players: &Players, machines: &Machines, placed: &mut Placed) {
    for p in &players.0 {
        let Some((id, m)) = p.on.and_then(|i| Some((i, machines.0.get(i)?))).filter(|(_, m)| m.kind == Kind::Digger) else { continue };
        let f = m.forward();
        let Some((s, lat)) = project(&c.plan, m.pose.pos + f * 1.6) else { continue };
        let Some(q) = at(&c.plan, s).filter(|_| lat.abs() < 5.0) else { continue };
        let inside = c.plan.iter().find(|p| p.s >= s).is_some_and(|p| p.covered);
        if inside || !(-6.0..c.plan.last().map_or(0.0, |l| l.s) + 4.0).contains(&s) || (m.pose.pos.y - q.p.y).abs() > 4.0 {
            continue;
        }
        // 道の高さまで積もった所を避けて、谷の側へ落とす
        let back = m.pose.pos - f * 3.0;
        // 置き場には落とさない
        let y = &sim.feat.places[place].yard;
        let h = sim.feat.places[place].yard_half;
        let yard = |v: &Vec3| { let d = *v - crate::sim::feature_point(*y); d.x.abs() < h[0] as f32 / 1024.0 + 2.5 && d.z.abs() < h[1] as f32 / 1024.0 + 2.5 };
        // 折り返しでは山の側が入れ替わるので、両側を切る
        let turning = c.kind == SiteKind::Bends && tight(&c.plan, s + 1.0);
        let r = c.bends.iter().find(|b| turning && (-18.0..3.0).contains(&(s - b.s))).map_or(q.up(), |b| q.right() * -b.out);
        let lat = lat * r.dot(q.right()).signum();
        // つづら折りでは、脇へ落とすと下の段の道に積もる。道沿いのベルトで、ふもとへ流す
        // 古い隧道の坑口の近くでは、坑口を埋めないように、坑内の土と同じ谷へ送る
        let away = valley.filter(|_| c.plan.iter().any(|p| p.covered && (p.s - s).abs() < 25.0));
        let drop = if let Some([a, b]) = c.dump {
            a.lerp(b, (s / c.plan.last().map_or(1.0, |l| l.s)).clamp(0.0, 1.0))
        } else if let Some(v) = away {
            v
        } else {
            [-4.4, -5.8, -7.6, -9.6, -12.0].map(|k| back + r * (k - lat)).into_iter().find(|v| sim.surface(v.x, v.z) < q.p.y - 0.35 && !yard(v)).unwrap_or(back - r * (13.0 + lat))
        };
        let to = if c.dump.is_some() || away.is_some() { drop } else { drop.with_y(q.p.y + 1.6) };
        if placed.outlet != 0 || placed.outlets[0].distance(to) > 1.0 || placed.gone != 0.0 {
            (placed.outlet, placed.gone, placed.told, placed.swing) = (0, 0.0, true, Vec3::ZERO);
            placed.outlets[0] = to;
        }
        if !p.input.primary || m.working < 0.4 {
            continue;
        }
        // 切り終わりの先まで、もとの道は削らない
        let ends = s > 0.5 && c.plan.last().is_some_and(|l| s < l.s - 0.5);
        if !ends {
            continue;
        }
        let who = p.id;
        let floor = q.p + Vec3::Y * 0.03;
        let grade = at(&c.plan, s + 1.0).map_or(0.0, |n| n.p.y - q.p.y);
        let az = dir_g(Vec3::new(q.d.x, grade, q.d.z).normalize());
        // 大きな形の計算は重いので、床と斜面を2刻みおきに交互に削り、その分だけ強くする
        const TURN: u32 = 4;
        let power = 520 * TURN as u16;
        let turn = sim.world.tick % TURN;
        // 道の幅の上を、すっかり開ける
        // つづら折りの斜面は土が多く、切った後に少し崩れるので、足元に余裕をとる
        let toe = if c.kind == SiteKind::Bends { TOE + 0.8 } else { TOE };
        let (lo, hi) = (-5.2, toe);
        if turn == 0 { sim.push(who, id as u8, EditKind::Dig {
            shape: Shape { center: to_g(floor + r * (lo + hi) / 2.0 + Vec3::Y * 4.6), ax: dir_g(r), az, half: [len_g((hi - lo) / 2.0 - 0.1), len_g(4.5), len_g(1.5)], round: len_g(0.1) },
            power,
            sink: Sink::Conveyor,
        }); }
        // 山側の斜面
        let up = (r * LEAN + Vec3::Y).normalize();
        let n = (Vec3::Y * LEAN - r).normalize();
        if turn == 2 { sim.push(who, id as u8, EditKind::Dig {
            shape: Shape { center: to_g(floor + r * toe + up * 6.5 + n * 2.2), ax: dir_g(up), az: dir_g(q.d), half: [len_g(6.5), len_g(2.1), len_g(1.5)], round: len_g(0.1) },
            power,
            sink: Sink::Conveyor,
        }); }
        // 折り返しでは、反対の側も同じ勾配で切る
        if turn == 3 && turning {
            let up = (Vec3::Y - r * LEAN).normalize();
            let n = (Vec3::Y * LEAN + r).normalize();
            sim.push(who, id as u8, EditKind::Dig {
                shape: Shape { center: to_g(floor - r * toe + up * 6.5 + n * 2.2), ax: dir_g(up), az: dir_g(q.d), half: [len_g(6.5), len_g(2.1), len_g(1.5)], round: len_g(0.1) },
                power,
                sink: Sink::Conveyor,
            });
        }
        // 下だけ掘れると、上の地面が屋根のように残る。高い所に地面が残っていれば、続きの段も切る
        let roof = [-4.5, -3.0, -1.5, 0.0, 1.5, 3.0, 4.5, 6.0, 7.5].iter().any(|x| {
            [-1.0, 0.0, 1.0].iter().any(|z| {
                let v = floor + r * *x + q.d * *z;
                sim.surface(v.x, v.z) > floor.y + ((x - toe) / LEAN).max(7.0) + 0.8
            })
        });
        if turn == 1 && roof {
            sim.push(who, id as u8, EditKind::Dig {
                shape: Shape { center: to_g(floor + r * toe + up * 14.5 + n * 4.1), ax: dir_g(up), az: dir_g(q.d), half: [len_g(7.5), len_g(4.0), len_g(1.6)], round: len_g(0.1) },
                power,
                sink: Sink::Conveyor,
            });
        }
    }
}

// ---- 表示 ----

#[derive(Resource, Default)]
pub struct Shown {
    epoch: u32,
    rocks: BTreeMap<(usize, usize), Entity>,
    /// 落ちていく石：エンティティ、速さ、回る向き、残りの秒数
    falling: Vec<(Entity, Vec3, Vec3, f32, f32)>,
    nets: BTreeMap<(usize, usize), (Entity, u16, u8)>,
    rolls: BTreeMap<(usize, usize), Entity>,
    /// 吹き付けに差した、水抜きの管
    weeps: Vec<Entity>,
    sprayed: BTreeMap<(usize, usize), u16>,
    posts: BTreeMap<(usize, u32), (Entity, Option<Entity>)>,
    /// 今の現場の、杭を立てる所の目印
    marks: BTreeMap<u32, Entity>,
    now: usize,
    walls: BTreeMap<usize, Entity>,
    /// 路肩の下がっている所で、支柱を支えるコンクリート
    curbs: BTreeMap<usize, Entity>,
    leaves: BTreeMap<usize, Entity>,
    shade: Option<Handle<StandardMaterial>>,
    litter: Option<Handle<StandardMaterial>>,
    hammer: Option<Entity>,
    net: Option<Handle<StandardMaterial>>,
    white: Option<Handle<PropMat>>,
}

pub struct CliffPlugin;
impl Plugin for CliffPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shown>().add_systems(
            Update,
            (show, tumble, crumble, coat).chain().run_if(resource_exists::<Sim>).run_if(resource_exists::<Models>).run_if(resource_exists::<GroundMaterials>),
        );
    }
}

/// 菱形の金網の絵。遠くでは、細い線が薄い灰色にとけるよう、縮めた絵も平均で作る。
fn net_image() -> Image {
    const N: usize = 128;
    let mut px: Vec<[f32; 2]> = (0..N * N)
        .map(|i| {
            let (x, y) = ((i % N) as f32 / N as f32, (i / N) as f32 / N as f32);
            let d = |v: f32| (v - v.round()).abs() * N as f32 * 0.7;
            // 斜めの線2本で、1枚に菱形が1つ
            let (a, b) = (d(x + y), d(x - y));
            let w = |d: f32| (3.4 - d).clamp(0.0, 1.0);
            let lit = 0.55 + 0.45 * (1.0 - a.min(b) / 3.4).clamp(0.0, 1.0);
            [w(a).max(w(b)), lit]
        })
        .collect();
    let mut data = Vec::new();
    let (mut n, mut levels) = (N, 0);
    loop {
        data.extend(px.iter().flat_map(|p| {
            let v = (p[1] * 205.0) as u8;
            [v, v, (v as f32 * 0.98) as u8, (p[0] * 255.0) as u8]
        }));
        levels += 1;
        if n == 1 {
            break;
        }
        let m = n / 2;
        px = (0..m * m)
            .map(|i| {
                let (x, y) = (i % m * 2, i / m * 2);
                let q = [px[y * n + x], px[y * n + x + 1], px[(y + 1) * n + x], px[(y + 1) * n + x + 1]];
                let a: f32 = q.iter().map(|v| v[0]).sum::<f32>() / 4.0;
                [a, q.iter().map(|v| v[1] * v[0]).sum::<f32>() / 4.0 / a.max(1e-3)]
            })
            .collect();
        n = m;
    }
    let mut i = Image::new_uninit(Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    i.texture_descriptor.mip_level_count = levels;
    i.data = Some(data);
    i.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    i
}

/// 網の1列。上から `net` の割合まで垂れている。縦の綱を両端に通す。
fn net_mesh(q: &Col, net: f32) -> (Mesh, Mesh) {
    net_parts(q, net, 0.09, 0.0)
}
fn shade_mesh(q: &Col, net: f32) -> Mesh {
    net_parts(q, net, 0.03, 0.045).0
}
fn net_parts(q: &Col, net: f32, off: f32, slip: f32) -> (Mesh, Mesh) {
    let mut s = Form::default();
    let mut rope = Form::default();
    let n = q.pts.len() - 1;
    let a = q.along();
    let lift = |k: usize| {
        let (p, o) = (q.pts[k.saturating_sub(1)], q.pts[(k + 1).min(n)]);
        a.cross(o - p).normalize_or(q.out) * if a.cross(o - p).dot(q.out) < 0.0 { -1.0 } else { 1.0 }
    };
    let low = (1.0 - net) * n as f32;
    let mut path: Vec<(Vec3, Vec3, f32)> = Vec::new();
    for k in (0..=n).rev() {
        if (k as f32) < low {
            let k = low.floor() as usize;
            let t = low - k as f32;
            path.push((q.pts[k].lerp(q.pts[k + 1], t), lift(k), (n as f32 - low) * 1.0));
            break;
        }
        path.push((q.pts[k], lift(k), (n - k) as f32));
    }
    let w = COL * 0.52;
    for v in path.windows(2) {
        let c = |(p, o, s): (Vec3, Vec3, f32), x: f32| (p + o * off + a * x, [(x + slip) / 0.13, (s - slip) / 0.13]);
        let (b0, b1, b2, b3) = (c(v[0], -w), c(v[0], w), c(v[1], w), c(v[1], -w));
        s.sheet([b0.0, b1.0, b2.0, b3.0], [b0.1, b1.1, b2.1, b3.1], v[0].1);
    }
    let ring: Vec<Vec2> = (0..=5).map(|k| Vec2::from_angle(-k as f32 * std::f32::consts::TAU / 5.0) * 0.014).collect();
    for x in [-COL / 2.0, 0.0] {
        let f: Vec<Frame> = path.iter().map(|(p, o, s)| Frame(*p + *o * 0.11 + a * x, a, *o, *s)).collect();
        rope.sweep(&f, &ring, [1.0, 0.0, 0.0, 1.0]);
    }
    for (p, o, s) in path.iter().step_by(3) {
        let f = [-w, w].map(|x| Frame(*p + *o * 0.115 + a * x, *o, Vec3::Y, s + x));
        rope.sweep(&f, &ring, [1.0, 0.0, 0.0, 1.0]);
    }
    (s.mesh(), rope.mesh())
}

#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    mut shown: ResMut<Shown>,
    sim: Res<Sim>,
    mission: Res<Mission>,
    models: Res<Models>,
    (ground, forest): (Res<GroundMaterials>, Option<Res<crate::foliage::Forest>>),
    players: Res<Players>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut props: ResMut<Assets<PropMat>>,
    mut images: ResMut<Assets<Image>>,
    mut pos: Query<&mut Transform>,
) {
    let sh = &mut *shown;
    if sh.epoch != sim.epoch {
        let old = std::mem::take(sh);
        let all = old.rocks.into_values().chain(old.falling.into_iter().map(|f| f.0)).chain(old.nets.into_values().map(|n| n.0)).chain(old.rolls.into_values()).chain(old.weeps);
        for e in all.chain(old.posts.into_values().flat_map(|p| [Some(p.0), p.1]).flatten()).chain(old.marks.into_values()).chain(old.walls.into_values()).chain(old.curbs.into_values()).chain(old.leaves.into_values()).chain(old.hammer) {
            commands.entity(e).despawn();
        }
        (sh.epoch, sh.net, sh.shade, sh.white, sh.litter) = (sim.epoch, old.net, old.shade, old.white, old.litter);
    }
    // 目印と道具は今の現場のものだけ。現場を移ったら、前の現場の分を片づける
    if sh.now != mission.now {
        sh.now = mission.now;
        for e in std::mem::take(&mut sh.marks).into_values().chain(sh.hammer.take()) {
            commands.entity(e).despawn();
        }
    }
    let net = sh
        .net
        .get_or_insert_with(|| {
            mats.add(StandardMaterial { base_color: Color::srgb(0.86, 0.88, 0.88), base_color_texture: Some(images.add(net_image())), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.42, metallic: 0.8, double_sided: true, cull_mode: None, ..default() })
        })
        .clone();
    let shade = sh
        .shade
        .get_or_insert_with(|| {
            let tex = mats.get(&net).and_then(|m| m.base_color_texture.clone());
            mats.add(StandardMaterial { base_color: Color::linear_rgba(0.012, 0.011, 0.01, 0.6), base_color_texture: tex, alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, reflectance: 0.0, double_sided: true, cull_mode: None, ..default() })
        })
        .clone();
    let white = sh.white.get_or_insert_with(|| models.worn("guardpost", Color::srgb(0.76, 0.76, 0.73), &mut props)).clone();
    let rope = models.mesh("net_pin").1;
    let t = sim.world.tick as f32 / 60.0;
    for (j, job) in mission.jobs.iter().enumerate().filter(|(_, j)| j.kind.cliff()) {
        let (c, f) = (&job.cliff, &job.fin);
        // 浮いた石
        for (i, r) in c.rocks.iter().enumerate() {
            let key = (j, i);
            if r.fell {
                if let Some(e) = sh.rocks.remove(&key) {
                    let out = c.plan.iter().min_by(|a, b| a.p.distance_squared(r.at).total_cmp(&b.p.distance_squared(r.at))).map_or(Vec3::X, |q| -q.up());
                    sh.falling.push((e, out * 3.1 + Vec3::Y * 1.2, Vec3::new(r.yaw.sin(), 0.3, r.yaw.cos()) * 4.0, 7.0, r.size));
                }
                continue;
            }
            // 突かれると、ぐらつく
            let sway = if r.poke > 0.0 { (t * 34.0).sin() * 0.05 * r.poke } else { 0.0 };
            let at = Transform::from_translation(r.at + Vec3::Y * sway * 0.4).with_rotation(Quat::from_euler(EulerRot::YXZ, r.yaw, sway + 0.3, sway * 0.7)).with_scale(Vec3::splat(r.size));
            let e = *sh.rocks.entry(key).or_insert_with(|| models.spawn(&mut commands, "loose_rock", at));
            if let Ok(mut q) = pos.get_mut(e) {
                q.set_if_neq(at);
            }
        }
        // 網
        for (i, q) in c.cols.iter().enumerate().filter(|(_, q)| q.net > 0.0) {
            let key = (j, i);
            let step = (q.net * 60.0) as u16;
            if sh.nets.get(&key).is_some_and(|n| (n.1, n.2) == (step, q.pins)) {
                continue;
            }
            if let Some((e, ..)) = sh.nets.remove(&key) {
                commands.entity(e).despawn();
            }
            let (a, b) = net_mesh(q, q.net);
            let e = commands.spawn((Mesh3d(meshes.add(a)), MeshMaterial3d(net.clone()), Transform::default(), NotShadowCaster)).id();
            commands.spawn((Mesh3d(meshes.add(b)), MeshMaterial3d(rope.clone()), Transform::default(), ChildOf(e)));
            // 岩の面に落ちる、網の細い影。影の画像には細かすぎるので、少しずらした暗い網を岩の上に重ねる
            commands.spawn((Mesh3d(meshes.add(shade_mesh(q, q.net))), MeshMaterial3d(shade.clone()), Transform::default(), NotShadowCaster, ChildOf(e)));
            let n = q.pts.len() - 1;
            for k in 0..q.pins.min(PINS) as usize {
                let p = q.pts[[n, n / 2, 0][k]];
                for x in [-COL / 2.0, 0.0] {
                    let pin = models.spawn(&mut commands, "net_pin", Transform::from_translation(p + q.out * 0.1 + q.along() * x).looking_to(Vec3::NEG_Y, q.out));
                    commands.entity(pin).insert(ChildOf(e));
                }
            }
            sh.nets.insert(key, (e, step, q.pins));
            // 垂れていく間は、巻いた網が先で回る
            if q.net < 1.0 {
                let low = (1.0 - q.net) * n as f32;
                let k = (low as usize).min(n - 1);
                let p = q.pts[k].lerp(q.pts[k + 1], low - k as f32) + q.out * 0.3;
                let at = Transform::from_translation(p).looking_to(q.out, Vec3::Y).with_rotation(Transform::default().looking_to(q.out, Vec3::Y).rotation * Quat::from_rotation_x(low * 4.0)).with_scale(Vec3::splat(0.6 + 0.4 * (1.0 - q.net)));
                let e = *sh.rolls.entry(key).or_insert_with(|| models.spawn(&mut commands, "net_roll", at));
                if let Ok(mut q) = pos.get_mut(e) {
                    *q = at;
                }
            } else if let Some(e) = sh.rolls.remove(&key) {
                commands.entity(e).despawn();
            }
        }
        // 杭と、間に渡す板
        let slots = c.slots(f);
        for (k, p, r) in &slots {
            let key = (j, *k);
            if !c.posts.contains(k) || sh.posts.contains_key(&key) {
                continue;
            }
            let p = foot(&sim, *p);
            let e = models.spawn(&mut commands, if k % 5 == 0 { "guardpost_eye" } else { "guardpost" }, Transform::from_translation(p).looking_to(*r, Vec3::Y));
            sh.posts.insert(key, (e, None));
        }
        for w in slots.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if b.0 != a.0 + 1 || !c.posts.contains(&a.0) || !c.posts.contains(&b.0) || sh.posts.get(&(j, a.0)).is_none_or(|p| p.1.is_some()) {
                continue;
            }
            let m = crate::works::beam(foot(&sim, a.1), foot(&sim, b.1), a.2, b.2, a.0 as f32 * POST);
            let e = commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(white.clone()), Transform::default())).id();
            if let Some(p) = sh.posts.get_mut(&(j, a.0)) {
                p.1 = Some(e);
            }
        }
        // 路肩の外がすぐ谷になっている所は、支柱が宙に浮かないよう、コンクリートの土台を続けて置く
        if f.whole && !slots.is_empty() && !sh.curbs.contains_key(&j) {
            let low = |p: Vec3| sim.surface(p.x, p.z) < p.y - 0.2;
            let near = |i: usize| (i.saturating_sub(1)..=(i + 1).min(slots.len() - 1)).any(|n| slots[n].0.abs_diff(slots[i].0) < 2 && low(slots[n].1));
            let list: Vec<usize> = (0..slots.len()).filter(|i| near(*i)).collect();
            let mut s = Form::default();
            for run in list.chunk_by(|a, b| slots[*b].0 == slots[*a].0 + 1) {
                if run.len() < 2 {
                    continue;
                }
                let side = |k: f32| run.iter().enumerate().map(|(i, n)| { let s = &slots[*n]; Frame(s.1 + Vec3::Y * CURB, s.2 * k, Vec3::Y, i as f32 * POST) }).collect::<Vec<_>>();
                s.sweep_out(&side(1.0), &[Vec2::new(0.0, 0.0), Vec2::new(0.2, 0.0), Vec2::new(0.22, -0.7)], [1.0, -1.0, 0.0, 1.0]);
                s.sweep_out(&side(-1.0), &[Vec2::new(0.0, 0.0), Vec2::new(0.2, 0.0), Vec2::new(0.3, -1.9)], [1.0, -1.0, 0.0, 1.0]);
                for (end, next) in [(run[0], run[1]), (run[run.len() - 1], run[run.len() - 2])] {
                    let (p, r) = (slots[end].1 + Vec3::Y * CURB, slots[end].2);
                    let n = (p - slots[next].1).with_y(0.0).normalize_or(Vec3::X);
                    let mut q = [p + r * 0.2, p - r * 0.2, p - r * 0.3 - Vec3::Y * 1.9, p + r * 0.22 - Vec3::Y * 1.9];
                    if (q[1] - q[0]).cross(q[2] - q[0]).dot(n) < 0.0 {
                        q.reverse();
                    }
                    s.sheet(q, [[0.0, 0.0], [0.4, 0.0], [0.4, 1.9], [0.0, 1.9]], n);
                }
            }
            sh.curbs.insert(j, commands.spawn((Mesh3d(meshes.add(s.mesh())), MeshMaterial3d(ground.lining.clone()), Transform::default())).id());
        }
        // カーブミラー
        for (k, p, look) in c.mirror_slots(f) {
            if c.posts.contains(&k) && !sh.posts.contains_key(&(j, k)) {
                let e = models.spawn(&mut commands, "curve_mirror", Transform::from_translation(p.with_y(sim.surface(p.x, p.z))).looking_to(look, Vec3::Y));
                sh.posts.insert((j, k), (e, None));
            }
        }
        // 法面の足元の、低いコンクリートの壁
        if job.did(Stage::Slope) && !sh.walls.contains_key(&j) && !c.cols.is_empty() {
            let mut s = Form::default();
            for run in c.cols.chunk_by(|a, b| a.pts[0].distance(b.pts[0]) < COL * 1.6) {
                let mut path: Vec<Frame> = Vec::new();
                for (k, q) in run.iter().enumerate() {
                    let y = c.plan.iter().map(|s| s.p).min_by(|a, b| a.distance_squared(q.pts[0]).total_cmp(&b.distance_squared(q.pts[0]))).map_or(q.pts[0].y, |p| p.y);
                    for x in if k + 1 == run.len() { vec![-COL / 2.0, 0.0, COL / 2.0] } else { vec![-COL / 2.0, 0.0] } {
                        path.push(Frame((q.pts[0] + q.along() * x).with_y(y), q.out, Vec3::Y, path.len() as f32 * COL / 2.0));
                    }
                }
                if path.len() > 1 {
                    let ahead = (path[1].0 - path[0].0).dot(path[0].1.cross(Vec3::Y)) > 0.0;
                    let mut cut = vec![Vec2::new(-0.7, 0.86), Vec2::new(0.24, 0.86), Vec2::new(0.28, 0.82), Vec2::new(0.42, -0.4)];
                    if !ahead {
                        cut.reverse();
                    }
                    s.sweep_out(&path, &cut, [1.0, -1.0, 0.0, 1.0]);
                }
            }
            sh.walls.insert(j, commands.spawn((Mesh3d(meshes.add(s.mesh())), MeshMaterial3d(ground.lining.clone()), Transform::default())).id());
        }
        // 開通してしばらくたった法面では、網の裏の低いところに落ち葉がたまっている
        if job.did(Stage::Bus)
            && !sh.leaves.contains_key(&j)
            && c.cols.iter().any(Col::netted)
            && let Some(forest) = &forest
        {
            let mat = sh.litter.get_or_insert_with(|| mats.add(StandardMaterial { perceptual_roughness: 0.95, double_sided: true, cull_mode: None, ..default() })).clone();
            let root = commands.spawn((Mesh3d(meshes.add(leaf_mesh(c))), MeshMaterial3d(mat), Transform::default(), NotShadowCaster)).id();
            // 割れ目に根を張った草が、網の目から顔を出す
            for (i, part) in c.cols.chunks(6).enumerate() {
                let at = weeds(part, i);
                if !at.is_empty() {
                    let (m, mat) = forest.weeds(at.into_iter());
                    commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(mat), Transform::default(), NotShadowCaster, ChildOf(root)));
                }
            }
            sh.leaves.insert(j, root);
        }
        // 立てる所の目印と、打つ道具
        if j == mission.now {
            let slots: Vec<_> = if job.did(Stage::Rail) { vec![] } else { slots }.into_iter().chain(if job.did(Stage::Mirror) { vec![] } else { c.mirror_slots(f) }).collect();
            let want: Vec<_> = slots.iter().filter(|s| !c.posts.contains(&s.0)).collect();
            sh.marks.retain(|k, e| {
                let keep = want.iter().any(|s| s.0 == *k);
                if !keep {
                    commands.entity(*e).despawn();
                }
                keep
            });
            for (k, p, r) in want {
                sh.marks.entry(*k).or_insert_with(|| models.spawn(&mut commands, "post_mark", Transform::from_translation(foot(&sim, *p)).looking_to(*r, Vec3::Y)));
            }
            let at = c.driving.filter(|_| players.0.iter().any(|p| p.input.primary)).and_then(|(k, t)| {
                let s = slots.iter().find(|s| s.0 == k)?;
                let beat = (t * 2.0).fract();
                let y = sim.surface(s.1.x, s.1.z).max(s.1.y - 0.25) + 1.0 - t * 0.15 + (1.0 - beat) * 0.22;
                Some(Transform::from_translation(s.1.with_y(y)).looking_to(s.2, Vec3::Y))
            });
            match (at, sh.hammer) {
                (Some(t), Some(e)) => {
                    if let Ok(mut q) = pos.get_mut(e) {
                        *q = t;
                    }
                }
                (Some(t), None) => sh.hammer = Some(models.spawn(&mut commands, "hammer", t)),
                (None, Some(e)) => {
                    commands.entity(e).despawn();
                    sh.hammer = None;
                }
                _ => {}
            }
        }
    }
}

/// 網の裏にたまった落ち葉。足元に近いほど多い。
/// 網を張った列の、草の生える所。ところどころに寄り集まり、足元と上の縁に多い。
fn weeds(cols: &[Col], part: usize) -> Vec<(usize, Transform)> {
    let mut out = Vec::new();
    for (i, q) in cols.iter().enumerate().filter(|(_, q)| q.netted()) {
        let r = |k: usize, s: i32| crate::foliage::rnd((part * 97 + i) as i32 * 131 + k as i32, 57, s);
        let rows = q.rows() as f32;
        for k in 0..3 {
            // 1つの割れ目に数株
            let near_edge = r(k, 1) < 0.45;
            if r(k, 2) > if near_edge { 0.85 } else { 0.5 } {
                continue;
            }
            let t = if !near_edge { r(k, 3) * rows } else if k == 0 { rows - r(k, 3) * 1.2 } else { r(k, 3) * 1.4 };
            let x = (r(k, 4) - 0.5) * COL;
            for n in 0..2 + (r(k, 5) * 5.0) as usize {
                let s = |c: i32| r(k * 16 + n + 40, c);
                let t = (t + (s(1) - 0.5) * 0.7).clamp(0.0, rows - 0.01);
                let p = q.pts[t as usize].lerp(q.pts[t as usize + 1], t.fract()) + q.along() * (x + (s(2) - 0.5) * 0.9) + q.out * 0.02;
                // 岩から外へ伸び、上へ曲がる
                let tilt = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y + q.out * (0.5 + s(3) * 0.7)).normalize());
                let kind = [0, 0, 1, 2, 2, 3][(r(k, 6) * 3.0 + s(4) * 2.99) as usize];
                out.push((kind, Transform::from_translation(p).with_rotation(tilt * Quat::from_rotation_y(s(5) * std::f32::consts::TAU)).with_scale(Vec3::splat(0.55 + s(6) * 0.6))));
            }
        }
    }
    out
}

fn leaf_mesh(c: &Cliff) -> Mesh {
    let (mut pos, mut normal, mut color, mut index) = (vec![], vec![], vec![], vec![]);
    for (i, q) in c.cols.iter().enumerate().filter(|(_, q)| q.netted()) {
        let r = |k: usize, s: i32| crate::foliage::rnd(i as i32 * 211 + k as i32, 91, s);
        let rows = q.rows() as f32;
        for k in 0..150 {
            // 留め具で止まる高さと、足元に寄せる
            let t = if k % 5 == 0 { (rows * 0.5 + r(k, 1) * r(k, 2) * 1.6).min(rows - 0.1) } else { (r(k, 1) * r(k, 2) * r(k, 3) * 3.4).min(rows - 0.1) };
            let p = q.pts[t as usize].lerp(q.pts[t as usize + 1], t.fract()) + q.along() * (r(k, 4) - 0.5) * COL + q.out * (0.03 + r(k, 5) * 0.05);
            let turn = Quat::from_rotation_arc(Vec3::Z, q.out) * Quat::from_euler(EulerRot::ZXY, r(k, 6) * 6.3, (r(k, 7) - 0.5) * 1.3, (r(k, 8) - 0.5) * 1.3);
            let size = 0.013 + r(k, 9) * 0.017;
            let tone = [[0.105, 0.062, 0.03], [0.15, 0.09, 0.04], [0.07, 0.045, 0.026], [0.13, 0.105, 0.05]][k % 4];
            let base = pos.len() as u32;
            // 先のとがった、反り返った葉
            for (x, y, z) in [(0.0, -1.6, 0.3), (0.62, -0.6, 0.25), (0.55, 0.5, 0.2), (0.0, 1.7, 0.45), (-0.55, 0.5, 0.2), (-0.62, -0.6, 0.25), (0.0, 0.0, -0.1)] {
                pos.push((p + turn * Vec3::new(x, y, z) * size).to_array());
                normal.push((turn * Vec3::Z).to_array());
                color.push([tone[0], tone[1], tone[2], 1.0]);
            }
            index.extend((0..6).flat_map(|k| [base + 6, base + k, base + (k + 1) % 6]));
        }
    }
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normal)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, color)
        .with_inserted_indices(bevy::mesh::Indices::U32(index))
}

/// 守りのないもろい斜面から、ときどき小石が落ちる。どこを吹き付けるとよいかが分かる。
fn crumble(sim: Res<Sim>, mission: Res<Mission>, time: Res<Time>, players: Res<Players>, mut fx: Option<ResMut<crate::fx::Fx>>, mut wait: Local<f32>, mut turn: Local<i32>) {
    let (Some(fx), false) = (&mut fx, sim.paused) else { return };
    *wait -= time.delta_secs();
    if *wait > 0.0 || mission.did(Stage::Slope) {
        return;
    }
    *turn += 1;
    let r = |k: i32| crate::foliage::rnd(*turn, 17, k);
    *wait = 0.12 + r(1) * 0.5;
    let near = |p: Vec3| players.0.iter().any(|q| q.input.eye.distance_squared(p) < 40.0 * 40.0);
    let weak: Vec<_> = mission.cliff.cols.iter().filter(|q| !q.netted() && near(q.pts[0])).flat_map(|q| (1..q.rows()).filter(|k| q.sprayed >> k & 1 == 0).map(move |k| (q, q.mid(k)))).filter(|(q, p)| matches!(sim.world.rock_at(to_g(*p - q.out * 0.6)), sim_core::geology::Rock::Fault | sim_core::geology::Rock::Mudstone)).collect();
    if let Some((q, p)) = weak.get((r(2) * weak.len() as f32) as usize) {
        let rock = sim.world.rock_at(to_g(*p - q.out * 0.6)) as u8;
        for k in 0..1 + (r(3) * 3.0) as i32 {
            fx.pebble(*p + q.out * 0.12 + q.along() * (r(4 + k) - 0.5) * 0.5, q.out, rock);
        }
    }
}

/// 落ちた石。はずみながら谷へ転がり、川へ消える。見た目だけで、地形には積もらない。
fn tumble(mut commands: Commands, mut shown: ResMut<Shown>, sim: Res<Sim>, time: Res<Time>, mut pos: Query<&mut Transform>, mut fx: ResMut<crate::fx::Fx>) {
    let dt = time.delta_secs().min(0.05);
    shown.falling.retain_mut(|(e, v, spin, left, size)| {
        *left -= dt;
        let Ok(mut t) = pos.get_mut(*e) else { return false };
        v.y -= 9.8 * dt;
        t.translation += *v * dt;
        t.rotate(Quat::from_scaled_axis(*spin * dt));
        let floor = sim.surface(t.translation.x, t.translation.z) + *size * 0.3;
        if t.translation.y < floor {
            t.translation.y = floor;
            if v.y < -2.0 {
                for k in 0..7 {
                    let a = k as f32 * 0.9 + *left;
                    fx.dust(t.translation, Vec3::new(a.cos(), 0.5, a.sin()) * 0.9, 0.7 * *size);
                }
            }
            let g = |x: f32, z: f32| sim.surface(t.translation.x + x, t.translation.z + z);
            let down = Vec3::new(g(-0.4, 0.0) - g(0.4, 0.0), 0.0, g(0.0, -0.4) - g(0.0, 0.4)) / 0.8;
            v.y = if v.y < -2.0 { -v.y * 0.28 } else { 0.0 };
            *v += down * 9.0 * dt;
            *v *= 1.0 - dt * 0.5;
        }
        let gone = *left <= 0.0;
        if gone {
            commands.entity(*e).despawn();
        }
        !gone
    });
}

/// 吹き付けた段のマスを、コンクリートの色にする。水抜きの管も差す。
fn coat(mut commands: Commands, mut shown: ResMut<Shown>, sim: Res<Sim>, mission: Res<Mission>, models: Res<Models>, mut out: ResMut<Sprayed>) {
    if out.epoch != sim.epoch {
        *out = Sprayed::new(sim.epoch);
    }
    for (j, job) in mission.jobs.iter().enumerate() {
        for (i, q) in job.cliff.cols.iter().enumerate() {
            let was = shown.sprayed.get(&(j, i)).copied().unwrap_or(0);
            let new = q.sprayed & !was;
            if new == 0 {
                continue;
            }
            shown.sprayed.insert((j, i), q.sprayed);
            for k in (0..q.rows()).filter(|k| new >> k & 1 == 1) {
                let (a, b) = (q.pts[k], q.pts[k + 1]);
                let steps = (a.distance(b) / 0.12).ceil() as i32 + 1;
                for s in -1..=steps {
                    let m = a.lerp(b, s as f32 / steps as f32);
                    for x in -14..=14 {
                        let p = m + q.along() * x as f32 * 0.115;
                        let (x, z) = ((p.x * 4.0).round() as i32, (p.z * 4.0).round() as i32);
                        if sim.world.terrain.inside(x, z) {
                            out.add(sim.world.terrain.idx(x, z), &sim.world.terrain);
                        }
                    }
                }
                if k == 1 && i % 2 == 0 {
                    let e = models.spawn(&mut commands, "weep", Transform::from_translation(a).looking_to(Vec3::NEG_Y, q.out));
                    shown.weeps.push(e);
                }
            }
        }
    }
}

/// 今の作業で、向かうべき所。
pub fn target(c: &Cliff, f: &Finish, s: Stage, eye: Vec3) -> Option<(Vec3, &'static str)> {
    let near = |list: &mut dyn Iterator<Item = Vec3>| list.min_by(|a, b| a.distance_squared(eye).total_cmp(&b.distance_squared(eye)));
    match s {
        Stage::Cut => c.uncut.map(|p| (p + Vec3::Y * 1.5, "切る所")),
        Stage::Scale => near(&mut c.rocks.iter().filter(|r| !r.fell).map(|r| r.at)).map(|p| (p + Vec3::Y * 0.5, "浮いた石")),
        Stage::Slope => near(&mut c.cols.iter().filter(|q| q.covered() < q.rows()).map(|q| q.mid(q.rows() / 2))).map(|p| (p, "守りのない斜面")),
        Stage::Roll => near(&mut (0..f.ticks()).step_by(8).flat_map(|i| (0..3).filter(move |k| !c.rolled[*k].get(i)).map(move |k| (k, i))).filter_map(|(k, i)| at(&f.road, i as f32 * TICK).map(|q| q.p + q.right() * (k as f32 - 1.0) * 1.75))).map(|p| (p + Vec3::Y * 0.3, "締めていない所")),
        Stage::Rail => near(&mut c.slots(f).into_iter().filter(|s| !c.posts.contains(&s.0)).map(|s| s.1)).map(|p| (p + Vec3::Y * 0.7, "支柱の印")),
        Stage::Mirror => near(&mut c.mirror_slots(f).into_iter().filter(|s| !c.posts.contains(&s.0)).map(|s| s.1)).map(|p| (p + Vec3::Y * 0.7, "ミラーの印")),
        _ => None,
    }
}

/// 指しているもの（照準の下に出す短い言葉）。
pub fn hint(c: &Cliff, p: &Player, net: bool) -> Option<&'static str> {
    let i = p.input;
    if c.rocks.iter().any(|r| !r.fell && miss(i.eye, i.look, r.at).0 < 0.9 && i.eye.distance(r.at) < 10.0) {
        return Some("左を押し続けて、石を落とす");
    }
    p.on?;
    let col = c.cols.iter().filter(|q| q.pts.iter().any(|v| { let (d, t) = miss(i.eye, i.look, *v); d < 1.7 && t > 0.5 && t < FAR + 9.0 })).min_by(|a, b| a.pts[0].distance_squared(i.aim).total_cmp(&b.pts[0].distance_squared(i.aim)))?;
    match (net, col.netted()) {
        (_, true) => None,
        (true, _) if col.net == 0.0 => Some("左を押して、網を垂らす"),
        (true, _) if col.net >= 1.0 => Some("左を押し続けて、留め具を打つ"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 法面は網と吹き付けをまぜて数える() {
        let pts: Vec<Vec3> = (0..=5).map(|k| Vec3::new(k as f32 * 0.3, k as f32, 0.0)).collect();
        let mut c = Cliff { cols: vec![Col { pts: pts.clone(), out: Vec3::NEG_X, ..default() }, Col { pts, out: Vec3::NEG_X, ..default() }], ..default() };
        assert_eq!(c.slope_part(), 0.0);
        c.cols[0].net = 1.0;
        assert_eq!(c.slope_part(), 0.0, "留め具を打つまでは数えない");
        c.cols[0].pins = PINS;
        assert_eq!(c.slope_part(), 0.5);
        c.cols[1].sprayed = 0b11111;
        assert_eq!(c.slope_part(), 1.0);
    }
}
