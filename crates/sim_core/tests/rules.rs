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

/// 崩れたあとの空間の真ん中に、岩のかたまりが浮いて残らない。
#[test]
fn 崩れた空間の中に岩が残らない() {
    let mut w = cliff();
    w.geology.layers.fill(geology::Rock::Fault as u8);
    let mut fell = Vec::new();
    for t in 0..2400u32 {
        let k = (t / 4) as i32;
        let c = [m(23.0) + (k * 30).min(m(12.0)), m(11.6), m(30.0) + ((t as f32 * 0.3).sin() * 2600.0) as i32];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 1300), power: 2500, sink: Sink::Conveyor })]);
        for ev in &w.events {
            if let SimEvent::Collapse { at, .. } = ev {
                // 落ちた範囲の中心は、必ず空いている
                let q = [at[0], at[1] + G, at[2]].map(|v| v.div_euclid(G));
                assert!(w.voxels.get(q[0], q[1], q[2]) < 0, "{q:?}");
                fell.push(*at);
            }
        }
    }
    assert!(!fell.is_empty());
}

/// 崩れた土の上を舗装しても、土の量が合う（崩れた土は、もうほぐれている）。
#[test]
fn 崩れた土を舗装しても総量が合う() {
    let mut w = cliff();
    for t in 0..600u32 {
        let c = [m(23.0) + t as i32 * 14, m(12.0), m(30.0)];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 1400), power: 1500, sink: Sink::Conveyor })]);
    }
    // 床に、崩れた土が 30cm 積もった状態を作る
    let start = w.loose_total();
    for x in 4 * 26..4 * 30 {
        for z in 4 * 29..4 * 31 {
            let f = w.ground(x, z, 12 * METER);
            let top = f + 30_000;
            for y in f.div_euclid(CELL) - 1..=top.div_euclid(CELL) + 2 {
                let c = w.voxels.get(x, y, z) as i32;
                let v = ((top - y * CELL) / (CELL / voxel::C_CELL)).clamp(-127, 127);
                if v > c {
                    w.ledger.rubble += (voxel::air(c) - voxel::air(v)) as i64;
                    w.voxels.set(x, y, z, v as i8, voxel::surf::RUBBLE);
                }
            }
        }
    }
    let (rubble, rock) = (w.ledger.rubble, w.ledger.rock);
    assert!(rubble > 0);
    let floor = w.ground(4 * 28, 4 * 30, 12 * METER);
    let at = [m(28.0), h_to_g(floor - 15_000), m(30.0)];
    w.step(&[edit(600, 0, EditKind::Pave { at, dir: [1024, 0], half: [500, 900], grade: 0 })]);
    assert!(w.ledger.rubble < rubble, "けずった分が、崩れた土から引かれる");
    assert_eq!(w.ledger.rock, rock, "岩を掘ったことにはならない");
    assert_eq!(w.loose_total(), start + rubble, "総量");
}

/// 崩れた土が積もった坑道の天井が地表まで抜けたら、その土は地表の土になる。
#[test]
fn 崩れた土は天井が抜けると地表の土になる() {
    let mut w = cliff();
    for t in 0..600u32 {
        let c = [m(23.0) + t as i32 * 14, m(12.0), m(30.0)];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 1400), power: 1500, sink: Sink::Conveyor })]);
    }
    let (x, z) = (4 * 28, 4 * 30);
    let f = w.ground(x, z, 12 * METER);
    let top = f + METER;
    for y in f.div_euclid(CELL)..=top.div_euclid(CELL) + 2 {
        let c = w.voxels.get(x, y, z) as i32;
        let v = ((top - y * CELL) / (CELL / voxel::C_CELL)).clamp(-127, 127);
        let n = (voxel::air(c) - voxel::air(v)) as i64;
        if v > c && n > 0 {
            w.ledger.rubble += n;
            w.voxels.set(x, y, z, v as i8, voxel::surf::RUBBLE);
        }
    }
    let (start, l) = (w.loose_total(), w.ledger);
    // その列の上の岩を、地表から掘り下げる
    for t in 600..2600u32 {
        let c = [m(28.0), m(30.0) - (t as i32 - 600) * 10, m(30.0)];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 900), power: 4000, sink: Sink::Conveyor })]);
        if w.ledger.rubble < l.rubble {
            break;
        }
    }
    let i = w.terrain.idx(x, z);
    assert!(w.terrain.height(i) < 20 * METER, "地表まで抜けた");
    assert!((w.terrain.bedrock[i] - f).abs() < CELL, "もとの床が岩の上面になる: {} {f}", w.terrain.bedrock[i]);
    assert!(w.ledger.rubble < METER as i64 / 10, "坑内の崩れた土は残らない: {}", w.ledger.rubble);
    assert_eq!(w.loose_total(), start + w.ledger.loosened - l.loosened, "総量");
}

