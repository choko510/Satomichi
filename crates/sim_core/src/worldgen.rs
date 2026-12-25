//! 最初の地形を作る。どのPCでも同じになるよう、整数だけで計算する。
//!
//! 広い範囲（約4km四方、8m間隔）で山と谷を作って雨で削り、
//! 遊ぶ範囲（1024m四方）を取り出して、1m間隔でもう一度細かく削る。
//!
//! 北（z が小さい側）が川上。峡谷を抜けた川が、南の広い谷へ出る。
//! 道を作る場所は3つ：峠のトンネル（南の谷から東の集落へ）、川沿いの崖の道（峡谷）、
//! 奥の集落への道（峡谷の途中から、支流の奥へ）。

use crate::noise::*;
use crate::soil::*;
use crate::terrain::Terrain;
use crate::units::*;
use crate::world::{Config, World};

/// 広い範囲の1辺の点の数と間隔（m）。
pub const MACRO_N: usize = 512;
pub const MACRO_STEP: i64 = 8;
/// 広い範囲の左上が、遊ぶ範囲から見てどこにあるか（m）。
pub const MACRO_ORIGIN: i64 = -1536;

const MG: i64 = METER_G as i64;
const MH: i64 = METER as i64;

#[derive(Clone, Debug)]
pub struct Road {
    /// 中心線（g単位の x, z と、0.01mm の高さ）
    pub points: Vec<[i64; 3]>,
    pub half: i64,
    /// 使われなくなった細い旧道か
    pub old: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub x: i32,
    pub z: i32,
    /// 向き（0〜255 で1周）
    pub yaw: u8,
    pub kind: u8,
    /// 大きさ（128 = 標準）
    pub scale: u8,
}

/// 木の種類
pub mod tree {
    pub const CEDAR: u8 = 0;
    pub const CEDAR_TALL: u8 = 1;
    pub const BROADLEAF: u8 = 2;
    pub const BUSH: u8 = 3;
    /// 標準の高さ（m）。モデル（tools/blender/trees.py）と同じ
    pub const HEIGHT: [u8; 4] = [18, 24, 10, 2];
}

#[derive(Clone, Debug, Default)]
pub struct Paddy {
    /// 中心と半分の大きさ（g単位）、向き、水面の高さ（0.01mm）
    pub at: [i64; 2],
    pub half: [i64; 2],
    pub level: i64,
}

/// 道を作る場所。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum SiteKind {
    /// 山を貫く
    #[default]
    Tunnel,
    /// 片側が山、片側が川
    Cliff,
    /// 崖の道と、短いトンネル
    Deep,
    /// 細い旧道と、曲がった古い隧道を広げる
    Old,
    /// 旧道のつづら折りを広げる
    Bends,
}
impl SiteKind {
    /// 崖の仕事があるか
    pub fn cliff(self) -> bool {
        self != SiteKind::Tunnel
    }
    /// 山を貫くか
    pub fn bore(self) -> bool {
        !matches!(self, SiteKind::Cliff | SiteKind::Bends)
    }
    /// 古い道を広げる仕事か
    pub fn widen(self) -> bool {
        matches!(self, SiteKind::Old | SiteKind::Bends)
    }
}
#[derive(Clone, Debug)]
pub struct Place {
    pub kind: SiteKind,
    pub name: &'static str,
    /// 工事の起点と終点（道の端）
    pub start: [i64; 3],
    pub goal: [i64; 3],
    /// 重機置き場の中心と、広さの半分
    pub yard: [i64; 3],
    pub yard_half: [i64; 2],
    /// おすすめの道筋。杭や自動操作が使うだけで、このとおりに作らなくてよい
    pub line: Vec<[i64; 3]>,
    /// 広げる前の、細い道の中心線。1m ごと
    pub old: Vec<[i64; 3]>,
    /// 古い隧道の両端。`old` の点の番号
    pub mouths: Option<[usize; 2]>,
}
impl Place {
    /// 崖の道で、置き場から工事の起点へ出る砂利の道の、両端。
    pub fn spur(&self) -> Option<[[i64; 3]; 2]> {
        let y = self.yard;
        self.kind.cliff().then_some([[y[0] - 2 * MG, y[1] - self.yard_half[1] + 3 * MG, y[2]], self.start])
    }
}

/// 田のまわりの用水路のひと続き。両端は暗渠の口。
#[derive(Clone, Debug, Default)]
pub struct Canal {
    /// 中心線（x, z, 水面の高さ）
    pub points: Vec<[i64; 3]>,
    /// 点ごとの、岸と壁の上端の高さ
    pub top: Vec<i64>,
}
impl Canal {
    /// 水のある幅の半分と、壁の厚み
    pub const HALF: i64 = 3 * MG / 4;
    pub const WALL: i64 = MG * 32 / 100;
    /// 底までの深さ
    pub const DEEP: i64 = MH * 35 / 100;

