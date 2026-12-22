//! CLAUDE.md の「必ず守るテスト」。

use sim_core::soil::*;
use sim_core::*;

fn flat(size: usize, height_m: i32, soil_m10: i32) -> World {
    let mut t = Terrain::new(size);
    t.bedrock.fill(height_m * METER);
    t.soil.fill((soil_m10 * METER / 10) as u32);
    t.meta.fill(pack(Kind::Dirt as u8, 0, 0, 0));
    World::from_terrain(Config { seed: 7, size: size as u32, collapse: CollapseMode::Standard }, t)
}

/// 左が低く、右に高さ 20m の崖がある地形。トンネルのテストに使う。
fn cliff() -> World {
    let mut w = flat(256, 10, 0);
    for z in 0..256 {
        for x in 100..200 {
            let i = w.terrain.idx(x, z);
            w.terrain.bedrock[i] = 30 * METER;
        }
    }
    w
}

fn edit(tick: u32, seq: u16, kind: EditKind) -> TerrainEdit {
    TerrainEdit { tick, player: 0, machine: 0, seq, kind }
}

fn m(v: f32) -> i32 {
    (v * METER_G as f32) as i32
}

fn check_total(w: &World, start: i64) {
    let l = &w.ledger;
    assert_eq!(w.loose_total(), start + l.loosened + l.imported, "土の総量");
    assert_eq!(l.rock * 13, l.loosened * 10 + l.rem, "ほぐし率");
}

/// いろいろな命令をまぜた記録。
fn script() -> Vec<TerrainEdit> {
    let mut v = vec![edit(0, 0, EditKind::Outlet { at: [m(8.0), m(12.0), m(30.0)] })];
    for t in 0..900u32 {
        let a = t as f32 * 0.11;
        let c = [m(23.0 + t as f32 * 0.012), m(12.3) + (a.sin() * 1500.0) as i32, m(30.0) + (a.cos() * 2000.0) as i32];
        let shape = Shape { half: [700, 0, 0], round: 1000, ax: [0, 0, 1024], az: [1024, 0, 0], center: c };
        v.push(edit(t, 1, EditKind::Dig { shape, power: 600, sink: Sink::Conveyor }));
        if t % 3 == 0 {
            let s = Shape::sphere([m(14.0) + (t as i32) * 3, m(9.5), m(45.0)], 1200);
            v.push(edit(t, 2, EditKind::Dig { shape: s, power: 512, sink: Sink::Bucket }));
        }
        if t % 200 > 150 {
            v.push(edit(t, 3, EditKind::Dump { at: [m(12.0), m(14.0), m(50.0)], radius: 900, amount: 90_000 }));
        }
        if t > 400 {
            let x = m(4.0) + (t as i32 - 400) * 20;
            v.push(edit(
                t,
                4,
                EditKind::Blade { at: [x, m(10.0), m(30.0)], dir: [1024, 0], half_width: 1900, grade: 0, cut: 1500 },
            ));
        }
        if t % 40 == 0 {
            v.push(edit(t, 5, EditKind::Shotcrete { at: c, radius: 2000 }));
        }
        if t > 600 && t % 6 == 0 {
            v.push(edit(
                t,
                6,
                EditKind::Pave {
                    at: [m(5.0) + (t as i32 - 600) * 40, m(10.1), m(20.0)],
                    dir: [1024, 0],
                    half: [2000, 300],
                    grade: 0,
                },
            ));
        }
    }
    v
}

fn play(w: &mut World, edits: &[TerrainEdit], ticks: std::ops::Range<u32>) {
    for t in ticks {
        let now: Vec<_> = edits.iter().filter(|e| e.tick == t).copied().collect();
        w.step(&now);
    }
}

#[test]
fn 土の総量が変わらず_ほぐし率も正確() {
    let mut w = cliff();
    let start = w.loose_total();
    let s = script();
    for t in 0..1200 {
        play(&mut w, &s, t..t + 1);
        if t % 50 == 0 {
            check_total(&w, start);
        }
    }
    check_total(&w, start);
    assert!(w.ledger.rock > 40 * M3, "十分に掘れている: {}", w.ledger.rock / M3);
}

#[test]
fn 安息角より急な斜面が残らない() {
    for kind in [Kind::Dirt, Kind::Muck, Kind::Gravel, Kind::Clay, Kind::River] {
        let mut w = flat(128, 5, 0);
        for z in 58..70 {
            for x in 58..70 {
                let i = w.terrain.idx(x, z);
                w.terrain.soil[i] = 6 * METER as u32;
                w.terrain.meta[i] = pack(kind as u8, 0, 0, 0);
                w.terrain.mark(x, z);
            }
        }
        let start = w.loose_total();
        let mut n = 0;
        while w.terrain.active_count() > 0 {
            w.step(&[]);
            n += 1;
            assert!(n < 20_000, "{kind:?} が止まらない");
        }
        check_total(&w, start);
        let t = &w.terrain;
        for z in 1..127 {
            for x in 1..127 {
                let i = t.idx(x, z);
                if t.soil[i] < 64 {
                    continue;
                }
                for (k, (dx, dz)) in flow::DIRS.iter().enumerate() {
                    let d = t.height(i) - t.height(t.idx(x + dx, z + dz));
                    // 角度の表に、割り算の切り捨て（0.32mm）だけを足した値
                    let lim = if k < 4 { REPOSE[kind as usize] + 16 } else { REPOSE[kind as usize] * 1414 / 1000 + 32 };
                    assert!(d <= lim, "{kind:?} {x},{z}: {d} > {lim}");
                }
            }
        }
    }
}