/// もろい岩の坑道を掘り、本物の崩落で床に土を積もらせる。はじめの床の高さも返す。
fn fallen() -> (World, std::collections::BTreeMap<(i32, i32), i32>) {
    let mut w = cliff();
    w.geology.layers.fill(geology::Rock::Fault as u8);
    // 掘り終えるまでは崩さない
    w.cfg.collapse = CollapseMode::Sandbox;
    for t in 0..1600u32 {
        let c = [m(23.0) + t as i32 / 4 * 30, m(11.6), m(30.0) + ((t as f32 * 0.3).sin() * 2600.0) as i32];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 1300), power: 2500, sink: Sink::Conveyor })]);
    }
    let floor = (4 * 24..4 * 36)
        .flat_map(|z| (4 * 25..4 * 36).map(move |x| (x, z)))
        .filter_map(|(x, z)| Some(((x, z), w.voxels.floor_below(x, 4 * 11 + 2, z, 40)?)))
        .collect();
    w.cfg.collapse = CollapseMode::Standard;
    let mut fell = 0;
    while fell < 9 && w.tick < 4000 {
        w.step(&[]);
        fell += w.events.iter().filter(|e| matches!(e, SimEvent::Collapse { .. })).count();
    }
    assert!(fell >= 9, "崩落 {fell}回");
    (w, floor)
}

/// 坑内に積もった崩れた土の量は、マスごとの量の合計といつも同じ。
fn check_rubble(w: &World) {
    let sum: i64 = w.voxels.blocks.values().flat_map(|b| b.c.iter().zip(&b.surf)).map(|(c, s)| voxel::surf::rubble_in(*c as i32, *s) as i64).sum();
    assert_eq!(w.ledger.rubble, sum, "崩れた土の量");
}

/// 崩れた土の下の岩は、天井が抜けても、舗装しても、土に化けない。
#[test]
fn 崩れた土の下の岩は岩のまま() {
    let (mut w, floor) = fallen();
    let start = w.loose_total() - w.ledger.loosened - w.ledger.imported;
    let t0 = w.tick;
    let (mut n, mut worst) = (0, 0);
    for t in t0..t0 + 2400 {
        let c = [m(28.0), m(30.0) - (t - t0) as i32 * 9, m(30.0)];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 1100), power: 4000, sink: Sink::Conveyor })]);
        for e in &w.events {
            let SimEvent::Opened { at } = e else { continue };
            let (x, z) = (at[0] / G, at[2] / G);
            let i = w.terrain.idx(x, z);
            let Some(f) = floor.get(&(x, z)).filter(|_| w.terrain.soil[i] > 20_000) else { continue };
            n += 1;
            worst = worst.max((f - w.terrain.bedrock[i]).abs());
        }
        if n > 20 {
            break;
        }
    }
    assert!(n > 20, "抜けた列 {n}");
    assert!(worst < 5_000, "もとの床との差 {worst}");
    check_total(&w, start);
}

/// 掘る、崩れる、吹き付ける、舗装する、地表まで抜く。どの順でも、崩れた土の帳簿とマスの中身がずれない。
#[test]
fn 崩れた土の量がマスの合計と合う() {
    let (mut w, _) = fallen();
    let start = w.loose_total() - w.ledger.loosened - w.ledger.imported;
    let t0 = w.tick;
    check_rubble(&w);
    assert!(w.ledger.rubble > M3, "崩れた土がある");
    for t in t0..t0 + 3000 {
        let k = (t - t0) as i32;
        let a = k as f32 * 0.37;
        let c = [m(25.0) + k % 700 * 15, m(11.0) + (a.sin() * 900.0) as i32, m(30.0) + (a.cos() * 2400.0) as i32];
        let kind = match k / 100 % 5 {
            0 | 3 => EditKind::Dig { shape: Shape::sphere(c, 700), power: 500, sink: Sink::Conveyor },
            1 => EditKind::Shotcrete { at: c, radius: 2000 },
            2 => {
                let y = w.ground(c[0] / G, c[2] / G, 12 * METER);
                EditKind::Pave { at: [c[0], h_to_g(y) + k % 7 * 60 - 200, c[2]], dir: [1024, 0], half: [900, 300], grade: 0 }
            }
            _ => EditKind::Dig { shape: Shape::sphere([c[0], m(30.0) - k * 7, c[2]], 1200), power: 4000, sink: Sink::Conveyor },
        };
        w.step(&[edit(t, 0, kind)]);
        if k % 20 == 0 {
            check_rubble(&w);
            check_total(&w, start);
        }
    }
    check_rubble(&w);
    // 保存しても、マスごとの割合が残る
    let mut b = World::load(&w.save(), cliff().terrain).unwrap();
    b.geology.layers.fill(geology::Rock::Fault as u8);
    check_rubble(&b);
    assert_eq!(w.checksum(), b.checksum());
}

