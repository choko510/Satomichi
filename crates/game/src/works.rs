//! 道の仕上げ：白線、トンネルの覆工と坑門、ガードレール、法枠。
//! どれも見た目だけのもので、地形の計算には戻さない。

use crate::ground::{GroundMaterials, LINES, Uploads, half};
use crate::finish::{Block, at};
use crate::mission::{Mission, Stage};
use crate::props::{Models, PropMat};
use crate::sim::{Sim, feature_point};
use crate::voxels::VoxelView;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sim_core::METER;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// 覆工の内側の形（m）。側壁は縦、上は半円の馬蹄形。
/// 坑門のモデル（tools/blender/props.py の `portal`）と同じ値にする。
pub const WALL: f32 = 3.45;
pub const SPRING: f32 = 2.1;
/// 覆工の1区切りの長さ。型枠の長さと同じ
pub const SPAN: f32 = 10.5;
/// 土かぶりがこれだけあれば、覆工で囲む（m）
const COVER: f32 = 6.2;
/// ガードレールの支柱の間隔
const POST: f32 = 2.0;

pub struct WorksPlugin;
impl Plugin for WorksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Works>().add_systems(
            Update,
            (built, crate::finish::show, rails, frames).chain().run_if(resource_exists::<Sim>).run_if(resource_exists::<Models>).run_if(resource_exists::<GroundMaterials>),
        );
    }
}

/// 道の中心線の1点。
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Sta {
    pub p: Vec3,
    /// 進む向き（水平）
    pub d: Vec3,
    /// 舗装の半分の幅
    pub half: f32,
    /// 始まりからの距離
    pub s: f32,
    /// 山の中か
    pub covered: bool,
    /// 山のある側。1 = 右、-1 = 左
    #[serde(default = "one")]
    pub side: f32,
}
fn one() -> f32 {
    1.0
}
impl Sta {
    /// 山へ向かう、水平の向き
    pub fn up(&self) -> Vec3 {
        self.right() * self.side
    }
    pub fn right(&self) -> Vec3 {
        self.d.cross(Vec3::Y)
    }
}

#[derive(Resource, Default)]
pub struct Works {
    /// 前に仕上げた世界の番号
    epoch: Option<u32>,
    /// 場所ごとの、できた覆工、坑門、照明
    made: Vec<Made>,
    /// 前に線を書いた道の版（場所ごと）と、書いた範囲
    lines: Vec<(u32, [usize; 4])>,
    /// 覆工で囲んだ区間
    lined: Vec<Sta>,
    /// 開通した道
    pub road: Vec<Sta>,
    rails: Vec<Entity>,
    rail_sig: Vec<bool>,
    grid: Option<Grid>,
    since: f32,
}

/// 1つの場所の、できあがったもの。
#[derive(Default)]
struct Made {
    blocks: Vec<Entity>,
    /// 照明の番号 → エンティティと、灯っているか
    lamps: std::collections::BTreeMap<u32, (Entity, bool)>,
}

