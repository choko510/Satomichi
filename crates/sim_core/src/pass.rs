//! 古い峠道：里の北の谷から、つづら折りで登り、曲がった古い隧道を抜けて、奥の集落へ下りる。
//!
//! ここでは、道筋と、それに合わせた山の形（崖錐、沢、鞍部）を決める。すべて整数で計算する。

use crate::edit::Sink;
use crate::noise::*;
use crate::shape::Shape;
use crate::units::*;
use crate::world::World;
use crate::worldgen::{Place, isqrt64, mix, polyline, smooth};

const MG: i64 = METER_G as i64;
const MH: i64 = METER as i64;
type P3 = [i64; 3];

/// 旧道の幅の半分
pub const OLD_HALF: i64 = 3 * MG / 2;
/// 石積みで巻いてある、口からの長さ（m）。南と北
pub const STONE: [i64; 2] = [15, 11];
/// 古い隧道の、壁までの幅の半分と高さ。素掘りの所と、石積みの裏まで
pub const RAW_BORE: [i64; 2] = [MG * 152 / 100, MG * 335 / 100];
pub const STONE_BORE: [i64; 2] = [MG * 186 / 100, MG * 372 / 100];

/// 正弦（Q10）。`t` は1周を 4096 とする。
fn sin(t: i64) -> i64 {
    let t = t.rem_euclid(4096);
    let (u, s) = if t < 2048 { (t, 1) } else { (t - 2048, -1) };
    let q = u * (2048 - u);
    s * (16 * q * 1024) / (5 * 2048 * 2048 - 4 * q)
}

fn run(p: &[P3]) -> Vec<i64> {
    let mut s = vec![0];
    for w in p.windows(2) {
        let (dx, dz) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        s.push(s[s.len() - 1] + isqrt64(dx * dx + dz * dz));
    }
    s
}
/// 1m ごとの点に分け直す。
fn even(p: &[P3]) -> Vec<P3> {
    let s = run(p);
    let len = s[s.len() - 1];
    let n = len / MG;
    let mut k = 0;
    (0..=n)
        .map(|i| {
            let at = len * i / n;
            while k + 2 < s.len() && s[k + 1] <= at {
                k += 1;
            }
            let l = (s[k + 1] - s[k]).max(1);
            [0, 1, 2].map(|c| p[k][c] + (p[k + 1][c] - p[k][c]) * (at - s[k]).clamp(0, l) / l)
        })
        .collect()
}
/// 進む向きの右（Q10）。
fn right(p: &[P3], i: usize) -> [i64; 2] {
    let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(p.len() - 1)]);
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l = isqrt64(dx * dx + dz * dz).max(1);
    [-dz * 1024 / l, dx * 1024 / l]
}

/// つづら折りの道筋（m）。段の長さも折り返しの大きさもそろえず、山ひだに沿ってうねらせる。
const BENDS: [[i64; 2]; 35] = [[428, 652], [427, 641], [434, 633], [446, 634], [457, 638], [470, 637], [475, 625], [466, 615], [453, 618], [441, 613], [430, 605], [418, 607], [405, 610], [396, 601], [403, 590], [414, 590], [424, 596], [436, 595], [446, 600], [456, 604], [466, 602], [469, 590], [459, 584], [448, 586], [437, 584], [428, 578], [418, 579], [408, 575], [410, 562], [421, 560], [431, 566], [442, 572], [454, 571], [463, 568], [463, 560]];
/// 広げる前の細い道。谷側に寄り、折り返しがきつい。
const BENDS_OLD: [[i64; 2]; 35] = [[428, 652], [429, 641], [435, 635], [446, 636], [456, 639], [465, 637], [469, 627], [463, 619], [452, 621], [440, 615], [431, 606], [419, 609], [409, 610], [402, 602], [406, 593], [414, 593], [424, 599], [436, 597], [445, 602], [454, 605], [462, 601], [463, 592], [456, 587], [447, 589], [437, 586], [428, 580], [419, 581], [413, 576], [414, 566], [421, 563], [430, 568], [442, 574], [454, 573], [462, 569], [463, 560]];

fn zigzag(b: i64, list: &[[i64; 2]]) -> Vec<P3> {
    let p: Vec<P3> = list.iter().map(|q| [q[0] * MG, q[1] * MG, 0]).collect();
    let mut p = even(&smooth(&p, 10));
    let s = run(&p);
    let len = s[s.len() - 1];
    for (q, s) in p.iter_mut().zip(&s) {
        q[2] = b + MH / 2 + (38 * MH) * s / len;
    }
    p
}

