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
    let goal = feature_point(sim.feat.goal);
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
    let digger = park(&sim);
    let near = feature_point(sim.feat.yard);
    app.insert_resource(Players(vec![Player::new(0, near, 0.0), Player::new(1, near + Vec3::new(3.0, 1.0, 2.0), 0.0)]))
        .insert_resource(Placed::new(&sim))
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
}

#[test]
fn 重機が抜け出せない姿勢がない() {
    let mut sim = start();
    let yard = feature_point(sim.feat.yard);
    let road = feature_point(sim.feat.start);
    // 岩壁のそばの作業場、起点の道ばた、沢の斜面
    for near in [yard + Vec3::X * 8.0, road, yard.lerp(road, 0.6)] {
        let (n, stuck) = crate::machines::stuck_poses(&mut sim, near, 1.0);
        assert!(n > 1000, "試せた姿勢が少なすぎる：{n}");
        assert!(stuck.is_empty(), "{n} 通りのうち {} 通りで動けない：{:?}", stuck.len(), &stuck[..stuck.len().min(5)]);
    }
}

#[test]
fn 置き場の重機は乗ってすぐ走り出せる() {
    let mut sim = start();
    let all = park(&sim);
    for i in 0..all.0.len() {
        let (gone, side) = crate::machines::drive_off(&mut sim, i);
        assert!(gone > 6.0 && side < 0.1, "{}：前へ {gone:.1}m、横へ {side:.1}m", all.0[i].kind.name());
    }
}