    /// 中心線からの離れと、いちばん近い所の水面、岸の高さ。端は、まっすぐな壁で閉じる。`pad` より遠ければ None。
    pub fn near(&self, q: [i64; 2], pad: i64) -> Option<(i64, i64, i64)> {
        let mut best = (i64::MAX, 0, 0);
        let last = self.points.len().saturating_sub(2);
        for (k, s) in self.points.windows(2).enumerate() {
            let (a, b) = (s[0], s[1]);
            if q[0] < a[0].min(b[0]) - pad || q[0] > a[0].max(b[0]) + pad || q[1] < a[1].min(b[1]) - pad || q[1] > a[1].max(b[1]) + pad {
                continue;
            }
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let len2 = (dx * dx + dz * dz).max(1);
            let run = ((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) * 4096 / len2;
            let t = run.clamp(0, 4096);
            let (ex, ez) = (q[0] - a[0] - dx * t / 4096, q[1] - a[1] - dz * t / 4096);
            let mut d = isqrt64(ex * ex + ez * ez);
            if k == 0 && run < 0 || k == last && run > 4096 {
                let len = isqrt64(len2);
                let side = ((q[0] - a[0]) * dz - (q[1] - a[1]) * dx).abs() / len;
                // 暗渠の口の壁（厚さ60cm）の下まで掘っておく
                d = side.max((run - t).abs() * len / 4096 + Self::HALF - 3 * MG / 10);
            }
            if d < best.0 {
                best = (d, a[2] + (b[2] - a[2]) * t / 4096, self.top[k] + (self.top[k + 1] - self.top[k]) * t / 4096);
            }
        }
        (best.0 < pad).then_some(best)
    }
}

/// 田の列に沿って、用水路を引く。北の暗渠から出て、東の道との間を一段ずつ下り、南の暗渠へ入る。
fn canals(paddies: &[Paddy]) -> Vec<Canal> {
    let level = |r: usize| paddies[r * 2 + 1].level;
    // 水面。田の列ごとに一段ずつ下がる
    let steps: Vec<(i64, i64)> = (0..7).map(|k| if k == 0 { (0, level(0) - MH * 45 / 100) } else { (if k == 1 { 791 * MG } else { (1627 + (k - 2) * 46) * MG / 2 }, level(k as usize - 1) - MH * 75 / 100) }).collect();
    let water = |z: i64| {
        let k = steps.iter().rposition(|s| z >= s.0).unwrap_or(0);
        steps[k].1
    };
    // 岸の高さは、段の間をなだらかにつなぐ
    let bank = |z: i64| {
        let c = |k: i64| if k < 0 { 789 * MG } else { (802 + 23 * k) * MG };
        let lv = |k: i64| steps[(k + 1) as usize].1 + MH * 42 / 100;
        let k = (0..6).rev().find(|k| z >= c(*k - 1)).unwrap_or(0);
        let (a, b) = (c(k - 1), c(k));
        lv(k - 1) + (lv(k) - lv(k - 1)) * (z - a).clamp(0, b - a) / (b - a)
    };
    let corner = [[313 * MG, 787 * MG], [374 * MG + MG / 2, 787 * MG], [379 * MG + MG / 2, 932 * MG], [322 * MG, 932 * MG]];
    let mut line: Vec<[i64; 2]> = vec![corner[0]];
    for k in 1..3 {
        let c = corner[k];
        let toward = |o: [i64; 2]| {
            let d = [o[0] - c[0], o[1] - c[1]];
            let l = isqrt64(d[0] * d[0] + d[1] * d[1]).max(1);
            [c[0] + d[0] * 4 * MG / l, c[1] + d[1] * 4 * MG / l]
        };
        let (a, b) = (toward(corner[k - 1]), toward(corner[k + 1]));
        line.extend((0..=8).map(|s| [0, 1].map(|i| (a[i] * (8 - s) * (8 - s) + c[i] * 2 * (8 - s) * s + b[i] * s * s) / 64)));
    }
    line.push(corner[3]);
    // 田へ渡る道の下は、暗渠でくぐる
    let gap = |q: &[i64; 2]| q[0] > 370 * MG && [837, 883].iter().any(|z| (q[1] - z * MG).abs() < 9 * MG / 4);
    let mut out = vec![Canal::default()];
    for s in line.windows(2) {
        let d = [s[1][0] - s[0][0], s[1][1] - s[0][1]];
        let n = (isqrt64(d[0] * d[0] + d[1] * d[1]) * 4 / MG).max(1);
        for k in 0..n {
            let q = [s[0][0] + d[0] * k / n, s[0][1] + d[1] * k / n];
            if gap(&q) {
                if out.last().is_some_and(|c| !c.points.is_empty()) {
                    out.push(Canal::default());
                }
                continue;
            }
            let c = out.last_mut().unwrap();
            c.points.push([q[0], q[1], water(q[1])]);
            c.top.push(bank(q[1]));
        }
    }
    // まっすぐで、高さの変わらない所の点を減らす
    for c in &mut out {
        let keep: Vec<bool> = (0..c.points.len())
            .map(|i| {
                let Some((a, b)) = i.checked_sub(1).and_then(|p| c.points.get(p)).zip(c.points.get(i + 1)) else { return true };
                let q = c.points[i];
                let bent = ((q[0] - a[0]) * (b[1] - q[1]) - (q[1] - a[1]) * (b[0] - q[0])).abs() > 600;
                bent || a[2] != q[2] || b[2] != q[2] || i % 16 == 0
            })
            .collect();
        let mut k = keep.iter();
        c.points.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        c.top.retain(|_| *k.next().unwrap());
    }
    out
}

/// 地形のほかに、置くものの一覧。
#[derive(Clone, Default)]
pub struct Features {
    pub macro_h: Vec<i32>,
    pub roads: Vec<Road>,
    /// 川の中心線（x, z, 水面の高さ）
    pub river: Vec<[i64; 3]>,
    pub river_half: i64,
    pub trees: Vec<Site>,
    pub houses: Vec<Site>,
    pub paddies: Vec<Paddy>,
    pub places: Vec<Place>,
    /// 支流の中心線と、水のある幅の半分
    pub stream: Vec<[i64; 3]>,
    pub stream_half: i64,
    pub canals: Vec<Canal>,
}

pub(crate) fn isqrt64(v: i64) -> i64 {
    if v <= 0 {
        return 0;
    }
    let mut x = 1i64 << ((64 - v.leading_zeros()).div_ceil(2));
    loop {
        let y = (x + v / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// 折れ線までの距離、いちばん近い点の高さ、始点からの割合の番号。
pub(crate) fn polyline(q: [i64; 2], line: &[[i64; 3]]) -> (i64, i64) {
    let mut best = (i64::MAX, 0);
    for s in line.windows(2) {
        let (a, b) = (s[0], s[1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let len2 = (dx * dx + dz * dz).max(1);
        let t = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) * 4096 / len2).clamp(0, 4096);
        let (ex, ez) = (q[0] - a[0] - dx * t / 4096, q[1] - a[1] - dz * t / 4096);
        let d = ex * ex + ez * ez;
        if d < best.0 {
            best = (d, a[2] + (b[2] - a[2]) * t / 4096);
        }
    }
    (isqrt64(best.0), best.1)
}

/// 折れ線をなめらかな曲線に直す（中点どうしをつなぐ2次曲線）。
pub(crate) fn smooth(points: &[[i64; 3]], steps: i64) -> Vec<[i64; 3]> {
    let mut out = vec![points[0]];
    for i in 1..points.len() - 1 {
        let mid = |a: [i64; 3], b: [i64; 3]| [0, 1, 2].map(|k| (a[k] + b[k]) / 2);
        let a = if i == 1 { points[0] } else { mid(points[i - 1], points[i]) };
        let b = if i == points.len() - 2 { points[i + 1] } else { mid(points[i], points[i + 1]) };
        let c = points[i];
        for s in 1..=steps {
            let t = s;
            let u = steps - s;
            out.push([0, 1, 2].map(|k| (a[k] * u * u + c[k] * 2 * u * t + b[k] * t * t) / (steps * steps)));
        }
    }
    if points.len() == 2 {
        out.push(points[1]);
    }
    out
}

pub(crate) fn mix(a: i64, b: i64, t: i64) -> i64 {
    a + ((b - a) * t >> 16)
}

/// 雨粒で山肌を削る。高さは 0.01mm、`step` は格子の間隔（m）。
fn erode(h: &mut [i64], n: usize, step: i64, drops: u32, life: u32, seed: u32, mask: &dyn Fn(usize) -> i64) {
    let q = 256i64;
    for d in 0..drops {
        let r = hash3(d as i32, 0, 1, seed);
        let r2 = hash3(d as i32, 1, 2, seed);
        let lim = (n as i64 - 3) * q;
        let mut x = q + (r as i64 * (lim - q) >> 32);
        let mut z = q + (r2 as i64 * (lim - q) >> 32);
        let (mut dx, mut dz) = (0i64, 0i64);
        let (mut sed, mut water, mut speed) = (0i64, 256i64, 256i64);
        for _ in 0..life {
            let (ix, iz) = ((x / q) as usize, (z / q) as usize);
            let (fx, fz) = (x % q, z % q);
            let i = iz * n + ix;
            let (h00, h10, h01, h11) = (h[i], h[i + 1], h[i + n], h[i + n + 1]);
            let gx = ((h10 - h00) * (q - fz) + (h11 - h01) * fz) / q;
            let gz = ((h01 - h00) * (q - fx) + (h11 - h10) * fx) / q;
            let here =
                (h00 * (q - fx) * (q - fz) + h10 * fx * (q - fz) + h01 * (q - fx) * fz + h11 * fx * fz) / (q * q);
            let gl = isqrt64((gx / 8).pow(2) + (gz / 8).pow(2)).max(1) * 8;
            dx = (dx * 20 - gx * 256 / gl * 236) / 256;
            dz = (dz * 20 - gz * 256 / gl * 236) / 256;
            let l = isqrt64(dx * dx + dz * dz);
            if l == 0 {
                break;
            }
            dx = dx * q / l;
            dz = dz * q / l;
            x += dx;
            z += dz;
            if x < q || z < q || x >= lim || z >= lim {
                break;
            }
            let (jx, jz) = ((x / q) as usize, (z / q) as usize);
            let (kx, kz) = (x % q, z % q);
            let j = jz * n + jx;
            let next = (h[j] * (q - kx) * (q - kz)
                + h[j + 1] * kx * (q - kz)
                + h[j + n] * (q - kx) * kz
                + h[j + n + 1] * kx * kz)
                / (q * q);
            let dh = next - here;
            let cap = ((-dh).max(step * MH / 200) * speed / 256 * water / 256) * 3;
            let put = |h: &mut [i64], v: i64| {
                h[i] += v * (q - fx) * (q - fz) / (q * q);
                h[i + 1] += v * fx * (q - fz) / (q * q);
                h[i + n] += v * (q - fx) * fz / (q * q);
                h[i + n + 1] += v * fx * fz / (q * q);
            };
            if sed > cap || dh > 0 {
                let v = if dh > 0 { dh.min(sed) } else { (sed - cap) / 4 };
                sed -= v;
                put(h, v);
            } else {
                let v = ((cap - sed) / 4).min(-dh) * mask(i) >> 16;
                sed += v;
                // 削る場所は少し広げ、針のような溝を防ぐ
                put(h, -v / 2);
                for k in [i - 1, i + 2, i - n, i + 2 * n] {
                    if k < h.len() {
                        h[k] -= v / 8;
                    }
                }
            }
            speed = isqrt64((speed * speed - dh * 256 * 3 / (step * MH / 4)).max(64)).clamp(16, 1024);
            water = water * 251 / 256;
            if water < 8 {
                break;
            }
        }
    }
}

/// 3次Bスプラインの重み（合計 6*n^3）。
fn bspline(k: i64, n: i64) -> [i64; 4] {
    let (t, u) = (k, n - k);
    [
        u * u * u,
        3 * t * t * t - 6 * t * t * n + 4 * n * n * n,
        -3 * t * t * t + 3 * t * t * n + 3 * t * n * n + n * n * n,
        t * t * t,
    ]
}

/// 粗い格子から、なめらかに値を取る。`x`,`z` は細かい格子の番号、`n` は1マスの分割数。
fn sample(src: &[i64], w: usize, x: i64, z: i64, n: i64) -> i64 {
    let (ix, iz) = (x.div_euclid(n), z.div_euclid(n));
    let (wx, wz) = (bspline(x.rem_euclid(n), n), bspline(z.rem_euclid(n), n));
    let mut sum = 0i64;
    for (j, b) in wz.iter().enumerate() {
        let row = (iz + j as i64 - 1).clamp(0, w as i64 - 1) as usize * w;
        let mut r = 0;
        for (i, a) in wx.iter().enumerate() {
            r += src[row + (ix + i as i64 - 1).clamp(0, w as i64 - 1) as usize] * a;
        }
        sum += r / (6 * n * n * n) * b;
    }
    sum / (6 * n * n * n)
}

/// m と 0.1m から点を作る。
const fn p(x: i64, z: i64, h_dm: i64) -> [i64; 3] {
    [x * MG, z * MG, h_dm * MH / 10]
}

/// 南の谷を作ったときの座標は、北西の角が原点だった。いまは 512m 南にある。
const S: i64 = 512;

/// 峡谷らしさ（0〜1）。南の広い谷では 0、北へ行くと 1。
fn gorge(z: i64) -> i64 {
    smoothstep(655 * MG, 535 * MG, z)
}

fn west_axis(z: i64, seed: u32) -> i64 {
    // 南の谷ではほぼまっすぐ、離れるほど曲がる
    let far = (z - (256 + S) * MG).abs().min(1400 * MG);
    let wide = 72 * MG
        + (gnoise(z - S * MG, 0, 620 * MG, seed ^ 0x11) * (far / 5) >> 16)
        + (gnoise(z - S * MG, 9, 160 * MG, seed ^ 0x12) * (14 * MG) >> 16);
    // 峡谷では、ゆるく蛇行しながら山の間を抜ける
    let bend = gnoise(z, 21, 190 * MG, seed ^ 0x13) * (58 * MG) / ONE;
    let tight = 150 * MG + bend + (gnoise(z, 5, 700 * MG, seed ^ 0x14) * ((S * MG - z).max(0) / 4) >> 16);
    mix(wide, tight, smoothstep(700 * MG, 480 * MG, z))
}
/// 本流の中心。
fn river_x(z: i64, seed: u32) -> i64 {
    let wide = -16 * MG + (gnoise(z - S * MG, 3, 150 * MG, seed ^ 0x61) * (30 * MG) >> 16);
    west_axis(z, seed) + mix(wide, 0, gorge(z))
}
/// 谷底の、もとになる高さ。峡谷では傾きが増す。
fn base_level(z: i64) -> i64 {
    let up = (560 * MG - z).clamp(0, 900 * MG);
    48 * MH - (z - (256 + S) * MG) * 11 / 1000 * MH / MG + up * 9 / 1000 * MH / MG
}
/// 峠道のふもと。里の北の谷の奥の高さ。
fn foot() -> i64 {
    base_level(640 * MG) + 36 * MH / 10
}
/// 峡谷の中で、支流が合わさる開けた所。
const JOIN_Z: i64 = 282;
fn opening(z: i64) -> i64 {
    smoothstep(62 * MG, 26 * MG, (z - JOIN_Z * MG).abs())
}

/// 支流。奥の集落から流れ出て、峡谷の開けた所で本流に注ぐ。(x, z) は m。
fn stream_line(seed: u32) -> Vec<[i64; 3]> {
    let end = river_x((JOIN_Z - 6) * MG, seed) / MG;
    let lv = base_level(JOIN_Z * MG) / (MH / 10);
    let up = |k: i64| lv + k;
    smooth(
        &[
            p(842, -90, up(400)),
            p(790, 10, up(330)),
            p(742, 78, up(280)),
            p(668, 128, up(232)),
            p(612, 184, up(200)),
            p(545, 208, up(178)),
            p(480, 200, up(152)),
            p(425, 166, up(122)),
            p(362, 158, up(92)),
            p(300, 190, up(62)),
            p(262, 236, up(36)),
            p(end + 34, 268, up(16)),
            p(end, JOIN_Z - 6, up(0)),
        ],
        10,
    )
}
/// 奥の集落の真ん中。
const DEEP: [i64; 2] = [556, 236];

/// 谷底なら、その高さ（0.01mm）を返す。谷底は川が作った平らな土地で、山の侵食の基準になる。
fn valley_floor(x: i64, z: i64, stream: &[[i64; 3]], seed: u32) -> Option<i64> {
    let base = base_level(z);
    let edge = fbm(x, z - S * MG, 90 * MG, 3, seed ^ 0x22) * (16 * MG) / ONE;
    let west = (x - west_axis(z, seed)).abs();
    let g = gorge(z);
    let wide = mix(112 * MG, 60 * MG, smoothstep(300 * MG, 900 * MG, (z - (256 + S) * MG).abs()));
    let narrow = 10 * MG + (opening(z) * (46 * MG) >> 16);
    if west + mix(edge, edge / 4, g) < mix(wide, narrow, g) {
        return Some(base + (west - 40 * MG).max(0) * 12 / 1000 * MH / MG);
    }
    // 東の谷（集落）。南で本流に合流する
    let east = [p(405, 90 + S, 0), p(398, 250 + S, 0), p(374, 420 + S, 0), p(330, 700 + S, 0), p(190, 1050 + S, 0), p(60, 1250 + S, 0)];
    let (de, _) = polyline([x, z], &east);
    let width = mix(104 * MG, 30 * MG, smoothstep((330 + S) * MG, (640 + S) * MG, z));
    let width = mix(width, 24 * MG, smoothstep((190 + S) * MG, (70 + S) * MG, z));
    let lift = smoothstep((1100 + S) * MG, (300 + S) * MG, z) * (2 * MH) >> 16;
    if de + edge < width {
        return Some(base_level(z.max(560 * MG)) + lift + de * 22 / 1000 * MH / MG);
    }
    // 支流と、奥の集落のある小さな盆地
    let (ds, lv) = polyline([x, z], stream);
    let c = isqrt64((x - DEEP[0] * MG).pow(2) + ((z - DEEP[1] * MG) * 5 / 4).pow(2));
    let w = 8 * MG + (smoothstep(96 * MG, 44 * MG, c) * (74 * MG) >> 16) + (smoothstep(610 * MG, 720 * MG, x) * (22 * MG) >> 16);
    (ds + edge / 3 < w).then(|| lv + MH + (ds - 6 * MG).max(0) * 35 / 1000 * MH / MG)
}

/// 行ごとに分けて並列に計算する。結果は順番どおりに並ぶ。
fn rows<T: Send + Clone + Default>(w: usize, h: usize, f: impl Fn(usize, usize) -> T + Sync) -> Vec<T> {
    let mut out = vec![T::default(); w * h];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::Mutex::new(out.chunks_mut(w).enumerate());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let Some((j, row)) = next.lock().unwrap().next() else {
                        break;
                    };
                    for (i, v) in row.iter_mut().enumerate() {
                        *v = f(i, j);
                    }
                }
            });
        }
    });
    out
}

