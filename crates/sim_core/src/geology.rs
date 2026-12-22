//! 未掘削の地質。座標から計算し、保存しない。整数だけで作る。
//!
//! 地層は「傾いた面＋ゆるいうねり」を層の番号に直し、番号ごとに岩の種類を引く。
//! 描画側も同じ表とうねりを使うので、断面の色と掘りやすさが必ず一致する。

use crate::noise::{gnoise, hash3};
use crate::units::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Rock {
    /// 硬い岩（花崗岩・チャート系）。支えなしで掘れる
    Hard = 0,
    /// 砂岩
    Sandstone = 1,
    /// 泥岩・頁岩。やわらかい
    Mudstone = 2,
    /// 断層のもろい岩。吹き付けが要る
    Fault = 3,
}

impl Rock {
    pub const ALL: [Rock; 4] = [Rock::Hard, Rock::Sandstone, Rock::Mudstone, Rock::Fault];
    /// 掘りやすさ（256 = 標準）。
    pub const fn dig_rate(self) -> u32 {
        [170, 256, 340, 420][self as usize]
    }
    /// 天井が支えなしでもつ、壁からの距離（マス）。
    pub const fn span_limit(self) -> u32 {
        [40, 26, 18, 8][self as usize]
    }
}

/// 層の数（表の長さ）。
pub const LAYERS: usize = 256;
/// うねりの格子の間隔（マス）と、1辺の数。
pub const WARP_STEP: i32 = 16;
pub const WARP_N: usize = 129;

/// 地質の設定。描画側へもそのまま渡す。
#[derive(Clone, Debug)]
pub struct Geology {
    /// 層の番号 → 岩の種類
    pub layers: [u8; LAYERS],
    /// 層の厚さ（g単位）
    pub thickness: i32,
    /// 傾き（1024 = 45°）
    pub dip_x: i32,
    pub dip_z: i32,
    /// うねり（g単位）。`WARP_STEP` マスごと
    pub warp: Vec<i32>,
    /// 断層面。x = fault_x + z * slope_z/1024 + y * slope_y/1024
    pub fault_x: i32,
    pub fault_slope_z: i32,
    pub fault_slope_y: i32,
    pub fault_half: i32,
}

impl Geology {
    pub fn new(seed: u32) -> Self {
        let mut layers = [0u8; LAYERS];
        let mut i = 0;
        let mut n = 0;
        while i < LAYERS {
            let h = hash3(n, 0, 0, seed ^ 0x51AB);
            let rock = match h % 16 {
                0..=5 => Rock::Hard,
                6..=11 => Rock::Sandstone,
                _ => Rock::Mudstone,
            } as u8;
            let run = match rock {
                0 => 4 + (h >> 8) % 7,
                1 => 2 + (h >> 8) % 4,
                _ => 1 + (h >> 8) % 3,
            };
            for _ in 0..run {
                if i < LAYERS {
                    layers[i] = rock;
                    i += 1;
                }
            }
            n += 1;
        }
        let mut warp = Vec::with_capacity(WARP_N * WARP_N);
        for z in 0..WARP_N as i64 {
            for x in 0..WARP_N as i64 {
                let n = gnoise(x * 4, z * 4, 110, seed ^ 0x77) * 5 + gnoise(x * 4, z * 4, 34, seed ^ 0x78);
                warp.push((n * METER_G as i64 >> 16) as i32);
            }
        }
        Self {
            layers,
            thickness: METER_G * 7 / 10,
            dip_x: 300,
            dip_z: -170,
            warp,
            fault_x: 252 * METER_G,
            fault_slope_z: 90,
            fault_slope_y: 260,
            fault_half: METER_G * 4,
        }
    }

    /// うねり（g単位）。座標はマス。
    #[inline]
    pub fn warp_at(&self, x: i32, z: i32) -> i32 {
        let max = (WARP_N as i32 - 1) * WARP_STEP - 1;
        let (x, z) = (x.clamp(0, max), z.clamp(0, max));
        let (ix, iz) = ((x / WARP_STEP) as usize, (z / WARP_STEP) as usize);
        let (fx, fz) = (x % WARP_STEP, z % WARP_STEP);
        let w = |i: usize, j: usize| self.warp[j * WARP_N + i];
        let a = w(ix, iz) * (WARP_STEP - fx) + w(ix + 1, iz) * fx;
        let b = w(ix, iz + 1) * (WARP_STEP - fx) + w(ix + 1, iz + 1) * fx;
        (a * (WARP_STEP - fz) + b * fz) / (WARP_STEP * WARP_STEP)
    }

    /// 岩の種類。座標はマス。
    #[inline]
    pub fn rock(&self, x: i32, y: i32, z: i32) -> Rock {
        let w = self.warp_at(x, z);
        let (gx, gy, gz) = (x * G, y * G, z * G);
        let fx = self.fault_x + ((gz >> 5) * self.fault_slope_z >> 5) + ((gy >> 5) * self.fault_slope_y >> 5) + w / 2;
        if (gx - fx).abs() < self.fault_half {
            return Rock::Fault;
        }
        let s = gy + ((gx >> 5) * self.dip_x >> 5) + ((gz >> 5) * self.dip_z >> 5) + w;
        let layer = s.div_euclid(self.thickness).rem_euclid(LAYERS as i32);
        Rock::ALL[self.layers[layer as usize] as usize]
    }
}