/// 根の張った森の上でも、積んだずりは、ずりの角度で止まる。
#[test]
fn 森に積んだずりも安息角で止まる() {
    let mut w = flat(256, 5, 1);
    for m in &mut w.terrain.meta {
        *m = pack(Kind::Forest as u8, 0, 0, 0);
    }
    w.conveyor.queue = 300 * M3 as u64;
    w.ledger.loosened += 300 * M3;
    w.step(&[edit(0, 0, EditKind::Outlet { at: [m(32.0), m(10.0), m(32.0)] })]);
    let mut n = 0;
    while w.terrain.active_count() > 0 || w.conveyor.queue > 0 {
        w.step(&[]);
        n += 1;
        assert!(n < 20_000);
    }
    // 山のふもとの1マスをのぞき、すべての斜面がずりの角度以下
    let t = &w.terrain;
    for z in 1..255 {
        for x in 1..255 {
            let i = t.idx(x, z);
            if t.soil[i] > METER as u32 + METER as u32 / 5 {
                assert_eq!(t.kind(i), Kind::Muck);
                let d = t.height(i) - t.height(t.idx(x + 1, z));
                assert!(d <= REPOSE[Kind::Muck as usize] + 16, "{x},{z}: {d}");
            }
        }
    }
}

#[test]
fn 静止したタイルは計算から外れる() {
    let mut w = flat(256, 5, 10);
    w.step(&[edit(
        0,
        0,
        EditKind::Dig { shape: Shape::sphere([m(20.0), m(6.0), m(20.0)], 1500), power: 4000, sink: Sink::Bucket },
    )]);
    assert!(w.terrain.active_count() > 0);
    for _ in 0..3000 {
        w.step(&[]);
    }
    assert_eq!(w.terrain.active_count(), 0);
    let before = w.terrain.checksum();
    w.step(&[]);
    assert_eq!(before, w.terrain.checksum());
}

#[test]
fn 同じ命令からは毎回同じ地形になる() {
    let s = script();
    let (mut a, mut b) = (cliff(), cliff());
    play(&mut a, &s, 0..1000);
    // 渡す順番を逆にしても、番号順に実行される
    let rev: Vec<_> = s.iter().rev().copied().collect();
    play(&mut b, &rev, 0..1000);
    assert_eq!(a.checksum(), b.checksum());
}

#[test]
fn 保存して読み込んだ後も続きが一致する() {
    let s = script();
    let mut a = cliff();
    play(&mut a, &s, 0..500);
    let bytes = a.save();
    let mut b = World::load(&bytes, cliff().terrain).unwrap();
    assert_eq!(a.checksum(), b.checksum());
    play(&mut a, &s, 500..1000);
    play(&mut b, &s, 500..1000);
    assert_eq!(a.checksum(), b.checksum());
    assert_eq!(a.save(), b.save());
}

#[test]
fn 壊れた保存データは読み込みを断る() {
    let bytes = cliff().save();
    assert!(World::load(&bytes[..bytes.len() - 1], cliff().terrain).is_err());
    assert!(World::load(b"SATOM000", cliff().terrain).is_err());
}

#[test]
fn 横に掘ると坑道になり_上の地表は残る() {
    let mut w = cliff();
    for t in 0..600u32 {
        let c = [m(23.0) + t as i32 * 14, m(12.0), m(30.0)];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 1400), power: 1500, sink: Sink::Conveyor })]);
    }
    let (x, z) = (4 * 29, 4 * 30);
    assert_eq!(w.terrain.height_clamped(x, z), 30 * METER, "上の地表");
    assert!(w.voxels.get(x, 12 * 4, z) < 0, "中は空間");
    let g = w.ground(x, z, 12 * METER);
    assert!((g - (12 * METER - g_to_h(1400))).abs() < 2_000, "坑内の床: {g}");
}

#[test]
fn もろい場所は支えがないと崩れ_吹き付ければ崩れない() {
    let run = |spray: bool| {
        let mut w = cliff();
        w.geology.layers.fill(geology::Rock::Fault as u8);
        let start = w.loose_total();
        let (mut warned, mut fell) = (false, false);
        for t in 0..2400u32 {
            let k = (t / 4) as i32;
            let c = [m(23.0) + (k * 30).min(m(12.0)), m(11.6), m(30.0) + ((t as f32 * 0.3).sin() * 2600.0) as i32];
            let mut e =
                vec![edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 1300), power: 2500, sink: Sink::Conveyor })];
            if spray {
                e.push(edit(t, 1, EditKind::Shotcrete { at: c, radius: 2300 }));
            }
            w.step(&e);
            for ev in w.events.drain(..) {
                match ev {
                    SimEvent::Warn { .. } => warned = true,
                    SimEvent::Collapse { .. } => {
                        assert!(warned, "予告なしに崩れた");
                        fell = true;
                    }
                    SimEvent::Opened { .. } => {}
                }
            }
        }
        check_total(&w, start);
        fell
    };
    assert!(run(false), "支えなしなら崩れる");
    assert!(!run(true), "吹き付ければ崩れない");
}

#[test]
fn 舗装は面をならし_高さを記録する() {
    let mut w = flat(128, 5, 3);
    let start = w.loose_total();
    for t in 0..60u32 {
        w.step(&[edit(
            t,
            0,
            EditKind::Pave {
                at: [m(6.0) + t as i32 * 100, m(5.4), m(16.0)],
                dir: [1024, 0],
                half: [2560, 300],
                grade: 0,
            },
        )]);
    }
    check_total(&w, start);
    let i = w.terrain.idx(4 * 9, 4 * 16);
    assert_eq!(w.terrain.height(i), g_to_h(m(5.4)));
    assert_eq!(w.terrain.kind(i), Kind::Asphalt);
    assert!(w.paved.len() > 500);
}
