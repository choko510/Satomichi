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

/// 計算に使う作業領域。毎回確保しないように使い回す。
#[derive(Default, Clone)]
pub struct FlowScratch {
    tiles: Vec<usize>,
    out: Vec<[u32; 8]>,
    moved: Vec<bool>,
}

/// 流れを1回計算する。動いた土の合計を返す。
pub fn step(t: &mut Terrain, s: &mut FlowScratch) -> u64 {
    s.tiles.clear();
    s.tiles.extend((0..t.active.len()).filter(|i| t.active[*i]));
    if s.tiles.is_empty() {
        return 0;
    }
    let (n, tn) = (t.size as i32, t.tiles());
    s.out.clear();
    s.out.resize(s.tiles.len() * TILE * TILE, [0; 8]);
    s.moved.clear();
    s.moved.resize(s.tiles.len(), false);

    // 1. 計算：今の高さだけを読む
    for (ti, &tile) in s.tiles.iter().enumerate() {
        let (tx, tz) = ((tile % tn * TILE) as i32, (tile / tn * TILE) as i32);
        for cz in 0..TILE as i32 {
            for cx in 0..TILE as i32 {
                let (x, z) = (tx + cx, tz + cz);
                let i = (z * n + x) as usize;
                if t.soil[i] == 0 {
                    continue;
                }
                let h = t.height(i);
                let interior = x > 0 && z > 0 && x < n - 1 && z < n - 1;
                let nh = DIRS.map(|(dx, dz)| {
                    if interior {
                        t.height((i as i32 + dz * n + dx) as usize)
                    } else if t.inside(x + dx, z + dz) {
                        t.height(((z + dz) * n + x + dx) as usize)
                    } else {
                        h // 端の外へは流れない
                    }
                });
                let f = outflow(h, t.soil[i], t.meta[i], nh);
                if f != [0; 8] {
                    s.out[ti * TILE * TILE + (cz as usize) * TILE + cx as usize] = f;
                    s.moved[ti] = true;
                }
            }
        }
    }

    // 2. 反映：受け取る側ごとに、流れ込む量を集める
    for tile in t.active.iter_mut() {
        *tile = false;
    }
    if s.moved.iter().all(|m| !m) {
        return 0;
    }
    let mut slot = vec![usize::MAX; tn * tn];
    for (ti, &tile) in s.tiles.iter().enumerate() {
        if s.moved[ti] {
            slot[tile] = ti;
        }
    }
    let flow_at = |x: i32, z: i32| -> Option<&[u32; 8]> {
        if (x as u32) >= n as u32 || (z as u32) >= n as u32 {
            return None;
        }
        let (x, z) = (x as usize, z as usize);
        let ti = slot[z / TILE * tn + x / TILE];
        (ti != usize::MAX).then(|| &s.out[ti * TILE * TILE + (z % TILE) * TILE + x % TILE])
    };
    // 動いたタイルと、その隣だけを見ればよい
    let mut targets = vec![false; tn * tn];
    for (ti, &tile) in s.tiles.iter().enumerate() {
        if s.moved[ti] {
            let (tx, tz) = (tile % tn, tile / tn);
            for z in tz.saturating_sub(1)..=(tz + 1).min(tn - 1) {
                for x in tx.saturating_sub(1)..=(tx + 1).min(tn - 1) {
                    targets[z * tn + x] = true;
                }
            }
        }
    }
    let mut total = 0u64;
    let mut changes: Vec<(usize, u32, u32)> = Vec::new();
    for tile in (0..tn * tn).filter(|i| targets[*i]) {
        let (tx, tz) = ((tile % tn * TILE) as i32, (tile / tn * TILE) as i32);
        for z in tz..tz + TILE as i32 {
            for x in tx..tx + TILE as i32 {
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
                if out == 0 && any == 0 {
                    continue;
                }
                let i = (z * n + x) as usize;
                total += out as u64;
                let remain = t.soil[i] - out;
                changes.push((i, remain + any, blend_meta(t.meta[i], remain, inflow, nmeta)));
            }
        }
    }
    for (i, soil, meta) in changes {
        t.soil[i] = soil;
        t.meta[i] = meta;
        t.mark((i % t.size) as i32, (i / t.size) as i32);
    }
    total
}
