//! 保存。最初の地形から変わったタイルとブロックだけを書く。

use crate::terrain::Terrain;
use crate::units::*;
use crate::voxel::{Block, Key};
use crate::world::*;

const MAGIC: &[u8; 8] = b"SATOM002";

struct W(Vec<u8>);
impl W {
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.u32(v as u32);
    }
    fn u64(&mut self, v: u64) {
        self.0.extend(v.to_le_bytes());
    }
    /// 同じ値の続きをまとめて書く。
    fn rle(&mut self, data: impl Iterator<Item = u8>) {
        let mut runs: Vec<(u8, u16)> = Vec::new();
        for b in data {
            match runs.last_mut() {
                Some((v, n)) if *v == b && *n < u16::MAX => *n += 1,
                _ => runs.push((b, 1)),
            }
        }
        self.u32(runs.len() as u32);
        for (v, n) in runs {
            self.0.push(v);
            self.0.extend(n.to_le_bytes());
        }
    }
}

struct R<'a>(&'a [u8]);
impl R<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let (a, b) = self.0.split_at_checked(n).ok_or("保存データが途中で切れています")?;
        self.0 = b;
        Ok(a)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn rle(&mut self, len: usize) -> Result<Vec<u8>, String> {
        let n = self.u32()?;
        let mut out = Vec::with_capacity(len);
        for _ in 0..n {
            let b = self.take(3)?;
            let (v, k) = (b[0], u16::from_le_bytes([b[1], b[2]]) as usize);
            if out.len() + k > len {
                return Err("保存データの長さが合いません".into());
            }
            out.resize(out.len() + k, v);
        }
        if out.len() == len { Ok(out) } else { Err("保存データの長さが合いません".into()) }
    }
}

fn mode_id(m: CollapseMode) -> u32 {
    m as u32
}

/// 保存データの先頭から設定だけを読む。読み込む前に、元の地形を作るために使う。
pub fn read_config(bytes: &[u8]) -> Result<Config, String> {
    let mut r = R(bytes);
    if r.take(8)? != MAGIC {
        return Err("この版の保存データではありません".into());
    }
    Ok(Config {
        seed: r.u32()?,
        size: r.u32()?,
        collapse: match r.u32()? {
            0 => CollapseMode::Standard,
            1 => CollapseMode::Sandbox,
            _ => CollapseMode::Craftsman,
        },
    })
}

impl World {
    pub fn save(&self) -> Vec<u8> {
        let mut w = W(MAGIC.to_vec());
        w.u32(self.cfg.seed);
        w.u32(self.cfg.size);
        w.u32(mode_id(self.cfg.collapse));
        w.u32(self.tick);
        let l = &self.ledger;
        for v in [l.rock, l.loosened, l.rem, l.imported, l.rubble, l.pending, l.washed] {
            w.u64(v as u64);
        }
        w.u64(self.conveyor.queue);
        w.u32(self.conveyor.outlet.is_some() as u32);
        for v in self.conveyor.outlet.unwrap_or_default() {
            w.i32(v);
        }
        w.u32(self.buckets.len() as u32);
        for (m, v) in &self.buckets {
            w.u32(*m as u32);
            w.u64(*v);
        }

        let t = &self.terrain;
        let tn = t.tiles();
        let tiles: Vec<usize> = (0..tn * tn).filter(|i| t.touched[*i]).collect();
        w.u32(tiles.len() as u32);
        for tile in tiles {
            w.u32(tile as u32);
            w.u32(t.active[tile] as u32);
            for i in tile_cells(t, tile) {
                w.i32(t.bedrock[i]);
                w.u32(t.soil[i]);
                w.u32(t.meta[i]);
            }
        }
        // 触っていないのに動いているタイル
        let extra: Vec<usize> = (0..tn * tn).filter(|i| t.active[*i] && !t.touched[*i]).collect();
        w.u32(extra.len() as u32);
        for e in extra {
            w.u32(e as u32);
        }

        w.u32(self.voxels.blocks.len() as u32);
        for (k, b) in &self.voxels.blocks {
            for v in k {
                w.i32(*v as i32);
            }
            w.rle(b.c.iter().map(|c| *c as u8));
            w.rle(b.surf.iter().copied());
        }
        w.u32(self.roads.len() as u32);
        for r in &self.roads {
            for v in r.at {
                w.i32(v);
            }
            w.i32(r.dir[0] as i32);
            w.i32(r.dir[1] as i32);
            w.u32(r.half as u32);
            w.u32(r.machine as u32);
            w.u32(r.tick);
        }
        w.u32(self.paved.len() as u32);
        for (k, v) in &self.paved {
            w.u32(*k);
            w.i32(*v);
        }
        w.u32(self.ceiling.check.len() as u32);
        for k in &self.ceiling.check {
            for v in k {
                w.i32(*v as i32);
            }
        }
        w.u32(self.ceiling.weak.len() as u32);
        for (k, v) in &self.ceiling.weak {
            for c in k {
                w.i32(*c);
            }
            w.u32(*v as u32);
        }
        w.0
    }