/// バケットの土は重機に付いている。別の人が乗り換えても、続きを下ろせる。
#[test]
fn バケットの土は乗り換えても残る() {
    let mut w = flat(64, 5, 20);
    let at = [m(8.0), m(7.0), m(8.0)];
    let mut e = edit(0, 0, EditKind::Dig { shape: Shape::sphere(at, 700), power: 4000, sink: Sink::Bucket });
    (e.player, e.machine) = (1, 3);
    w.step(&[e]);
    let have = w.buckets[&3];
    assert!(have > 0);
    let mut e = edit(1, 0, EditKind::Dump { at, radius: 900, amount: 100 });
    (e.player, e.machine) = (2, 3);
    w.step(&[e]);
    assert_eq!(w.buckets[&3], have - 100);
}

/// 現場を移るとき、ベルトに残った土は前の現場に落ち、新しい出口からは出てこない。
#[test]
fn 残った土は前の現場に落ちる() {
    let mut w = flat(256, 5, 20);
    let (old, new) = ([m(8.0), m(12.0), m(8.0)], [m(50.0), m(12.0), m(50.0)]);
    w.step(&[edit(0, 0, EditKind::Outlet { at: old })]);
    w.conveyor.queue = 60_000_000;
    let start = w.loose_total();
    w.step(&[edit(1, 0, EditKind::Flush), edit(1, 1, EditKind::Outlet { at: new })]);
    assert_eq!(w.conveyor.queue, 0);
    for _ in 0..300 {
        w.step(&[]);
    }
    assert_eq!(w.loose_total(), start);
    assert!(w.terrain.height_clamped(32, 32) > 7 * METER + METER / 10);
    assert_eq!(w.terrain.height_clamped(200, 200), 7 * METER);
}

/// とても厚い土でも、流れの計算があふれず、総量が合う。
#[test]
fn 厚さ200mの土でも総量が変わらない() {
    let soil = 200 * METER as u32;
    let f = flow::outflow(900 * METER, soil, 0, [0; 8]);
    let sum: u32 = f.iter().sum();
    assert!(sum <= soil && sum > soil / 10 * 9, "{sum} / {soil}");
}

/// 薄い天井が抜けて積もった土の中に、見えない空洞が残らない。
#[test]
fn 天井が抜けたあとの土に空洞が残らない() {
    let mut t = Terrain::new(128);
    t.bedrock.fill(5 * METER);
    t.soil.fill(2 * METER as u32);
    t.meta.fill(pack(Kind::Dirt as u8, 0, 0, 0));
    let mut w = World::from_terrain(Config { seed: 7, size: 128, collapse: CollapseMode::Sandbox }, t);
    for z in 40..80 {
        for x in 0..40 {
            let i = w.terrain.idx(x, z);
            w.terrain.bedrock[i] = 0;
            w.terrain.soil[i] = 0;
        }
    }
    for t in 0..900u32 {
        // 岩の中を横に掘り、だんだん上へ寄せて天井を薄くする
        let c = [m(10.0) + (t as i32 * 12), m(3.2) + t as i32 * 3, m(15.0)];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 1100), power: 3000, sink: Sink::Conveyor })]);
    }
    let mut opened = 0;
    for z in 0..128 {
        for x in 0..128 {
            let h = w.terrain.height_clamped(x, z);
            let low = w.terrain.bedrock[w.terrain.idx(x, z)];
            // 天井が抜けた列だけを見る。抜けていない列の下には、坑道があってよい
            if low == 5 * METER || low == 0 {
                continue;
            }
            for y in low.div_euclid(CELL) + 1..=h.div_euclid(CELL) {
                assert!(w.voxels.get(x, y, z) >= 0, "土の中の空洞 {x},{y},{z}");
                opened += 1;
            }
        }
    }
    assert!(opened > 0, "天井が抜けて土が積もっている");
}