/// 形を足していく入れ物。
#[derive(Default)]
pub struct Shape {
    pos: Vec<Vec3>,
    nor: Vec<Vec3>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
/// 断面を置く場所：位置、右、上、始まりからの距離。
#[derive(Clone, Copy)]
pub struct Frame(pub Vec3, pub Vec3, pub Vec3, pub f32);

impl Shape {
    /// 断面（右、上の座標）を道に沿って押し出す。面は、断面を進む向きの左側を向く（上を通るときは、左から右へ並べる）。
    pub fn sweep(&mut self, path: &[Frame], cut: &[Vec2], col: [f32; 4]) {
        let mut along = 0.0;
        for w in cut.windows(2) {
            let e = w[1] - w[0];
            let l = e.length();
            let n = Vec2::new(-e.y, e.x) / l.max(1e-6);
            let base = self.pos.len() as u32;
            for f in path {
                for (q, v) in [(w[0], along), (w[1], along + l)] {
                    self.pos.push(f.0 + f.1 * q.x + f.2 * q.y);
                    self.nor.push((f.1 * n.x + f.2 * n.y).normalize());
                    self.uv.push([f.3, v]);
                    self.col.push(col);
                }
            }
            self.strip(base, path.len());
            along += l;
        }
    }
    /// [`Self::sweep`] と同じ。ただし、面は必ず断面の1点目から見て外（右、上）を向く。
    pub fn sweep_out(&mut self, path: &[Frame], cut: &[Vec2], col: [f32; 4]) {
        let from = self.nor.len();
        self.sweep(path, cut, col);
        let out: Vec<bool> = self.nor[from..].iter().zip(path.iter().flat_map(|f| [f, f]).cycle()).map(|(n, f)| n.dot(f.1 * 0.8 + f.2 * 0.6) < 0.0).collect();
        for (n, flip) in self.nor[from..].iter_mut().zip(out) {
            if flip {
                *n = -*n;
            }
        }
        for t in self.idx.chunks_mut(3).filter(|t| t[0] as usize >= from) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|v| self.pos[v as usize]);
            if (b - a).cross(c - a).dot(self.nor[t[0] as usize]) < 0.0 {
                t.swap(1, 2);
            }
        }
    }
    /// 絵を貼る四角。
    pub fn sheet(&mut self, p: [Vec3; 4], uv: [[f32; 2]; 4], n: Vec3) {
        let b = self.pos.len() as u32;
        self.pos.extend(p);
        self.nor.extend([n; 4]);
        self.uv.extend(uv);
        self.col.extend([[1.0; 4]; 4]);
        self.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    /// 丸い断面を、つなぎ目なくなめらかに押し出す。`nor` は断面の各点の法線。
    pub fn smooth(&mut self, path: &[Frame], cut: &[(Vec2, Vec2, f32)], col: [f32; 4]) {
        for w in cut.windows(2) {
            let base = self.pos.len() as u32;
            for f in path {
                for (q, n, v) in w {
                    self.pos.push(f.0 + f.1 * q.x + f.2 * q.y);
                    self.nor.push((f.1 * n.x + f.2 * n.y).normalize());
                    self.uv.push([f.3, *v]);
                    self.col.push(col);
                }
            }
            self.strip(base, path.len());
        }
    }
    fn strip(&mut self, base: u32, n: usize) {
        for k in 0..n.saturating_sub(1) as u32 {
            let i = base + k * 2;
            // 表の向きは法線に合わせる
            let [a, b, c] = [i, i + 1, i + 2].map(|v| self.pos[v as usize]);
            let up = (b - a).cross(c - a).dot(self.nor[i as usize]) > 0.0;
            self.idx.extend(if up { [i, i + 1, i + 2, i + 1, i + 3, i + 2] } else { [i, i + 2, i + 1, i + 1, i + 2, i + 3] });
        }
    }
    fn quad(&mut self, p: [Vec3; 4], n: Vec3, col: [f32; 4]) {
        let b = self.pos.len() as u32;
        self.pos.extend(p);
        self.nor.extend([n; 4]);
        let (x, y) = n.any_orthonormal_pair();
        self.uv.extend(p.map(|q| [q.dot(x), q.dot(y)]));
        self.col.extend([col; 4]);
        let up = (p[1] - p[0]).cross(p[2] - p[0]).dot(n) > 0.0;
        self.idx.extend(if up { [b, b + 1, b + 2, b, b + 2, b + 3] } else { [b, b + 2, b + 1, b, b + 3, b + 2] });
    }
    pub fn block(&mut self, c: Vec3, x: Vec3, y: Vec3, z: Vec3, col: [f32; 4]) {
        for (a, b, n) in [(x, y, z), (y, z, x), (z, x, y)] {
            for s in [1.0, -1.0] {
                let o = c + n * s;
                self.quad([o - a - b, o + a - b, o + a + b, o - a + b], n.normalize() * s, col);
            }
        }
    }
    pub fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

// ---- 白線 ----

/// 白線の描き方。
#[derive(Clone, Copy)]
enum Paint {
    None = 0,
    /// 外側線だけ
    Edge = 1,
    /// 外側線と、破線の中央線
    Dash = 2,
    /// 外側線と、はみ出し禁止の黄色い中央線
    Solid = 3,
    /// 使われなくなった旧道。線は消え、ひびとコケに覆われている
    Old = 4,
}

/// 道からの横の距離などを、マスごとに書いた表。シェーダーはこれを読んで線を引く。
/// 1マス：横の距離、進んだ距離、線までの距離＋描き方×16、塗った線（左1、中央2、右4）＋残り具合
pub struct LineMap {
    lo: [usize; 2],
    n: [usize; 2],
    data: Vec<[f32; 4]>,
}
/// すべての線を塗ってあり、締め固めてある
const ALL: u8 = 15;
impl LineMap {
    /// はじめからある道の線。`r` は書く範囲（マス。両端を含む）
    fn new(sim: &Sim, r: [usize; 4]) -> Self {
        let n = [r[2] + 1 - r[0], r[3] + 1 - r[1]];
        let mut m = Self { lo: [r[0], r[1]], n, data: vec![[0.0; 4]; n[0] * n[1]] };
        for (i, r) in sim.feat.roads.iter().enumerate() {
            let paint = if r.old { Paint::Old } else { [Paint::Dash, Paint::Edge, Paint::Edge, Paint::None, Paint::Edge, Paint::None, Paint::None, Paint::None, Paint::None, Paint::None, Paint::None][i.min(10)] };
            let half = r.half as f32 / 1024.0;
            let mut s = 0.0;
            let pts: Vec<Vec3> = r.points.iter().map(|p| feature_point(*p)).collect();
            for w in pts.windows(2) {
                m.stroke(w[0], w[1], s, half, half - 0.22, paint, 0.62, &|_, _| ALL);
                s += (w[1] - w[0]).with_y(0.0).length();
            }
        }
        m
    }
    /// 1区間を書く。すでにある道と重なるところは、中の線を引かず、口を開ける。
    #[allow(clippy::too_many_arguments)]
    fn stroke(&mut self, a: Vec3, b: Vec3, s: f32, half: f32, edge: f32, paint: Paint, wear: f32, done: &dyn Fn(f32, f32) -> u8) {
        let (a, b) = (a.xz(), b.xz());
        let l = (b - a).length().max(1e-3);
        let d = (b - a) / l;
        let r = half + 0.8;
        let org = Vec2::new(self.lo[0] as f32, self.lo[1] as f32);
        let lo = ((a.min(b) - r) * 4.0 - org).max(Vec2::ZERO);
        let hi = ((a.max(b) + r) * 4.0 - org).min(Vec2::new(self.n[0] as f32, self.n[1] as f32) - 1.0);
        if lo.cmpgt(hi).any() {
            return;
        }
        for z in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let q = (Vec2::new(x as f32, z as f32) + org) / 4.0 - a;
                let t = q.dot(d);
                if t < -0.6 || t > l + 0.6 {
                    continue;
                }
                // 区間の線までの、ほんとうの距離で測る。延長線で測ると、急な曲がりで線が波打つ
                let on = t.clamp(0.0, l);
                let lat = q.distance(d * on).copysign(-d.y * q.x + d.x * q.y);
                if lat.abs() > r {
                    continue;
                }
                let t = on;
                let c = &mut self.data[z * self.n[0] + x];
                let old = (c[2] / 16.0).floor();
                let new = [lat, s + t, edge + paint as u32 as f32 * 16.0, wear * 0.98 + done(s + t, lat) as f32];
                // 同じ道の続き：より近い区間で上書きする
                let gone = old == 0.0 || old == Paint::Old as u32 as f32 && !matches!(paint, Paint::Old);
                if gone || (c[1] - new[1]).abs() < 4.0 {
                    if gone || lat.abs() < c[0].abs() {
                        *c = new;
                    }
                } else if c[0].abs() > (c[2] - old * 16.0) - 0.53 && lat.abs() < half - 0.1 {
                    // 別の道の縁：交差点なので、線を切る
                    *c = [0.0; 4];
                }
            }
        }
    }
    fn bytes(&self) -> Vec<u8> {
        self.data.iter().flat_map(|c| c.iter().flat_map(|v| half(*v).to_le_bytes())).collect()
    }
    /// 世界全体の、はじめの表。道のない所は 0 のまま。
    pub fn whole(sim: &Sim) -> Vec<u8> {
        const AREA: usize = 256;
        let n = sim.world.terrain.size;
        let mut out = vec![0u8; n * n * LINES as usize];
        let near: std::collections::BTreeSet<(usize, usize)> = sim
            .feat
            .roads
            .iter()
            .flat_map(|r| r.points.iter())
            .map(|p| feature_point(*p))
            .flat_map(|p| [(-6.0, -6.0), (6.0, -6.0), (-6.0, 6.0), (6.0, 6.0)].map(|(x, z)| (((p.x + x) * 4.0) as usize / AREA, ((p.z + z) * 4.0) as usize / AREA)))
            .filter(|(x, z)| x * AREA < n && z * AREA < n)
            .collect();
        for (x, z) in near {
            let m = Self::new(sim, [x * AREA, z * AREA, x * AREA + AREA - 1, z * AREA + AREA - 1]).bytes();
            let w = AREA * LINES as usize;
            for (k, row) in m.chunks(w).enumerate() {
                let at = ((z * AREA + k) * n + x * AREA) * LINES as usize;
                out[at..at + w].copy_from_slice(row);
            }
        }
        out
    }
}

/// 路面の描き方の番号。形が変わるか、開通して古びると変わる。
fn look_of(job: &crate::mission::Job) -> u32 {
    job.fin.rev.wrapping_mul(2) | u32::from(job.done.contains(&Stage::Bus))
}