/// 隆起と川の侵食をくり返して、尾根と谷を作る（ストリームパワー則、陰解法）。
fn carve_mountains(h: &mut [i64], fixed: &[bool], uplift: &[i64], talus: &[i64], n: usize, step: i64, times: usize) {
    use std::cmp::Reverse;
    let nb: [(isize, i64); 8] = {
        let w = n as isize;
        let d = step * 1448 / 1024;
        [(1, step), (-1, step), (w, step), (-w, step), (w + 1, d), (w - 1, d), (-w + 1, d), (-w - 1, d)]
    };
    let edge = |i: usize| i.is_multiple_of(n) || i % n == n - 1 || i < n || i >= n * (n - 1);
    for _ in 0..times {
        // くぼ地を埋めながら、低い方から順番を付ける
        let mut heap = std::collections::BinaryHeap::new();
        let mut seen = vec![false; n * n];
        for i in 0..n * n {
            if fixed[i] || edge(i) {
                seen[i] = true;
                heap.push(Reverse((h[i], i)));
            }
        }
        let mut order = Vec::with_capacity(n * n);
        while let Some(Reverse((_, i))) = heap.pop() {
            order.push(i);
            if edge(i) {
                continue;
            }
            for (o, _) in nb {
                let j = (i as isize + o) as usize;
                if !seen[j] {
                    seen[j] = true;
                    h[j] = h[j].max(h[i] + 40);
                    heap.push(Reverse((h[j], j)));
                }
            }
        }
        // いちばん急な下り先
        let recv: Vec<(u32, i64)> = (0..n * n)
            .map(|i| {
                if fixed[i] || edge(i) {
                    return (i as u32, 0);
                }
                let mut best = (i as u32, 0, 0);
                for (o, d) in nb {
                    let j = (i as isize + o) as usize;
                    let s = (h[i] - h[j]) * 64 / d;
                    if s > best.2 {
                        best = (j as u32, d, s);
                    }
                }
                (best.0, best.1)
            })
            .collect();
        let mut area = vec![step * step; n * n];
        for &i in order.iter().rev() {
            let r = recv[i].0 as usize;
            if r != i {
                area[r] += area[i];
            }
        }
        for &i in &order {
            let (r, d) = recv[i];
            if r as usize == i {
                continue;
            }
            let f = isqrt64(area[i]) * 6554 / d;
            let v = ((h[i] + uplift[i]) * ONE + f * h[r as usize]) / (ONE + f);
            h[i] = v.min(h[r as usize] + d * talus[i]);
        }
    }
}

/// 広い範囲の山と谷。粗い格子から始めて、だんだん細かくする。
fn mountains(seed: u32) -> Vec<i64> {
    let stream = stream_line(seed);
    let valley_floor = |x: i64, z: i64, seed: u32| valley_floor(x, z, &stream, seed);
    let mut n = MACRO_N / 4;
    let mut step = MACRO_STEP * 4;
    let mut h: Vec<i64> = Vec::new();
    for (level, times) in [(0, 70), (1, 26), (2, 12)] {
        let at = |i: usize, j: usize| ((i as i64 * step + MACRO_ORIGIN) * MG, (j as i64 * step + MACRO_ORIGIN) * MG);
        let floor = rows(n, n, |i, j| {
            let (x, z) = at(i, j);
            valley_floor(x, z, seed)
        });
        let prev = std::mem::take(&mut h);
        h = rows(n, n, |i, j| {
            let (x, z) = at(i, j);
            if let Some(f) = floor[j * n + i] {
                return f;
            }
            let noise = fbm(x, z, 300 * MG, 5, seed ^ 0x33);
            if level == 0 {
                90 * MH + noise * (40 * MH) / ONE
            } else {
                sample(&prev, n / 2, i as i64, j as i64, 2) + noise * (2 * MH) / ONE
            }
        });
        let up = rows(n, n, |i, j| {
            let (x, z) = at(i, j);
            (8 * MH + fbm(x, z, 900 * MG, 3, seed ^ 0x34) * (6 * MH) / ONE).max(3 * MH)
        });
        let talus = rows(n, n, |i, j| {
            let (x, z) = at(i, j);
            let near = (x - 240 * MG).abs() < 80 * MG && (z - (256 + S) * MG).abs() < 330 * MG || z < 620 * MG && z > -60 * MG && x < 620 * MG;
            MH * if near { 98 } else { 78 } / 100 + fbm(x, z, 200 * MG, 3, seed ^ 0x35) * (MH * 22 / 100) / ONE
        });
        let fixed: Vec<bool> = floor.iter().map(|f| f.is_some()).collect();
        carve_mountains(&mut h, &fixed, &up, &talus, n, step, times);
        if level < 2 {
            n *= 2;
            step /= 2;
        }
    }
    // 侵食の計算は格子の向きに沿った平らな面を残すので、ならしてから細かい凹凸を足し、雨で削る
    let world = |i: usize| (i as i64 * MACRO_STEP + MACRO_ORIGIN) * MG;
    let mut h = rows(n, n, |i, j| {
        let (x, z) = (world(i), world(j));
        if let Some(f) = valley_floor(x, z, seed) {
            return f;
        }
        let (mut s, mut w, mut near) = (0, 0, ONE);
        for (dj, a) in [(-1i64, 1i64), (0, 2), (1, 1)] {
            for (di, b) in [(-1i64, 1i64), (0, 2), (1, 1)] {
                let (u, v) = ((i as i64 + di).clamp(0, n as i64 - 1), (j as i64 + dj).clamp(0, n as i64 - 1));
                s += h[(v * n as i64 + u) as usize] * a * b;
                w += a * b;
                if valley_floor(world(u as usize), world(v as usize), seed).is_some() {
                    near = ONE / 4;
                }
            }
        }
        let rough = fbm(x, z, 110 * MG, 4, seed ^ 0x36) * (17 * MH) / ONE
            + (ridged(x, z, 70 * MG, 3, seed ^ 0x37) - ONE / 2) * (15 * MH) / ONE;
        s / w + (rough * near >> 16)
    });
    let floor: Vec<Option<i64>> = rows(n, n, |i, j| valley_floor(world(i), world(j), seed));
    erode(&mut h, n, MACRO_STEP, 150_000, 40, seed ^ 0x43, &|i| if floor[i].is_some() { 0 } else { 40_000 });
    // 雨が運んだ土砂で、盆地や谷底が埋まらないようにする
    for (h, f) in h.iter_mut().zip(&floor) {
        if let Some(f) = f {
            *h = (*h).min(f + MH);
        }
    }
    h
}

