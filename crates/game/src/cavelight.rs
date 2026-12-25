//! 坑内の光。カメラのまわりの格子に「空がどれだけ見えるか」と「照明の照り返し」を求め、
//! シェーダーから読む。計算は別スレッドで行い、描画は待たない。見た目だけのもの。

use crate::ground::{GroundLook, GroundMaterials, Uploads, VOL, VOL_STEP, half};
use crate::sim::Sim;
use crate::sky::{MainCamera, Sky};
use bevy::{
    camera::Exposure,
    pbr::AtmosphereSettings,
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use sim_core::{BLOCK, CELL};
use std::{collections::VecDeque, sync::Arc};

pub struct CaveLightPlugin;
impl Plugin for CaveLightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CaveLight>().add_systems(Update, (run, expose).chain());
    }
}

const NX: usize = VOL[0] as usize;
const NY: usize = VOL[1] as usize;
const NZ: usize = VOL[2] as usize;
/// 格子1つが何マスか。
const STEP: i32 = 3;
const _: () = assert!(STEP as f32 / 4.0 == VOL_STEP);

/// 計算に渡す写し。
struct Input {
    /// 格子の始まり（マス）
    origin: [i32; 3],
    heights: Vec<i32>,
    /// 灯りだけが動いたときは、前の写しをそのまま使い回す
    blocks: Arc<Vec<([i32; 3], Box<[i8]>)>>,
    lamps: Vec<Lamp>,
}
#[derive(PartialEq)]
struct Lamp {
    pos: Vec3,
    dir: Vec3,
    /// 全方向なら π
    half_angle: f32,
    /// 光度（カンデラ）と色
    candela: Vec3,
}

pub struct Volume {
    origin: [i32; 3],
    data: Vec<[f32; 4]>,
}

#[derive(Resource, Default)]
pub struct CaveLight {
    task: Option<Task<(Volume, Vec<u8>)>>,
    /// 最後に計算したときの写し。同じなら計算し直さない
    done: Option<Arc<Input>>,
    epoch: u32,
    /// そのときの、掘った空間の版
    rev: u64,
    pub now: Option<Volume>,
    last: f32,
    /// 今の明るさ（EV）
    ev: Option<f32>,
}

impl CaveLight {
    /// 位置 `p` の光。x〜z = 照り返し（lux）、w = 空の見え方。
    pub fn sample(&self, p: Vec3) -> Vec4 {
        let Some(v) = &self.now else { return Vec4::W };
        let q = (p * 4.0 - Vec3::new(v.origin[0] as f32, v.origin[1] as f32, v.origin[2] as f32)) / STEP as f32;
        let q = q.floor();
        if q.cmplt(Vec3::ZERO).any() || q.x >= NX as f32 || q.y >= NY as f32 || q.z >= NZ as f32 {
            return Vec4::W;
        }
        Vec4::from(v.data[at(q.x as usize, q.y as usize, q.z as usize)])
    }
    pub fn ready(&self) -> bool {
        self.now.is_some()
    }
}

#[inline]
fn at(x: usize, y: usize, z: usize) -> usize {
    (z * NY + y) * NX + x
}

