//! 古い隧道の断面を、口のまわりだけ書き出す。
use sim_core::*;
fn main() {
    let path = "assets/baked/world.bin";
    let (w, f, _) = worldgen::recall(Config::default(), std::fs::read(path).ok());
    let p = &f.places[3];
    let m = p.mouths.unwrap();
    for i in m[0] - 8..m[0] + 20 {
        let (q, n) = (p.old[i], p.old[i + 1]);
        let (dx, dz) = ((n[0] - q[0]) as f32 / 1024.0, (n[1] - q[1]) as f32 / 1024.0);
        let y = q[2] as f32 / 1e5;
        let row: String = (-16..=16).map(|k| {
            let x = k as f32 * 0.25;
            let g = [(q[0] as f32 - dz * x * 1024.0) as i32, ((y + 1.2) * 1024.0) as i32, (q[1] as f32 + dx * x * 1024.0) as i32];
            if w.solid(g) { '#' } else { '.' }
        }).collect();
        let col: String = (0..24).map(|k| if w.solid([q[0] as i32, ((y + 0.1 + k as f32 * 0.25) * 1024.0) as i32, q[1] as i32]) { '#' } else { '.' }).collect();
        let h = w.terrain.height_clamped((q[0] / 256) as i32, (q[1] / 256) as i32) as f32 / 1e5;
        println!("{:4} ({:.0},{:.0}) 地表{:+.1}  横 {row}  縦 {col}", i as i32 - m[0] as i32, q[0] as f32 / 1024.0, q[1] as f32 / 1024.0, h - y);
    }
}