/// でたらめな大きさの命令が届いても、止まったりあふれたりしない。
#[test]
fn 大きすぎる命令は無視する() {
    let mut w = cliff();
    w.buckets.insert(0, 1000);
    let before = w.terrain.checksum();
    let big = Shape { center: [i32::MAX; 3], half: [u16::MAX; 3], round: u16::MAX, ax: [1024, 0, 0], az: [0, 0, 1024] };
    let at = [m(20.0), m(10.0), m(20.0)];
    w.step(&[
        edit(0, 0, EditKind::Dig { shape: big, power: u16::MAX, sink: Sink::Ground }),
        edit(0, 1, EditKind::Dig { shape: Shape::sphere(at, u16::MAX), power: 900, sink: Sink::Ground }),
        edit(0, 2, EditKind::Dump { at, radius: u16::MAX, amount: 1000 }),
        edit(0, 3, EditKind::Shotcrete { at, radius: u16::MAX }),
        edit(0, 4, EditKind::Compact { at: [i32::MIN; 2], dir: [1024, 0], half: [u16::MAX; 2], amount: 255 }),
        edit(0, 5, EditKind::Pave { at, dir: [i16::MAX; 2], half: [u16::MAX; 2], grade: i16::MAX }),
        edit(0, 6, EditKind::Blade { at, dir: [i16::MIN; 2], half_width: u16::MAX, grade: i16::MIN, cut: 1 }),
    ]);
    assert_eq!(before, w.terrain.checksum());
    assert_eq!(w.buckets[&0], 1000);
}

/// 重機が、締まっていない土を通ると轍ができる。締まった土と舗装では沈まない。
#[test]
fn ゆるい土に轍ができ_締まると沈まない() {
    let pass = |w: &mut World, z: f32| {
        for k in 0..60 {
            let at = [m(8.0) + k * 307, m(z)];
            w.step(&[edit(w.tick, 0, EditKind::Compact { at, dir: [1024, 0], half: [328, 1500], amount: 12 })]);
        }
    };
    for kind in [Kind::Dirt, Kind::Muck, Kind::Gravel, Kind::Clay] {
        let mut w = flat(128, 5, 10);
        w.terrain.meta.fill(pack(kind as u8, 90, 0, 0));
        let start = w.loose_total();
        let h = |w: &World, z: f32| w.terrain.height_clamped(4 * 16, (z * 4.0) as i32) - 6 * METER;
        pass(&mut w, 16.0);
        check_total(&w, start);
        let first = h(&w, 16.0);
        assert!((-15_000..-1_500).contains(&first), "{kind:?} の轍 {first}");
        assert!(h(&w, 16.5) > 0, "{kind:?} のわきが盛り上がる");
        for _ in 0..4 {
            pass(&mut w, 16.0);
        }
        let deep = h(&w, 16.0);
        pass(&mut w, 16.0);
        assert_eq!(deep, h(&w, 16.0), "{kind:?} は締まりきったら、もう沈まない");
        assert!(deep > -16_000, "{kind:?} 深すぎる {deep}");
        check_total(&w, start);
    }
    let mut w = flat(128, 5, 10);
    w.terrain.meta.fill(pack(Kind::Gravel as u8, 50, 255, 0));
    let before = w.terrain.checksum();
    pass(&mut w, 16.0);
    assert_eq!(before, w.terrain.checksum());
}

/// 舗装は、下の土よりずっと掘りにくい。抜けるまでは舗装のまま。
#[test]
fn 舗装は土よりずっと硬い() {
    let mut w = flat(128, 5, 10);
    for k in 0..12 {
        let at = [m(10.0) + k * 512, m(6.02), m(16.0)];
        w.step(&[edit(w.tick, 0, EditKind::Pave { at, dir: [1024, 0], half: [2560, 512], grade: 0 })]);
    }
    let i = w.terrain.idx(4 * 13, 4 * 16);
    let top = w.terrain.height(i);
    // 手持ちの削岩機
    let dig = |w: &mut World, z: f32, n: u32| {
        for _ in 0..n {
            let shape = Shape::sphere([m(13.0), m(5.9), m(z)], 360);
            w.step(&[edit(w.tick, 0, EditKind::Dig { shape, power: 20, sink: Sink::Bucket })]);
        }
    };
    dig(&mut w, 16.0, 60);
    assert_eq!(w.terrain.kind(i), Kind::Asphalt, "1秒では抜けない");
    assert!(top - w.terrain.height(i) < 4_000);
    dig(&mut w, 24.0, 60);
    let soil = 6 * METER - w.terrain.height_clamped(4 * 13, 4 * 24);
    assert!((15_000..60_000).contains(&soil), "土は1秒で掘れる {soil}");
    dig(&mut w, 16.0, 400);
    assert_ne!(w.terrain.kind(i), Kind::Asphalt, "続ければ抜ける");
    assert!(!w.paved.contains_key(&(i as u32)));
}