/// 開通した道の中心線。舗装の真ん中を通り、角のないなめらかな線にする。
pub fn centre(sim: &Sim, route: &[Vec3]) -> Vec<Sta> {
    if route.len() < 8 {
        return vec![];
    }
    let mut p = even(route);
    // 舗装の幅の真ん中へ寄せる
    let mut width = vec![2.75; p.len()];
    let paved = |q: Vec3| {
        let t = &sim.world.terrain;
        let (x, z) = ((q.x * 4.0).round() as i32, (q.z * 4.0).round() as i32);
        // 舗装の上に崩れた土や、張り出した岩がある所は、道の幅に数えない
        t.inside(x, z)
            && sim.world.paved.get(&(t.idx(x, z) as u32)).is_some_and(|h| {
                let y = *h as f32 / METER as f32;
                (y - q.y).abs() < 0.8 && sim.ground(Vec3::new(q.x, y + 1.0, q.z)) - y < 0.12
            })
    };
    for turn in 0..2 {
        let old = p.clone();
        for i in 1..p.len() - 1 {
            let r = (old[i + 1] - old[i - 1]).with_y(0.0).normalize_or(Vec3::X).cross(Vec3::Y);
            let reach = |s: f32| (0..24).map(|k| k as f32 * 0.25).take_while(|v| paved(old[i] + r * *v * s)).last().unwrap_or(0.0);
            let (a, b) = (reach(1.0), reach(-1.0));
            if a + b > 2.5 {
                p[i] = old[i] + r * (a - b).clamp(-3.0, 3.0) * 0.5;
                if turn == 1 {
                    width[i] = ((a + b) * 0.5 + 0.1).clamp(1.9, 2.9);
                }
            }
        }
        for _ in 0..24 {
            relax(&mut p);
        }
        p = p.into_iter().map(|q| q.with_y(sim.ground(q + Vec3::Y * 0.8))).collect();
    }
    let n = p.len();
    // 道の縁のでこぼこに合わせて線が折れないよう、前後のせまい所にそろえてから、なだらかにする
    let w = width.clone();
    for i in 0..n {
        width[i] = w[i.saturating_sub(4)..(i + 5).min(n)].iter().copied().fold(9.0, f32::min);
    }
    for _ in 0..12 {
        let y: Vec<f32> = p.iter().map(|q| q.y).collect();
        let w = width.clone();
        for i in 1..n - 1 {
            p[i].y = (y[i - 1] + y[i] * 2.0 + y[i + 1]) / 4.0;
            width[i] = (w[i - 1] + w[i] * 2.0 + w[i + 1]) / 4.0;
        }
    }
    let mut s = 0.0;
    let mut road: Vec<Sta> = (0..n)
        .map(|i| {
            if i > 0 {
                s += (p[i] - p[i - 1]).with_y(0.0).length();
            }
            Sta {
                p: p[i],
                d: (p[(i + 1).min(n - 1)] - p[i.saturating_sub(1)]).with_y(0.0).normalize_or(Vec3::X),
                half: width[i],
                s,
                covered: sim.surface(p[i].x, p[i].z) > p[i].y + COVER,
                side: 1.0,
            }
        })
        .collect();
    // 坑門の壁が斜面に埋もれないところまで、覆工を外へ張り出させる（明かり巻き）
    let buried = |s: &Sta| [-4.2, 0.0, 4.2].iter().any(|k| { let q = s.p + s.right() * *k; sim.surface(q.x, q.z) > s.p.y + 2.6 });
    let was: Vec<bool> = road.iter().map(|s| s.covered).collect();
    for i in 1..n {
        for (from, step) in [(i, -1i32), (i - 1, 1)] {
            let next = (from as i32 + step) as usize;
            if !was[from] || was[next] {
                continue;
            }
            for k in 1..=8 {
                let j = from as i32 + step * k;
                if j < 1 || j as usize >= n - 1 || was[j as usize] {
                    break;
                }
                road[j as usize].covered = true;
                if !buried(&road[j as usize]) {
                    break;
                }
            }
        }
    }
    road
}

fn relax(p: &mut [Vec3]) {
    let o = p.to_vec();
    for i in 1..p.len() - 1 {
        p[i] = (o[i - 1] + o[i] * 2.0 + o[i + 1]) / 4.0;
    }
}

/// 折れ線を、およそ 1m ごとの点に直す。
pub fn even(line: &[Vec3]) -> Vec<Vec3> {
    let mut p = line.to_vec();
    for _ in 0..12 {
        relax(&mut p);
    }
    let mut out = vec![p[0]];
    for q in &p[1..] {
        loop {
            let a = out[out.len() - 1];
            let l = (*q - a).with_y(0.0).length();
            if l < 1.0 {
                break;
            }
            out.push(a.lerp(*q, 1.0 / l));
        }
    }
    out
}

// ---- 仕上がったところ ----

