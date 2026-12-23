//! 天井の調べ直し（30刻みごと）の重さを、もろい岩の坑道で測る。照合値で、結果が変わらないことも確かめる。
use sim_core::*;
use std::time::Instant;

fn main() {
    let mut t = Terrain::new(512);
    t.bedrock.fill(40 * METER);
    t.meta.fill(soil::pack(Kind::Dirt as u8, 0, 0, 0));
    let mut w = World::from_terrain(Config { seed: 7, size: 512, collapse: CollapseMode::Standard }, t);
    w.geology.layers.fill(geology::Rock::Fault as u8);
    let m = |v: f32| (v * METER_G as f32) as i32;
    let (mut turn, mut rest) = (Vec::new(), Vec::new());
    for i in 0..3000u32 {
        let c = [m(20.0 + i as f32 * 0.025), m(12.0) + ((i * 37 % 90) as i32 - 40) * 25, m(60.0) + ((i * 7 % 200) as i32 - 100) * 25];
        let kind = EditKind::Dig { shape: Shape::sphere(c, 2300), power: 2600, sink: Sink::Conveyor };
        let s = Instant::now();
        w.step(&[TerrainEdit { tick: i, player: 0, machine: 0, seq: 0, kind }]);
        if i % 30 == 0 { &mut turn } else { &mut rest }.push(s.elapsed().as_secs_f64() * 1000.0);
    }
    for (name, v) in [("調べる刻み", &mut turn), ("ほかの刻み", &mut rest)] {
        v.sort_by(f64::total_cmp);
        println!("{name} 平均 {:.3}ms 中央 {:.3}ms 最大 {:.2}ms", v.iter().sum::<f64>() / v.len() as f64, v[v.len() / 2], v[v.len() - 1]);
    }
    println!("弱い所 {} 照合値 {:016x}", w.ceiling.weak.len(), w.checksum());
}