/// 川に落ちた土は下流へ消えて川は埋まらない。消えた量は記録に残り、総量は変わらない。
#[test]
fn 川に落ちた土は流れ去り総量は守られる() {
    let mut w = flat(64, 10, 0);
    // x が 24〜31 の帯を、岸より 1m 低い川にする
    let mut bed = Vec::new();
    for z in 0..64 {
        for x in 24..32 {
            let i = w.terrain.idx(x, z);
            w.terrain.bedrock[i] = 9 * METER;
            bed.push((i as u32, 9 * METER + METER / 20));
        }
    }
    w.terrain.bed = bed.clone().into();
    // 川の真ん中に、流れをせき止める高さ 5m の土の山
    for z in 24..40 {
        for x in 22..34 {
            let i = w.terrain.idx(x, z);
            w.terrain.soil[i] = 5 * METER as u32;
            w.terrain.mark(x, z);
        }
    }
    let start = w.loose_total();
    for t in 0..2400u32 {
        w.step(&[]);
        if t % 100 == 0 {
            check_total(&w, start);
        }
    }
    check_total(&w, start);
    assert!(w.ledger.washed > 0, "流れ去った量が残る");
    for (i, top) in bed {
        assert!(w.terrain.height(i as usize) <= top, "川が埋まらない");
    }
}

/// とっておいた地形を読んでも、作り直したものと完全に同じで、その後の計算も一致する。
#[test]
fn とっておいた地形は作り直したものと同じ() {
    use sim_core::worldgen::{Features, recall};
    let cfg = Config::default();
    let (mut a, fa, kept) = recall(cfg, None);
    let kept = kept.expect("作ったときは、とっておくデータを返す");
    let (mut b, fb, none) = recall(cfg, Some(kept));
    assert!(none.is_none(), "とっておいた地形を使わなかった");
    assert_eq!(a.save(), b.save());
    let (t, u) = (&a.terrain, &b.terrain);
    assert!(t.bedrock == u.bedrock && t.soil == u.soil && t.meta == u.meta && t.bed == u.bed);
    assert!(t.active == u.active && t.touched == u.touched && t.dirty == u.dirty);
    let show = |f: &Features| {
        let Features { macro_h, roads, river, river_half, trees, houses, paddies, places, stream, stream_half, canals } = f;
        format!("{macro_h:?} {roads:?} {river:?} {river_half} {trees:?} {houses:?} {paddies:?} {places:?} {stream:?} {stream_half} {canals:?}")
    };
    assert!(show(&fa) == show(&fb), "置くものが違う");
    let at = fa.places[1].line[2];
    for tick in 0..90 {
        let e = edit(tick, 0, EditKind::Dig { shape: Shape::sphere([at[0] as i32, (at[2] / 1000 * METER_G as i64 / 100) as i32, at[1] as i32], 700), power: 5000, sink: Sink::Ground });
        a.step(&[e]);
        b.step(&[e]);
    }
    assert!(a.terrain.touched.iter().any(|t| *t), "何も変わらない確かめになっている");
    assert_eq!(a.checksum(), b.checksum());
}