/// 世界と、そこに置くものを作る。
pub fn generate(cfg: Config) -> (World, Features) {
    let m = make(cfg);
    (m.world, m.feat)
}

/// 前に作ってとっておいた `kept` があれば、それを読む。中身は `generate` と完全に同じ。
/// なければ作り、次のためにとっておくデータも返す。
pub fn recall(cfg: Config, kept: Option<Vec<u8>>) -> (World, Features, Option<Vec<u8>>) {
    if let Some((w, f)) = kept.and_then(|b| crate::cache::unpack(cfg, &b)) {
        return (w, f, None);
    }
    let m = make(cfg);
    let b = crate::cache::pack(&m);
    (m.world, m.feat, Some(b))
}

fn make(cfg: Config) -> crate::cache::Made {
    let seed = cfg.seed;
    let size = cfg.size as usize;
    let meters = size as i64 / 4;

    // 1. 広い範囲
    let mac = mountains(seed);

    // 2. 遊ぶ範囲を1m間隔で取り出す
    let n = meters as usize + 5;
    let stream = stream_line(seed);
    let cells = rows(n, n, |i, j| {
        let (x, z) = (i as i64 - 2, j as i64 - 2);
        let base = sample(&mac, MACRO_N, x - MACRO_ORIGIN, z - MACRO_ORIGIN, MACRO_STEP);
        let (gx, gz) = (x * MG, z * MG);
        let e = sample(&mac, MACRO_N, x + 6 - MACRO_ORIGIN, z - MACRO_ORIGIN, MACRO_STEP) - base;
        let s = sample(&mac, MACRO_N, x - MACRO_ORIGIN, z + 6 - MACRO_ORIGIN, MACRO_STEP) - base;
        let slope = (isqrt64(e * e / 64 + s * s / 64) * 8 / 6).min(2 * MH);
        let rough = smoothstep(MH / 12, MH * 6 / 10, slope);
        let rock = ridged(gx, gz, 34 * MG, 4, seed ^ 0x52);
        let v = fbm(gx, gz, 30 * MG, 4, seed ^ 0x51) * (4 * MH) / ONE + (rock - ONE / 2) * (5 * MH) / ONE;
        let mut h = base + (v * rough >> 16) + fbm(gx, gz, 40 * MG, 3, seed ^ 0x53) * (MH / 3) / ONE;
        // 峡谷の岸は、8m間隔の格子では表せない急な崖にする
        for (d, lv, top, k) in walls(gx, gz, &stream, seed) {
            if k > 0 {
                let rib = (rock - ONE / 2) * (9 * MH) / ONE + fbm(gx, gz, 14 * MG, 3, seed ^ 0x54) * (3 * MH) / ONE;
                let low = (d * 132 / 100).min(top);
                let cliff = lv + (low + (d - top * 100 / 132).max(0) * 104 / 100) * MH / MG + (rib * smoothstep(0, 14 * MG, d) >> 16);
                h = mix(h, mix(cliff, h.max(cliff - 14 * MH), smoothstep(26 * MG, 60 * MG, d)), k);
            }
        }
        (crate::pass::shape(gx, gz, h, foot(), seed), rough)
    });
    let (mut fine, hard): (Vec<i64>, Vec<i64>) = cells.into_iter().unzip();
    erode(&mut fine, n, 1, 90_000, 60, seed ^ 0x42, &|i| hard[i] / 2);

    let feat = features(cfg, mac.iter().map(|v| *v as i32).collect(), &fine, n);
    let (t, feat) = build(cfg, &fine, n, feat);
    let mut w = World::from_terrain(cfg, t);
    for r in &feat.roads {
        lay_existing_road(&mut w, r);
    }
    for q in &feat.places {
        crate::pass::dig_old(&mut w, q, seed);
    }
    // 置いた直後に崩れる場所がなくなるまで落ち着かせる
    w.terrain.active.fill(true);
    let mut s = crate::flow::FlowScratch::default();
    for _ in 0..1200 {
        if crate::flow::step(&mut w.terrain, &mut s) == 0 {
            break;
        }
    }
    w.terrain.active.fill(false);
    w.terrain.touched.fill(false);
    w.terrain.dirty.fill(true);
    let feat = plant(&w, feat, seed);
    crate::cache::Made { world: w, feat, fine }
}

/// 峡谷と支流の岸：水ぎわからの距離、水ぎわの高さ、下の崖の高さ（g単位）、効き具合。
fn walls(x: i64, z: i64, stream: &[[i64; 3]], seed: u32) -> [(i64, i64, i64, i64); 2] {
    let g = gorge(z);
    // 川の向きに対して直角の距離に直す
    let turn = (river_x(z + 4 * MG, seed) - river_x(z - 4 * MG, seed)) * 1024 / (8 * MG);
    let d = (x - river_x(z, seed)).abs() * 1024 / isqrt64(1024 * 1024 + turn * turn) - 8 * MG;
    let far = smoothstep(70 * MG, 40 * MG, d);
    let a = (d.max(0), base_level(z) - MH, 12 * MG, (g * (ONE - opening(z)) >> 16) * far >> 16);
    let (s, lv) = polyline([x, z], stream);
    let s = s - 5 * MG;
    let c = isqrt64((x - DEEP[0] * MG).pow(2) + ((z - DEEP[1] * MG) * 5 / 4).pow(2));
    let k = (smoothstep(96 * MG, 128 * MG, c) * (ONE - opening(z)) >> 16) * smoothstep(48 * MG, 26 * MG, s) >> 16;
    let west = smoothstep(640 * MG, 600 * MG, x);
    [a, (s.max(0), lv - MH / 2, 9 * MG, k * west >> 16)]
}

