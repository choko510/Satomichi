//! 作った地形をとっておく。同じ設定と同じ計算からは必ず同じ地形ができるので、次からは読むだけでよい。
//!
//! 計算のソースが少しでも変われば、照合値が合わなくなり、作り直しになる。

use crate::terrain::Terrain;
use crate::world::{Config, World};
use crate::worldgen::{Features, MACRO_N, Site};

const MAGIC: u64 = u64::from_le_bytes(*b"SATOGEN1");
/// 一度に縮める行数。この単位で並列に読み書きする
const ROWS: usize = 64;

/// 地形の計算の途中と結果。
pub(crate) struct Made {
    pub world: World,
    pub feat: Features,
    /// 1m 間隔の高さ。置くものの場所を決めるのに使う
    pub fine: Vec<i64>,
}

fn source() -> u64 {
    env!("SIM_SOURCE").parse().unwrap_or(0)
}

/// 順番どおりに分けた仕事を、並列にこなす。
fn each<T: Send>(jobs: Vec<T>, f: impl Fn(T) + Sync) {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(jobs.len());
    let next = std::sync::Mutex::new(jobs.into_iter());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(j) = { next.lock().unwrap().next() } {
                    f(j);
                }
            });
        }
    });
}

/// 左、上、左上から見込んだ値。なだらかな面では、差がほとんど 0 になる。
fn guess(row: &[i32], up: Option<&[i32]>, x: usize) -> i32 {
    match (x, up) {
        (0, None) => 0,
        (0, Some(u)) => u[0],
        (_, None) => row[x - 1],
        (_, Some(u)) => row[x - 1].wrapping_add(u[x]).wrapping_sub(u[x - 1]),
    }
}

/// 差を、小さいほど短い形で書く。0 の続きは、数だけを書く。
fn squeeze(data: &[i32], w: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 2);
    let put = |out: &mut Vec<u8>, mut v: u32| {
        while v > 127 {
            out.push(v as u8 | 128);
            v >>= 7;
        }
        out.push(v as u8);
    };
    let mut zeros = 0;
    for (z, row) in data.chunks(w).enumerate() {
        let up = (z > 0).then(|| &data[(z - 1) * w..z * w]);
        for x in 0..row.len() {
            let d = row[x].wrapping_sub(guess(row, up, x));
            if d == 0 {
                zeros += 1;
                continue;
            }
            if zeros > 0 {
                put(&mut out, 0);
                put(&mut out, zeros);
                zeros = 0;
            }
            put(&mut out, (d << 1 ^ d >> 31) as u32);
        }
    }
    if zeros > 0 {
        put(&mut out, 0);
        put(&mut out, zeros);
    }
    out
}

/// `squeeze` の逆。長さが合わなければ `None`。
fn spread(mut b: &[u8], out: &mut [i32], w: usize) -> Option<()> {
    let mut get = || {
        let (mut v, mut s) = (0u32, 0);
        loop {
            let (c, rest) = b.split_first()?;
            b = rest;
            v |= ((*c & 127) as u32).checked_shl(s)?;
            if *c < 128 {
                return Some(v);
            }
            s += 7;
        }
    };
    let mut zeros = 0u32;
    for z in 0..out.len().div_ceil(w) {
        let (done, rest) = out.split_at_mut(z * w);
        let up = (z > 0).then(|| &done[(z - 1) * w..]);
        let end = w.min(rest.len());
        let row = &mut rest[..end];
        for x in 0..row.len() {
            let d = if zeros > 0 {
                zeros -= 1;
                0
            } else {
                match get()? {
                    0 => {
                        zeros = get()?.checked_sub(1)?;
                        0
                    }
                    v => (v >> 1) as i32 ^ -((v & 1) as i32),
                }
            };
            row[x] = guess(row, up, x).wrapping_add(d);
        }
    }
    (zeros == 0 && b.is_empty()).then_some(())
}

struct Out(Vec<u8>);
impl Out {
    fn num(&mut self, v: u64) {
        self.0.extend(v.to_le_bytes());
    }
    fn bytes(&mut self, b: &[u8]) {
        self.num(b.len() as u64);
        self.0.extend(b);
    }
    /// 横 `w` の表
    fn plane(&mut self, data: &[i32], w: usize) {
        let strips: Vec<&[i32]> = data.chunks(w * ROWS).collect();
        let mut done = vec![Vec::new(); strips.len()];
        each(strips.into_iter().zip(&mut done).collect(), |(s, d)| *d = squeeze(s, w));
        self.num(data.len() as u64);
        for d in done {
            self.bytes(&d);
        }
    }
}

