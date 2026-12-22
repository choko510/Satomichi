//! 置き場のまわりの高さを数字で出す。小物を置く場所を決めるときの確認用。
use sim_core::*;
fn main() {
    let (w, f) = worldgen::generate(Config::default());
    println!("yard {:?}", f.yard.map(|v| v as f32 / 1024.0));
    for z in (226..=286).step_by(3) {
        println!("z{z}: {}", (184..=226).step_by(2).map(|x| format!("{:5.1}", w.terrain.height_clamped(x * 4, z * 4) as f32 / 1e5)).collect::<Vec<_>>().join(""));
    }
}