/// 壊れたり、設定が違ったりしたら、使わずに作り直す。
#[test]
fn 合わない地形は使わない() {
    use sim_core::worldgen::recall;
    let cfg = Config { size: 256, ..Config::default() };
    let (a, _, kept) = recall(cfg, None);
    let kept = kept.unwrap();
    assert!(recall(cfg, Some(kept.clone())).2.is_none());
    let mut bad = kept.clone();
    let mid = bad.len() / 2;
    bad[mid] ^= 1;
    for (cfg, b) in [(cfg, bad), (cfg, kept[..kept.len() - 9].to_vec()), (cfg, vec![]), (Config { seed: cfg.seed + 1, ..cfg }, kept)] {
        let (w, _, again) = recall(cfg, Some(b));
        assert!(again.is_some(), "合わないデータを使った");
        assert_eq!(w.checksum() == a.checksum(), w.cfg.seed == a.cfg.seed);
    }
}
/// 低い坑道が崩れた土で天井までふさがり、それを地表から掘り抜いても、ずれない。
#[test]
fn ふさがった坑道を掘り抜いても土の量が合う() {
    let mut w = cliff();
    w.geology.layers.fill(geology::Rock::Fault as u8);
    w.cfg.collapse = CollapseMode::Sandbox;
    for t in 0..3000u32 {
        let c = [m(23.0) + t as i32 / 8 * 30, m(11.0), m(30.0) + ((t as f32 * 0.2).sin() * 3500.0) as i32];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 700), power: 3500, sink: Sink::Conveyor })]);
    }
    w.cfg.collapse = CollapseMode::Standard;
    for _ in 0..4000 {
        w.step(&[]);
    }
    let start = w.loose_total() - w.ledger.loosened - w.ledger.imported;
    let (t0, full) = (w.tick, w.ledger.rubble);
    for t in t0..t0 + 9000 {
        let k = (t - t0) as i32;
        let c = [m(25.0) + k * 7 % m(9.0), m(30.0) - k * 5 / 2, m(30.0) + ((k as f32 * 0.37).cos() * 3400.0) as i32];
        w.step(&[edit(t, 0, EditKind::Dig { shape: Shape::sphere(c, 1500), power: 4000, sink: Sink::Conveyor })]);
        check_total(&w, start);
        if k % 50 == 0 {
            check_rubble(&w);
        }
    }
    assert!(w.ledger.rubble < full * 2 / 3, "掘り抜いた：{full} → {}", w.ledger.rubble);
}

#[test]
fn 用水路は水が下り_壁が崩れず_歩いて出られる() {
    use sim_core::worldgen::Canal;
    let (w, f) = sim_core::worldgen::generate(Config::default());
    let t = &w.terrain;
    let cm = METER as i64 / 100;
    assert_eq!(f.canals.len(), 3);
    let mut last = i64::MAX;
    for c in &f.canals {
        for (q, top) in c.points.iter().zip(&c.top) {
            assert!(q[2] <= last, "水が上っている");
            last = q[2];
            assert!((20 * cm..=70 * cm).contains(&(top - q[2])), "岸の高さ {}", top - q[2]);
            // 底は水の下にあり、土で埋まっていない
            let (i, j) = (q[0] / 256, q[1] / 256);
            // 端の点では、マスの角が壁の側へ出ることがある
            let Some((_, water, _)) = c.near([i * 256, j * 256], Canal::HALF) else { continue };
            let h = t.height(t.idx(i as i32, j as i32)) as i64;
            assert!(h < water - 15 * cm && h > water - 80 * cm, "底 {h} 水面 {water}");
        }
        // どの続きにも、跳んで出られる低い所がある（跳べる高さは約90cm）
        assert!(c.points.iter().zip(&c.top).any(|(q, top)| top - q[2] + Canal::DEEP < 80 * cm));
    }
    // 田と道は削っていない
    for p in &f.paddies {
        for (a, b) in [(-1, -1), (1, -1), (-1, 1), (1, 1), (1, 0), (0, 1)] {
            let q = [p.at[0] + a * p.half[0], p.at[1] + b * p.half[1]];
            assert!(f.canals.iter().all(|c| c.near(q, 2 * METER_G as i64).is_none()), "田に近すぎる {q:?}");
        }
    }
    for r in &f.roads {
        for q in &r.points {
            assert!(f.canals.iter().all(|c| c.near([q[0], q[1]], r.half + METER_G as i64 / 2).is_none()), "道に近すぎる {q:?}");
        }
    }
}

#[test]
fn 農道はなだらかで_木にふさがれない() {
    use sim_core::worldgen::{Canal, farm_tracks};
    let (w, f) = sim_core::worldgen::generate(Config::default());
    let t = &w.terrain;
    let (g, cm) = (METER_G as i64, METER as i64 / 100);
    let tracks = farm_tracks(&f.canals, &f.roads);
    assert_eq!(tracks.len(), 4);
    for line in &tracks {
        let mut last: Option<i64> = None;
        for s in line.windows(2) {
            // 1m ごとに進む
            let n = ((s[1][0] - s[0][0]).abs().max((s[1][1] - s[0][1]).abs()) / g).max(1);
            for k in 0..n {
                let q = [0, 1].map(|i| s[0][i] + (s[1][i] - s[0][i]) * k / n);
                assert!(f.trees.iter().all(|t| (t.x as i64 - q[0]).abs().max((t.z as i64 - q[1]).abs()) > g * 11 / 10), "木がある {q:?}");
                // 水路の壁や水の上を通らない。暗渠の上だけを渡る
                assert!(f.canals.iter().all(|c| c.near(q, Canal::HALF).is_none()), "水路の上 {q:?}");
                let h = t.height(t.idx((q[0] / 256) as i32, (q[1] / 256) as i32)) as i64;
                assert!(last.is_none_or(|l| (h - l).abs() < 15 * cm), "段がある {q:?} {}", h - last.unwrap());
                last = Some(h);
            }
        }
    }
}