struct In<'a>(&'a [u8]);
impl<'a> In<'a> {
    fn num(&mut self) -> Option<u64> {
        let (a, b) = self.0.split_first_chunk()?;
        self.0 = b;
        Some(u64::from_le_bytes(*a))
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.num()? as usize;
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    /// 長さが `len` と違えば読まない（`None` なら問わない）
    fn plane(&mut self, w: usize, len: Option<usize>) -> Option<Vec<i32>> {
        let n = self.num()? as usize;
        if len.is_some_and(|l| l != n) || n > 1 << 26 {
            return None;
        }
        let mut out = vec![0; n];
        let jobs = out.chunks_mut(w * ROWS).map(|o| Some((self.bytes()?, o))).collect::<Option<Vec<_>>>()?;
        let bad = std::sync::atomic::AtomicBool::new(false);
        each(jobs, |(b, o)| {
            if spread(b, o, w).is_none() {
                bad.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        });
        (!bad.into_inner()).then_some(out)
    }
}

/// 中身が壊れていないかの照合値。
fn sum(b: &[u8]) -> u64 {
    const PART: usize = 1 << 20;
    let mut parts = vec![0u64; b.len().div_ceil(PART)];
    each(b.chunks(PART).zip(&mut parts).collect(), |(b, h)| {
        *h = b.chunks(8).fold(b.len() as u64, |h, c| {
            let mut v = [0; 8];
            v[..c.len()].copy_from_slice(c);
            (h ^ u64::from_le_bytes(v)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29)
        });
    });
    parts.iter().fold(0, |h, p| (h ^ p).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29))
}

pub(crate) fn pack(m: &Made) -> Vec<u8> {
    let (w, f) = (&m.world, &m.feat);
    let t = &w.terrain;
    let mut o = Out(Vec::with_capacity(96 << 20));
    for v in [MAGIC, source(), 0, w.cfg.seed as u64, w.cfg.size as u64] {
        o.num(v);
    }
    // 32bit に収まらない値は切り詰まる。実際の広さで収まることは「とっておいた地形は作り直したものと同じ」のテストで確かめる
    let int = |v: &[i64]| v.iter().map(|v| *v as i32).collect::<Vec<_>>();
    let same = |v: &[u32]| v.iter().map(|v| *v as i32).collect::<Vec<_>>();
    o.plane(&f.macro_h, MACRO_N);
    o.plane(&int(&m.fine), t.size / 4 + 5);
    o.plane(&t.bedrock, t.size);
    o.plane(&same(&t.soil), t.size);
    o.plane(&same(&t.meta), t.size);
    o.plane(&t.bed.iter().map(|b| b.0 as i32).collect::<Vec<_>>(), 1 << 14);
    o.plane(&t.bed.iter().map(|b| b.1).collect::<Vec<_>>(), 1 << 14);
    o.plane(&f.places.iter().flat_map(|p| [p.start, p.goal, p.yard]).flatten().map(|v| v as i32).collect::<Vec<_>>(), 1 << 14);
    let tree = |s: &Site| [s.x, s.z, i32::from_le_bytes([s.yaw, s.kind, s.scale, 0])];
    o.plane(&f.trees.iter().flat_map(tree).collect::<Vec<_>>(), 3);
    // 道の舗装の記録など、地形の表のほかの全部
    o.bytes(&w.save());
    let h = sum(&o.0[24..]);
    o.0[16..24].copy_from_slice(&h.to_le_bytes());
    o.0
}

/// 読めない、または今の設定や計算で作ったものでなければ `None`。
pub(crate) fn unpack(cfg: Config, bytes: &[u8]) -> Option<(World, Features)> {
    let mut r = In(bytes);
    if r.num()? != MAGIC || r.num()? != source() || r.num()? != sum(bytes.get(24..)?) || r.num()? != cfg.seed as u64 || r.num()? != cfg.size as u64 {
        return None;
    }
    let size = cfg.size as usize;
    let (n, all) = (size / 4 + 5, Some(size * size));
    let mac = r.plane(MACRO_N, Some(MACRO_N * MACRO_N))?;
    let fine: Vec<i64> = r.plane(n, Some(n * n))?.into_iter().map(|v| v as i64).collect();
    let word = |v: Vec<i32>| v.into_iter().map(|v| v as u32).collect::<Vec<_>>();
    let mut t = Terrain::new(size);
    t.bedrock = r.plane(size, all)?;
    t.soil = word(r.plane(size, all)?);
    t.meta = word(r.plane(size, all)?);
    let at = word(r.plane(1 << 14, None)?);
    let bed = r.plane(1 << 14, Some(at.len()))?;
    t.bed = at.into_iter().zip(bed).collect();
    let mut feat = crate::worldgen::features(cfg, mac, &fine, n);
    let spots = r.plane(1 << 14, Some(feat.places.len() * 9))?;
    let spots = spots.as_chunks::<3>().0.iter().map(|p| p.map(|v| v as i64));
    for (e, v) in feat.places.iter_mut().flat_map(|p| [&mut p.start, &mut p.goal, &mut p.yard]).zip(spots) {
        *e = v;
    }
    feat.trees = r
        .plane(3, None)?
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| {
            let [yaw, kind, scale, _] = c[2].to_le_bytes();
            Site { x: c[0], z: c[1], yaw, kind, scale }
        })
        .collect();
    let mut w = World::load(r.bytes()?, t).ok()?;
    w.cfg = cfg;
    Some((w, feat))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 縮めた表は元に戻る() {
        let r = |k: i32| (k.wrapping_mul(0x2545_F491) >> 7).wrapping_mul(k);
        for (n, w) in [(0, 5), (1, 5), (17, 5), (4096, 64), (5000, 64)] {
            for f in [|_| 0, |k: i32| k / 9, r, |k: i32| if k % 97 == 0 { i32::MIN } else { 7 }] as [fn(i32) -> i32; 4] {
                let a: Vec<i32> = (0..n).map(f).collect();
                let mut b = vec![1; a.len()];
                assert!(spread(&squeeze(&a, w), &mut b, w).is_some());
                assert_eq!(a, b);
            }
        }
    }
}
