//! 土の計算の速さを測る。掘削、ベルト、盛土の流れを含む決まった作業を行い、
//! 時間と照合値を出す。速くする変更の前後で、照合値が変わらないことを確かめる。
use sim_core::*;
use std::time::Instant;

fn main() {
    let (mut w, feat) = worldgen::generate(Config::default());
    let (a, b) = (feat.places[0].start, feat.places[0].goal);
    let len = (((b[0] - a[0]).pow(2) + (b[1] - a[1]).pow(2)) as f64).sqrt();
    let at = |s: f64| {
        let k = s * METER_G as f64 / len;
        let p = |i: usize| a[i] as f64 + (b[i] - a[i]) as f64 * k;
        [p(0) as i32, (p(2) / METER as f64 * METER_G as f64) as i32, p(1) as i32]
    };
    let mut t = [0.0f64; 2];
    let mut worst = 0.0f64;
    let mut n = 0;
    for i in 0..2400u32 {
        let c = at(44.0 + i as f64 * 0.01);
        let g = METER_G;
        let shape = Shape::sphere([c[0], c[1] + g * 2 + ((i % 160) as i32 - 80) * 20, c[2] + ((i * 7 % 200) as i32 - 100) * 20], (g * 3 / 2) as u16);
        let o = at(12.0);
        let mut e = vec![TerrainEdit { tick: i, player: 0, machine: 0, seq: 0, kind: EditKind::Dig { shape, power: 900, sink: Sink::Conveyor } }];
        if i % 30 == 0 {
            e.push(TerrainEdit { tick: i, player: 0, machine: 0, seq: 1, kind: EditKind::Outlet { at: [o[0], o[1] + g * 5, o[2] + (i as i32 % 600 - 300) * 20] } });
        }
        let s = Instant::now();
        w.step(&e);
        let ms = s.elapsed().as_secs_f64() * 1000.0;
        if i >= 300 {
            t[0] += ms;
            worst = worst.max(ms);
            n += 1;
            t[1] += w.terrain.active_count() as f64;
        }
    }
    println!("平均 {:.3}ms 最大 {:.2}ms 動くタイル {:.0} 照合値 {:016x}", t[0] / n as f64, worst, t[1] / n as f64, w.checksum());
}
