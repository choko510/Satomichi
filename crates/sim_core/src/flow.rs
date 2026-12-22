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

/// 1マスから8方向へ流れる量。すべて32bitに収まる。
#[inline]
pub fn outflow(h: i32, soil: u32, meta: u32, nh: [i32; 8]) -> [u32; 8] {
    if soil == 0 {
        return [0; 8];
    }
    let kind = (kind_of(meta) as usize).min(KINDS - 1);
    // 締まった土はわずかに急な斜面でも立つ
    let firm = 256 + compaction_of(meta) as i32 / 4;
    let lim = REPOSE[kind] / 64 * firm / 4;
    let lim_d = REPOSE_DIAG[kind] / 64 * firm / 4;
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
        let q = (soil << 8) / sum;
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

/// 計算に使う作業領域。毎回確保しないように使い回す。
#[derive(Default, Clone)]
pub struct FlowScratch {
    tiles: Vec<usize>,
    out: Vec<[u32; 8]>,
    /// タイル番号 → `out` の何番目か（流れのあるタイルだけ）
    slot: Vec<u32>,
    /// 流れのあるマスと、その受け手。計算し直すのはここだけでよい
    touch: Vec<bool>,
    list: Vec<u32>,
    changes: Vec<(u32, u32, u32)>,
}

const NONE: u32 = u32::MAX;

/// 流れを1回計算する。動いた土の合計を返す。
pub fn step(t: &mut Terrain, s: &mut FlowScratch) -> u64 {
    s.tiles.clear();
    s.tiles.extend((0..t.active.len()).filter(|i| t.active[*i]));
    if s.tiles.is_empty() {
        return 0;
    }
    let (n, tn) = (t.size as i32, t.tiles());
    s.slot.clear();
    s.slot.resize(tn * tn, NONE);
    s.touch.resize(t.size * t.size, false);
    s.list.clear();
    s.out.clear();

    // 1. 計算：今の高さだけを読む
    let mut hs = [0i32; PAD * PAD];
    for &tile in &s.tiles {
        let (tx, tz) = ((tile % tn * TILE) as i32, (tile / tn * TILE) as i32);
        // 高さを縁ごと手元に写す。端の外は、流れないように自分と同じ高さとみなす
        for pz in 0..PAD {
            let z = (tz + pz as i32 - 1).clamp(0, n - 1) as usize * t.size;
            for px in 0..PAD {
                let x = (tx + px as i32 - 1).clamp(0, n - 1) as usize;
                hs[pz * PAD + px] = t.height(z + x);
            }
        }
        let mut base = None;
        for cz in 0..TILE {
            let row = (tz as usize + cz) * t.size + tx as usize;
            for cx in 0..TILE {
                let i = row + cx;
                if t.soil[i] == 0 {
                    continue;
                }
                let c = (cz + 1) * PAD + cx + 1;
                let h = hs[c];
                let (x, z) = (tx + cx as i32, tz + cz as i32);
                let interior = x > 0 && z > 0 && x < n - 1 && z < n - 1;
                let nh = DIRS.map(|(dx, dz)| {
                    if interior || t.inside(x + dx, z + dz) {
                        hs[(c as i32 + dz * PAD as i32 + dx) as usize]
                    } else {
                        h // 端の外へは流れない
                    }
                });
                // どの隣も、いちばんゆるい土の限界より急でなければ流れない
                if h - nh.iter().copied().fold(i32::MAX, i32::min) <= 0 {
                    continue;
                }
                let f = outflow(h, t.soil[i], t.meta[i], nh);
                if f == [0; 8] {
                    continue;
                }
                let b = *base.get_or_insert_with(|| {
                    let b = s.out.len();
                    s.out.resize(b + TILE * TILE, [0; 8]);
                    s.slot[tile] = (b / (TILE * TILE)) as u32;
                    b
                });
                s.out[b + cz * TILE + cx] = f;
                let mut add = |j: usize| {
                    if !s.touch[j] {
                        s.touch[j] = true;
                        s.list.push(j as u32);
                    }
                };
                add(i);
                for (k, (dx, dz)) in DIRS.iter().enumerate() {
                    if f[k] > 0 {
                        add((i as i32 + dz * n + dx) as usize);
                    }
                }
            }
        }
    }

    // 2. 反映：受け取る側ごとに、流れ込む量を集める
    t.active.fill(false);
    let flow_at = |x: i32, z: i32| -> Option<&[u32; 8]> {
        if (x as u32) >= n as u32 || (z as u32) >= n as u32 {
            return None;
        }
        let (x, z) = (x as usize, z as usize);
        let ti = s.slot[z / TILE * tn + x / TILE];
        (ti != NONE).then(|| &s.out[ti as usize * TILE * TILE + (z % TILE) * TILE + x % TILE])
    };
    let mut total = 0u64;
    s.changes.clear();
    for &i in &s.list {
        let (x, z) = (i as i32 % n, i as i32 / n);
        let i = i as usize;
        let out: u32 = flow_at(x, z).map_or(0, |f| f.iter().sum());
        let mut inflow = [0u32; 8];
        let mut nmeta = [0u32; 8];
        let mut any = 0;
        for (k, (dx, dz)) in DIRS.iter().enumerate() {
            if let Some(f) = flow_at(x + dx, z + dz) {
                inflow[k] = f[k ^ 1];
                any += inflow[k];
                nmeta[k] = t.meta[((z + dz) * n + x + dx) as usize];
            }
        }
        s.touch[i] = false;
        total += out as u64;
        let remain = t.soil[i] - out;
        s.changes.push((i as u32, remain + any, blend_meta(t.meta[i], remain, inflow, nmeta)));
    }
    for &(i, soil, meta) in &s.changes {
        let i = i as usize;
        t.soil[i] = soil;
        t.meta[i] = meta;
        t.mark((i % t.size) as i32, (i / t.size) as i32);
    }
    total
}