/// 家は平らな地面に建ち、崖へはみ出したり、道や川をふさいだりしない。
#[test]
fn 家は平らな所に建つ() {
    let (w, f) = sim_core::worldgen::generate(Config::default());
    let t = &w.terrain;
    let (g, cm) = (METER_G as i64, METER as i64 / 100);
    assert_eq!(f.houses.len(), 21);
    for (k, h) in f.houses.iter().enumerate() {
        let at = [h.x as i64, h.z as i64];
        let y = |dx: i32, dz: i32| t.height_clamped(h.x / 256 + dx, h.z / 256 + dz) as i64;
        // いちばん大きい家は、角まで 6.5m。軒先と縁側の分も見る
        for dz in -28..=28 {
            for dx in -28..=28 {
                if dx * dx + dz * dz > 28 * 28 {
                    continue;
                }
                assert!((y(dx, dz) - y(0, 0)).abs() < 45 * cm, "家{k} のまわりに段がある：{}m {}m で {}cm", dx / 4, dz / 4, (y(dx, dz) - y(0, 0)) / cm);
                let kind = t.kind(t.idx(h.x / 256 + dx, h.z / 256 + dz));
                assert!(kind != Kind::Asphalt && kind != Kind::River, "家{k} が道や川にかかる");
            }
        }
        // 敷地の盛り土は 14m 先まで届く
        for (name, line, half) in [("川", &f.river, f.river_half), ("支流", &f.stream, f.stream_half)] {
            let near = line.iter().map(|q| (q[0] - at[0]).abs().max((q[1] - at[1]).abs())).min().unwrap();
            assert!(near > half + 11 * g, "家{k} の敷地が{name}をふさぐ：{}m", near / g);
        }
        assert!(f.houses[..k].iter().all(|o| (o.x as i64 - at[0]).abs().max((o.z as i64 - at[1]).abs()) > 14 * g), "家{k} がとなりに近すぎる");
    }
}

/// 山は木でおおわれる。岩肌が広く残るのは、特に切り立った所だけ。
#[test]
fn 山は木でおおわれる() {
    let (w, f) = sim_core::worldgen::generate(Config::default());
    let t = &w.terrain;
    let n = t.size as i32;
    let steep = |x: i32, z: i32| {
        let h = |a: i32, b: i32| t.height_clamped(a, b) as i64;
        let (a, b) = (h(x + 4, z) - h(x - 4, z), h(x, z + 4) - h(x, z - 4));
        ((a * a + b * b) as f64).sqrt() / 2.0 / METER as f64
    };
    // 16m 四方ごとに、山の広さと木の数を数える
    const SIDE: i32 = 64;
    let m = n / SIDE;
    let (mut wood, mut trees) = (vec![0; (m * m) as usize], vec![0; (m * m) as usize]);
    for z in (0..m * SIDE).step_by(4) {
        for x in (0..m * SIDE).step_by(4) {
            if t.kind(t.idx(x, z)) == Kind::Forest && steep(x, z) < 1.4 {
                wood[(z / SIDE * m + x / SIDE) as usize] += 1;
            }
        }
    }
    for s in f.trees.iter().filter(|s| s.kind != sim_core::worldgen::tree::BUSH) {
        let (x, z) = (s.x / 256 / SIDE, s.z / 256 / SIDE);
        if x < m && z < m {
            trees[(z * m + x) as usize] += 1;
        }
    }
    let full: Vec<usize> = (0..wood.len()).filter(|i| wood[*i] > 200).collect();
    let bald = full.iter().filter(|i| trees[**i] < 3).count();
    assert!(full.len() > 1000 && bald * 100 < full.len(), "禿げた区画 {bald} / {}", full.len());
}