fn compute(i: &Input) -> Volume {
    let n = NX * NY * NZ;
    let o = i.origin;
    // 0 = 岩、1 = 坑内、2 = 外
    let mut kind = vec![0u8; n];
    for z in 0..NZ {
        for x in 0..NX {
            let h = i.heights[z * NX + x];
            for y in 0..NY {
                if (o[1] + y as i32 * STEP) * CELL > h {
                    kind[at(x, y, z)] = 2;
                }
            }
        }
    }
    for (b, c) in i.blocks.iter() {
        let lo = [0, 1, 2].map(|k| ((b[k] - o[k]).max(0) + STEP - 1) / STEP);
        let hi = [0, 1, 2].map(|k| (b[k] + BLOCK - o[k] + STEP - 1).div_euclid(STEP).min([NX, NY, NZ][k] as i32));
        for z in lo[2]..hi[2] {
            for y in lo[1]..hi[1] {
                for x in lo[0]..hi[0] {
                    let l = [x, y, z].map(|v| v * STEP);
                    let (cx, cy, cz) = (o[0] + l[0] - b[0], o[1] + l[1] - b[1], o[2] + l[2] - b[2]);
                    let k = &mut kind[at(x as usize, y as usize, z as usize)];
                    if *k == 0 && c[((cy * BLOCK + cz) * BLOCK + cx) as usize] < 4 {
                        *k = 1;
                    }
                }
            }
        }
    }
    let cave: Vec<usize> = (0..n).filter(|k| kind[*k] == 1).collect();
    let mut sky: Vec<f32> = kind.iter().map(|k| if *k == 2 { 1.0 } else { 0.0 }).collect();
    let xyz = |k: usize| (k % NX, k / NX % NY, k / NX / NY);
    let near = |k: usize| {
        let (x, y, z) = xyz(k);
        [
            (x > 0).then(|| k - 1),
            (x + 1 < NX).then(|| k + 1),
            (y > 0).then(|| k - NX),
            (y + 1 < NY).then(|| k + NX),
            (z > 0).then(|| k - NX * NY),
            (z + 1 < NZ).then(|| k + NX * NY),
        ]
    };
    // 外の光を、坑口から奥へ広げる。はじめは距離の2乗に近い速さで弱まる
    let mut q: VecDeque<usize> = VecDeque::new();
    let mut dist = vec![f32::MAX; n];
    for &k in &cave {
        if near(k).iter().flatten().any(|j| kind[*j] == 2) {
            dist[k] = 1.0;
            q.push_back(k);
        }
    }
    let diag: Vec<(i32, i32, i32, f32)> = (-1..=1)
        .flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| (x, y, z, ((x * x + y * y + z * z) as f32).sqrt()))))
        .filter(|d| d.3 > 0.0)
        .collect();
    while let Some(k) = q.pop_front() {
        let (x, y, z) = xyz(k);
        for (dx, dy, dz, l) in &diag {
            let (a, b, c) = (x as i32 + dx, y as i32 + dy, z as i32 + dz);
            if a < 0 || b < 0 || c < 0 || a >= NX as i32 || b >= NY as i32 || c >= NZ as i32 {
                continue;
            }
            let j = at(a as usize, b as usize, c as usize);
            if kind[j] == 1 && dist[k] + l < dist[j] - 1e-3 {
                dist[j] = dist[k] + l;
                q.push_back(j);
            }
        }
    }
    for &k in &cave {
        if dist[k] < f32::MAX {
            let m = dist[k] * VOL_STEP;
            sky[k] = 0.75 / (1.0 + (m / 4.5).powi(2)) * (-m / 26.0).exp();
        }
    }

    // 照明：光線を飛ばし、当たったところの手前に照り返しを置く
    let mut lit = vec![Vec3::ZERO; n];
    let of = Vec3::new(o[0] as f32, o[1] as f32, o[2] as f32);
    for l in &i.lamps {
        const RAYS: usize = 420;
        let (x, y) = l.dir.any_orthonormal_pair();
        let cos = l.half_angle.cos();
        let solid = std::f32::consts::TAU * (1.0 - cos) / RAYS as f32;
        for r in 0..RAYS {
            let c = 1.0 - (r as f32 + 0.5) / RAYS as f32 * (1.0 - cos);
            let (s, a) = ((1.0 - c * c).sqrt(), r as f32 * 2.399963);
            let d = x * s * a.cos() + y * s * a.sin() + l.dir * c;
            let mut last = None;
            let mut p = (l.pos * 4.0 - of) / STEP as f32;
            for _ in 0..150 {
                p += d * 0.7;
                if p.cmplt(Vec3::ZERO).any() || p.x >= NX as f32 || p.y >= NY as f32 || p.z >= NZ as f32 {
                    last = None;
                    break;
                }
                let k = at(p.x as usize, p.y as usize, p.z as usize);
                match kind[k] {
                    0 => break,
                    1 => last = Some(k),
                    _ => {
                        last = None; // 外へ抜けた光は照り返さない
                        break;
                    }
                }
            }
            if let Some(k) = last {
                lit[k] += l.candela * solid * Vec3::new(0.32, 0.29, 0.25);
            }
        }
    }
    if !i.lamps.is_empty() {
        for _ in 0..14 {
            let mut next = vec![Vec3::ZERO; n];
            for &k in &cave {
                let mut s = lit[k] * 2.0;
                let mut w = 2.0;
                for j in near(k).into_iter().flatten() {
                    if kind[j] == 1 {
                        s += lit[j];
                        w += 1.0;
                    } else if kind[j] == 2 {
                        w += 1.0; // 外へ逃げる
                    } else {
                        w += 0.06; // 岩に吸われる分
                    }
                }
                next[k] = s / w;
            }
            lit = next;
        }
    }
    // 光束を照度に直す。1つの格子の面の広さで割り、何度もはね返る分を足す
    let gain = 1.0 / (VOL_STEP * VOL_STEP) * 1.25;
    let mut data: Vec<[f32; 4]> = (0..n).map(|k| (lit[k] * gain).extend(sky[k]).to_array()).collect();
    // 岩の中へ値を広げる。境目を補間したときに暗くにじまないようにするため
    for _ in 0..2 {
        let mut add = Vec::new();
        for k in 0..n {
            if kind[k] != 0 {
                continue;
            }
            let mut s = Vec4::ZERO;
            let mut w = 0.0;
            for j in near(k).into_iter().flatten() {
                if kind[j] != 0 {
                    s += Vec4::from(data[j]);
                    w += 1.0;
                }
            }
            if w > 0.0 {
                add.push((k, s / w));
            }
        }
        for (k, v) in add {
            data[k] = v.to_array();
            kind[k] = 3;
        }
    }
    Volume { origin: o, data }
}