/// 進み具合に合わせて、覆工、坑門、照明を増やし、白線の表を書き直す。
#[allow(clippy::too_many_arguments)]
fn built(
    mut commands: Commands,
    mut works: ResMut<Works>,
    sim: Res<Sim>,
    mut mission: ResMut<Mission>,
    models: Res<Models>,
    ground: Res<GroundMaterials>,
    mut view: ResMut<VoxelView>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut up: ResMut<Uploads>,
    time: Res<Time>,
) {
    let works = &mut *works;
    let swapped = works.epoch != Some(sim.epoch);
    if swapped {
        works.epoch = Some(sim.epoch);
        works.rail_sig.clear();
        for m in works.made.drain(..) {
            for e in m.blocks.into_iter().chain(m.lamps.into_values().map(|l| l.0)) {
                commands.entity(e).despawn();
            }
        }
        // 前の世界で引いた線を消す
        for (_, r) in works.lines.drain(..) {
            send(&LineMap::new(&sim, r), &ground, &mut up);
        }
    }
    works.made.resize_with(mission.jobs.len(), Made::default);
    works.lines.resize(mission.jobs.len(), (u32::MAX, [0; 4]));
    let mut hidden: Vec<Sta> = Vec::new();
    let mut open: Vec<Sta> = Vec::new();
    for (k, job) in mission.jobs.iter().enumerate() {
        let f = &job.fin;
        if job.stage >= Stage::Bus && !job.kind.cliff() {
            open.extend(&f.road);
        }
        let blocks = f.blocks();
        let made = &mut works.made[k];
        // 読み込んだときの壁は、もう乾いている
        let fresh = !swapped && made.blocks.len() + 1 == f.blocks;
        while made.blocks.len() < f.blocks.min(blocks.len()) {
            let b = blocks[made.blocks.len()];
            let born = if fresh { time.elapsed_secs_wrapped() } else { -1.0 };
            let e = commands.spawn((Mesh3d(meshes.add(block_mesh(&f.road, &b, born))), MeshMaterial3d(ground.lining.clone()), Transform::default())).id();
            for (s, out, on) in [(b.s0, -1.0, b.first), (b.s1, 1.0, b.last)] {
                if on && let Some(q) = at(&f.road, s) {
                    let d = q.d * out;
                    let p = models.spawn(&mut commands, "portal", Transform::from_translation(q.p + d * 0.35).looking_to(d, Vec3::Y));
                    commands.entity(p).insert(ChildOf(e));
                }
            }
            made.blocks.push(e);
        }
        let mut lined: Vec<Sta> = Vec::new();
        // 囲んだ所の岩は隠す。型枠を張り出したら、その区間も
        let set = f.form.phase != crate::finish::Phase::Roll;
        let ready = f.blocks.checked_sub(1).and_then(|k| blocks.get(k)).map_or(-1.0, |b| b.s1);
        lined.extend(f.road.iter().filter(|s| s.covered && s.s <= ready + 0.1));
        if let Some(b) = blocks.get(f.blocks).filter(|_| set) {
            // 床はまだ見えている。壁だけを隠す
            lined.extend(f.road.iter().filter(|s| s.covered && s.s > ready + 0.1 && s.s <= b.s1 + 0.1).map(|s| Sta { half: 99.0, ..*s }));
        }
        // 坑門より外の岩は隠さない。口の所の点を、少し内側へ寄せておく
        for s in lined.iter_mut() {
            for b in &blocks {
                if b.first && (s.s - b.s0).abs() < 0.3 {
                    s.p += s.d * 0.4;
                } else if b.last && (s.s - b.s1).abs() < 0.3 {
                    s.p -= s.d * 0.4;
                }
            }
        }
        hidden.append(&mut lined);
        let slots = f.slots(&blocks);
        for i in &f.lamps {
            let lit = f.lit as u32 > *i;
            if made.lamps.get(i).is_some_and(|l| l.1 == lit) {
                continue;
            }
            let Some((p, n, d)) = slots.get(*i as usize).and_then(|s| f.slot_at(*s)) else { continue };
            if let Some((e, _)) = made.lamps.remove(i) {
                commands.entity(e).despawn();
            }
            let e = models.spawn(&mut commands, if lit { "tunnel_lamp" } else { "tunnel_lamp_off" }, Transform::from_translation(p).looking_to(d, n));
            if lit {
                commands.entity(e).with_child((
                    SpotLight {
                        intensity: 62_000.0,
                        color: Color::srgb(1.0, 0.95, 0.86),
                        range: 24.0,
                        radius: 0.2,
                        inner_angle: 0.7,
                        outer_angle: 1.35,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, -0.3, 0.0).looking_to(Vec3::NEG_Y, Vec3::Z),
                ));
            }
            made.lamps.insert(*i, (e, lit));
        }
    }
    if hidden != works.lined {
        works.lined = hidden.clone();
        view.line_with(Arc::new(hidden));
    }
    if open != works.road {
        works.road = open;
        works.rail_sig.clear();
    }
    // 線：道の形が変わったら全体を、塗っている間はそのまわりだけを書き直す
    let edge = sim.world.terrain.size - 1;
    let area = |list: &[Sta]| {
        let (a, b) = list.iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), s| (a.min(s.p.xz()), b.max(s.p.xz())));
        let c = |v: f32| ((v * 4.0).max(0.0) as usize).min(edge);
        [c(a.x - 4.5), c(a.y - 4.5), c(b.x + 4.5), c(b.y + 4.5)]
    };
    let touched = mission.jobs.iter().any(|j| !j.fin.touched.is_empty());
    let stale = mission.jobs.iter().zip(&works.lines).any(|(j, l)| look_of(j) != l.0 && !j.fin.road.is_empty());
    if !touched && !stale {
        return;
    }
    for (k, job) in mission.jobs.iter_mut().enumerate() {
        let list = std::mem::take(&mut job.fin.touched);
        let f = &job.fin;
        if f.road.is_empty() {
            continue;
        }
        let (rev, old) = works.lines[k];
        let now = look_of(job);
        let range = if rev != now {
            let mut r = area(&f.road);
            if rev != u32::MAX {
                // 前の形も消す
                r = [r[0].min(old[0]), r[1].min(old[1]), r[2].max(old[2]), r[3].max(old[3])];
            }
            works.lines[k] = (now, r);
            r
        } else if let Some(s) = list.iter().copied().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) {
            let near: Vec<Sta> = [s.0, s.1].iter().filter_map(|s| at(&f.road, *s)).chain(f.road.iter().copied().filter(|q| q.s >= s.0 && q.s <= s.1)).collect();
            area(&near)
        } else {
            continue;
        };
        let mut map = LineMap::new(&sim, range);
        let (cliff, rolled) = (job.kind.cliff(), &job.cliff.rolled);
        let done = |s: f32, lat: f32| {
            let i = (s / crate::finish::TICK).max(0.0) as usize;
            // 横の位置ごとに、締めたかどうか
            let k = if lat < -0.87 { 0 } else if lat > 0.87 { 2 } else { 1 };
            f.lines.iter().enumerate().map(|(k, l)| u8::from(l.get(i)) << k).sum::<u8>() + if !cliff || rolled[k].get(i) { 8 } else { 0 }
        };
        for w in f.road.windows(2) {
            let paint = if f.narrow { Paint::Edge } else if w[0].covered { Paint::Solid } else { Paint::Dash };
            map.stroke(w[0].p, w[1].p, w[0].s, w[0].half, f.lane(2, w[0].s), paint, if now & 1 == 1 { 0.6 } else { 1.0 }, &done);
        }
        send(&map, &ground, &mut up);
    }
}

fn send(m: &LineMap, ground: &GroundMaterials, up: &mut Uploads) {
    let [w, h] = m.n.map(|v| v as u32);
    up.push(&ground.lines, [m.lo[0] as u32, m.lo[1] as u32, 0], [w, h, 1], w * LINES, m.bytes());
}

/// 覆工の断面。左の下から天井を通って右の下まで：位置、内向きの法線、端からの長さ。
fn horseshoe() -> Vec<(Vec2, Vec2, f32)> {
    const N: usize = 22;
    let mut v = vec![(Vec2::new(-WALL, -0.2), Vec2::X, -0.2), (Vec2::new(-WALL, SPRING), Vec2::X, SPRING)];
    for k in 1..N {
        let a = PI - PI * k as f32 / N as f32;
        let n = Vec2::new(a.cos(), a.sin());
        v.push((Vec2::new(0.0, SPRING) + n * WALL, -n, SPRING + WALL * (PI - a)));
    }
    v.extend([(Vec2::new(WALL, SPRING), -Vec2::X, SPRING + WALL * PI), (Vec2::new(WALL, -0.2), -Vec2::X, SPRING * 2.0 + WALL * PI + 0.2)]);
    v
}

