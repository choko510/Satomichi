//! 作った地形を、陰影と等高線の絵にする（調べもの用）。
//! 使い方: cargo run --release -p sim_core --example map -- 出力.ppm [x0 z0 幅m]
use sim_core::{Config, METER, soil::Kind, worldgen};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let v: Vec<i32> = a.iter().skip(1).filter_map(|s| s.parse().ok()).collect();
    let (x0, z0, w) = (v.first().copied().unwrap_or(0) * 4, v.get(1).copied().unwrap_or(0) * 4, v.get(2).copied().unwrap_or(1024) * 4);
    let t0 = std::time::Instant::now();
    let (world, f) = worldgen::generate(Config::default());
    println!("{:.1}秒 木{} 家{} 流れ{}マス", t0.elapsed().as_secs_f32(), f.trees.len(), f.houses.len(), world.terrain.bed.len());
    let t = &world.terrain;
    let n = 1280;
    let mut img = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let (x, z) = (x0 + i * w / n, z0 + j * w / n);
            let h = |dx: i32, dz: i32| t.height_clamped(x + dx, z + dz) as f32 / METER as f32;
            let (gx, gz) = ((h(2, 0) - h(-2, 0)), (h(0, 2) - h(0, -2)));
            let l = (0.75 - gx * 0.45 - gz * 0.45) / (1.0 + gx * gx + gz * gz).sqrt();
            let c = t.idx(x.clamp(0, t.size as i32 - 1), z.clamp(0, t.size as i32 - 1));
            let steep = (gx * gx + gz * gz).sqrt();
            let base = match t.kind(c) { Kind::River => [90, 140, 190], Kind::Asphalt => [60, 60, 70], Kind::Gravel => [200, 190, 170], Kind::Grass => [150, 180, 90], Kind::Clay => [120, 150, 150], Kind::Dirt => [170, 140, 100], _ => if t.soil[c] < 12_000 { [150, 145, 140] } else { [80, 120, 70] } };
            let m = h(0, 0);
            let line = if (m / 5.0).floor() != (h(0, 1).min(h(1, 0)) / 5.0).floor() { 0.7 } else { 1.0 };
            let _ = steep;
            img.extend(base.map(|b| (b as f32 * (0.35 + l.max(0.0)) * line).min(255.0) as u8));
        }
    }
    let mut dot = |x: i64, z: i64, c: [u8; 3], r: i32| {
        let (i, j) = (((x / 256) as i32 - x0) * n / w, ((z / 256) as i32 - z0) * n / w);
        for b in -r..=r { for a in -r..=r { if (0..n).contains(&(i + a)) && (0..n).contains(&(j + b)) { let k = ((j + b) * n + i + a) as usize * 3; img[k..k + 3].copy_from_slice(&c); } } }
    };
    for p in &f.places {
        for q in p.line.windows(2) { for k in 0..12 { dot(q[0][0] + (q[1][0] - q[0][0]) * k / 12, q[0][1] + (q[1][1] - q[0][1]) * k / 12, [230, 60, 40], 1); } }
        for q in &p.old { dot(q[0], q[1], [250, 200, 60], 0); }
        if let Some(m) = p.mouths { for k in m { let q = p.old[k]; dot(q[0], q[1], [255, 0, 255], 4); println!("口 {}m ({},{},{:.1})", k, q[0] / 1024, q[1] / 1024, q[2] as f64 / 1e5); } }
        dot(p.start[0], p.start[1], [255, 40, 40], 5);
        dot(p.goal[0], p.goal[1], [40, 80, 255], 5);
        dot(p.yard[0], p.yard[1], [255, 220, 40], 5);
        let q = |v: [i64; 3]| format!("({},{},{:.1})", v[0] / 1024, v[1] / 1024, v[2] as f64 / 1e5);
        println!("{} 起点{} 終点{} 置き場{}", p.name, q(p.start), q(p.goal), q(p.yard));
        let s: Vec<String> = p.line.iter().step_by((p.line.len() / 14).max(1)).map(|v| {
            let (x, z) = ((v[0] / 256) as i32, (v[1] / 256) as i32);
            let g = |dx: i32| (t.height_clamped(x + dx * 4, z) as f64 - v[2] as f64) / 1e5;
            format!("{}:{:.0}/{:+.0} {:+.0} {:+.0}", v[1] / 1024, v[2] as f64 / 1e5, g(-8), g(0), g(8))
        }).collect();
        println!("  z:高さ/左8m 真ん中 右8m（道の高さとの差） {}", s.join("  "));
    }
    if let Ok(s) = std::env::var("AT") {
        for q in s.split(' ') {
            let v: Vec<i32> = q.split(',').map(|a| a.parse().unwrap()).collect();
            println!("({},{}) {:.1}", v[0], v[1], t.height_clamped(v[0] * 4, v[1] * 4) as f32 / 1e5);
        }
    }
    let mut out = format!("P6 {n} {n} 255\n").into_bytes();
    out.extend(img);
    std::fs::write(&a[0], out).unwrap();
}
