//! 安息角をこえた土を隣へ流す。
//!
//! 「流れる量を全マス分計算する」と「まとめて反映する」を分けてあるので、
//! 計算の順番で結果が変わらない。GPU版（`sim_gpu/src/flow.wgsl`）と同じ式を使う。

use crate::soil::*;
use crate::terrain::Terrain;
use crate::units::*;

/// 隣の並び。前の4つが縦横、後の4つが斜め。`k ^ 1` が反対向きになる。
pub const DIRS: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)];

/// 1刻みに流れを計算する回数。
pub const SUBSTEPS: usize = 4;

/// 土が立っていられる段差（縦横、斜め）。
#[inline]
pub fn limits(meta: u32) -> (i32, i32) {
    let kind = (kind_of(meta) as usize).min(KINDS - 1);
    // 締まった土はわずかに急な斜面でも立つ
    let firm = 256 + compaction_of(meta) as i32 / 4;
    (REPOSE[kind] / 64 * firm / 4, REPOSE_DIAG[kind] / 64 * firm / 4)
}

/// 1マスから8方向へ流れる量。すべて32bitに収まる。
#[inline]
pub fn outflow(h: i32, soil: u32, meta: u32, nh: [i32; 8]) -> [u32; 8] {
    if soil == 0 {
        return [0; 8];
    }
    let (lim, lim_d) = limits(meta);
    let mut f = [0u32; 8];
    let mut sum = 0u32;
    for k in 0..8 {
        let (l, sh) = if k < 4 { (lim, 4) } else { (lim_d, 5) };
        let e = h - nh[k] - l;
        if e > 0 {
            f[k] = (e >> sh) as u32;
            sum += f[k];
        }
    }
    if sum > soil {
        // 土が足りないときは、全方向を同じ割合で減らす
        // `soil << 8` は、厚さ 168m であふれる。その手前で、割る側を小さくする式に替える
        let q = if soil < 1 << 24 { (soil << 8) / sum } else { soil / ((sum >> 8) + 1) };
        for v in &mut f {
            *v = (*v * q) >> 8;
        }
    }
    f
}

/// 新しい土がこれだけ積もったら（約5cm）、もとの地面は埋もれたとみなす。`fresh` の値で数える。
pub const BURIED: u32 = 160;

/// 流れ込んだ土で属性がどう変わるか。
#[inline]
pub fn blend_meta(meta: u32, remain: u32, inflow: [u32; 8], nmeta: [u32; 8]) -> u32 {
    let (mut best, mut total) = (0usize, 0u32);
    for k in 0..8 {
        total += inflow[k];
        if inflow[k] > inflow[best] {
            best = k;
        }
    }
    if total == 0 {
        return meta;
    }
    let (mut kind, mut moist) = (kind_of(meta), moisture_of(meta));
    let fresh = (fresh_of(meta) as u32 + (total >> 5)).min(255);
    // 流れ込んだ土に埋もれたら、表面はその土に変わる。
    // 変えないと、森の地面に積もったずりが、根の張った土のように急な崖で立ってしまう
    if inflow[best] > remain || fresh > BURIED {
        kind = LOOSENED[(kind_of(nmeta[best]) as usize).min(KINDS - 1)];
        moist = moisture_of(nmeta[best]);
    }
    let comp = compaction_of(meta) as u32;
    pack(kind, moist, (comp - comp.min(total >> 4)) as u8, fresh as u8)
}

/// 縁を1マス足したタイルの1辺。
const PAD: usize = TILE + 2;
const NONE: u32 = u32::MAX;

/// どの土でも、これより緩い段差なら流れない（全種類の限界の最小）。
const fn least(table: [i32; KINDS]) -> i32 {
    let mut m = i32::MAX;
    let mut k = 0;
    while k < KINDS {
        let l = table[k] / 64 * 256 / 4;
        if l < m {
            m = l;
        }
        k += 1;
    }
    m
}
const LEAST: i32 = least(REPOSE);
const LEAST_DIAG: i32 = least(REPOSE_DIAG);

/// 土が出入りするマス。
#[derive(Clone, Copy)]
struct Touched {
    cell: u32,
    out: u32,
    inflow: [u32; 8],
}

/// 計算に使う作業領域。毎回確保しないように使い回す。
#[derive(Default, Clone)]
pub struct FlowScratch {
    tiles: Vec<usize>,
    /// マス → `list` の何番目か
    slot: Vec<u32>,
    list: Vec<Touched>,
}