pub(crate) fn features(cfg: Config, macro_h: Vec<i32>, fine: &[i64], n: usize) -> Features {
    let stream = stream_line(cfg.seed);
    let mut f = Features { macro_h, river_half: 6 * MG, ..Default::default() };
    if cfg.size < 4096 {
        return f; // 小さい地形はテスト用。道も集落も置かない
    }
    let seed = cfg.seed;
    let last = n as i64 - 6;
    // 地面の高さ（0.01mm）。周りをならした値を使う
    let ground = |x: i64, z: i64| {
        let mut s = 0;
        for (dx, dz) in [(0, 0), (6, 0), (-6, 0), (0, 6), (0, -6)] {
            s += sample(fine, n, (x + dx).clamp(0, last) + 2, (z + dz).clamp(0, last) + 2, 1);
        }
        s / 5
    };
    let on = |x: i64, z: i64, up: i64| [x * MG, z * MG, ground(x, z) + up * MH / 10];
    // 南の谷のもの。座標は、谷の北西の角から測る
    let so = |x: i64, z: i64, up: i64| on(x, z + S, up);
    // 川は峡谷を抜け、南の谷を曲がりながら流れる。水面は必ず下っていく
    let mut river: Vec<[i64; 3]> = (-2..=34)
        .map(|k| {
            let z = k * 32;
            let x = river_x(z * MG, seed) / MG;
            let y = on(x, z, -26)[2];
            // 峡谷では、削る前の谷底から決める
            let deep = base_level(z * MG) - 2 * MH;
            [x * MG, z * MG, mix(y, deep, gorge(z * MG))]
        })
        .collect();
    for k in 1..river.len() {
        river[k][2] = river[k][2].min(river[k - 1][2] - MH / 10);
    }
    f.river = smooth(&river, 6);
    let water = |z: i64| f.river.iter().min_by_key(|q| (q[1] - z * MG).abs()).map_or(0, |q| q[2]);
    // 峡谷の、道の通る岸（東側）。`off` = 川の中心から、`up` = 水面からの高さ（0.1m）
    let shelf = |z: i64, off: i64, up: i64| [river_x(z * MG, seed) + off * MG, z * MG, water(z) + up * MH / 10];

    // ---- 場所2：川沿いの崖の道 ----
    let (z0, z1) = (512, 352);
    let cliff: Vec<_> = (0..=8).map(|k| { let z = z0 + (z1 - z0) * k / 8; shelf(z, 21, 92 + k * 3) }).collect();
    let (a2, b2) = (cliff[0], cliff[8]);

    // 本道：峡谷の入口から、南の谷へ下りて、谷沿いに続く
    let mut main = vec![a2, shelf(540, 22, 84), shelf(570, 26, 66), shelf(604, 34, 44)];
    main.extend((2..=9).map(|k| so(126 + (gnoise(k * 64 * MG, 5, 170 * MG, seed ^ 0x62) * 20 >> 16), k * 64, 7)));
    f.roads.push(Road { points: smooth(&main, 10), half: 11 * MG / 4, old: false });
    // 工事が止まったままの分岐
    let mid = f.roads[0].points.iter().min_by_key(|q| (q[1] - (236 + S) * MG).abs()).copied().unwrap();
    let (mx, mh) = (mid[0] / MG, mid[2]);
    let mut end = so(165, 252, 10);
    end[2] = end[2].max(mh);
    f.roads.push(Road {
        points: smooth(&[mid, [(mx + 6) * MG, (250 + S) * MG, mh], [150 * MG, (252 + S) * MG, (mh + end[2]) / 2], end], 10),
        half: 11 * MG / 4, old: false
    });
    // 集落の道
    let goal = so(314, 258, 5);
    f.roads.push(Road {
        points: smooth(
            &[
                goal,
                so(340, 252, 5),
                so(374, 256, 5),
                so(397, 282, 5),
                so(400, 330, 5),
                so(392, 390, 5),
                so(378, 450, 5),
                so(366, 520, 5),
            ],
            10,
        ),
        half: 9 * MG / 4, old: false
    });
    // 奥の集落の道の端まで、峠を越えてつなぐ
    let pass = crate::pass::Pass::new(foot(), on(604, 240, 6), &ground);
    let fork = f.roads[2].points[18];
    f.roads.push(Road {
        points: smooth(&[fork, so(398, 236, 6), so(418, 212, 6), so(424, 176, 6), so(427, 154, 6), pass.bends[1][0]], 10),
        half: 7 * MG / 4, old: false
    });
    f.places.push(Place {
        kind: SiteKind::Tunnel,
        name: "峠のトンネル",
        start: end,
        goal,
        yard: [199 * MG, (252 + S) * MG, end[2] + 16 * MH / 10],
        yard_half: [13 * MG, 17 * MG],
        line: vec![end, goal],
        old: Vec::new(),
        mouths: None,
    });

    // 川合（かわい）。支流が合わさる開けた所を通る、短い道
    let k = river_x(JOIN_Z * MG, seed) / MG;
    let lv = |up: i64| water(JOIN_Z) + up * MH / 10;
    // ---- 場所3：奥の集落への道 ----
    // 支流の右岸の崖を回りこみ、張り出した尾根の先だけを、短いトンネルで抜ける。
    // 支流は奥から下ってくるので、逆にたどる
    let bank: Vec<[i64; 3]> = (1..stream.len() - 1)
        .rev()
        .filter(|i| (256 * MG..=424 * MG).contains(&stream[*i][0]))
        .map(|i| {
            let (a, b, c) = (stream[i + 1], stream[i], stream[i - 1]);
            let (dx, dz) = (c[0] - a[0], c[1] - a[1]);
            let l = isqrt64(dx * dx + dz * dz).max(1);
            // 岸からの離れ。尾根の所だけ、山の中へ入る
            let ridge = smoothstep(48 * MG, 18 * MG, (b[0] - 352 * MG).abs());
            let off = 27 * MG / 2 + (16 * MG * ridge >> 16);
            [b[0] - dz * off / l, b[1] + dx * off / l, b[2] + 65 * MH / 10]
        })
        .step_by(3)
        .collect();
    let line3 = smooth(&bank, 4);
    let (a3, b3) = (line3[0], line3[line3.len() - 1]);
    f.roads.push(Road { points: smooth(&[b2, shelf(332, 23, 108), [(k + 40) * MG, 312 * MG, lv(100)], [(k + 54) * MG, 296 * MG, lv(104)], [(k + 57) * MG, 276 * MG, (lv(104) + a3[2]) / 2], a3], 10), half: 5 * MG / 2, old: false });
    f.places.push(Place { kind: SiteKind::Cliff, name: "川沿いの崖の道", start: a2, goal: b2, yard: { let q = shelf(548, 43, 84); [q[0], q[1], q[2]] }, yard_half: [11 * MG, 15 * MG], line: cliff, old: Vec::new(), mouths: None });
    // 奥の集落からの道は、谷を下って、工事の終わりの所まで来ている
    let mut inner: Vec<[i64; 3]> = vec![b3];
    for x in [446, 470] {
        let q = stream.iter().min_by_key(|q| (q[0] - x * MG).abs()).copied().unwrap_or(b3);
        inner.push([q[0] - 2 * MG, q[1] + 10 * MG, q[2] + 65 * MH / 10]);
    }
    inner.extend([on(492, 226, 6), on(512, 238, 6), on(540, 254, 6), on(574, 256, 6), on(604, 240, 6)]);
    f.roads.push(Road { points: smooth(&inner, 10), half: 2 * MG, old: false });
    f.places.push(Place { kind: SiteKind::Deep, name: "奥の集落への道", start: a3, goal: b3, yard: [(k + 74) * MG, 278 * MG, lv(104)], yard_half: [10 * MG, 11 * MG], line: line3, old: Vec::new(), mouths: None });

    // ---- 古い峠道：場所4（隧道）と、場所5（つづら折り） ----
    let old = |points: &[[i64; 3]]| Road { points: points.to_vec(), half: crate::pass::OLD_HALF, old: true };
    // 道を切った溝は、道の端から4mほど奥まで続く。その先の岩の面を、隧道の口とする
    let [a, b] = pass.mouths;
    f.roads.push(old(&pass.bends[1]));
    f.roads.push(Road { points: pass.link.clone(), half: 9 * MG / 4, old: false });
    f.roads.push(old(&pass.old[1][..=a]));
    f.roads.push(old(&pass.old[1][b..]));
    f.roads.push(Road { points: pass.north.clone(), half: 2 * MG, old: false });
    let ends = |l: &[[i64; 3]]| (l[0], l[l.len() - 1]);
    let [line, thin] = pass.old;
    let (start, goal) = ends(&line);
    f.places.push(Place { kind: SiteKind::Old, name: "古い峠の隧道", start, goal, yard: [443 * MG, 552 * MG, start[2] - MH], yard_half: [10 * MG, 11 * MG], line, old: thin, mouths: Some([a + 4, b - 4]) });
    let [line, thin] = pass.bends;
    let (start, goal) = ends(&line);
    f.places.push(Place { kind: SiteKind::Bends, name: "つづら折り", start, goal, yard: [402 * MG, 653 * MG, start[2] - MH / 10], yard_half: [10 * MG, 11 * MG], line, old: thin, mouths: None });
    f.stream = stream;
    f.stream_half = 2 * MG;

    let house = |x: i64, z: i64, yaw: i64, kind: u8| Site {
        x: (x * MG) as i32,
        z: ((z + S) * MG) as i32,
        yaw: yaw as u8,
        kind,
        scale: 128,
    };
    f.houses = vec![
        house(352, 232, 4, 0),
        house(376, 233, 250, 1),
        house(396, 212, 30, 0),
        house(419, 250, 40, 2),
        house(421, 279, 62, 1),
        house(418, 312, 66, 0),
        house(446, 262, 50, 1),
        house(441, 232, 34, 2),
        house(443, 298, 70, 0),
        house(415, 350, 60, 2),
        house(408, 384, 58, 1),
        house(440, 334, 72, 0),
        house(402, 184, 20, 1),
        house(446, 196, 60, 0),
        // 川合の2軒。道より一段低い、支流のわきの平らな所
        house(k + 32, 284 - S, 196, 1),
        house(k + 26, 299 - S, 200, 2),
        // 奥の集落。山すその斜面には置かず、道のまわりの平らな所に集める
        house(519, 254 - S, 4, 0),
        house(550, 234 - S, 126, 1),
        house(525, 225 - S, 122, 0),
        house(581, 230 - S, 134, 2),
        house(602, 218 - S, 150, 1),
    ];
    // 田は畦を共有してならび、南へ一段ずつ下がる
    for row in 0..6i64 {
        for col in 0..2i64 {
            let (x, z) = (332 + col * 27 + row, 290 + S + row * 23);
            let level = (ground(332 + row, z) + ground(359 + row, z)) / 2 + (col * 2 - 1) * MH * 15 / 100;
            f.paddies.push(Paddy { at: [x * MG, z * MG], half: [25 * MG / 2, 21 * MG / 2], level });
        }
    }
    f.canals = canals(&f.paddies);
    f
}

/// 支流の、川へ落ちる手前の水面の高さ。`d` は川の水ぎわからの距離。16m の間に、川の水面まで下がる。
pub fn mouth_level(lv: i64, river: i64, d: i64) -> i64 {
    river + (lv - river).max(0) * d.clamp(0, 16 * MG) / (16 * MG)
}

/// 折れ線と、それを囲む長方形。遠いマスの計算を省く。
struct Line<'a> {
    pts: &'a [[i64; 3]],
    lo: [i64; 2],
    hi: [i64; 2],
}
impl<'a> Line<'a> {
    fn new(pts: &'a [[i64; 3]], pad: i64) -> Self {
        let f = |k: usize| {
            (pts.iter().map(|q| q[k]).min().unwrap_or(0) - pad, pts.iter().map(|q| q[k]).max().unwrap_or(0) + pad)
        };
        let ((x0, x1), (z0, z1)) = (f(0), f(1));
        Self { pts, lo: [x0, z0], hi: [x1, z1] }
    }
    /// 距離と高さ。遠ければ None。
    fn near(&self, q: [i64; 2]) -> Option<(i64, i64)> {
        (q[0] >= self.lo[0] && q[0] <= self.hi[0] && q[1] >= self.lo[1] && q[1] <= self.hi[1])
            .then(|| polyline(q, self.pts))
    }
}

/// 用水路ぞいの農道の中心線（x, z, 高さ）：岸を走る本線、村の道へ出る枝、暗渠の上から田へ入る枝2本。
pub fn farm_tracks(canals: &[Canal], roads: &[Road]) -> Vec<Vec<[i64; 3]>> {
    let Some(village) = roads.get(2) else { return Vec::new() };
    // その z での、水路の中心と岸の高さ
    let bank = |z: i64| canals.iter().flat_map(|c| c.points.iter().zip(&c.top)).filter(|(q, _)| q[0] > 374 * MG).min_by_key(|(q, _)| (q[1] - z).abs()).map(|(q, top)| (q[0], *top - MH / 25));
    let side = |z: i64, off: i64| bank(z).map(|(x, lv)| [x + off, z, lv]);
    let run = 11 * MG / 4;
    let mut out = vec![(0..=28).filter_map(|k| side((797 + 4 * k) * MG, run)).collect::<Vec<_>>()];
    // 木のない所を通す
    let z = 860 * MG;
    if let (Some(a), Some(r)) = (side(z, run), village.points.iter().min_by_key(|q| (q[1] - z).abs())) {
        out.push(vec![a, [r[0] - village.half - MG / 2, z, r[2]]]);
    }
    out.extend([837, 883].iter().filter_map(|z| Some(vec![side(z * MG, run)?, side(z * MG, -9 * MG / 4)?])));
    out.retain(|l| l.len() > 1);
    out
}