fn run(
    mut cave: ResMut<CaveLight>,
    sim: Option<Res<Sim>>,
    time: Res<Time<Real>>,
    cams: Query<&GlobalTransform, With<MainCamera>>,
    spots: Query<(&GlobalTransform, &SpotLight, &InheritedVisibility)>,
    points: Query<(&GlobalTransform, &PointLight, &InheritedVisibility)>,
    mats: Option<Res<GroundMaterials>>,
    mut up: ResMut<Uploads>,
    mut look: ResMut<GroundLook>,
) {
    let (Some(sim), Some(mats), Some(cam)) = (sim, mats, cams.iter().next()) else { return };
    if let Some(t) = &mut cave.task {
        let Some((v, bytes)) = block_on(poll_once(t)) else { return };
        cave.task = None;
        up.push(&mats.light, [0; 3], VOL, VOL[0] * 8, bytes);
        look.vol_origin = Vec3::new(v.origin[0] as f32, v.origin[1] as f32, v.origin[2] as f32) / 4.0 - VOL_STEP / 2.0;
        cave.now = Some(v);
    }
    if time.elapsed_secs() - cave.last < 0.06 {
        return;
    }
    cave.last = time.elapsed_secs();
    let ahead = cam.translation() + cam.forward() * 14.0;
    let snap = |v: f32, n: usize| ((v * 4.0 / (STEP * 4) as f32).round() as i32) * STEP * 4 - n as i32 * STEP / 2;
    let o = [snap(ahead.x, NX), snap(cam.translation().y + 3.0, NY), snap(ahead.z, NZ)];
    let end = [o[0] + NX as i32 * STEP, o[1] + NY as i32 * STEP, o[2] + NZ as i32 * STEP];
    let w = &sim.world;
    let heights = (0..NZ as i32)
        .flat_map(|z| (0..NX as i32).map(move |x| (x, z)))
        .map(|(x, z)| w.terrain.height_clamped(o[0] + x * STEP, o[2] + z * STEP))
        .collect::<Vec<_>>();
    let rgb = |c: Color| {
        let l = c.to_linear();
        Vec3::new(l.red, l.green, l.blue)
    };
    let four_pi = 4.0 * std::f32::consts::PI;
    let mut lamps: Vec<Lamp> = spots
        .iter()
        .filter(|s| s.2.get())
        .map(|(t, s, _)| Lamp { pos: t.translation(), dir: *t.forward(), half_angle: s.outer_angle * 0.8, candela: rgb(s.color) * s.intensity / four_pi })
        .chain(points.iter().filter(|s| s.2.get()).map(|(t, s, _)| Lamp {
            pos: t.translation(),
            dir: Vec3::NEG_Y,
            half_angle: std::f32::consts::PI,
            candela: rgb(s.color) * s.intensity / four_pi,
        }))
        .collect();
    let eye = cam.translation();
    lamps.retain(|l| l.pos.distance(eye) < 60.0 && l.candela.max_element() > 1.0);
    lamps.sort_by(|a, b| a.pos.distance_squared(eye).total_cmp(&b.pos.distance_squared(eye)));
    lamps.truncate(16);
    // 岩の写しは数MBあり、毎回作ると画面が引っかかる。前と同じ所は、比べるだけで済ませる
    let old = cave.done.take().filter(|_| cave.epoch == sim.epoch);
    cave.epoch = sim.epoch;
    let near = || {
        w.voxels.blocks.iter().map(|(k, b)| (k.map(|v| v as i32 * BLOCK), &b.c)).filter(|(b, _)| (0..3).all(|k| b[k] < end[k] && b[k] + BLOCK > o[k]))
    };
    let still = std::mem::replace(&mut cave.rev, w.voxels.rev) == w.voxels.rev;
    let same = old.filter(|i| near().map(|n| n.0).eq(i.blocks.iter().map(|b| b.0)) && (still || near().zip(i.blocks.iter()).all(|(a, b)| a.1 == &b.1)));
    if let Some(i) = same.as_ref().filter(|i| i.origin == o && i.heights == heights && i.lamps == lamps) {
        cave.done = Some(i.clone());
        return;
    }
    let blocks = same.map_or_else(|| Arc::new(near().map(|(b, c)| (b, c.clone())).collect()), |i| i.blocks.clone());
    let input = Arc::new(Input { origin: o, heights, blocks, lamps });
    cave.done = Some(input.clone());
    cave.task = Some(AsyncComputeTaskPool::get().spawn(async move {
        let v = compute(&input);
        let bytes = v.data.iter().flat_map(|p| p.map(|c| half(c.min(60_000.0)).to_le_bytes())).flatten().collect();
        (v, bytes)
    }));
}