/// 点が覆工の内側にあるか。
pub fn inside(line: &[Sta], p: Vec3) -> bool {
    line.iter().any(|s| {
        let v = p - s.p;
        if v.dot(s.d).abs() > 0.65 {
            return false;
        }
        let (x, y) = (v.dot(s.right()).abs(), v.y);
        y > if x < s.half - 0.5 { 0.3 } else if x < s.half - 0.1 { 0.07 } else { -0.35 } && if y < SPRING { x < WALL } else { Vec2::new(x, y - SPRING).length() < WALL }
    })
}

/// 区間の断面を置く場所。`uv` の距離は、山の区間の始まりから測る。
fn frames_of(road: &[Sta], b: &Block, lead: f32, tail: f32) -> Vec<(Frame, f32)> {
    let mut s: Vec<f32> = vec![b.s0 - lead];
    if lead > 0.0 {
        s.push(b.s0);
    }
    s.extend(road.iter().map(|q| q.s).filter(|s| *s > b.s0 + 0.2 && *s < b.s1 - 0.2));
    s.push(b.s1);
    if tail > 0.0 {
        s.push(b.s1 + tail);
    }
    s.iter().filter_map(|s| at(road, *s)).map(|q| (Frame(q.p, q.right(), Vec3::Y, q.s - b.from), q.half - 0.45)).collect()
}

/// 覆工の1区間。`born` は型枠を外した時刻（秒）で、ぬれた壁が乾いていく様子に使う。負なら乾いている。
fn block_mesh(road: &[Sta], b: &Block, born: f32) -> Mesh {
    // 坑門の壁の中まで、両端を少し延ばす
    let list = frames_of(road, b, if b.first { 0.5 } else { 0.0 }, if b.last { 0.5 } else { 0.0 });
    let part: Vec<Frame> = list.iter().map(|f| f.0).collect();
    let mut s = Shape::default();
    s.smooth(&part, &horseshoe(), [0.0, born, 0.0, 1.0]);
    // 天井の灯りの配線を通す管
    let hang = |a: f32, r: f32| Vec2::from_angle(a) * r + Vec2::Y * SPRING;
    let (a, tube) = (PI * 0.44, 0.045);
    let ring: Vec<Vec2> = (0..=8).rev().map(|k| hang(a, WALL - 0.075) + Vec2::from_angle(TAU * k as f32 / 8.0) * tube).collect();
    s.sweep(&part, &ring, [0.4, -1.0, 0.0, 1.0]);
    // 外側。山から張り出したところで見える
    let r = WALL + 0.45;
    let mut shell = vec![Vec2::new(-r, -0.6)];
    shell.extend((0..=12).map(|k| Vec2::from_angle(PI * (1.0 - k as f32 / 12.0)) * r + Vec2::Y * SPRING));
    shell.push(Vec2::new(r, -0.6));
    s.sweep(&part, &shell, [1.0, -1.0, 0.0, 1.0]);
    // 床まわりは、削った岩の足元に届くところまで、壁より少し長く延ばす
    let list = frames_of(road, b, if b.first { 1.3 } else { 0.0 }, if b.last { 1.3 } else { 0.0 });
    let part: Vec<Frame> = list.iter().map(|f| f.0).collect();
    // 路面の下に通す床。舗装の端と段の間のすき間をふさぎ、側溝の底になる
    s.sweep(&part, &[Vec2::new(-2.84, -0.05), Vec2::new(2.84, -0.05)], [0.5, -1.0, 0.0, 1.0]);
    for k in [-1.0, 1.0] {
        // 両わきの監査廊（段）
        let c: Vec<Vec2> = [(WALL + 0.05, 0.26), (2.86, 0.26), (2.82, 0.22), (2.82, -0.3)].map(|(x, y)| Vec2::new(x * k, y)).to_vec();
        let c = if k > 0.0 { c.into_iter().rev().collect() } else { c };
        s.sweep(&part, &c, [0.5, born, 0.0, 1.0]);
        // 側溝のふた。舗装のふちに少しかぶせる
        let lid: Vec<Frame> = list.iter().map(|(f, edge)| Frame(f.0 + f.1 * k * *edge, f.1, f.2, f.3)).collect();
        let c = [Vec2::new(0.0, -0.1), Vec2::new(0.0, 0.045), Vec2::new(0.02, 0.06), Vec2::new(1.1, 0.06)].map(|v| Vec2::new(v.x * k, v.y)).to_vec();
        let c = if k > 0.0 { c } else { c.into_iter().rev().collect() };
        s.sweep(&lid, &c, [0.5, -1.0, 0.0, 1.0]);
    }
    s.mesh()
}

/// 型枠の裏を上がっていくコンクリート。両側の足元から `level`（0〜1）まで。
pub fn pour_mesh(road: &[Sta], b: &Block, level: f32) -> Mesh {
    let part: Vec<Frame> = frames_of(road, b, 0.0, 0.0).into_iter().map(|f| f.0).collect();
    let whole = SPRING + WALL * PI / 2.0;
    let top = level * whole;
    let mut s = Shape::default();
    let point = |v: f32| {
        // 床からの長さ → 断面の位置と外向き
        if v < SPRING { (Vec2::new(-WALL, v), -Vec2::X) } else { let a = PI - (v - SPRING) / WALL; let n = Vec2::from_angle(a); (Vec2::new(0.0, SPRING) + n * WALL, n) }
    };
    for k in [-1.0, 1.0] {
        let mut v = 0.0;
        let mut cut: Vec<(Vec2, Vec2, f32)> = Vec::new();
        loop {
            let (p, n) = point(v);
            cut.push((Vec2::new(p.x * -k, p.y), Vec2::new(n.x * k, -n.y), v));
            if v >= top {
                break;
            }
            v = (v + 0.45).min(top);
        }
        s.smooth(&part, &cut, [0.0, -2.0, 0.0, 1.0]);
        // 上の面。岩のほうへ、わずかに波打つ
        let (p, n) = point(top);
        let (p, n) = (Vec2::new(p.x * -k, p.y), Vec2::new(n.x * -k, n.y));
        let lip = [p, p + n * 0.25 + Vec2::Y * 0.03, p + n * 0.8 - Vec2::Y * 0.02];
        s.sweep(&part, &if k > 0.0 { [lip[2], lip[1], lip[0]] } else { lip }, [0.5, -2.0, 0.0, 1.0]);
        // 妻の面（前の端）
        for f in [part[0], part[part.len() - 1]] {
            let end = if f.3 == part[0].3 { -1.0 } else { 1.0 };
            let d = (part[1].0 - part[0].0).normalize() * end;
            for w in cut.windows(2) {
                let q = |c: &(Vec2, Vec2, f32), o: f32| f.0 + f.1 * (c.0.x - c.1.x * o) + f.2 * (c.0.y - c.1.y * o);
                s.quad([q(&w[0], 0.0), q(&w[0], 0.6), q(&w[1], 0.6), q(&w[1], 0.0)], d, [0.5, -2.0, 0.0, 1.0]);
            }
        }
    }
    s.mesh()
}

// ---- ガードレール ----