/// 車の道から、離れた家の庭先まで歩く細い道の中心線（x, z, 高さ）。`pads` は宅地の中心と高さ（`houses` と同じ並び）。
fn lanes(roads: &[Road], pads: &[([i64; 2], i64, i64)]) -> Vec<Vec<[i64; 3]>> {
    let mut out = Vec::new();
    // 川合：道の下の斜面を、斜めにゆっくり下りて2軒の前を通る
    if let (Some(road), Some([a, b])) = (roads.get(4), pads.get(14..16)) {
        let top = road.points.iter().min_by_key(|q| (q[1] - 270 * MG).abs()).copied().unwrap_or_default();
        let bends = [[-7, 3], [-12, 11], [-16, 19], [-19, 27], [-24, 33], [-28, 34]];
        let last = bends.len() as i64;
        let mut line = vec![[top[0] - road.half - MG / 2, top[1], top[2]]];
        line.extend(bends.iter().enumerate().map(|(k, d)| [top[0] + d[0] * MG, top[1] + d[1] * MG, mix(top[2], b.1, (k as i64 + 1) * ONE / last)]));
        line.extend([[b.0[0] + 15 * MG / 2, b.0[1], b.1], [a.0[0] + 7 * MG, a.0[1] + 2 * MG, a.1]]);
        out.push(smooth(&line, 6));
    }
    // 奥の集落：道の北の3軒へ
    if let (Some(road), Some(pads)) = (roads.get(5), pads.get(17..21)) {
        for (at, lv, _) in pads {
            let q = road.points.iter().min_by_key(|q| (q[0] - at[0]).pow(2) + (q[1] - at[1]).pow(2)).copied().unwrap_or_default();
            out.push(vec![[q[0], q[1] - road.half - MG / 2, q[2]], [at[0], at[1] + 6 * MG, *lv]]);
        }
    }
    out
}