/// 目がいちばん暗さに慣れたときの露出。満月の夜道が、暗いなりに見分けられる明るさ。
const NIGHT: f32 = -2.5;

/// 目の慣れ。見ている先の明るさに、ゆっくり露出を合わせる。
fn expose(mut cave: ResMut<CaveLight>, sky: Res<Sky>, mut look: ResMut<GroundLook>, sim: Option<Res<Sim>>, time: Res<Time<Real>>, spots: Query<(&GlobalTransform, &SpotLight, &InheritedVisibility)>, mut cams: Query<(&GlobalTransform, &mut Exposure, &mut AtmosphereSettings), With<MainCamera>>) {
    let Some(sim) = sim else { return };
    let sun_up = crate::sky::sun_direction(sky.hour).y;
    // 空の明るさ（lux）。日が沈むと急に暗くなる
    let day = 11_000.0 * smooth(-0.12, 0.35, sun_up).powf(1.6) + 0.02 + crate::sky::moonlight(sun_up) * 0.25;
    if (look.sky_lux - day).abs() > day * 0.01 {
        look.sky_lux = day;
    }
    // 日が落ちたら、昼と同じ明るさには合わせず、暮れた暗さを残す
    let dusk = smooth(0.12, -0.06, sun_up);
    let mut want = 0.0;
    let mut open = 0.0f32;
    let mut n = 0.0;
    for (t, ..) in &cams {
        let eye = t.translation();
        open = open.max(cave.sample(eye).w);
        // 開けた所では、見ている先に日が当たっているか。山の陰の谷では、目が少し暗さに慣れる
        let toward = crate::sky::sun_direction(sky.hour);
        let sunny = |d: Vec3| {
            let hidden = |from: Vec3, d: Vec3, far: f32| {
                let under = |s: f32| {
                    let p = from + d * s;
                    sim.surface(p.x, p.z) > p.y
                };
                let (mut last, mut s) = (0.0, 1.5);
                while s < far {
                    if under(s) {
                        // 歩幅の分だけ地面に潜っている。潜ったままだと、見下ろしたとき日なたを日陰と取り違え、画面が白くなる。
                        // 真上へ戻すと、崖では上の日なたへ飛ぶので、視線に沿って地表を探す
                        for _ in 0..7 {
                            let m = (last + s) / 2.0;
                            if under(m) { s = m } else { last = m }
                        }
                        return Some(from + d * last);
                    }
                    last = s;
                    s *= 1.13;
                }
                None
            };
            hidden(eye, d, 260.0).is_none_or(|p| hidden(p + Vec3::Y * 0.8, toward, 220.0).is_none())
        };
        for (x, y) in [(0.0, 0.0), (-0.42, 0.0), (0.42, 0.0), (0.0, 0.24), (0.0, -0.24)] {
            let d = (*t.forward() + *t.right() * x + *t.up() * y).normalize();
            let lit = sunny(d);
            let hit = crate::machines::ray(&sim, eye, d, 26.0);
            let end = hit.unwrap_or(eye + d * 26.0) - d * 0.5;
            // 照明が当たっている面は、照り返しよりずっと明るい
            let direct: f32 = if hit.is_none() { 0.0 } else {
                spots.iter().filter(|(_, _, v)| v.get()).map(|(g, l, _)| {
                    let v = end - g.translation();
                    let r2 = v.length_squared().max(0.5);
                    let c = v.normalize_or_zero().dot(*g.forward());
                    l.intensity / 12.566 / r2 * smooth(l.outer_angle.cos(), l.inner_angle.cos(), c) * 0.7
                }).sum()
            };
            for (p, w, add) in [(eye.lerp(end, 0.4), 0.6, 0.0), (end, 1.0, direct)] {
                let l = cave.sample(p);
                let lux = (l.x + l.y + l.z) / 3.0 + add + l.w * day * if l.w <= 0.98 { 1.0 } else if lit { 1.9 } else { 0.62 };
                want += (lux.max(0.1) / 2.5).log2() * w;
                n += w;
            }
        }
    }
    if n == 0.0 {
        return;
    }
    let level = want / n;
    // 暗い坑内では、目が慣れても外ほどには明るく見えない。灯りの届かない所は闇のまま残す
    let gloom = (12.4 - level).clamp(0.0, 9.0) * 0.17 * (1.0 - open);
    let target = (level - 0.35 + gloom + dusk * open * 0.9).clamp(NIGHT, 13.4) + sky.ev;
    let k = 1.0 - (-time.delta_secs() * 2.2).exp();
    let ev = match cave.ev {
        Some(e) if !sky.instant => e + (target - e) * k,
        _ => target,
    };
    if cave.ready() {
        cave.ev = Some(ev);
    }
    for (t, mut e, mut a) in &mut cams {
        if e.ev100 != ev {
            e.ev100 = ev;
        }
        // 坑内にいるときは、出口までの距離を空気のかすみの計算へ渡す
        let mut mouth = 0.0;
        if cave.sample(t.translation()).w < 0.6 {
            while mouth < 60.0 && cave.sample(t.translation() + t.forward() * mouth).w < 0.6 {
                mouth += 1.5;
            }
            mouth = if mouth >= 60.0 { 4000.0 } else { mouth.max(0.5) };
        }
        // 下の19桁が出口までの距離（cm）、上の13桁が雲の流れ（0.25秒ごと）
        let pack = (mouth * 100.0) as u32 | ((time.elapsed_secs() * 4.0) as u32 & 0x1FFF) << 19;
        if a.sky_max_samples != pack {
            a.sky_max_samples = pack;
        }
    }
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
