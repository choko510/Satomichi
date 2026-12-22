fn main() {
    let (w, f) = sim_core::worldgen::generate(sim_core::Config::default());
    let h = |x: f32, z: f32| w.terrain.height_clamped((x * 4.0) as i32, (z * 4.0) as i32) as f32 / 1e5;
    let m = |p: &[i64; 3]| (p[0] as f32 / 1024.0, p[1] as f32 / 1024.0, p[2] as f32 / 1e5);
    let which: usize = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(2);
    println!("支流");
    for p in f.stream.iter().step_by(4) {
        let (x, z, y) = m(p);
        let s: String = (-6..=6).map(|k| format!(" {:5.1}", h(x, z + k as f32 * 5.0) - y)).collect();
        println!("{x:.0},{z:.0} 水{y:.1} 南北に-30..30:{s}");
    }
    let l: Vec<_> = f.places[which].line.iter().map(m).collect();
    println!("道 {}", f.places[which].name);
    let mut s = 0.0;
    for w2 in l.windows(2) {
        let (a, b) = (w2[0], w2[1]);
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let d = (dx * dx + dz * dz).sqrt().max(0.01);
        let (rx, rz) = (-dz / d, dx / d);
        let t: String = [-12.0f32, -8.0, -5.0, -3.0, -1.5, 0.0, 1.5, 3.0, 5.0, 8.0, 12.0].iter().map(|o| format!(" {:5.1}", h(a.0 + rx * o, a.1 + rz * o) - a.2)).collect();
        println!("{s:5.0}m ({:.0},{:.0}) 高{:.1} 左12..右12:{t}", a.0, a.1, a.2);
        s += d;
    }
}
