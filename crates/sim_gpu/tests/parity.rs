//! CPU版とGPU版が完全に一致すること。許容誤差は設けない。
//! つながっているGPUを（RTX も内蔵 Radeon も）すべて調べる。

use sim_core::noise::hash3;
use sim_core::soil::*;
use sim_core::*;
use sim_gpu::*;

/// 段差、くぼみ、いろいろな土がまざった、流れやすい地形。
fn rough(size: usize, seed: u32) -> Terrain {
    let mut t = Terrain::new(size);
    for z in 0..size as i32 {
        for x in 0..size as i32 {
            let i = t.idx(x, z);
            let big = noise::fbm(x as i64, z as i64, 40, 4, seed);
            let h = hash3(x, z, 0, seed);
            t.bedrock[i] =
                50 * METER + (big * 20 * METER as i64 >> 16) as i32 + if x % 50 > 40 { 90 * METER } else { 0 };
            t.soil[i] = if h.is_multiple_of(5) { 0 } else { (h >> 8) % (4 * METER as u32) };
            t.meta[i] = pack((h % 8) as u8, (h >> 4) as u8, (h >> 12) as u8, (h >> 20) as u8);
        }
    }
    // 32bit の掛け算があふれる厚さ（約168m）をこえた土の柱
    for k in 0..24 {
        let i = t.idx(20 + k % 6 * 25, 20 + k / 6 * 40);
        (t.bedrock[i], t.soil[i]) = (900 * METER, (150 + 6 * k as u32) * METER as u32);
    }
    t.active.fill(true);
    t
}

fn gpus() -> Vec<Gpu> {
    let want = std::env::var("WGPU_ADAPTER_NAME").ok().map(|s| s.to_lowercase());
    let list: Vec<_> = adapters()
        .iter()
        .filter(|a| want.as_ref().is_none_or(|w| a.get_info().name.to_lowercase().contains(w)))
        .map(Gpu::open)
        .collect();
    assert!(!list.is_empty(), "GPUが見つかりません");
    list
}

/// CPU版の答えを1回だけ計算し、すべてのGPUと比べる。
fn check_flow(seed: u32) {
    let start = rough(192, seed);
    let mut t = start.clone();
    let mut s = flow::FlowScratch::default();
    let mut want = Vec::new();
    let rounds = [1u32, 7, 120, 400];
    for round in rounds {
        for _ in 0..round {
            flow::step(&mut t, &mut s);
        }
        want.push((t.soil.clone(), t.meta.clone()));
    }
    for gpu in gpus() {
        println!("GPU: {}", gpu.name);
        let g = GpuTerrain::new(&gpu, &start);
        for (round, (soil, meta)) in rounds.iter().zip(&want) {
            g.step(*round);
            let (a, b) = g.read();
            assert!(a == *soil, "{} 土の厚さが違う（{round}回）", gpu.name);
            assert!(b == *meta, "{} 属性が違う（{round}回）", gpu.name);
        }
    }
}

#[test]
fn 流れの計算がすべてのgpuで一致する_1() {
    check_flow(1);
}

#[test]
fn 流れの計算がすべてのgpuで一致する_2() {
    check_flow(2);
}

#[test]
fn 工具の距離がすべてのgpuで一致する() {
    for gpu in gpus() {
        for k in 0..24 {
            let r = |i: i32, m: u32| (hash3(k, i, 0, 99) % m) as i32;
            // 整数の回転（3:4:5 の直角三角形を使い、軸の長さを 1024 に近く保つ）
            let axes: [([i16; 3], [i16; 3]); 4] = [
                ([1024, 0, 0], [0, 0, 1024]),
                ([614, 0, 819], [-819, 0, 614]),
                ([819, 614, 0], [0, 0, 1024]),
                ([0, 1024, 0], [614, 0, -819]),
            ];
            let (ax, az) = axes[(k % 4) as usize];
            let shape = Shape {
                center: [400_000 + r(1, 2000), 12_000 + r(2, 2000), 90_000 + r(3, 2000)],
                ax,
                az,
                half: [r(4, 1500) as u16, r(5, 1500) as u16, r(6, 1500) as u16],
                round: r(7, 1400) as u16,
            };
            let n = 32;
            let origin = shape.center.map(|c| c / G - 16);
            let start: Vec<i32> = (0..n * n * n).map(|i| r(i + 10, 255) - 127).collect();
            let got = carve(&gpu, &shape, origin, n as u32, &start);
            let ay = shape.ay();
            for y in 0..n {
                for z in 0..n {
                    for x in 0..n {
                        let i = ((y * n + z) * n + x) as usize;
                        let p = [
                            (origin[0] + x) * G - shape.center[0],
                            (origin[1] + y) * G - shape.center[1],
                            (origin[2] + z) * G - shape.center[2],
                        ];
                        assert_eq!(got[i], start[i].min(shape.sdf(p, ay) / 8), "{} 形{k} {x},{y},{z}", gpu.name);
                    }
                }
            }
        }
    }
}