/// 細かい格子（25cm）を作り、道、川、田、宅地をならす。
fn build(cfg: Config, fine: &[i64], n: usize, mut feat: Features) -> (Terrain, Features) {
    let seed = cfg.seed;
    let size = cfg.size as usize;
    let mut t = Terrain::new(size);
    let full = !feat.roads.is_empty();
    // 宅地は周りの高さに合わせる
    let sites: Vec<([i64; 2], i64, i64)> = feat
        .houses
        .iter()
        .map(|h| {
            let (x, z) = (h.x as i64 / 256, h.z as i64 / 256);
            ([h.x as i64, h.z as i64], sample(fine, n, x + 8, z + 8, 4) + MH / 4, 8 * MG)
        })
        .collect();
    // 尾根のすそを流れる沢。道の端と重機置き場のあいだを切っている
    let depth = |x: i64, z: i64, d: i64| {
        let z = z + S;
        let g = sample(fine, n, x.clamp(0, n as i64 - 6) + 2, z.clamp(0, n as i64 - 6) + 2, 1);
        [x * MG, z * MG, g - d * MH / 10]
    };
    let gully = if full {
        let mut g = vec![
            depth(192, 96, 6),
            depth(186, 150, 26),
            depth(178, 205, 42),
            depth(175, 250, 48),
            depth(173, 300, 48),
            depth(166, 370, 46),
            depth(158, 440, 44),
            depth(152, 520, 44),
        ];
        g[3][2] = feat.places[0].start[2] - 52 * MH / 10;
        for k in 1..g.len() {
            g[k][2] = g[k][2].min(g[k - 1][2] - MH / 4);
        }
        smooth(&g, 8)
    } else {
        vec![[-1000 * MG, 0, 0], [-1000 * MG, MG, 0]]
    };
    let river_pts = if full { feat.river.clone() } else { gully.clone() };
    let gully_l = Line::new(&gully, 24 * MG);
    let river_l = Line::new(&river_pts, 24 * MG);
    let stream_pts = if full { feat.stream.clone() } else { gully.clone() };
    let stream_l = Line::new(&stream_pts, 14 * MG);
    let spur_pts: Vec<_> = feat.places.iter().filter_map(Place::spur).collect();
    let spurs: Vec<Line> = spur_pts.iter().map(|p| Line::new(p, 11 * MG)).collect();
    // 道のわきを山へなじませる幅。旧道は、せまい棚を切っただけ
    let roads: Vec<(Line, i64, i64, bool)> = feat.roads.iter().map(|r| { let far = r.half + if r.old { 5 } else { 9 } * MG; (Line::new(&r.points, far), r.half, far, r.old) }).collect();
    let track_pts = farm_tracks(&feat.canals, &feat.roads);
    let tracks: Vec<Line> = track_pts.iter().map(|p| Line::new(p, 16 * MG / 5)).collect();
    let lane_pts = if full { lanes(&feat.roads, &sites) } else { Vec::new() };
    let lanes: Vec<Line> = lane_pts.iter().map(|p| Line::new(p, 3 * MG)).collect();

    let cells = rows(size, size, |x, z| {
        let (x, z) = (x as i64, z as i64);
        let (gx, gz) = (x * 256, z * 256);
        let at = [gx, gz];
        let mut h = sample(fine, n, x + 8, z + 8, 4);
        // 傾き（1mあたり）
        let ex = sample(fine, n, x + 12, z + 8, 4) - h;
        let ez = sample(fine, n, x + 8, z + 12, 4) - h;
        let slope = isqrt64(ex * ex / 16 + ez * ez / 16) * 4;
        let rough = smoothstep(MH / 6, MH, slope);
        h += fbm(gx, gz, 3 * MG, 3, seed ^ 0x71) * ((MH / 40) + (rough * (MH / 3) >> 16)) / ONE;

        let patch = gnoise(gx, gz, 11 * MG, seed ^ 0x72);
        let mut soil = mix(MH * 13 / 10, MH * 3 / 10, smoothstep(MH / 4, MH, slope)) + patch * (MH / 4) / ONE;
        // 急な場所は岩がむき出し
        soil = soil * (ONE - smoothstep(MH * 100 / 100, MH * 130 / 100, slope + patch * (MH / 4) / ONE)) >> 16;
        let mut kind = Kind::Forest;
        let mut moist = 90 + patch * 40 / ONE;
        let mut bare = false;
        // 農道のまん中の、短く刈られた草
        let mut mown = false; // 踏み固まっていて、草が生えない

        if full {
            // 谷底と集落は草地。縁はでこぼこにする
            let wob = fbm(gx, gz, 60 * MG, 3, seed ^ 0x74) * (22 * MG) / ONE;
            let south = gz > 580 * MG;
            let west = south && gx + wob < 200 * MG && gx + wob > 14 * MG;
            let east = south && gx + wob > 304 * MG && gx + wob < 462 * MG && gz + wob > (172 + S) * MG;
            let deep = (gx - DEEP[0] * MG).pow(2) + (gz - DEEP[1] * MG).pow(2) < (88 * MG + wob).pow(2);
            let join = opening(gz) > ONE / 2 && (gx - river_x(gz, seed)).abs() < 80 * MG + wob;
            if slope < MH * 32 / 100 && (west || east || deep || join) {
                kind = Kind::Grass;
            }
            // 沢
            if let Some((d, lv)) = gully_l.near(at)
                && d < 18 * MG
            {
                let cut = lv + (d - MG).max(0) * MH * 60 / (100 * MG) + patch * (MH / 5) / ONE;
                if cut < h {
                    let old = h;
                    h = mix(cut, h, smoothstep(12 * MG, 18 * MG, d));
                    soil = (soil - (old - h) / 2).max(MH / 5);
                    moist = 230 - (d * 90 / (16 * MG));
                    if d < 2 * MG + patch * MG / ONE {
                        kind = Kind::River;
                    }
                }
            }
            // 支流
            if let Some((d, lv)) = stream_l.near(at)
                && d < 12 * MG
            {
                // 川へ合わさる手前では、岸の線を定規で引いたようにしない
                let near = river_l.near(at).map_or(0, |(r, _)| smoothstep(feat.river_half + 34 * MG, feat.river_half + 16 * MG, r));
                let d = (d + (patch * 7 * MG / (5 * ONE) * near >> 16)).max(0);
                let cut = lv - MH * 5 / 10 + (d - MG).max(0) * MH * 62 / (100 * MG) + patch * (MH / 4) / ONE;
                if cut < h {
                    let old = h;
                    h = mix(cut, h, smoothstep(7 * MG, 12 * MG, d));
                    soil = (soil - (old - h) / 2).max(MH / 5);
                    moist = 240 - (d * 90 / (12 * MG));
                    if d < 5 * MG / 2 + patch * MG / ONE {
                        kind = Kind::River;
                    }
                }
            }
            // 川
            let hw = feat.river_half;
            if let Some((d, water)) = river_l.near(at)
                && d < hw + 16 * MG
            {
                let bed = water - MH * 9 / 10
                    + (d * d / hw) * (MH * 9 / 10) / hw
                    + fbm(gx, gz, 4 * MG, 2, seed ^ 0x73) * (MH / 4) / ONE;
                // 峡谷では、水ぎわからすぐに切り立つ
                let steep = (gorge(gz) * (ONE - opening(gz)) >> 16) * 82 >> 16;
                let bank = water + (d - hw) * MH * (38 + steep) / (100 * MG) + patch * (MH / 3) / ONE;
                let mut target = if d < hw { bed } else { bank.max(bed) };
                // 支流の口。川の土手で溝をふさがず、川の水面まで下っていく瀬にする
                if let Some((ds, lv)) = stream_l.near(at)
                    && ds < 9 * MG
                    && d >= hw
                {
                    let ds = (ds + patch * 7 * MG / (5 * ONE)).max(0);
                    let lv = mouth_level(lv, water, d - hw);
                    let cut = lv - MH * 5 / 10 + (ds - MG).max(0) * MH * 62 / (100 * MG) + patch * (MH / 4) / ONE;
                    let open = mix(cut, target, smoothstep(5 * MG, 9 * MG, ds));
                    let floor = water - MH * 6 / 10;
                    target = target.min(open.max(floor));
                    h = h.min(open.max(floor));
                }
                h = mix(target.min(h.max(bed)), h, smoothstep(hw + 6 * MG, hw + 16 * MG, d));
                if d < hw + 3 * MG + patch * 2 * MG / ONE {
                    kind = Kind::River;
                    soil = MH / 2;
                    moist = 255 - (d - hw).max(0) * 60 / (3 * MG);
                } else if d < hw + 14 * MG && stream_l.near(at).is_some_and(|(ds, _)| ds < 4 * MG + patch * 3 * MG / ONE - (d - hw) / 8) {
                    // 支流が運んできた石が、口のまわりに扇の形にたまる
                    kind = Kind::River;
                    soil = soil.max(MH / 3);
                    moist = 220;
                }
            }
            // 宅地
            for (c, lv, r) in &sites {
                let d = (gx - c[0]).abs().max((gz - c[1]).abs());
                if d < r + 6 * MG {
                    h = mix(*lv, h, smoothstep(*r, r + 6 * MG, d));
                    soil = soil.max(MH / 2);
                    kind = if d < *r + patch * 2 * MG / ONE { Kind::Dirt } else { Kind::Grass };
                }
            }
            // 田
            let mut best: Option<(i64, i64)> = None;
            for q in &feat.paddies {
                let d = ((gx - q.at[0]).abs() - q.half[0]).max((gz - q.at[1]).abs() - q.half[1]);
                if d < 7 * MG && best.is_none_or(|b| d < b.0) {
                    best = Some((d, q.level));
                }
            }
            if let Some((d, level)) = best {
                // 畦を残して、中を一段下げる
                let ridge = level + MH * 24 / 100;
                let v = mix(level - MH * 14 / 100, ridge, smoothstep(-MG * 3 / 4, 0, d));
                h = mix(v, h, smoothstep(MG, 7 * MG, d));
                soil = soil.max(MH * 8 / 10);
                kind = if d < -MG / 2 { Kind::Clay } else { Kind::Grass };
                moist = if d < 0 { 255 } else { 140 };
            }
            // 重機置き場
            for q in &feat.places {
                let y = q.yard;
                let d = ((gx - y[0]).abs() - q.yard_half[0]).max((gz - y[1]).abs() - q.yard_half[1]);
                // 沢や川の側は、削りも盛りもしない
                if d >= 9 * MG || !q.kind.widen() && gx <= y[0] - q.yard_half[0] - 2 * MG {
                    // 崖の道の置き場と本道の間に、山を薄い板のように切り残さない。端は斜面にして山へつなぐ
                    let past = (gz - y[1]).abs() - q.yard_half[1];
                    if q.kind == SiteKind::Cliff && past < 14 * MG && gx <= y[0] - q.yard_half[0] - 2 * MG && gx > y[0] - 60 * MG {
                        h = h.min(y[2] + MH / 5 + past.max(0) * MH * 17 / (10 * MG) + patch * MH / ONE * past.clamp(0, MG) / MG);
                    }
                    continue;
                }
                h = mix(y[2] + patch * (MH / 40) / ONE, h, smoothstep(0, 9 * MG, d));
                if d < MG + patch * MG / ONE {
                    kind = Kind::Gravel;
                    soil = MH * 4 / 10;
                    moist = 60;
                }
            }
            // 崖の道の置き場から、工事の起点へ出る砂利の道。重機がすれ違える幅にする
            for line in &spurs {
                if let Some((d, lv)) = line.near(at).filter(|n| n.0 < 11 * MG) {
                    h = mix(lv + patch * (MH / 40) / ONE, h, smoothstep(9 * MG / 2, 11 * MG, d));
                    if d < 5 * MG + patch * MG / ONE {
                        kind = Kind::Gravel;
                        soil = MH * 4 / 10;
                        moist = 60;
                    }
                }
            }
            // 道。沢の上には架けず、手前で終わる
            for (line, half, far, old) in &roads {
                let Some((d, lv)) = line.near(at) else {
                    continue;
                };
                if d < *far {
                    let over = gully_l.near(at).map_or(20 * MG, |g| (g.0 - 5 * MG).max(0));
                    let cover = smoothstep(0, 4 * MG, over);
                    let v = mix(lv, h, smoothstep(half + 3 * MG / 4, *far, d));
                    h = mix(h, v, cover);
                    if *old && d < half + MG * 6 / 10 + patch * MG / ONE / 2 {
                        // 手入れのない路肩。落ち葉と土がたまり、草が生える
                        kind = if patch > 0 { Kind::Dirt } else { Kind::Grass };
                        soil = soil.max(MH / 3);
                        moist = 150;
                    } else if !old && d < half + 3 * MG / 4 && cover == ONE {
                        kind = Kind::Gravel;
                        soil = soil.max(MH / 3);
                        moist = 50;
                    }
                }
            }
            // 用水路。壁は切り立つので、土ではなく崩れない地面にする（コンクリートの壁は描画だけ）
            for c in &feat.canals {
                let Some((d, water, top)) = c.near(at, 5 * MG / 2) else { continue };
                // 25cm の格子の間にできる斜面が、壁の厚みの中に隠れるようにする
                let (wall, back) = (Canal::HALF - MG / 20, Canal::HALF + MG * 17 / 100);
                if d < Canal::HALF + MG / 16 {
                    kind = Kind::Gravel;
                    moist = 255;
                } else if kind != Kind::Gravel || d < 5 * MG / 4 {
                    // 道の砂利には触らない
                    kind = Kind::Grass;
                    moist = 150;
                }
                if d < back {
                    h = mix(water - Canal::DEEP, top, (d - wall).max(0) * ONE / (back - wall));
                } else if kind != Kind::Gravel {
                    h = mix(top, h, smoothstep(5 * MG / 4, 5 * MG / 2, d));
                }
                // 壁の上や水の中には生えない
                bare |= d < Canal::HALF + Canal::WALL;
                soil = if d < back { 0 } else if d < 3 * MG / 2 { MH * 15 / 1000 } else { soil.max(MH * 4 / 10) };
            }
            // 水路ぞいの農道。わだちは踏み固められて土が出て、まん中には草が残る
            for line in &tracks {
                let Some((d, lv)) = line.near(at).filter(|n| n.0 < 16 * MG / 5) else { continue };
                if kind == Kind::Gravel || feat.canals.iter().any(|c| c.near(at, 5 * MG / 4).is_some()) {
                    continue;
                }
                let patch = fbm(at[0], at[1], 3 * MG, 2, seed ^ 0x75);
                let off = (d - 66 * MG / 100).abs();
                let rut = off < MG * 24 / 100 + patch * (MG / 10) / ONE;
                h = mix(lv - MH * smoothstep(42 * MG / 100, 0, off) / (100 * ONE), h, smoothstep(11 * MG / 10, 16 * MG / 5, d));
                if d < 11 * MG / 10 {
                    // まん中には、昔に敷いた砕石が残る
                    kind = if rut && (off < MG * 16 / 100 || patch > 0) { Kind::Gravel } else if rut { Kind::Dirt } else { Kind::Grass };
                    soil = soil.max(MH * 4 / 10);
                    moist = 40;
                    bare |= rut;
                    mown = true;
                }
            }
            // 家へ下りる細い道。人が歩いて土が出たところと、短い草の縁
            for line in &lanes {
                let Some((d, lv)) = line.near(at).filter(|n| n.0 < 3 * MG) else { continue };
                if kind == Kind::Gravel || kind == Kind::River {
                    continue;
                }
                h = mix(lv, h, smoothstep(MG * 7 / 10, 3 * MG, d));
                if d < MG {
                    let worn = d < MG * 45 / 100 + patch * (MG / 8) / ONE;
                    kind = if worn { Kind::Dirt } else { Kind::Grass };
                    soil = soil.clamp(MH / 5, MH / 2);
                    moist = 60;
                    bare |= worn;
                    mown = true;
                }
            }
        }
        let soil = soil.clamp(0, 4 * MH);
        (
            (h - soil) as i32,
            soil as u32,
            pack(kind as u8, moist.clamp(0, 255) as u8, if bare || kind == Kind::Gravel { 200 } else if mown { 100 } else { 60 }, 0),
        )
    });
    for (i, (b, s, m)) in cells.into_iter().enumerate() {
        t.bedrock[i] = b;
        t.soil[i] = s;
        t.meta[i] = m;
    }
    if full {
        shed(&mut t);
    }
    drop(roads);
    // 流れに落ちた土は、川が運び去る。水面より少し下を、残してよい高さとする
    let mut bed = Vec::new();
    if full {
        for (pts, half, deep) in [(&feat.river, feat.river_half - MG / 2, 45), (&feat.stream, feat.stream_half, 25)] {
            let l = Line::new(pts, half);
            for row in rows(size, size, |x, z| l.near([x as i64 * 256, z as i64 * 256]).filter(|q| q.0 < half).map_or(i32::MIN, |q| (q.1 - deep * MH / 100) as i32)).into_iter().enumerate() {
                if row.1 > i32::MIN {
                    bed.push((row.0 as u32, row.1.max(t.height(row.0) + MH as i32 / 20)));
                }
            }
        }
        for row in rows(size, size, |x, z| feat.canals.iter().find_map(|c| c.near([x as i64 * 256, z as i64 * 256], Canal::HALF)).map_or(i32::MIN, |q| (q.1 - Canal::DEEP) as i32)).into_iter().enumerate() {
            if row.1 > i32::MIN {
                bed.push((row.0 as u32, row.1.max(t.height(row.0) + MH as i32 / 20)));
            }
        }
        bed.sort_unstable();
        bed.dedup_by_key(|b| b.0);
    }
    t.bed = bed.into();
    for q in &mut feat.places {
        for e in [&mut q.start, &mut q.goal, &mut q.yard] {
            let i = t.idx((e[0] / 256) as i32, (e[1] / 256) as i32);
            e[2] = t.height(i) as i64;
        }
    }
    (t, feat)
}