/// 古い峠道：細い旧道と曲がった隧道が、はじめから端から端まで通れて、里と奥の集落をつなぐ。
#[test]
fn 古い峠道は細いまま通り抜けられる() {
    use sim_core::worldgen::SiteKind;
    let (mut w, f) = sim_core::worldgen::generate(Config::default());
    let (g, mh) = (METER_G as i64, METER as i64);
    // 昔の仕事は帳簿に入れない。崩れる予告も出ていない
    assert_eq!(w.ledger, Ledger::default());
    assert!(w.conveyor.queue == 0 && w.ceiling.weak.is_empty() && w.ceiling.check.is_empty());
    let dist = |a: [i64; 3], b: [i64; 3]| ((a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2)).isqrt();
    let len = |l: &[[i64; 3]]| l.windows(2).map(|s| dist(s[0], s[1])).sum::<i64>() / g;
    let old = f.places.iter().find(|p| p.kind == SiteKind::Old).expect("隧道の場所");
    let bends = f.places.iter().find(|p| p.kind == SiteKind::Bends).expect("つづら折りの場所");
    let [a, b] = old.mouths.unwrap();
    assert!((100..135).contains(&len(&old.old[a..=b])), "隧道の長さ {}m", len(&old.old[a..=b]));
    assert!((50..90).contains(&len(&old.old[..=a])), "手前の旧道 {}m", len(&old.old[..=a]));
    assert!((240..330).contains(&len(&bends.line)), "つづら折り {}m", len(&bends.line));
    for p in [old, bends] {
        let mut last = p.old[0][2];
        for (k, q) in p.old.iter().enumerate() {
            let (x, z) = ((q[0] / 256) as i32, (q[1] / 256) as i32);
            // 足元は、計画の高さから 25cm 以内。1m で 16cm を超えて上がらない
            let y = w.ground(x, z, q[2] as i32 + METER / 2) as i64;
            assert!((y - q[2]).abs() < mh / 4, "{} {k}m 床が {}cm ずれている", p.name, (y - q[2]) * 100 / mh);
            assert!((q[2] - last).abs() <= mh * 16 / 100, "{} {k}m が急すぎる：1m で {}cm", p.name, (q[2] - last) * 100 / mh);
            last = q[2];
            // 車（幅1.5m、高さ2.6m）が通れて、広くはない
            let r = { let (s, e) = (p.old[k.saturating_sub(1)], p.old[(k + 1).min(p.old.len() - 1)]); let l = dist(s, e).max(1); [-(e[1] - s[1]) * 1024 / l, (e[0] - s[0]) * 1024 / l] };
            let free = |off: i64, up: i64| !w.solid([q[0] + r[0] * off * g / 102400, q[2] * g / mh + up * g / 100, q[1] + r[1] * off * g / 102400].map(|v| v as i32));
            for off in [-100, 0, 100] {
                assert!(free(off, 100) && (off != 0 || free(0, 260)), "{} {k}m がふさがっている", p.name);
            }
            if p.mouths.is_some_and(|[a, b]| (a + 18..b - 14).contains(&k)) {
                assert!(!free(-215, 120) && !free(215, 120) && !free(0, 400), "{k}m がもう広い");
                assert!(w.terrain.height_clamped(x, z) as i64 > q[2] + 5 * mh, "{k}m の土かぶりが薄い");
            }
            assert!(f.trees.iter().all(|t| dist([t.x as i64, t.z as i64, 0], *q) > g * 3 / 2 || p.mouths.is_some_and(|[a, b]| (a..=b).contains(&k))), "{} {k}m に木がある", p.name);
        }
    }
    // 昔の舗装は、新しい舗装と見分けられる
    let q = old.old[10];
    let i = w.terrain.idx((q[0] / 256) as i32, (q[1] / 256) as i32);
    assert!(w.terrain.kind(i) == Kind::Asphalt && soil::compaction_of(w.terrain.meta[i]) == sim_core::world::ANCIENT_ROAD);
    // 道はつながっている：里 → つづら折り → 峠 → 奥の集落
    for (x, y) in [(3, 6), (6, 7), (7, 8), (9, 10)] {
        let (p, q) = (f.roads[x].points.last().unwrap(), f.roads[y].points[0]);
        assert!(dist(*p, q) < g && (p[2] - q[2]).abs() < mh / 10, "道 {x} と {y} が離れている");
    }
    assert!(dist(*f.roads[10].points.last().unwrap(), *f.roads[5].points.last().unwrap()) < g);
    // 放っておいても崩れない
    let before = w.terrain.checksum();
    for _ in 0..200 {
        w.step(&[]);
    }
    assert_eq!(before, w.terrain.checksum());
}
