//! 地表。岩盤の高さ、土の厚さ、属性をマスごとに持つ。

use crate::soil::*;
use crate::units::*;

/// 地表のハイトマップ。`size` は1辺のマス数で、`TILE` の倍数。
#[derive(Clone)]
pub struct Terrain {
    pub size: usize,
    pub bedrock: Vec<i32>,
    pub soil: Vec<u32>,
    /// 種類、水分、締まり、掘りたて（[`pack`]）
    pub meta: Vec<u32>,
    /// 次の刻みで計算するタイル
    pub active: Vec<bool>,
    /// 最初の地形から変わったタイル（保存の対象）
    pub touched: Vec<bool>,
    /// 前回の取り出し以降に変わったタイル（描画へ送る対象）
    pub dirty: Vec<bool>,
    /// 川の流れの中のマスと、そこに残ってよい土の高さ。地形を作ったときに決まり、変わらない
    pub bed: std::sync::Arc<[(u32, i32)]>,
}

impl Terrain {
    pub fn new(size: usize) -> Self {
        assert!(size.is_multiple_of(TILE));
        let t = (size / TILE) * (size / TILE);
        Self {
            size,
            bedrock: vec![0; size * size],
            soil: vec![0; size * size],
            meta: vec![0; size * size],
            active: vec![false; t],
            touched: vec![false; t],
            dirty: vec![true; t],
            bed: Vec::new().into(),
        }
    }

    #[inline]
    pub fn tiles(&self) -> usize {
        self.size / TILE
    }
    #[inline]
    pub fn idx(&self, x: i32, z: i32) -> usize {
        debug_assert!(self.inside(x, z));
        z as usize * self.size + x as usize
    }
    #[inline]
    pub fn inside(&self, x: i32, z: i32) -> bool {
        (x as u32) < self.size as u32 && (z as u32) < self.size as u32
    }
    #[inline]
    pub fn height(&self, i: usize) -> i32 {
        self.bedrock[i] + self.soil[i] as i32
    }
    /// 端で止めた高さ。
    #[inline]
    pub fn height_clamped(&self, x: i32, z: i32) -> i32 {
        let m = self.size as i32 - 1;
        self.height(self.idx(x.clamp(0, m), z.clamp(0, m)))
    }
    #[inline]
    pub fn kind(&self, i: usize) -> Kind {
        Kind::from_u8(kind_of(self.meta[i]))
    }

    /// マスが変わったことを記録する。隣のタイルも流れの計算に戻す。
    pub fn mark(&mut self, x: i32, z: i32) {
        let n = self.tiles();
        let t = |v: i32| (v.clamp(0, self.size as i32 - 1) as usize) / TILE;
        let own = t(z) * n + t(x);
        self.touched[own] = true;
        self.dirty[own] = true;
        let mid = |v: i32| (1..TILE as i32 - 1).contains(&v.rem_euclid(TILE as i32));
        if mid(x) && mid(z) {
            self.active[own] = true; // タイルの内側なら、隣には関わらない
            return;
        }
        let (x0, x1, z0, z1) = (t(x - 1), t(x + 1), t(z - 1), t(z + 1));
        for tz in z0..=z1 {
            for tx in x0..=x1 {
                self.active[tz * n + tx] = true;
            }
        }
        // 法線は隣のマスの高さも使うので、描画には周りのタイルも送る
        for tz in z0..=z1 {
            for tx in x0..=x1 {
                self.dirty[tz * n + tx] = true;
            }
        }
    }

    pub fn active_count(&self) -> usize {
        self.active.iter().filter(|a| **a).count()
    }

    /// 土の総量（体積単位）。
    pub fn total_soil(&self) -> i64 {
        self.soil.iter().map(|s| *s as i64).sum()
    }

    /// 全マスの照合用の値。
    pub fn checksum(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for i in 0..self.bedrock.len() {
            for v in [self.bedrock[i] as u32, self.soil[i], self.meta[i]] {
                h = (h ^ v as u64).wrapping_mul(0x0000_0100_0000_01B3);
                h ^= h >> 29;
            }
        }
        h
    }
}