/// 急な斜面から、立っていられない土を取りのぞく。
/// 長い年月で流れ去ったものとみなす。これで、置いた直後の崩れがほとんどなくなる。
fn shed(t: &mut Terrain) {
    let n = t.size;
    let mut h: Vec<i32> = (0..n * n).map(|i| t.height(i)).collect();
    // 行きは左上から、帰りは右下から。2往復でほぼ行きわたる
    for _ in 0..2 {
        for back in [false, true] {
            for k in 0..(n - 2) * (n - 2) {
                let k = if back { (n - 2) * (n - 2) - 1 - k } else { k };
                let i = (k / (n - 2) + 1) * n + k % (n - 2) + 1;
                let near = h[i - 1].min(h[i + 1]).min(h[i - n]).min(h[i + n]);
                // ゆるい所は、すぐに次へ
                if h[i] - near < MH as i32 / 12 || h[i] == t.bedrock[i] {
                    continue;
                }
                let far = h[i - n - 1].min(h[i - n + 1]).min(h[i + n - 1]).min(h[i + n + 1]);
                let (lim, lim_d) = crate::flow::limits(t.meta[i]);
                h[i] = h[i].min(near + lim * 31 / 32).min(far + lim_d * 31 / 32).max(t.bedrock[i]);
            }
        }
    }
    for (i, h) in h.into_iter().enumerate() {
        t.soil[i] = (h - t.bedrock[i]) as u32;
    }
}

/// 最初からある道を舗装する。遊ぶ人の舗装と同じ記録を残す。
fn lay_existing_road(w: &mut World, r: &Road) {
    let half = [r.half as u16, (MG * 6 / 10) as u16];
    for s in r.points.windows(2) {
        let (dx, dz) = (s[1][0] - s[0][0], s[1][1] - s[0][1]);
        let len = isqrt64(dx * dx + dz * dz).max(1);
        let dir = [(dx * 1024 / len) as i16, (dz * 1024 / len) as i16];
        let steps = len / MG + 1; // 1m 以下の間隔で、すき間なく重ねる
        for k in 0..=steps {
            let at = [s[0][0] + dx * k / steps, s[0][1] + dz * k / steps];
            let y = s[0][2] + (s[1][2] - s[0][2]) * k / steps;
            let grade = ((s[1][2] - s[0][2]) * 1024 / MH * MG / len) as i16;
            w.pave_initial([at[0] as i32, h_to_g(y as i32), at[1] as i32], dir, half, grade, if r.old { crate::world::ANCIENT_ROAD } else { crate::world::OLD_ROAD });
        }
    }
}

/// 林の種類。正なら杉や檜の植林、負なら広葉樹の雑木林。遊ぶ範囲の外の森（描画だけ）も同じ式を使い、境目をなくす。
/// 里山らしく、植林は全体の4分の1ほどにする。
pub fn stand(x: i64, z: i64, seed: u32) -> i64 {
    fbm(x, z, 70 * MG, 3, seed ^ 0x82) - ONE / 6
}

/// 木を植える。
fn plant(w: &World, mut feat: Features, seed: u32) -> Features {
    if feat.roads.is_empty() {
        return feat;
    }
    let size = w.terrain.size as i32;
    let step = 11; // 約2.75m間隔
    // 岩の斜面の木は、あとでまとめて足す。土の上の木の並びを変えない
    let mut late = Vec::new();
    for gz in 1..size / step - 1 {
        for gx in 1..size / step - 1 {
            let r = hash3(gx, gz, 0, seed ^ 0x81);
            let x = gx * step + (r & 7) as i32 - 3;
            let z = gz * step + (r >> 3 & 7) as i32 - 3;
            let i = w.terrain.idx(x, z);
            let kind = w.terrain.kind(i);
            let grass = kind == Kind::Grass;
            if kind != Kind::Forest && !grass {
                continue;
            }
            let at = [x as i64 * 256, z as i64 * 256];
            let rocky = w.terrain.soil[i] < 12_000;
            if rocky {
                // 土の薄い急な斜面にも、岩の割れ目に根を張って木は茂る。岩肌が残るのは、特に切り立った所だけ
                let h = |dx: i32, dz: i32| w.terrain.height_clamped(x + dx, z + dz) as i64;
                let (ex, ez) = (h(4, 0) - h(-4, 0), h(0, 4) - h(0, -4));
                let face = MH * 17 / 10 + gnoise(at[0], at[1], 34 * MG, seed ^ 0x83) * (MH * 3 / 10) / ONE;
                if grass || isqrt64(ex * ex + ez * ez) / 2 > face {
                    continue;
                }
                // 水ぎわの岩場と、これから切り開く所はあけておく
                if polyline(at, &feat.river).0 < feat.river_half + 9 * MG || feat.places.iter().any(|q| polyline(at, &q.line).0 < 11 * MG) {
                    continue;
                }
            }
            if feat.places.iter().filter_map(Place::spur).any(|q| polyline(at, &q).0 < 7 * MG) {
                continue;
            }
            if feat.roads.iter().any(|q| polyline(at, &q.points).0 < q.half + 5 * MG / 2) {
                continue;
            }
            if feat.houses.iter().any(|h| (h.x as i64 - at[0]).abs().max((h.z as i64 - at[1]).abs()) < 11 * MG) {
                continue;
            }
            if feat.canals.iter().any(|c| c.near(at, 4 * MG).is_some()) {
                continue;
            }
            // 人が踏む細い道のわき
            let trodden = |dx: i32, dz: i32| { let i = w.terrain.idx((x + dx).clamp(0, size - 1), (z + dz).clamp(0, size - 1)); w.terrain.kind(i) == Kind::Dirt && crate::soil::compaction_of(w.terrain.meta[i]) >= 200 };
            if [(-4, 0), (4, 0), (0, -4), (0, 4), (-3, -3), (3, 3), (-3, 3), (3, -3)].iter().any(|d| trodden(d.0, d.1)) {
                continue;
            }
            // 工事の範囲は、見通しのために少し間引いてある
            let clear = feat.places.iter().any(|q| (at[0] - q.yard[0]).abs() < q.yard_half[0] + 7 * MG && (at[1] - q.yard[1]).abs() < q.yard_half[1] + 5 * MG);
            if clear {
                continue;
            }
            let wood = stand(at[0], at[1], seed);
            let roll = (r >> 8 & 255) as i64;
            let site = |k: u8| Site {
                x: at[0] as i32,
                z: at[1] as i32,
                yaw: (r >> 16) as u8,
                kind: k,
                scale: 100 + (r >> 24 & 63) as u8,
            };
            if rocky {
                let stunted = |lo: i32, hi: i32, k: u8| Site { scale: (lo + (hi - lo) * (r >> 24) as i32 / 255) as u8, ..site(k) };
                // 根を深く張れないので、土の上より低く、数は多い
                late.extend(if wood > 0 && roll < 130 {
                    Some(stunted(78, 128, tree::CEDAR))
                } else if wood <= 0 && roll < 74 {
                    Some(stunted(84, 158, tree::BROADLEAF))
                } else if (130..196).contains(&roll) {
                    Some(site(tree::BUSH))
                } else {
                    None
                });
                continue;
            }
            // 林の縁か。6m 先が林でなければ縁とみなす
            let edge = [(24, 0), (-24, 0), (0, 24), (0, -24)].iter().any(|(dx, dz)| w.terrain.kind(w.terrain.idx((x + dx).clamp(0, size - 1), (z + dz).clamp(0, size - 1))) == Kind::Grass);
            // 広葉樹は枝が横に広がるので、道からは幹を離す
            let wide = feat.roads.iter().any(|q| polyline(at, &q.points).0 < q.half + 11 * MG / 2);
            let tall = |lo: i32, hi: i32| Site { scale: (lo + (hi - lo) * (r >> 24) as i32 / 255) as u8, ..site(tree::BROADLEAF) };
            if grass {
                if roll < 9 {
                    feat.trees.push(site(if roll < 4 { tree::BROADLEAF } else { tree::BUSH }));
                }
            } else if edge {
                // 縁は日が当たるので、低い木とやぶが壁のように茂り、林の中が見えない
                if roll < 60 && !wide {
                    feat.trees.push(tall(85, 150));
                } else if roll < 190 {
                    feat.trees.push(site(tree::BUSH));
                }
            } else if wood > 0 {
                // 植林された杉と檜。ところどころに、鳥が運んだ種から育った広葉樹が混じる
                if roll < 205 {
                    feat.trees.push(site(if r >> 5 & 3 == 0 { tree::CEDAR_TALL } else { tree::CEDAR }));
                } else if roll < 212 && !wide {
                    feat.trees.push(tall(120, 190));
                }
            } else if roll < 54 && !wide {
                // 雑木林。1本ずつが大きく枝を広げるので、数は植林の4分の1
                feat.trees.push(tall(118, 220));
            } else if roll < 100 {
                feat.trees.push(site(tree::BUSH));
            } else if roll < 108 {
                feat.trees.push(site(if roll < 104 { tree::CEDAR_TALL } else { tree::CEDAR }));
            }
        }
    }
    feat.trees.extend(late);
    feat
}

/// 遊ぶ範囲の外の高さ（0.01mm）。遠景の描画に使う。座標は m。
pub fn macro_at(macro_h: &[i32], x: f32, z: f32) -> f32 {
    let f = |v: f32| ((v - MACRO_ORIGIN as f32) / MACRO_STEP as f32).clamp(0.0, MACRO_N as f32 - 1.001);
    let (u, v) = (f(x), f(z));
    let (i, j) = (u as usize, v as usize);
    let (a, b) = (u - i as f32, v - j as f32);
    let g = |i: usize, j: usize| macro_h[j * MACRO_N + i] as f32;
    (g(i, j) * (1.0 - a) + g(i + 1, j) * a) * (1.0 - b) + (g(i, j + 1) * (1.0 - a) + g(i + 1, j + 1) * a) * b
}

impl World {
    fn pave_initial(&mut self, at: [i32; 3], dir: [i16; 2], half: [u16; 2], grade: i16, age: u8) {
        let before = self.ledger;
        self.pave_rect((255, 255), at, dir, half, grade, age);
        self.ledger = before; // 最初からある道は帳簿に入れない
        self.feedback.clear();
    }
}
