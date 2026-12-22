//! 整数だけで作る乱数とノイズ。どのPCでも同じ値になる。

/// 座標から作る乱数。
#[inline]
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed ^ 0x9E37_79B9;
    for v in [x as u32, y as u32, z as u32] {
        h ^= v.wrapping_mul(0x85EB_CA6B);
        h = h.rotate_left(13).wrapping_mul(0xC2B2_AE35);
        h ^= h >> 15;
    }
    h = (h ^ (h >> 16)).wrapping_mul(0x27D4_EB2F);
    h ^ (h >> 15)
}

/// 刻み番号と座標から作る乱数。
#[inline]
pub fn tick_hash(tick: u32, x: i32, z: i32, salt: u32) -> u32 {
    hash3(x, z, tick as i32, salt)
}

/// Q16 の 1.0。
pub const ONE: i64 = 65_536;

/// 5次の補間曲線（Q16）。
#[inline]
fn fade(t: i64) -> i64 {
    let t2 = t * t >> 16;
    let t3 = t2 * t >> 16;
    (t3 * ((t * (t * 6 - 15 * ONE) >> 16) + 10 * ONE)) >> 16
}

const GRAD: [(i64, i64); 16] = [
    (65536, 0),
    (60547, 25080),
    (46341, 46341),
    (25080, 60547),
    (0, 65536),
    (-25080, 60547),
    (-46341, 46341),
    (-60547, 25080),
    (-65536, 0),
    (-60547, -25080),
    (-46341, -46341),
    (-25080, -60547),
    (0, -65536),
    (25080, -60547),
    (46341, -46341),
    (60547, -25080),
];

/// 勾配ノイズ。`x`,`z`,`period` は同じ単位。結果は Q16 でおよそ -1〜1。
pub fn gnoise(x: i64, z: i64, period: i64, seed: u32) -> i64 {
    let (ix, iz) = (x.div_euclid(period), z.div_euclid(period));
    let fx = x.rem_euclid(period) * ONE / period;
    let fz = z.rem_euclid(period) * ONE / period;
    let g = |ox: i64, oz: i64| {
        let (gx, gz) = GRAD[(hash3((ix + ox) as i32, 0, (iz + oz) as i32, seed) >> 28) as usize];
        (gx * (fx - ox * ONE) + gz * (fz - oz * ONE)) >> 16
    };
    let (u, v) = (fade(fx), fade(fz));
    let lerp = |a: i64, b: i64, t: i64| a + ((b - a) * t >> 16);
    let n = lerp(lerp(g(0, 0), g(1, 0), u), lerp(g(0, 1), g(1, 1), u), v);
    n * 3 / 2
}

/// 重ね合わせノイズ（Q16、およそ -1〜1）。
pub fn fbm(x: i64, z: i64, period: i64, octaves: u32, seed: u32) -> i64 {
    let (mut sum, mut amp, mut total, mut p) = (0i64, ONE, 0i64, period);
    for o in 0..octaves {
        // 格子の向きがそろわないよう、段ごとにずらす
        let off = (o as i64) * 7919;
        sum += gnoise(x + off * 31, z - off * 17, p.max(1), seed.wrapping_add(o * 101)) * amp >> 16;
        total += amp;
        amp /= 2;
        p /= 2;
    }
    sum * ONE / total
}

/// 尾根のように尖るノイズ（Q16、0〜1）。
pub fn ridged(x: i64, z: i64, period: i64, octaves: u32, seed: u32) -> i64 {
    let (mut sum, mut amp, mut total, mut p, mut prev) = (0i64, ONE, 0i64, period, ONE);
    for o in 0..octaves {
        let off = (o as i64) * 5381;
        let n = (ONE - gnoise(x + off * 13, z + off * 29, p.max(1), seed.wrapping_add(o * 57)).abs()).max(0);
        let n = n * n >> 16;
        sum += (n * amp >> 16) * prev >> 16;
        total += amp;
        prev = n;
        amp /= 2;
        p /= 2;
    }
    sum * ONE / total
}

/// なめらかな段差（Q16）。
pub fn smoothstep(a: i64, b: i64, x: i64) -> i64 {
    let t = ((x - a) * ONE / (b - a)).clamp(0, ONE);
    (t * t >> 16) * (3 * ONE - 2 * t) >> 16
}