    /// `base` は同じ設定で作った最初の地形。変わった場所だけを上書きする。
    pub fn load(bytes: &[u8], base: Terrain) -> Result<World, String> {
        let cfg = read_config(bytes)?;
        if base.size != cfg.size as usize {
            return Err("地形の広さが合いません".into());
        }
        let mut r = R(&bytes[20..]);
        let mut w = World::from_terrain(cfg, base);
        w.tick = r.u32()?;
        let mut led = [0i64; 7];
        for v in &mut led {
            *v = r.u64()? as i64;
        }
        w.ledger =
            Ledger { rock: led[0], loosened: led[1], rem: led[2], imported: led[3], rubble: led[4], pending: led[5], washed: led[6] };
        w.conveyor.queue = r.u64()?;
        let has = r.u32()? != 0;
        let at = [r.i32()?, r.i32()?, r.i32()?];
        w.conveyor.outlet = has.then_some(at);
        for _ in 0..r.u32()? {
            let k = r.u32()?;
            // 前の版では、上の桁に乗っていた人の番号がある
            *w.buckets.entry(k as u8).or_default() += r.u64()?;
        }
        let t = &mut w.terrain;
        t.active.fill(false);
        for _ in 0..r.u32()? {
            let tile = r.u32()? as usize;
            if tile >= t.touched.len() {
                return Err("タイルの番号が範囲外です".into());
            }
            t.touched[tile] = true;
            t.active[tile] = r.u32()? != 0;
            for i in tile_cells(t, tile) {
                t.bedrock[i] = r.i32()?;
                t.soil[i] = r.u32()?;
                t.meta[i] = r.u32()?;
            }
        }
        for _ in 0..r.u32()? {
            let i = r.u32()? as usize;
            *t.active.get_mut(i).ok_or("タイルの番号が範囲外です")? = true;
        }
        t.dirty.fill(true);
        const V: usize = (BLOCK * BLOCK * BLOCK) as usize;
        for _ in 0..r.u32()? {
            let k: Key = [r.i32()? as i16, r.i32()? as i16, r.i32()? as i16];
            let c: Vec<i8> = r.rle(V)?.into_iter().map(|v| v as i8).collect();
            let surf = r.rle(V)?;
            w.voxels.blocks.insert(k, Block { c: c.into(), surf: surf.into() });
            for d in 0..27i16 {
                w.voxels.dirty.insert([k[0] + d % 3 - 1, k[1] + d / 3 % 3 - 1, k[2] + d / 9 - 1]);
            }
        }
        for _ in 0..r.u32()? {
            w.roads.push(RoadSample {
                at: [r.i32()?, r.i32()?, r.i32()?],
                dir: [r.i32()? as i16, r.i32()? as i16],
                half: r.u32()? as u16,
                machine: r.u32()? as u8,
                tick: r.u32()?,
            });
        }
        for _ in 0..r.u32()? {
            let k = r.u32()?;
            w.paved.insert(k, r.i32()?);
        }
        for _ in 0..r.u32()? {
            w.ceiling.check.insert([r.i32()? as i16, r.i32()? as i16, r.i32()? as i16]);
        }
        for _ in 0..r.u32()? {
            let k = [r.i32()?, r.i32()?, r.i32()?];
            w.ceiling.weak.insert(k, r.u32()? as u16);
        }
        Ok(w)
    }
}

fn tile_cells(t: &Terrain, tile: usize) -> Vec<usize> {
    let tn = t.tiles();
    let (tx, tz) = (tile % tn * TILE, tile / tn * TILE);
    (0..TILE * TILE).map(|i| (tz + i / TILE) * t.size + tx + i % TILE).collect()
}
