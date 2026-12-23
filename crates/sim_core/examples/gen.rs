//! 地形を作る時間と、とっておいた地形を読む時間を比べる。ファイル名を渡すと、とっておく地形をそこへ書く。
use sim_core::{Config, worldgen};
use std::time::Instant;

fn main() {
    let lap = |what: &str, t: Instant| println!("{what} {:.3}秒", t.elapsed().as_secs_f32());
    let t = Instant::now();
    let (a, _, kept) = worldgen::recall(Config::default(), None);
    lap("作る", t);
    let kept = kept.unwrap();
    println!("大きさ {}KB", kept.len() / 1024);
    if let Some(path) = std::env::args().nth(1) {
        std::fs::write(path, &kept).expect("地形を書く");
    }
    for _ in 0..3 {
        let copy = Some(kept.clone());
        let t = Instant::now();
        let (b, _, none) = worldgen::recall(Config::default(), copy);
        lap("読む", t);
        println!("照合 {:016x} {:016x} {}", a.checksum(), b.checksum(), none.is_none());
    }
}