/// 流れを1回計算する。動いた土の合計を返す。
pub fn step(t: &mut Terrain, s: &mut FlowScratch) -> u64 {
    s.tiles.clear();
    s.tiles.extend((0..t.active.len()).filter(|i| t.active[*i]));
    if s.tiles.is_empty() {
        return 0;
    }
    let (n, tn) = (t.size as i32, t.tiles());
    s.slot.resize(t.size * t.size, NONE);
    s.list.clear();

    // 1. 計算：今の高さだけを読み、出ていく量を、受け取る側のマスへ書きためる
    let mut hs = [[0i32; PAD]; PAD];
    for &tile in &s.tiles {
        let (tx, tz) = ((tile % tn * TILE) as i32, (tile / tn * TILE) as i32);
        // 高さを縁ごと手元に写す
        for (pz, row) in hs.iter_mut().enumerate() {
            let z = (tz + pz as i32 - 1).clamp(0, n - 1) as usize * t.size;
            for (px, h) in row.iter_mut().enumerate() {
                *h = t.height(z + (tx + px as i32 - 1).clamp(0, n - 1) as usize);
            }
        }
        for cz in 0..TILE {
            let (up, mid, down) = (&hs[cz], &hs[cz + 1], &hs[cz + 2]);
            // ほとんどのマスは動かない。1行まとめて、動く見込みのあるマスだけを選ぶ
            let mut steep = [false; TILE];
            for (cx, s) in steep.iter_mut().enumerate() {
                let c = cx + 1;
                let near = mid[c - 1].min(mid[c + 1]).min(up[c]).min(down[c]);
                let far = up[c - 1].min(up[c + 1]).min(down[c - 1]).min(down[c + 1]);
                *s = (mid[c] - near > LEAST) | (mid[c] - far > LEAST_DIAG);
            }
            let row = (tz as usize + cz) * t.size + tx as usize;
            for cx in (0..TILE).filter(|x| steep[*x]) {
                let i = row + cx;
                if t.soil[i] == 0 {
                    continue;
                }
                let h = mid[cx + 1];
                let (x, z) = (tx + cx as i32, tz + cz as i32);
                let nh = DIRS.map(|(dx, dz)| {
                    if t.inside(x + dx, z + dz) {
                        hs[(cz as i32 + 1 + dz) as usize][(cx as i32 + 1 + dx) as usize]
                    } else {
                        h // 端の外へは流れない
                    }
                });
                let f = outflow(h, t.soil[i], t.meta[i], nh);
                let out: u32 = f.iter().sum();
                if out == 0 {
                    continue;
                }
                let own = entry(&mut s.slot, &mut s.list, i);
                s.list[own].out = out;
                for (k, (dx, dz)) in DIRS.iter().enumerate() {
                    if f[k] > 0 {
                        let to = entry(&mut s.slot, &mut s.list, (i as i32 + dz * n + dx) as usize);
                        s.list[to].inflow[k ^ 1] = f[k];
                    }
                }
            }
        }
    }

    // 2. 反映：属性は隣の「動く前」の値を読むので、先に全部求めてから書く
    t.active.fill(false);
    let mut total = 0u64;
    for e in &mut s.list {
        let i = e.cell as usize;
        s.slot[i] = NONE;
        total += e.out as u64;
        let remain = t.soil[i] - e.out;
        let nmeta = std::array::from_fn(|k| {
            let (dx, dz) = DIRS[k];
            if e.inflow[k] > 0 { t.meta[(i as i32 + dz * n + dx) as usize] } else { 0 }
        });
        let meta = blend_meta(t.meta[i], remain, e.inflow, nmeta);
        // 書き込む値を、同じ場所に置いておく
        e.out = remain + e.inflow.iter().sum::<u32>();
        e.inflow[0] = meta;
    }
    for e in &s.list {
        let i = e.cell as usize;
        t.soil[i] = e.out;
        t.meta[i] = e.inflow[0];
        t.mark((i % t.size) as i32, (i / t.size) as i32);
    }
    total
}

#[inline]
fn entry(slot: &mut [u32], list: &mut Vec<Touched>, cell: usize) -> usize {
    if slot[cell] == NONE {
        slot[cell] = list.len() as u32;
        list.push(Touched { cell: cell as u32, out: 0, inflow: [0; 8] });
    }
    slot[cell] as usize
}