/// 波形の板の断面（道の側への出っぱり、高さ）
const RAIL: [(f32, f32); 10] =
    [(0.012, 0.525), (0.03, 0.53), (0.075, 0.575), (0.075, 0.625), (0.02, 0.672), (0.02, 0.713), (0.075, 0.76), (0.075, 0.81), (0.03, 0.855), (0.012, 0.86)];

/// 支柱2本の間に渡す板。`ra`、`rb` は道の側への向き。
pub fn beam(a: Vec3, b: Vec3, ra: Vec3, rb: Vec3, s: f32) -> Mesh {
    let path: Vec<Frame> = (0..=4).map(|k| { let t = k as f32 / 4.0; Frame(a.lerp(b, t), ra.lerp(rb, t).normalize_or(ra), Vec3::Y, s + t * a.distance(b)) }).collect();
    let mut m = Shape::default();
    for (off, wear) in [(0.0, 1.0), (-0.008, 0.75)] {
        let cut: Vec<Vec2> = RAIL.iter().map(|q| Vec2::new(q.0 + off, q.1)).collect();
        m.sweep_out(&path, &cut, [wear, 0.0, 0.0, 1.0]);
    }
    // 裏の面
    let n = m.pos.len() / 2;
    for v in &mut m.nor[n..] {
        *v = -*v;
    }
    let k = m.idx.len() / 2;
    for t in m.idx[k..].chunks_mut(3) {
        t.swap(1, 2);
    }
    m.mesh()
}

/// ガードレールを立てる線。向きは道の側が左。
fn rail_lines(sim: &Sim, road: &[Sta]) -> Vec<Vec<Vec3>> {
    let mut out: Vec<Vec<Vec3>> = Vec::new();
    let mut run: Vec<Vec3> = Vec::new();
    let mut put = |ok: bool, p: Vec3| {
        if ok {
            run.push(p);
        } else if !run.is_empty() {
            out.push(std::mem::take(&mut run));
        }
    };
    // 本道の谷側
    let main: Vec<Vec3> = even(&sim.feat.roads[0].points.iter().map(|p| feature_point(*p)).collect::<Vec<_>>());
    let edge = sim.world.terrain.size as f32 / 4.0 - 3.0;
    for i in 1..main.len() - 1 {
        let d = (main[i + 1] - main[i - 1]).with_y(0.0).normalize();
        let p = main[i] - d.cross(Vec3::Y) * -3.3;
        let on = p.x > 3.0 && p.z > 3.0 && p.x < edge && p.z < edge && (p.z - feature_point(sim.feat.places[0].start).z).abs() > 9.0;
        put(on && (sim.surface(p.x, p.z) - main[i].y).abs() < 0.6, p);
    }
    put(false, Vec3::ZERO);
    // 新しい道の、外側が落ち込んでいるところ
    for k in [1.0, -1.0] {
        for s in road {
            let r = s.right() * k;
            let (p, q) = (s.p + r * (s.half + 0.5), s.p + r * (s.half + 3.6));
            let deep = !s.covered && sim.surface(q.x, q.z) < s.p.y - 1.1;
            put(deep && (sim.surface(p.x, p.z) - s.p.y).abs() < 0.6, p);
        }
        put(false, Vec3::ZERO);
    }
    out.retain(|l| l.len() >= 6);
    out
}

fn rails(
    mut commands: Commands,
    mut works: ResMut<Works>,
    sim: Res<Sim>,
    models: Res<Models>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<PropMat>>,
    time: Res<Time>,
    mut white: Local<Option<Handle<PropMat>>>,
) {
    works.since += time.delta_secs();
    if works.since < 1.0 && !works.rail_sig.is_empty() {
        return;
    }
    works.since = 0.0;
    let lines = rail_lines(&sim, &works.road);
    // 足元の土が大きく動いたところだけ、外れる。並びが同じなら作り直さない
    let sig: Vec<bool> = lines.iter().flat_map(|l| l.iter().map(|_| true).chain([false])).chain([true]).collect();
    if sig == works.rail_sig {
        return;
    }
    works.rail_sig = sig;
    for e in works.rails.drain(..) {
        commands.entity(e).despawn();
    }
    let white = white.get_or_insert_with(|| models.worn("guardpost", Color::srgb(0.76, 0.76, 0.73), &mut mats)).clone();
    for l in &lines {
        let middle = l.iter().fold(Vec3::ZERO, |a, b| a + *b) / l.len() as f32;
        // 道の側（左右どちらか）は、近い道の中心の方向で決める
        let near = works.road.iter().map(|s| s.p).chain(sim.feat.roads[0].points.iter().map(|p| feature_point(*p))).min_by(|a, b| a.distance(l[l.len() / 2]).total_cmp(&b.distance(l[l.len() / 2]))).unwrap_or(middle);
        let k = l.len() / 2;
        let inner = if (l[k] - l[k - 1]).cross(Vec3::Y).dot(near - l[k]) > 0.0 { 1.0 } else { -1.0 };
        // 高さは地面をならした線。1スパンずつ段になるのを防ぐ
        let mut p: Vec<Vec3> = l.iter().map(|q| q.with_y(sim.surface(q.x, q.z))).collect();
        for _ in 0..10 {
            relax(&mut p);
        }
        // 端は、外へ丸めて引っ込める（袖）
        let bend = |p: &[Vec3], a: usize, b: usize| {
            let d = (p[a] - p[b]).normalize();
            let r = d.cross(Vec3::Y).normalize() * if a == 0 { 1.0 } else { -1.0 } * inner;
            [0.4f32, 0.8, 1.15, 1.35].map(|t| p[a] + d * (t * 2.0).sin() * 0.5 + r * (1.0 - (t * 2.0).cos()) * 0.22)
        };
        let (head, tail) = (bend(&p, 0, 1), bend(&p, p.len() - 1, p.len() - 2));
        let posts: Vec<usize> = (0..p.len()).step_by(POST as usize).collect();
        for i in &posts {
            let d = (p[(i + 1).min(p.len() - 1)] - p[i.saturating_sub(1)]).with_y(0.0).normalize();
            let r = d.cross(Vec3::Y) * inner;
            let e = models.spawn(&mut commands, if i % 20 == 0 { "guardpost_eye" } else { "guardpost" }, Transform::from_translation(p[*i]).looking_to(r, Vec3::Y));
            works.rails.push(e);
        }
        let mut whole: Vec<Vec3> = head.into_iter().rev().collect();
        whole.extend(&p);
        whole.extend(tail);
        let n = whole.len();
        let mut s = 0.0;
        let path: Vec<Frame> = (0..n)
            .map(|i| {
                let d = (whole[(i + 1).min(n - 1)] - whole[i.saturating_sub(1)]).normalize();
                s += if i > 0 { whole[i].distance(whole[i - 1]) } else { 0.0 };
                let r = d.cross(Vec3::Y).normalize() * inner;
                Frame(whole[i], r, r.cross(d).normalize() * if r.cross(d).y < 0.0 { -1.0 } else { 1.0 }, s)
            })
            .collect();
        for part in path.chunks(40) {
            let i = (part.as_ptr() as usize - path.as_ptr() as usize) / std::mem::size_of::<Frame>() + part.len();
            let mut part = part.to_vec();
            part.extend(path.get(i));
            if part.len() < 2 {
                continue;
            }
            let mut m = Shape::default();
            let cut: Vec<Vec2> = RAIL.iter().map(|q| Vec2::new(q.0, q.1)).collect();
            let back: Vec<Vec2> = RAIL.iter().rev().map(|q| Vec2::new(q.0 - 0.008, q.1)).collect();
            m.sweep(&part, &back, [0.75, 0.0, 0.0, 1.0]);
            m.sweep(&part, &cut, [1.0, 0.0, 0.0, 1.0]);
            works.rails.push(commands.spawn((Mesh3d(meshes.add(m.mesh())), MeshMaterial3d(white.clone()), Transform::default())).id());
        }
    }
}

