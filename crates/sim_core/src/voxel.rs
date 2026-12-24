//! 掘った空間のボクセル（SDF）。掘った場所にだけブロックを作る。
//!
//! 持つのは「掘った空間までの距離」。負なら空間の中。
//! 岩があるかどうかは、地表の高さと合わせて
//! `max(y - 地表, -距離)` が負かどうかで決まる。坑口も地中もこの1つの式で描ける。

use crate::units::*;
use std::collections::{BTreeMap, BTreeSet};

/// 距離の上限。1マスが 32 なので、約4マス。
pub const FAR: i8 = 127;
/// 1マスを距離の単位で表した値。
pub const C_CELL: i32 = 32;
const VOL: usize = (BLOCK * BLOCK * BLOCK) as usize;

/// ボクセルの表面の状態。
pub mod surf {
    /// 掘ったままの岩（種類は地質の関数で決まる）
    pub const RAW: u8 = 0;
    /// 吹き付け済み
    pub const SHOTCRETE: u8 = 1;
    /// 崩れた土
    pub const RUBBLE: u8 = 2;
    /// 舗装した床
    pub const ASPHALT: u8 = 3;
    /// ここから上は、一部が岩のマスに積もった崩れた土。足した数が、積もる前の空きの大きさ（32で1マス）
    const MIXED: u8 = 4;

    /// 距離 `c` のマスに崩れた土が積もったときの印。
    pub const fn rubble(c: i32) -> u8 {
        match super::gap(c) {
            32 => RUBBLE,
            k => MIXED + k as u8,
        }
    }
    pub const fn is_rubble(s: u8) -> bool {
        s == RUBBLE || s >= MIXED
    }
    /// 距離 `c`、印 `s` のマスに入っている崩れた土の量（体積単位）。
    pub const fn rubble_in(c: i32, s: u8) -> i32 {
        let room = match s {
            RUBBLE => 32,
            MIXED.. => s as i32 - MIXED as i32,
            _ => return 0,
        };
        let n = super::CELL * room / 32 - super::air(c);
        if n > 0 { n } else { 0 }
    }
}

pub type Key = [i16; 3];

#[derive(Clone, PartialEq, Eq)]
pub struct Block {
    pub c: Box<[i8]>,
    pub surf: Box<[u8]>,
}

impl Default for Block {
    fn default() -> Self {
        Self { c: vec![FAR; VOL].into(), surf: vec![0; VOL].into() }
    }
}

#[derive(Clone, Default)]
pub struct Voxels {
    pub blocks: BTreeMap<Key, Block>,
    /// 描画に送り直すブロック
    pub dirty: BTreeSet<Key>,
    /// 中身が変わるたびに増える
    pub rev: u64,
}

/// マスの座標 → ブロックの番号と、その中の位置。
#[inline]
pub fn split(x: i32, y: i32, z: i32) -> (Key, usize) {
    let k = [x.div_euclid(BLOCK) as i16, y.div_euclid(BLOCK) as i16, z.div_euclid(BLOCK) as i16];
    let (lx, ly, lz) = (x.rem_euclid(BLOCK), y.rem_euclid(BLOCK), z.rem_euclid(BLOCK));
    (k, ((ly * BLOCK + lz) * BLOCK + lx) as usize)
}

/// 距離 → 1マスのうち空間になっている高さ（32で1マス）。±半マスで直線的に変わる。
#[inline]
const fn gap(c: i32) -> i32 {
    match 16 - c {
        ..0 => 0,
        33.. => 32,
        k => k,
    }
}
/// 距離 → 1マスのうち空間になっている高さ（体積単位）。
#[inline]
pub const fn air(c: i32) -> i32 {
    CELL * gap(c) / 32
}

impl Voxels {
    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> i8 {
        let (k, i) = split(x, y, z);
        self.blocks.get(&k).map_or(FAR, |b| b.c[i])
    }
    #[inline]
    pub fn get_surf(&self, x: i32, y: i32, z: i32) -> u8 {
        let (k, i) = split(x, y, z);
        self.blocks.get(&k).map_or(0, |b| b.surf[i])
    }

    /// 値を書き、隣のブロックも含めて描き直しの対象にする。
    pub fn set(&mut self, x: i32, y: i32, z: i32, c: i8, surf: u8) {
        let (k, i) = split(x, y, z);
        let b = match self.blocks.get_mut(&k) {
            Some(b) => b,
            None if c == FAR && surf == 0 => return,
            None => self.blocks.entry(k).or_default(),
        };
        if b.c[i] == c && b.surf[i] == surf {
            return;
        }
        b.c[i] = c;
        b.surf[i] = surf;
        self.rev += 1;
        self.touch(x, y, z);
    }

    /// 格子点を使うブロックをすべて描き直す。法線は1マス先まで読む。
    fn touch(&mut self, x: i32, y: i32, z: i32) {
        let r = |v: i32| (v - 2).div_euclid(BLOCK)..=(v + 1).div_euclid(BLOCK);
        for by in r(y) {
            for bz in r(z) {
                for bx in r(x) {
                    self.dirty.insert([bx as i16, by as i16, bz as i16]);
                }
            }
        }
    }

    /// 地点 `y`（マス）から下へ、掘った空間の床を探す。0.01mm単位の高さを返す。
    pub fn floor_below(&self, x: i32, y: i32, z: i32, depth: i32) -> Option<i32> {
        let mut above = self.get(x, y, z) as i32;
        if above >= 0 {
            return None;
        }
        for yy in (y - depth..y).rev() {
            let c = self.get(x, yy, z) as i32;
            if c >= 0 {
                return Some(yy * CELL + CELL * c / (c - above));
            }
            above = c;
        }
        None
    }

    /// 地点 `y` から上へ、掘った空間の天井を探す。
    pub fn ceiling_above(&self, x: i32, y: i32, z: i32, reach: i32) -> Option<i32> {
        let mut below = self.get(x, y, z) as i32;
        if below >= 0 {
            return None;
        }
        for yy in y + 1..=y + reach {
            let c = self.get(x, yy, z) as i32;
            if c >= 0 {
                return Some(yy * CELL - CELL * c / (c - below));
            }
            below = c;
        }
        None
    }

    pub fn checksum(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for (k, b) in &self.blocks {
            if b.c.iter().all(|c| *c == FAR) && b.surf.iter().all(|s| *s == 0) {
                continue;
            }
            for v in k {
                h = (h ^ *v as u16 as u64).wrapping_mul(0x0000_0100_0000_01B3);
            }
            for i in 0..VOL {
                h = (h ^ (b.c[i] as u8 as u64 | (b.surf[i] as u64) << 8)).wrapping_mul(0x0000_0100_0000_01B3);
                h ^= h >> 29;
            }
        }
        h
    }
}