/// 峠道の線。
pub struct Pass {
    /// つづら折り：計画と、はじめの細い道
    pub bends: [Vec<P3>; 2],
    /// つづら折りの上から、隧道の仕事の起点まで
    pub link: Vec<P3>,
    /// 隧道の仕事：計画と、はじめの細い道
    pub old: [Vec<P3>; 2],
    /// 隧道の仕事の終点から、奥の集落まで
    pub north: Vec<P3>,
    /// 隧道の両端。`old` の点の番号
    pub mouths: [usize; 2],
}
impl Pass {
    /// `b` は里の側のふもとの高さ、`end` は奥の集落の道の端、`ground` は地面の高さ。
    pub fn new(b: i64, end: P3, ground: &dyn Fn(i64, i64) -> i64) -> Self {
        let p = |x: i64, z: i64, h_dm: i64| [x * MG, z * MG, b + h_dm * MH / 10];
        let plan = zigzag(b, &BENDS);
        let mut thin = zigzag(b, &BENDS_OLD);
        // 折り返しの内側は計画より短い。段の真ん中どうしで高さを合わせ、間は一定の勾配にする
        let marks = |l: &[P3]| {
            let mut m = vec![0];
            m.extend((1..l.len()).filter(|k| (l[k - 1][0] < 439 * MG) != (l[*k][0] < 439 * MG)));
            m.push(l.len() - 1);
            m
        };
        let s = run(&thin);
        for (u, v) in marks(&thin).windows(2).zip(marks(&plan).windows(2)) {
            let (h0, h1) = (plan[v[0]][2], plan[v[1]][2]);
            for k in u[0]..=u[1] {
                thin[k][2] = h0 + (h1 - h0) * (s[k] - s[u[0]]) / (s[u[1]] - s[u[0]]);
            }
        }
        let c = plan[plan.len() - 1];
        let start = p(463, 540, 400);
        let line = even(&smooth(&[start, p(465, 520, 415), p(460, 492, 430), p(460, 462, 443), p(478, 424, 448), p(494, 388, 443), p(508, 358, 433), p(517, 334, 422)], 12));
        let n = line.len();
        let deep = |q: &P3| ground(q[0] / MG, q[1] / MG) > q[2] + 46 * MH / 10;
        // 尾根の下から両側へたどり、土かぶりがなくなる所
        let mid = n * 11 / 20;
        let mouths = [(0..mid).rev().find(|i| !deep(&line[*i])).unwrap_or(0) + 1, (mid..n).find(|i| !deep(&line[*i])).unwrap_or(n) - 1];
        let thin4 = (0..n)
            .map(|i| {
                let (k, r) = (i as i64, right(&line, i));
                // 口からの距離。坑内では S 字に、外では谷側に寄る
                let inside = (k - mouths[0] as i64).min(mouths[1] as i64 - k);
                let bend = 29 * MG / 10 * sin((k - mouths[0] as i64) * 4096 / 43) / 1024;
                let open = -MG + sin(k * 4096 / 37) * MG / 4 / 1024;
                let open = open * smoothstep(0, 8, k.min(n as i64 - 1 - k)) / ONE;
                let off = mix(open, bend, smoothstep(-6, 9, inside));
                let q = line[i];
                [q[0] + r[0] * off / 1024, q[1] + r[1] * off / 1024, q[2]]
            })
            .collect();
        let goal = line[n - 1];
        let north = smooth(&[goal, p(524, 316, 402), p(540, 300, 380), [566 * MG, 287 * MG, (b + 38 * MH) + (end[2] - b - 38 * MH) / 4], [590 * MG, 271 * MG, (b + 38 * MH) + (end[2] - b - 38 * MH) * 6 / 10], [605 * MG, 256 * MG, (b + 38 * MH) + (end[2] - b - 38 * MH) * 85 / 100], end], 10);
        Self { bends: [plan, thin], link: vec![c, start], old: [line, thin4], north: even(&north), mouths }
    }
}

/// 沢と鞍部の線（x, z, 底の高さ）。(x, z) は m、高さは `b` から 0.1m。
const DRAWS: [[i64; 3]; 15] = [
    [370, 632, 10],
    [378, 600, 130],
    [391, 574, 250],
    [411, 546, 300],
    [441, 512, 325],
    [449, 486, 350],
    [464, 446, 690],
    [480, 412, 930],
    [492, 385, 710],
    [503, 354, 380],
    [507, 338, 350],
    [512, 318, 325],
    [524, 300, 300],
    [541, 283, 270],
    [560, 264, 220],
];

fn blend_min(a: i64, b: i64, k: i64) -> i64 {
    let d = (k - (a - b).abs()).max(0);
    a.min(b) - d * d / (4 * k)
}