// ---- 法枠 ----

/// 置き場を囲む線の長さ（m）
const YARD_RIM: f32 = 14.0 * 2.0 + FAN * 2.0 + 16.0;
/// 角の扇の長さ（m）
const FAN: f32 = 9.0;

/// 置き場を囲む線の上の、`u` m のところ。位置と、斜面へ向かう向き。
fn yard_ray(yard: Vec3, u: f32) -> (Vec2, Vec2) {
    let (x0, x1, z0, z1) = (yard.x - 2.0, yard.x + 12.0, yard.z - 6.0, yard.z + 10.0);
    let fan = |t: f32| Vec2::from_angle(t * PI / 2.0);
    let mut u = u;
    if u < x1 - x0 {
        return (Vec2::new(x0 + u, z0), Vec2::NEG_Y);
    }
    u -= x1 - x0;
    if u < FAN {
        return (Vec2::new(x1, z0), fan(u / FAN - 1.0));
    }
    u -= FAN;
    if u < z1 - z0 {
        return (Vec2::new(x1, z0 + u), Vec2::X);
    }
    u -= z1 - z0;
    if u < FAN {
        return (Vec2::new(x1, z1), fan(u / FAN));
    }
    (Vec2::new(x1 - (u - FAN), z1), Vec2::Y)
}

/// コンクリートを吹き付けて固めた切土のマス。坑口のまわりも、枠の中も含む。見た目だけに使う。
pub fn facing(sim: &Sim) -> Vec<bool> {
    const STEP: f32 = 0.2;
    let n = sim.world.terrain.size;
    let mut out = vec![false; n * n];
    let yard = feature_point(sim.feat.places[0].yard);
    let trunk = |p: Vec3| sim.trees.near(p, 1.6).next().is_some();
    let mut u = 0.0;
    while u < YARD_RIM {
        let (o, d) = yard_ray(yard, u);
        u += 0.05;
        let at = |k: usize| o + d * k as f32 * STEP;
        let h: Vec<f32> = (0..180).map(|k| sim.base_height(at(k).x, at(k).y)).collect();
        // 1.9m 進むうちに 1.2m 上がるところを切土とみなし、ゆるくなったら終わる
        let (mut from, mut flat) = (None, 0);
        for k in 0..h.len() - 10 {
            if h[k] < yard.y + 0.15 {
                continue;
            }
            // 木が立っているところから先は、手を付けていない山
            let p = Vec3::new(at(k).x, h[k], at(k).y);
            if h[k] > yard.y + 26.0 || flat > 10 || trunk(p) {
                break;
            }
            match (k + 1..k + 10).find(|j| h[*j] >= h[k] + 1.2) {
                Some(j) => {
                    flat = 0;
                    for i in from.map_or(k, |f: usize| f.max(k))..=j {
                        let c = (at(i) * 4.0).round();
                        for (x, z) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
                            let (x, z) = ((c.x + x) as usize, (c.y + z) as usize);
                            if x < n && z < n {
                                out[z * n + x] = true;
                            }
                        }
                    }
                    from = Some(k);
                }
                None if from.is_some() => flat += 1,
                None => {}
            }
        }
    }
    out
}

/// 置き場を囲む切土の斜面に組む、コンクリートの格子。
struct Grid {
    beams: Vec<Beam>,
    /// 枠の中に差した、水抜きの管（位置と、もとの地表の高さ）
    pipes: Vec<(Frame, f32)>,
    alive: Vec<bool>,
    shown: Vec<Entity>,
    since: f32,
}
struct Beam {
    path: Vec<Frame>,
    /// もとの地表の高さ
    base: Vec<f32>,
}

