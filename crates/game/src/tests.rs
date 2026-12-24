//! 画面なしで、ゲーム側の動きから地形の結果までを確かめる。

use crate::machines::{Kind, Machines, park};
use crate::player::{Placed, Player, Players, board, steps};
use crate::sim::{Replay, Sim, feature_point};
use bevy::{prelude::*, time::TimeUpdateStrategy};
use sim_core::{Config, World, worldgen::Features};
use std::sync::OnceLock;
use std::time::Duration;

/// 工事を始める前の世界。作るのに数秒かかるので、保存データを使い回す。
fn start() -> Sim {
    static BASE: OnceLock<(Vec<u8>, sim_core::Terrain, Features)> = OnceLock::new();
    let (save, base, f) = BASE.get_or_init(|| {
        let (w, f) = sim_core::worldgen::generate(Config::default());
        (w.save(), w.terrain, f)
    });
    Sim::new(World::load(save, base.clone()).unwrap(), f.clone())
}

/// 刻みの番号だけで決まる操作。掘削機で坑口を削り、降りて手持ちの工具も使う。
fn script(sim: Res<Sim>, mut players: ResMut<Players>, mut machines: ResMut<Machines>) {
    let t = sim.world.tick;
    let goal = feature_point(sim.feat.places[0].goal);
    for p in &mut players.0 {
        let who = p.id as u32;
        if who == 0 {
            if p.on.is_none() && t < 500 {
                p.near = machines.0.iter().position(|m| m.kind == Kind::Digger);
                board(p, &mut machines, &sim, &mut |_| {});
            }
            p.input.go = Vec2::new(((t / 60) as f32 * 1.7).sin() * 0.3, 1.0);
            p.input.primary = true;
            p.pitch = (t as f32 * 0.05).sin() * 0.4;
        } else {
            // もう1人は歩きながら、足元の土を掘る
            let to = goal - p.pos;
            p.yaw = f32::atan2(-to.x, -to.z);
            p.pitch = -1.1;
            p.input.go = Vec2::new(0.0, 0.4);
            p.input.primary = t % 90 < 60;
        }
    }
}

/// `dts`（秒）を順に繰り返してコマを進め、`ticks` 刻みまで動かす。
fn play(mut sim: Sim, dts: &[f64], ticks: u32) -> Sim {
    sim.record = Some(Replay { config: sim.world.cfg, ..default() });
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    steps(&mut app);
    let digger = park(&sim, 0);
    let near = feature_point(sim.feat.places[0].yard);
    app.insert_resource(Players(vec![Player::new(0, near, 0.0), Player::new(1, near + Vec3::new(3.0, 1.0, 2.0), 0.0)]))
        .insert_resource(Placed::new(&sim, 0))
        .insert_resource(digger)
        .insert_resource(sim)
        .add_systems(FixedPreUpdate, script);
    let mut i = 0;
    while app.world().resource::<Sim>().world.tick < ticks {
        // 行き過ぎないよう、目標の刻みで止める
        let left = ticks - app.world().resource::<Sim>().world.tick;
        let dt = dts[i % dts.len()].min(left as f64 / 60.0);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(dt)));
        app.update();
        i += 1;
        assert!(i < 100_000);
    }
    app.world_mut().remove_resource::<Sim>().unwrap()
}

#[test]
fn 描画の速さが違っても同じ地形になる() {
    let first = start().world.checksum();
    let a = play(start(), &[1.0 / 60.0], 700);
    assert_ne!(a.world.checksum(), first, "操作で地形が変わっていない");
    assert!(a.record.as_ref().unwrap().edits.iter().any(|e| e.player == 1), "2人目が掘っていない");
    for dts in [&[1.0 / 30.0][..], &[1.0 / 144.0], &[0.004, 0.05, 0.011, 0.1, 0.0163]] {
        let b = play(start(), dts, 700);
        assert_eq!(a.world.tick, b.world.tick);
        assert_eq!(a.record.as_ref().unwrap().edits.len(), b.record.as_ref().unwrap().edits.len());
        assert_eq!(a.world.checksum(), b.world.checksum(), "{dts:?} で地形が違う");
    }
}

