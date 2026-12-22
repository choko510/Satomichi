//! 道の近くの急な斜面を探す。法面を置く場所を決めるときの確認用。
use sim_core::*;
fn main() {
    let (w, f) = worldgen::generate(Config::default());
    let t = &w.terrain;
    let h = |x: f32, z: f32| t.height_clamped((x * 4.0) as i32, (z * 4.0) as i32) as f32 / 1e5;
    for (r, road) in f.roads.iter().enumerate() {
        println!("道{r} 半幅{} 点{}", road.half as f32 / 1024.0, road.points.len());
        let p: Vec<[f32; 3]> = road.points.iter().map(|p| [p[0] as f32 / 1024.0, p[2] as f32 / 1e5, p[1] as f32 / 1024.0]).collect();
        for i in (0..p.len() - 1).step_by(3) {
            let (a, b) = (p[i], p[i + 1]);
            let l = ((b[0] - a[0]).powi(2) + (b[2] - a[2]).powi(2)).sqrt().max(0.01);
            let s = [-(b[2] - a[2]) / l, (b[0] - a[0]) / l];
            let row = |k: f32| [4.0, 6.0, 9.0, 13.0, 18.0, 24.0].map(|d| format!("{:+.1}", h(a[0] + s[0] * d * k, a[2] + s[1] * d * k) - a[1])).join(" ");
            println!("{i:3} ({:.0},{:.0}) y{:.1}  +側 {}  -側 {}", a[0], a[2], a[1], row(1.0), row(-1.0));
        }
    }
    println!("置き場の裏（x ごと、z=228..284）");
    for z in (224..=288).step_by(8) {
        println!("z{z}: {}", (196..=250).step_by(3).map(|x| format!("{:.0}", h(x as f32, z as f32))).collect::<Vec<_>>().join(" "));
    }
}