impl Grid {
    fn new(sim: &Sim) -> Self {
        let yard = feature_point(sim.feat.places[0].yard);
        let start = feature_point(sim.feat.places[0].start);
        let goal = feature_point(sim.feat.places[0].goal);
        let h = |x: f32, z: f32| sim.base_height(x, z);
        let ray = |u: f32| yard_ray(yard, u);
        let total = YARD_RIM;
        // 高さ y の斜面の点。ゆるいところには組まない
        let on = |u: f32, y: f32| -> Option<Vec3> {
            let (o, d) = ray(u);
            let find = |y: f32| {
                let mut t = 0.0;
                while t < 34.0 && h(o.x + d.x * t, o.y + d.y * t) < y {
                    t += 0.25;
                }
                if t >= 34.0 || t == 0.0 {
                    return None;
                }
                let (mut a, mut b) = (t - 0.25, t);
                for _ in 0..7 {
                    let m = (a + b) / 2.0;
                    if h(o.x + d.x * m, o.y + d.y * m) < y { a = m } else { b = m }
                }
                Some(b)
            };
            let t = find(y)?;
            let up = find(y + 1.2)?;
            if up - t > 1.9 {
                return None;
            }
            let p = Vec3::new(o.x + d.x * t, y, o.y + d.y * t);
            // 掘り始めるところは空けておく
            let line = start.lerp(goal, ((p.x - start.x) / (goal.x - start.x)).clamp(0.0, 1.0));
            ((p.z - line.z).abs() > 7.5 || y > line.y + 10.0).then_some(p)
        };
        let normal = |p: Vec3| {
            let g = |dx: f32, dz: f32| h(p.x + dx, p.z + dz);
            Vec3::new(g(-0.8, 0.0) - g(0.8, 0.0), 1.6, g(0.0, -0.8) - g(0.0, 0.8)).normalize()
        };
        // 高さを変えずに、斜面の表面まで横へ動かす
        let hug = |mut p: Vec3| {
            for _ in 0..8 {
                let g = Vec2::new(h(p.x + 0.3, p.z) - h(p.x - 0.3, p.z), h(p.x, p.z + 0.3) - h(p.x, p.z - 0.3)) / 0.6;
                let d = g * ((h(p.x, p.z) - p.y) / g.length_squared().max(0.05));
                let d = d.clamp_length_max(0.4);
                (p.x, p.z) = (p.x - d.x, p.z - d.y);
            }
            p
        };
        let mut beams = Vec::new();
        let mut add = |pts: Vec<Option<Vec3>>| {
            for run in pts.split(|p| p.is_none()).filter(|r| r.len() >= 7) {
                let mut p: Vec<Vec3> = run.iter().flatten().copied().collect();
                relax(&mut p);
                // なめらかにすると、谷折りの角をまたいで宙に浮く。1点ずつ斜面へ寄せ、間が開いたら足す
                p.iter_mut().for_each(|q| *q = hug(*q));
                let mut k = 0;
                while k + 1 < p.len() && p.len() < 4000 {
                    let (a, b) = (p[k], p[k + 1]);
                    let m = hug((a + b) / 2.0);
                    // 直線から外れる（角になっている）ところも、細かく分ける
                    let bend = m.distance((a + b) / 2.0);
                    let l = a.distance(b);
                    if l > 0.7 || l > 0.2 && bend > 0.05 {
                        p.insert(k + 1, m);
                    } else {
                        k += 1;
                    }
                }
                let n = p.len();
                // 1マスごとに分けておき、足元が崩れたところだけ外せるようにする
                let frames: Vec<Frame> = (0..n)
                    .map(|i| {
                        let d = (p[(i + 1).min(n - 1)] - p[i.saturating_sub(1)]).normalize_or(Vec3::Y);
                        let up = normal(p[i]);
                        let r = d.cross(up).normalize_or(Vec3::X);
                        Frame(p[i], r, r.cross(d).normalize(), i as f32 * 0.55)
                    })
                    .collect();
                for k in (0..n - 1).step_by(4) {
                    let path = frames[k..=(k + 4).min(n - 1)].to_vec();
                    let base = path.iter().map(|f| h(f.0.x, f.0.z)).collect();
                    beams.push(Beam { path, base });
                }
            }
        };
        const GAP: f32 = 2.2;
        let (low, high) = (yard.y + 0.4, yard.y + 25.0);
        for k in 0..((high - low) / GAP) as i32 {
            let y = low + k as f32 * GAP;
            add((0..(total / 0.55) as i32).map(|i| on(i as f32 * 0.55, y)).collect());
        }
        for i in 0..(total / GAP) as i32 {
            add((0..((high - low) / 0.55) as i32).map(|k| on(i as f32 * GAP, low + k as f32 * 0.55)).collect());
        }
        // 枠1つおきに、真ん中より少し下へ水抜きの管を差す
        let mut pipes = Vec::new();
        for i in 0..(total / GAP) as i32 {
            for k in (i % 2..((high - low) / GAP) as i32).step_by(2) {
                if let Some(p) = on((i as f32 + 0.5) * GAP, low + (k as f32 + 0.4) * GAP) {
                    let n = normal(p);
                    let r = n.cross(Vec3::Y).normalize_or(Vec3::X);
                    pipes.push((Frame(p, r, r.cross(n), 0.0), h(p.x, p.z)));
                }
            }
        }
        let n = beams.len();
        Self { beams, pipes, alive: vec![false; n], shown: vec![], since: 9.0 }
    }
}

fn frames(mut commands: Commands, mut works: ResMut<Works>, sim: Res<Sim>, ground: Res<GroundMaterials>, mut meshes: ResMut<Assets<Mesh>>, time: Res<Time>) {
    let g = works.grid.get_or_insert_with(|| Grid::new(&sim));
    g.since += time.delta_secs();
    if g.since < 0.7 {
        return;
    }
    g.since = 0.0;
    let sound: Vec<bool> = g.beams.iter().map(|b| b.path.iter().zip(&b.base).all(|(f, h)| (-0.35..0.35).contains(&(sim.surface(f.0.x, f.0.z) - h)))).collect();
    // まわりが外れて短く残った切れ端は、宙に浮いて見えるので外す
    let joined = |a: usize, b: usize| g.beams[a].path[g.beams[a].path.len() - 1].0.distance(g.beams[b].path[0].0) < 0.01;
    let mut now = sound.clone();
    let mut k = 0;
    while k < sound.len() {
        let mut e = k + 1;
        while sound[k] && e < sound.len() && sound[e] && joined(e - 1, e) {
            e += 1;
        }
        if e - k < 3 {
            now[k..e].fill(false);
        }
        k = e;
    }
    if now == g.alive {
        return;
    }
    g.alive = now;
    for e in g.shown.drain(..) {
        commands.entity(e).despawn();
    }
    // 見えない範囲を省けるよう、場所ごとにまとめる
    let mut group: std::collections::BTreeMap<[i32; 3], Shape> = default();
    let c = [1.0, 0.0, 0.0, 1.0];
    for (b, _) in g.beams.iter().zip(&g.alive).filter(|(_, a)| **a) {
        let p = b.path[0].0 / 12.0;
        let s = group.entry([p.x as i32, p.y as i32, p.z as i32]).or_default();
        s.sweep(&b.path, &[Vec2::new(-0.17, -0.5), Vec2::new(-0.17, 0.2), Vec2::new(-0.13, 0.24), Vec2::new(0.13, 0.24), Vec2::new(0.17, 0.2), Vec2::new(0.17, -0.5)], c);
        // 両端の小口と、交わるところの止め金
        for (f, k) in [(b.path[0], -1.0), (b.path[b.path.len() - 1], 1.0)] {
            let d = f.1.cross(f.2) * -k;
            let q = |x: f32, y: f32| f.0 + f.1 * x + f.2 * y;
            s.quad([q(-0.17, -0.5), q(0.17, -0.5), q(0.17, 0.2), q(-0.17, 0.2)], d, c);
        }
        let f = b.path[0];
        s.block(f.0 + f.2 * 0.26, f.1 * 0.1, f.2 * 0.04, f.1.cross(f.2) * 0.1, [0.75, 0.0, 0.0, 1.0]);
    }
    let ring: Vec<Vec2> = (0..=8).map(|k| Vec2::from_angle(-k as f32 * PI / 4.0) * 0.045).collect();
    for (f, _) in g.pipes.iter().filter(|(f, h)| (sim.surface(f.0.x, f.0.z) - h).abs() < 0.3) {
        let p = f.0 / 12.0;
        let s = group.entry([p.x as i32, p.y as i32, p.z as i32]).or_default();
        let n = f.2.cross(f.1);
        s.sweep(&[Frame(f.0 - n * 0.2, f.1, f.2, 0.0), Frame(f.0 + n * 0.16, f.1, f.2, 0.36)], &ring, [0.75, 0.0, 0.0, 1.0]);
    }
    g.shown = group
        .into_values()
        .map(|s| commands.spawn((Mesh3d(meshes.add(s.mesh())), MeshMaterial3d(ground.lining.clone()), Transform::default())).id())
        .collect();
}