#[test]
fn 命令の記録だけから同じ地形を作り直せる() {
    let mut a = play(start(), &[1.0 / 60.0], 500);
    let mut r = a.record.take().unwrap();
    r.ticks = a.world.tick;
    r.checksum = Some(a.world.checksum());
    // ファイルへの書き出しと読み込みも通す
    let path = std::env::temp_dir().join("satomichi_test.ron");
    r.save(&path).unwrap();
    let r = Replay::load(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let mut b = start();
    let (ticks, want) = (r.ticks, r.checksum);
    b.replay = Some((r, 0));
    for _ in 0..ticks {
        b.step();
    }
    assert_eq!(Some(b.world.checksum()), want);
}

#[test]
fn 見本の記録が最後まで一致する() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../replays/tunnel.ron");
    let r = Replay::load(std::path::Path::new(path)).unwrap();
    let mut s = start();
    let (ticks, want) = (r.ticks, r.checksum);
    s.world.cfg = r.config;
    s.replay = Some((r, 0));
    for _ in 0..ticks {
        s.step();
    }
    assert_eq!(Some(s.world.checksum()), want, "計算が変わった。意図した変更なら tools/bot.sh dig 4 --record replays/tunnel.ron で作り直す");
    if std::env::var("SHOW").is_ok() {
        // 坑口の断面を、横2.5m刻みでなく1マスごとに描く（調べもの用）
        for x in [209.0f32, 211.0, 213.0, 214.0, 216.0, 220.0] {
            println!("x={x} 地表 {:.1}", s.surface(x, 253.9));
            for y in (0..18).rev() {
                let row: String = (0..40).map(|k| if s.world.solid(crate::sim::to_g(Vec3::new(x, 54.4 + y as f32 * 0.25, 249.0 + k as f32 * 0.25))) { '#' } else { '.' }).collect();
                println!("{row}");
            }
        }
    }
    // 掘り抜いた坑道は、どの重機でも端から端まで走れる。まっすぐでも、横にずれたところから斜めに入っても
    let (start, goal) = (feature_point(s.feat.places[0].start), feature_point(s.feat.places[0].goal));
    let line = (goal - start).with_y(0.0).normalize();
    let at = |m: f32, side: f32| start + line * m + line.cross(Vec3::Y) * side;
    let far = (goal - start).dot(line);
    let mut bad = Vec::new();
    for kind in [Kind::Dozer, Kind::Shovel] {
        for (from, to) in [((44.0, 0.0), far * 0.9), ((far * 0.9, 0.0), 44.0), ((40.0, 2.2), 75.0), ((40.0, -2.2), 75.0), ((42.0, 1.2), 75.0), ((42.0, -1.2), 75.0)] {
            if let Err(e) = crate::machines::run_through(&mut s, kind, at(from.0, from.1), at(to, 0.0)) {
                bad.push(format!("{} が {from:?} から {to} の途中で止まる：{e}", kind.name()));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn 重機が抜け出せない姿勢がない() {
    let mut sim = start();
    let yard = feature_point(sim.feat.places[0].yard);
    let road = feature_point(sim.feat.places[0].start);
    let ditch = |i: usize| feature_point(sim.feat.canals[i].points[sim.feat.canals[i].points.len() / 2]);
    // 岩壁のそばの作業場、起点の道ばた、沢の斜面、用水路のそば
    for near in [yard + Vec3::X * 8.0, road, yard.lerp(road, 0.6), ditch(0), ditch(1)] {
        let (n, stuck) = crate::machines::stuck_poses(&mut sim, near, 1.0);
        assert!(n > 1000, "試せた姿勢が少なすぎる：{n}");
        assert!(stuck.is_empty(), "{n} 通りのうち {} 通りで動けない：{:?}", stuck.len(), &stuck[..stuck.len().min(5)]);
    }
}

/// 倒れた木は、保存して読み込んでも倒れたまま。
#[test]
fn 倒れた木は読み込んでも戻らない() {
    let mut sim = start();
    let first = sim.trees.fallen();
    let id = (0..).find(|i| sim.trees.get(*i).up).unwrap() as u32;
    sim.trees.push_over(id, Vec2::X);
    let saved = sim.trees.fallen();
    assert_eq!(saved.len(), first.len() + 1);
    let again = start();
    sim.swap(again.world);
    assert!(sim.trees.get(id as usize).up, "新しい世界では立っている");
    sim.trees.lay(&saved);
    assert_eq!(sim.trees.fallen(), saved);
}

/// 木を番号で残していた版の保存でも、倒した木がそのまま倒れている。
#[test]
fn 前の版の保存でも同じ木が倒れる() {
    let mut sim = start();
    let first = sim.trees.fallen();
    // 前の版での番号と、その木があった所
    let old = [(0, [97, 12]), (8335, [1531, 664]), (27454, [529, 2256]), (27455, [779, 2253]), (37355, [713, 3045]), (37460, [716, 3055]), (48200, [4070, 4067])];
    sim.trees.lay_old(&old.map(|q| q.0));
    let now = sim.trees.fallen();
    for (id, at) in old {
        assert!(now.contains(&at), "{id} 番の木 {at:?}");
    }
    assert_eq!(now.len(), first.len() + old.iter().filter(|q| !first.contains(&q.1)).count());
    // 用水路を通してなくなった木の番号では、となりの木を倒さない
    sim.trees.lay_old(&[38252, 44375]);
    assert_eq!(sim.trees.fallen(), now);
}

/// 最初の車が着いて開通するのは、画面や模型がなくても、刻みの中だけで決まる。
#[test]
fn 車が着くと開通する() {
    use crate::mission::{Mission, Stage, arrive};
    let sim = start();
    let mut m = Mission::new(&sim);
    m.jobs[1].bus = 1.0;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_message::<crate::player::Notice>().insert_resource(m).insert_resource(sim).add_systems(Update, arrive);
    app.update();
    assert!(!app.world().resource::<Mission>().jobs[1].did(Stage::Bus));
    app.world_mut().resource_mut::<Mission>().jobs[1].bus = 5000.0;
    app.update();
    let m = app.world().resource::<Mission>();
    assert!(m.jobs[1].did(Stage::Bus) && !m.jobs[0].did(Stage::Bus) && !m.jobs[2].did(Stage::Bus));
}

/// 工事の囲いと敷鉄板が片づくのは、模型がなくても、刻みの中だけで決まる。
#[test]
fn 開通すると囲いが片づき_土が動くと敷鉄板が無くなる() {
    use crate::mission::{Mission, Stage};
    use crate::yard::{Yard, handle};
    let sim = start();
    let count = |app: &App, name: &str| app.world().resource::<Yard>().things.values().filter(|t| t.model == name).count();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_message::<crate::player::Notice>();
    app.insert_resource(Yard::new(&sim)).insert_resource(Mission::new(&sim)).insert_resource(park(&sim, 0)).insert_resource(Players(vec![Player::new(0, Vec3::ZERO, 0.0)]));
    app.insert_resource(sim).add_systems(Update, handle);
    app.update();
    let (plates, offices) = (count(&app, "plate_road"), count(&app, "office"));
    assert!(count(&app, "gate") == 1 && plates > 1 && offices > 0);
    // 1枚の下にだけ土を盛る
    let at = app.world().resource::<Yard>().things.values().find(|t| t.model == "plate_road").unwrap().pos;
    let t = &mut app.world_mut().resource_mut::<Sim>().world.terrain;
    for (x, z) in (-1..=2).flat_map(|z| (-1..=2).map(move |x| (x, z))) {
        let i = t.idx((at.x * 4.0) as i32 + x, (at.z * 4.0) as i32 + z);
        t.soil[i] += sim_core::METER as u32 / 5;
    }
    app.update();
    assert_eq!(count(&app, "plate_road"), plates - 1);
    app.world_mut().resource_mut::<Mission>().jobs[0].stage = Stage::Bus;
    app.update();
    assert_eq!((count(&app, "gate"), count(&app, "office")), (0, offices));
}

/// 世界を入れ替えたら、つかんでいたものや押していたものは残らない。
#[test]
fn 読み込むと手の中のものを放す() {
    let mut p = Player::new(3, Vec3::ZERO, 0.0);
    p.push = Some(crate::finish::Cart::Form);
    p.hand.held = Some(7);
    p.lamp_on = true;
    p.on = Some(1);
    p.reset(Vec3::X, 1.0);
    assert!(p.push.is_none() && p.hand.held.is_none() && !p.lamp_on && p.on.is_none());
    assert_eq!((p.id, p.pos, p.yaw), (3, Vec3::X, 1.0));
}

/// 新しい舗装と元の道の間に、砂利が残らない。
#[test]
fn 終点で元の道につながる() {
    let mut sim = start();
    for place in 1..sim.feat.places.len() {
        let plan = crate::cliff::plan(&sim, place);
        let end = plan.last().unwrap().s;
        let bare = |sim: &Sim| {
            let t = &sim.world.terrain;
            (-16..32)
                .filter(|k| {
                    let p = crate::finish::at(&plan, end + *k as f32 / 4.0).unwrap().p;
                    t.kind(t.idx((p.x * 4.0) as i32, (p.z * 4.0) as i32)) != sim_core::Kind::Asphalt
                })
                .count()
        };
        // 舗装機が終点の手前 2m まで来たところ
        for k in 4..16 {
            let q = crate::finish::at(&plan, end - k as f32 / 2.0).unwrap();
            let kind = sim_core::EditKind::Pave { at: crate::sim::to_g(q.p.with_y(sim.ground(q.p + Vec3::Y))), dir: crate::sim::dir2_g(q.d.xz()), half: [crate::sim::len_g(2.75), crate::sim::len_g(0.5)], grade: 0 };
            sim.push(0, 0, kind);
        }
        sim.step();
        let before = bare(&sim);
        crate::mission::join(&mut sim, &plan);
        sim.step();
        assert!(before > 4, "場所{place}：はじめから砂利がない（{before}）");
        assert_eq!(bare(&sim), 0, "場所{place}：砂利が残った（はじめは {before}）");
    }
}

/// 細いトンネルは、中心がどこにあっても「通れる」とわかる。
#[test]
fn 細い坑道でも通れるとわかる() {
    let sim = start();
    for k in 0..8 {
        // 掘る代わりに、広い平らな地面へ、両側だけ高い壁を立てる
        let mut t = sim_core::Terrain::new(64);
        let mid = 32 + k;
        for z in 0..64usize {
            for x in 0..64usize {
                t.bedrock[z * 64 + x] = if (z as i32 - mid).abs() > 6 { 20 } else { 10 } * sim_core::METER;
            }
        }
        let w = sim_core::World::from_terrain(sim_core::Config { size: 64, ..sim.world.cfg }, t);
        for x in 3..13 {
            assert!((3..13).any(|z| crate::mission::stand(&w, x, z, 10 * sim_core::METER, false).is_some()), "中心 {mid} の幅 3.25m の坑道に立てない（{x}）");
        }
    }
}

/// 前も後ろも土が高い、細いくぼみの底からでも、どちらかへは動ける。
#[test]
fn 土のくぼみから抜け出せる() {
    let mut sim = start();
    let yard = feature_point(sim.feat.places[0].yard);
    let n = sim.world.terrain.size;
    let floor = sim.world.terrain.height_clamped((yard.x * 4.0) as i32, (yard.z * 4.0) as i32);
    for z in -40..=40 {
        for x in -40..=40i32 {
            let (cx, cz) = ((yard.x * 4.0) as i32 + x, (yard.z * 4.0) as i32 + z);
            let i = cz as usize * n + cx as usize;
            // 谷の向きが斜めに走る、うねった土
            let k = (x * 3 + z * 2).rem_euclid(66);
            let h = (k - 33).abs() * sim_core::METER / 11 + (x - z).rem_euclid(9) * sim_core::METER / 40;
            let t = &mut sim.world.terrain;
            t.soil[i] = (floor + h - t.bedrock[i]).max(0) as u32;
        }
    }
    let (n, stuck) = crate::machines::stuck_poses(&mut sim, yard, 0.7);
    assert!(n > 1000, "試せた姿勢が少なすぎる：{n}");
    assert!(stuck.is_empty(), "{n} 通りのうち {} 通りで動けない：{:?}", stuck.len(), &stuck[..stuck.len().min(5)]);
}

#[test]
fn 置き場の重機は乗ってすぐ走り出せる() {
    let mut sim = start();
    for k in 0..sim.feat.places.len() {
        let all = park(&sim, k);
        // 軽トラは、もとからある道の上なので、ここでは調べない
        for (i, m) in all.0.iter().enumerate().filter(|(_, m)| m.kind != Kind::Truck) {
            let (gone, side) = crate::machines::drive_off(&mut sim, k, i);
            assert!(gone > 7.5 && side < 0.1, "場所{k} {}：前へ {gone:.1}m、横へ {side:.1}m", m.kind.name());
        }
    }
}

/// 地上では木に当たり、坑内では真上の木に当たらない。
#[test]
fn 坑内からは真上の木に当たらない() {
    let sim = start();
    let i = (0..sim.feat.trees.len()).find(|i| sim.trees.get(*i).r > 0.1 && sim.trees.get(*i).up).expect("木がある");
    let at = sim.trees.get(i).at;
    let y = sim.base_height(at.x, at.y);
    let hits = |y: f32| sim.trees.near(Vec3::new(at.x, y, at.y), 0.3).any(|(k, _)| k as usize == i);
    assert!(hits(y));
    assert!(!hits(y - 8.0));
}

/// 小物の道具だけを、1刻みずつ動かす。
fn hand(app: &mut App, look: Vec3, edit: impl Fn(&mut Player)) {
    app.world_mut().resource_scope(|w, mut all: Mut<Players>| {
        let sim = w.resource::<Sim>();
        let p = &mut all.0[0];
        p.input = crate::player::Input { eye: p.pos + Vec3::Y * 1.62, ..default() };
        p.input.look = (look - p.input.eye).normalize();
        let hit = crate::machines::ray(sim, p.input.eye, p.input.look, 60.0);
        p.input.hit = hit.is_some();
        p.input.aim = hit.unwrap_or(look);
        edit(p);
    });
    app.update();
}

#[test]
fn 小物を置いて動かして消せる() {
    use crate::yard::{KINDS, Yard, handle};
    let sim = start();
    let yard = feature_point(sim.feat.places[0].yard);
    let at = |x: f32, z: f32| {
        let p = yard + Vec3::new(x, 0.0, z);
        p.with_y(sim.surface(p.x, p.z))
    };
    let (stand, a, b) = (at(0.0, 0.0), at(-4.0, 1.0), at(-3.0, -4.0));
    let mut list = Yard::new(&sim);
    // まわりに何もないところで試す
    list.things.retain(|_, t| t.pos.distance(stand) > 9.0);
    let n = list.things.len();
    let mut p = Player::new(0, stand, 0.0);
    p.tool = crate::player::Tool::Prop;
    p.hand.pick = KINDS.iter().position(|k| k.model == "tank").unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_message::<crate::player::Notice>().insert_resource(Players(vec![p])).insert_resource(Machines::default()).insert_resource(list).insert_resource(sim).add_systems(Update, handle);
    let count = |app: &App| app.world().resource::<Yard>().things.len();
    let blocked = |app: &App, p: Vec3| app.world().resource::<Sim>().solids.iter().any(|s| s.hits(p + Vec3::Y * 0.5, 0.1));
    hand(&mut app, a, |_| {});
    assert!(!blocked(&app, a));
    // 置く。同じ刻みで、ぶつかる判定にも入る
    hand(&mut app, a, |p| p.input.pressed = true);
    assert_eq!(count(&app), n + 1);
    assert!(blocked(&app, a), "置いたものを通り抜けてしまう");
    // つかんで、別の場所へ
    hand(&mut app, a + Vec3::Y * 0.6, |p| p.input.pressed = true);
    assert!(app.world().resource::<Players>().0[0].hand.held.is_some(), "つかめない");
    hand(&mut app, b, |_| {});
    // 途中でやめると、元の場所に残る
    hand(&mut app, b, |p| p.input.cancel = true);
    assert!(blocked(&app, a) && !blocked(&app, b));
    hand(&mut app, a + Vec3::Y * 0.6, |p| p.input.pressed = true);
    hand(&mut app, b, |p| p.input.pressed = true);
    assert_eq!(count(&app), n + 1);
    assert!(blocked(&app, b) && !blocked(&app, a), "動かした後の判定が古い");
    // 保存の形にしても、同じ並びに戻る
    let things = app.world().resource::<Yard>().things.clone();
    let text = ron::to_string(&things).unwrap();
    let back: std::collections::BTreeMap<u32, crate::yard::Thing> = ron::from_str(&text).unwrap();
    assert_eq!(format!("{things:?}"), format!("{back:?}"));
    // 消す
    hand(&mut app, b + Vec3::Y * 0.6, |_| {});
    hand(&mut app, b + Vec3::Y * 0.6, |p| p.input.remove = true);
    assert_eq!(count(&app), n);
    assert!(!blocked(&app, b), "消したものにぶつかる");
}

/// 小物を試す場所。まわりには、置いた物がない。
fn plain(pick: &str) -> (App, Vec3) {
    use crate::yard::{KINDS, Yard, handle};
    let mut sim = start();
    let c = feature_point(sim.feat.places[0].yard);
    let c = c.with_y(sim.surface(c.x, c.z));
    let mut list = Yard::new(&sim);
    list.things.retain(|_, t| t.pos.distance(c) > 25.0);
    let n = sim.houses;
    sim.solids.truncate(n);
    let mut p = Player::new(0, c + Vec3::new(0.0, 0.0, 10.0), 0.0);
    p.tool = crate::player::Tool::Prop;
    p.hand.pick = KINDS.iter().position(|k| k.model == pick).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_message::<crate::player::Notice>().insert_resource(Players(vec![p])).insert_resource(Machines::default()).insert_resource(list).insert_resource(sim).add_systems(Update, handle);
    (app, c)
}

/// 上から見て、地面の1点を指す。
fn point(app: &mut App, at: Vec3, edit: impl Fn(&mut Player)) {
    app.world_mut().resource_scope(|w, mut all: Mut<Players>| {
        let sim = w.resource::<Sim>();
        let at = at.with_y(sim.surface(at.x, at.z));
        let p = &mut all.0[0];
        p.input = default();
        let eye = at + Vec3::new(3.0, 40.0, 12.0);
        p.sky = Some(crate::player::Sky { eye, look: (at - eye).normalize(), at: Some(at), tap: false });
        edit(p);
    });
    app.update();
}
fn tap(p: &mut Player) {
    p.sky.as_mut().unwrap().tap = true;
}
/// 置いてあるもののうち、試す場所のそばにあるもの。
fn placed(app: &App, c: Vec3) -> Vec<crate::yard::Thing> {
    app.world().resource::<crate::yard::Yard>().things.values().filter(|t| t.pos.distance(c) < 25.0).cloned().collect()
}

#[test]
fn 線に沿って等間隔に並び取り消せる() {
    let (mut app, c) = plain("cone");
    let at = |x: f32, z: f32| c + Vec3::new(x, 0.0, z);
    point(&mut app, at(-8.0, 3.0), |p| {
        p.hand.line = true;
        tap(p);
    });
    assert_eq!(placed(&app, c).len(), 0, "始まりを決めただけで置いてしまう");
    point(&mut app, at(2.0, 3.0), |_| {});
    assert_eq!(app.world().resource::<Players>().0[0].hand.plan.len(), 6);
    point(&mut app, at(2.0, 3.0), tap);
    let list = placed(&app, c);
    assert_eq!(list.len(), 6);
    for w in list.windows(2) {
        let d = w[0].pos.distance(w[1].pos);
        assert!((d - 2.0).abs() < 0.06, "間隔がそろわない {d}");
    }
    // 続けて曲げると、角のコーンは重ならない
    point(&mut app, at(2.0, 9.0), tap);
    let list = placed(&app, c);
    assert_eq!(list.len(), 9);
    for (i, a) in list.iter().enumerate() {
        assert!(list[i + 1..].iter().all(|b| a.pos.distance(b.pos) > 1.5), "重なっている");
    }
    point(&mut app, at(2.0, 9.0), |p| p.input.undo = true);
    assert_eq!(placed(&app, c).len(), 6);
}

#[test]
fn 柵は端と端がつながる() {
    let gap = |name: &str| crate::yard::KINDS.iter().find(|k| k.model == name).unwrap().gap;
    for name in ["fence_safety", "wall_panel", "bags"] {
        let (mut app, c) = plain(name);
        point(&mut app, c, tap);
        // 端のそばを指すと、吸い付いてまっすぐ続く
        for k in 1..4 {
            point(&mut app, c + Vec3::new(gap(name) * (k as f32 - 0.4), 0.0, 0.2), tap);
        }
        let list = placed(&app, c);
        assert_eq!(list.len(), 4, "{name}");
        for w in list.windows(2) {
            assert!((w[0].pos.xz().distance(w[1].pos.xz()) - gap(name)).abs() < 0.02, "{name}：すき間がある");
            assert!((w[0].yaw - w[1].yaw).abs() < 0.01, "{name}：向きがそろわない");
        }
    }
}

#[test]
fn コーンとバーは組で並ぶ() {
    let (mut app, c) = plain("cone");
    point(&mut app, c - Vec3::X * 5.0, |p| {
        p.hand.pick = crate::yard::KINDS.len();
        tap(p);
    });
    point(&mut app, c + Vec3::X * 5.0, tap);
    let list = placed(&app, c);
    let (cones, bars) = (list.iter().filter(|t| t.model == "cone").count(), list.iter().filter(|t| t.model == "conebar").count());
    assert!(cones == bars + 1 && cones >= 6, "コーン{cones} バー{bars}");
}

#[test]
fn 小物は傾いた地面に沿う() {
    use crate::yard::{Foot, KINDS, stand};
    let sim = start();
    // 広い斜面を、地形から探す
    let size = sim.world.terrain.size as f32 / 4.0;
    let slope = |p: Vec3| (sim.surface(p.x + 3.0, p.z) - sim.surface(p.x - 3.0, p.z)).abs().max((sim.surface(p.x, p.z + 3.0) - sim.surface(p.x, p.z - 3.0)).abs()) / 6.0;
    // 段差や沢をまたぐ所では、硬い物はどう置いても浮くので、むらの少ない斜面で試す
    let even = |p: Vec3| {
        [Vec3::X, Vec3::Z, Vec3::new(0.7, 0.0, 0.7), Vec3::new(0.7, 0.0, -0.7)].iter().all(|d| {
            [1.5, 3.0].iter().all(|r| {
                let (a, b) = (p + *d * *r, p - *d * *r);
                (sim.surface(a.x, a.z) + sim.surface(b.x, b.z) - 2.0 * sim.surface(p.x, p.z)).abs() < 0.12
            })
        })
    };
    let spots: Vec<Vec3> = (0..40000).map(|i| Vec3::new((i * 37 % 997) as f32 / 997.0, 0.0, (i * 61 % 991) as f32 / 991.0) * (size - 40.0) + Vec3::new(20.0, 0.0, 20.0)).filter(|p| (0.15..0.5).contains(&slope(*p)) && even(*p)).take(200).collect();
    assert!(spots.len() > 100);
    let mut off = 0.0f32;
    for (i, p) in spots.iter().enumerate() {
        for k in &KINDS {
            let yaw = i as f32 * 0.7;
            let t = stand(&sim, k, *p, yaw);
            // 四隅のどれも、地面から浮かない
            for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (0.0, 0.0)] {
                let q = t.transform_point(Vec3::new(x * k.half[0], 0.0, z * k.half[2]));
                let gap = q.y - sim.surface(q.x, q.z);
                if k.foot == Foot::Lay {
                    off = off.max(gap);
                }
                // 硬い物なので、長いほど、でこぼこの上ですき間が残る
                let long = k.half[0].max(k.half[2]);
                assert!(gap < if k.foot == Foot::Level { 1.6 } else { 0.1 + long * 0.15 }, "{}が{gap:.2}m浮く", k.label);
            }
            // 足の下が平らな所では、傾かなくてよい
            let edge = |x: f32| {
                let q = *p + Quat::from_rotation_y(yaw) * Vec3::X * x * k.half[0].max(0.18);
                sim.surface(q.x, q.z)
            };
            let tilted = (edge(1.0) - edge(-1.0)).abs() / (k.half[0].max(0.18) * 2.0) > 0.08;
            match k.foot {
                Foot::Level => assert!((t.rotation * Vec3::Y).y > 0.9999, "{}が傾く", k.label),
                Foot::Lay => assert!(!tilted || (t.rotation * Vec3::Y).y < 0.9992, "{}が水平のまま", k.label),
                Foot::Rail => assert!((t.rotation * Vec3::Z).y.abs() < 0.02, "{}が前後に倒れる", k.label),
            }
        }
    }
    println!("いちばん浮いた所 {off:.3} m");
}

#[test]
fn 小物に人も重機も当たる() {
    use crate::machines::{Kind, park};
    use crate::yard::KINDS;
    let model = |m: &str| KINDS.iter().find(|k| k.model == m).unwrap();
    for name in ["cone", "sign_work", "fence_safety", "bags", "office", "barricade"] {
        let (mut app, c) = plain(name);
        point(&mut app, c, |p| {
            p.hand.turn = std::f32::consts::FRAC_PI_2;
            tap(p);
        });
        assert_eq!(placed(&app, c).len(), 1, "{name}が置けない");
        // 歩いて突き抜けないか
        let to = Vec3::NEG_X;
        app.world_mut().resource_scope(|w, mut all: Mut<Players>| {
            let p = &mut all.0[0];
            p.sky = None;
            p.input = default();
            p.pos = c - to * (model(name).half[0].max(model(name).half[2]) + 1.0);
            p.pos.y = w.resource::<Sim>().surface(p.pos.x, p.pos.z);
            p.yaw = f32::atan2(-to.x, -to.z);
            p.input.go = Vec2::Y;
        });
        app.world_mut().insert_resource(Machines::default());
        for _ in 0..180 {
            app.world_mut().run_system_cached(crate::player::walk).unwrap();
        }
        let p = app.world().resource::<Players>().0[0].pos;
        assert!((p - c).dot(to) < 0.05, "{name}を歩いて通り抜けた");
        // ショベルで前へ進む
        let heavy = model(name).touch == crate::yard::Touch::Heavy;
        let mut fleet = park(app.world().resource::<Sim>(), 0);
        let i = fleet.0.iter().position(|m| m.kind == Kind::Shovel).unwrap();
        for (k, m) in fleet.0.iter_mut().enumerate() {
            if k != i {
                m.place(m.pose.pos + Vec3::Y * 200.0, 0.0);
            }
        }
        let from = c - to * (model(name).half[0].max(model(name).half[2]) + 3.0);
        let y = app.world().resource::<Sim>().surface(from.x, from.z);
        fleet.0[i].place(from.with_y(y), f32::atan2(-to.x, -to.z));
        fleet.0[i].driver = Some(0);
        app.world_mut().insert_resource(fleet);
        app.world_mut().resource_mut::<Players>().0[0].on = Some(i);
        for _ in 0..240 {
            app.world_mut().run_system_cached(crate::machines::drive).unwrap();
            app.update();
        }
        let m = &app.world().resource::<Machines>().0[i];
        let went = (m.pose.pos - c).dot(to);
        let left = placed(&app, c);
        if heavy {
            assert!(went < 0.0, "{name}を重機が突き抜けた {went:.2}");
            assert!((left[0].pos - c).xz().length() < 0.01, "{name}が動いた");
        } else {
            assert!(went > 1.0, "{name}で重機が止まった {went:.2}");
            assert!((left[0].pos - c).xz().length() > 0.5, "{name}が押されない");
            assert!(!app.world().resource::<Sim>().light.iter().any(|s| s.half.y > 0.5 && s.hits(c + Vec3::Y * 0.5, 0.1)));
        }
    }
}

/// はじめに置いてある物が、重機と、工事口を出入りする道をふさがない。
#[test]
fn はじめの小物は道をふさがない() {
    use crate::yard::{Touch, Yard};
    let sim = start();
    let list = Yard::new(&sim);
    let heavy: Vec<_> = list.things.values().filter(|t| t.kind().touch == Touch::Heavy).collect();
    for k in 0..sim.feat.places.len() {
        for m in &crate::machines::park(&sim, k).0 {
            for t in &heavy {
                let s = t.solid(&sim);
                assert!(s.depth(m.pose.pos, m.pose.yaw, m.kind.body().xy() + 0.2).is_none(), "{}が{}に重なる", t.kind().label, m.kind.name());
            }
        }
    }
    for w in sim.feat.roads[1].points.windows(2) {
        let (a, b) = (feature_point(w[0]), feature_point(w[1]));
        let d = b - a;
        for t in &heavy {
            let s = t.solid(&sim);
            assert!(s.depth((a + b) / 2.0, f32::atan2(-d.x, -d.z), Vec2::new(1.5, 1.0)).is_none(), "{}が道をふさぐ", t.kind().label);
        }
    }
}

/// 用水路に落ちても、どこからでも跳んで出られる。
#[test]
fn 用水路から出られる() {
    let sim = start();
    let mut spots = Vec::new();
    for c in &sim.feat.canals {
        for w in c.points.windows(2) {
            let (a, b) = (feature_point(w[0]), feature_point(w[1]));
            let d = (b - a).with_y(0.0).normalize();
            let p = a.lerp(b, 0.5);
            for side in [d.cross(Vec3::Y), Vec3::Y.cross(d)] {
                spots.push((p.with_y(sim.surface(p.x, p.z)), side));
            }
        }
    }
    assert!(spots.len() > 60);
    let list = spots
        .iter()
        .enumerate()
        .map(|(i, (p, side))| {
            let mut q = Player::new(i as u8, *p, (-side.x).atan2(-side.z));
            q.input.go = Vec2::Y;
            q
        })
        .collect();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).insert_resource(Players(list)).insert_resource(Machines::default()).insert_resource(sim).add_systems(Update, crate::player::walk);
    for t in 0..240 {
        for p in &mut app.world_mut().resource_mut::<Players>().0 {
            p.input.jump = t % 60 > 20;
        }
        app.update();
    }
    let bad: Vec<_> = app.world().resource::<Players>().0.iter().zip(&spots).filter(|(p, (from, side))| (p.pos - from).dot(*side) < 1.5).map(|(p, (from, _))| (*from, p.pos)).collect();
    assert!(bad.is_empty(), "{} か所のうち {} か所で出られない：{:?}", spots.len(), bad.len(), &bad[..bad.len().min(6)]);
}

/// ベルトは現場につながるもの。掘削機を別の現場へ運転していっても、もとの出口から伸び続けない。
#[test]
fn ベルトは離れた現場まで伸びない() {
    use crate::{mission::Mission, site::{Belt, trail}};
    use bevy::ecs::system::RunSystemOnce;
    use sim_core::EditKind;
    let mut sim = start();
    let mut w = bevy::ecs::world::World::new();
    w.init_resource::<Messages<crate::player::Notice>>();
    w.init_resource::<Belt>();
    let (yard, far) = (feature_point(sim.feat.places[0].yard), feature_point(sim.feat.places[1].yard));
    w.insert_resource(Mission::new(&sim));
    let placed = Placed::new(&sim, 0);
    sim.world.conveyor.outlet = Some(crate::sim::to_g(placed.outlet_now()));
    w.insert_resource(placed);
    w.insert_resource(park(&sim, 0));
    w.insert_resource(sim);
    // 出口からの、つながっている長さ
    let long = |w: &bevy::ecs::world::World| {
        let (b, o) = (w.resource::<Belt>(), w.resource::<Placed>().outlet_now());
        b.path.first().map_or(0.0, |p| p.distance(o)) + b.path.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>()
    };
    let go = |w: &mut bevy::ecs::world::World, a: Vec3, b: Vec3, dig: bool| {
        let n = (a.distance(b) / 0.5).ceil().max(1.0);
        for i in 0..=n as usize {
            let p = a.lerp(b, i as f32 / n);
            let p = p.with_y(w.resource::<Sim>().surface(p.x, p.z));
            let m = &mut w.resource_mut::<Machines>().0[0];
            m.place(p, 0.0);
            (m.working, m.load) = if dig { (1.0, 0.5) } else { (0.0, 0.0) };
            w.run_system_once(trail).unwrap();
        }
    };
    // 置き場のまわりでは、出口とつながる
    go(&mut w, yard, yard + Vec3::X * 4.0, false);
    assert!(!w.resource::<Belt>().path.is_empty(), "現場でベルトがつながらない");
    let home = w.resource::<Placed>().outlet_now();
    // 掘らずに運転していく間は、伸びない
    go(&mut w, yard, far, false);
    assert!(long(&w) < 100.0, "運転しただけで {:.0}m も伸びた", long(&w));
    assert_eq!(w.resource::<Placed>().outlet_now(), home, "走っただけで出口が動いた");
    // 着いた先で掘ると、すぐそばに落とす。もとの出口に残った土は、もとの所へ落とす
    w.resource_mut::<Sim>().world.conveyor.queue = 1_000_000;
    go(&mut w, far, far, false);
    go(&mut w, far, far + Vec3::X, true);
    assert!(long(&w) > 0.0 && long(&w) < 30.0, "別の現場のベルトが {:.0}m", long(&w));
    assert!(w.resource::<Placed>().outlet_now().distance(far) < 25.0, "土がもとの現場へ飛んでいく");
    assert_eq!(w.resource::<Sim>().waiting().filter(|e| matches!(e.kind, EditKind::Flush)).count(), 1);
    // 落とし先は、置いてある物の上にならない
    let sim = w.resource::<Sim>();
    for o in w.resource::<Placed>().outlets {
        assert!(sim.solids.iter().all(|h| h.at.xz().distance(o.xz()) > h.half.xz().length()), "出口が物の上 {o}");
    }
    // 続けて遠くへ動いても、短いまま
    go(&mut w, far, far.lerp(yard, 0.5), false);
    assert!(long(&w) < 100.0, "2つ目の現場からも {:.0}m 伸びた", long(&w));
    // 戻ると、もとの出口につながる
    go(&mut w, far.lerp(yard, 0.5), yard, false);
    assert_eq!(w.resource::<Placed>().outlet_now(), home, "戻っても、もとの出口につながらない");
    let b = w.resource::<Belt>();
    assert!(b.path.len() == 1 && b.home.is_none(), "通った跡がベルトになっている {:?}", b.path);
}

/// 掘削機に乗って別の現場の置き場に着くと、依頼、ベルトの出口、ほかの重機がその現場にそろう。戻ると、もとの出口と坑内のベルトに戻る。
#[test]
fn 掘削機で着いた現場に切り替わる() {
    use crate::{mission::{Mission, Stage, nearest}, site::Belt};
    use bevy::ecs::system::RunSystemOnce;
    let sim = start();
    let mut w = bevy::ecs::world::World::new();
    w.init_resource::<Messages<crate::player::Notice>>();
    let yards: Vec<Vec3> = sim.feat.places.iter().map(|p| feature_point(p.yard)).collect();
    // 坑内まで伸びたベルトと、プレイヤーが決めた出口
    let (a, b) = (feature_point(sim.feat.places[0].start), feature_point(sim.feat.places[0].goal));
    let path: Vec<Vec3> = (22..30).map(|k| a.lerp(b, k as f32 / 50.0)).collect();
    let mut placed = Placed::new(&sim, 0);
    placed.outlets[0] += Vec3::Z * 3.0;
    placed.lamps.push((a, 0.0));
    let home = placed.clone();
    w.init_resource::<Belt>();
    w.resource_mut::<Belt>().path = path.clone();
    w.insert_resource(Mission::new(&sim));
    w.insert_resource(placed);
    w.insert_resource(park(&sim, 0));
    w.insert_resource(Players(vec![Player::new(0, yards[0], 0.0)]));
    w.insert_resource(sim);
    let mv = |w: &mut bevy::ecs::world::World, to: Vec3, on: Option<usize>| {
        let to = to.with_y(w.resource::<Sim>().surface(to.x, to.z));
        let mut m = w.resource_mut::<Machines>();
        m.0.iter_mut().for_each(|m| m.driver = None);
        if let Some(i) = on {
            m.0[i].place(to, 1.0);
            m.0[i].driver = Some(0);
        }
        let mut p = w.resource_mut::<Players>();
        (p.0[0].pos, p.0[0].on) = (to, on);
        w.run_system_once(nearest).unwrap();
    };
    let near = |w: &bevy::ecs::world::World, k: usize| w.resource::<Machines>().0.iter().filter(|m| m.kind != Kind::Truck && m.pose.pos.distance(yards[k]) < 30.0).count();
    let all = near(&w, 0);
    // 途中では替わらない
    mv(&mut w, yards[0].lerp(yards[1], 0.5), Some(0));
    assert_eq!(w.resource::<Mission>().now, 0);
    // 置き場に着くと替わる。運んできた掘削機は動かさず、残りはその場所の置き場へそろう
    let at = yards[1] + Vec3::new(2.0, 0.0, 1.0);
    mv(&mut w, at, Some(0));
    assert_eq!(w.resource::<Mission>().now, 1, "置き場に着いても切り替わらない");
    assert!(w.resource::<Machines>().0[0].pose.pos.xz().distance(at.xz()) < 0.01, "運んできた掘削機が動いた");
    assert_eq!(near(&w, 1), all, "ほかの重機がそろわない");
    let m = &w.resource::<Machines>().0;
    assert!(m[1..].iter().all(|o| o.pose.pos.distance(m[0].pose.pos) > 4.0), "重機が重なった");
    let p = w.resource::<Placed>();
    assert!(p.outlet_now().distance(yards[1]) < 60.0, "出口が前の現場のまま {}", p.outlet_now());
    assert_eq!(p.lamps.len(), 1, "作業灯が消えた");
    assert!(w.resource::<Belt>().path.is_empty(), "前の現場のベルトがつながったまま");
    // どこに止めても、重機どうしは重ならない
    for k in 0..64 {
        mv(&mut w, yards[0], Some(0));
        let to = yards[1] + Vec3::new((k % 8) as f32 * 2.0 - 7.0, 0.0, (k / 8) as f32 * 2.0 - 7.0);
        mv(&mut w, to, Some(0));
        let m = &w.resource::<Machines>().0;
        for i in 0..m.len() {
            for j in 0..i {
                assert!(m[i].pose.pos.distance(m[j].pose.pos) > 4.0, "{to} で {:?} と {:?} が重なる", m[i].kind, m[j].kind);
            }
        }
    }
    // 戻ると、決めておいた出口と、坑内のベルトがそのまま
    mv(&mut w, yards[0], Some(0));
    assert_eq!(w.resource::<Mission>().now, 0);
    assert_eq!(w.resource::<Placed>().outlet_now(), home.outlet_now());
    assert_eq!(w.resource::<Belt>().path, path, "坑内のベルトが消えた");
    assert_eq!(near(&w, 0), all);
    // 歩いて行っただけなら、依頼は替わるが、重機は置いてきた所に残る
    mv(&mut w, yards[1], None);
    assert_eq!((w.resource::<Mission>().now, near(&w, 0)), (1, all));
    // 開通した現場を掘削機で通っても、重機は動かない
    mv(&mut w, yards[0], None);
    w.resource_mut::<Mission>().jobs[1].done.insert(Stage::Bus);
    mv(&mut w, yards[1], Some(0));
    assert_eq!(near(&w, 0), all - 1);
}

/// 坑内で壁へ乗り上げたり、めり込んだりしても、山の上へ飛ばされず、岩の中へも走り込まない。
#[test]
fn 坑内で壁にぶつかっても山の上へ飛ばない() {
    let mut sim = start();
    crate::demo::dig_tunnel(&mut sim, 0.5, false);
    crate::demo::settle(&mut sim, 200);
    let line = crate::demo::Line::new(&sim);
    let dir = line.dir();
    let mut bad = vec![];
    let mut n = 0;
    for kind in Kind::ALL {
        for k in 0..72 {
            // 切羽の手前の坑内で、中心から壁の中まで少しずつ横へずらし、向きも変えて置く
            let (along, side, yaw) = (k / 24, (k % 6) as f32 * 0.75 - 1.9, (k / 6 % 4) as f32 * 0.8);
            let mid = line.at(line.len() * 0.5 - 9.0 - along as f32 * 6.0);
            assert!(sim.surface(mid.x, mid.z) > mid.y + 10.0, "山の中ではない");
            let at = mid.with_y(sim.ground(mid + Vec3::Y * 1.2)) + dir.cross(Vec3::Y) * side;
            n += 1;
            if let Err(e) = crate::machines::rampage(&mut sim, kind, at, f32::atan2(-dir.x, -dir.z) + yaw, k) {
                bad.push(format!("{} 横{side:.1} 向き{yaw:.1}：{e}", kind.name()));
            }
        }
    }
    assert!(n > 400, "試せた置き方が少なすぎる：{n}");
    assert!(bad.is_empty(), "{n} 通りのうち {} 通り\n{}", bad.len(), bad[..bad.len().min(12)].join("\n"));
}

/// 大岩には、人も重機も当たって止まる。はじめから重なっていても、離れる向きには動ける。
#[test]
fn 大岩に当たって止まる() {
    let mut sim = start();
    let yard = feature_point(sim.feat.places[0].yard);
    for kind in Kind::ALL {
        for (from, free) in [(6.0, false), (0.5, true)] {
            sim.rocks = vec![(yard.with_y(sim.surface(yard.x, yard.z) + 0.4), 0.9)];
            let at = yard + Vec3::Z * from;
            let at = at.with_y(sim.surface(at.x, at.z));
            let (moved, gap) = crate::machines::roll(&mut sim, kind, at, if free { -1.0 } else { 1.0 });
            if free {
                assert!(moved > 2.0, "{}：重なった所から {moved:.1}m しか離れられない", kind.name());
            } else {
                assert!(gap > -0.02, "{}：岩に {:.2}m めり込んだ", kind.name(), -gap);
            }
        }
    }
}