/// 山の形を、峠道に合わせる。`h` は 0.01mm。
pub fn shape(x: i64, z: i64, h: i64, b: i64, seed: u32) -> i64 {
    if !(300 * MG..640 * MG).contains(&x) || !(230 * MG..700 * MG).contains(&z) {
        return h;
    }
    let mut h = h;
    let bumps = fbm(x, z, 26 * MG, 4, seed ^ 0x91);
    // 里の北の谷の奥に、くずれた土がたまった斜面。扇の形に広がる
    let r = isqrt64((x - 440 * MG).pow(2) + (z - 470 * MG).pow(2));
    let fan = b + (170 * MG - r) * MH * 47 / (100 * MG) + bumps * (MH * 22 / 10) / ONE;
    let k = 6 * MH;
    let up = -blend_min(-h, -fan, k);
    h = mix(h, up, smoothstep(82 * MG, 100 * MG, r));
    // 最初の折り返しにかかる岩の尾根は低くする。道を広げるときに、高い岩を抱え込まない
    let d = isqrt64((x - 465 * MG).pow(2) + (z - 627 * MG).pow(2));
    if d < 32 * MG {
        h = mix(blend_min(h, fan + 2 * MH, k), h, smoothstep(15 * MG, 32 * MG, d));
    }
    // 沢と鞍部
    let mut line = [[0; 3]; DRAWS.len()];
    for (l, d) in line.iter_mut().zip(DRAWS) {
        *l = [d[0] * MG, d[1] * MG, b + d[2] * MH / 10];
    }
    let (d, floor) = polyline([x, z], &line);
    if d < 90 * MG {
        let rib = ridged(x, z, 22 * MG, 3, seed ^ 0x92) - ONE / 2;
        let side = (d - 5 * MG / 2).clamp(0, 12 * MG) * 42 / 100 + (d - 29 * MG / 2).max(0) * 104 / 100;
        let rough = smoothstep(4 * MG, 24 * MG, d);
        let cut = floor + side * MH / MG + ((bumps * 2 * MH + rib * 5 * MH) / ONE * rough >> 16);
        h = blend_min(h, cut, k);
    }
    h
}

/// 口からの距離に応じた、隧道の幅の半分と高さ。石積みの所は、石の厚さの分だけ広い。
pub fn bore_size(from_south: i64, from_north: i64) -> [i64; 2] {
    if from_south < STONE[0] || from_north < STONE[1] { STONE_BORE } else { RAW_BORE }
}

/// 古い隧道を掘っておく。昔の仕事なので、帳簿には入れない。
pub(crate) fn dig_old(w: &mut World, place: &Place, seed: u32) {
    let Some([a, b]) = place.mouths else { return };
    let before = w.ledger;
    let line = &place.old;
    // 坑門を積むために、口の前を広く切り開いてある
    for k in (a.saturating_sub(5)..a).chain(b + 1..=b + 5) {
        let (Some(q), r) = (line.get(k), right(line, k)) else { break };
        let cut = Shape {
            center: [q[0], q[2] * MG / MH + 17 * MG / 2 + MG / 40, q[1]].map(|v| v as i32),
            ax: [r[0] as i16, 0, r[1] as i16],
            az: [r[1] as i16, 0, -r[0] as i16],
            half: [79 * MG / 20, 42 * MG / 5, MG * 6 / 10].map(|v| v as u16),
            round: (MG / 10) as u16,
        };
        for _ in 0..4 {
            w.dig((255, 255), &cut, 20_000, Sink::Conveyor);
        }
    }
    for i in a.saturating_sub(4) * 2..=(b + 4) * 2 {
        let (k, half) = (i / 2, i % 2);
        let Some(n) = line.get(k + half) else { break };
        let q = [0, 1, 2].map(|c| (line[k][c] + n[c]) / 2);
        let r = right(line, k);
        let size = bore_size(k as i64 - a as i64, b as i64 - k as i64);
        // 手掘りのむら
        let raw = size == RAW_BORE;
        let wob = |s: u32| if raw { gnoise(i as i64 * MG / 2, 0, 3 * MG, seed ^ s) * (MG / 6) / ONE } else { 0 };
        let round = if raw { 95 } else { 120 } * MG / 100;
        let (hw, top) = (size[0] + wob(0x93), size[1] + wob(0x94));
        let shape = Shape {
            center: [q[0] + r[0] * wob(0x95) / 1024, q[2] * MG / MH + top / 2, q[1] + r[1] * wob(0x95) / 1024].map(|v| v as i32),
            ax: [r[0] as i16, 0, r[1] as i16],
            az: [r[1] as i16, 0, -r[0] as i16],
            half: [hw - round, top / 2 - round, MG * 9 / 10].map(|v| v.max(1) as u16),
            round: round as u16,
        };
        for _ in 0..4 {
            w.dig((255, 255), &shape, 20_000, Sink::Conveyor);
        }
        // 床の両端は、丸みを残さず平らにする
        let floor = Shape { center: [q[0], q[2] * MG / MH + MG * 6 / 10, q[1]].map(|v| v as i32), half: [hw - MG / 5, MG / 2, MG * 9 / 10].map(|v| v as u16), round: (MG / 10) as u16, ..shape };
        for _ in 0..2 {
            w.dig((255, 255), &floor, 20_000, Sink::Conveyor);
        }
    }
    w.ledger = before;
    w.conveyor.queue = 0;
    w.feedback.clear();
    w.events.clear();
    w.ceiling = Default::default();
}
