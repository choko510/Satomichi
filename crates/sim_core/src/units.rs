//! 単位。高さは 0.01mm、工具の位置は 1マスの 1/256（約1mm）で持つ。

/// 1マス（25cm）を 0.01mm 単位で表した値。
pub const CELL: i32 = 25_000;
/// 1マスを工具の座標（g単位）で表した値。2の累乗なので 32bit の中で扱いやすい。
pub const G: i32 = 256;
/// 1m を 0.01mm 単位で表した値。
pub const METER: i32 = 100_000;
/// 1m を g単位で表した値。
pub const METER_G: i32 = 4 * G;
/// 計算タイルの1辺（マス）。
pub const TILE: usize = 32;
/// ボクセルブロックの1辺（マス）。
pub const BLOCK: i32 = 32;
/// 1m³ を「1マスの面積 × 0.01mm」の体積単位で表した値。
pub const M3: i64 = 16 * METER as i64;
/// 計算の刻み（毎秒）。
pub const TICK_HZ: u32 = 60;

/// g単位 → 0.01mm。32bit からあふれないよう、上位と下位に分けて掛ける。
#[inline]
pub const fn g_to_h(g: i32) -> i32 {
    (g >> 5) * 3125 + (((g & 31) * 3125) >> 5)
}

/// 0.01mm → g単位（切り捨て）。
#[inline]
pub const fn h_to_g(h: i32) -> i32 {
    h.div_euclid(3125) * 32 + h.rem_euclid(3125) * 32 / 3125
}

/// 整数の平方根（切り捨て）。GPU版と同じ手順にするため、組み込み関数を使わない。
#[inline]
pub const fn isqrt(v: u32) -> u32 {
    let mut rem = v;
    let mut res = 0u32;
    let mut bit = 1u32 << 30;
    while bit > rem {
        bit >>= 2;
    }
    while bit != 0 {
        if rem >= res + bit {
            rem -= res + bit;
            res = (res >> 1) + bit;
        } else {
            res >>= 1;
        }
        bit >>= 2;
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 平方根は切り捨てになる() {
        for v in (0..200_000u32).chain([u32::MAX, u32::MAX - 1, 65535 * 65535, 1 << 31]) {
            let r = isqrt(v) as u64;
            assert!(r * r <= v as u64 && (r + 1) * (r + 1) > v as u64, "{v}");
        }
    }

    #[test]
    fn 単位の変換で値がずれない() {
        for g in -200_000..200_000 {
            let exact = (g as i64 * 25_000).div_euclid(256);
            assert_eq!(g_to_h(g) as i64, exact);
        }
        assert_eq!(h_to_g(CELL * 7), 7 * G);
    }
}
