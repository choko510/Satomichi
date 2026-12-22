//! 地形を陰影つきの画像（PPM）に書き出す。地形を調整するときの確認用。
use sim_core::*;
use std::io::Write;
fn main() {
    let out = std::env::args().nth(1).expect("出力先");
    let t0 = std::time::Instant::now();
    let (w, f) = worldgen::generate(Config::default());
    println!(
        "生成 {:?} / 動いているタイル {} / 木 {} / hash {:x}",
        t0.elapsed(),
        w.terrain.active_count(),
        f.trees.len(),
        w.checksum()
    );
    println!("start {:?} goal {:?} yard {:?}", f.start, f.goal, f.yard);
    let t = &w.terrain;
    let n = t.size;
    let mut img = Vec::with_capacity(n * n * 3);
    for z in 0..n as i32 {
        for x in 0..n as i32 {
            let i = t.idx(x, z);
            let dx = (t.height_clamped(x + 1, z) - t.height_clamped(x - 1, z)) as f32 / 50000.0;
            let dz = (t.height_clamped(x, z + 1) - t.height_clamped(x, z - 1)) as f32 / 50000.0;
            let l = ((0.6 + dx * 0.6 + dz * 0.5) / (1.0 + dx * dx + dz * dz).sqrt()).clamp(0.05, 1.0);
            let c: [f32; 3] = if t.soil[i] == 0 {
                [150., 145., 140.]
            } else {
                match t.kind(i) {
                    Kind::Forest => [90., 130., 80.],
                    Kind::Grass => [150., 190., 100.],
                    Kind::Dirt => [170., 130., 90.],
                    Kind::Muck => [160., 150., 140.],
                    Kind::Gravel => [200., 190., 170.],
                    Kind::Clay => [110., 140., 170.],
                    Kind::River => [120., 170., 220.],
                    Kind::Asphalt => [70., 70., 80.],
                }
            };
            let h = t.height(i);
            let contour = h / (5 * METER) != t.height_clamped(x + 1, z) / (5 * METER)
                || h / (5 * METER) != t.height_clamped(x, z + 1) / (5 * METER);
            for v in c {
                img.push((v * l * if contour { 0.7 } else { 1.25 }).min(255.0) as u8);
            }
        }
    }
    let mut file = std::fs::File::create(format!("{out}/map.ppm")).unwrap();
    writeln!(file, "P6 {n} {n} 255").unwrap();
    file.write_all(&img).unwrap();
    let m = worldgen::MACRO_N;
    let mut img = Vec::new();
    for j in 0..m {
        for i in 0..m {
            let g = |a: usize, b: usize| f.macro_h[b.min(m - 1) * m + a.min(m - 1)] as f32;
            let (dx, dz) = ((g(i + 1, j) - g(i, j)) / 8e5, (g(i, j + 1) - g(i, j)) / 8e5);
            let l = ((0.6 + dx * 0.6 + dz * 0.5) / (1.0 + dx * dx + dz * dz).sqrt()).clamp(0.0, 1.0);
            let h = g(i, j) / 1e5 / 700.0;
            for v in [h * 200. + 50., 160., 120.] {
                img.push((v * l * 1.3).clamp(0.0, 255.0) as u8);
            }
        }
    }
    let mut file = std::fs::File::create(format!("{out}/macro.ppm")).unwrap();
    writeln!(file, "P6 {m} {m} 255").unwrap();
    file.write_all(&img).unwrap();
    // 工事の線に沿った断面
    for x in (130..340).step_by(8) {
        print!("{}:{:.1} ", x, t.height_clamped(x * 4, 252 * 4) as f32 / 1e5);
    }
    println!();
}
